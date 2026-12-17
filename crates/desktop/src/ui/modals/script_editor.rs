//! Step-by-step Recording Editor modal (`EditorGravacaoModal`) with undo/redo, multi-select,
//! marker insertion, inverse computation, and F6 step execution.

use crate::state::GlobalAppModel;
use crate::theme::{AppPalette, opaque_blend};
use crate::ui::widgets::{
    BtnSize, BtnVariant, btn, modal_overlay, segmented_buttons, styled_input,
};
use autoclick_application::playback_service::play_editor_slice_sync;
use autoclick_application::recording_service::{
    EditorOp, apply_editor_op, compute_inverse_for_event, load_editor_view, save_editor_events,
};
use gpui_kit::component::input::InputState;
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::{
    App, AppContext as _, Context, CursorStyle, Entity, FocusHandle, InteractiveElement as _,
    IntoElement, ParentElement as _, Render, StatefulInteractiveElement as _, Styled as _, Window,
    div, px,
};
use serde_json::Value;

#[derive(Debug, Clone)]
pub struct EditorLine {
    pub t: f64,
    pub tipo: String,
    pub resumo: String,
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
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MarkerEstourar {
    Continuar,
    PularVolta,
    Parar,
}

impl MarkerEstourar {
    fn as_str(self) -> &'static str {
        match self {
            Self::Continuar => "continuar",
            Self::PularVolta => "pular_volta",
            Self::Parar => "parar",
        }
    }
}

pub fn fmt_sec(s: f64) -> String {
    format!("{s:.2} s").replace('.', ",")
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

pub struct ScriptEditorModal {
    pub script_name: Option<String>,
    pub events: Vec<Value>,
    pub lines: Vec<EditorLine>,
    pub cauda: f64,
    pub saved_snapshot: String,
    pub saved_cauda: f64,
    pub undo_stack: Vec<String>,
    pub redo_stack: Vec<String>,
    pub selected: Vec<usize>,
    pub anchor: Option<usize>,
    pub aviso: String,
    pub last_seen_step_signal: u64,

    pub marker_open: bool,
    pub marker_botao: Entity<InputState>,
    pub marker_timeout: Entity<InputState>,
    pub marker_ate: MarkerAte,
    pub marker_estourar: MarkerEstourar,
    pub on_saved: Option<Box<dyn Fn(&mut App) + 'static>>,
    focus_handle: FocusHandle,
    was_open: bool,
}

impl ScriptEditorModal {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let model = cx.global::<GlobalAppModel>().0.clone();
        cx.observe(&model, |_, _, cx| cx.notify()).detach();
        let marker_botao = cx.new(|cx| InputState::new(window, cx).placeholder("Nome do botão…"));
        let marker_timeout = cx.new(|cx| InputState::new(window, cx).default_value("10"));
        Self {
            script_name: None,
            events: Vec::new(),
            lines: Vec::new(),
            cauda: 0.0,
            saved_snapshot: "[]".into(),
            saved_cauda: 0.0,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            selected: Vec::new(),
            anchor: None,
            aviso: String::new(),
            last_seen_step_signal: 0,
            marker_open: false,
            marker_botao,
            marker_timeout,
            marker_ate: MarkerAte::Aparecer,
            marker_estourar: MarkerEstourar::Continuar,
            on_saved: None,
            focus_handle: cx.focus_handle(),
            was_open: false,
        }
    }

    pub fn open_script(
        &mut self,
        name: &str,
        cx: &mut Context<Self>,
        on_saved: impl Fn(&mut App) + 'static,
    ) {
        let model = cx.global::<GlobalAppModel>().0.clone();
        let (ctx, step_sig) = {
            let m = model.read(cx);
            (m.ctx.clone(), m.editor_step_signal)
        };
        self.script_name = Some(name.to_string());
        self.last_seen_step_signal = step_sig;
        self.marker_open = false;
        self.aviso.clear();
        self.on_saved = Some(Box::new(on_saved));

        match load_editor_view(&ctx, name) {
            Ok(view) => {
                self.apply_view(&view);
                self.saved_snapshot = serde_json::to_string(&self.events).unwrap_or_default();
                self.saved_cauda = self.cauda;
                self.undo_stack.clear();
                self.redo_stack.clear();
                self.selected = if self.events.is_empty() {
                    vec![]
                } else {
                    vec![0]
                };
                self.anchor = (!self.events.is_empty()).then_some(0);
            }
            Err(e) => {
                self.events.clear();
                self.lines.clear();
                self.aviso = e;
            }
        }
        cx.notify();
    }

    fn dirty(&self) -> bool {
        let cur = serde_json::to_string(&self.events).unwrap_or_default();
        cur != self.saved_snapshot || (self.cauda - self.saved_cauda).abs() > f64::EPSILON
    }

    fn apply_view(&mut self, view: &Value) {
        self.cauda = view
            .get("cauda")
            .and_then(Value::as_f64)
            .unwrap_or(self.cauda);
        self.events = view
            .get("eventos")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        self.lines = view
            .get("linhas")
            .and_then(Value::as_array)
            .map_or_default(|arr| {
                arr.iter()
                    .map(|row| EditorLine {
                        t: row.get("t").and_then(Value::as_f64).unwrap_or(0.0),
                        tipo: row
                            .get("tipo")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_string(),
                        resumo: row
                            .get("resumo")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_string(),
                    })
                    .collect()
            });
        let len = self.events.len();
        self.selected.retain(|&idx| idx < len);
    }

    fn push_undo(&mut self) {
        let snap = serde_json::to_string(&self.events).unwrap_or_default();
        if self.undo_stack.len() >= 30 {
            self.undo_stack.remove(0);
        }
        self.undo_stack.push(snap);
        self.redo_stack.clear();
    }

    fn run_op(&mut self, op: EditorOp, cx: &mut Context<Self>) {
        let model = cx.global::<GlobalAppModel>().0.clone();
        let ctx = model.read(cx).ctx.clone();
        self.push_undo();
        match apply_editor_op(&ctx, &self.events, op) {
            Ok(view) => {
                self.apply_view(&view);
                self.aviso.clear();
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
            self.apply_view(&view);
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

    fn save(&mut self, cx: &mut Context<Self>) {
        let Some(name) = self.script_name.clone() else {
            return;
        };
        if !self.dirty() {
            return;
        }
        let model = cx.global::<GlobalAppModel>().0.clone();
        let ctx = model.read(cx).ctx.clone();
        match save_editor_events(&ctx, &name, &self.events, Some(self.cauda)) {
            Ok(_) => {
                self.saved_snapshot = serde_json::to_string(&self.events).unwrap_or_default();
                self.saved_cauda = self.cauda;
                self.aviso.clear();
                model.update(cx, |m, _| {
                    m.add_log(&format!("Gravação \"{name}\" salva."));
                });
                if let Some(ref cb) = self.on_saved {
                    cb(cx);
                }
            }
            Err(e) => {
                self.aviso = format!("Não consegui salvar: {e}");
            }
        }
        cx.notify();
    }

    fn play_slice_bg(&mut self, from: usize, to: usize, cx: &mut Context<Self>) {
        let model = cx.global::<GlobalAppModel>().0.clone();
        let ctx = model.read(cx).ctx.clone();
        let events = self.events.clone();
        let entity = cx.entity().clone();
        cx.spawn(async move |_, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { play_editor_slice_sync(ctx, &events, from, to) })
                .await;
            if let Err(e) = res {
                let () = cx.update(|cx| {
                    entity.update(cx, |this, cx| {
                        this.aviso = e;
                        cx.notify();
                    });
                });
            }
        })
        .detach();
    }

    fn step_current(&mut self, cx: &mut Context<Self>) {
        if self.events.is_empty() {
            return;
        }
        let idx = self.selected.first().copied().unwrap_or(0);
        self.aviso = format!("Executando evento {} de {}…", idx + 1, self.events.len());
        self.play_slice_bg(idx, idx, cx);
        cx.notify();
    }

    fn step_next(&mut self, cx: &mut Context<Self>) {
        if self.events.is_empty() {
            return;
        }
        let idx = self.selected.first().copied().unwrap_or(0);
        let next_idx = (idx + 1).min(self.events.len().saturating_sub(1));
        self.selected = vec![next_idx];
        self.anchor = Some(next_idx);
        self.aviso = format!("Executando evento {} de {}…", idx + 1, self.events.len());
        self.play_slice_bg(idx, idx, cx);
        cx.notify();
    }

    fn compute_inverse(&mut self, cx: &mut Context<Self>) {
        let Some(&first) = self.selected.first() else {
            return;
        };
        let model = cx.global::<GlobalAppModel>().0.clone();
        let ctx = model.read(cx).ctx.clone();
        match compute_inverse_for_event(&ctx, &self.events, first) {
            Ok((out, msg)) => {
                self.push_undo();
                self.rebuild_raw(out, cx);
                self.aviso = msg.unwrap_or_else(|| "Evento inverso calculado.".into());
            }
            Err(e) => {
                self.aviso = e;
            }
        }
        cx.notify();
    }

    fn insert_marker(&mut self, cx: &mut Context<Self>) {
        let first = self.selected.first().copied().unwrap_or(0);
        let botao = self.marker_botao.read(cx).value().trim().to_string();
        if botao.is_empty() {
            self.aviso = "Informe o nome do botão para o marcador.".into();
            cx.notify();
            return;
        }
        let timeout = self
            .marker_timeout
            .read(cx)
            .value()
            .trim()
            .replace(',', ".")
            .parse::<f64>()
            .unwrap_or(10.0)
            .max(0.5);
        self.marker_open = false;
        self.run_op(
            EditorOp::InsertMarker {
                index: first,
                botao,
                timeout,
                ate: self.marker_ate.as_str().to_string(),
                ao_estourar: self.marker_estourar.as_str().to_string(),
            },
            cx,
        );
    }

    fn close_modal(&mut self, cx: &mut Context<Self>) {
        if self.dirty() {
            let model = cx.global::<GlobalAppModel>().0.clone();
            let entity = cx.entity().clone();
            model.update(cx, |m, cx| {
                m.ask_confirm(
                    "Descartar alterações?",
                    "Você fez alterações nesta gravação que ainda não foram salvas.",
                    "Descartar",
                    true,
                    move |ok, cx| {
                        if ok {
                            entity.update(cx, |this, cx| {
                                this.script_name = None;
                                this.marker_open = false;
                                cx.notify();
                            });
                        }
                    },
                );
                cx.notify();
            });
        } else {
            self.script_name = None;
            self.marker_open = false;
            cx.notify();
        }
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
        let table_max_h = (vp.height * 0.36).min(px(300.0)).max(px(140.0));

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
            if !self.events.is_empty() {
                self.step_next(cx);
            }
        }

        let has_sel = !self.selected.is_empty();
        let first_sel = self.selected.first().copied();
        let dirty = self.dirty();

        let toolbar = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(6.0))
            .child(
                btn(
                    "ed-dup",
                    "Duplicar",
                    BtnVariant::Default,
                    BtnSize::Small,
                    !has_sel,
                    pal,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    let indices = this.selected.clone();
                    this.run_op(EditorOp::Duplicate { indices }, cx);
                })),
            )
            .child(
                btn(
                    "ed-del",
                    "Apagar",
                    BtnVariant::Default,
                    BtnSize::Small,
                    !has_sel,
                    pal,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    let indices = this.selected.clone();
                    this.run_op(EditorOp::Delete { indices }, cx);
                })),
            )
            .child(
                btn(
                    "ed-trim-b",
                    "Cortar antes",
                    BtnVariant::Default,
                    BtnSize::Small,
                    !has_sel,
                    pal,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(index) = first_sel {
                        this.run_op(EditorOp::TrimBefore { index }, cx);
                    }
                })),
            )
            .child(
                btn(
                    "ed-trim-a",
                    "Cortar depois",
                    BtnVariant::Default,
                    BtnSize::Small,
                    !has_sel,
                    pal,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(index) = first_sel {
                        this.run_op(EditorOp::TrimAfter { index }, cx);
                    }
                })),
            )
            .child(
                btn(
                    "ed-shorten",
                    "Encurtar esperas",
                    BtnVariant::Default,
                    BtnSize::Small,
                    false,
                    pal,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.run_op(
                        EditorOp::ShortenWaits {
                            above: 1.5,
                            to: 1.0,
                        },
                        cx,
                    );
                })),
            )
            .child(
                btn(
                    "ed-inv",
                    "Inverso",
                    BtnVariant::Default,
                    BtnSize::Small,
                    !has_sel,
                    pal,
                )
                .on_click(cx.listener(|this, _, _, cx| this.compute_inverse(cx))),
            )
            .child(
                btn(
                    "ed-marker",
                    "Marcador…",
                    BtnVariant::Default,
                    BtnSize::Small,
                    false,
                    pal,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.marker_open = !this.marker_open;
                    cx.notify();
                })),
            )
            .child(div().w(px(1.0)).h(px(20.0)).bg(pal.borda).mx(px(2.0)))
            .child(
                btn(
                    "ed-undo",
                    "Desfazer",
                    BtnVariant::Default,
                    BtnSize::Small,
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
                    BtnSize::Small,
                    self.redo_stack.is_empty(),
                    pal,
                )
                .on_click(cx.listener(|this, _, _, cx| this.redo(cx))),
            )
            .child(div().w(px(1.0)).h(px(20.0)).bg(pal.borda).mx(px(2.0)))
            .child(
                btn(
                    "ed-test",
                    "Testar seleção",
                    BtnVariant::Default,
                    BtnSize::Small,
                    !has_sel,
                    pal,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    if let (Some(&from), Some(&to)) =
                        (this.selected.iter().min(), this.selected.iter().max())
                    {
                        this.aviso = format!("Reproduzindo eventos {}–{}…", from + 1, to + 1);
                        this.play_slice_bg(from, to, cx);
                        cx.notify();
                    }
                })),
            );

        let step_bar = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(8.0))
            .child(
                btn(
                    "ed-step-cur",
                    "Executar selecionado",
                    BtnVariant::Default,
                    BtnSize::Small,
                    self.events.is_empty(),
                    pal,
                )
                .on_click(cx.listener(|this, _, _, cx| this.step_current(cx))),
            )
            .child(
                btn(
                    "ed-step-next",
                    format!("Próximo ({step_key})"),
                    BtnVariant::Primary,
                    BtnSize::Small,
                    self.events.is_empty(),
                    pal,
                )
                .on_click(cx.listener(|this, _, _, cx| this.step_next(cx))),
            );

        let entity_ate = cx.entity().clone();
        let entity_est = cx.entity().clone();
        let marker_bar = if self.marker_open {
            Some(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(8.0))
                    .p(px(8.0))
                    .bg(pal.bg)
                    .border_1()
                    .border_color(pal.borda)
                    .child(
                        div()
                            .w(px(160.0))
                            .child(styled_input(&self.marker_botao, pal)),
                    )
                    .child(segmented_buttons(
                        "ed-mk-ate",
                        &[
                            (MarkerAte::Aparecer, "Até aparecer"),
                            (MarkerAte::Sumir, "Até sumir"),
                        ],
                        &self.marker_ate,
                        false,
                        pal,
                        move |v, _, cx| {
                            entity_ate.update(cx, |this, cx| {
                                this.marker_ate = v;
                                cx.notify();
                            });
                        },
                    ))
                    .child(
                        div()
                            .w(px(64.0))
                            .child(styled_input(&self.marker_timeout, pal)),
                    )
                    .child(div().text_size(px(12.0)).text_color(pal.mudo).child("s"))
                    .child(segmented_buttons(
                        "ed-mk-est",
                        &[
                            (MarkerEstourar::Continuar, "Continuar"),
                            (MarkerEstourar::PularVolta, "Pular volta"),
                            (MarkerEstourar::Parar, "Parar"),
                        ],
                        &self.marker_estourar,
                        false,
                        pal,
                        move |v, _, cx| {
                            entity_est.update(cx, |this, cx| {
                                this.marker_estourar = v;
                                cx.notify();
                            });
                        },
                    ))
                    .child(
                        btn(
                            "ed-mk-ok",
                            "Inserir",
                            BtnVariant::Primary,
                            BtnSize::Small,
                            false,
                            pal,
                        )
                        .on_click(cx.listener(|this, _, _, cx| this.insert_marker(cx))),
                    )
                    .child(
                        btn(
                            "ed-mk-cancel",
                            "Cancelar",
                            BtnVariant::Subtle,
                            BtnSize::Small,
                            false,
                            pal,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.marker_open = false;
                            cx.notify();
                        })),
                    ),
            )
        } else {
            None
        };

        let table_content = if self.lines.is_empty() {
            div()
                .p(px(12.0))
                .text_size(px(13.0))
                .text_color(pal.mudo)
                .child("Este script ainda não possui eventos.")
                .into_any_element()
        } else {
            let mut rows = div().flex().flex_col();
            for (idx, row) in self.lines.iter().enumerate() {
                let prev_t = if idx > 0 {
                    self.lines.get(idx - 1).map_or(0.0, |r| r.t)
                } else {
                    0.0
                };
                let wait = (row.t - prev_t).max(0.0);
                let is_sel = self.selected.contains(&idx);
                let is_marker = row.tipo == "aguardar_marcador";
                let is_key = row.tipo == "tecla";
                let is_long = wait > 2.5;

                let action_color = if is_marker {
                    pal.acento
                } else if is_key {
                    pal.mudo
                } else {
                    pal.texto
                };
                let wait_color = if is_long { pal.aviso } else { pal.suave };

                let mut tr = div()
                    .id(("ed-row", idx))
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .px(px(10.0))
                    .py(px(6.0))
                    .border_t_1()
                    .border_color(pal.linha)
                    .cursor(CursorStyle::PointingHand)
                    .on_click(cx.listener(move |this, ev: &gpui_kit::ClickEvent, _, cx| {
                        let mods = ev.modifiers();
                        this.selected = compute_selection(
                            &this.selected,
                            &mut this.anchor,
                            idx,
                            mods.shift,
                            mods.control || mods.platform,
                        );
                        cx.notify();
                    }));

                if is_sel {
                    tr = tr.bg(opaque_blend(pal.acento, pal.cartao, 0.16));
                }

                tr = tr
                    .child(
                        div()
                            .w(px(48.0))
                            .flex_shrink_0()
                            .text_size(px(12.0))
                            .text_color(pal.mudo)
                            .child(format!("{}", idx + 1)),
                    )
                    .child(
                        div()
                            .w(px(76.0))
                            .flex_shrink_0()
                            .text_size(px(12.0))
                            .text_color(pal.suave)
                            .child(fmt_sec(row.t)),
                    )
                    .child(
                        div()
                            .w(px(76.0))
                            .flex_shrink_0()
                            .text_size(px(12.0))
                            .text_color(wait_color)
                            .child(fmt_sec(wait)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_size(px(12.5))
                            .text_color(action_color)
                            .child(row.resumo.clone()),
                    );
                rows = rows.child(tr);
            }
            rows.into_any_element()
        };

        let table_box = div()
            .flex_1()
            .min_h_0()
            .border_1()
            .border_color(pal.borda)
            .bg(pal.cartao)
            .flex()
            .flex_col()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .px(px(10.0))
                    .py(px(7.0))
                    .bg(pal.cartao)
                    .text_size(px(11.0))
                    .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                    .text_color(pal.mudo)
                    .child(div().w(px(48.0)).flex_shrink_0().child("#"))
                    .child(div().w(px(76.0)).flex_shrink_0().child("Tempo"))
                    .child(div().w(px(76.0)).flex_shrink_0().child("Espera"))
                    .child(div().flex_1().min_w_0().child("Ação")),
            )
            .child(
                div()
                    .max_h(table_max_h)
                    .overflow_y_scrollbar()
                    .child(table_content),
            );

        let n_ev = self.events.len();
        let n_sel = self.selected.len();
        let footer_text = format!(
            "{n_ev} evento{} · {n_sel} selecionado{}{}",
            if n_ev == 1 { "" } else { "s" },
            if n_sel == 1 { "" } else { "s" },
            if dirty {
                " · Alterações não salvas"
            } else {
                ""
            }
        );

        let mut dialog = div()
            .w(px(900.0))
            .max_w(max_mw)
            .max_h(max_mh)
            .bg(pal.cartao)
            .border_1()
            .border_color(pal.borda)
            .px(px(20.0))
            .py(px(18.0))
            .flex()
            .flex_col()
            .gap(px(10.0))
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(|this, ev: &gpui_kit::KeyDownEvent, _, cx| {
                let ctrl = ev.keystroke.modifiers.control || ev.keystroke.modifiers.platform;
                let k = ev.keystroke.key.as_str();
                if ctrl && k.eq_ignore_ascii_case("z") {
                    this.undo(cx);
                } else if ctrl && k.eq_ignore_ascii_case("y") {
                    this.redo(cx);
                } else if ctrl && k.eq_ignore_ascii_case("s") {
                    this.save(cx);
                } else if k == "delete" && !this.selected.is_empty() {
                    let indices = this.selected.clone();
                    this.run_op(EditorOp::Delete { indices }, cx);
                } else if k == "escape" {
                    this.close_modal(cx);
                }
            }))
            .child(
                div()
                    .text_size(px(16.0))
                    .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                    .text_color(pal.texto)
                    .child(format!("Editar “{script}”")),
            )
            .child(
                div()
                    .text_size(px(12.0))
                    .text_color(pal.mudo)
                    .child("Ctrl+Z desfaz · Ctrl+Y refaz · Ctrl+S salva · Shift/Ctrl marcam vários · Delete apaga"),
            )
            .child(toolbar)
            .child(step_bar);

        if let Some(mb) = marker_bar {
            dialog = dialog.child(mb);
        }

        dialog = dialog
            .child(table_box)
            .child(
                div()
                    .min_h(px(18.0))
                    .text_size(px(12.0))
                    .text_color(pal.aviso)
                    .child(self.aviso.clone()),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(10.0))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_size(px(12.0))
                            .text_color(pal.mudo)
                            .child(footer_text),
                    )
                    .child(
                        btn(
                            "ed-close",
                            "Fechar",
                            BtnVariant::Default,
                            BtnSize::Normal,
                            false,
                            pal,
                        )
                        .on_click(cx.listener(|this, _, _, cx| this.close_modal(cx))),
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
                        .on_click(cx.listener(|this, _, _, cx| this.save(cx))),
                    ),
            );

        modal_overlay("script-editor-modal", window, dialog.into_any_element())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fmt_sec_formats_milliseconds() {
        assert_eq!(fmt_sec(1.234), "1,23 s");
        assert_eq!(fmt_sec(0.0), "0,00 s");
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
