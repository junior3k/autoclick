//! Settings page (`ConfigPage`) with 6 tabs, real Tab/List layout toggle, strict per-field
//! validation, live hotkey capture, `WindowPickerModal`, `FerramentasPanel`, and signed updates.

use crate::dialogs::pick_sound_file_sync;
use crate::state::{ConfigLayout, GlobalAppModel, TabId};
use crate::theme::{AppPalette, TemaId};
use crate::ui::modals::window_picker::WindowPickerModal;
use crate::ui::pages::ferramentas::FerramentasPanel;
use crate::ui::widgets::{
    BtnSize, BtnVariant, btn, card_box, error_field_banner, form_row_with_error, kbd_badge,
    kbd_badge_waiting, section_heading, segmented_buttons, styled_input, toggle_switch,
};
use autoclick_application::settings_service::{apply_hotkeys, suspend_hotkeys, test_sound};
use autoclick_application::state::AppContext;
use autoclick_application::update_service::{
    UpdateCheckDto, build_update_diagnostics, cached_update_offer, check_updates_with_repo,
    download_and_verify_update, is_update_configured, record_network_log, set_github_repo,
    try_acquire_update_lock, write_update_log,
};
use autoclick_platform_win::osd::OsdToastKind;
use autoclick_platform_win::{install, keys};
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, AppContext as _, ClipboardItem, Context, CursorStyle, Div, Entity, FocusHandle,
    InteractiveElement as _, IntoElement, Keystroke, ModifiersChangedEvent, ParentElement as _,
    Render, StatefulInteractiveElement as _, Styled as _, Subscription, Window, div, px, rgb, svg,
};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::Ordering;

const GITHUB_REPO: &str = env!("AC_GITHUB_REPO");
const DEFAULT_TECLAS_OPOSTAS: &str = "W↔S, A↔D, Cima↔Baixo, Esquerda↔Direita";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CfgTab {
    Geral,
    Gravacao,
    Atalhos,
    Sons,
    Osd,
    Jogos,
    Manutencao,
}

impl CfgTab {
    const fn as_str(self) -> &'static str {
        match self {
            Self::Geral => "geral",
            Self::Gravacao => "gravacao",
            Self::Atalhos => "atalhos",
            Self::Sons => "sons",
            Self::Osd => "osd",
            Self::Jogos => "jogos",
            Self::Manutencao => "manutencao",
        }
    }

    fn from_str(s: &str) -> Self {
        match s {
            "gravacao" => Self::Gravacao,
            "atalhos" => Self::Atalhos,
            "sons" => Self::Sons,
            "osd" => Self::Osd,
            "jogos" => Self::Jogos,
            "manutencao" => Self::Manutencao,
            _ => Self::Geral,
        }
    }
}

const ABAS: [(CfgTab, &str); 7] = [
    (CfgTab::Geral, "Geral"),
    (CfgTab::Gravacao, "Gravação"),
    (CfgTab::Atalhos, "Atalhos"),
    (CfgTab::Sons, "Avisos e sons"),
    (CfgTab::Osd, "OSD"),
    (CfgTab::Jogos, "Jogos"),
    (CfgTab::Manutencao, "Manutenção"),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum UpdateMsgKind {
    Info,
    Ok,
    Error,
}

/// Splits a hotkey combo like `"Ctrl+Shift+G"` or `"Ctrl+Num+"` on `+` only when followed by
/// another character, preserving trailing `+` in `"Num+"` (matching JS `.split(/\+(?=.)/)`).
#[must_use]
pub fn split_hotkey_parts(texto: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut cur = String::new();
    let mut chars = texto.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '+' && chars.peek().is_some() {
            if !cur.is_empty() {
                parts.push(std::mem::take(&mut cur));
            }
        } else {
            cur.push(c);
        }
    }
    if !cur.is_empty() {
        parts.push(cur);
    }
    parts
}

/// Maps a GPUI `Keystroke` to the exact PT-BR key name accepted by `keys::vk_de_nome`.
#[must_use]
pub fn format_gpui_keystroke(ks: &Keystroke) -> Option<String> {
    let raw = ks.key.as_str();
    let lower = raw.to_ascii_lowercase();
    if matches!(
        lower.as_str(),
        "control" | "shift" | "alt" | "meta" | "super" | "win" | "platform" | "function" | "escape"
    ) {
        return None;
    }
    let key_name = match lower.as_str() {
        " " | "space" => "Espaço".to_string(),
        "enter" | "return" => "Enter".to_string(),
        "tab" => "Tab".to_string(),
        "backspace" => "Backspace".to_string(),
        "delete" | "del" => "Delete".to_string(),
        "insert" | "ins" => "Insert".to_string(),
        "home" => "Home".to_string(),
        "end" => "End".to_string(),
        "pageup" => "PageUp".to_string(),
        "pagedown" => "PageDown".to_string(),
        "pause" => "Pause".to_string(),
        "capslock" => "CapsLock".to_string(),
        "printscreen" => "PrintScreen".to_string(),
        "numlock" => "NumLock".to_string(),
        "scrolllock" => "ScrollLock".to_string(),
        "up" | "arrowup" => "Cima".to_string(),
        "down" | "arrowdown" => "Baixo".to_string(),
        "left" | "arrowleft" => "Esquerda".to_string(),
        "right" | "arrowright" => "Direita".to_string(),
        "numpadadd" | "add" | "num+" => "Num+".to_string(),
        "numpadsubtract" | "subtract" | "num-" => "Num-".to_string(),
        "numpadmultiply" | "multiply" | "num*" => "Num*".to_string(),
        "numpaddivide" | "divide" | "num/" => "Num/".to_string(),
        "numpaddecimal" | "decimal" | "num." => "Num.".to_string(),
        s if s.starts_with("numpad") && s.len() == 7 && s.as_bytes()[6].is_ascii_digit() => {
            format!("Num{}", &s[6..])
        }
        s if s.starts_with("num") && s.len() == 4 && s.as_bytes()[3].is_ascii_digit() => {
            format!("Num{}", &s[3..])
        }
        s if s.starts_with('f') && s[1..].parse::<u8>().is_ok_and(|n| (1..=24).contains(&n)) => {
            s.to_ascii_uppercase()
        }
        s if s.len() == 1 && s.as_bytes()[0].is_ascii_alphanumeric() => s.to_ascii_uppercase(),
        _ => return None,
    };

    keys::vk_de_nome(&key_name)?;

    let mut parts = Vec::new();
    if ks.modifiers.control {
        parts.push("Ctrl".to_string());
    }
    if ks.modifiers.alt {
        parts.push("Alt".to_string());
    }
    if ks.modifiers.shift {
        parts.push("Shift".to_string());
    }
    parts.push(key_name);
    Some(parts.join("+"))
}

fn parse_notes_lines(notas: &str) -> Vec<String> {
    notas
        .lines()
        .map(|l| {
            let t = l.trim();
            t.strip_prefix('-')
                .or_else(|| t.strip_prefix('*'))
                .or_else(|| t.strip_prefix('•'))
                .map_or(t, str::trim)
        })
        .filter(|l| !l.is_empty())
        .map(str::to_string)
        .collect()
}

fn format_offer_status(offer: &UpdateCheckDto) -> (String, UpdateMsgKind) {
    let recado = if offer.message.is_empty() {
        String::new()
    } else {
        format!(" {}", offer.message)
    };
    if offer.has_update {
        let mand = if offer.mandatory {
            " (obrigatória)"
        } else {
            ""
        };
        (
            format!("Há uma versão nova: {}{mand}.{recado}", offer.version),
            UpdateMsgKind::Info,
        )
    } else if !offer.failures.is_empty() {
        (
            format!(
                "⚠ Não consegui confirmar se há versão nova: {}{recado} Clique em “Copiar diagnóstico” e envie ao suporte.",
                offer.failures.join(" · ")
            ),
            UpdateMsgKind::Error,
        )
    } else {
        (
            format!("Você já está na versão mais recente.{recado}"),
            UpdateMsgKind::Ok,
        )
    }
}

fn render_cfg_row(
    layout: ConfigLayout,
    label: &'static str,
    help: &str,
    extra_help: Option<&str>,
    error: Option<&str>,
    control: AnyElement,
    pal: AppPalette,
) -> Div {
    let has_extra = extra_help.is_some_and(|s| !s.is_empty());
    let has_err = error.is_some_and(|s| !s.is_empty());

    if layout == ConfigLayout::Lista {
        let mut ajuda = div().flex_1().min_w_0().flex().flex_col().child(
            div()
                .mb(px(2.0))
                .text_size(px(13.0))
                .font_weight(gpui_kit::FontWeight::BOLD)
                .text_color(pal.texto)
                .child(label),
        );
        if !help.is_empty() {
            ajuda = ajuda.child(
                div()
                    .text_size(px(12.0))
                    .line_height(gpui_kit::relative(1.45))
                    .text_color(pal.mudo)
                    .child(help.to_string()),
            );
        }
        if let Some(ex) = extra_help
            && !ex.is_empty()
        {
            ajuda = ajuda.child(
                div()
                    .text_size(px(12.0))
                    .line_height(gpui_kit::relative(1.45))
                    .text_color(pal.mudo)
                    .child(ex.to_string()),
            );
        }
        if let Some(err) = error
            && !err.is_empty()
        {
            ajuda = ajuda.child(
                div()
                    .mt(px(6.0))
                    .child(error_field_banner(err.to_string(), pal)),
            );
        }
        return div()
            .w_full()
            .min_w_0()
            .bg(pal.cartao)
            .border_1()
            .border_color(pal.borda)
            .px(px(18.0))
            .py(px(16.0))
            .flex()
            .items_center()
            .justify_between()
            .gap(px(24.0))
            .child(ajuda)
            .child(control);
    }

    if !has_extra {
        return form_row_with_error(
            label,
            (!help.is_empty()).then_some(help),
            error,
            control,
            pal,
        );
    }

    let row1 = div()
        .w_full()
        .min_w_0()
        .flex()
        .items_center()
        .gap(px(16.0))
        .child(
            div()
                .w(px(190.0))
                .flex_shrink_0()
                .text_size(px(13.0))
                .text_color(pal.mudo)
                .child(label),
        )
        .child(div().flex_1().min_w_0().child(control));

    let mut row2 = div().w_full().min_w_0().pl(px(206.0)).flex().flex_col();
    if !help.is_empty() {
        row2 = row2.child(
            div()
                .w_full()
                .min_w_0()
                .text_size(px(11.5))
                .text_color(pal.mudo)
                .child(help.to_string()),
        );
    }
    if let Some(ex) = extra_help
        && !ex.is_empty()
    {
        row2 = row2.child(
            div()
                .w_full()
                .min_w_0()
                .text_size(px(12.0))
                .text_color(pal.mudo)
                .child(ex.to_string()),
        );
    }
    if has_err && let Some(err) = error {
        row2 = row2.child(
            div()
                .mt(px(6.0))
                .child(error_field_banner(err.to_string(), pal)),
        );
    }

    div()
        .w_full()
        .min_w_0()
        .flex()
        .flex_col()
        .mt(px(14.0))
        .child(row1)
        .child(row2)
}

fn push_group(
    container: Div,
    layout: ConfigLayout,
    title: &'static str,
    sub: Option<&str>,
    items: Vec<AnyElement>,
    pal: AppPalette,
) -> Div {
    if layout == ConfigLayout::Lista {
        let mut out = container.child(
            div()
                .mt(px(10.0))
                .text_size(px(12.0))
                .text_color(pal.mudo)
                .child(title),
        );
        for it in items {
            out = out.child(it);
        }
        out
    } else {
        let mut card = card_box(pal).child(section_heading(title, sub, pal));
        for it in items {
            card = card.child(it);
        }
        container.child(card)
    }
}

pub struct ConfigPage {
    ctx: Arc<AppContext>,
    aba: CfgTab,
    field_errors: HashMap<&'static str, String>,
    capturing_hotkey: Option<&'static str>,
    live_modifiers: (bool, bool, bool),
    hotkey_focus: FocusHandle,
    update_offer: Option<UpdateCheckDto>,
    update_msg: String,
    update_msg_kind: UpdateMsgKind,
    download_progress: Option<f32>,
    checking_update: bool,
    installing_update: bool,
    reverting_update: bool,
    last_tab_seq: u64,
    last_game_seq: u64,
    last_janela_val: String,
    last_som_arq_val: String,

    janela_in: Entity<InputState>,
    atraso_in: Entity<InputState>,
    velocidade_in: Entity<InputState>,
    pausa_loop_in: Entity<InputState>,
    opostas_in: Entity<InputState>,
    som_vol_in: Entity<InputState>,
    som_arq_in: Entity<InputState>,
    osd_opac_in: Entity<InputState>,

    window_picker: Entity<WindowPickerModal>,
    ferramentas: Entity<FerramentasPanel>,
    _subs: Vec<Subscription>,
}

impl Drop for ConfigPage {
    fn drop(&mut self) {
        if self.capturing_hotkey.is_some() {
            let _ = apply_hotkeys(&self.ctx);
        }
    }
}

impl ConfigPage {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let model = cx.global::<GlobalAppModel>().0.clone();
        cx.observe(&model, |this, model, cx| {
            let active_tab = model.read(cx).active_tab;
            if active_tab != TabId::Config && this.capturing_hotkey.is_some() {
                this.finish_hotkey_capture_and_reregister(cx);
            }
            cx.notify();
        })
        .detach();
        set_github_repo(GITHUB_REPO);

        let (ctx, saved_aba, version) = {
            let m = model.read(cx);
            (
                m.ctx.clone(),
                CfgTab::from_str(&m.ui_prefs.cfg_aba),
                m.ctx.app_version.clone(),
            )
        };

        let configured = is_update_configured(&ctx, GITHUB_REPO);
        let initial_offer = if configured {
            cached_update_offer(&version)
        } else {
            None
        };
        let (initial_msg, initial_kind) = if !configured {
            (
                "Esta cópia foi compilada sem o endereço do site ou sem a chave do administrador: atualização desativada."
                    .to_string(),
                UpdateMsgKind::Error,
            )
        } else if let Some(ref o) = initial_offer {
            format_offer_status(o)
        } else {
            (String::new(), UpdateMsgKind::Info)
        };

        let janela_in = cx.new(|cx| {
            InputState::new(window, cx).placeholder("Bloco de Notas, Chrome, o nome do jogo…")
        });
        let atraso_in = cx.new(|cx| InputState::new(window, cx));
        let velocidade_in = cx.new(|cx| InputState::new(window, cx));
        let pausa_loop_in = cx.new(|cx| InputState::new(window, cx));
        let opostas_in = cx.new(|cx| InputState::new(window, cx).placeholder("W↔S, A↔D"));
        let som_vol_in = cx.new(|cx| InputState::new(window, cx));
        let som_arq_in = cx.new(|cx| InputState::new(window, cx).placeholder(r"C:\Sons\aviso.wav"));
        let osd_opac_in = cx.new(|cx| InputState::new(window, cx));

        let mut subs = Vec::new();
        let bind_str = |subs: &mut Vec<Subscription>,
                        cx: &mut Context<Self>,
                        window: &mut Window,
                        ent: &Entity<InputState>,
                        key: &'static str,
                        trim: bool| {
            subs.push(cx.subscribe_in(
                ent,
                window,
                move |this, inp, ev: &InputEvent, window, cx| {
                    if matches!(ev, InputEvent::Blur | InputEvent::PressEnter { .. }) {
                        let raw = inp.read(cx).value().to_string();
                        let val = if trim { raw.trim().to_string() } else { raw };
                        let ok = this.save_key(key, json!(val), Some(window), cx);
                        if ok && trim {
                            inp.update(cx, |i, cx| i.set_value(val, window, cx));
                        }
                    }
                },
            ));
        };
        let bind_f64 = |subs: &mut Vec<Subscription>,
                        cx: &mut Context<Self>,
                        window: &mut Window,
                        ent: &Entity<InputState>,
                        key: &'static str| {
            subs.push(cx.subscribe_in(
                ent,
                window,
                move |this, inp, ev: &InputEvent, window, cx| {
                    if matches!(ev, InputEvent::Blur | InputEvent::PressEnter { .. }) {
                        let raw = inp.read(cx).value().trim().replace(',', ".");
                        match raw.parse::<f64>() {
                            Ok(n) if n.is_finite() => {
                                let _ = this.save_key(key, json!(n), Some(window), cx);
                            }
                            _ => {
                                this.revert_input(key, window, cx);
                                cx.notify();
                            }
                        }
                    }
                },
            ));
        };
        let bind_i64 = |subs: &mut Vec<Subscription>,
                        cx: &mut Context<Self>,
                        window: &mut Window,
                        ent: &Entity<InputState>,
                        key: &'static str| {
            subs.push(cx.subscribe_in(
                ent,
                window,
                move |this, inp, ev: &InputEvent, window, cx| {
                    if matches!(ev, InputEvent::Blur | InputEvent::PressEnter { .. }) {
                        let raw = inp.read(cx).value().trim().replace(',', ".");
                        match raw.parse::<f64>() {
                            Ok(n) if n.is_finite() => {
                                let rounded = n.round() as i64;
                                let _ = this.save_key(key, json!(rounded), Some(window), cx);
                            }
                            _ => {
                                this.revert_input(key, window, cx);
                                cx.notify();
                            }
                        }
                    }
                },
            ));
        };

        bind_str(&mut subs, cx, window, &janela_in, "janela", true);
        bind_i64(&mut subs, cx, window, &atraso_in, "atraso");
        bind_f64(&mut subs, cx, window, &velocidade_in, "velocidade");
        bind_f64(&mut subs, cx, window, &pausa_loop_in, "pausa_loop");
        bind_str(&mut subs, cx, window, &opostas_in, "teclas_opostas", true);
        bind_f64(&mut subs, cx, window, &som_vol_in, "som_volume");
        bind_str(&mut subs, cx, window, &som_arq_in, "som_arquivo", true);
        bind_i64(&mut subs, cx, window, &osd_opac_in, "osd_opacidade");

        let window_picker = cx.new(WindowPickerModal::new);
        let ferramentas = cx.new(|cx| FerramentasPanel::new(window, cx));
        let hotkey_focus = cx.focus_handle();

        let mut page = Self {
            ctx,
            aba: saved_aba,
            field_errors: HashMap::new(),
            capturing_hotkey: None,
            live_modifiers: (false, false, false),
            hotkey_focus,
            update_offer: initial_offer,
            update_msg: initial_msg,
            update_msg_kind: initial_kind,
            download_progress: None,
            checking_update: false,
            installing_update: false,
            reverting_update: false,
            last_tab_seq: u64::MAX,
            last_game_seq: u64::MAX,
            last_janela_val: String::new(),
            last_som_arq_val: String::new(),
            janela_in,
            atraso_in,
            velocidade_in,
            pausa_loop_in,
            opostas_in,
            som_vol_in,
            som_arq_in,
            osd_opac_in,
            window_picker,
            ferramentas,
            _subs: subs,
        };
        page.sync_inputs(window, cx);
        page
    }

    fn revert_input(&mut self, key: &str, window: &mut Window, cx: &mut gpui_kit::App) {
        let model = cx.global::<GlobalAppModel>().0.clone();
        let m = model.read(cx);
        let (ent, val) = match key {
            "janela" => (&self.janela_in, m.cfg_str("janela", "")),
            "atraso" => (&self.atraso_in, format!("{}", m.cfg_i64("atraso", 3))),
            "velocidade" => (
                &self.velocidade_in,
                format!("{}", m.cfg_f64("velocidade", 1.0)),
            ),
            "pausa_loop" => (
                &self.pausa_loop_in,
                format!("{}", m.cfg_f64("pausa_loop", 1.0)),
            ),
            "teclas_opostas" => (
                &self.opostas_in,
                m.cfg_str("teclas_opostas", DEFAULT_TECLAS_OPOSTAS),
            ),
            "som_volume" => (
                &self.som_vol_in,
                format!("{}", m.cfg_f64("som_volume", 37.0).round() as i64),
            ),
            "som_arquivo" => (&self.som_arq_in, m.cfg_str("som_arquivo", "")),
            "osd_opacidade" => (
                &self.osd_opac_in,
                format!("{}", m.cfg_i64("osd_opacidade", 88)),
            ),
            _ => return,
        };
        ent.update(cx, |i, cx| i.set_value(val, window, cx));
    }

    fn sync_inputs(&mut self, window: &mut Window, cx: &mut gpui_kit::App) {
        let model = cx.global::<GlobalAppModel>().0.clone();
        let (janela, atraso, vel, pausa_loop, opostas, som_vol, som_arq, osd_opac) = {
            let m = model.read(cx);
            let op_raw = m.cfg_str("teclas_opostas", DEFAULT_TECLAS_OPOSTAS);
            let op = if op_raw.is_empty() {
                DEFAULT_TECLAS_OPOSTAS.to_string()
            } else {
                op_raw
            };
            (
                m.cfg_str("janela", ""),
                format!("{}", m.cfg_i64("atraso", 3)),
                format!("{}", m.cfg_f64("velocidade", 1.0)),
                format!("{}", m.cfg_f64("pausa_loop", 1.0)),
                op,
                format!("{}", m.cfg_f64("som_volume", 37.0).round() as i64),
                m.cfg_str("som_arquivo", ""),
                format!("{}", m.cfg_i64("osd_opacidade", 88)),
            )
        };
        let mut set = |ent: &Entity<InputState>, v: String, cx: &mut gpui_kit::App| {
            ent.update(cx, |i, cx| i.set_value(v, window, cx));
        };
        self.last_janela_val = janela.clone();
        self.last_som_arq_val = som_arq.clone();
        set(&self.janela_in, janela, cx);
        set(&self.atraso_in, atraso, cx);
        set(&self.velocidade_in, vel, cx);
        set(&self.pausa_loop_in, pausa_loop, cx);
        set(&self.opostas_in, opostas, cx);
        set(&self.som_vol_in, som_vol, cx);
        set(&self.som_arq_in, som_arq, cx);
        set(&self.osd_opac_in, osd_opac, cx);
    }

    fn finish_hotkey_capture_and_reregister(&mut self, cx: &mut Context<Self>) {
        if self.capturing_hotkey.take().is_some() {
            self.live_modifiers = (false, false, false);
            let model = cx.global::<GlobalAppModel>().0.clone();
            let conflicts = apply_hotkeys(&self.ctx);
            model.update(cx, |m, cx| {
                m.hotkey_conflicts = conflicts;
                cx.notify();
            });
        }
    }

    fn save_key(
        &mut self,
        key: &'static str,
        val: Value,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) -> bool {
        let model = cx.global::<GlobalAppModel>().0.clone();
        let res = model.update(cx, |m, cx| {
            let r = m.save_config_patch(vec![(key.to_string(), val)], cx);
            cx.notify();
            r
        });
        match res {
            Ok(()) => {
                self.field_errors.remove(key);
                cx.notify();
                true
            }
            Err(e) => {
                self.field_errors.insert(key, e);
                if let Some(w) = window {
                    self.revert_input(key, w, cx);
                }
                cx.notify();
                false
            }
        }
    }

    fn render_hotkey_row(
        &self,
        layout: ConfigLayout,
        id_idx: usize,
        cfg_key: &'static str,
        label: &'static str,
        help: &'static str,
        default_val: &'static str,
        current_val: String,
        conflict: Option<String>,
        pal: AppPalette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let capturing_this = self.capturing_hotkey == Some(cfg_key);
        let parts = if current_val.is_empty() {
            split_hotkey_parts(default_val)
        } else {
            split_hotkey_parts(&current_val)
        };

        let mut badges = div().flex().items_center().gap(px(5.0));
        if capturing_this {
            let (ctrl, alt, shift) = self.live_modifiers;
            let mut held: Vec<&'static str> = Vec::new();
            if ctrl {
                held.push("Ctrl");
            }
            if alt {
                held.push("Alt");
            }
            if shift {
                held.push("Shift");
            }
            for (i, m) in held.iter().enumerate() {
                if i > 0 {
                    badges =
                        badges.child(div().text_size(px(11.0)).text_color(pal.mudo).child("+"));
                }
                badges = badges.child(kbd_badge(*m, true, pal));
            }
            if !held.is_empty() {
                badges = badges.child(div().text_size(px(11.0)).text_color(pal.mudo).child("+"));
            }
            badges = badges.child(kbd_badge_waiting(pal));
        } else {
            for (i, p) in parts.iter().enumerate() {
                if i > 0 {
                    badges =
                        badges.child(div().text_size(px(11.0)).text_color(pal.mudo).child("+"));
                }
                badges = badges.child(kbd_badge(p.clone(), false, pal));
            }
        }

        let mut ctl_col = div().flex().flex_col().child(
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .child(badges)
                .child(
                    btn(
                        ("hk-chg", id_idx),
                        "Mudar",
                        BtnVariant::Default,
                        BtnSize::Normal,
                        capturing_this,
                        pal,
                    )
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.field_errors.remove(cfg_key);
                        this.capturing_hotkey = Some(cfg_key);
                        this.live_modifiers = (false, false, false);
                        suspend_hotkeys(&this.ctx);
                        this.hotkey_focus.focus(window, cx);
                        cx.notify();
                    })),
                )
                .child(
                    btn(
                        ("hk-def", id_idx),
                        "Padrão",
                        BtnVariant::Subtle,
                        BtnSize::Normal,
                        capturing_this,
                        pal,
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.field_errors.remove(cfg_key);
                        let _ = this.save_key(cfg_key, json!(default_val), None, cx);
                    })),
                ),
        );

        if capturing_this {
            ctl_col = ctl_col.child(
                div()
                    .mt(px(6.0))
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .text_size(px(12.0))
                    .text_color(pal.acento)
                    .child(div().size(px(7.0)).flex_shrink_0().rounded_full().bg(pal.acento))
                    .child("Segure Ctrl, Alt ou Shift e aperte a tecla final. Uma tecla sozinha também vale. Esc cancela."),
            );
        }

        let err = self
            .field_errors
            .get(cfg_key)
            .map(String::as_str)
            .or(conflict.as_deref());
        render_cfg_row(
            layout,
            label,
            help,
            None,
            err,
            ctl_col.into_any_element(),
            pal,
        )
        .into_any_element()
    }

    fn run_check_updates(&mut self, cx: &mut Context<Self>) {
        if self.checking_update || self.installing_update || self.reverting_update {
            return;
        }
        self.checking_update = true;
        self.update_msg = "Procurando…".into();
        self.update_msg_kind = UpdateMsgKind::Info;
        let ctx = self.ctx.clone();
        let entity = cx.entity().clone();
        cx.spawn(async move |_, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { check_updates_with_repo(&ctx, GITHUB_REPO) })
                .await;
            let () = cx.update(|cx| {
                entity.update(cx, |this, cx| {
                    this.checking_update = false;
                    match res {
                        Ok(offer) => {
                            let (txt, kind) = format_offer_status(&offer);
                            this.update_msg = txt;
                            this.update_msg_kind = kind;
                            this.update_offer = Some(offer);
                        }
                        Err(e) => {
                            this.update_msg = e;
                            this.update_msg_kind = UpdateMsgKind::Error;
                        }
                    }
                    cx.notify();
                });
            });
        })
        .detach();
        cx.notify();
    }

    fn run_install_update(&mut self, cx: &mut Context<Self>) {
        let Some(offer) = self.update_offer.clone().filter(|o| o.has_update) else {
            return;
        };
        if self.checking_update || self.installing_update || self.reverting_update {
            return;
        }
        let Some(lock_guard) = try_acquire_update_lock() else {
            self.update_msg = "Já há uma atualização em andamento.".into();
            self.update_msg_kind = UpdateMsgKind::Error;
            cx.notify();
            return;
        };
        if self.ctx.run.running.load(Ordering::SeqCst) {
            drop(lock_guard);
            self.update_msg = "Pare a gravação ou a reprodução antes de atualizar.".into();
            self.update_msg_kind = UpdateMsgKind::Error;
            cx.notify();
            return;
        }
        self.installing_update = true;
        self.download_progress = Some(0.15);
        self.update_msg = "Baixando e conferindo…".into();
        self.update_msg_kind = UpdateMsgKind::Info;
        let ctx = self.ctx.clone();
        let entity = cx.entity().clone();
        cx.spawn(async move |_, cx| {
            let ctx_dl = ctx.clone();
            let offer_dl = offer.clone();
            let dl_res = cx
                .background_executor()
                .spawn(async move { download_and_verify_update(&ctx_dl, &offer_dl) })
                .await;
            let bytes = match dl_res {
                Ok(b) => b,
                Err(e) => {
                    drop(lock_guard);
                    let () = cx.update(|cx| {
                        entity.update(cx, |this, cx| {
                            this.installing_update = false;
                            this.download_progress = None;
                            this.update_msg = e;
                            this.update_msg_kind = UpdateMsgKind::Error;
                            cx.notify();
                        });
                    });
                    return;
                }
            };

            let () = cx.update(|cx| {
                entity.update(cx, |this, cx| {
                    this.download_progress = Some(1.0);
                    cx.notify();
                });
            });

            ctx.emit_log(
                "atualizador",
                format!("⬆ Instalando a versão {}…", offer.version),
            );
            let ctx_inst = ctx.clone();
            let inst_res = cx
                .background_executor()
                .spawn(async move {
                    let _guard = lock_guard;
                    let cfg_dir = ctx_inst.config_path().parent().map_or_else(
                        || ctx_inst.base_dir.join("config"),
                        std::path::Path::to_path_buf,
                    );
                    let r = install::instalar_com_confirmacao(
                        &ctx_inst.exe_path,
                        &bytes,
                        &cfg_dir,
                        &offer.version,
                        &offer.notes,
                    );
                    if let Err(ref e) = r {
                        record_network_log(&format!("instalação falhou: {e}"));
                        write_update_log(&ctx_inst);
                    }
                    r
                })
                .await;

            let () = cx.update(|cx| match inst_res {
                Ok(()) => {
                    entity.update(cx, |this, cx| {
                        this.installing_update = false;
                        this.update_msg = "Reiniciando…".into();
                        this.update_msg_kind = UpdateMsgKind::Ok;
                        cx.notify();
                    });
                    let model = cx.global::<GlobalAppModel>().0.clone();
                    model.update(cx, |m, _| {
                        m.explicit_quit = true;
                        m.ctx.run.request_stop();
                        m.tray.shutdown();
                    });
                    cx.quit();
                }
                Err(e) => {
                    entity.update(cx, |this, cx| {
                        this.installing_update = false;
                        this.download_progress = None;
                        this.update_msg = e;
                        this.update_msg_kind = UpdateMsgKind::Error;
                        cx.notify();
                    });
                }
            });
        })
        .detach();
        cx.notify();
    }

    fn run_revert_update(&mut self, cx: &mut Context<Self>) {
        if self.checking_update || self.installing_update || self.reverting_update {
            return;
        }
        let Some(lock_guard) = try_acquire_update_lock() else {
            self.update_msg = "Já há uma atualização em andamento.".into();
            self.update_msg_kind = UpdateMsgKind::Error;
            cx.notify();
            return;
        };
        if self.ctx.run.running.load(Ordering::SeqCst) {
            drop(lock_guard);
            self.update_msg = "Pare a gravação ou a reprodução antes de voltar de versão.".into();
            self.update_msg_kind = UpdateMsgKind::Error;
            cx.notify();
            return;
        }
        self.reverting_update = true;
        self.update_msg = "Voltando à versão anterior…".into();
        self.update_msg_kind = UpdateMsgKind::Info;
        let ctx = self.ctx.clone();
        let entity = cx.entity().clone();
        cx.spawn(async move |_, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    let _guard = lock_guard;
                    let cfg_dir = ctx
                        .config_path()
                        .parent()
                        .map_or_else(|| ctx.base_dir.join("config"), std::path::Path::to_path_buf);
                    install::reverter_com_confirmacao(&ctx.exe_path, &cfg_dir)
                })
                .await;
            let () = cx.update(|cx| match res {
                Ok(()) => {
                    entity.update(cx, |this, cx| {
                        this.reverting_update = false;
                        this.update_msg = "Reiniciando…".into();
                        this.update_msg_kind = UpdateMsgKind::Ok;
                        cx.notify();
                    });
                    let model = cx.global::<GlobalAppModel>().0.clone();
                    model.update(cx, |m, _| {
                        m.explicit_quit = true;
                        m.ctx.run.request_stop();
                        m.tray.shutdown();
                    });
                    cx.quit();
                }
                Err(e) => {
                    entity.update(cx, |this, cx| {
                        this.reverting_update = false;
                        this.update_msg = e;
                        this.update_msg_kind = UpdateMsgKind::Error;
                        cx.notify();
                    });
                }
            });
        })
        .detach();
        cx.notify();
    }

    fn run_copy_diagnostics(&mut self, cx: &mut Context<Self>) {
        let ctx = self.ctx.clone();
        let entity = cx.entity().clone();
        cx.spawn(async move |_, cx| {
            let diag_text = cx
                .background_executor()
                .spawn(async move { build_update_diagnostics(&ctx, GITHUB_REPO) })
                .await;
            let () = cx.update(|cx| {
                cx.write_to_clipboard(ClipboardItem::new_string(diag_text));
                entity.update(cx, |this, cx| {
                    this.update_msg =
                        "Diagnóstico copiado. Cole numa mensagem para o suporte.".into();
                    this.update_msg_kind = UpdateMsgKind::Ok;
                    cx.notify();
                });
            });
        })
        .detach();
    }
}

impl Render for ConfigPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let model = cx.global::<GlobalAppModel>().0.clone();
        let (
            pal,
            layout,
            tema,
            coord_str,
            perfil_cpu,
            captura_modo,
            som_tipo,
            janela_val,
            som_arq_val,
            checar_janela,
            icone_bandeja,
            teclado,
            gravar_roda,
            som_gravacao,
            som_repro,
            som_volta,
            som_contagem,
            atu_abrir,
            version,
            can_revert,
            conflicts,
            tab_seq,
            game_seq,
            hk_pausar,
            hk_parar,
            hk_gravar,
            hk_reproduzir,
            hk_passo,
        ) = {
            let m = model.read(cx);
            (
                AppPalette::for_tema(m.tema()),
                m.config_layout,
                m.tema(),
                m.cfg_str("coordenadas", "rodape"),
                m.cfg_str("perfil_cpu", "normal"),
                m.cfg_str("captura_modo", "auto"),
                m.cfg_str("som_tipo", "sino"),
                m.cfg_str("janela", ""),
                m.cfg_str("som_arquivo", ""),
                m.cfg_bool("checar_janela", true),
                m.cfg_bool("icone_bandeja", true),
                m.cfg_bool("teclado", true),
                m.cfg_bool("gravar_roda", true),
                m.cfg_bool("som_gravacao", true),
                m.cfg_bool("som_reproducao", true),
                m.cfg_bool("som_volta", false),
                m.cfg_bool("som_contagem", false),
                m.cfg_bool("atualizar_ao_abrir", true),
                m.ctx.app_version.clone(),
                m.update_info.can_revert,
                m.hotkey_conflicts.clone(),
                m.tab_visit_seq,
                m.game_changed_seq,
                m.cfg_str("atalho_pausar", "F8"),
                m.cfg_str("atalho_parar", "F9"),
                m.cfg_str("atalho_gravar", "F10"),
                m.cfg_str("atalho_reproduzir", "F11"),
                m.cfg_str("atalho_passo", "F6"),
            )
        };

        if tab_seq != self.last_tab_seq {
            self.last_tab_seq = tab_seq;
            self.finish_hotkey_capture_and_reregister(cx);
            if self.update_offer.is_none()
                && is_update_configured(&self.ctx, GITHUB_REPO)
                && let Some(o) = cached_update_offer(&version)
            {
                let (txt, kind) = format_offer_status(&o);
                self.update_msg = txt;
                self.update_msg_kind = kind;
                self.update_offer = Some(o);
            }
        }

        if game_seq == self.last_game_seq {
            if janela_val != self.last_janela_val {
                self.last_janela_val = janela_val.clone();
                let v = janela_val.clone();
                self.janela_in
                    .update(cx, |i, cx| i.set_value(v, window, cx));
            }
            if som_arq_val != self.last_som_arq_val {
                self.last_som_arq_val = som_arq_val.clone();
                let v = som_arq_val.clone();
                self.som_arq_in
                    .update(cx, |i, cx| i.set_value(v, window, cx));
            }
        } else {
            self.last_game_seq = game_seq;
            self.sync_inputs(window, cx);
            self.ferramentas.update(cx, |f, cx| f.load_buttons(cx));
        }

        let show_sec = |tab: CfgTab| layout == ConfigLayout::Lista || self.aba == tab;

        let top = div()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap(px(12.0))
            .child(
                div()
                    .text_size(px(22.0))
                    .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                    .text_color(pal.texto)
                    .child("Configurações"),
            )
            .child(
                div()
                    .flex()
                    .border_1()
                    .border_color(pal.borda)
                    .bg(pal.campo)
                    .child(
                        div()
                            .id("cfg-lay-abas")
                            .w(px(40.0))
                            .h(px(36.0))
                            .border_r_1()
                            .border_color(pal.borda)
                            .flex()
                            .items_center()
                            .justify_center()
                            .bg(if layout == ConfigLayout::Abas {
                                pal.acento
                            } else {
                                pal.campo
                            })
                            .cursor(CursorStyle::PointingHand)
                            .on_click(cx.listener(|_, _, _, cx| {
                                let model = cx.global::<GlobalAppModel>().0.clone();
                                model.update(cx, |m, cx| {
                                    m.set_config_layout(ConfigLayout::Abas);
                                    cx.notify();
                                });
                            }))
                            .child(
                                svg()
                                    .path("icons/layout-tabs.svg")
                                    .size(px(22.0))
                                    .text_color(if layout == ConfigLayout::Abas {
                                        pal.sobre_acento
                                    } else {
                                        pal.mudo
                                    }),
                            ),
                    )
                    .child(
                        div()
                            .id("cfg-lay-lista")
                            .w(px(40.0))
                            .h(px(36.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .bg(if layout == ConfigLayout::Lista {
                                pal.acento
                            } else {
                                pal.campo
                            })
                            .cursor(CursorStyle::PointingHand)
                            .on_click(cx.listener(|_, _, _, cx| {
                                let model = cx.global::<GlobalAppModel>().0.clone();
                                model.update(cx, |m, cx| {
                                    m.set_config_layout(ConfigLayout::Lista);
                                    cx.notify();
                                });
                            }))
                            .child(
                                svg()
                                    .path("icons/layout-list.svg")
                                    .size(px(22.0))
                                    .text_color(if layout == ConfigLayout::Lista {
                                        pal.sobre_acento
                                    } else {
                                        pal.mudo
                                    }),
                            ),
                    ),
            );

        let mut page_col = div()
            .w_full()
            .min_w_0()
            .px(px(32.0))
            .py(px(28.0))
            .flex()
            .flex_col()
            .gap(px(16.0))
            .track_focus(&self.hotkey_focus)
            .on_modifiers_changed(cx.listener(|this, ev: &ModifiersChangedEvent, _, cx| {
                if this.capturing_hotkey.is_some() {
                    this.live_modifiers =
                        (ev.modifiers.control, ev.modifiers.alt, ev.modifiers.shift);
                    cx.notify();
                }
            }))
            .on_key_down(cx.listener(|this, ev: &gpui_kit::KeyDownEvent, _, cx| {
                let Some(cfg_key) = this.capturing_hotkey else {
                    return;
                };
                if ev.keystroke.key.eq_ignore_ascii_case("escape") {
                    this.finish_hotkey_capture_and_reregister(cx);
                    cx.notify();
                    return;
                }
                if let Some(combo) = format_gpui_keystroke(&ev.keystroke) {
                    this.capturing_hotkey = None;
                    this.live_modifiers = (false, false, false);
                    let ok = this.save_key(cfg_key, json!(combo), None, cx);
                    if !ok {
                        let model = cx.global::<GlobalAppModel>().0.clone();
                        let conflicts = apply_hotkeys(&this.ctx);
                        model.update(cx, |m, cx| {
                            m.hotkey_conflicts = conflicts;
                            cx.notify();
                        });
                    }
                    cx.notify();
                }
            }))
            .child(top);

        if layout == ConfigLayout::Abas {
            let mut tab_bar = div()
                .mt(px(6.0))
                .mb(px(16.0))
                .flex()
                .flex_wrap()
                .border_b_1()
                .border_color(pal.borda)
                .gap(px(2.0));
            for (tab, label) in ABAS {
                let active = self.aba == tab;
                tab_bar = tab_bar.child(
                    div()
                        .id(("cfg-tab", tab as usize))
                        .px(px(16.0))
                        .py(px(9.0))
                        .text_size(px(13.0))
                        .cursor(CursorStyle::PointingHand)
                        .bg(if active {
                            pal.botao
                        } else {
                            gpui_kit::transparent_black()
                        })
                        .text_color(if active { pal.texto } else { pal.mudo })
                        .when(!active, |d| d.hover(move |s| s.text_color(pal.texto)))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.finish_hotkey_capture_and_reregister(cx);
                            this.aba = tab;
                            let model = cx.global::<GlobalAppModel>().0.clone();
                            model.update(cx, |m, _| m.set_cfg_aba(tab.as_str()));
                            cx.notify();
                        }))
                        .child(label),
                );
            }
            page_col = page_col.child(tab_bar);
        }

        let mut body_col =
            div()
                .w_full()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(if layout == ConfigLayout::Abas {
                    14.0
                } else {
                    16.0
                }));

        if show_sec(CfgTab::Geral) {
            let janela_dica = if janela_val.trim().to_ascii_lowercase().starts_with("exe:") {
                let p = janela_val.trim()[4..].trim();
                format!("Reconhecendo pelo programa {p} (o título pode mudar).")
            } else if !janela_val.trim().is_empty() {
                "Reconhecendo pelo título.".to_string()
            } else {
                "Vazio: ao gravar, o app usa a janela do seu primeiro clique.".to_string()
            };

            let ent_c = cx.entity().clone();
            let sw_checar =
                toggle_switch("cfg-sw-ch", checar_janela, false, pal, move |n, _, cx| {
                    ent_c.update(cx, |this, cx| {
                        let _ = this.save_key("checar_janela", json!(n), None, cx);
                    });
                });
            let ent_b = cx.entity().clone();
            let sw_bandeja =
                toggle_switch("cfg-sw-bd", icone_bandeja, false, pal, move |n, _, cx| {
                    ent_b.update(cx, |this, cx| {
                        let _ = this.save_key("icone_bandeja", json!(n), None, cx);
                    });
                });
            let ent_t = cx.entity().clone();
            let seg_tema = segmented_buttons(
                "cfg-seg-tema",
                &[(TemaId::Escuro, "Escuro"), (TemaId::Claro, "Claro")],
                &tema,
                false,
                pal,
                move |t, _, cx| {
                    ent_t.update(cx, |this, cx| {
                        let _ = this.save_key("tema", json!(t.as_str()), None, cx);
                    });
                },
            );
            let coord_val: &'static str = match coord_str.as_str() {
                "topo" => "topo",
                "oculto" => "oculto",
                _ => "rodape",
            };
            let ent_co = cx.entity().clone();
            let seg_coord = segmented_buttons(
                "cfg-seg-coord",
                &[
                    ("topo", "Topo"),
                    ("rodape", "Rodapé"),
                    ("oculto", "Não mostrar"),
                ],
                &coord_val,
                false,
                pal,
                move |v: &str, _, cx| {
                    let s = v.to_string();
                    ent_co.update(cx, |this, cx| {
                        let _ = this.save_key("coordenadas", json!(s), None, cx);
                    });
                },
            );
            let cpu_val: &'static str = match perfil_cpu.as_str() {
                "leve" => "leve",
                "rapido" => "rapido",
                _ => "normal",
            };
            let ent_cpu = cx.entity().clone();
            let seg_cpu = segmented_buttons(
                "cfg-seg-cpu",
                &[("leve", "Leve"), ("normal", "Normal"), ("rapido", "Rápido")],
                &cpu_val,
                false,
                pal,
                move |v: &str, _, cx| {
                    let s = v.to_string();
                    ent_cpu.update(cx, |this, cx| {
                        let _ = this.save_key("perfil_cpu", json!(s), None, cx);
                    });
                },
            );
            let cap_val: &'static str = match captura_modo.as_str() {
                "wgc" => "wgc",
                "gdi" => "gdi",
                _ => "auto",
            };
            let ent_cap = cx.entity().clone();
            let seg_cap = segmented_buttons(
                "cfg-seg-cap",
                &[("auto", "Automático"), ("wgc", "WGC"), ("gdi", "GDI")],
                &cap_val,
                false,
                pal,
                move |v: &str, _, cx| {
                    let s = v.to_string();
                    ent_cap.update(cx, |this, cx| {
                        let _ = this.save_key("captura_modo", json!(s), None, cx);
                    });
                },
            );

            let janela_ctl = div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(10.0))
                .when(layout == ConfigLayout::Abas, gpui_kit::Styled::w_full)
                .child(
                    if layout == ConfigLayout::Lista {
                        div().w(px(260.0))
                    } else {
                        div().flex_1().min_w(px(220.0)).max_w(px(360.0))
                    }
                    .child(styled_input(&self.janela_in, pal)),
                )
                .child(
                    btn(
                        "cfg-pick-win",
                        "Escolher janela…",
                        BtnVariant::Primary,
                        BtnSize::Normal,
                        false,
                        pal,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        let ent = cx.entity().clone();
                        let atual = cx
                            .global::<GlobalAppModel>()
                            .0
                            .read(cx)
                            .cfg_str("janela", "");
                        this.window_picker.update(cx, |wp, cx| {
                            wp.open_modal(&atual, cx, move |chosen, cx| {
                                ent.update(cx, |this, cx| {
                                    let _ = this.save_key("janela", json!(chosen), None, cx);
                                });
                            });
                            cx.notify();
                        });
                    })),
                )
                .into_any_element();

            body_col = push_group(
                body_col,
                layout,
                "Jogo",
                None,
                vec![
                    render_cfg_row(
                        layout,
                        "Janela do programa ou jogo",
                        "Parte do título basta (ex.: Bloco de Notas, Chrome, o nome do jogo). Gravar e reproduzir só mexem nessa janela.",
                        Some(&janela_dica),
                        self.field_errors.get("janela").map(String::as_str),
                        janela_ctl,
                        pal,
                    )
                    .into_any_element(),
                    render_cfg_row(
                        layout,
                        "Conferir a janela antes de clicar",
                        "Traz a janela do jogo para a frente e só clica se ela estiver ativa. Recomendado.",
                        None,
                        self.field_errors.get("checar_janela").map(String::as_str),
                        sw_checar.into_any_element(),
                        pal,
                    )
                    .into_any_element(),
                ],
                pal,
            );
            body_col = push_group(
                body_col,
                layout,
                "Janela",
                None,
                vec![
                    render_cfg_row(
                        layout,
                        "Ícone na bandeja",
                        "Mostra um ícone perto do relógio (cinza parado, verde reproduzindo, amarelo pausado, vermelho gravando) com menu rápido. Com ele ligado, fechar a janela (X) só a esconde; use Sair no menu do ícone para encerrar.",
                        None,
                        self.field_errors.get("icone_bandeja").map(String::as_str),
                        sw_bandeja.into_any_element(),
                        pal,
                    )
                    .into_any_element(),
                ],
                pal,
            );
            body_col = push_group(
                body_col,
                layout,
                "Aparência",
                None,
                vec![
                    render_cfg_row(
                        layout,
                        "Tema",
                        "Cores da janela.",
                        None,
                        self.field_errors.get("tema").map(String::as_str),
                        seg_tema.into_any_element(),
                        pal,
                    )
                    .into_any_element(),
                    render_cfg_row(
                        layout,
                        "Coordenadas do mouse",
                        "Mostra a posição do mouse em tempo real, útil para conferir onde vai um clique.",
                        None,
                        self.field_errors.get("coordenadas").map(String::as_str),
                        seg_coord.into_any_element(),
                        pal,
                    )
                    .into_any_element(),
                ],
                pal,
            );
            body_col = push_group(
                body_col,
                layout,
                "Desempenho e captura",
                None,
                vec![
                    render_cfg_row(
                        layout,
                        "Perfil de CPU",
                        "Limita os núcleos usados pela visão para não derrubar o FPS do jogo em segundo plano.",
                        None,
                        self.field_errors.get("perfil_cpu").map(String::as_str),
                        seg_cpu.into_any_element(),
                        pal,
                    )
                    .into_any_element(),
                    render_cfg_row(
                        layout,
                        "Modo de captura",
                        "WGC sem borda quando disponível; GDI é compatível com qualquer janela.",
                        None,
                        self.field_errors.get("captura_modo").map(String::as_str),
                        seg_cap.into_any_element(),
                        pal,
                    )
                    .into_any_element(),
                ],
                pal,
            );
        }

        if show_sec(CfgTab::Gravacao) {
            let ent_tec = cx.entity().clone();
            let sw_tec = toggle_switch("cfg-sw-tec", teclado, false, pal, move |n, _, cx| {
                ent_tec.update(cx, |this, cx| {
                    let _ = this.save_key("teclado", json!(n), None, cx);
                });
            });
            let ent_rod = cx.entity().clone();
            let sw_rod = toggle_switch("cfg-sw-rod", gravar_roda, false, pal, move |n, _, cx| {
                ent_rod.update(cx, |this, cx| {
                    let _ = this.save_key("gravar_roda", json!(n), None, cx);
                });
            });

            body_col = push_group(
                body_col,
                layout,
                "Gravação",
                None,
                vec![
                    render_cfg_row(
                        layout,
                        "Contagem antes de gravar",
                        "Tempo para você ir até o jogo. Na reprodução e nas rotinas também.",
                        None,
                        self.field_errors.get("atraso").map(String::as_str),
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .child(div().w(px(90.0)).child(styled_input(&self.atraso_in, pal)))
                            .child(div().text_size(px(12.0)).text_color(pal.mudo).child("s"))
                            .into_any_element(),
                        pal,
                    )
                    .into_any_element(),
                    render_cfg_row(
                        layout,
                        "Gravar o teclado",
                        "Registra também as teclas apertadas, não só o mouse.",
                        None,
                        self.field_errors.get("teclado").map(String::as_str),
                        sw_tec.into_any_element(),
                        pal,
                    )
                    .into_any_element(),
                    render_cfg_row(
                        layout,
                        "Gravar a roda do mouse",
                        "Registra também o scroll (rolar para cima ou para baixo) e o repete na reprodução. Desligado, a roda é ignorada.",
                        None,
                        self.field_errors.get("gravar_roda").map(String::as_str),
                        sw_rod.into_any_element(),
                        pal,
                    )
                    .into_any_element(),
                ],
                pal,
            );
            body_col = push_group(
                body_col,
                layout,
                "Reprodução",
                None,
                vec![
                    render_cfg_row(
                        layout,
                        "Velocidade",
                        "1 = igual à gravação; 2 = o dobro; 0,5 = metade.",
                        None,
                        self.field_errors.get("velocidade").map(String::as_str),
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .child(
                                div()
                                    .w(px(90.0))
                                    .child(styled_input(&self.velocidade_in, pal)),
                            )
                            .child(div().text_size(px(12.0)).text_color(pal.mudo).child("×"))
                            .into_any_element(),
                        pal,
                    )
                    .into_any_element(),
                    render_cfg_row(
                        layout,
                        "Pausa entre voltas",
                        "Espera entre uma volta e outra no modo repetir.",
                        None,
                        self.field_errors.get("pausa_loop").map(String::as_str),
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .child(
                                div()
                                    .w(px(90.0))
                                    .child(styled_input(&self.pausa_loop_in, pal)),
                            )
                            .child(div().text_size(px(12.0)).text_color(pal.mudo).child("s"))
                            .into_any_element(),
                        pal,
                    )
                    .into_any_element(),
                ],
                pal,
            );
        }

        if show_sec(CfgTab::Atalhos) {
            let find_conflict = |act: &str| {
                conflicts
                    .iter()
                    .find(|c| c.action == act)
                    .map(|c| c.reason.clone())
            };
            let opostas_ctl = div()
                .w(px(260.0))
                .when(layout == ConfigLayout::Abas, |d| {
                    d.w_full().max_w(px(360.0))
                })
                .child(styled_input(&self.opostas_in, pal))
                .into_any_element();
            body_col = push_group(
                body_col,
                layout,
                "Atalhos de teclado",
                Some("Funcionam mesmo com o jogo em primeiro plano. Clique em Mudar e aperte a tecla (ou Ctrl/Alt/Shift + tecla) que quiser."),
                vec![
                    self.render_hotkey_row(
                        layout,
                        0,
                        "atalho_pausar",
                        "Pausar / continuar",
                        "Pausa a reprodução e continua de onde parou.",
                        "F8",
                        hk_pausar,
                        find_conflict("pausar"),
                        pal,
                        cx,
                    ),
                    self.render_hotkey_row(
                        layout,
                        1,
                        "atalho_parar",
                        "Parar",
                        "Para a gravação ou a reprodução.",
                        "F9",
                        hk_parar,
                        find_conflict("parar"),
                        pal,
                        cx,
                    ),
                    self.render_hotkey_row(
                        layout,
                        2,
                        "atalho_gravar",
                        "Iniciar / parar gravação",
                        "Age no script marcado na página Gravar; apertar de novo termina.",
                        "F10",
                        hk_gravar,
                        find_conflict("gravar"),
                        pal,
                        cx,
                    ),
                    self.render_hotkey_row(
                        layout,
                        3,
                        "atalho_reproduzir",
                        "Iniciar / parar reprodução",
                        "Reproduz o script marcado, do jeito escolhido na página Gravar; apertar de novo para.",
                        "F11",
                        hk_reproduzir,
                        find_conflict("reproduzir"),
                        pal,
                        cx,
                    ),
                    self.render_hotkey_row(
                        layout,
                        4,
                        "atalho_passo",
                        "Próximo passo (editor de script)",
                        "Com o editor aberto e o jogo à frente, executa o próximo evento do script e avança a seleção.",
                        "F6",
                        hk_passo,
                        find_conflict("passo"),
                        pal,
                        cx,
                    ),
                    render_cfg_row(
                        layout,
                        "Teclas opostas (botão Voltar do editor)",
                        "Pares que o Voltar usa para desfazer o movimento: segura a oposta pelo mesmo tempo. Separe por vírgula; use ↔ entre as duas.",
                        None,
                        self.field_errors.get("teclas_opostas").map(String::as_str),
                        opostas_ctl,
                        pal,
                    )
                    .into_any_element(),
                ],
                pal,
            );
        }

        if show_sec(CfgTab::Sons) {
            let ent_sg = cx.entity().clone();
            let sw_sg = toggle_switch("cfg-sw-sg", som_gravacao, false, pal, move |n, _, cx| {
                ent_sg.update(cx, |this, cx| {
                    let _ = this.save_key("som_gravacao", json!(n), None, cx);
                });
            });
            let ent_sr = cx.entity().clone();
            let sw_sr = toggle_switch("cfg-sw-sr", som_repro, false, pal, move |n, _, cx| {
                ent_sr.update(cx, |this, cx| {
                    let _ = this.save_key("som_reproducao", json!(n), None, cx);
                });
            });
            let ent_sv = cx.entity().clone();
            let sw_sv = toggle_switch("cfg-sw-sv", som_volta, false, pal, move |n, _, cx| {
                ent_sv.update(cx, |this, cx| {
                    let _ = this.save_key("som_volta", json!(n), None, cx);
                });
            });
            let ent_sc = cx.entity().clone();
            let sw_sc = toggle_switch("cfg-sw-sc", som_contagem, false, pal, move |n, _, cx| {
                ent_sc.update(cx, |this, cx| {
                    let _ = this.save_key("som_contagem", json!(n), None, cx);
                });
            });
            let st_val: &'static str = match som_tipo.as_str() {
                "gota" => "gota",
                "marimba" => "marimba",
                "discreto" => "discreto",
                "arquivo" => "arquivo",
                _ => "sino",
            };
            let ent_st = cx.entity().clone();
            let seg_st = segmented_buttons(
                "cfg-seg-st",
                &[
                    ("sino", "Sino"),
                    ("gota", "Gota"),
                    ("marimba", "Marimba"),
                    ("discreto", "Discreto"),
                    ("arquivo", "Meu arquivo"),
                ],
                &st_val,
                false,
                pal,
                move |v: &str, _, cx| {
                    let s = v.to_string();
                    ent_st.update(cx, |this, cx| {
                        let _ = this.save_key("som_tipo", json!(s), None, cx);
                    });
                },
            );

            let sound_btn = |id: &'static str, label: &'static str, ev: &'static str| {
                btn(id, label, BtnVariant::Default, BtnSize::Normal, false, pal).on_click(
                    cx.listener(move |_, _, _, cx| {
                        let model = cx.global::<GlobalAppModel>().0.clone();
                        test_sound(&model.read(cx).ctx, ev);
                    }),
                )
            };

            let som_arq_ctl = div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .when(layout == ConfigLayout::Abas, gpui_kit::Styled::w_full)
                .child(
                    if layout == ConfigLayout::Lista {
                        div().w(px(240.0))
                    } else {
                        div().flex_1().max_w(px(360.0))
                    }
                    .child(styled_input(&self.som_arq_in, pal)),
                )
                .child(
                    btn(
                        "snd-pick",
                        "Escolher…",
                        BtnVariant::Default,
                        BtnSize::Normal,
                        false,
                        pal,
                    )
                    .on_click(cx.listener(|_, _, _, cx| {
                        cx.spawn(async move |this_weak, cx| {
                            let picked = cx
                                .background_executor()
                                .spawn(async move { pick_sound_file_sync() })
                                .await;
                            let Some(p) = picked else {
                                return;
                            };
                            let s = p.display().to_string();
                            let _ = this_weak.update(cx, |this, cx| {
                                let _ = this.save_key("som_arquivo", json!(s), None, cx);
                            });
                        })
                        .detach();
                    })),
                )
                .into_any_element();

            body_col = push_group(
                body_col,
                layout,
                "Sons",
                Some("Avisos suaves; nunca atrapalham o jogo."),
                vec![
                    render_cfg_row(
                        layout,
                        "Fim de cada volta",
                        "Um aviso suave quando uma volta do modo repetir termina.",
                        None,
                        self.field_errors.get("som_volta").map(String::as_str),
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .child(sound_btn("snd-v", "Ouvir", "volta"))
                            .child(sw_sv)
                            .into_any_element(),
                        pal,
                    )
                    .into_any_element(),
                    render_cfg_row(
                        layout,
                        "Gravação",
                        "Um toque ao iniciar e outro ao parar a gravação.",
                        None,
                        self.field_errors.get("som_gravacao").map(String::as_str),
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .child(sound_btn("snd-gi", "Ouvir início", "gravar_inicio"))
                            .child(sound_btn("snd-gf", "Ouvir fim", "gravar_fim"))
                            .child(sw_sg)
                            .into_any_element(),
                        pal,
                    )
                    .into_any_element(),
                    render_cfg_row(
                        layout,
                        "Reprodução e rotinas",
                        "Um toque ao iniciar e outro ao terminar.",
                        None,
                        self.field_errors.get("som_reproducao").map(String::as_str),
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .child(sound_btn("snd-ri", "Ouvir início", "repro_inicio"))
                            .child(sound_btn("snd-rf", "Ouvir fim", "repro_fim"))
                            .child(sw_sr)
                            .into_any_element(),
                        pal,
                    )
                    .into_any_element(),
                    render_cfg_row(
                        layout,
                        "Contagem inicial",
                        "Um tique a cada segundo antes de começar.",
                        None,
                        self.field_errors.get("som_contagem").map(String::as_str),
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .child(sound_btn("snd-t", "Ouvir", "tique"))
                            .child(sw_sc)
                            .into_any_element(),
                        pal,
                    )
                    .into_any_element(),
                    render_cfg_row(
                        layout,
                        "Estilo do som",
                        "O timbre dos avisos.",
                        None,
                        self.field_errors.get("som_tipo").map(String::as_str),
                        seg_st.into_any_element(),
                        pal,
                    )
                    .into_any_element(),
                    render_cfg_row(
                        layout,
                        "Volume",
                        "Os sons são sempre suaves; 0 = mudo.",
                        None,
                        self.field_errors.get("som_volume").map(String::as_str),
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .child(div().w(px(90.0)).child(styled_input(&self.som_vol_in, pal)))
                            .child(div().text_size(px(12.0)).text_color(pal.mudo).child("%"))
                            .into_any_element(),
                        pal,
                    )
                    .into_any_element(),
                    render_cfg_row(
                        layout,
                        "Meu arquivo .wav",
                        "Opcional: escolha “Meu arquivo” no estilo para usar. Se sumir, toca o som padrão.",
                        None,
                        self.field_errors.get("som_arquivo").map(String::as_str),
                        som_arq_ctl,
                        pal,
                    )
                    .into_any_element(),
                ],
                pal,
            );
        }

        if show_sec(CfgTab::Osd) {
            let osd_cfg = autoclick_domain::osd::OsdSettings::from_config(&model.read(cx).config);

            let ent_oa = cx.entity().clone();
            let sw_oa = toggle_switch(
                "cfg-sw-osd-ativo",
                osd_cfg.ativo,
                false,
                pal,
                move |n, _, cx| {
                    ent_oa.update(cx, |this, cx| {
                        let _ = this.save_key("osd_ativo", json!(n), None, cx);
                    });
                },
            );

            let modo_val: &'static str = osd_cfg.modo.as_str();
            let ent_om = cx.entity().clone();
            let seg_modo = segmented_buttons(
                "cfg-seg-osd-modo",
                &[
                    ("hud_avisos", "HUD + Avisos"),
                    ("hud", "Só HUD"),
                    ("avisos", "Só avisos"),
                    ("hud_deteccao", "HUD + Detecção"),
                    ("completo", "Tudo"),
                ],
                &modo_val,
                false,
                pal,
                move |v: &str, _, cx| {
                    let s = v.to_string();
                    ent_om.update(cx, |this, cx| {
                        let _ = this.save_key("osd_modo", json!(s), None, cx);
                    });
                },
            );

            let vis_val: &'static str = osd_cfg.visibilidade.as_str();
            let ent_ov = cx.entity().clone();
            let seg_vis = segmented_buttons(
                "cfg-seg-osd-vis",
                &[
                    ("sempre", "Sempre"),
                    ("executando", "Ao executar"),
                    ("segundo_plano", "App oculto"),
                ],
                &vis_val,
                false,
                pal,
                move |v: &str, _, cx| {
                    let s = v.to_string();
                    ent_ov.update(cx, |this, cx| {
                        let _ = this.save_key("osd_visibilidade", json!(s), None, cx);
                    });
                },
            );

            let mk_sw = |id: &'static str, key: &'static str, val: bool, cx: &mut Context<Self>| {
                let ent = cx.entity().clone();
                toggle_switch(id, val, false, pal, move |n, _, cx| {
                    ent.update(cx, |this, cx| {
                        let _ = this.save_key(key, json!(n), None, cx);
                    });
                })
            };
            let sw_est = mk_sw("cfg-sw-osd-est", "osd_estado", osd_cfg.mostrar_estado, cx);
            let sw_met = mk_sw(
                "cfg-sw-osd-met",
                "osd_metricas",
                osd_cfg.mostrar_metricas,
                cx,
            );
            let sw_ata = mk_sw("cfg-sw-osd-ata", "osd_atalhos", osd_cfg.mostrar_atalhos, cx);
            let sw_jog = mk_sw("cfg-sw-osd-jog", "osd_jogo", osd_cfg.mostrar_jogo, cx);
            let sw_crd = mk_sw(
                "cfg-sw-osd-crd",
                "osd_coordenadas",
                osd_cfg.mostrar_coordenadas,
                cx,
            );
            let sw_dst = mk_sw("cfg-sw-osd-dst", "osd_destravado", osd_cfg.destravado, cx);

            let den_val: &'static str = osd_cfg.densidade.as_str();
            let ent_od = cx.entity().clone();
            let seg_den = segmented_buttons(
                "cfg-seg-osd-den",
                &[
                    ("pilula", "Pílula (1 linha)"),
                    ("cartao", "Cartão (2 linhas)"),
                ],
                &den_val,
                false,
                pal,
                move |v: &str, _, cx| {
                    let s = v.to_string();
                    ent_od.update(cx, |this, cx| {
                        let _ = this.save_key("osd_densidade", json!(s), None, cx);
                    });
                },
            );

            let tem_val: &'static str = osd_cfg.tema.as_str();
            let ent_ot = cx.entity().clone();
            let seg_tem = segmented_buttons(
                "cfg-seg-osd-tem",
                &[
                    ("app", "Seguir app"),
                    ("escuro", "Escuro"),
                    ("claro", "Claro"),
                ],
                &tem_val,
                false,
                pal,
                move |v: &str, _, cx| {
                    let s = v.to_string();
                    ent_ot.update(cx, |this, cx| {
                        let _ = this.save_key("osd_tema", json!(s), None, cx);
                    });
                },
            );

            let opac_preset =
                |id: &'static str, pct: i64, label: &'static str, cx: &mut Context<Self>| {
                    let active = i64::from(osd_cfg.opacidade) == pct;
                    btn(
                        id,
                        label,
                        if active {
                            BtnVariant::Primary
                        } else {
                            BtnVariant::Default
                        },
                        BtnSize::Normal,
                        false,
                        pal,
                    )
                    .on_click(cx.listener(move |this, _, window, cx| {
                        if this.save_key("osd_opacidade", json!(pct), Some(window), cx) {
                            this.osd_opac_in
                                .update(cx, |i, cx| i.set_value(pct.to_string(), window, cx));
                        }
                    }))
                };

            let test_toast_btn = btn(
                "osd-test-toast",
                "Testar aviso",
                BtnVariant::Default,
                BtnSize::Normal,
                false,
                pal,
            )
            .on_click(cx.listener(|_, _, _, cx| {
                let model = cx.global::<GlobalAppModel>().0.clone();
                model.read(cx).osd.test_toast(
                    "Aviso de teste do OSD".into(),
                    "Esta mensagem some em 2,6 segundos.".into(),
                    OsdToastKind::Ok,
                );
            }));

            let test_det_btn = btn(
                "osd-test-det",
                "Testar detecção",
                BtnVariant::Default,
                BtnSize::Normal,
                false,
                pal,
            )
            .on_click(cx.listener(|_, _, _, cx| {
                let model = cx.global::<GlobalAppModel>().0.clone();
                let m = model.read(cx);
                let (vx, vy, vw, vh) = m.ctx.ports.capture.virtual_screen_rect();
                let cx_pt = vx + vw / 2;
                let cy_pt = vy + vh / 2;
                m.osd.test_detection(
                    "Botão de teste".into(),
                    0.96,
                    Some((cx_pt - 90, cy_pt - 28, 180, 56)),
                    (cx_pt, cy_pt),
                );
            }));

            let reset_pos_btn = btn(
                "osd-reset-pos",
                "Resetar posição",
                BtnVariant::Default,
                BtnSize::Normal,
                false,
                pal,
            )
            .on_click(cx.listener(|_, _, _, cx| {
                let model = cx.global::<GlobalAppModel>().0.clone();
                model.update(cx, |m, cx| {
                    m.osd.reset_position();
                    let _ = m.save_config_patch(
                        vec![("osd_x".into(), json!(16)), ("osd_y".into(), json!(16))],
                        cx,
                    );
                    cx.notify();
                });
            }));

            body_col = push_group(
                body_col,
                layout,
                "Exibição na tela (OSD)",
                Some("Sobreposição discreta acima do jogo; invisível para a captura do bot. Em jogos em tela cheia exclusiva, use modo janela sem borda."),
                vec![
                    render_cfg_row(
                        layout,
                        "Ativar OSD",
                        "Mostra o indicador flutuante acima de outras janelas sem roubar foco.",
                        None,
                        self.field_errors.get("osd_ativo").map(String::as_str),
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap(px(8.0))
                            .child(test_toast_btn)
                            .child(test_det_btn)
                            .child(sw_oa)
                            .into_any_element(),
                        pal,
                    )
                    .into_any_element(),
                    render_cfg_row(
                        layout,
                        "Formato",
                        "Escolha entre HUD fixo, avisos temporários, overlay de detecções/cliques ou tudo junto.",
                        None,
                        self.field_errors.get("osd_modo").map(String::as_str),
                        seg_modo.into_any_element(),
                        pal,
                    )
                    .into_any_element(),
                    render_cfg_row(
                        layout,
                        "Quando mostrar",
                        "Controle se o OSD aparece sempre, apenas durante execuções ou somente com o app oculto.",
                        None,
                        self.field_errors.get("osd_visibilidade").map(String::as_str),
                        seg_vis.into_any_element(),
                        pal,
                    )
                    .into_any_element(),
                ],
                pal,
            );

            body_col = push_group(
                body_col,
                layout,
                "Informações no OSD",
                Some("Escolha quais blocos aparecem no HUD fixo."),
                vec![
                    render_cfg_row(
                        layout,
                        "Estado atual e cor",
                        "Mostra Parado, Automático, Reproduzindo, Gravando, Pausado ou Contagem com ponto colorido.",
                        None,
                        self.field_errors.get("osd_estado").map(String::as_str),
                        sw_est.into_any_element(),
                        pal,
                    )
                    .into_any_element(),
                    render_cfg_row(
                        layout,
                        "Métricas ao vivo",
                        "Tempo decorrido, número de ações/cliques, partida/etapa e último alvo.",
                        None,
                        self.field_errors.get("osd_metricas").map(String::as_str),
                        sw_met.into_any_element(),
                        pal,
                    )
                    .into_any_element(),
                    render_cfg_row(
                        layout,
                        "Lembrete de atalhos",
                        "Exibe os atalhos úteis para o estado atual (ex.: F8 Pausar · F9 Parar).",
                        None,
                        self.field_errors.get("osd_atalhos").map(String::as_str),
                        sw_ata.into_any_element(),
                        pal,
                    )
                    .into_any_element(),
                    render_cfg_row(
                        layout,
                        "Nome do jogo ativo",
                        "Mostra qual perfil de jogo está carregado.",
                        None,
                        self.field_errors.get("osd_jogo").map(String::as_str),
                        sw_jog.into_any_element(),
                        pal,
                    )
                    .into_any_element(),
                    render_cfg_row(
                        layout,
                        "Coordenadas do cursor (X, Y)",
                        "Atualiza a posição do mouse ao vivo no OSD (pode deixar desligado para economizar ainda mais CPU).",
                        None,
                        self.field_errors.get("osd_coordenadas").map(String::as_str),
                        sw_crd.into_any_element(),
                        pal,
                    )
                    .into_any_element(),
                ],
                pal,
            );

            body_col = push_group(
                body_col,
                layout,
                "Aparência e posição",
                Some("Os cliques atravessam o OSD por padrão. Para arrastá-lo livremente, segure Alt sobre ele ou ative “Destravar posição”."),
                vec![
                    render_cfg_row(
                        layout,
                        "Densidade",
                        "Pílula compacta em 1 linha ou cartão estruturado em 2 linhas.",
                        None,
                        self.field_errors.get("osd_densidade").map(String::as_str),
                        seg_den.into_any_element(),
                        pal,
                    )
                    .into_any_element(),
                    render_cfg_row(
                        layout,
                        "Tema do OSD",
                        "Pode seguir o tema do app ou ficar sempre escuro/claro.",
                        None,
                        self.field_errors.get("osd_tema").map(String::as_str),
                        seg_tem.into_any_element(),
                        pal,
                    )
                    .into_any_element(),
                    render_cfg_row(
                        layout,
                        "Opacidade do fundo",
                        "Valor entre 45% e 100%.",
                        None,
                        self.field_errors.get("osd_opacidade").map(String::as_str),
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap(px(6.0))
                            .child(div().w(px(76.0)).child(styled_input(&self.osd_opac_in, pal)))
                            .child(div().text_size(px(12.0)).text_color(pal.mudo).child("%"))
                            .child(opac_preset("osd-op-60", 60, "60%", cx))
                            .child(opac_preset("osd-op-75", 75, "75%", cx))
                            .child(opac_preset("osd-op-88", 88, "88%", cx))
                            .child(opac_preset("osd-op-100", 100, "100%", cx))
                            .into_any_element(),
                        pal,
                    )
                    .into_any_element(),
                    render_cfg_row(
                        layout,
                        "Destravar posição para arrastar",
                        "Quando desligado, o OSD ignora cliques e só pode ser arrastado segurando Alt sobre ele.",
                        None,
                        self.field_errors.get("osd_destravado").map(String::as_str),
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .child(reset_pos_btn)
                            .child(sw_dst)
                            .into_any_element(),
                        pal,
                    )
                    .into_any_element(),
                ],
                pal,
            );
        }

        if show_sec(CfgTab::Jogos) {
            body_col = push_group(
                body_col,
                layout,
                "Ferramentas",
                Some("Recortar botões, mapa das regras, calibrar e diagnóstico do jogo em uso."),
                vec![self.ferramentas.clone().into_any_element()],
                pal,
            );
        }

        if show_sec(CfgTab::Manutencao) {
            let configured = is_update_configured(&self.ctx, GITHUB_REPO);
            let busy = self.checking_update || self.installing_update || self.reverting_update;

            let ent_aa = cx.entity().clone();
            let sw_aa = toggle_switch("cfg-sw-aa", atu_abrir, false, pal, move |n, _, cx| {
                ent_aa.update(cx, |this, cx| {
                    let _ = this.save_key("atualizar_ao_abrir", json!(n), None, cx);
                });
            });

            let mut linha_atu = div().flex().flex_wrap().items_center().gap(px(10.0)).child(
                btn(
                    "cfg-upd-chk",
                    "Procurar atualização",
                    BtnVariant::Default,
                    BtnSize::Normal,
                    !configured || busy,
                    pal,
                )
                .on_click(cx.listener(|this, _, _, cx| this.run_check_updates(cx))),
            );

            if let Some(ref offer) = self.update_offer
                && offer.has_update
            {
                linha_atu = linha_atu.child(
                    btn(
                        "cfg-upd-inst",
                        format!("Instalar a versão {}", offer.version),
                        BtnVariant::Default,
                        BtnSize::Normal,
                        busy,
                        pal,
                    )
                    .on_click(cx.listener(|this, _, _, cx| this.run_install_update(cx))),
                );
            }

            if can_revert {
                linha_atu = linha_atu.child(
                    btn(
                        "cfg-upd-rev",
                        "Voltar à versão anterior",
                        BtnVariant::Subtle,
                        BtnSize::Normal,
                        busy,
                        pal,
                    )
                    .on_click(cx.listener(|this, _, _, cx| this.run_revert_update(cx))),
                );
            }

            linha_atu = linha_atu.child(
                btn(
                    "cfg-copy-diag",
                    "Copiar diagnóstico",
                    BtnVariant::Subtle,
                    BtnSize::Normal,
                    false,
                    pal,
                )
                .on_click(cx.listener(|this, _, _, cx| this.run_copy_diagnostics(cx))),
            );

            let mut atu_block = div()
                .w_full()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(10.0))
                .child(
                    div()
                        .text_size(px(13.0))
                        .text_color(pal.texto)
                        .child(format!("Versão instalada: {version}")),
                )
                .child(linha_atu);

            if let Some(pct) = self.download_progress {
                let fill_w = (260.0 * pct.clamp(0.0, 1.0)).round();
                atu_block = atu_block.child(
                    div()
                        .w(px(260.0))
                        .h(px(6.0))
                        .rounded(px(3.0))
                        .bg(pal.botao)
                        .overflow_hidden()
                        .child(div().h_full().w(px(fill_w)).bg(rgb(0x4c8bf5))),
                );
            }

            if !self.update_msg.is_empty() {
                let msg_color = match self.update_msg_kind {
                    UpdateMsgKind::Info => pal.mudo,
                    UpdateMsgKind::Ok => pal.ok,
                    UpdateMsgKind::Error => rgb(0xe5645f).into(),
                };
                atu_block = atu_block.child(
                    div()
                        .w_full()
                        .min_w_0()
                        .text_size(px(12.0))
                        .text_color(msg_color)
                        .child(self.update_msg.clone()),
                );
            }

            if let Some(ref offer) = self.update_offer {
                let notes = parse_notes_lines(&offer.notes);
                if !notes.is_empty() {
                    let mut ul = div().w_full().min_w_0().pl(px(4.0)).flex().flex_col();
                    for line in notes {
                        ul = ul.child(
                            div()
                                .flex()
                                .items_start()
                                .text_size(px(12.0))
                                .text_color(pal.mudo)
                                .child(div().w(px(14.0)).flex_shrink_0().child("•"))
                                .child(div().flex_1().min_w_0().child(line)),
                        );
                    }
                    atu_block = atu_block.child(ul);
                }
            }

            body_col = push_group(
                body_col,
                layout,
                "Atualização",
                Some("O programa confere a assinatura do administrador antes de instalar."),
                vec![
                    render_cfg_row(
                        layout,
                        "Procurar atualização ao abrir",
                        "Só avisa; nunca instala sozinho.",
                        None,
                        self.field_errors
                            .get("atualizar_ao_abrir")
                            .map(String::as_str),
                        sw_aa.into_any_element(),
                        pal,
                    )
                    .into_any_element(),
                    atu_block.into_any_element(),
                ],
                pal,
            );
        }

        page_col = page_col.child(body_col);

        div()
            .w_full()
            .min_w_0()
            .child(page_col)
            .child(self.window_picker.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::{Keystroke, Modifiers};

    #[test]
    fn format_gpui_keystroke_maps_pt_br_names_and_modifiers() {
        let f8 = Keystroke {
            modifiers: Modifiers::default(),
            key: "f8".into(),
            key_char: None,
        };
        assert_eq!(format_gpui_keystroke(&f8).as_deref(), Some("F8"));

        let ctrl_shift_a = Keystroke {
            modifiers: Modifiers {
                control: true,
                shift: true,
                ..Modifiers::default()
            },
            key: "a".into(),
            key_char: Some("a".into()),
        };
        assert_eq!(
            format_gpui_keystroke(&ctrl_shift_a).as_deref(),
            Some("Ctrl+Shift+A")
        );

        let space = Keystroke {
            modifiers: Modifiers {
                control: true,
                ..Modifiers::default()
            },
            key: "space".into(),
            key_char: Some(" ".into()),
        };
        assert_eq!(
            format_gpui_keystroke(&space).as_deref(),
            Some("Ctrl+Espaço")
        );

        let up = Keystroke {
            modifiers: Modifiers::default(),
            key: "up".into(),
            key_char: None,
        };
        assert_eq!(format_gpui_keystroke(&up).as_deref(), Some("Cima"));

        let bare_mod = Keystroke {
            modifiers: Modifiers::default(),
            key: "control".into(),
            key_char: None,
        };
        assert_eq!(format_gpui_keystroke(&bare_mod), None);
    }

    #[test]
    fn split_hotkey_parts_preserves_num_plus() {
        assert_eq!(split_hotkey_parts("Ctrl+Num+"), vec!["Ctrl", "Num+"]);
        assert_eq!(split_hotkey_parts("Num+"), vec!["Num+"]);
        assert_eq!(
            split_hotkey_parts("Ctrl+Shift+G"),
            vec!["Ctrl", "Shift", "G"]
        );
        assert_eq!(split_hotkey_parts("F9"), vec!["F9"]);
    }
}
