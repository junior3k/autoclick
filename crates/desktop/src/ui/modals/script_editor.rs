//! Step-by-step Recording Editor modal (`ScriptEditorModal`) with full v0.42.3 parity:
//! undo/redo (cap 100), multi-select, per-type edit/insert dialogs with live key capture,
//! wait/time/shorten/marker/trim/tail sub-dialogs, 3-button unsaved-close confirmation,
//! and live 3-row `.ed-passo` step-by-step & inverse execution with window hide/restore.

use crate::state::GlobalAppModel;
use crate::theme::{AppPalette, opaque_blend};
use crate::ui::widgets::{
    BtnSize, BtnVariant, btn, btn_with_icon, deferred_dropdown_with_shadow, left_accent_stripe,
    modal_overlay, styled_input, tabular_nums, toggle_switch,
};
use autoclick_application::playback_service::{
    EditorStepResult, release_editor_held_keys, run_editor_step_sync, run_editor_undo_step_sync,
};
use autoclick_application::recording_service::{
    EditorOp, apply_editor_op, game_script_path, load_editor_view, save_editor_events,
};
use autoclick_domain::py::{as_f64, fmt_g};
use gpui_kit::component::input::{Escape, InputEvent, InputState};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, AppContext as _, Context, CursorStyle, Entity, FocusHandle, FontWeight,
    InteractiveElement as _, IntoElement, ModifiersChangedEvent, MouseButton, ParentElement as _,
    Render, ScrollHandle, StatefulInteractiveElement as _, Styled as _, Subscription, Window,
    anchored, deferred, div, point, px, relative, rgba,
};
use serde_json::{Map, Value, json};
use std::collections::BTreeSet;
use std::sync::atomic::Ordering;

#[derive(Debug, Clone)]
pub struct EditorLine {
    pub t: String,
    pub espera: String,
    pub longa: bool,
    pub tipo: String,
    pub det: String,
    pub classe: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MarkerAte {
    Aparecer,
    Sumir,
}

impl MarkerAte {
    fn as_str(self) -> &'static str {
        match self {
            Self::Aparecer => "aparecer",
            Self::Sumir => "sumir",
        }
    }

    fn from_str(s: &str) -> Self {
        if s.eq_ignore_ascii_case("sumir") {
            Self::Sumir
        } else {
            Self::Aparecer
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MarkerEstourar {
    Avisar,
    Parar,
    Pular,
}

impl MarkerEstourar {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Avisar => "avisar",
            Self::Parar => "parar",
            Self::Pular => "pular",
        }
    }

    fn from_str(s: &str) -> Self {
        match s.to_ascii_lowercase().as_str() {
            "parar" => Self::Parar,
            "pular" => Self::Pular,
            _ => Self::Avisar,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum InsertKind {
    Tecla,
    Clique,
    Roda,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum KeyEstado {
    Baixo,
    Cima,
}

impl KeyEstado {
    fn as_str(self) -> &'static str {
        match self {
            Self::Baixo => "baixo",
            Self::Cima => "cima",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum KeyInsertMode {
    ApertarSoltar,
    Apertar,
    Soltar,
}

impl KeyInsertMode {
    fn as_str(self) -> &'static str {
        match self {
            Self::ApertarSoltar => "apertar_soltar",
            Self::Apertar => "apertar",
            Self::Soltar => "soltar",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MouseSide {
    Esquerdo,
    Direito,
}

impl MouseSide {
    fn as_str(self) -> &'static str {
        match self {
            Self::Esquerdo => "esquerdo",
            Self::Direito => "direito",
        }
    }
}

pub fn parse_pt_number(raw: &str) -> Result<f64, String> {
    let n = raw
        .trim()
        .replace(',', ".")
        .parse::<f64>()
        .map_err(|_| "Digite um número (ex.: 2,5).".to_string())?;
    if !n.is_finite() {
        return Err("Digite um número (ex.: 2,5).".into());
    }
    Ok(n)
}

fn trim_trailing_zeros(s: &str) -> String {
    let trimmed = if s.contains('.') {
        s.trim_end_matches('0').trim_end_matches('.')
    } else {
        s
    };
    if trimmed.is_empty() {
        "0".into()
    } else {
        trimmed.to_string()
    }
}

pub fn compute_selection(
    current: &[usize],
    anchor: &mut Option<usize>,
    idx: usize,
    shift: bool,
    ctrl: bool,
) -> Vec<usize> {
    if shift && let Some(a) = *anchor {
        let lo = a.min(idx);
        let hi = a.max(idx);
        (lo..=hi).collect()
    } else if ctrl {
        let mut next = current.to_vec();
        if let Some(pos) = next.iter().position(|&x| x == idx) {
            next.remove(pos);
        } else {
            next.push(idx);
            next.sort_unstable();
        }
        *anchor = Some(idx);
        next
    } else {
        *anchor = Some(idx);
        vec![idx]
    }
}

/// Maps a GPUI keystroke name to a Windows Virtual-Key code for live key capture.
pub fn gpui_key_to_vk(key: &str) -> Option<i64> {
    let k = key.trim().to_ascii_lowercase();
    if k.len() == 1 {
        let b = k.as_bytes()[0];
        if b.is_ascii_lowercase() {
            return Some(i64::from(b.to_ascii_uppercase()));
        }
        if b.is_ascii_digit() {
            return Some(i64::from(b));
        }
    }
    if let Some(rest) = k.strip_prefix('f')
        && let Ok(n) = rest.parse::<i64>()
        && (1..=24).contains(&n)
    {
        return Some(0x70 + (n - 1));
    }
    let vk = match k.as_str() {
        "backspace" => 0x08,
        "tab" => 0x09,
        "enter" | "return" => 0x0D,
        "pause" => 0x13,
        "capslock" | "caps_lock" => 0x14,
        "escape" | "esc" => 0x1B,
        "space" | " " => 0x20,
        "pageup" | "page_up" => 0x21,
        "pagedown" | "page_down" => 0x22,
        "end" => 0x23,
        "home" => 0x24,
        "left" => 0x25,
        "up" => 0x26,
        "right" => 0x27,
        "down" => 0x28,
        "printscreen" | "print_screen" => 0x2C,
        "insert" => 0x2D,
        "delete" => 0x2E,
        "shift" => 0xA0,
        "control" | "ctrl" => 0xA2,
        "alt" => 0xA4,
        "platform" | "super" | "meta" | "win" => 0x5B,
        "numlock" | "num_lock" => 0x90,
        "scrolllock" | "scroll_lock" => 0x91,
        ";" => 0xBA,
        "=" => 0xBB,
        "," => 0xBC,
        "-" => 0xBD,
        "." => 0xBE,
        "/" => 0xBF,
        "`" => 0xC0,
        "[" => 0xDB,
        "\\" => 0xDC,
        "]" => 0xDD,
        "'" => 0xDE,
        _ => return None,
    };
    Some(vk)
}

enum SubDialog {
    EditEvent {
        index: usize,
        kind: String,
        title: String,
        orig_tecla: String,
        captured_vk: Option<i64>,
        capturing_key: bool,
        tecla_in: Entity<InputState>,
        estado: KeyEstado,
        mouse: MouseSide,
        x_in: Entity<InputState>,
        y_in: Entity<InputState>,
        x2_in: Entity<InputState>,
        y2_in: Entity<InputState>,
        duracao_in: Entity<InputState>,
        passos_in: Entity<InputState>,
        botao_in: Entity<InputState>,
        ate: MarkerAte,
        timeout_in: Entity<InputState>,
        ao_estourar: MarkerEstourar,
        t_in: Entity<InputState>,
        _subs: Vec<Subscription>,
    },
    InsertKind {
        kind: InsertKind,
    },
    InsertDetails {
        kind: InsertKind,
        after: Option<usize>,
        captured_vk: Option<i64>,
        capturing_key: bool,
        tecla_in: Entity<InputState>,
        modo: KeyInsertMode,
        intervalo_in: Entity<InputState>,
        mouse: MouseSide,
        x_in: Entity<InputState>,
        y_in: Entity<InputState>,
        botao_in: Entity<InputState>,
        passos_in: Entity<InputState>,
        t_in: Entity<InputState>,
        t_help: String,
        _subs: Vec<Subscription>,
    },
    InsertWait {
        index: usize,
        val_in: Entity<InputState>,
        _sub: Subscription,
    },
    AdjustTime {
        index: usize,
        val_in: Entity<InputState>,
        _sub: Subscription,
    },
    ShortenWaits {
        acima_in: Entity<InputState>,
        para_in: Entity<InputState>,
        _subs: Vec<Subscription>,
    },
    ConfirmShorten {
        above: f64,
        to: f64,
        body: String,
    },
    EditWaitBefore {
        index: usize,
        wait_in: Entity<InputState>,
        deslocar: bool,
        _sub: Subscription,
    },
    InsertMarker {
        pos: usize,
        botao_in: Entity<InputState>,
        ate: MarkerAte,
        timeout_in: Entity<InputState>,
        ao_estourar: MarkerEstourar,
        _subs: Vec<Subscription>,
    },
    ConfirmTrim {
        before: bool,
        index: usize,
        count: usize,
    },
    TailWait {
        val_in: Entity<InputState>,
        _sub: Subscription,
    },
    UnsavedClose,
}

fn sub_modal_overlay(window: &Window, content: AnyElement) -> AnyElement {
    let vp = window.viewport_size();
    let inner = div()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(content);
    let overlay = div()
        .id("script-editor-submodal")
        .occlude()
        .w(vp.width)
        .h(vp.height)
        .p(px(16.0))
        .bg(rgba(0x0000_008c))
        .flex()
        .items_center()
        .justify_center()
        .child(inner);
    deferred(
        anchored()
            .position(point(px(0.0), px(0.0)))
            .snap_to_window()
            .child(overlay),
    )
    .with_priority(20)
    .into_any_element()
}

pub struct ScriptEditorModal {
    pub script_name: Option<String>,
    pub script_path_str: String,
    pub events: Vec<Value>,
    pub lines: Vec<EditorLine>,
    pub duracao: f64,
    pub longas: usize,
    pub problemas: Vec<String>,
    pub botoes: Vec<String>,
    pub rect: Option<Value>,
    pub cauda: f64,
    pub saved_snapshot: String,
    pub saved_cauda: f64,
    pub events_dirty: bool,
    pub undo_stack: Vec<String>,
    pub redo_stack: Vec<String>,
    pub selected: Vec<usize>,
    pub anchor: Option<usize>,
    pub aviso: String,
    pub last_seen_step_signal: u64,

    // Step-by-step `.ed-passo` state
    pub contagem: i64,
    pub esconder_passo: bool,
    pub esconder_voltar: bool,
    pub proximo: usize,
    pub executando: bool,
    pub feitos: BTreeSet<usize>,
    pub registro: String,
    pub hist: Vec<String>,
    contagem_input: Entity<InputState>,
    contagem_focused: bool,
    _contagem_sub: Subscription,

    sub_dialog: Option<SubDialog>,
    sub_select_open: Option<&'static str>,
    sub_needs_focus: bool,
    sub_focus: FocusHandle,
    table_scroll: ScrollHandle,
    scroll_to_idx: Option<usize>,

    pub on_saved: Option<Box<dyn Fn(&mut App) + 'static>>,
    focus_handle: FocusHandle,
    was_open: bool,
}

impl ScriptEditorModal {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let model = cx.global::<GlobalAppModel>().0.clone();
        cx.observe(&model, |_, _, cx| cx.notify()).detach();
        let contagem_input = cx.new(|cx| InputState::new(window, cx).default_value("3"));
        let contagem_sub = cx.subscribe_in(
            &contagem_input,
            window,
            |this, state, ev: &InputEvent, window, cx| match ev {
                InputEvent::Focus => {
                    this.contagem_focused = true;
                }
                InputEvent::Blur => {
                    this.contagem_focused = false;
                    this.commit_contagem(state, window, cx);
                }
                InputEvent::PressEnter { .. } => {
                    this.commit_contagem(state, window, cx);
                }
                InputEvent::Change => {
                    if let Ok(n) = state.read(cx).value().trim().parse::<i64>() {
                        this.contagem = n.clamp(0, 60);
                    }
                }
            },
        );
        Self {
            script_name: None,
            script_path_str: String::new(),
            events: Vec::new(),
            lines: Vec::new(),
            duracao: 0.0,
            longas: 0,
            problemas: Vec::new(),
            botoes: Vec::new(),
            rect: None,
            cauda: 0.0,
            saved_snapshot: "[]".into(),
            saved_cauda: 0.0,
            events_dirty: false,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            selected: Vec::new(),
            anchor: None,
            aviso: String::new(),
            last_seen_step_signal: 0,
            contagem: 3,
            esconder_passo: true,
            esconder_voltar: true,
            proximo: 0,
            executando: false,
            feitos: BTreeSet::new(),
            registro: String::new(),
            hist: Vec::new(),
            contagem_input,
            contagem_focused: false,
            _contagem_sub: contagem_sub,
            sub_dialog: None,
            sub_select_open: None,
            sub_needs_focus: false,
            sub_focus: cx.focus_handle(),
            table_scroll: ScrollHandle::new(),
            scroll_to_idx: None,
            on_saved: None,
            focus_handle: cx.focus_handle(),
            was_open: false,
        }
    }

    fn commit_contagem(
        &mut self,
        state: &Entity<InputState>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let parsed = state
            .read(cx)
            .value()
            .trim()
            .replace(',', ".")
            .parse::<f64>()
            .unwrap_or(0.0)
            .round()
            .clamp(0.0, 60.0) as i64;
        self.contagem = parsed;
        let txt = parsed.to_string();
        if state.read(cx).value().as_str() != txt {
            state.update(cx, |i, cx| i.set_value(txt, window, cx));
        }
        let model = cx.global::<GlobalAppModel>().0.clone();
        model.update(cx, |m, cx| {
            let _ = m.save_config_patch(vec![("passo_contagem".into(), json!(parsed))], cx);
        });
    }

    pub fn open_script(
        &mut self,
        name: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
        on_saved: impl Fn(&mut App) + 'static,
    ) -> Result<(), String> {
        let model = cx.global::<GlobalAppModel>().0.clone();
        let (ctx, step_sig) = {
            let m = model.read(cx);
            (m.ctx.clone(), m.editor_step_signal)
        };
        let view = load_editor_view(&ctx, name)?;

        self.script_name = Some(name.to_string());
        self.script_path_str = view.get("caminho").and_then(Value::as_str).map_or_else(
            || game_script_path(&ctx, name).display().to_string(),
            str::to_string,
        );
        self.last_seen_step_signal = step_sig;
        self.sub_dialog = None;
        self.aviso.clear();
        self.on_saved = Some(Box::new(on_saved));

        self.apply_view(&view, false);
        self.rect = view
            .get("janela")
            .and_then(|j| j.get("rect"))
            .filter(|r| !r.is_null())
            .cloned();
        self.botoes = view
            .get("botoes")
            .and_then(Value::as_array)
            .map_or_default(|arr| {
                arr.iter()
                    .filter_map(Value::as_str)
                    .map(str::to_string)
                    .collect()
            });
        self.contagem = view
            .get("contagem")
            .and_then(Value::as_i64)
            .unwrap_or(3)
            .clamp(0, 60);
        self.esconder_passo = view
            .get("esconder_passo")
            .and_then(Value::as_bool)
            .unwrap_or(true);
        self.esconder_voltar = view
            .get("esconder_voltar")
            .and_then(Value::as_bool)
            .unwrap_or(true);
        let cont_str = self.contagem.to_string();
        self.contagem_input
            .update(cx, |i, cx| i.set_value(cont_str, window, cx));

        self.saved_snapshot = serde_json::to_string(&self.events).unwrap_or_default();
        self.saved_cauda = self.cauda;
        self.events_dirty = false;
        self.undo_stack.clear();
        self.redo_stack.clear();
        // Open with NO pre-selection (exact v0.42.3 parity)
        self.selected.clear();
        self.anchor = None;
        self.proximo = 0;
        self.executando = false;
        self.feitos.clear();
        self.registro.clear();
        self.hist.clear();
        self.scroll_to_idx = None;
        cx.notify();
        Ok(())
    }

    fn refresh_dirty(&mut self) {
        self.events_dirty =
            serde_json::to_string(&self.events).unwrap_or_default() != self.saved_snapshot;
    }

    fn dirty(&self) -> bool {
        self.events_dirty || (self.cauda - self.saved_cauda).abs() > 1e-9
    }

    fn apply_view(&mut self, view: &Value, apply_selection: bool) {
        if let Some(c) = view.get("cauda").and_then(as_f64) {
            self.cauda = c;
        }
        self.events = view
            .get("eventos")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        self.refresh_dirty();
        self.lines = view
            .get("linhas")
            .and_then(Value::as_array)
            .map_or_default(|arr| {
                arr.iter()
                    .map(|row| EditorLine {
                        t: row.get("t").and_then(Value::as_str).map_or_else(
                            || {
                                row.get("t")
                                    .and_then(as_f64)
                                    .map_or_else(|| "0.00".into(), |n| format!("{n:.2}"))
                            },
                            str::to_string,
                        ),
                        espera: row.get("espera").and_then(Value::as_str).map_or_else(
                            || {
                                row.get("espera")
                                    .and_then(as_f64)
                                    .map_or_else(|| "0.00".into(), |n| format!("{n:.2}"))
                            },
                            str::to_string,
                        ),
                        longa: row.get("longa").and_then(Value::as_bool).unwrap_or(false),
                        tipo: row
                            .get("tipo")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_string(),
                        det: row
                            .get("det")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_string(),
                        classe: row
                            .get("classe")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_string(),
                    })
                    .collect()
            });
        self.duracao = view.get("duracao").and_then(as_f64).unwrap_or(0.0);
        self.longas = view.get("longas").and_then(Value::as_u64).map_or_else(
            || self.lines.iter().filter(|l| l.longa).count(),
            |n| n as usize,
        );
        self.problemas = view
            .get("problemas")
            .and_then(Value::as_array)
            .map_or_default(|arr| {
                arr.iter()
                    .filter_map(Value::as_str)
                    .map(str::to_string)
                    .collect()
            });

        let len = self.events.len();
        if apply_selection && let Some(sel_arr) = view.get("selecao").and_then(Value::as_array) {
            self.selected = sel_arr
                .iter()
                .filter_map(|v| v.as_u64().map(|n| n as usize))
                .filter(|&i| i < len)
                .collect();
            self.anchor = self.selected.first().copied();
            if let Some(&first) = self.selected.first() {
                self.scroll_to_idx = Some(first);
            }
        } else {
            self.selected.retain(|&idx| idx < len);
        }
        if let Some(msg) = view
            .get("aviso")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
        {
            self.aviso = format!("⚠ {msg}");
        }
        if self.proximo > len {
            self.proximo = len;
        }
        self.feitos.retain(|&i| i < len);
    }

    fn run_op(&mut self, op: EditorOp, cx: &mut Context<Self>) {
        self.aviso.clear();
        let model = cx.global::<GlobalAppModel>().0.clone();
        let ctx = model.read(cx).ctx.clone();
        let prev_snap = serde_json::to_string(&self.events).unwrap_or_default();
        match apply_editor_op(&ctx, &self.events, op) {
            Ok(view) => {
                // Push undo ONLY on Ok, capped at 100
                if self.undo_stack.len() >= 100 {
                    self.undo_stack.remove(0);
                }
                self.undo_stack.push(prev_snap);
                self.redo_stack.clear();
                self.apply_view(&view, true);
            }
            Err(e) => {
                self.aviso = e;
            }
        }
        cx.notify();
    }

    fn rebuild_raw(&mut self, next_events: Vec<Value>, cx: &mut Context<Self>) {
        let model = cx.global::<GlobalAppModel>().0.clone();
        let ctx = model.read(cx).ctx.clone();
        if let Ok(view) = apply_editor_op(&ctx, &next_events, EditorOp::Noop) {
            self.selected.clear();
            self.anchor = None;
            self.apply_view(&view, false);
        }
        cx.notify();
    }

    fn undo(&mut self, cx: &mut Context<Self>) {
        let Some(prev) = self.undo_stack.pop() else {
            return;
        };
        let cur = serde_json::to_string(&self.events).unwrap_or_default();
        self.redo_stack.push(cur);
        if let Ok(parsed) = serde_json::from_str::<Vec<Value>>(&prev) {
            self.rebuild_raw(parsed, cx);
        }
    }

    fn redo(&mut self, cx: &mut Context<Self>) {
        let Some(next) = self.redo_stack.pop() else {
            return;
        };
        let cur = serde_json::to_string(&self.events).unwrap_or_default();
        self.undo_stack.push(cur);
        if let Ok(parsed) = serde_json::from_str::<Vec<Value>>(&next) {
            self.rebuild_raw(parsed, cx);
        }
    }

    fn save(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(name) = self.script_name.clone() else {
            return false;
        };
        if !self.dirty() {
            return true;
        }
        let model = cx.global::<GlobalAppModel>().0.clone();
        let ctx = model.read(cx).ctx.clone();
        let caminho = if self.script_path_str.is_empty() {
            game_script_path(&ctx, &name).display().to_string()
        } else {
            self.script_path_str.clone()
        };
        match save_editor_events(&ctx, &name, &self.events, Some(self.cauda)) {
            Ok(bak) => {
                self.saved_snapshot = serde_json::to_string(&self.events).unwrap_or_default();
                self.saved_cauda = self.cauda;
                self.aviso.clear();
                let log_msg = match bak {
                    Some(b) => format!("Gravação salva em {caminho} (original guardado em {b})"),
                    None => format!("Gravação salva em {caminho}"),
                };
                model.update(cx, |m, cx| {
                    m.add_log(&log_msg);
                    cx.notify();
                });
                if let Some(ref cb) = self.on_saved {
                    cb(cx);
                }
                cx.notify();
                true
            }
            Err(e) => {
                self.aviso = format!("Não consegui salvar: {e}");
                cx.notify();
                false
            }
        }
    }

    fn close_now(&mut self, cx: &mut Context<Self>) {
        let model = cx.global::<GlobalAppModel>().0.clone();
        let ctx = model.read(cx).ctx.clone();
        release_editor_held_keys(&ctx);
        self.script_name = None;
        self.sub_dialog = None;
        self.executando = false;
        cx.notify();
    }

    fn request_close(&mut self, cx: &mut Context<Self>) {
        if self.dirty() {
            self.sub_dialog = Some(SubDialog::UnsavedClose);
            self.sub_needs_focus = true;
            cx.notify();
        } else {
            self.close_now(cx);
        }
    }

    // ---------- Step-by-step `.ed-passo` ----------

    fn rodar(
        &mut self,
        de: usize,
        ate: usize,
        avancar: bool,
        atalho: bool,
        cx: &mut Context<Self>,
    ) {
        if self.executando {
            return;
        }
        if self.events.is_empty() {
            self.aviso = "O script não tem eventos.".into();
            cx.notify();
            return;
        }
        if !atalho && !avancar && self.selected.is_empty() {
            self.aviso = "Selecione o evento a executar.".into();
            cx.notify();
            return;
        }
        if de >= self.events.len() {
            self.aviso = "Não há mais eventos: o passo a passo chegou ao fim.".into();
            cx.notify();
            return;
        }
        let Some(script_name) = self.script_name.clone() else {
            return;
        };
        let countdown = if atalho { 0 } else { self.contagem };
        let hide = !atalho && self.esconder_passo;
        self.aviso.clear();
        self.executando = true;
        self.registro = if atalho {
            String::new()
        } else if countdown > 0 {
            format!("Começa em {countdown} s: deixe o jogo na tela…")
        } else {
            "Executando…".into()
        };
        cx.notify();

        let model = cx.global::<GlobalAppModel>().0.clone();
        let (ctx, hwnd) = {
            let m = model.read(cx);
            (m.ctx.clone(), m.main_hwnd.load(Ordering::SeqCst))
        };
        let events = self.events.clone();
        let on_hide: Option<Box<dyn FnOnce() + Send>> = hide
            .then(|| Box::new(move || crate::hide_native_hwnd(hwnd)) as Box<dyn FnOnce() + Send>);
        let on_show: Option<Box<dyn FnOnce() + Send>> = hide
            .then(|| Box::new(move || crate::show_native_hwnd(hwnd)) as Box<dyn FnOnce() + Send>);

        cx.spawn(async move |this_weak, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    run_editor_step_sync(
                        &ctx,
                        &script_name,
                        &events,
                        de,
                        ate,
                        countdown,
                        on_hide,
                        on_show,
                    )
                })
                .await;
            let _ = this_weak.update(cx, |this, cx| match res {
                Ok(step_res) => this.handle_step_finished(step_res, cx),
                Err(e) => {
                    this.executando = false;
                    this.registro.clear();
                    this.aviso = e;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn voltar_no_jogo(&mut self, cx: &mut Context<Self>) {
        if self.executando || self.proximo == 0 {
            return;
        }
        if self.events.is_empty() {
            self.aviso = "O script não tem eventos.".into();
            cx.notify();
            return;
        }
        let Some(script_name) = self.script_name.clone() else {
            return;
        };
        let indice = self.proximo.min(self.events.len()) - 1;
        let countdown = self.contagem;
        let hide = self.esconder_voltar;
        self.aviso.clear();
        self.executando = true;
        self.registro = if countdown > 0 {
            format!("Voltando em {countdown} s: deixe o jogo na tela…")
        } else {
            "Voltando…".into()
        };
        cx.notify();

        let model = cx.global::<GlobalAppModel>().0.clone();
        let (ctx, hwnd) = {
            let m = model.read(cx);
            (m.ctx.clone(), m.main_hwnd.load(Ordering::SeqCst))
        };
        let events = self.events.clone();
        let on_hide: Option<Box<dyn FnOnce() + Send>> = hide
            .then(|| Box::new(move || crate::hide_native_hwnd(hwnd)) as Box<dyn FnOnce() + Send>);
        let on_show: Option<Box<dyn FnOnce() + Send>> = hide
            .then(|| Box::new(move || crate::show_native_hwnd(hwnd)) as Box<dyn FnOnce() + Send>);

        cx.spawn(async move |this_weak, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    run_editor_undo_step_sync(
                        &ctx,
                        &script_name,
                        &events,
                        indice,
                        countdown,
                        on_hide,
                        on_show,
                    )
                })
                .await;
            let _ = this_weak.update(cx, |this, cx| match res {
                Ok(step_res) => this.handle_step_finished(step_res, cx),
                Err(e) => {
                    this.executando = false;
                    this.registro.clear();
                    this.aviso = e;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn handle_step_finished(&mut self, r: EditorStepResult, cx: &mut Context<Self>) {
        self.executando = false;
        let line = if r.voltar {
            if r.ok {
                self.feitos.remove(&r.de);
                self.proximo = r.de;
                self.selected = vec![r.de];
                self.anchor = Some(r.de);
                self.scroll_to_idx = Some(r.de);
            }
            let icon = if r.ok { "⏮" } else { "✖" };
            let desc = r
                .aviso
                .as_deref()
                .filter(|s| !s.is_empty())
                .map_or_else(|| format!("evento {}", r.de + 1), str::to_string);
            let fail = if r.ok {
                String::new()
            } else {
                format!(
                    " ({})",
                    if r.motivo.is_empty() {
                        "falhou"
                    } else {
                        &r.motivo
                    }
                )
            };
            let cur = if r.sem_acao {
                String::new()
            } else {
                format!(" · cursor em ({}, {})", r.cursor.0, r.cursor.1)
            };
            let win = if r.janela_ativa {
                ""
            } else {
                " · ⚠ a janela do jogo não estava ativa"
            };
            format!("{icon} {desc}{fail}{cur}{win}")
        } else {
            if r.ok {
                for k in r.de..=r.ate {
                    self.feitos.insert(k);
                }
                self.proximo = (r.ate + 1).min(self.events.len());
                if self.proximo < self.events.len() {
                    self.selected = vec![self.proximo];
                    self.anchor = Some(self.proximo);
                    self.scroll_to_idx = Some(self.proximo);
                }
            }
            let icon = if r.ok { "✔" } else { "✖" };
            let range = if r.ate > r.de {
                format!("{}–{}", r.de + 1, r.ate + 1)
            } else {
                format!("{}", r.de + 1)
            };
            let fail = if r.ok {
                String::new()
            } else {
                format!(
                    " ({})",
                    if r.motivo.is_empty() {
                        "falhou"
                    } else {
                        &r.motivo
                    }
                )
            };
            let coord = if let Some((ex, ey)) = r.esperado {
                let (cx_p, cy_p) = r.cursor;
                let (dx, dy) = (cx_p - ex, cy_p - ey);
                let diff = if dx != 0 || dy != 0 {
                    format!(" · diferença ({dx}, {dy})")
                } else {
                    String::new()
                };
                format!(" · esperado ({ex}, {ey}) · cursor em ({cx_p}, {cy_p}){diff}")
            } else {
                String::new()
            };
            let win = if r.janela_ativa {
                ""
            } else {
                " · ⚠ a janela do jogo não estava ativa"
            };
            let end_s = if r.ok && self.proximo >= self.events.len() {
                " · fim do script"
            } else {
                ""
            };
            format!("{icon} evento {range}{fail}{coord}{win}{end_s}")
        };
        self.hist.push(line);
        if self.hist.len() > 5 {
            let excess = self.hist.len() - 5;
            self.hist.drain(..excess);
        }
        self.registro.clear();
        cx.notify();
    }

    // ---------- Opening Sub-Dialogs ----------

    fn open_edit_event(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(&idx) = self.selected.iter().min() else {
            self.aviso = "Selecione o evento a editar.".into();
            cx.notify();
            return;
        };
        let Some(ev) = self.events.get(idx).cloned() else {
            return;
        };
        let kind = ev
            .get("tipo")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let tipo_label = self
            .lines
            .get(idx)
            .map_or_else(|| kind.clone(), |l| l.tipo.clone());
        let title = format!("Editar evento {} — {tipo_label}", idx + 1);
        let orig_tecla = ev
            .get("tecla")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let estado = if ev.get("estado").and_then(Value::as_str) == Some("cima") {
            KeyEstado::Cima
        } else {
            KeyEstado::Baixo
        };
        let mouse = if ev.get("mouse").and_then(Value::as_str) == Some("direito") {
            MouseSide::Direito
        } else {
            MouseSide::Esquerdo
        };
        let num_str =
            |k: &str, def: f64| -> String { fmt_g(ev.get(k).and_then(as_f64).unwrap_or(def)) };
        let int_str = |k: &str| -> String {
            ev.get(k)
                .and_then(as_f64)
                .map_or_else(String::new, |v| (v.round() as i64).to_string())
        };
        let tecla_in = cx.new(|cx| InputState::new(window, cx).default_value(orig_tecla.clone()));
        let x_in = cx.new(|cx| InputState::new(window, cx).default_value(int_str("x")));
        let y_in = cx.new(|cx| InputState::new(window, cx).default_value(int_str("y")));
        let x2_in = cx.new(|cx| InputState::new(window, cx).default_value(int_str("x2")));
        let y2_in = cx.new(|cx| InputState::new(window, cx).default_value(int_str("y2")));
        let dur_def = if kind == "roda" { 0.0 } else { 0.08 };
        let duracao_in =
            cx.new(|cx| InputState::new(window, cx).default_value(num_str("duracao", dur_def)));
        let passos_in = cx.new(|cx| InputState::new(window, cx).default_value(int_str("passos")));
        let botao_val = ev
            .get("botao")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let botao_in = cx.new(|cx| InputState::new(window, cx).default_value(botao_val));
        let ate = MarkerAte::from_str(ev.get("ate").and_then(Value::as_str).unwrap_or("aparecer"));
        let timeout_in =
            cx.new(|cx| InputState::new(window, cx).default_value(num_str("timeout", 30.0)));
        let ao_estourar = MarkerEstourar::from_str(
            ev.get("ao_estourar")
                .and_then(Value::as_str)
                .unwrap_or("avisar"),
        );
        let t_val = fmt_g(ev.get("t").and_then(as_f64).unwrap_or(0.0)).replace('.', ",");
        let t_in = cx.new(|cx| InputState::new(window, cx).default_value(t_val));

        let mut subs = Vec::new();
        // Manual edit to tecla clears captured_vk
        subs.push(
            cx.subscribe_in(&tecla_in, window, |this, _, ev: &InputEvent, _, _| {
                if matches!(ev, InputEvent::Change)
                    && let Some(SubDialog::EditEvent {
                        captured_vk,
                        capturing_key,
                        ..
                    }) = &mut this.sub_dialog
                    && !*capturing_key
                {
                    *captured_vk = None;
                }
            }),
        );
        for inp in [
            &tecla_in,
            &x_in,
            &y_in,
            &x2_in,
            &y2_in,
            &duracao_in,
            &passos_in,
            &botao_in,
            &timeout_in,
            &t_in,
        ] {
            subs.push(
                cx.subscribe_in(inp, window, |this, _, ev: &InputEvent, window, cx| {
                    if let InputEvent::PressEnter { .. } = ev {
                        this.submit_sub_dialog(window, cx);
                    }
                }),
            );
        }

        // Focus first relevant field
        match kind.as_str() {
            "tecla" => tecla_in.update(cx, |i, cx| i.focus(window, cx)),
            "clique" | "arrasto" => x_in.update(cx, |i, cx| i.focus(window, cx)),
            "roda" => passos_in.update(cx, |i, cx| i.focus(window, cx)),
            "aguardar" => botao_in.update(cx, |i, cx| i.focus(window, cx)),
            _ => t_in.update(cx, |i, cx| i.focus(window, cx)),
        }

        self.sub_dialog = Some(SubDialog::EditEvent {
            index: idx,
            kind,
            title,
            orig_tecla,
            captured_vk: None,
            capturing_key: false,
            tecla_in,
            estado,
            mouse,
            x_in,
            y_in,
            x2_in,
            y2_in,
            duracao_in,
            passos_in,
            botao_in,
            ate,
            timeout_in,
            ao_estourar,
            t_in,
            _subs: subs,
        });
        cx.notify();
    }

    fn open_insert_kind(&mut self, cx: &mut Context<Self>) {
        self.sub_dialog = Some(SubDialog::InsertKind {
            kind: InsertKind::Tecla,
        });
        self.sub_needs_focus = true;
        cx.notify();
    }

    fn open_insert_details(
        &mut self,
        kind: InsertKind,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let after = self.selected.iter().copied().max();
        let t0 = match after.and_then(|i| self.events.get(i)) {
            Some(e) => e.get("t").and_then(as_f64).unwrap_or(0.0) + 0.1,
            None => {
                self.events
                    .last()
                    .and_then(|e| e.get("t").and_then(as_f64))
                    .unwrap_or(0.0)
                    + 0.5
            }
        };
        let t_str = fmt_g((t0 * 100.0).round() / 100.0).replace('.', ",");
        let t_help = match after {
            None => "Sem evento marcado: entra no fim.".into(),
            Some(i) => format!("Logo depois do evento {}.", i + 1),
        };
        let tecla_in = cx.new(|cx| InputState::new(window, cx));
        let intervalo_in = cx.new(|cx| InputState::new(window, cx).default_value("0,08"));
        let x_in = cx.new(|cx| InputState::new(window, cx));
        let y_in = cx.new(|cx| InputState::new(window, cx));
        let botao_in = cx.new(|cx| InputState::new(window, cx));
        let passos_in = cx.new(|cx| InputState::new(window, cx).default_value("-3"));
        let t_in = cx.new(|cx| InputState::new(window, cx).default_value(t_str));

        let mut subs = Vec::new();
        subs.push(
            cx.subscribe_in(&tecla_in, window, |this, _, ev: &InputEvent, _, _| {
                if matches!(ev, InputEvent::Change)
                    && let Some(SubDialog::InsertDetails {
                        captured_vk,
                        capturing_key,
                        ..
                    }) = &mut this.sub_dialog
                    && !*capturing_key
                {
                    *captured_vk = None;
                }
            }),
        );
        for inp in [
            &tecla_in,
            &intervalo_in,
            &x_in,
            &y_in,
            &botao_in,
            &passos_in,
            &t_in,
        ] {
            subs.push(
                cx.subscribe_in(inp, window, |this, _, ev: &InputEvent, window, cx| {
                    if let InputEvent::PressEnter { .. } = ev {
                        this.submit_sub_dialog(window, cx);
                    }
                }),
            );
        }

        match kind {
            InsertKind::Tecla => tecla_in.update(cx, |i, cx| i.focus(window, cx)),
            InsertKind::Clique => x_in.update(cx, |i, cx| i.focus(window, cx)),
            InsertKind::Roda => passos_in.update(cx, |i, cx| i.focus(window, cx)),
        }

        self.sub_dialog = Some(SubDialog::InsertDetails {
            kind,
            after,
            captured_vk: None,
            capturing_key: false,
            tecla_in,
            modo: KeyInsertMode::ApertarSoltar,
            intervalo_in,
            mouse: MouseSide::Esquerdo,
            x_in,
            y_in,
            botao_in,
            passos_in,
            t_in,
            t_help,
            _subs: subs,
        });
        cx.notify();
    }

    fn open_insert_wait(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(&idx) = self.selected.iter().min() else {
            self.aviso = "Selecione o evento ANTES do qual a espera entra.".into();
            cx.notify();
            return;
        };
        let val_in = cx.new(|cx| InputState::new(window, cx).default_value("2"));
        val_in.update(cx, |i, cx| {
            i.focus(window, cx);
            i.select_all(window, cx);
        });
        let sub = cx.subscribe_in(&val_in, window, |this, _, ev: &InputEvent, window, cx| {
            if let InputEvent::PressEnter { .. } = ev {
                this.submit_sub_dialog(window, cx);
            }
        });
        self.sub_dialog = Some(SubDialog::InsertWait {
            index: idx,
            val_in,
            _sub: sub,
        });
        cx.notify();
    }

    fn open_adjust_time(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(&idx) = self.selected.iter().min() else {
            self.aviso = "Selecione o evento a ajustar.".into();
            cx.notify();
            return;
        };
        let init = self
            .lines
            .get(idx)
            .map_or_else(|| "0".into(), |l| trim_trailing_zeros(&l.t));
        let val_in = cx.new(|cx| InputState::new(window, cx).default_value(init));
        val_in.update(cx, |i, cx| {
            i.focus(window, cx);
            i.select_all(window, cx);
        });
        let sub = cx.subscribe_in(&val_in, window, |this, _, ev: &InputEvent, window, cx| {
            if let InputEvent::PressEnter { .. } = ev {
                this.submit_sub_dialog(window, cx);
            }
        });
        self.sub_dialog = Some(SubDialog::AdjustTime {
            index: idx,
            val_in,
            _sub: sub,
        });
        cx.notify();
    }

    fn open_shorten_waits(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let acima_in = cx.new(|cx| InputState::new(window, cx).default_value("5"));
        let para_in = cx.new(|cx| InputState::new(window, cx).default_value("1"));
        acima_in.update(cx, |i, cx| {
            i.focus(window, cx);
            i.select_all(window, cx);
        });
        let s1 = cx.subscribe_in(&acima_in, window, |this, _, ev: &InputEvent, window, cx| {
            if let InputEvent::PressEnter { .. } = ev {
                this.submit_sub_dialog(window, cx);
            }
        });
        let s2 = cx.subscribe_in(&para_in, window, |this, _, ev: &InputEvent, window, cx| {
            if let InputEvent::PressEnter { .. } = ev {
                this.submit_sub_dialog(window, cx);
            }
        });
        self.sub_dialog = Some(SubDialog::ShortenWaits {
            acima_in,
            para_in,
            _subs: vec![s1, s2],
        });
        cx.notify();
    }

    fn open_edit_wait_before(&mut self, idx: usize, window: &mut Window, cx: &mut Context<Self>) {
        let init = self
            .lines
            .get(idx)
            .map_or_else(|| "0".into(), |l| l.espera.replace('.', ","));
        let wait_in = cx.new(|cx| InputState::new(window, cx).default_value(init));
        wait_in.update(cx, |i, cx| {
            i.focus(window, cx);
            i.select_all(window, cx);
        });
        let sub = cx.subscribe_in(&wait_in, window, |this, _, ev: &InputEvent, window, cx| {
            if let InputEvent::PressEnter { .. } = ev {
                this.submit_sub_dialog(window, cx);
            }
        });
        self.sub_dialog = Some(SubDialog::EditWaitBefore {
            index: idx,
            wait_in,
            deslocar: true,
            _sub: sub,
        });
        cx.notify();
    }

    fn open_insert_marker(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let pos = self
            .selected
            .iter()
            .copied()
            .min()
            .unwrap_or(self.events.len());
        let first_btn = self.botoes.first().cloned().unwrap_or_default();
        let botao_in = cx.new(|cx| InputState::new(window, cx).default_value(first_btn));
        let timeout_in = cx.new(|cx| InputState::new(window, cx).default_value("30"));
        botao_in.update(cx, |i, cx| i.focus(window, cx));
        let s1 = cx.subscribe_in(&botao_in, window, |this, _, ev: &InputEvent, window, cx| {
            if let InputEvent::PressEnter { .. } = ev {
                this.submit_sub_dialog(window, cx);
            }
        });
        let s2 = cx.subscribe_in(
            &timeout_in,
            window,
            |this, _, ev: &InputEvent, window, cx| {
                if let InputEvent::PressEnter { .. } = ev {
                    this.submit_sub_dialog(window, cx);
                }
            },
        );
        self.sub_dialog = Some(SubDialog::InsertMarker {
            pos,
            botao_in,
            ate: MarkerAte::Aparecer,
            timeout_in,
            ao_estourar: MarkerEstourar::Avisar,
            _subs: vec![s1, s2],
        });
        cx.notify();
    }

    fn open_confirm_trim(&mut self, before: bool, cx: &mut Context<Self>) {
        if self.selected.is_empty() {
            self.aviso = "Selecione um evento.".into();
            cx.notify();
            return;
        }
        let (index, count) = if before {
            let first = *self.selected.iter().min().unwrap_or(&0);
            (first, first)
        } else {
            let last = *self.selected.iter().max().unwrap_or(&0);
            (
                last,
                self.events.len().saturating_sub(1).saturating_sub(last),
            )
        };
        if count == 0 {
            self.aviso = if before {
                "Selecione um evento que não seja o primeiro.".into()
            } else {
                "Selecione um evento que não seja o último.".into()
            };
            cx.notify();
            return;
        }
        self.sub_dialog = Some(SubDialog::ConfirmTrim {
            before,
            index,
            count,
        });
        self.sub_needs_focus = true;
        cx.notify();
    }

    fn open_tail_wait(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let init = fmt_g(self.cauda);
        let val_in = cx.new(|cx| InputState::new(window, cx).default_value(init));
        val_in.update(cx, |i, cx| {
            i.focus(window, cx);
            i.select_all(window, cx);
        });
        let sub = cx.subscribe_in(&val_in, window, |this, _, ev: &InputEvent, window, cx| {
            if let InputEvent::PressEnter { .. } = ev {
                this.submit_sub_dialog(window, cx);
            }
        });
        self.sub_dialog = Some(SubDialog::TailWait { val_in, _sub: sub });
        cx.notify();
    }

    // ---------- Submitting Sub-Dialogs ----------

    fn submit_sub_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(dlg) = self.sub_dialog.take() else {
            return;
        };
        let result: Result<(), String> = (|| match dlg {
            SubDialog::EditEvent {
                index,
                kind,
                orig_tecla,
                captured_vk,
                tecla_in,
                estado,
                mouse,
                x_in,
                y_in,
                x2_in,
                y2_in,
                duracao_in,
                passos_in,
                botao_in,
                ate,
                timeout_in,
                ao_estourar,
                t_in,
                ..
            } => {
                let mut p = Map::new();
                if let Some(ref r) = self.rect {
                    p.insert("rect".into(), r.clone());
                }
                match kind.as_str() {
                    "tecla" => {
                        let typed = tecla_in.read(cx).value().trim().to_string();
                        if let Some(vk) = captured_vk {
                            p.insert("vk".into(), json!(vk));
                        } else if typed != orig_tecla {
                            p.insert("tecla".into(), json!(typed));
                        }
                        p.insert("estado".into(), json!(estado.as_str()));
                    }
                    "clique" | "arrasto" => {
                        p.insert("mouse".into(), json!(mouse.as_str()));
                        p.insert(
                            "x".into(),
                            json!(parse_pt_number(&x_in.read(cx).value())?.round() as i64),
                        );
                        p.insert(
                            "y".into(),
                            json!(parse_pt_number(&y_in.read(cx).value())?.round() as i64),
                        );
                        if kind == "arrasto" {
                            p.insert(
                                "x2".into(),
                                json!(parse_pt_number(&x2_in.read(cx).value())?.round() as i64),
                            );
                            p.insert(
                                "y2".into(),
                                json!(parse_pt_number(&y2_in.read(cx).value())?.round() as i64),
                            );
                        }
                        p.insert(
                            "duracao".into(),
                            json!(parse_pt_number(&duracao_in.read(cx).value())?),
                        );
                        p.insert("botao".into(), json!(botao_in.read(cx).value().to_string()));
                    }
                    "roda" => {
                        p.insert(
                            "passos".into(),
                            json!(parse_pt_number(&passos_in.read(cx).value())?.round() as i64),
                        );
                        p.insert(
                            "x".into(),
                            json!(parse_pt_number(&x_in.read(cx).value())?.round() as i64),
                        );
                        p.insert(
                            "y".into(),
                            json!(parse_pt_number(&y_in.read(cx).value())?.round() as i64),
                        );
                        p.insert(
                            "duracao".into(),
                            json!(parse_pt_number(&duracao_in.read(cx).value())?),
                        );
                    }
                    "aguardar" => {
                        p.insert("botao".into(), json!(botao_in.read(cx).value().to_string()));
                        p.insert("ate".into(), json!(ate.as_str()));
                        p.insert(
                            "timeout".into(),
                            json!(parse_pt_number(&timeout_in.read(cx).value())?),
                        );
                        p.insert("ao_estourar".into(), json!(ao_estourar.as_str()));
                    }
                    _ => {}
                }
                p.insert("t".into(), json!(parse_pt_number(&t_in.read(cx).value())?));
                self.run_op(
                    EditorOp::Edit {
                        index,
                        payload: Value::Object(p),
                    },
                    cx,
                );
                Ok(())
            }
            SubDialog::InsertKind { kind } => {
                self.open_insert_details(kind, window, cx);
                Ok(())
            }
            SubDialog::InsertDetails {
                kind,
                after,
                captured_vk,
                tecla_in,
                modo,
                intervalo_in,
                mouse,
                x_in,
                y_in,
                botao_in,
                passos_in,
                t_in,
                ..
            } => {
                let mut p = Map::new();
                if let Some(ref r) = self.rect {
                    p.insert("rect".into(), r.clone());
                }
                p.insert("t".into(), json!(parse_pt_number(&t_in.read(cx).value())?));
                match kind {
                    InsertKind::Tecla => {
                        p.insert("tipo".into(), json!("tecla"));
                        if let Some(vk) = captured_vk {
                            p.insert("vk".into(), json!(vk));
                        } else {
                            p.insert("tecla".into(), json!(tecla_in.read(cx).value().to_string()));
                        }
                        p.insert("modo".into(), json!(modo.as_str()));
                        p.insert(
                            "intervalo".into(),
                            json!(parse_pt_number(&intervalo_in.read(cx).value())?),
                        );
                    }
                    InsertKind::Clique => {
                        p.insert("tipo".into(), json!("clique"));
                        p.insert("mouse".into(), json!(mouse.as_str()));
                        p.insert(
                            "x".into(),
                            json!(parse_pt_number(&x_in.read(cx).value())?.round() as i64),
                        );
                        p.insert(
                            "y".into(),
                            json!(parse_pt_number(&y_in.read(cx).value())?.round() as i64),
                        );
                        p.insert("botao".into(), json!(botao_in.read(cx).value().to_string()));
                    }
                    InsertKind::Roda => {
                        p.insert("tipo".into(), json!("roda"));
                        p.insert(
                            "passos".into(),
                            json!(parse_pt_number(&passos_in.read(cx).value())?.round() as i64),
                        );
                        p.insert(
                            "x".into(),
                            json!(parse_pt_number(&x_in.read(cx).value())?.round() as i64),
                        );
                        p.insert(
                            "y".into(),
                            json!(parse_pt_number(&y_in.read(cx).value())?.round() as i64),
                        );
                    }
                }
                self.run_op(
                    EditorOp::Insert {
                        after,
                        payload: Value::Object(p),
                    },
                    cx,
                );
                Ok(())
            }
            SubDialog::InsertWait { index, val_in, .. } => {
                let v = parse_pt_number(&val_in.read(cx).value())?;
                self.run_op(EditorOp::Shift { index, delta: v }, cx);
                Ok(())
            }
            SubDialog::AdjustTime { index, val_in, .. } => {
                let v = parse_pt_number(&val_in.read(cx).value())?;
                self.run_op(EditorOp::SetTime { index, t: v }, cx);
                Ok(())
            }
            SubDialog::ShortenWaits {
                acima_in, para_in, ..
            } => {
                let acima = parse_pt_number(&acima_in.read(cx).value())?;
                let para = parse_pt_number(&para_in.read(cx).value())?;
                if para >= acima {
                    return Err("O novo valor precisa ser menor que o limite.".into());
                }
                let mut prev = 0.0_f64;
                let mut gaps = Vec::new();
                for ev in &self.events {
                    let t = ev.get("t").and_then(as_f64).unwrap_or(0.0);
                    let g = t - prev;
                    if g > acima {
                        gaps.push(g);
                    }
                    prev = t;
                }
                if gaps.is_empty() {
                    return Err(format!(
                        "Não há esperas acima de {} s.",
                        fmt_g(acima).replace('.', ",")
                    ));
                }
                let max_gap = gaps.iter().copied().fold(0.0_f64, f64::max);
                let body = format!(
                    "{} espera(s) acima de {} s (a maior: {} s) vão para {} s. Continuar?",
                    gaps.len(),
                    fmt_g(acima).replace('.', ","),
                    format!("{max_gap:.1}").replace('.', ","),
                    fmt_g(para).replace('.', ","),
                );
                self.sub_dialog = Some(SubDialog::ConfirmShorten {
                    above: acima,
                    to: para,
                    body,
                });
                self.sub_needs_focus = true;
                cx.notify();
                Ok(())
            }
            SubDialog::ConfirmShorten { above, to, .. } => {
                self.run_op(EditorOp::ShortenWaits { above, to }, cx);
                Ok(())
            }
            SubDialog::EditWaitBefore {
                index,
                wait_in,
                deslocar,
                ..
            } => {
                let v = parse_pt_number(&wait_in.read(cx).value())?;
                self.run_op(
                    EditorOp::SetWait {
                        index,
                        gap: v,
                        shift: deslocar,
                    },
                    cx,
                );
                Ok(())
            }
            SubDialog::InsertMarker {
                pos,
                botao_in,
                ate,
                timeout_in,
                ao_estourar,
                ..
            } => {
                let botao = botao_in.read(cx).value().trim().to_string();
                let timeout = parse_pt_number(&timeout_in.read(cx).value())
                    .map_err(|_| "O tempo máximo precisa ser um número.".to_string())?;
                self.run_op(
                    EditorOp::InsertMarker {
                        index: pos,
                        botao,
                        timeout,
                        ate: ate.as_str().to_string(),
                        ao_estourar: ao_estourar.as_str().to_string(),
                    },
                    cx,
                );
                Ok(())
            }
            SubDialog::ConfirmTrim { before, index, .. } => {
                if before {
                    self.run_op(EditorOp::TrimBefore { index }, cx);
                } else {
                    self.run_op(EditorOp::TrimAfter { index }, cx);
                }
                Ok(())
            }
            SubDialog::TailWait { val_in, .. } => {
                let v = parse_pt_number(&val_in.read(cx).value())?;
                self.cauda = (v.max(0.0) * 1000.0).round() / 1000.0;
                cx.notify();
                Ok(())
            }
            SubDialog::UnsavedClose => {
                if self.save(cx) {
                    self.close_now(cx);
                }
                Ok(())
            }
        })();

        if let Err(e) = result {
            self.aviso = e;
            cx.notify();
        }
        if self.sub_dialog.is_none() {
            self.focus_handle.focus(window, cx);
        }
    }

    fn apply_captured_vk(&mut self, vk: i64, window: &mut Window, cx: &mut Context<Self>) {
        let model = cx.global::<GlobalAppModel>().0.clone();
        let ctx = model.read(cx).ctx.clone();
        let name = {
            let kn = ctx.ports.input.key_name(vk);
            if kn.is_empty() {
                format!("VK_{vk:02X}")
            } else {
                kn
            }
        };
        if let Some(
            SubDialog::EditEvent {
                captured_vk,
                capturing_key,
                tecla_in,
                ..
            }
            | SubDialog::InsertDetails {
                captured_vk,
                capturing_key,
                tecla_in,
                ..
            },
        ) = &mut self.sub_dialog
        {
            *captured_vk = Some(vk);
            *capturing_key = false;
            tecla_in.update(cx, |i, cx| i.set_value(name, window, cx));
        }
        cx.notify();
    }

    fn capture_key_from_event(
        &mut self,
        key: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let is_capturing = matches!(
            self.sub_dialog,
            Some(
                SubDialog::EditEvent {
                    capturing_key: true,
                    ..
                } | SubDialog::InsertDetails {
                    capturing_key: true,
                    ..
                }
            )
        );
        if !is_capturing {
            return false;
        }
        let model = cx.global::<GlobalAppModel>().0.clone();
        let ctx = model.read(cx).ctx.clone();
        let vk = gpui_key_to_vk(key).or_else(|| ctx.ports.input.pressed_keys().into_iter().next());
        let Some(vk) = vk else {
            return true;
        };
        self.apply_captured_vk(vk, window, cx);
        true
    }

    fn capture_modifier_from_event(
        &mut self,
        ev: &ModifiersChangedEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let is_capturing = matches!(
            self.sub_dialog,
            Some(
                SubDialog::EditEvent {
                    capturing_key: true,
                    ..
                } | SubDialog::InsertDetails {
                    capturing_key: true,
                    ..
                }
            )
        );
        if !is_capturing {
            return;
        }
        let model = cx.global::<GlobalAppModel>().0.clone();
        let ctx = model.read(cx).ctx.clone();
        let vk = if ev.modifiers.shift {
            Some(if ctx.ports.input.key_down(0xA1) {
                0xA1
            } else {
                0xA0
            })
        } else if ev.modifiers.control {
            Some(if ctx.ports.input.key_down(0xA3) {
                0xA3
            } else {
                0xA2
            })
        } else if ev.modifiers.alt {
            Some(if ctx.ports.input.key_down(0xA5) {
                0xA5
            } else {
                0xA4
            })
        } else if ev.modifiers.platform {
            Some(if ctx.ports.input.key_down(0x5C) {
                0x5C
            } else {
                0x5B
            })
        } else {
            None
        };
        if let Some(vk) = vk {
            self.apply_captured_vk(vk, window, cx);
        }
    }

    fn render_sub_dialog(
        &mut self,
        window: &mut Window,
        pal: AppPalette,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let dlg = self.sub_dialog.as_ref()?;
        if self.sub_needs_focus {
            self.sub_needs_focus = false;
            self.sub_focus.focus(window, cx);
        }
        let vp = window.viewport_size();
        let max_mw = (vp.width - px(32.0)).max(px(300.0));
        let max_mh = (vp.height - px(32.0)).max(px(220.0));
        let is_ed_marcador = matches!(
            dlg,
            SubDialog::EditEvent { .. }
                | SubDialog::InsertKind { .. }
                | SubDialog::InsertDetails { .. }
                | SubDialog::ShortenWaits { .. }
                | SubDialog::EditWaitBefore { .. }
                | SubDialog::InsertMarker { .. }
        );
        let cur_select_open = self.sub_select_open;

        let field_wrap = |label: &str, control: AnyElement, help: Option<&str>| {
            let mut d = div()
                .flex()
                .flex_col()
                .gap(px(4.0))
                .mt(px(8.0))
                .mb(px(8.0))
                .child(
                    div()
                        .text_size(px(13.0))
                        .text_color(pal.suave)
                        .child(label.to_string()),
                )
                .child(control);
            if let Some(h) = help {
                d = d.child(
                    div()
                        .text_size(px(12.0))
                        .text_color(pal.mudo)
                        .child(h.to_string()),
                );
            }
            d
        };

        let render_sub_select =
            |id_key: &'static str,
             current_label: &str,
             options: Vec<(
                String,
                Box<dyn Fn(&mut ScriptEditorModal, &mut gpui_kit::App) + 'static>,
            )>,
             entity: gpui_kit::Entity<ScriptEditorModal>| {
                let open = cur_select_open == Some(id_key);
                let ent_trig = entity.clone();
                let mut wrap = div().relative().w_full().child(
                    div()
                        .id(id_key)
                        .w_full()
                        .h(px(34.0))
                        .px(px(12.0))
                        .py(px(8.0))
                        .bg(pal.campo)
                        .border_1()
                        .border_color(pal.borda)
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(8.0))
                        .text_size(px(13.0))
                        .text_color(pal.texto)
                        .cursor(CursorStyle::PointingHand)
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .on_click(move |_, _, cx| {
                            cx.stop_propagation();
                            ent_trig.update(cx, |this, cx| {
                                this.sub_select_open = if open { None } else { Some(id_key) };
                                cx.notify();
                            });
                        })
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_ellipsis()
                                .child(current_label.to_string()),
                        )
                        .child(div().text_size(px(10.0)).text_color(pal.mudo).child("▾")),
                );
                if open {
                    let mut inner_opts = div().flex().flex_col();
                    for (oi, (opt_label, cb)) in options.into_iter().enumerate() {
                        let is_cur = opt_label == current_label;
                        let ent_opt = entity.clone();
                        inner_opts = inner_opts.child(
                            div()
                                .id((id_key, oi))
                                .px(px(12.0))
                                .py(px(8.0))
                                .text_size(px(13.0))
                                .text_color(if is_cur { pal.acento } else { pal.texto })
                                .cursor(CursorStyle::PointingHand)
                                .hover(move |s| s.bg(pal.botao))
                                .on_click(move |_, _, cx| {
                                    cx.stop_propagation();
                                    ent_opt.update(cx, |this, cx| {
                                        this.sub_select_open = None;
                                        cb(this, cx);
                                        cx.notify();
                                    });
                                })
                                .child(opt_label),
                        );
                    }
                    let menu = div()
                        .min_w(px(220.0))
                        .max_h(px(220.0))
                        .bg(pal.cartao)
                        .border_1()
                        .border_color(pal.borda)
                        .p(px(4.0))
                        .overflow_hidden()
                        .flex()
                        .flex_col()
                        .child(inner_opts.flex_1().min_h_0().overflow_y_scrollbar());
                    wrap = wrap.child(div().absolute().top_full().left_0().mt(px(4.0)).child(
                        deferred_dropdown_with_shadow(
                            false,
                            pal.menu_shadow(),
                            menu.into_any_element(),
                        ),
                    ));
                }
                wrap.into_any_element()
            };

        let render_tecla_row =
            |tecla_in: &Entity<InputState>, capturing_key: bool, cx: &mut Context<Self>| {
                div()
                    .flex()
                    .items_stretch()
                    .gap(px(8.0))
                    .child(div().flex_1().min_w_0().child(styled_input(tecla_in, pal)))
                    .child(
                        btn(
                            "ed-sub-capture",
                            if capturing_key {
                                "Aperte a tecla… (clique para cancelar)"
                            } else {
                                "Capturar"
                            },
                            BtnVariant::Default,
                            BtnSize::Normal,
                            false,
                            pal,
                        )
                        .on_click(cx.listener(|this, _, window, cx| {
                            if let Some(
                                SubDialog::EditEvent { capturing_key, .. }
                                | SubDialog::InsertDetails { capturing_key, .. },
                            ) = &mut this.sub_dialog
                            {
                                *capturing_key = !*capturing_key;
                                if *capturing_key {
                                    this.sub_focus.focus(window, cx);
                                }
                                cx.notify();
                            }
                        })),
                    )
                    .into_any_element()
            };

        let entity = cx.entity().clone();
        let (title, body_text, fields, footer): (
            String,
            Option<String>,
            Vec<AnyElement>,
            AnyElement,
        ) = match dlg {
            SubDialog::EditEvent {
                kind,
                title,
                capturing_key,
                tecla_in,
                estado,
                mouse,
                x_in,
                y_in,
                x2_in,
                y2_in,
                duracao_in,
                passos_in,
                botao_in,
                ate,
                timeout_in,
                ao_estourar,
                t_in,
                ..
            } => {
                let mut fs = Vec::new();
                match kind.as_str() {
                    "tecla" => {
                        let tecla_row = render_tecla_row(tecla_in, *capturing_key, cx);
                        fs.push(
                            field_wrap(
                                "Tecla",
                                tecla_row,
                                Some("Digite o nome (A, 5, F3, Espaço, Shift…) ou use Capturar."),
                            )
                            .into_any_element(),
                        );
                        let cur_label = match estado {
                            KeyEstado::Baixo => "baixo (apertar)",
                            KeyEstado::Cima => "cima (soltar)",
                        };
                        fs.push(
                            field_wrap(
                                "Estado",
                                render_sub_select(
                                    "ed-ev-estado",
                                    cur_label,
                                    vec![
                                        (
                                            "baixo (apertar)".into(),
                                            Box::new(|this, _| {
                                                if let Some(SubDialog::EditEvent {
                                                    estado, ..
                                                }) = &mut this.sub_dialog
                                                {
                                                    *estado = KeyEstado::Baixo;
                                                }
                                            }),
                                        ),
                                        (
                                            "cima (soltar)".into(),
                                            Box::new(|this, _| {
                                                if let Some(SubDialog::EditEvent {
                                                    estado, ..
                                                }) = &mut this.sub_dialog
                                                {
                                                    *estado = KeyEstado::Cima;
                                                }
                                            }),
                                        ),
                                    ],
                                    entity.clone(),
                                ),
                                None,
                            )
                            .into_any_element(),
                        );
                    }
                    "clique" | "arrasto" => {
                        let cur_mouse = match mouse {
                            MouseSide::Esquerdo => "esquerdo",
                            MouseSide::Direito => "direito",
                        };
                        fs.push(
                            field_wrap(
                                "Botão do mouse",
                                render_sub_select(
                                    "ed-ev-mouse",
                                    cur_mouse,
                                    vec![
                                        (
                                            "esquerdo".into(),
                                            Box::new(|this, _| {
                                                if let Some(SubDialog::EditEvent {
                                                    mouse, ..
                                                }) = &mut this.sub_dialog
                                                {
                                                    *mouse = MouseSide::Esquerdo;
                                                }
                                            }),
                                        ),
                                        (
                                            "direito".into(),
                                            Box::new(|this, _| {
                                                if let Some(SubDialog::EditEvent {
                                                    mouse, ..
                                                }) = &mut this.sub_dialog
                                                {
                                                    *mouse = MouseSide::Direito;
                                                }
                                            }),
                                        ),
                                    ],
                                    entity.clone(),
                                ),
                                None,
                            )
                            .into_any_element(),
                        );
                        fs.push(
                            field_wrap("X", styled_input(x_in, pal).into_any_element(), None)
                                .into_any_element(),
                        );
                        fs.push(
                            field_wrap("Y", styled_input(y_in, pal).into_any_element(), None)
                                .into_any_element(),
                        );
                        if kind == "arrasto" {
                            fs.push(
                                field_wrap(
                                    "X final",
                                    styled_input(x2_in, pal).into_any_element(),
                                    None,
                                )
                                .into_any_element(),
                            );
                            fs.push(
                                field_wrap(
                                    "Y final",
                                    styled_input(y2_in, pal).into_any_element(),
                                    None,
                                )
                                .into_any_element(),
                            );
                        }
                        fs.push(
                            field_wrap(
                                "Duração (s)",
                                styled_input(duracao_in, pal).into_any_element(),
                                None,
                            )
                            .into_any_element(),
                        );
                        fs.push(
                            field_wrap(
                                "Nome do botão (opcional)",
                                styled_input(botao_in, pal).into_any_element(),
                                None,
                            )
                            .into_any_element(),
                        );
                    }
                    "roda" => {
                        fs.push(
                            field_wrap(
                                "Passos",
                                styled_input(passos_in, pal).into_any_element(),
                                Some("Positivo = para cima; negativo = para baixo."),
                            )
                            .into_any_element(),
                        );
                        fs.push(
                            field_wrap("X", styled_input(x_in, pal).into_any_element(), None)
                                .into_any_element(),
                        );
                        fs.push(
                            field_wrap("Y", styled_input(y_in, pal).into_any_element(), None)
                                .into_any_element(),
                        );
                        fs.push(
                            field_wrap(
                                "Duração (s)",
                                styled_input(duracao_in, pal).into_any_element(),
                                None,
                            )
                            .into_any_element(),
                        );
                    }
                    "aguardar" => {
                        fs.push(
                            field_wrap(
                                "Botão",
                                styled_input(botao_in, pal).into_any_element(),
                                None,
                            )
                            .into_any_element(),
                        );
                        let cur_ate = match ate {
                            MarkerAte::Aparecer => "aparecer",
                            MarkerAte::Sumir => "sumir",
                        };
                        fs.push(
                            field_wrap(
                                "Esperar até",
                                render_sub_select(
                                    "ed-ev-ate",
                                    cur_ate,
                                    vec![
                                        (
                                            "aparecer".into(),
                                            Box::new(|this, _| {
                                                if let Some(SubDialog::EditEvent { ate, .. }) =
                                                    &mut this.sub_dialog
                                                {
                                                    *ate = MarkerAte::Aparecer;
                                                }
                                            }),
                                        ),
                                        (
                                            "sumir".into(),
                                            Box::new(|this, _| {
                                                if let Some(SubDialog::EditEvent { ate, .. }) =
                                                    &mut this.sub_dialog
                                                {
                                                    *ate = MarkerAte::Sumir;
                                                }
                                            }),
                                        ),
                                    ],
                                    entity.clone(),
                                ),
                                None,
                            )
                            .into_any_element(),
                        );
                        fs.push(
                            field_wrap(
                                "Tempo máximo (s)",
                                styled_input(timeout_in, pal).into_any_element(),
                                None,
                            )
                            .into_any_element(),
                        );
                        let cur_est = match ao_estourar {
                            MarkerEstourar::Avisar => "avisar",
                            MarkerEstourar::Parar => "parar",
                            MarkerEstourar::Pular => "pular",
                        };
                        fs.push(
                            field_wrap(
                                "Se estourar",
                                render_sub_select(
                                    "ed-ev-est",
                                    cur_est,
                                    vec![
                                        (
                                            "avisar".into(),
                                            Box::new(|this, _| {
                                                if let Some(SubDialog::EditEvent {
                                                    ao_estourar,
                                                    ..
                                                }) = &mut this.sub_dialog
                                                {
                                                    *ao_estourar = MarkerEstourar::Avisar;
                                                }
                                            }),
                                        ),
                                        (
                                            "parar".into(),
                                            Box::new(|this, _| {
                                                if let Some(SubDialog::EditEvent {
                                                    ao_estourar,
                                                    ..
                                                }) = &mut this.sub_dialog
                                                {
                                                    *ao_estourar = MarkerEstourar::Parar;
                                                }
                                            }),
                                        ),
                                        (
                                            "pular".into(),
                                            Box::new(|this, _| {
                                                if let Some(SubDialog::EditEvent {
                                                    ao_estourar,
                                                    ..
                                                }) = &mut this.sub_dialog
                                                {
                                                    *ao_estourar = MarkerEstourar::Pular;
                                                }
                                            }),
                                        ),
                                    ],
                                    entity.clone(),
                                ),
                                None,
                            )
                            .into_any_element(),
                        );
                    }
                    _ => {}
                }
                fs.push(
                    field_wrap(
                        "Tempo (s desde o início)",
                        styled_input(t_in, pal).into_any_element(),
                        Some("Mudar o tempo reordena a lista; o evento continua sendo o mesmo."),
                    )
                    .into_any_element(),
                );
                let ftr = div()
                    .flex()
                    .justify_end()
                    .gap(px(10.0))
                    .child(
                        btn(
                            "ed-sub-cancel",
                            "Cancelar",
                            BtnVariant::Default,
                            BtnSize::Normal,
                            false,
                            pal,
                        )
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.sub_dialog = None;
                            this.sub_select_open = None;
                            this.focus_handle.focus(window, cx);
                            cx.notify();
                        })),
                    )
                    .child(
                        btn(
                            "ed-sub-ok",
                            "Aplicar",
                            BtnVariant::Primary,
                            BtnSize::Normal,
                            false,
                            pal,
                        )
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.sub_select_open = None;
                            this.submit_sub_dialog(window, cx);
                        })),
                    )
                    .into_any_element();
                (title.clone(), None, fs, ftr)
            }

            SubDialog::InsertKind { kind } => {
                let cur_kind = match kind {
                    InsertKind::Tecla => "Tecla",
                    InsertKind::Clique => "Clique",
                    InsertKind::Roda => "Roda do mouse",
                };
                let fs = vec![
                    field_wrap(
                        "O que inserir",
                        render_sub_select(
                            "ed-ins-kind",
                            cur_kind,
                            vec![
                                (
                                    "Tecla".into(),
                                    Box::new(|this, _| {
                                        if let Some(SubDialog::InsertKind { kind }) =
                                            &mut this.sub_dialog
                                        {
                                            *kind = InsertKind::Tecla;
                                        }
                                    }),
                                ),
                                (
                                    "Clique".into(),
                                    Box::new(|this, _| {
                                        if let Some(SubDialog::InsertKind { kind }) =
                                            &mut this.sub_dialog
                                        {
                                            *kind = InsertKind::Clique;
                                        }
                                    }),
                                ),
                                (
                                    "Roda do mouse".into(),
                                    Box::new(|this, _| {
                                        if let Some(SubDialog::InsertKind { kind }) =
                                            &mut this.sub_dialog
                                        {
                                            *kind = InsertKind::Roda;
                                        }
                                    }),
                                ),
                            ],
                            entity.clone(),
                        ),
                        None,
                    )
                    .into_any_element(),
                ];
                let ftr = div()
                    .flex()
                    .justify_end()
                    .gap(px(10.0))
                    .child(
                        btn(
                            "ed-sub-cancel",
                            "Cancelar",
                            BtnVariant::Default,
                            BtnSize::Normal,
                            false,
                            pal,
                        )
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.sub_dialog = None;
                            this.sub_select_open = None;
                            this.focus_handle.focus(window, cx);
                            cx.notify();
                        })),
                    )
                    .child(
                        btn(
                            "ed-sub-ok",
                            "Continuar",
                            BtnVariant::Primary,
                            BtnSize::Normal,
                            false,
                            pal,
                        )
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.sub_select_open = None;
                            this.submit_sub_dialog(window, cx);
                        })),
                    )
                    .into_any_element();
                (
                    "Inserir evento".into(),
                    Some("Escolha o tipo; na próxima janela você preenche os detalhes.".into()),
                    fs,
                    ftr,
                )
            }

            SubDialog::InsertDetails {
                kind,
                capturing_key,
                tecla_in,
                modo,
                intervalo_in,
                mouse,
                x_in,
                y_in,
                botao_in,
                passos_in,
                t_in,
                t_help,
                ..
            } => {
                let mut fs = Vec::new();
                let title = match kind {
                    InsertKind::Tecla => {
                        let tecla_row = render_tecla_row(tecla_in, *capturing_key, cx);
                        fs.push(
                            field_wrap(
                                "Tecla",
                                tecla_row,
                                Some("Digite o nome (A, 5, F3, Espaço, Shift…) ou use Capturar."),
                            )
                            .into_any_element(),
                        );
                        let cur_modo = match modo {
                            KeyInsertMode::ApertarSoltar => "apertar e soltar",
                            KeyInsertMode::Apertar => "só apertar",
                            KeyInsertMode::Soltar => "só soltar",
                        };
                        fs.push(
                            field_wrap(
                                "Ação",
                                render_sub_select(
                                    "ed-ins-modo",
                                    cur_modo,
                                    vec![
                                        (
                                            "apertar e soltar".into(),
                                            Box::new(|this, _| {
                                                if let Some(SubDialog::InsertDetails {
                                                    modo, ..
                                                }) = &mut this.sub_dialog
                                                {
                                                    *modo = KeyInsertMode::ApertarSoltar;
                                                }
                                            }),
                                        ),
                                        (
                                            "só apertar".into(),
                                            Box::new(|this, _| {
                                                if let Some(SubDialog::InsertDetails {
                                                    modo, ..
                                                }) = &mut this.sub_dialog
                                                {
                                                    *modo = KeyInsertMode::Apertar;
                                                }
                                            }),
                                        ),
                                        (
                                            "só soltar".into(),
                                            Box::new(|this, _| {
                                                if let Some(SubDialog::InsertDetails {
                                                    modo, ..
                                                }) = &mut this.sub_dialog
                                                {
                                                    *modo = KeyInsertMode::Soltar;
                                                }
                                            }),
                                        ),
                                    ],
                                    entity.clone(),
                                ),
                                None,
                            )
                            .into_any_element(),
                        );
                        fs.push(
                            field_wrap(
                                "Tempo apertada (s)",
                                styled_input(intervalo_in, pal).into_any_element(),
                                None,
                            )
                            .into_any_element(),
                        );
                        "Inserir tecla"
                    }
                    InsertKind::Clique => {
                        let cur_mouse = match mouse {
                            MouseSide::Esquerdo => "esquerdo",
                            MouseSide::Direito => "direito",
                        };
                        fs.push(
                            field_wrap(
                                "Botão do mouse",
                                render_sub_select(
                                    "ed-ins-mouse",
                                    cur_mouse,
                                    vec![
                                        (
                                            "esquerdo".into(),
                                            Box::new(|this, _| {
                                                if let Some(SubDialog::InsertDetails {
                                                    mouse,
                                                    ..
                                                }) = &mut this.sub_dialog
                                                {
                                                    *mouse = MouseSide::Esquerdo;
                                                }
                                            }),
                                        ),
                                        (
                                            "direito".into(),
                                            Box::new(|this, _| {
                                                if let Some(SubDialog::InsertDetails {
                                                    mouse,
                                                    ..
                                                }) = &mut this.sub_dialog
                                                {
                                                    *mouse = MouseSide::Direito;
                                                }
                                            }),
                                        ),
                                    ],
                                    entity.clone(),
                                ),
                                None,
                            )
                            .into_any_element(),
                        );
                        fs.push(
                            field_wrap("X", styled_input(x_in, pal).into_any_element(), None)
                                .into_any_element(),
                        );
                        fs.push(
                            field_wrap("Y", styled_input(y_in, pal).into_any_element(), None)
                                .into_any_element(),
                        );
                        fs.push(
                            field_wrap(
                                "Nome do botão (opcional)",
                                styled_input(botao_in, pal).into_any_element(),
                                None,
                            )
                            .into_any_element(),
                        );
                        "Inserir clique"
                    }
                    InsertKind::Roda => {
                        fs.push(
                            field_wrap(
                                "Passos",
                                styled_input(passos_in, pal).into_any_element(),
                                Some("Positivo = para cima; negativo = para baixo."),
                            )
                            .into_any_element(),
                        );
                        fs.push(
                            field_wrap("X", styled_input(x_in, pal).into_any_element(), None)
                                .into_any_element(),
                        );
                        fs.push(
                            field_wrap("Y", styled_input(y_in, pal).into_any_element(), None)
                                .into_any_element(),
                        );
                        "Inserir roda do mouse"
                    }
                };
                fs.push(
                    field_wrap(
                        "Tempo (s desde o início)",
                        styled_input(t_in, pal).into_any_element(),
                        Some(t_help.as_str()),
                    )
                    .into_any_element(),
                );
                let ftr = div()
                    .flex()
                    .justify_end()
                    .gap(px(10.0))
                    .child(
                        btn(
                            "ed-sub-cancel",
                            "Cancelar",
                            BtnVariant::Default,
                            BtnSize::Normal,
                            false,
                            pal,
                        )
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.sub_dialog = None;
                            this.sub_select_open = None;
                            this.focus_handle.focus(window, cx);
                            cx.notify();
                        })),
                    )
                    .child(
                        btn(
                            "ed-sub-ok",
                            "Inserir",
                            BtnVariant::Primary,
                            BtnSize::Normal,
                            false,
                            pal,
                        )
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.sub_select_open = None;
                            this.submit_sub_dialog(window, cx);
                        })),
                    )
                    .into_any_element();
                (title.into(), None, fs, ftr)
            }

            SubDialog::InsertWait { val_in, .. } => {
                let fs = vec![styled_input(val_in, pal).into_any_element()];
                let ftr = div()
                    .flex()
                    .justify_end()
                    .gap(px(10.0))
                    .mt(px(16.0))
                    .child(
                        btn(
                            "ed-sub-cancel",
                            "Cancelar",
                            BtnVariant::Default,
                            BtnSize::Normal,
                            false,
                            pal,
                        )
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.sub_dialog = None;
                            this.focus_handle.focus(window, cx);
                            cx.notify();
                        })),
                    )
                    .child(
                        btn(
                            "ed-sub-ok",
                            "OK",
                            BtnVariant::Primary,
                            BtnSize::Normal,
                            false,
                            pal,
                        )
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.submit_sub_dialog(window, cx);
                        })),
                    )
                    .into_any_element();
                (
                        "Inserir espera".into(),
                        Some("Segundos de espera a inserir antes do evento selecionado (negativo encurta a pausa):".into()),
                        fs,
                        ftr,
                    )
            }

            SubDialog::AdjustTime { index, val_in, .. } => {
                let fs = vec![styled_input(val_in, pal).into_any_element()];
                let ftr = div()
                    .flex()
                    .justify_end()
                    .gap(px(10.0))
                    .mt(px(16.0))
                    .child(
                        btn(
                            "ed-sub-cancel",
                            "Cancelar",
                            BtnVariant::Default,
                            BtnSize::Normal,
                            false,
                            pal,
                        )
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.sub_dialog = None;
                            this.focus_handle.focus(window, cx);
                            cx.notify();
                        })),
                    )
                    .child(
                        btn(
                            "ed-sub-ok",
                            "OK",
                            BtnVariant::Primary,
                            BtnSize::Normal,
                            false,
                            pal,
                        )
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.submit_sub_dialog(window, cx);
                        })),
                    )
                    .into_any_element();
                (
                    "Ajustar tempo".into(),
                    Some(format!(
                        "Novo instante do evento {} (segundos desde o início):",
                        index + 1
                    )),
                    fs,
                    ftr,
                )
            }

            SubDialog::ShortenWaits {
                acima_in, para_in, ..
            } => {
                let fs = vec![
                    field_wrap(
                        "Esperas acima de (s)",
                        styled_input(acima_in, pal).into_any_element(),
                        None,
                    )
                    .into_any_element(),
                    field_wrap(
                        "Passam a durar (s)",
                        styled_input(para_in, pal).into_any_element(),
                        None,
                    )
                    .into_any_element(),
                ];
                let ftr = div()
                    .flex()
                    .justify_end()
                    .gap(px(10.0))
                    .child(
                        btn(
                            "ed-sub-cancel",
                            "Cancelar",
                            BtnVariant::Default,
                            BtnSize::Normal,
                            false,
                            pal,
                        )
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.sub_dialog = None;
                            this.sub_select_open = None;
                            this.focus_handle.focus(window, cx);
                            cx.notify();
                        })),
                    )
                    .child(
                        btn(
                            "ed-sub-ok",
                            "Encurtar",
                            BtnVariant::Primary,
                            BtnSize::Normal,
                            false,
                            pal,
                        )
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.sub_select_open = None;
                            this.submit_sub_dialog(window, cx);
                        })),
                    )
                    .into_any_element();
                (
                        "Encurtar esperas longas".into(),
                        Some("Toda espera maior que o limite passa a durar o novo valor; o resto do script acompanha.".into()),
                        fs,
                        ftr,
                    )
            }

            SubDialog::ConfirmShorten { body, .. } => {
                let ftr = div()
                    .flex()
                    .justify_end()
                    .gap(px(10.0))
                    .child(
                        btn(
                            "ed-sub-cancel",
                            "Cancelar",
                            BtnVariant::Default,
                            BtnSize::Normal,
                            false,
                            pal,
                        )
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.sub_dialog = None;
                            this.focus_handle.focus(window, cx);
                            cx.notify();
                        })),
                    )
                    .child(
                        btn(
                            "ed-sub-ok",
                            "Encurtar",
                            BtnVariant::Primary,
                            BtnSize::Normal,
                            false,
                            pal,
                        )
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.submit_sub_dialog(window, cx);
                        })),
                    )
                    .into_any_element();
                ("Encurtar esperas".into(), Some(body.clone()), vec![], ftr)
            }

            SubDialog::EditWaitBefore {
                index,
                wait_in,
                deslocar,
                ..
            } => {
                let cur_deslocar = *deslocar;
                let ent = entity.clone();
                let check_row = div()
                    .flex()
                    .flex_col()
                    .gap(px(4.0))
                    .my(px(6.0))
                    .child(
                        div()
                            .id("ed-wait-shift-toggle")
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .cursor(CursorStyle::PointingHand)
                            .on_click(move |_, _, cx| {
                                ent.update(cx, |this, cx| {
                                    if let Some(SubDialog::EditWaitBefore { deslocar, .. }) =
                                        &mut this.sub_dialog
                                    {
                                        *deslocar = !*deslocar;
                                        cx.notify();
                                    }
                                });
                            })
                            .child(
                                div()
                                    .size(px(16.0))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .border_1()
                                    .border_color(if cur_deslocar { pal.acento } else { pal.borda })
                                    .bg(if cur_deslocar { pal.acento } else { pal.campo })
                                    .text_size(px(11.0))
                                    .text_color(pal.sobre_acento)
                                    .child(if cur_deslocar { "✓" } else { "" }),
                            )
                            .child(
                                div()
                                    .text_size(px(13.0))
                                    .text_color(pal.suave)
                                    .child("Mover os eventos seguintes junto"),
                            ),
                    )
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(pal.mudo)
                            .child("Desmarcado: só este evento muda de lugar."),
                    )
                    .into_any_element();
                let fs = vec![
                    field_wrap(
                        "Espera (s)",
                        styled_input(wait_in, pal).into_any_element(),
                        None,
                    )
                    .into_any_element(),
                    check_row,
                ];
                let ftr = div()
                    .flex()
                    .justify_end()
                    .gap(px(10.0))
                    .mt(px(12.0))
                    .child(
                        btn(
                            "ed-sub-cancel",
                            "Cancelar",
                            BtnVariant::Default,
                            BtnSize::Normal,
                            false,
                            pal,
                        )
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.sub_dialog = None;
                            this.focus_handle.focus(window, cx);
                            cx.notify();
                        })),
                    )
                    .child(
                        btn(
                            "ed-sub-ok",
                            "Aplicar",
                            BtnVariant::Primary,
                            BtnSize::Normal,
                            false,
                            pal,
                        )
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.submit_sub_dialog(window, cx);
                        })),
                    )
                    .into_any_element();
                (
                        format!("Espera antes do evento {}", index + 1),
                        Some("Quanto tempo o evento fica esperando depois do anterior (o primeiro conta desde o início).".into()),
                        fs,
                        ftr,
                    )
            }

            SubDialog::InsertMarker {
                botao_in,
                ate,
                timeout_in,
                ao_estourar,
                ..
            } => {
                let mut fs = Vec::new();
                let mut btn_col = div()
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .child(styled_input(botao_in, pal));
                if !self.botoes.is_empty() {
                    let mut chips = div()
                        .flex()
                        .flex_wrap()
                        .gap(px(4.0))
                        .max_h(px(76.0))
                        .overflow_y_scrollbar();
                    for (bi, bname) in self.botoes.iter().enumerate() {
                        let bn = bname.clone();
                        let b_in = botao_in.clone();
                        chips = chips.child(
                            div()
                                .id(("ed-mk-chip", bi))
                                .px(px(8.0))
                                .py(px(3.0))
                                .bg(pal.botao)
                                .border_1()
                                .border_color(pal.borda)
                                .text_size(px(11.5))
                                .text_color(pal.suave)
                                .cursor(CursorStyle::PointingHand)
                                .hover(move |s| s.border_color(pal.acento).text_color(pal.texto))
                                .on_click(move |_, window, cx| {
                                    let val = bn.clone();
                                    b_in.update(cx, |i, cx| i.set_value(val, window, cx));
                                })
                                .child(bname.clone()),
                        );
                    }
                    btn_col = btn_col.child(chips);
                }
                fs.push(field_wrap("Botão", btn_col.into_any_element(), None).into_any_element());
                let cur_ate = match ate {
                    MarkerAte::Aparecer => "aparecer",
                    MarkerAte::Sumir => "sumir",
                };
                fs.push(
                    field_wrap(
                        "Esperar até",
                        render_sub_select(
                            "ed-mk-ate",
                            cur_ate,
                            vec![
                                (
                                    "aparecer".into(),
                                    Box::new(|this, _| {
                                        if let Some(SubDialog::InsertMarker { ate, .. }) =
                                            &mut this.sub_dialog
                                        {
                                            *ate = MarkerAte::Aparecer;
                                        }
                                    }),
                                ),
                                (
                                    "sumir".into(),
                                    Box::new(|this, _| {
                                        if let Some(SubDialog::InsertMarker { ate, .. }) =
                                            &mut this.sub_dialog
                                        {
                                            *ate = MarkerAte::Sumir;
                                        }
                                    }),
                                ),
                            ],
                            entity.clone(),
                        ),
                        None,
                    )
                    .into_any_element(),
                );
                fs.push(
                    field_wrap(
                        "Tempo máximo (s)",
                        styled_input(timeout_in, pal).into_any_element(),
                        None,
                    )
                    .into_any_element(),
                );
                let cur_est = match ao_estourar {
                    MarkerEstourar::Avisar => "avisar",
                    MarkerEstourar::Parar => "parar",
                    MarkerEstourar::Pular => "pular",
                };
                fs.push(
                    field_wrap(
                        "Se estourar",
                        render_sub_select(
                            "ed-mk-est",
                            cur_est,
                            vec![
                                (
                                    "avisar".into(),
                                    Box::new(|this, _| {
                                        if let Some(SubDialog::InsertMarker {
                                            ao_estourar, ..
                                        }) = &mut this.sub_dialog
                                        {
                                            *ao_estourar = MarkerEstourar::Avisar;
                                        }
                                    }),
                                ),
                                (
                                    "parar".into(),
                                    Box::new(|this, _| {
                                        if let Some(SubDialog::InsertMarker {
                                            ao_estourar, ..
                                        }) = &mut this.sub_dialog
                                        {
                                            *ao_estourar = MarkerEstourar::Parar;
                                        }
                                    }),
                                ),
                                (
                                    "pular".into(),
                                    Box::new(|this, _| {
                                        if let Some(SubDialog::InsertMarker {
                                            ao_estourar, ..
                                        }) = &mut this.sub_dialog
                                        {
                                            *ao_estourar = MarkerEstourar::Pular;
                                        }
                                    }),
                                ),
                            ],
                            entity.clone(),
                        ),
                        None,
                    )
                    .into_any_element(),
                );
                fs.push(
                    div()
                        .mb(px(16.0))
                        .text_size(px(12.0))
                        .line_height(relative(1.5))
                        .text_color(pal.mudo)
                        .child("avisar = alerta e segue · parar = encerra · pular = só segue")
                        .into_any_element(),
                );
                let ftr = div()
                    .flex()
                    .justify_end()
                    .gap(px(10.0))
                    .child(
                        btn(
                            "ed-sub-cancel",
                            "Cancelar",
                            BtnVariant::Default,
                            BtnSize::Normal,
                            false,
                            pal,
                        )
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.sub_dialog = None;
                            this.sub_select_open = None;
                            this.focus_handle.focus(window, cx);
                            cx.notify();
                        })),
                    )
                    .child(
                        btn(
                            "ed-sub-ok",
                            "Inserir",
                            BtnVariant::Primary,
                            BtnSize::Normal,
                            false,
                            pal,
                        )
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.sub_select_open = None;
                            this.submit_sub_dialog(window, cx);
                        })),
                    )
                    .into_any_element();
                (
                        "Marcador de verificação".into(),
                        Some("A reprodução espera aqui até a condição acontecer (o tempo gasto não atrapalha o ritmo do resto).".into()),
                        fs,
                        ftr,
                    )
            }

            SubDialog::ConfirmTrim { before, count, .. } => {
                let body = format!(
                    "Apagar os {count} evento(s) {} do selecionado?",
                    if *before { "antes" } else { "depois" }
                );
                let ftr = div()
                    .flex()
                    .justify_end()
                    .gap(px(10.0))
                    .child(
                        btn(
                            "ed-sub-cancel",
                            "Cancelar",
                            BtnVariant::Default,
                            BtnSize::Normal,
                            false,
                            pal,
                        )
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.sub_dialog = None;
                            this.focus_handle.focus(window, cx);
                            cx.notify();
                        })),
                    )
                    .child(
                        btn(
                            "ed-sub-ok",
                            "Apagar",
                            BtnVariant::Danger,
                            BtnSize::Normal,
                            false,
                            pal,
                        )
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.submit_sub_dialog(window, cx);
                        })),
                    )
                    .into_any_element();
                ("Cortar".into(), Some(body), vec![], ftr)
            }

            SubDialog::TailWait { val_in, .. } => {
                let fs = vec![styled_input(val_in, pal).into_any_element()];
                let ftr = div()
                    .flex()
                    .justify_end()
                    .gap(px(10.0))
                    .mt(px(16.0))
                    .child(
                        btn(
                            "ed-sub-cancel",
                            "Cancelar",
                            BtnVariant::Default,
                            BtnSize::Normal,
                            false,
                            pal,
                        )
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.sub_dialog = None;
                            this.focus_handle.focus(window, cx);
                            cx.notify();
                        })),
                    )
                    .child(
                        btn(
                            "ed-sub-ok",
                            "OK",
                            BtnVariant::Primary,
                            BtnSize::Normal,
                            false,
                            pal,
                        )
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.submit_sub_dialog(window, cx);
                        })),
                    )
                    .into_any_element();
                (
                        "Espera final".into(),
                        Some("Segundos que a reprodução espera DEPOIS da última ação antes de recomeçar o loop (ex.: se o jogo só termina 3 min depois do último clique):".into()),
                        fs,
                        ftr,
                    )
            }

            SubDialog::UnsavedClose => {
                let ftr = div()
                    .flex()
                    .justify_end()
                    .gap(px(10.0))
                    .child(
                        btn(
                            "ed-unsaved-cont",
                            "Continuar editando",
                            BtnVariant::Default,
                            BtnSize::Normal,
                            false,
                            pal,
                        )
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.sub_dialog = None;
                            this.focus_handle.focus(window, cx);
                            cx.notify();
                        })),
                    )
                    .child(
                        btn(
                            "ed-unsaved-disc",
                            "Descartar",
                            BtnVariant::Danger,
                            BtnSize::Normal,
                            false,
                            pal,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.close_now(cx);
                        })),
                    )
                    .child(
                        btn(
                            "ed-unsaved-save",
                            "Salvar",
                            BtnVariant::Primary,
                            BtnSize::Normal,
                            false,
                            pal,
                        )
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.submit_sub_dialog(window, cx);
                        })),
                    )
                    .into_any_element();
                (
                    "Editar gravação".into(),
                    Some("Salvar as alterações antes de fechar?".into()),
                    vec![],
                    ftr,
                )
            }
        };

        let mut inner_box = div()
            .flex_1()
            .min_h_0()
            .overflow_y_scrollbar()
            .flex()
            .flex_col()
            .child(
                div()
                    .mb(px(8.0))
                    .text_size(px(16.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(pal.texto)
                    .child(title),
            );

        if let Some(txt) = body_text {
            inner_box = inner_box.child(
                div()
                    .mb(px(16.0))
                    .text_size(px(13.0))
                    .line_height(relative(1.5))
                    .text_color(pal.suave)
                    .child(txt),
            );
        }

        for f in fields {
            inner_box = inner_box.child(f);
        }
        inner_box = inner_box.child(footer);

        let mut box_el = div()
            .max_h(max_mh)
            .shadow(pal.menu_shadow())
            .bg(pal.cartao)
            .border_1()
            .border_color(pal.borda)
            .px(px(24.0))
            .py(px(22.0))
            .flex()
            .flex_col()
            .track_focus(&self.sub_focus)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    if this.sub_select_open.is_some() {
                        this.sub_select_open = None;
                        cx.notify();
                    }
                }),
            )
            .on_action(cx.listener(|this, _: &Escape, window, cx| {
                cx.stop_propagation();
                if let Some(
                    SubDialog::EditEvent {
                        capturing_key: true,
                        ..
                    }
                    | SubDialog::InsertDetails {
                        capturing_key: true,
                        ..
                    },
                ) = &this.sub_dialog
                {
                    this.capture_key_from_event("escape", window, cx);
                    return;
                }
                this.sub_dialog = None;
                this.sub_select_open = None;
                this.focus_handle.focus(window, cx);
                cx.notify();
            }))
            .on_modifiers_changed(cx.listener(|this, ev: &ModifiersChangedEvent, window, cx| {
                this.capture_modifier_from_event(ev, window, cx);
            }))
            .on_key_down(
                cx.listener(|this, ev: &gpui_kit::KeyDownEvent, window, cx| {
                    cx.stop_propagation();
                    if this.capture_key_from_event(&ev.keystroke.key, window, cx) {
                        return;
                    }
                    if ev.keystroke.key == "escape" {
                        this.sub_dialog = None;
                        this.sub_select_open = None;
                        this.focus_handle.focus(window, cx);
                        cx.notify();
                    } else if ev.keystroke.key == "enter"
                        && matches!(this.sub_dialog, Some(SubDialog::InsertKind { .. }))
                    {
                        this.submit_sub_dialog(window, cx);
                    }
                }),
            );

        if is_ed_marcador {
            box_el = box_el
                .w(px(420.0).min(vp.width * 0.92).min(max_mw))
                .min_w(px(380.0).min(max_mw));
        } else {
            box_el = box_el
                .min_w(px(380.0).min(max_mw))
                .max_w(px(480.0).min(max_mw));
        }

        let box_el = box_el.child(inner_box);

        Some(sub_modal_overlay(window, box_el.into_any_element()))
    }
}

impl Render for ScriptEditorModal {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(script) = self.script_name.clone() else {
            self.was_open = false;
            return div().into_any_element();
        };
        if !self.was_open {
            self.was_open = true;
            self.focus_handle.focus(window, cx);
        }
        let vp = window.viewport_size();
        let max_mw = (vp.width - px(32.0)).max(px(320.0));
        let max_mh = (vp.height - px(32.0)).max(px(260.0));
        let table_max_h = (vp.height * 0.40).min(px(320.0)).max(px(140.0));

        let model = cx.global::<GlobalAppModel>().0.clone();
        let (pal, step_sig, step_key) = {
            let m = model.read(cx);
            (
                AppPalette::for_tema(m.tema()),
                m.editor_step_signal,
                m.cfg_str("atalho_passo", "F6"),
            )
        };

        if step_sig > self.last_seen_step_signal {
            self.last_seen_step_signal = step_sig;
            if !self.events.is_empty() && !self.executando {
                let next = self.proximo;
                self.rodar(next, next, true, true, cx);
            }
        }

        if let Some(idx) = self.scroll_to_idx.take() {
            self.table_scroll.scroll_to_item(idx);
        }

        let dirty = self.dirty();
        let spacer = || div().w(px(12.0)).flex_shrink_0();

        // Exact v0.42.3 toolbar order (BtnSize::Normal, invisible 12px spacers)
        let toolbar = div()
            .my(px(10.0))
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(8.0))
            .child(
                btn(
                    "ed-undo",
                    "Desfazer",
                    BtnVariant::Default,
                    BtnSize::Normal,
                    self.undo_stack.is_empty(),
                    pal,
                )
                .on_click(cx.listener(|this, _, _, cx| this.undo(cx))),
            )
            .child(
                btn(
                    "ed-redo",
                    "Refazer",
                    BtnVariant::Default,
                    BtnSize::Normal,
                    self.redo_stack.is_empty(),
                    pal,
                )
                .on_click(cx.listener(|this, _, _, cx| this.redo(cx))),
            )
            .child(spacer())
            .child(
                btn(
                    "ed-edit-ev",
                    "Editar evento…",
                    BtnVariant::Primary,
                    BtnSize::Normal,
                    false,
                    pal,
                )
                .on_click(cx.listener(|this, _, window, cx| {
                    this.open_edit_event(window, cx);
                })),
            )
            .child(
                btn(
                    "ed-insert",
                    "Inserir…",
                    BtnVariant::Default,
                    BtnSize::Normal,
                    false,
                    pal,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.open_insert_kind(cx);
                })),
            )
            .child(
                btn(
                    "ed-del",
                    "Apagar",
                    BtnVariant::Default,
                    BtnSize::Normal,
                    false,
                    pal,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    let indices = this.selected.clone();
                    this.run_op(EditorOp::Delete { indices }, cx);
                })),
            )
            .child(
                btn(
                    "ed-dup",
                    "Duplicar",
                    BtnVariant::Default,
                    BtnSize::Normal,
                    false,
                    pal,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    let indices = this.selected.clone();
                    this.run_op(EditorOp::Duplicate { indices }, cx);
                })),
            )
            .child(spacer())
            .child(
                btn(
                    "ed-wait",
                    "Inserir espera…",
                    BtnVariant::Default,
                    BtnSize::Normal,
                    false,
                    pal,
                )
                .on_click(cx.listener(|this, _, window, cx| {
                    this.open_insert_wait(window, cx);
                })),
            )
            .child(
                btn(
                    "ed-adjust",
                    "Ajustar tempo…",
                    BtnVariant::Default,
                    BtnSize::Normal,
                    false,
                    pal,
                )
                .on_click(cx.listener(|this, _, window, cx| {
                    this.open_adjust_time(window, cx);
                })),
            )
            .child(
                btn(
                    "ed-shorten",
                    "Encurtar esperas…",
                    BtnVariant::Default,
                    BtnSize::Normal,
                    false,
                    pal,
                )
                .on_click(cx.listener(|this, _, window, cx| {
                    this.open_shorten_waits(window, cx);
                })),
            )
            .child(
                btn(
                    "ed-marker",
                    "Inserir marcador…",
                    BtnVariant::Default,
                    BtnSize::Normal,
                    false,
                    pal,
                )
                .on_click(cx.listener(|this, _, window, cx| {
                    this.open_insert_marker(window, cx);
                })),
            )
            .child(
                btn(
                    "ed-trim-b",
                    "Cortar antes",
                    BtnVariant::Default,
                    BtnSize::Normal,
                    false,
                    pal,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.open_confirm_trim(true, cx);
                })),
            )
            .child(
                btn(
                    "ed-trim-a",
                    "Cortar depois",
                    BtnVariant::Default,
                    BtnSize::Normal,
                    false,
                    pal,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.open_confirm_trim(false, cx);
                })),
            )
            .child(
                btn(
                    "ed-cauda",
                    "Espera final…",
                    BtnVariant::Default,
                    BtnSize::Normal,
                    false,
                    pal,
                )
                .on_click(cx.listener(|this, _, window, cx| {
                    this.open_tail_wait(window, cx);
                })),
            );

        // Full 3-row `.ed-passo`
        let mut step_row1 = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_x(px(12.0))
            .gap_y(px(8.0))
            .child(
                btn_with_icon(
                    "ed-step-prev",
                    "icons/skip-back.svg",
                    "Voltar",
                    BtnVariant::Primary,
                    BtnSize::Normal,
                    self.executando || self.proximo == 0,
                    pal,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.voltar_no_jogo(cx);
                })),
            )
            .child(
                btn_with_icon(
                    "ed-step-next",
                    "icons/play.svg",
                    "Próximo",
                    BtnVariant::Primary,
                    BtnSize::Normal,
                    self.executando,
                    pal,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    let next = this.proximo;
                    this.rodar(next, next, true, false, cx);
                })),
            )
            .child(
                btn_with_icon(
                    "ed-step-cur",
                    "icons/play.svg",
                    "Executar este evento",
                    BtnVariant::Default,
                    BtnSize::Normal,
                    self.executando,
                    pal,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    if let (Some(&lo), Some(&hi)) =
                        (this.selected.iter().min(), this.selected.iter().max())
                    {
                        this.rodar(lo, hi, false, false, cx);
                    } else {
                        this.aviso = "Selecione o evento a executar.".into();
                        cx.notify();
                    }
                })),
            )
            .child(
                btn(
                    "ed-step-until",
                    "Tocar até aqui",
                    BtnVariant::Default,
                    BtnSize::Normal,
                    self.executando,
                    pal,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    if let Some(&hi) = this.selected.iter().max() {
                        this.rodar(0, hi, false, false, cx);
                    } else {
                        this.aviso = "Selecione o evento a executar.".into();
                        cx.notify();
                    }
                })),
            )
            .child(
                btn(
                    "ed-step-from",
                    "Tocar daqui em diante",
                    BtnVariant::Default,
                    BtnSize::Normal,
                    self.executando,
                    pal,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    if let Some(&lo) = this.selected.iter().min() {
                        let end = this.events.len().saturating_sub(1);
                        this.rodar(lo, end, false, false, cx);
                    } else {
                        this.aviso = "Selecione o evento a executar.".into();
                        cx.notify();
                    }
                })),
            );

        if self.executando {
            step_row1 = step_row1.child(
                btn(
                    "ed-step-stop",
                    "Parar",
                    BtnVariant::Default,
                    BtnSize::Normal,
                    false,
                    pal,
                )
                .on_click(cx.listener(|_, _, _, cx| {
                    let model = cx.global::<GlobalAppModel>().0.clone();
                    model.read(cx).ctx.run.request_stop();
                    cx.notify();
                })),
            );
        }

        let entity_t1 = cx.entity().clone();
        let entity_t2 = cx.entity().clone();
        let step_row2 = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_x(px(12.0))
            .gap_y(px(8.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .text_size(px(12.0))
                    .text_color(pal.mudo)
                    .child("Contagem")
                    .child(
                        div()
                            .w(px(64.0))
                            .child(styled_input(&self.contagem_input, pal)),
                    )
                    .child("s"),
            )
            .child({
                let cur_esconder = self.esconder_passo;
                div()
                    .id("ed-wrap-esconder-passo")
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .text_size(px(12.0))
                    .text_color(pal.mudo)
                    .whitespace_nowrap()
                    .cursor(CursorStyle::PointingHand)
                    .on_click(move |_, _, cx| {
                        entity_t1.update(cx, |this, cx| {
                            let on = !cur_esconder;
                            this.esconder_passo = on;
                            let model = cx.global::<GlobalAppModel>().0.clone();
                            model.update(cx, |m, cx| {
                                let _ = m.save_config_patch(
                                    vec![("passo_esconder".into(), json!(on))],
                                    cx,
                                );
                            });
                            cx.notify();
                        });
                    })
                    .child(toggle_switch(
                        "ed-toggle-esconder-passo",
                        cur_esconder,
                        false,
                        pal,
                        |_, _, _| {},
                    ))
                    .child("Esconder esta janela ao executar")
            })
            .child({
                let cur_voltar = self.esconder_voltar;
                div()
                    .id("ed-wrap-esconder-voltar")
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .text_size(px(12.0))
                    .text_color(pal.mudo)
                    .whitespace_nowrap()
                    .cursor(CursorStyle::PointingHand)
                    .on_click(move |_, _, cx| {
                        entity_t2.update(cx, |this, cx| {
                            let on = !cur_voltar;
                            this.esconder_voltar = on;
                            let model = cx.global::<GlobalAppModel>().0.clone();
                            model.update(cx, |m, cx| {
                                let _ = m.save_config_patch(
                                    vec![("voltar_esconder".into(), json!(on))],
                                    cx,
                                );
                            });
                            cx.notify();
                        });
                    })
                    .child(toggle_switch(
                        "ed-toggle-esconder-voltar",
                        cur_voltar,
                        false,
                        pal,
                        |_, _, _| {},
                    ))
                    .child("Esconder também ao voltar")
            })
            .child(
                div()
                    .ml_auto()
                    .text_size(px(12.0))
                    .text_color(pal.mudo)
                    .child(format!(
                        "Atalho do próximo passo: {step_key} (jogo à frente, sem contagem)"
                    )),
            );

        let mut step_bar = div()
            .mb(px(10.0))
            .flex()
            .flex_col()
            .gap(px(10.0))
            .p(px(14.0))
            .bg(pal.cartao)
            .border_1()
            .border_color(pal.borda)
            .rounded(px(12.0))
            .child(step_row1)
            .child(step_row2);

        if !self.hist.is_empty() || !self.registro.is_empty() {
            let mut reg_el = div()
                .flex()
                .flex_col()
                .gap(px(2.0))
                .font_family("Consolas")
                .text_size(px(12.5))
                .line_height(relative(1.6))
                .text_color(pal.suave);
            for line in &self.hist {
                reg_el = reg_el.child(div().child(line.clone()));
            }
            if !self.registro.is_empty() {
                reg_el = reg_el.child(div().child(self.registro.clone()));
            }
            step_bar = step_bar.child(reg_el);
        }

        // Table rows (direct children of scrollable container so `scroll_to_item(idx)` tracks rows!)
        let mut table_scroll_box = div()
            .id("ed-table-scroll")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&self.table_scroll)
            .vertical_scrollbar(&self.table_scroll)
            .flex()
            .flex_col();

        if !self.lines.is_empty() {
            let show_atual = self.proximo > 0 || !self.feitos.is_empty();
            let sel_set: std::collections::HashSet<usize> = self.selected.iter().copied().collect();
            for (idx, row) in self.lines.iter().enumerate() {
                let is_sel = sel_set.contains(&idx);
                let is_long = row.longa;
                let is_feito = self.feitos.contains(&idx);
                let is_atual = show_atual && idx == self.proximo;
                let is_marker = row.classe == "marcador";
                let is_key = row.classe == "tecla";

                let base_color = if is_long { pal.aviso } else { pal.texto };
                let det_color = if is_marker {
                    pal.acento
                } else if is_key {
                    pal.mudo
                } else if is_long {
                    pal.aviso
                } else {
                    pal.texto
                };

                let espera_txt = if is_long {
                    format!("⚠ {}", row.espera)
                } else {
                    row.espera.clone()
                };

                let mut det_cell = div()
                    .flex_1()
                    .min_w_0()
                    .px(px(14.0))
                    .py(px(9.0))
                    .text_size(px(13.0))
                    .text_color(det_color)
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .child(row.det.clone());

                if is_atual {
                    det_cell = det_cell.child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(pal.acento)
                            .child(" ◀ marcador: próximo evento daqui"),
                    );
                }

                let mut tr = div()
                    .id(("ed-row", idx))
                    .relative()
                    .flex()
                    .items_center()
                    .border_t_1()
                    .border_color(pal.linha)
                    .cursor(CursorStyle::PointingHand)
                    .when(is_feito, |d| d.opacity(0.55))
                    .on_click(
                        cx.listener(move |this, ev: &gpui_kit::ClickEvent, window, cx| {
                            let mods = ev.modifiers();
                            this.selected = compute_selection(
                                &this.selected,
                                &mut this.anchor,
                                idx,
                                mods.shift,
                                mods.control || mods.platform,
                            );
                            this.focus_handle.focus(window, cx);
                            if ev.click_count() == 2 {
                                this.open_edit_event(window, cx);
                            } else {
                                cx.notify();
                            }
                        }),
                    );

                if is_atual {
                    tr = tr.bg(opaque_blend(
                        gpui_kit::rgb(0x4d7cff).into(),
                        pal.cartao,
                        0.16,
                    ));
                } else if is_sel {
                    tr = tr.bg(pal.campo);
                }
                if is_sel && !is_atual {
                    tr = tr.child(left_accent_stripe(pal));
                }

                tr = tr
                    .child(tabular_nums(
                        div()
                            .w(px(48.0))
                            .flex_shrink_0()
                            .px(px(14.0))
                            .py(px(9.0))
                            .text_size(px(13.0))
                            .text_color(base_color)
                            .child(format!("{}", idx + 1)),
                    ))
                    .child(tabular_nums(
                        div()
                            .w(px(86.0))
                            .flex_shrink_0()
                            .px(px(14.0))
                            .py(px(9.0))
                            .text_size(px(13.0))
                            .text_color(base_color)
                            .child(row.t.clone()),
                    ))
                    .child(tabular_nums(
                        div()
                            .id(("ed-wait-cell", idx))
                            .w(px(92.0))
                            .flex_shrink_0()
                            .px(px(14.0))
                            .py(px(9.0))
                            .text_size(px(13.0))
                            .text_color(base_color)
                            .cursor(CursorStyle::Crosshair)
                            .on_click(cx.listener(
                                move |this, ev: &gpui_kit::ClickEvent, window, cx| {
                                    if ev.click_count() == 2 {
                                        cx.stop_propagation();
                                        let mods = ev.modifiers();
                                        this.selected = compute_selection(
                                            &this.selected,
                                            &mut this.anchor,
                                            idx,
                                            mods.shift,
                                            mods.control || mods.platform,
                                        );
                                        this.open_edit_wait_before(idx, window, cx);
                                    }
                                },
                            ))
                            .child(espera_txt),
                    ))
                    .child(
                        div()
                            .w(px(100.0))
                            .flex_shrink_0()
                            .px(px(14.0))
                            .py(px(9.0))
                            .text_size(px(13.0))
                            .text_color(base_color)
                            .child(row.tipo.clone()),
                    )
                    .child(det_cell);

                table_scroll_box = table_scroll_box.child(tr);
            }
        }

        let table_box = div()
            .flex_1()
            .min_h_0()
            .max_h(table_max_h)
            .border_1()
            .border_color(pal.borda)
            .bg(pal.cartao)
            .flex()
            .flex_col()
            .child(
                div()
                    .flex()
                    .items_center()
                    .bg(pal.cartao)
                    .text_size(px(11.0))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(pal.mudo)
                    .child(tabular_nums(
                        div()
                            .w(px(48.0))
                            .flex_shrink_0()
                            .px(px(14.0))
                            .py(px(8.0))
                            .child("#"),
                    ))
                    .child(tabular_nums(
                        div()
                            .w(px(86.0))
                            .flex_shrink_0()
                            .px(px(14.0))
                            .py(px(8.0))
                            .child("Tempo (s)"),
                    ))
                    .child(tabular_nums(
                        div()
                            .w(px(92.0))
                            .flex_shrink_0()
                            .px(px(14.0))
                            .py(px(8.0))
                            .child("Espera (s)"),
                    ))
                    .child(
                        div()
                            .w(px(100.0))
                            .flex_shrink_0()
                            .px(px(14.0))
                            .py(px(8.0))
                            .child("Tipo"),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .px(px(14.0))
                            .py(px(8.0))
                            .child("Detalhes"),
                    ),
            )
            .child(table_scroll_box);

        // Exact v0.42.3 footer + problemas
        let dur_str = format!("{:.1}", self.duracao).replace('.', ",");
        let longas_str = if self.longas > 0 {
            format!(" · {} espera(s) longa(s) (em laranja)", self.longas)
        } else {
            String::new()
        };
        let cauda_str = if self.cauda > 0.0 {
            format!(
                ", mais espera final {} s",
                fmt_g(self.cauda).replace('.', ",")
            )
        } else {
            " (sem espera final)".to_string()
        };
        let dirty_str = if dirty {
            "  ·  ● alterações não salvas"
        } else {
            ""
        };
        let footer_summary = format!(
            "{} evento(s) · duração {dur_str} s{longas_str}{cauda_str}{dirty_str}",
            self.events.len()
        );

        let mut footer_left = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .text_size(px(12.0))
            .text_color(pal.mudo)
            .child(footer_summary);

        for prob in &self.problemas {
            footer_left = footer_left.child(div().text_color(pal.aviso).child(format!("⚠ {prob}")));
        }

        let dialog = div()
            .w(px(1040.0).min(vp.width * 0.96).min(max_mw))
            .min_w(px(380.0).min(max_mw))
            .max_h(max_mh)
            .shadow(pal.menu_shadow())
            .bg(pal.cartao)
            .border_1()
            .border_color(pal.borda)
            .px(px(20.0))
            .py(px(18.0))
            .flex()
            .flex_col()
            .track_focus(&self.focus_handle)
            .on_modifiers_changed(cx.listener(|this, ev: &ModifiersChangedEvent, window, cx| {
                this.capture_modifier_from_event(ev, window, cx);
            }))
            .on_key_down(cx.listener(|this, ev: &gpui_kit::KeyDownEvent, window, cx| {
                if this.sub_dialog.is_some() {
                    return;
                }
                let ctrl = ev.keystroke.modifiers.control || ev.keystroke.modifiers.platform;
                let k = ev.keystroke.key.as_str();
                if ctrl && k.eq_ignore_ascii_case("z") {
                    cx.stop_propagation();
                    this.undo(cx);
                } else if ctrl && k.eq_ignore_ascii_case("y") {
                    cx.stop_propagation();
                    this.redo(cx);
                } else if ctrl && k.eq_ignore_ascii_case("s") {
                    cx.stop_propagation();
                    this.save(cx);
                } else if k == "enter" && !this.contagem_focused && !this.selected.is_empty() {
                    cx.stop_propagation();
                    this.open_edit_event(window, cx);
                } else if k == "delete" && !this.contagem_focused && !this.selected.is_empty() {
                    cx.stop_propagation();
                    let indices = this.selected.clone();
                    this.run_op(EditorOp::Delete { indices }, cx);
                } else if k == "escape" && !this.contagem_focused {
                    cx.stop_propagation();
                    this.request_close(cx);
                }
            }))
            .child(
                div()
                    .mb(px(8.0))
                    .text_size(px(16.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(pal.texto)
                    .child(format!("Editar “{script}”")),
            )
            .child(
                div()
                    .text_size(px(12.0))
                    .text_color(pal.mudo)
                    .child("Enter ou duplo clique edita · Ctrl+Z desfaz · Ctrl+Y refaz · Ctrl+S salva · Shift/Ctrl marcam vários · Delete apaga"),
            )
            .child(toolbar)
            .child(step_bar)
            .child(table_box)
            .child(
                div()
                    .mt(px(8.0))
                    .min_h(px(18.0))
                    .text_size(px(13.0))
                    .text_color(pal.aviso)
                    .child(self.aviso.clone()),
            )
            .child(
                div()
                    .mt(px(6.0))
                    .flex()
                    .items_start()
                    .gap(px(12.0))
                    .child(footer_left)
                    .child(
                        btn(
                            "ed-close",
                            "Fechar",
                            BtnVariant::Default,
                            BtnSize::Normal,
                            false,
                            pal,
                        )
                        .on_click(cx.listener(|this, _, _, cx| this.request_close(cx))),
                    )
                    .child(
                        btn(
                            "ed-save",
                            "Salvar",
                            BtnVariant::Primary,
                            BtnSize::Normal,
                            !dirty,
                            pal,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.save(cx);
                        })),
                    ),
            );

        let main_modal = modal_overlay("script-editor-modal", window, dialog.into_any_element());
        if let Some(sub) = self.render_sub_dialog(window, pal, cx) {
            div().child(main_modal).child(sub).into_any_element()
        } else {
            main_modal
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marker_estourar_matches_v042_3_values() {
        assert_eq!(MarkerEstourar::Avisar.as_str(), "avisar");
        assert_eq!(MarkerEstourar::Parar.as_str(), "parar");
        assert_eq!(MarkerEstourar::Pular.as_str(), "pular");
    }

    #[test]
    fn parse_pt_number_accepts_comma_and_dot() {
        assert!((parse_pt_number("2,5").unwrap() - 2.5).abs() < 1e-9);
        assert!((parse_pt_number("0.08").unwrap() - 0.08).abs() < 1e-9);
        assert!(parse_pt_number("abc").is_err());
    }

    #[test]
    fn gpui_key_to_vk_maps_common_keys() {
        assert_eq!(gpui_key_to_vk("a"), Some(0x41));
        assert_eq!(gpui_key_to_vk("5"), Some(0x35));
        assert_eq!(gpui_key_to_vk("f6"), Some(0x75));
        assert_eq!(gpui_key_to_vk("space"), Some(0x20));
        assert_eq!(gpui_key_to_vk("shift"), Some(0xA0));
        assert_eq!(gpui_key_to_vk("enter"), Some(0x0D));
    }

    #[test]
    fn compute_selection_handles_single_range_and_toggle() {
        let mut anchor = None;
        let sel = compute_selection(&[], &mut anchor, 3, false, false);
        assert_eq!(sel, vec![3]);
        assert_eq!(anchor, Some(3));

        let sel_range = compute_selection(&sel, &mut anchor, 6, true, false);
        assert_eq!(sel_range, vec![3, 4, 5, 6]);

        let sel_toggle = compute_selection(&sel_range, &mut anchor, 4, false, true);
        assert_eq!(sel_toggle, vec![3, 5, 6]);
    }
}
