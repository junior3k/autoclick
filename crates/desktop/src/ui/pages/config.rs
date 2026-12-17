//! Settings page (`ConfigPage`) with 6 tabs, tab/list layout toggle, interactive `HotkeyInput`,
//! `WindowPickerModal`, `FerramentasPanel`, signed updates, and system diagnostics.

use crate::dialogs::pick_sound_file_sync;
use crate::state::{ConfigLayout, GlobalAppModel};
use crate::theme::{AppPalette, TemaId};
use crate::ui::modals::window_picker::WindowPickerModal;
use crate::ui::pages::ferramentas::FerramentasPanel;
use crate::ui::widgets::{
    BtnSize, BtnVariant, alert_banner, btn, card_box, form_row, is_form_stacked, kbd_badge,
    page_pad_x, section_heading, segmented_buttons, styled_input, toggle_switch,
};
use autoclick_application::ports::SystemDiagnostics;
use autoclick_application::settings_service::{get_diagnostics, test_sound};
use autoclick_application::update_service::{UpdateCheckDto, check_updates, install_update};
use autoclick_platform_win::install;
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AppContext as _, ClipboardItem, Context, CursorStyle, Entity, FocusHandle,
    InteractiveElement as _, IntoElement, Keystroke, ParentElement as _, Render,
    StatefulInteractiveElement as _, Styled as _, Subscription, Window, div, px, svg,
};
use serde_json::{Value, json};
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CfgTab {
    Geral,
    Gravacao,
    Atalhos,
    Sons,
    Jogos,
    Manutencao,
}

const ABAS: [(CfgTab, &str); 6] = [
    (CfgTab::Geral, "Geral"),
    (CfgTab::Gravacao, "Gravação"),
    (CfgTab::Atalhos, "Atalhos"),
    (CfgTab::Sons, "Avisos e sons"),
    (CfgTab::Jogos, "Jogos"),
    (CfgTab::Manutencao, "Manutenção"),
];

#[must_use]
pub fn format_gpui_keystroke(ks: &Keystroke) -> Option<String> {
    let raw = ks.key.as_str();
    let lower = raw.to_ascii_lowercase();
    if matches!(
        lower.as_str(),
        "control" | "shift" | "alt" | "meta" | "super" | "win"
    ) {
        return None;
    }
    let key_name = match lower.as_str() {
        "escape" => "ESC".to_string(),
        " " | "space" => "SPACE".to_string(),
        "enter" => "ENTER".to_string(),
        "tab" => "TAB".to_string(),
        "backspace" => "BACKSPACE".to_string(),
        "delete" => "DELETE".to_string(),
        "insert" => "INSERT".to_string(),
        "home" => "HOME".to_string(),
        "end" => "END".to_string(),
        "pageup" => "PAGEUP".to_string(),
        "pagedown" => "PAGEDOWN".to_string(),
        "up" | "arrowup" => "UP".to_string(),
        "down" | "arrowdown" => "DOWN".to_string(),
        "left" | "arrowleft" => "LEFT".to_string(),
        "right" | "arrowright" => "RIGHT".to_string(),
        _ => raw.to_uppercase(),
    };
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

pub struct ConfigPage {
    aba: CfgTab,
    field_error: String,
    capturing_hotkey: Option<&'static str>,
    hotkey_focus: FocusHandle,
    diag: SystemDiagnostics,
    diag_copied: bool,
    update_offer: Option<UpdateCheckDto>,
    checking_update: bool,
    installing_update: bool,
    reverting_update: bool,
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

    window_picker: Entity<WindowPickerModal>,
    ferramentas: Entity<FerramentasPanel>,
    _subs: Vec<Subscription>,
}

impl ConfigPage {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let model = cx.global::<GlobalAppModel>().0.clone();
        cx.observe(&model, |_, _, cx| cx.notify()).detach();
        let diag = get_diagnostics(&model.read(cx).ctx);

        let janela_in = cx.new(|cx| {
            InputState::new(window, cx).placeholder("Bloco de Notas, Chrome, o nome do jogo…")
        });
        let atraso_in = cx.new(|cx| InputState::new(window, cx));
        let velocidade_in = cx.new(|cx| InputState::new(window, cx));
        let pausa_loop_in = cx.new(|cx| InputState::new(window, cx));
        let opostas_in = cx.new(|cx| InputState::new(window, cx));
        let som_vol_in = cx.new(|cx| InputState::new(window, cx));
        let som_arq_in =
            cx.new(|cx| InputState::new(window, cx).placeholder("Caminho do arquivo .wav…"));

        let mut subs = Vec::new();
        let bind_str = |subs: &mut Vec<Subscription>,
                        cx: &mut Context<Self>,
                        window: &mut Window,
                        ent: &Entity<InputState>,
                        key: &'static str,
                        trim: bool| {
            subs.push(
                cx.subscribe_in(ent, window, move |this, inp, ev: &InputEvent, _, cx| {
                    if matches!(ev, InputEvent::Blur | InputEvent::PressEnter { .. }) {
                        let raw = inp.read(cx).value().to_string();
                        let val = if trim { raw.trim().to_string() } else { raw };
                        this.save_key(key, json!(val), cx);
                    }
                }),
            );
        };
        let bind_f64 = |subs: &mut Vec<Subscription>,
                        cx: &mut Context<Self>,
                        window: &mut Window,
                        ent: &Entity<InputState>,
                        key: &'static str| {
            subs.push(
                cx.subscribe_in(ent, window, move |this, inp, ev: &InputEvent, _, cx| {
                    if matches!(ev, InputEvent::Blur | InputEvent::PressEnter { .. })
                        && let Ok(n) = inp.read(cx).value().trim().replace(',', ".").parse::<f64>()
                    {
                        this.save_key(key, json!(n), cx);
                    }
                }),
            );
        };
        let bind_i64 = |subs: &mut Vec<Subscription>,
                        cx: &mut Context<Self>,
                        window: &mut Window,
                        ent: &Entity<InputState>,
                        key: &'static str| {
            subs.push(
                cx.subscribe_in(ent, window, move |this, inp, ev: &InputEvent, _, cx| {
                    if matches!(ev, InputEvent::Blur | InputEvent::PressEnter { .. })
                        && let Ok(n) = inp.read(cx).value().trim().parse::<i64>()
                    {
                        this.save_key(key, json!(n), cx);
                    }
                }),
            );
        };

        bind_str(&mut subs, cx, window, &janela_in, "janela", true);
        bind_i64(&mut subs, cx, window, &atraso_in, "atraso");
        bind_f64(&mut subs, cx, window, &velocidade_in, "velocidade");
        bind_f64(&mut subs, cx, window, &pausa_loop_in, "pausa_loop");
        bind_str(&mut subs, cx, window, &opostas_in, "teclas_opostas", false);
        bind_f64(&mut subs, cx, window, &som_vol_in, "som_volume");
        bind_str(&mut subs, cx, window, &som_arq_in, "som_arquivo", true);

        let window_picker = cx.new(WindowPickerModal::new);
        let ferramentas = cx.new(|cx| FerramentasPanel::new(window, cx));
        let hotkey_focus = cx.focus_handle();

        let mut page = Self {
            aba: CfgTab::Geral,
            field_error: String::new(),
            capturing_hotkey: None,
            hotkey_focus,
            diag,
            diag_copied: false,
            update_offer: None,
            checking_update: false,
            installing_update: false,
            reverting_update: false,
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
            window_picker,
            ferramentas,
            _subs: subs,
        };
        page.sync_inputs(window, cx);
        page
    }

    fn sync_inputs(&mut self, window: &mut Window, cx: &mut gpui_kit::App) {
        let model = cx.global::<GlobalAppModel>().0.clone();
        let (janela, atraso, vel, pausa_loop, opostas, som_vol, som_arq) = {
            let m = model.read(cx);
            (
                m.cfg_str("janela", ""),
                format!("{}", m.cfg_i64("atraso", 3)),
                format!("{}", m.cfg_f64("velocidade", 1.0)),
                format!("{}", m.cfg_f64("pausa_loop", 1.0)),
                m.cfg_str("teclas_opostas", "w=s,a=d"),
                format!("{}", m.cfg_f64("som_volume", 60.0).round() as i64),
                m.cfg_str("som_arquivo", ""),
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
    }

    fn save_key(&mut self, key: &str, val: Value, cx: &mut Context<Self>) {
        let model = cx.global::<GlobalAppModel>().0.clone();
        self.field_error.clear();
        let res = model.update(cx, |m, cx| {
            let r = m.save_config_patch(vec![(key.to_string(), val)], cx);
            cx.notify();
            r
        });
        if let Err(e) = res {
            self.field_error = e.clone();
            model.update(cx, |m, _| m.add_log(&e));
        }
        cx.notify();
    }

    fn render_hotkey_row(
        &self,
        id_idx: usize,
        cfg_key: &'static str,
        _action_key: &'static str,
        label: &'static str,
        help: &'static str,
        default_val: &'static str,
        current_val: String,
        conflict: Option<String>,
        stack_form: bool,
        pal: AppPalette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let capturing = self.capturing_hotkey == Some(cfg_key);
        let parts: Vec<String> = if current_val.is_empty() {
            vec![default_val.to_string()]
        } else {
            current_val
                .split('+')
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .collect()
        };

        let mut badges = div().flex().items_center().gap(px(4.0));
        if capturing {
            badges = badges.child(kbd_badge("?", true, pal));
        } else {
            for (i, p) in parts.iter().enumerate() {
                if i > 0 {
                    badges =
                        badges.child(div().text_size(px(12.0)).text_color(pal.mudo).child("+"));
                }
                badges = badges.child(kbd_badge(p.clone(), false, pal));
            }
        }

        let mut ctl_col = div().flex().flex_col().gap(px(4.0)).child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(8.0))
                .child(badges)
                .child(
                    btn(
                        ("hk-chg", id_idx),
                        if capturing { "Cancelar" } else { "Mudar" },
                        BtnVariant::Default,
                        BtnSize::Normal,
                        false,
                        pal,
                    )
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.capturing_hotkey = if capturing { None } else { Some(cfg_key) };
                        if this.capturing_hotkey.is_some() {
                            this.hotkey_focus.focus(window, cx);
                        }
                        cx.notify();
                    })),
                )
                .child(
                    btn(
                        ("hk-def", id_idx),
                        "Padrão",
                        BtnVariant::Subtle,
                        BtnSize::Normal,
                        capturing || current_val == default_val,
                        pal,
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.capturing_hotkey = None;
                        this.save_key(cfg_key, json!(default_val), cx);
                    })),
                ),
        );

        if capturing {
            ctl_col = ctl_col.child(
                div()
                    .text_size(px(12.0))
                    .text_color(pal.acento)
                    .child("● Segure Ctrl, Alt ou Shift e aperte a tecla final. Esc cancela."),
            );
        }
        if let Some(reason) = conflict {
            ctl_col = ctl_col.child(alert_banner(format!("⚠ {reason}"), true, pal));
        }

        form_row(
            label,
            Some(help),
            ctl_col.into_any_element(),
            stack_form,
            pal,
        )
    }

    fn run_check_updates(&mut self, cx: &mut Context<Self>) {
        if self.checking_update {
            return;
        }
        self.checking_update = true;
        let model = cx.global::<GlobalAppModel>().0.clone();
        let ctx = model.read(cx).ctx.clone();
        let entity = cx.entity().clone();
        cx.spawn(async move |_, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { check_updates(&ctx) })
                .await;
            let () = cx.update(|cx| {
                entity.update(cx, |this, cx| {
                    this.checking_update = false;
                    match res {
                        Ok(offer) => {
                            model.update(cx, |m, _| m.add_log(&offer.message));
                            this.update_offer = Some(offer);
                        }
                        Err(e) => {
                            model.update(cx, |m, _| m.add_log(&e));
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
        let Some(offer) = self.update_offer.clone() else {
            return;
        };
        if self.installing_update {
            return;
        }
        self.installing_update = true;
        let model = cx.global::<GlobalAppModel>().0.clone();
        let ctx = model.read(cx).ctx.clone();
        let entity = cx.entity().clone();
        cx.spawn(async move |_, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { install_update(&ctx, &offer) })
                .await;
            let () = cx.update(|cx| {
                entity.update(cx, |this, cx| {
                    this.installing_update = false;
                    match res {
                        Ok(()) => model.update(cx, |m, _| {
                            m.add_log(
                                "Atualização instalada. Reinicie o aplicativo se solicitado.",
                            );
                        }),
                        Err(e) => model.update(cx, |m, _| m.add_log(&e)),
                    }
                    cx.notify();
                });
            });
        })
        .detach();
        cx.notify();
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
            notif_win,
            detectar_jogo,
            atu_abrir,
            version,
            can_revert,
            conflicts,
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
                m.cfg_bool("som_reproducao", false),
                m.cfg_bool("som_volta", false),
                m.cfg_bool("som_contagem", false),
                m.cfg_bool("notificar_windows", true),
                m.cfg_bool("detectar_jogo", true),
                m.cfg_bool("atualizar_ao_abrir", true),
                m.ctx.app_version.clone(),
                m.update_info.can_revert,
                m.hotkey_conflicts.clone(),
                m.game_changed_seq,
                m.cfg_str("atalho_pausar", "F8"),
                m.cfg_str("atalho_parar", "F9"),
                m.cfg_str("atalho_gravar", "F10"),
                m.cfg_str("atalho_reproduzir", "F11"),
                m.cfg_str("atalho_passo", "F6"),
            )
        };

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

        let vp_w = window.viewport_size().width;
        let stack_form = is_form_stacked(vp_w);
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
                    .bg(pal.botao)
                    .child(
                        div()
                            .id("cfg-lay-abas")
                            .w(px(40.0))
                            .h(px(36.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .bg(if layout == ConfigLayout::Abas {
                                pal.acento
                            } else {
                                pal.botao
                            })
                            .cursor(CursorStyle::PointingHand)
                            .on_click(cx.listener(|_, _, _, cx| {
                                let model = cx.global::<GlobalAppModel>().0.clone();
                                model.update(cx, |m, cx| {
                                    m.config_layout = ConfigLayout::Abas;
                                    cx.notify();
                                });
                            }))
                            .child(
                                svg()
                                    .path("icons/layout-tabs.svg")
                                    .size(px(20.0))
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
                            .border_l_1()
                            .border_color(pal.borda)
                            .flex()
                            .items_center()
                            .justify_center()
                            .bg(if layout == ConfigLayout::Lista {
                                pal.acento
                            } else {
                                pal.botao
                            })
                            .cursor(CursorStyle::PointingHand)
                            .on_click(cx.listener(|_, _, _, cx| {
                                let model = cx.global::<GlobalAppModel>().0.clone();
                                model.update(cx, |m, cx| {
                                    m.config_layout = ConfigLayout::Lista;
                                    cx.notify();
                                });
                            }))
                            .child(
                                svg()
                                    .path("icons/layout-list.svg")
                                    .size(px(20.0))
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
            .px(page_pad_x(vp_w))
            .py(px(28.0))
            .flex()
            .flex_col()
            .gap(px(16.0))
            .track_focus(&self.hotkey_focus)
            .on_key_down(cx.listener(|this, ev: &gpui_kit::KeyDownEvent, _, cx| {
                let Some(cfg_key) = this.capturing_hotkey else {
                    return;
                };
                if ev.keystroke.key == "escape" {
                    this.capturing_hotkey = None;
                    cx.notify();
                    return;
                }
                if let Some(combo) = format_gpui_keystroke(&ev.keystroke) {
                    this.capturing_hotkey = None;
                    this.save_key(cfg_key, json!(combo), cx);
                }
            }))
            .child(top);

        if layout == ConfigLayout::Abas {
            let mut tab_bar = div()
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
                        .bg(if active { pal.botao } else { pal.bg })
                        .text_color(if active { pal.texto } else { pal.mudo })
                        .when(!active, |d| d.hover(move |s| s.text_color(pal.texto)))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.aba = tab;
                            cx.notify();
                        }))
                        .child(label),
                );
            }
            page_col = page_col.child(tab_bar);
        }

        if !self.field_error.is_empty() {
            page_col = page_col.child(alert_banner(format!("⚠ {}", self.field_error), true, pal));
        }

        if show_sec(CfgTab::Geral) {
            let janela_hint = if janela_val.is_empty() {
                "Vazio: ao gravar o app usa a janela do seu primeiro clique.".to_string()
            } else if janela_val.to_ascii_lowercase().starts_with("exe:") {
                let p = janela_val[4..].trim();
                format!(
                    "Reconhecendo pelo programa {}.",
                    if p.is_empty() { "(vazio)" } else { p }
                )
            } else {
                "Reconhecendo pelo título.".to_string()
            };

            let ent_c = cx.entity().clone();
            let sw_checar =
                toggle_switch("cfg-sw-ch", checar_janela, false, pal, move |n, _, cx| {
                    ent_c.update(cx, |this, cx| this.save_key("checar_janela", json!(n), cx));
                });
            let ent_b = cx.entity().clone();
            let sw_bandeja =
                toggle_switch("cfg-sw-bd", icone_bandeja, false, pal, move |n, _, cx| {
                    ent_b.update(cx, |this, cx| this.save_key("icone_bandeja", json!(n), cx));
                });
            let ent_t = cx.entity().clone();
            let seg_tema = segmented_buttons(
                "cfg-seg-tema",
                &[(TemaId::Escuro, "Escuro"), (TemaId::Claro, "Claro")],
                &tema,
                false,
                pal,
                move |t, _, cx| {
                    ent_t.update(cx, |this, cx| this.save_key("tema", json!(t.as_str()), cx));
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
                    ent_co.update(cx, |this, cx| this.save_key("coordenadas", json!(s), cx));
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
                    ent_cpu.update(cx, |this, cx| this.save_key("perfil_cpu", json!(s), cx));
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
                    ent_cap.update(cx, |this, cx| this.save_key("captura_modo", json!(s), cx));
                },
            );

            page_col = page_col
                .child(
                    card_box(pal)
                        .child(section_heading("Jogo", None, pal))
                        .child(form_row(
                            "Janela do programa ou jogo",
                            Some(&janela_hint),
                            div()
                                .w_full()
                                .flex()
                                .flex_wrap()
                                .items_center()
                                .gap(px(10.0))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w(px(180.0))
                                        .max_w(px(320.0))
                                        .child(styled_input(&self.janela_in, pal)),
                                )
                                .child(
                                    btn("cfg-pick-win", "Escolher janela…", BtnVariant::Primary, BtnSize::Normal, false, pal)
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            let ent = cx.entity().clone();
                                            let j_in = this.janela_in.clone();
                                            let w_ptr = std::ptr::from_mut::<Window>(window);
                                            let _ = w_ptr;
                                            this.window_picker.update(cx, |wp, cx| {
                                                wp.open_modal(cx, move |chosen, cx| {
                                                    ent.update(cx, |this, cx| {
                                                        this.save_key("janela", json!(chosen.clone()), cx);
                                                    });
                                                    let _ = j_in;
                                                });
                                                cx.notify();
                                            });
                                        })),
                                )
                                .into_any_element(),
                            stack_form,
                            pal,
                        ))
                        .child(form_row(
                            "Conferir a janela antes de clicar",
                            Some("Traz a janela do jogo para a frente e só clica se ela estiver ativa. Recomendado."),
                            sw_checar.into_any_element(),
                            stack_form,
                            pal,
                        )),
                )
                .child(
                    card_box(pal)
                        .child(section_heading("Janela", None, pal))
                        .child(form_row(
                            "Ícone na bandeja",
                            Some("Mostra um ícone perto do relógio com menu rápido para pausar, parar ou sair."),
                            sw_bandeja.into_any_element(),
                            stack_form,
                            pal,
                        )),
                )
                .child(
                    card_box(pal)
                        .child(section_heading("Aparência", None, pal))
                        .child(form_row("Tema", Some("Cores da janela."), seg_tema.into_any_element(), stack_form, pal))
                        .child(form_row(
                            "Coordenadas do mouse",
                            Some("Mostra a posição do mouse em tempo real."),
                            seg_coord.into_any_element(),
                            stack_form,
                            pal,
                        )),
                )
                .child(
                    card_box(pal)
                        .child(section_heading("Desempenho e captura", None, pal))
                        .child(form_row(
                            "Perfil de CPU",
                            Some("Limita os núcleos usados pela visão para não derrubar o FPS do jogo em segundo plano."),
                            seg_cpu.into_any_element(),
                            stack_form,
                            pal,
                        ))
                        .child(form_row(
                            "Modo de captura",
                            Some("WGC sem borda quando disponível; GDI é compatível com qualquer janela."),
                            seg_cap.into_any_element(),
                            stack_form,
                            pal,
                        )),
                );
        }

        if show_sec(CfgTab::Gravacao) {
            let ent_tec = cx.entity().clone();
            let sw_tec = toggle_switch("cfg-sw-tec", teclado, false, pal, move |n, _, cx| {
                ent_tec.update(cx, |this, cx| this.save_key("teclado", json!(n), cx));
            });
            let ent_rod = cx.entity().clone();
            let sw_rod = toggle_switch("cfg-sw-rod", gravar_roda, false, pal, move |n, _, cx| {
                ent_rod.update(cx, |this, cx| this.save_key("gravar_roda", json!(n), cx));
            });

            page_col = page_col
                .child(
                    card_box(pal)
                        .child(section_heading("Gravação", None, pal))
                        .child(form_row(
                            "Contagem antes de gravar",
                            Some("Tempo para você ir até o jogo. Na reprodução e nas rotinas também."),
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .child(div().w(px(90.0)).child(styled_input(&self.atraso_in, pal)))
                                .child(div().text_color(pal.mudo).child("s"))
                                .into_any_element(),
                            stack_form,
                            pal,
                        ))
                        .child(form_row(
                            "Gravar o teclado",
                            Some("Registra também as teclas apertadas, não só o mouse."),
                            sw_tec.into_any_element(),
                            stack_form,
                            pal,
                        ))
                        .child(form_row(
                            "Gravar a roda do mouse",
                            Some("Registra também o scroll e o repete na reprodução."),
                            sw_rod.into_any_element(),
                            stack_form,
                            pal,
                        )),
                )
                .child(
                    card_box(pal)
                        .child(section_heading("Reprodução", None, pal))
                        .child(form_row(
                            "Velocidade",
                            Some("1 = igual à gravação; 2 = o dobro; 0,5 = metade."),
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .child(div().w(px(90.0)).child(styled_input(&self.velocidade_in, pal)))
                                .child(div().text_color(pal.mudo).child("×"))
                                .into_any_element(),
                            stack_form,
                            pal,
                        ))
                        .child(form_row(
                            "Pausa entre voltas",
                            Some("Espera entre uma volta e outra no modo repetir."),
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .child(div().w(px(90.0)).child(styled_input(&self.pausa_loop_in, pal)))
                                .child(div().text_color(pal.mudo).child("s"))
                                .into_any_element(),
                            stack_form,
                            pal,
                        )),
                );
        }

        if show_sec(CfgTab::Atalhos) {
            let find_conflict = |act: &str| {
                conflicts
                    .iter()
                    .find(|c| c.action == act)
                    .map(|c| c.reason.clone())
            };
            page_col = page_col.child(
                card_box(pal)
                    .child(section_heading(
                        "Atalhos de teclado",
                        Some("Funcionam mesmo com o jogo em primeiro plano. Clique em Mudar e aperte a nova tecla."),
                        pal,
                    ))
                    .child(self.render_hotkey_row(
                        0,
                        "atalho_pausar",
                        "pausar",
                        "Pausar / continuar",
                        "Pausa a reprodução e continua de onde parou.",
                        "F8",
                        hk_pausar,
                        find_conflict("pausar"),
                        stack_form,
                        pal,
                        cx,
                    ))
                    .child(self.render_hotkey_row(
                        1,
                        "atalho_parar",
                        "parar",
                        "Parar",
                        "Para a gravação ou a reprodução.",
                        "F9",
                        hk_parar,
                        find_conflict("parar"),
                        stack_form,
                        pal,
                        cx,
                    ))
                    .child(self.render_hotkey_row(
                        2,
                        "atalho_gravar",
                        "gravar",
                        "Iniciar / parar gravação",
                        "Age no script marcado na página Gravar; apertar de novo termina.",
                        "F10",
                        hk_gravar,
                        find_conflict("gravar"),
                        stack_form,
                        pal,
                        cx,
                    ))
                    .child(self.render_hotkey_row(
                        3,
                        "atalho_reproduzir",
                        "reproduzir",
                        "Iniciar / parar reprodução",
                        "Reproduz o script marcado; apertar de novo para.",
                        "F11",
                        hk_reproduzir,
                        find_conflict("reproduzir"),
                        stack_form,
                        pal,
                        cx,
                    ))
                    .child(self.render_hotkey_row(
                        4,
                        "atalho_passo",
                        "passo",
                        "Próximo passo (editor de script)",
                        "Com o editor aberto e o jogo à frente, executa o próximo evento e avança a seleção.",
                        "F6",
                        hk_passo,
                        find_conflict("passo"),
                        stack_form,
                        pal,
                        cx,
                    ))
                    .child(form_row(
                        "Teclas opostas",
                        Some("Pares usados pelo comando Inverso no editor de gravação."),
                        div()
                            .w_full()
                            .max_w(px(300.0))
                            .child(styled_input(&self.opostas_in, pal))
                            .into_any_element(),
                        stack_form,
                        pal,
                    )),
            );
        }

        if show_sec(CfgTab::Sons) {
            let ent_sg = cx.entity().clone();
            let sw_sg = toggle_switch("cfg-sw-sg", som_gravacao, false, pal, move |n, _, cx| {
                ent_sg.update(cx, |this, cx| this.save_key("som_gravacao", json!(n), cx));
            });
            let ent_sr = cx.entity().clone();
            let sw_sr = toggle_switch("cfg-sw-sr", som_repro, false, pal, move |n, _, cx| {
                ent_sr.update(cx, |this, cx| this.save_key("som_reproducao", json!(n), cx));
            });
            let ent_sv = cx.entity().clone();
            let sw_sv = toggle_switch("cfg-sw-sv", som_volta, false, pal, move |n, _, cx| {
                ent_sv.update(cx, |this, cx| this.save_key("som_volta", json!(n), cx));
            });
            let ent_sc = cx.entity().clone();
            let sw_sc = toggle_switch("cfg-sw-sc", som_contagem, false, pal, move |n, _, cx| {
                ent_sc.update(cx, |this, cx| this.save_key("som_contagem", json!(n), cx));
            });
            let ent_nw = cx.entity().clone();
            let sw_nw = toggle_switch("cfg-sw-nw", notif_win, false, pal, move |n, _, cx| {
                ent_nw.update(cx, |this, cx| {
                    this.save_key("notificar_windows", json!(n), cx);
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
                    ent_st.update(cx, |this, cx| this.save_key("som_tipo", json!(s), cx));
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

            let mut card_sons = card_box(pal)
                .child(section_heading(
                    "Sons",
                    Some("Avisos suaves; nunca atrapalham o jogo."),
                    pal,
                ))
                .child(form_row(
                    "Gravação",
                    None,
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap(px(8.0))
                        .child(sound_btn("snd-gi", "Ouvir início", "gravar_inicio"))
                        .child(sound_btn("snd-gf", "Ouvir fim", "gravar_fim"))
                        .child(sw_sg)
                        .into_any_element(),
                    stack_form,
                    pal,
                ))
                .child(form_row(
                    "Reprodução e rotinas",
                    None,
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap(px(8.0))
                        .child(sound_btn("snd-ri", "Ouvir início", "repro_inicio"))
                        .child(sound_btn("snd-rf", "Ouvir fim", "repro_fim"))
                        .child(sw_sr)
                        .into_any_element(),
                    stack_form,
                    pal,
                ))
                .child(form_row(
                    "Fim de cada volta",
                    None,
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap(px(8.0))
                        .child(sound_btn("snd-v", "Ouvir", "volta"))
                        .child(sw_sv)
                        .into_any_element(),
                    stack_form,
                    pal,
                ))
                .child(form_row(
                    "Contagem inicial",
                    None,
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap(px(8.0))
                        .child(sound_btn("snd-t", "Ouvir", "tique"))
                        .child(sw_sc)
                        .into_any_element(),
                    stack_form,
                    pal,
                ))
                .child(form_row(
                    "Notificações do Windows",
                    None,
                    sw_nw.into_any_element(),
                    stack_form,
                    pal,
                ))
                .child(form_row(
                    "Estilo do som",
                    None,
                    seg_st.into_any_element(),
                    stack_form,
                    pal,
                ))
                .child(form_row(
                    "Volume",
                    None,
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(div().w(px(90.0)).child(styled_input(&self.som_vol_in, pal)))
                        .child(div().text_color(pal.mudo).child("%"))
                        .into_any_element(),
                    stack_form,
                    pal,
                ));

            if som_tipo == "arquivo" {
                card_sons = card_sons.child(form_row(
                    "Meu arquivo .wav",
                    None,
                    div()
                        .w_full()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap(px(10.0))
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(180.0))
                                .max_w(px(320.0))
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
                                        this.save_key("som_arquivo", json!(s), cx);
                                    });
                                })
                                .detach();
                            })),
                        )
                        .into_any_element(),
                    stack_form,
                    pal,
                ));
            }
            page_col = page_col.child(card_sons);
        }

        if show_sec(CfgTab::Jogos) {
            let ent_det = cx.entity().clone();
            let sw_det = toggle_switch("cfg-sw-det", detectar_jogo, false, pal, move |n, _, cx| {
                ent_det.update(cx, |this, cx| this.save_key("detectar_jogo", json!(n), cx));
            });
            page_col = page_col
                .child(
                    card_box(pal)
                        .child(section_heading("Jogos e ferramentas", None, pal))
                        .child(form_row(
                            "Detectar jogo automaticamente",
                            Some("Alterna o perfil conforme os logs locais do Roblox."),
                            sw_det.into_any_element(),
                            stack_form,
                            pal,
                        )),
                )
                .child(self.ferramentas.clone());
        }

        if show_sec(CfgTab::Manutencao) {
            let ent_aa = cx.entity().clone();
            let sw_aa = toggle_switch("cfg-sw-aa", atu_abrir, false, pal, move |n, _, cx| {
                ent_aa.update(cx, |this, cx| {
                    this.save_key("atualizar_ao_abrir", json!(n), cx);
                });
            });
            let mut atu_btns = div().flex().flex_wrap().gap(px(8.0)).child(
                btn(
                    "cfg-upd-chk",
                    if self.checking_update {
                        "Procurando…"
                    } else {
                        "Procurar atualização"
                    },
                    BtnVariant::Default,
                    BtnSize::Normal,
                    self.checking_update,
                    pal,
                )
                .on_click(cx.listener(|this, _, _, cx| this.run_check_updates(cx))),
            );
            if let Some(ref offer) = self.update_offer
                && offer.has_update
            {
                atu_btns = atu_btns.child(
                    btn(
                        "cfg-upd-inst",
                        if self.installing_update {
                            "Instalando…".to_string()
                        } else {
                            format!("Instalar a versão {}", offer.version)
                        },
                        BtnVariant::Primary,
                        BtnSize::Normal,
                        self.installing_update,
                        pal,
                    )
                    .on_click(cx.listener(|this, _, _, cx| this.run_install_update(cx))),
                );
            }
            if can_revert {
                atu_btns = atu_btns.child(
                    btn(
                        "cfg-upd-rev",
                        if self.reverting_update {
                            "Voltando…"
                        } else {
                            "Voltar à versão anterior"
                        },
                        BtnVariant::Subtle,
                        BtnSize::Normal,
                        self.reverting_update,
                        pal,
                    )
                    .on_click(cx.listener(|_, _, _, cx| {
                        let model = cx.global::<GlobalAppModel>().0.clone();
                        let page_ent = cx.entity().clone();
                        model.update(cx, |m, cx| {
                            m.ask_confirm(
                                "Voltar à versão anterior",
                                "Restaurar o executável da versão anterior e reiniciar?",
                                "Voltar",
                                true,
                                move |ok, cx| {
                                    if !ok {
                                        return;
                                    }
                                    let model = cx.global::<GlobalAppModel>().0.clone();
                                    let exe = model.read(cx).ctx.exe_path.clone();
                                    let ant = install::arquivo_antigo(&exe);
                                    match install::desfazer(&exe, &ant) {
                                        Ok(()) => model.update(cx, |m, _| {
                                            m.add_log("Versão anterior restaurada.");
                                        }),
                                        Err(e) => model.update(cx, |m, _| m.add_log(&e)),
                                    }
                                    page_ent.update(cx, |_, cx| cx.notify());
                                },
                            );
                            cx.notify();
                        });
                    })),
                );
            }

            let mut card_atu = card_box(pal)
                .child(section_heading(
                    "Atualização",
                    Some("O programa confere a assinatura antes de instalar."),
                    pal,
                ))
                .child(form_row(
                    "Procurar atualização ao abrir",
                    Some("Só avisa; nunca instala sozinho."),
                    sw_aa.into_any_element(),
                    stack_form,
                    pal,
                ))
                .child(
                    div()
                        .text_size(px(13.0))
                        .text_color(pal.suave)
                        .child(format!("Versão instalada: v{version}")),
                )
                .child(atu_btns);

            if let Some(ref offer) = self.update_offer {
                let ok_color = !offer.has_update && offer.failures.is_empty();
                card_atu = card_atu.child(
                    div()
                        .text_size(px(12.5))
                        .text_color(if ok_color { pal.ok } else { pal.suave })
                        .child(offer.message.clone()),
                );
            }

            let diag_text = format!(
                "AutoClick Inteligente v{version}\nSistema: {} (Build {})\nWGC: {}\nInterface: GPUI (Direct3D 11 / DirectWrite)\nPerfil CPU: {perfil_cpu}\nCaptura: {captura_modo}",
                self.diag.windows_version,
                self.diag.build_number,
                if self.diag.wgc_supported {
                    "Suportado"
                } else {
                    "Indisponível (GDI)"
                }
            );

            let card_diag = card_box(pal)
                .child(section_heading("Diagnóstico do sistema", None, pal))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(6.0))
                        .text_size(px(12.5))
                        .child(
                            div()
                                .flex()
                                .gap(px(12.0))
                                .child(
                                    div()
                                        .w(px(120.0))
                                        .flex_shrink_0()
                                        .text_color(pal.mudo)
                                        .child("Sistema"),
                                )
                                .child(div().flex_1().min_w_0().text_color(pal.texto).child(
                                    format!(
                                        "{} (Build {})",
                                        self.diag.windows_version, self.diag.build_number
                                    ),
                                )),
                        )
                        .child(
                            div()
                                .flex()
                                .gap(px(12.0))
                                .child(
                                    div()
                                        .w(px(120.0))
                                        .flex_shrink_0()
                                        .text_color(pal.mudo)
                                        .child("WGC"),
                                )
                                .child(div().flex_1().min_w_0().text_color(pal.texto).child(
                                    if self.diag.wgc_supported {
                                        "Suportado"
                                    } else {
                                        "Indisponível (usará GDI)"
                                    },
                                )),
                        )
                        .child(
                            div()
                                .flex()
                                .gap(px(12.0))
                                .child(
                                    div()
                                        .w(px(120.0))
                                        .flex_shrink_0()
                                        .text_color(pal.mudo)
                                        .child("Interface"),
                                )
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .text_color(pal.texto)
                                        .child("GPUI (Direct3D 11 / DirectWrite)"),
                                ),
                        ),
                )
                .child(
                    div().flex().child(
                        btn(
                            "cfg-copy-diag",
                            if self.diag_copied {
                                "Copiado!"
                            } else {
                                "Copiar diagnóstico"
                            },
                            BtnVariant::Default,
                            BtnSize::Normal,
                            false,
                            pal,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.write_to_clipboard(ClipboardItem::new_string(diag_text.clone()));
                            this.diag_copied = true;
                            cx.spawn(async move |this_weak, cx| {
                                cx.background_executor().timer(Duration::from_secs(2)).await;
                                let _ = this_weak.update(cx, |t, cx| {
                                    t.diag_copied = false;
                                    cx.notify();
                                });
                            })
                            .detach();
                            cx.notify();
                        })),
                    ),
                );

            page_col = page_col.child(card_atu).child(card_diag);
        }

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
    fn format_gpui_keystroke_handles_modifiers_and_fkeys() {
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

        let bare_mod = Keystroke {
            modifiers: Modifiers::default(),
            key: "control".into(),
            key_char: None,
        };
        assert_eq!(format_gpui_keystroke(&bare_mod), None);
    }
}
