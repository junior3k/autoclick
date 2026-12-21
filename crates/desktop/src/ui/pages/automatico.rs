//! Automatic Scanner page (`AutomaticoPage`) with v0.42.3 layout, sizing, visual, copy, and
//! functional parity: Simple/Complete persisted layout, live preview with green boxes and
//! `"Achou agora"` caption, full 3-mode static preview, per-field validation, and alerts.

use crate::dialogs::test_auto_alert;
use crate::state::{GlobalAppModel, LayoutMode, LiveStatus};
use crate::theme::AppPalette;
use crate::ui::widgets::{
    BtnSize, BtnVariant, btn, card_box, error_field_banner, form_row_with_error, is_auto_narrow,
    section_heading, segmented_buttons, styled_input, toggle_switch,
};
use autoclick_application::auto_service::{
    AutoPreviewResult, AutoStartArgs, AutoSummary, auto_preview, clear_last_auto_summary,
    clear_live_achados, last_auto_summary, last_live_achados, parse_scale_config, start_auto,
};
use autoclick_domain::config::is_valid_config_value;
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    App, AppContext as _, Context, CursorStyle, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, RenderImage, StatefulInteractiveElement as _, Styled as _,
    StyledImage as _, Subscription, Window, div, img, px,
};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

fn fmt_hms(seg: f64) -> String {
    let s = seg.max(0.0).round() as u64;
    format!("{:02}:{:02}:{:02}", s / 3600, (s / 60) % 60, s % 60)
}

fn fmt_counts(map: &BTreeMap<String, i64>) -> String {
    map.iter()
        .map(|(k, n)| format!("{k} ×{n}"))
        .collect::<Vec<_>>()
        .join(", ")
}

fn dedupe_achados(achados: Vec<String>) -> Vec<String> {
    let mut seen = HashSet::new();
    achados
        .into_iter()
        .filter(|a| seen.insert(a.clone()))
        .collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AutoMode {
    Imagem,
    Texto,
    Auto,
}

impl AutoMode {
    fn from_str(s: &str) -> Self {
        match s {
            "texto" => Self::Texto,
            "auto" => Self::Auto,
            _ => Self::Imagem,
        }
    }

    fn as_str(self) -> &'static str {
        match self {
            Self::Imagem => "imagem",
            Self::Texto => "texto",
            Self::Auto => "auto",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AoTravar {
    Avisar,
    Parar,
}

impl AoTravar {
    fn from_str(s: &str) -> Self {
        if s == "parar" {
            Self::Parar
        } else {
            Self::Avisar
        }
    }

    fn as_str(self) -> &'static str {
        match self {
            Self::Avisar => "avisar",
            Self::Parar => "parar",
        }
    }
}

enum PreviewViewState {
    Loading,
    Error(String),
    Ready {
        img: Option<Arc<RenderImage>>,
        result: AutoPreviewResult,
    },
}

pub struct AutomaticoPage {
    mais_aberto: bool,
    field_errors: HashMap<&'static str, String>,
    start_error: String,
    alert_msg: String,
    testing_alert: bool,
    preview_loading: bool,
    preview_state: Option<PreviewViewState>,
    auto_summary: Option<AutoSummary>,
    last_game_seq: u64,
    last_tab_visit_seq: u64,
    last_finished_seq: u64,
    live_preview_cleared_seq: Option<u64>,
    was_running: bool,

    palavras_in: Entity<InputState>,
    intervalo_in: Entity<InputState>,
    cooldown_in: Entity<InputState>,
    janela_max_in: Entity<InputState>,
    inatividade_in: Entity<InputState>,
    tela_parada_in: Entity<InputState>,
    log_in: Entity<InputState>,
    relatorio_in: Entity<InputState>,
    webhook_in: Entity<InputState>,
    confianca_in: Entity<InputState>,
    janela_in: Entity<InputState>,
    max_cliques_in: Entity<InputState>,
    variacao_in: Entity<InputState>,
    escala_in: Entity<InputState>,
    duracao_in: Entity<InputState>,
    _subs: Vec<Subscription>,
}

impl AutomaticoPage {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let model = cx.global::<GlobalAppModel>().0.clone();
        cx.observe(&model, |_, _, cx| cx.notify()).detach();
        let (init_layout, init_finished_seq, init_running) = {
            let m = model.read(cx);
            (m.auto_layout, m.last_finished_seq, m.run_status.running)
        };

        let palavras_in = cx.new(|cx| InputState::new(window, cx).placeholder("ok, continuar"));
        let intervalo_in = cx.new(|cx| InputState::new(window, cx));
        let cooldown_in = cx.new(|cx| InputState::new(window, cx));
        let janela_max_in = cx.new(|cx| InputState::new(window, cx));
        let inatividade_in = cx.new(|cx| InputState::new(window, cx));
        let tela_parada_in = cx.new(|cx| InputState::new(window, cx));
        let log_in =
            cx.new(|cx| InputState::new(window, cx).placeholder(r"C:\Autoclick\registro.csv"));
        let relatorio_in =
            cx.new(|cx| InputState::new(window, cx).placeholder(r"C:\Autoclick\relatorio.txt"));
        let webhook_in = cx.new(|cx| {
            InputState::new(window, cx).placeholder("https://discord.com/api/webhooks/…")
        });
        let confianca_in = cx.new(|cx| InputState::new(window, cx));
        let janela_in = cx.new(|cx| InputState::new(window, cx).placeholder("Roblox"));
        let max_cliques_in = cx.new(|cx| InputState::new(window, cx));
        let variacao_in = cx.new(|cx| InputState::new(window, cx));
        let escala_in = cx.new(|cx| InputState::new(window, cx).placeholder("auto"));
        let duracao_in = cx.new(|cx| InputState::new(window, cx));

        let mut subs = Vec::new();
        let bind_str = |subs: &mut Vec<Subscription>,
                        cx: &mut Context<Self>,
                        window: &mut Window,
                        ent: &Entity<InputState>,
                        key: &'static str,
                        default_val: &'static str| {
            subs.push(cx.subscribe_in(
                ent,
                window,
                move |this, inp, ev: &InputEvent, window, cx| {
                    if !matches!(ev, InputEvent::Blur | InputEvent::PressEnter { .. }) {
                        return;
                    }
                    let val_str = inp.read(cx).value().trim().to_string();
                    let prev = {
                        let model = cx.global::<GlobalAppModel>().0.clone();
                        model.read(cx).cfg_str(key, default_val)
                    };
                    let val = json!(val_str);
                    if !is_valid_config_value(key, &val) {
                        this.field_errors
                            .insert(key, format!("Configuração inválida: {key} = {val}"));
                        inp.update(cx, |i, cx| i.set_value(prev, window, cx));
                        cx.notify();
                        return;
                    }
                    if key == "escala"
                        && let Err(e) = parse_scale_config(&val_str)
                    {
                        this.field_errors.insert(key, e);
                        inp.update(cx, |i, cx| i.set_value(prev, window, cx));
                        cx.notify();
                        return;
                    }
                    if !this.save_cfg(key, val, cx) {
                        inp.update(cx, |i, cx| i.set_value(prev, window, cx));
                    }
                },
            ));
        };
        let bind_f64 = |subs: &mut Vec<Subscription>,
                        cx: &mut Context<Self>,
                        window: &mut Window,
                        ent: &Entity<InputState>,
                        key: &'static str,
                        default_val: f64| {
            subs.push(cx.subscribe_in(
                ent,
                window,
                move |this, inp, ev: &InputEvent, window, cx| {
                    if !matches!(ev, InputEvent::Blur | InputEvent::PressEnter { .. }) {
                        return;
                    }
                    let raw = inp.read(cx).value().trim().replace(',', ".");
                    let prev = {
                        let model = cx.global::<GlobalAppModel>().0.clone();
                        model.read(cx).cfg_f64(key, default_val)
                    };
                    match raw.parse::<f64>() {
                        Ok(n) if n.is_finite() => {
                            let val = json!(n);
                            if !is_valid_config_value(key, &val) {
                                this.field_errors
                                    .insert(key, format!("Configuração inválida: {key} = {n}"));
                                inp.update(cx, |i, cx| i.set_value(format!("{prev}"), window, cx));
                                cx.notify();
                                return;
                            }
                            if !this.save_cfg(key, val, cx) {
                                inp.update(cx, |i, cx| i.set_value(format!("{prev}"), window, cx));
                            }
                        }
                        _ => {
                            if !raw.is_empty() {
                                this.field_errors
                                    .insert(key, "Digite um número válido.".into());
                            }
                            inp.update(cx, |i, cx| i.set_value(format!("{prev}"), window, cx));
                            cx.notify();
                        }
                    }
                },
            ));
        };
        let bind_i64 = |subs: &mut Vec<Subscription>,
                        cx: &mut Context<Self>,
                        window: &mut Window,
                        ent: &Entity<InputState>,
                        key: &'static str,
                        default_val: i64| {
            subs.push(cx.subscribe_in(
                ent,
                window,
                move |this, inp, ev: &InputEvent, window, cx| {
                    if !matches!(ev, InputEvent::Blur | InputEvent::PressEnter { .. }) {
                        return;
                    }
                    let raw = inp.read(cx).value().trim().replace(',', ".");
                    let prev = {
                        let model = cx.global::<GlobalAppModel>().0.clone();
                        model.read(cx).cfg_i64(key, default_val)
                    };
                    match raw.parse::<f64>() {
                        Ok(f) if f.is_finite() => {
                            let n = f.round() as i64;
                            let val = json!(n);
                            if !is_valid_config_value(key, &val) {
                                this.field_errors
                                    .insert(key, format!("Configuração inválida: {key} = {n}"));
                                inp.update(cx, |i, cx| i.set_value(format!("{prev}"), window, cx));
                                cx.notify();
                                return;
                            }
                            if this.save_cfg(key, val, cx) {
                                inp.update(cx, |i, cx| i.set_value(format!("{n}"), window, cx));
                            } else {
                                inp.update(cx, |i, cx| i.set_value(format!("{prev}"), window, cx));
                            }
                        }
                        _ => {
                            if !raw.is_empty() {
                                this.field_errors
                                    .insert(key, "Digite um número inteiro válido.".into());
                            }
                            inp.update(cx, |i, cx| i.set_value(format!("{prev}"), window, cx));
                            cx.notify();
                        }
                    }
                },
            ));
        };

        bind_str(
            &mut subs,
            cx,
            window,
            &palavras_in,
            "palavras",
            "ok aceitar continuar proximo",
        );
        bind_f64(&mut subs, cx, window, &intervalo_in, "intervalo", 1.5);
        bind_f64(&mut subs, cx, window, &cooldown_in, "cooldown", 10.0);
        bind_f64(&mut subs, cx, window, &janela_max_in, "janela_max", 120.0);
        bind_f64(&mut subs, cx, window, &inatividade_in, "inatividade", 0.0);
        bind_f64(&mut subs, cx, window, &tela_parada_in, "tela_parada", 0.0);
        bind_str(&mut subs, cx, window, &log_in, "log", "");
        bind_str(&mut subs, cx, window, &relatorio_in, "relatorio", "");
        bind_str(&mut subs, cx, window, &webhook_in, "webhook", "");
        bind_f64(&mut subs, cx, window, &confianca_in, "confianca", 0.8);
        bind_str(&mut subs, cx, window, &janela_in, "janela", "");
        bind_i64(&mut subs, cx, window, &max_cliques_in, "max_cliques", 0);
        bind_f64(&mut subs, cx, window, &variacao_in, "variacao", 0.0);
        bind_str(&mut subs, cx, window, &escala_in, "escala", "auto");
        bind_f64(&mut subs, cx, window, &duracao_in, "duracao_auto", 0.0);

        let mut page = Self {
            mais_aberto: init_layout == LayoutMode::Completo,
            field_errors: HashMap::new(),
            start_error: String::new(),
            alert_msg: String::new(),
            testing_alert: false,
            preview_loading: false,
            preview_state: None,
            auto_summary: None,
            last_game_seq: u64::MAX,
            last_tab_visit_seq: u64::MAX,
            last_finished_seq: init_finished_seq,
            live_preview_cleared_seq: None,
            was_running: init_running,
            palavras_in,
            intervalo_in,
            cooldown_in,
            janela_max_in,
            inatividade_in,
            tela_parada_in,
            log_in,
            relatorio_in,
            webhook_in,
            confianca_in,
            janela_in,
            max_cliques_in,
            variacao_in,
            escala_in,
            duracao_in,
            _subs: subs,
        };
        page.sync_from_config(window, cx);
        page
    }

    fn sync_from_config(&mut self, window: &mut Window, cx: &mut App) {
        let model = cx.global::<GlobalAppModel>().0.clone();
        let (
            palavras,
            intervalo,
            cooldown,
            janela_max,
            inatividade,
            tela_parada,
            log,
            relatorio,
            webhook,
            confianca,
            janela,
            max_cliques,
            variacao,
            escala,
            duracao,
        ) = {
            let m = model.read(cx);
            (
                m.cfg_str("palavras", "ok aceitar continuar proximo"),
                format!("{}", m.cfg_f64("intervalo", 1.5)),
                format!("{}", m.cfg_f64("cooldown", 10.0)),
                format!("{}", m.cfg_f64("janela_max", 120.0)),
                format!("{}", m.cfg_f64("inatividade", 0.0)),
                format!("{}", m.cfg_f64("tela_parada", 0.0)),
                m.cfg_str("log", ""),
                m.cfg_str("relatorio", ""),
                m.cfg_str("webhook", ""),
                format!("{}", m.cfg_f64("confianca", 0.8)),
                m.cfg_str("janela", ""),
                format!("{}", m.cfg_i64("max_cliques", 0)),
                format!("{}", m.cfg_f64("variacao", 0.0)),
                m.cfg_str("escala", "auto"),
                format!("{}", m.cfg_f64("duracao_auto", 0.0)),
            )
        };
        let mut set = |ent: &Entity<InputState>, v: String, cx: &mut App| {
            ent.update(cx, |i, cx| i.set_value(v, window, cx));
        };
        set(&self.palavras_in, palavras, cx);
        set(&self.intervalo_in, intervalo, cx);
        set(&self.cooldown_in, cooldown, cx);
        set(&self.janela_max_in, janela_max, cx);
        set(&self.inatividade_in, inatividade, cx);
        set(&self.tela_parada_in, tela_parada, cx);
        set(&self.log_in, log, cx);
        set(&self.relatorio_in, relatorio, cx);
        set(&self.webhook_in, webhook, cx);
        set(&self.confianca_in, confianca, cx);
        set(&self.janela_in, janela, cx);
        set(&self.max_cliques_in, max_cliques, cx);
        set(&self.variacao_in, variacao, cx);
        set(&self.escala_in, escala, cx);
        set(&self.duracao_in, duracao, cx);
    }

    fn save_cfg(&mut self, key: &'static str, val: Value, cx: &mut Context<Self>) -> bool {
        let model = cx.global::<GlobalAppModel>().0.clone();
        if !is_valid_config_value(key, &val) {
            self.field_errors
                .insert(key, format!("Configuração inválida: {key} = {val}"));
            cx.notify();
            return false;
        }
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
                self.field_errors.insert(key, e.clone());
                model.update(cx, |m, _| m.add_log(&e));
                cx.notify();
                false
            }
        }
    }

    fn field_err(&self, key: &'static str) -> Option<&str> {
        self.field_errors.get(key).map(String::as_str)
    }

    fn start(&mut self, cx: &mut Context<Self>) {
        let model = cx.global::<GlobalAppModel>().0.clone();
        self.start_error.clear();
        self.auto_summary = None;
        clear_last_auto_summary();
        clear_live_achados();

        let (ctx, args, prev_seq) = {
            let m = model.read(cx);
            let janela = m.cfg_str("janela", "");
            let palavras = m.cfg_str("palavras", "ok aceitar continuar proximo");
            (
                m.ctx.clone(),
                AutoStartArgs {
                    modo: Some(m.cfg_str("modo_auto", "imagem")),
                    intervalo: Some(m.cfg_f64("intervalo", 1.5)),
                    cooldown: Some(m.cfg_f64("cooldown", 10.0)),
                    confianca: Some(m.cfg_f64("confianca", 0.8)),
                    variacao: Some(m.cfg_f64("variacao", 0.0)),
                    max_cliques: Some(m.cfg_i64("max_cliques", 0)),
                    duracao: Some(m.cfg_f64("duracao_auto", 0.0)),
                    janela: (!janela.is_empty()).then_some(janela),
                    palavras: Some(palavras),
                },
                m.preview_image.as_ref().map(|(s, _)| *s),
            )
        };
        self.live_preview_cleared_seq = prev_seq;
        model.update(cx, |m, _| {
            m.live_status = LiveStatus::default();
            m.preview_image = None;
        });

        if let Err(e) = start_auto(&ctx, args) {
            self.start_error = e.clone();
            model.update(cx, |m, cx| {
                m.add_log(&e);
                cx.notify();
            });
        }
        cx.notify();
    }

    fn run_preview(&mut self, cx: &mut Context<Self>) {
        if self.preview_loading {
            return;
        }
        self.preview_loading = true;
        self.preview_state = Some(PreviewViewState::Loading);
        let model = cx.global::<GlobalAppModel>().0.clone();
        let ctx = model.read(cx).ctx.clone();
        let entity = cx.entity().clone();
        cx.spawn(async move |_, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    let mut result = auto_preview(&ctx)?;
                    let bgra = std::mem::take(&mut result.frame.bgra);
                    let image = crate::state::bgra_vec_to_render_image(
                        result.frame.w,
                        result.frame.h,
                        bgra,
                    );
                    Ok::<_, String>((result, image))
                })
                .await;
            let () = cx.update(|cx| {
                entity.update(cx, |this, cx| {
                    this.preview_loading = false;
                    this.preview_state = Some(match res {
                        Ok((result, image)) => PreviewViewState::Ready { img: image, result },
                        Err(e) => PreviewViewState::Error(e),
                    });
                    cx.notify();
                });
            });
        })
        .detach();
        cx.notify();
    }

    fn run_test_alert(&mut self, cx: &mut Context<Self>) {
        if self.testing_alert {
            return;
        }
        self.testing_alert = true;
        self.alert_msg = "Enviando…".into();
        let model = cx.global::<GlobalAppModel>().0.clone();
        let ctx = model.read(cx).ctx.clone();
        let entity = cx.entity().clone();
        cx.spawn(async move |_, cx| {
            let msg = cx
                .background_executor()
                .spawn(async move { test_auto_alert(&ctx) })
                .await;
            let () = cx.update(|cx| {
                entity.update(cx, |this, cx| {
                    this.testing_alert = false;
                    this.alert_msg = msg;
                    cx.notify();
                });
            });
        })
        .detach();
        cx.notify();
    }
}

impl Render for AutomaticoPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let model = cx.global::<GlobalAppModel>().0.clone();
        let (
            pal,
            layout,
            parado,
            rodando,
            run_mode,
            modo_str,
            ao_travar_str,
            notif_win,
            live_status,
            live_img_pair,
            game_seq,
            tab_visit_seq,
            finished_seq,
        ) = {
            let m = model.read(cx);
            (
                AppPalette::for_tema(m.tema()),
                m.auto_layout,
                !m.run_status.running,
                m.run_status.running,
                m.run_status.mode.clone(),
                m.cfg_str("modo_auto", "imagem"),
                m.cfg_str("ao_travar", "avisar"),
                m.cfg_bool("notificar_windows", true),
                m.live_status.clone(),
                m.preview_image.clone(),
                m.game_changed_seq,
                m.tab_visit_seq,
                m.last_finished_seq,
            )
        };

        if tab_visit_seq != self.last_tab_visit_seq {
            self.last_tab_visit_seq = tab_visit_seq;
            self.last_game_seq = game_seq;
            self.field_errors.clear();
            self.start_error.clear();
            self.sync_from_config(window, cx);
        } else if game_seq != self.last_game_seq {
            self.last_game_seq = game_seq;
            self.field_errors.clear();
            self.sync_from_config(window, cx);
        }

        if finished_seq != self.last_finished_seq {
            self.last_finished_seq = finished_seq;
            if let Some(summary) = last_auto_summary() {
                self.auto_summary = Some(summary);
            }
            self.live_preview_cleared_seq = live_img_pair.as_ref().map(|(s, _)| *s);
            clear_live_achados();
            model.update(cx, |m, _| {
                m.live_status = LiveStatus::default();
                m.preview_image = None;
            });
        }

        if !self.was_running && rodando && run_mode.as_deref() == Some("automatico") {
            self.auto_summary = None;
            self.start_error.clear();
        }
        self.was_running = rodando;

        let live_img = live_img_pair
            .filter(|(seq, _)| self.live_preview_cleared_seq != Some(*seq))
            .map(|(_, i)| i);

        let vp = window.viewport_size();
        let narrow = is_auto_narrow(vp.width);
        let max_h_vivo = vp.height * 0.42;
        let max_h_resultado = vp.height * 0.50;

        let modo = AutoMode::from_str(&modo_str);
        let ao_travar = AoTravar::from_str(&ao_travar_str);

        let top = div()
            .flex_shrink_0()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(12.0))
            .child(
                div()
                    .text_size(px(22.0))
                    .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                    .text_color(pal.texto)
                    .child("Automático"),
            )
            .child(
                btn(
                    "auto-layout-toggle",
                    if layout == LayoutMode::Simples {
                        "Layout completo"
                    } else {
                        "Layout simples"
                    },
                    BtnVariant::Subtle,
                    BtnSize::Normal,
                    false,
                    pal,
                )
                .on_click(cx.listener(|_this, _, _, cx| {
                    let model = cx.global::<GlobalAppModel>().0.clone();
                    let next = if model.read(cx).auto_layout == LayoutMode::Simples {
                        LayoutMode::Completo
                    } else {
                        LayoutMode::Simples
                    };
                    model.update(cx, |m, cx| {
                        m.set_auto_layout(next);
                        m.update_live_preview_gate();
                        cx.notify();
                    });
                    cx.notify();
                })),
            );

        let modes_meta = [
            (
                AutoMode::Imagem,
                "Imagem",
                "Procura as imagens dos botões (página Botões). É o mais preciso.",
            ),
            (
                AutoMode::Texto,
                "Texto (OCR)",
                "Lê o texto da janela e procura as palavras que você digitar.",
            ),
            (
                AutoMode::Auto,
                "Automático (OCR)",
                "Procura as palavras dentro de cada linha de texto lida na janela.",
            ),
        ];

        let mut modes_row = if narrow {
            div().mt(px(10.0)).flex().flex_col().gap(px(10.0))
        } else {
            div().mt(px(10.0)).flex().gap(px(10.0))
        };
        for (idx, (id, titulo, desc)) in modes_meta.iter().enumerate() {
            let active = modo == *id;
            let id_c = *id;
            let mut card = div()
                .id(("auto-mode-card", idx))
                .min_w_0()
                .bg(pal.campo)
                .flex()
                .flex_col()
                .items_start()
                .gap(px(4.0))
                .cursor(CursorStyle::PointingHand)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.save_cfg("modo_auto", json!(id_c.as_str()), cx);
                }))
                .child(
                    div()
                        .text_size(px(13.0))
                        .font_weight(gpui_kit::FontWeight::BOLD)
                        .text_color(pal.texto)
                        .child(*titulo),
                )
                .child(
                    div()
                        .w_full()
                        .min_w_0()
                        .text_size(px(11.5))
                        .line_height(gpui_kit::relative(1.35))
                        .text_color(pal.mudo)
                        .child(*desc),
                );
            card = if narrow { card.w_full() } else { card.flex_1() };
            card = if active {
                card.border_2()
                    .border_color(pal.acento)
                    .px(px(13.0))
                    .py(px(11.0))
            } else {
                card.border_1()
                    .border_color(pal.borda)
                    .px(px(14.0))
                    .py(px(12.0))
            };
            modes_row = modes_row.child(card);
        }

        let mut card_modo = card_box(pal)
            .child(section_heading("Como encontrar os botões", None, pal))
            .child(modes_row);
        if let Some(err) = self.field_err("modo_auto") {
            card_modo = card_modo.child(error_field_banner(err.to_string(), pal).mt(px(6.0)));
        }

        let mut card_varredura = card_box(pal).child(section_heading(
            "Varredura",
            Some("De quanto em quanto tempo olhar a tela e quanto esperar antes de clicar de novo no mesmo botão."),
            pal,
        ));
        if modo != AutoMode::Imagem {
            card_varredura = card_varredura.child(form_row_with_error(
                "Textos a procurar",
                Some("Separe por vírgula (ex.: Novo jogo, Continuar) ou por espaço (ok aceitar)."),
                self.field_err("palavras"),
                div()
                    .w_full()
                    .max_w(px(360.0))
                    .child(styled_input(&self.palavras_in, pal))
                    .into_any_element(),
                pal,
            ));
        }
        card_varredura = card_varredura
            .child(form_row_with_error(
                "Olhar a tela a cada",
                Some("Menos tempo = mais rápido, mas usa mais o computador."),
                self.field_err("intervalo"),
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        div()
                            .w(px(90.0))
                            .child(styled_input(&self.intervalo_in, pal)),
                    )
                    .child(div().text_size(px(12.0)).text_color(pal.mudo).child("s"))
                    .into_any_element(),
                pal,
            ))
            .child(form_row_with_error(
                "Esperar entre cliques iguais",
                Some("Evita clicar duas vezes no mesmo botão."),
                self.field_err("cooldown"),
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        div()
                            .w(px(90.0))
                            .child(styled_input(&self.cooldown_in, pal)),
                    )
                    .child(div().text_size(px(12.0)).text_color(pal.mudo).child("s"))
                    .into_any_element(),
                pal,
            ));

        let mut left_col = div()
            .w_full()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(14.0))
            .child(card_modo)
            .child(card_varredura);

        if layout == LayoutMode::Completo {
            let entity_tr = cx.entity().clone();
            let entity_nt = cx.entity().clone();
            let seg_travar = segmented_buttons(
                "auto-ao-travar",
                &[(AoTravar::Avisar, "Só avisar"), (AoTravar::Parar, "Parar")],
                &ao_travar,
                false,
                pal,
                move |v, _, cx| {
                    entity_tr.update(cx, |this, cx| {
                        this.save_cfg("ao_travar", json!(v.as_str()), cx);
                    });
                },
            );
            let sw_notif = toggle_switch(
                "auto-notif-sw",
                notif_win,
                false,
                pal,
                move |next, _, cx| {
                    entity_nt.update(cx, |this, cx| {
                        this.save_cfg("notificar_windows", json!(next), cx);
                    });
                },
            );

            let mut test_alert_dica = div()
                .w_full()
                .min_w_0()
                .pl(px(206.0))
                .flex()
                .flex_col()
                .child(
                    div()
                        .w_full()
                        .min_w_0()
                        .text_size(px(11.5))
                        .text_color(pal.mudo)
                        .child("Manda uma mensagem de teste pelos avisos ligados acima."),
                );
            if !self.alert_msg.is_empty() {
                test_alert_dica = test_alert_dica.child(
                    div()
                        .w_full()
                        .min_w_0()
                        .text_size(px(12.0))
                        .text_color(pal.mudo)
                        .child(self.alert_msg.clone()),
                );
            }
            let test_alert_row = div()
                .w_full()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(4.0))
                .mt(px(14.0))
                .child(
                    div()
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
                                .child("Testar aviso"),
                        )
                        .child(
                            div().flex_1().min_w_0().flex().items_center().child(
                                btn(
                                    "auto-test-alert",
                                    "Testar aviso",
                                    BtnVariant::Subtle,
                                    BtnSize::Normal,
                                    self.testing_alert,
                                    pal,
                                )
                                .on_click(cx.listener(|this, _, _, cx| this.run_test_alert(cx))),
                            ),
                        ),
                )
                .child(test_alert_dica);

            let card_seg = card_box(pal)
                .child(section_heading("Segurança e registro", None, pal))
                .child(form_row_with_error(
                    "Janela sumida por mais de",
                    Some("Desiste se a janela do jogo não voltar. 0 = nunca."),
                    self.field_err("janela_max"),
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(
                            div()
                                .w(px(90.0))
                                .child(styled_input(&self.janela_max_in, pal)),
                        )
                        .child(div().text_size(px(12.0)).text_color(pal.mudo).child("s"))
                        .into_any_element(),
                    pal,
                ))
                .child(form_row_with_error(
                    "Sem nenhum clique por",
                    Some("Avisa (ou para) se nada for clicado por esse tempo. 0 = desligado."),
                    self.field_err("inatividade"),
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(
                            div()
                                .w(px(90.0))
                                .child(styled_input(&self.inatividade_in, pal)),
                        )
                        .child(div().text_size(px(12.0)).text_color(pal.mudo).child("s"))
                        .into_any_element(),
                    pal,
                ))
                .child(form_row_with_error(
                    "Tela sem mudar por",
                    Some("Avisa (ou para) se a imagem do jogo ficar parada por esse tempo: jogo travado. 0 = desligado."),
                    self.field_err("tela_parada"),
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(
                            div()
                                .w(px(90.0))
                                .child(styled_input(&self.tela_parada_in, pal)),
                        )
                        .child(div().text_size(px(12.0)).text_color(pal.mudo).child("s"))
                        .into_any_element(),
                    pal,
                ))
                .child(form_row_with_error(
                    "Ao travar",
                    Some("O que fazer quando passar do tempo sem clicar ou com a tela parada."),
                    self.field_err("ao_travar"),
                    seg_travar.into_any_element(),
                    pal,
                ))
                .child(form_row_with_error(
                    "Arquivo de registro",
                    Some("Opcional: grava cada clique numa planilha (.csv). Vazio = não grava."),
                    self.field_err("log"),
                    div()
                        .w_full()
                        .max_w(px(360.0))
                        .child(styled_input(&self.log_in, pal))
                        .into_any_element(),
                    pal,
                ))
                .child(form_row_with_error(
                    "Relatório final",
                    Some("Opcional: ao terminar, salva o resumo da sessão. Termine em .json para um arquivo de dados; senão sai texto legível. Vazio = não grava."),
                    self.field_err("relatorio"),
                    div()
                        .w_full()
                        .max_w(px(360.0))
                        .child(styled_input(&self.relatorio_in, pal))
                        .into_any_element(),
                    pal,
                ))
                .child(form_row_with_error(
                    "Avisar pelo Windows",
                    Some("Mostra um balão quando o jogo travar, aparecer tela de erro, a janela sumir ou o Automático terminar."),
                    self.field_err("notificar_windows"),
                    sw_notif.into_any_element(),
                    pal,
                ))
                .child(form_row_with_error(
                    "Webhook (Discord, Telegram…)",
                    Some("Opcional: manda o aviso para o celular. Cole a URL do webhook ou use telegram:TOKEN@CHAT_ID. Só texto; o endereço nunca aparece no registro."),
                    self.field_err("webhook"),
                    div()
                        .w_full()
                        .max_w(px(360.0))
                        .child(styled_input(&self.webhook_in, pal))
                        .into_any_element(),
                    pal,
                ))
                .child(test_alert_row);
            left_col = left_col.child(card_seg);
        }

        let mais_open = layout == LayoutMode::Completo || self.mais_aberto;
        let mut card_mais = card_box(pal).child(
            div()
                .id("auto-mais-toggle")
                .when(mais_open, |d| d.mb(px(2.0)))
                .flex()
                .items_center()
                .gap(px(6.0))
                .cursor(CursorStyle::PointingHand)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.mais_aberto = !this.mais_aberto;
                    cx.notify();
                }))
                .child(
                    div()
                        .text_size(px(12.0))
                        .text_color(pal.texto)
                        .child(if mais_open { "▾" } else { "▸" }),
                )
                .child(
                    div()
                        .text_size(px(14.0))
                        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                        .text_color(pal.texto)
                        .child("Mais opções"),
                ),
        );
        if mais_open {
            if modo == AutoMode::Imagem {
                card_mais = card_mais.child(form_row_with_error(
                    "Confiança mínima",
                    Some("0,8 é um bom começo. Abaixe se não acha o botão; suba se clica errado."),
                    self.field_err("confianca"),
                    div()
                        .w(px(90.0))
                        .child(styled_input(&self.confianca_in, pal))
                        .into_any_element(),
                    pal,
                ));
            }
            card_mais = card_mais
                .child(form_row_with_error(
                    "Janela do jogo",
                    Some("Parte do título. Vazio = a tela inteira."),
                    self.field_err("janela"),
                    div()
                        .w_full()
                        .max_w(px(360.0))
                        .child(styled_input(&self.janela_in, pal))
                        .into_any_element(),
                    pal,
                ))
                .child(form_row_with_error(
                    "Parar após",
                    Some("Número de cliques. 0 = sem limite."),
                    self.field_err("max_cliques"),
                    div()
                        .w(px(90.0))
                        .child(styled_input(&self.max_cliques_in, pal))
                        .into_any_element(),
                    pal,
                ));
            if layout == LayoutMode::Completo {
                card_mais = card_mais.child(form_row_with_error(
                    "Variação dos tempos",
                    Some("0,2 = espalha as esperas em ±20% para parecer mais natural."),
                    self.field_err("variacao"),
                    div()
                        .w(px(90.0))
                        .child(styled_input(&self.variacao_in, pal))
                        .into_any_element(),
                    pal,
                ));
                if modo == AutoMode::Imagem {
                    card_mais = card_mais.child(form_row_with_error(
                        "Tamanho dos botões",
                        Some(
                            "“auto” acha sozinho. Ou um número (1 = tamanho original, 0.6 = 60%).",
                        ),
                        self.field_err("escala"),
                        div()
                            .w(px(64.0))
                            .child(styled_input(&self.escala_in, pal))
                            .into_any_element(),
                        pal,
                    ));
                }
                card_mais = card_mais.child(form_row_with_error(
                    "Parar depois de",
                    Some("Tempo total ligado. 0 = sem limite."),
                    self.field_err("duracao_auto"),
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(div().w(px(90.0)).child(styled_input(&self.duracao_in, pal)))
                        .child(div().text_size(px(12.0)).text_color(pal.mudo).child("s"))
                        .into_any_element(),
                    pal,
                ));
            }
        }
        left_col = left_col.child(card_mais);

        let mut kv_pairs: Vec<(&'static str, String)> = Vec::new();
        let has_live_tick = rodando
            && run_mode.as_deref() == Some("automatico")
            && (live_status.partida > 0
                || live_status.acoes > 0
                || live_status.segundos > 0.0
                || live_status.ultimo.is_some());
        if has_live_tick {
            kv_pairs.push(("Tempo ligado", fmt_hms(live_status.segundos)));
            kv_pairs.push(("Partida", format!("#{}", live_status.partida)));
            kv_pairs.push(("Ações", live_status.acoes.to_string()));
            kv_pairs.push(("Último", live_status.ultimo.unwrap_or_else(|| "—".into())));
            if let Some(et) = live_status.etapa
                && !et.is_empty()
            {
                kv_pairs.push(("Etapa", et));
            }
            if let Some(esc) = live_status.escala {
                kv_pairs.push((
                    "Tamanho dos botões",
                    format!("{}%", (esc * 100.0).round() as i64),
                ));
            }
            if live_status.avisos > 0 {
                kv_pairs.push(("Avisos", live_status.avisos.to_string()));
            }
        } else if rodando {
            kv_pairs.push(("Estado", "Ligando…".into()));
        } else if let Some(ref fim) = self.auto_summary {
            kv_pairs.push(("Terminou", fim.motivo.clone()));
            kv_pairs.push(("Partidas", fim.partidas.to_string()));
            kv_pairs.push(("Ações", fim.acoes.to_string()));
            let cliques_txt = fmt_counts(&fim.cliques);
            if !cliques_txt.is_empty() {
                kv_pairs.push(("Cliques", cliques_txt));
            }
            let arrastos_txt = fmt_counts(&fim.arrastos);
            if !arrastos_txt.is_empty() {
                kv_pairs.push(("Arrastos", arrastos_txt));
            }
            let falhas_txt = fmt_counts(&fim.falhas);
            if !falhas_txt.is_empty() {
                kv_pairs.push(("Falhas", falhas_txt));
            }
            let start_idx = fim.avisos.len().saturating_sub(5);
            for a in &fim.avisos[start_idx..] {
                kv_pairs.push(("Aviso", a.clone()));
            }
        } else {
            kv_pairs.push(("", "Quando ligar, o andamento aparece aqui.".into()));
        }

        let max_key_chars = kv_pairs
            .iter()
            .map(|(k, _)| k.chars().count())
            .max()
            .unwrap_or(0);
        let key_col_w = if max_key_chars == 0 {
            px(0.0)
        } else {
            px((max_key_chars as f32) * 7.0 + 4.0)
        };
        let mut kv_rows = Vec::with_capacity(kv_pairs.len());
        for (k, v) in kv_pairs {
            if k.is_empty() {
                kv_rows.push(
                    div()
                        .w_full()
                        .min_w_0()
                        .text_size(px(12.5))
                        .font_weight(gpui_kit::FontWeight::NORMAL)
                        .text_color(pal.texto)
                        .child(v),
                );
            } else {
                kv_rows.push(
                    div()
                        .w_full()
                        .min_w_0()
                        .flex()
                        .items_start()
                        .gap(px(12.0))
                        .text_size(px(12.5))
                        .child(
                            div()
                                .w(key_col_w)
                                .flex_shrink_0()
                                .font_weight(gpui_kit::FontWeight::NORMAL)
                                .text_color(pal.mudo)
                                .child(k),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_left()
                                .font_weight(gpui_kit::FontWeight::NORMAL)
                                .text_color(pal.texto)
                                .child(v),
                        ),
                );
            }
        }

        let partidas_card = card_box(pal)
            .child(section_heading("Partidas", None, pal))
            .child(
                div()
                    .mt(px(10.0))
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .children(kv_rows),
            );

        let mut right_col = div()
            .w_full()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(14.0))
            .child(partidas_card);

        if layout == LayoutMode::Completo {
            let mut visao_card = card_box(pal).child(section_heading("Visão ao vivo", None, pal));
            if rodando && let Some(image) = live_img {
                let uniq = dedupe_achados(last_live_achados());
                let caption = if uniq.is_empty() {
                    "Não achou nenhum botão agora.".to_string()
                } else {
                    format!("Achou agora: {}", uniq.join(", "))
                };
                visao_card = visao_card
                    .child(
                        img(image)
                            .w_full()
                            .max_h(max_h_vivo)
                            .mt(px(8.0))
                            .mb(px(12.0))
                            .object_fit(gpui_kit::ObjectFit::Contain)
                            .bg(pal.campo)
                            .rounded(px(6.0))
                            .border_1()
                            .border_color(pal.borda),
                    )
                    .child(
                        div()
                            .mb(px(12.0))
                            .text_size(px(12.0))
                            .text_color(pal.mudo)
                            .child(caption),
                    );
            } else {
                visao_card = visao_card.child(
                    div()
                        .my(px(12.0))
                        .text_size(px(12.0))
                        .text_color(pal.mudo)
                        .child(if rodando {
                            "Esperando a primeira foto…"
                        } else {
                            "Aparece aqui enquanto o Automático estiver ligado."
                        }),
                );
            }
            right_col = right_col.child(visao_card);
        }

        let action_bar = div()
            .flex_shrink_0()
            .w_full()
            .flex()
            .items_center()
            .justify_end()
            .gap(px(10.0))
            .bg(pal.bg)
            .px(px(32.0))
            .py(px(10.0))
            .child(
                btn(
                    "auto-preview",
                    "Pré-visualizar",
                    BtnVariant::Default,
                    BtnSize::Normal,
                    !parado || self.preview_loading,
                    pal,
                )
                .on_click(cx.listener(|this, _, _, cx| this.run_preview(cx))),
            )
            .child(
                btn(
                    "auto-start",
                    if rodando { "Ligado" } else { "Iniciar" },
                    BtnVariant::Primary,
                    BtnSize::Normal,
                    !parado,
                    pal,
                )
                .on_click(cx.listener(|this, _, _, cx| this.start(cx))),
            );

        let grade = if narrow {
            div()
                .w_full()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(16.0))
                .child(left_col)
                .child(right_col)
                .into_any_element()
        } else {
            div()
                .w_full()
                .min_w_0()
                .flex()
                .items_start()
                .gap(px(16.0))
                .child(div().flex_1().min_w_0().child(left_col))
                .child(div().w(px(300.0)).flex_shrink_0().child(right_col))
                .into_any_element()
        };

        let mut page = div()
            .w_full()
            .min_w_0()
            .px(px(32.0))
            .pt(px(28.0))
            .pb(px(12.0))
            .flex()
            .flex_col()
            .gap(px(16.0))
            .child(top)
            .child(
                div()
                    .my(px(12.0))
                    .text_size(px(12.0))
                    .text_color(pal.mudo)
                    .child("Deixe o jogo aberto e ligue: o programa olha a janela e clica sozinho nos botões que você configurou."),
            )
            .child(grade);

        if !self.start_error.is_empty() {
            page = page.child(error_field_banner(self.start_error.clone(), pal).mt(px(6.0)));
        }

        if let Some(ref state) = self.preview_state {
            let mut resultado = div().w_full().min_w_0().flex().flex_col();
            match state {
                PreviewViewState::Loading => {
                    resultado = resultado.child(
                        div()
                            .text_size(px(13.0))
                            .text_color(pal.aviso)
                            .child("Tirando uma foto e procurando…"),
                    );
                }
                PreviewViewState::Error(err) => {
                    resultado = resultado.child(
                        div()
                            .text_size(px(13.0))
                            .text_color(pal.aviso)
                            .child(err.clone()),
                    );
                }
                PreviewViewState::Ready { img: image, result } => {
                    let esc_txt = result.escala.map_or_else(String::new, |e| {
                        format!(" Tamanho dos botões: {}%.", (e * 100.0).round() as i64)
                    });
                    resultado = resultado
                        .child(
                            div()
                                .text_size(px(14.0))
                                .font_weight(gpui_kit::FontWeight::BOLD)
                                .text_color(pal.texto)
                                .child("Pré-visualização"),
                        )
                        .child(
                            div()
                                .my(px(12.0))
                                .text_size(px(12.0))
                                .text_color(pal.mudo)
                                .child(format!(
                                    "Foto: {}, {}×{}. Levou {} ms.{esc_txt} Nada foi clicado.",
                                    result.origem, result.largura, result.altura, result.ms
                                )),
                        );
                    if let Some(image) = image {
                        resultado = resultado.child(
                            img(image.clone())
                                .w_full()
                                .max_h(max_h_resultado)
                                .mt(px(8.0))
                                .mb(px(12.0))
                                .object_fit(gpui_kit::ObjectFit::Contain)
                                .bg(pal.campo)
                                .rounded(px(6.0))
                                .border_1()
                                .border_color(pal.borda),
                        );
                    }
                    if result.achados.is_empty() {
                        resultado = resultado.child(
                            div()
                                .text_size(px(13.0))
                                .text_color(pal.aviso)
                                .child("Nenhum botão foi achado agora."),
                        );
                    } else {
                        let mut list = div().flex().flex_col().gap(px(6.0));
                        for a in &result.achados {
                            let conf_txt = if a.confianca > 0.0 && (a.confianca - 1.0).abs() > 1e-6
                            {
                                format!(", confiança {}", a.confianca)
                            } else {
                                String::new()
                            };
                            list = list.child(div().text_size(px(13.0)).text_color(pal.ok).child(
                                format!(
                                    "✔ {} — {}{conf_txt}, clique em ({}, {})",
                                    a.nome, a.acao, a.x, a.y
                                ),
                            ));
                        }
                        resultado = resultado.child(
                            div()
                                .mt(px(8.0))
                                .mb(px(14.0))
                                .max_h(max_h_resultado)
                                .flex()
                                .flex_col()
                                .child(
                                    list.id("auto-res-list")
                                        .flex_1()
                                        .min_h_0()
                                        .overflow_y_scrollbar(),
                                ),
                        );
                    }
                }
            }
            page = page.child(resultado);
        }

        div()
            .size_full()
            .min_h_0()
            .min_w_0()
            .flex()
            .flex_col()
            .child(
                div()
                    .id("auto-page-scroll")
                    .flex_1()
                    .min_h_0()
                    .min_w_0()
                    .overflow_y_scrollbar()
                    .child(page),
            )
            .child(action_bar)
    }
}
