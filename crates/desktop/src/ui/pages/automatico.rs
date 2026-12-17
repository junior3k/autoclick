//! Automatic Scanner page (`AutomaticoPage`) with Simple/Complete layout, live preview, and alerts.

use crate::dialogs::test_auto_alert;
use crate::state::{GlobalAppModel, LayoutMode};
use crate::theme::AppPalette;
use crate::ui::widgets::{
    BtnSize, BtnVariant, alert_banner, btn, card_box, form_row, is_auto_narrow, is_form_stacked,
    page_pad_x, section_heading, segmented_buttons, styled_input, toggle_switch,
};
use autoclick_application::auto_service::{AutoStartArgs, start_auto};
use autoclick_application::tools_service::{capture_reference_screen, test_vision_on_reference};
use autoclick_domain::vision_types::LabeledHit;
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::{
    App, AppContext as _, Context, CursorStyle, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, RenderImage, StatefulInteractiveElement as _, Styled as _,
    StyledImage as _, Subscription, Window, div, img, px,
};
use serde_json::{Value, json};
use std::sync::Arc;
use std::time::Instant;

fn fmt_hms(seg: f64) -> String {
    let s = seg.max(0.0).round() as u64;
    format!("{:02}:{:02}:{:02}", s / 3600, (s / 60) % 60, s % 60)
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

struct PreviewResult {
    img: Option<Arc<RenderImage>>,
    hits: Vec<LabeledHit>,
    ms: u128,
    erro: Option<String>,
}

pub struct AutomaticoPage {
    mais_aberto: bool,
    field_error: String,
    alert_msg: String,
    testing_alert: bool,
    preview_loading: bool,
    preview_result: Option<PreviewResult>,
    last_game_seq: u64,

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
                        key: &'static str| {
            subs.push(
                cx.subscribe_in(ent, window, move |this, inp, ev: &InputEvent, _, cx| {
                    if matches!(ev, InputEvent::Blur | InputEvent::PressEnter { .. }) {
                        let val = inp.read(cx).value().trim().to_string();
                        this.save_cfg(key, json!(val), cx);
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
                        this.save_cfg(key, json!(n), cx);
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
                        this.save_cfg(key, json!(n), cx);
                    }
                }),
            );
        };

        bind_str(&mut subs, cx, window, &palavras_in, "palavras");
        bind_f64(&mut subs, cx, window, &intervalo_in, "intervalo");
        bind_f64(&mut subs, cx, window, &cooldown_in, "cooldown");
        bind_f64(&mut subs, cx, window, &janela_max_in, "janela_max");
        bind_f64(&mut subs, cx, window, &inatividade_in, "inatividade");
        bind_f64(&mut subs, cx, window, &tela_parada_in, "tela_parada");
        bind_str(&mut subs, cx, window, &log_in, "log");
        bind_str(&mut subs, cx, window, &relatorio_in, "relatorio");
        bind_str(&mut subs, cx, window, &webhook_in, "webhook");
        bind_f64(&mut subs, cx, window, &confianca_in, "confianca");
        bind_str(&mut subs, cx, window, &janela_in, "janela");
        bind_i64(&mut subs, cx, window, &max_cliques_in, "max_cliques");
        bind_f64(&mut subs, cx, window, &variacao_in, "variacao");
        bind_str(&mut subs, cx, window, &escala_in, "escala");
        bind_f64(&mut subs, cx, window, &duracao_in, "duracao_auto");

        let mut page = Self {
            mais_aberto: false,
            field_error: String::new(),
            alert_msg: String::new(),
            testing_alert: false,
            preview_loading: false,
            preview_result: None,
            last_game_seq: u64::MAX,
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

    fn save_cfg(&mut self, key: &str, val: Value, cx: &mut Context<Self>) {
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

    fn start(&mut self, cx: &mut Context<Self>) {
        let model = cx.global::<GlobalAppModel>().0.clone();
        self.field_error.clear();
        let (ctx, args) = {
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
                    palavras: (!palavras.is_empty()).then_some(palavras),
                },
            )
        };
        if let Err(e) = start_auto(&ctx, args) {
            self.field_error = e.clone();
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
        let model = cx.global::<GlobalAppModel>().0.clone();
        let (ctx, janela, conf) = {
            let m = model.read(cx);
            let j = m.cfg_str("janela", "");
            (
                m.ctx.clone(),
                (!j.is_empty()).then_some(j),
                m.cfg_f64("confianca", 0.8),
            )
        };
        let entity = cx.entity().clone();
        cx.spawn(async move |_, cx| {
            let t0 = Instant::now();
            let res = cx
                .background_executor()
                .spawn(async move {
                    capture_reference_screen(&ctx, janela.as_deref())?;
                    test_vision_on_reference(&ctx, conf)
                })
                .await;
            let ms = t0.elapsed().as_millis();
            let () = cx.update(|cx| {
                model.update(cx, |m, _| m.refresh_preview_image());
                let img = model
                    .read(cx)
                    .preview_image
                    .as_ref()
                    .map(|(_, i)| i.clone());
                entity.update(cx, |this, cx| {
                    this.preview_loading = false;
                    this.preview_result = Some(match res {
                        Ok(hits) => PreviewResult {
                            img,
                            hits,
                            ms,
                            erro: None,
                        },
                        Err(e) => PreviewResult {
                            img: None,
                            hits: vec![],
                            ms,
                            erro: Some(e),
                        },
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
            modo_str,
            ao_travar_str,
            notif_win,
            live_status,
            live_img,
            game_seq,
        ) = {
            let m = model.read(cx);
            (
                AppPalette::for_tema(m.tema()),
                m.auto_layout,
                !m.run_status.running,
                m.run_status.running,
                m.cfg_str("modo_auto", "imagem"),
                m.cfg_str("ao_travar", "avisar"),
                m.cfg_bool("notificar_windows", true),
                m.live_status.clone(),
                m.preview_image.as_ref().map(|(_, i)| i.clone()),
                m.game_changed_seq,
            )
        };

        if game_seq != self.last_game_seq {
            self.last_game_seq = game_seq;
            self.sync_from_config(window, cx);
        }

        let vp_w = window.viewport_size().width;
        let narrow = is_auto_narrow(vp_w);
        let stack_form = is_form_stacked(vp_w);

        let modo = AutoMode::from_str(&modo_str);
        let ao_travar = AoTravar::from_str(&ao_travar_str);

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
                    BtnVariant::SubtleBg,
                    BtnSize::Normal,
                    false,
                    pal,
                )
                .on_click(cx.listener(|_, _, _, cx| {
                    let model = cx.global::<GlobalAppModel>().0.clone();
                    model.update(cx, |m, cx| {
                        m.auto_layout = if m.auto_layout == LayoutMode::Simples {
                            LayoutMode::Completo
                        } else {
                            LayoutMode::Simples
                        };
                        m.update_live_preview_gate();
                        cx.notify();
                    });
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
            div().flex().flex_col().gap(px(10.0))
        } else {
            div().flex().gap(px(10.0))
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
                .gap(px(4.0))
                .cursor(CursorStyle::PointingHand)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.save_cfg("modo_auto", json!(id_c.as_str()), cx);
                }))
                .child(
                    div()
                        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                        .text_color(pal.texto)
                        .child(*titulo),
                )
                .child(div().text_size(px(12.0)).text_color(pal.mudo).child(*desc));
            card = if narrow { card.w_full() } else { card.flex_1() };
            card = if active {
                card.border_2().border_color(pal.acento).p(px(11.0))
            } else {
                card.border_1().border_color(pal.borda).p(px(12.0))
            };
            modes_row = modes_row.child(card);
        }

        let card_modo = card_box(pal)
            .child(section_heading("Como encontrar os botões", None, pal))
            .child(modes_row);

        let mut card_varredura = card_box(pal).child(section_heading(
            "Varredura",
            Some("De quanto em quanto tempo olhar a tela e quanto esperar antes de clicar de novo no mesmo botão."),
            pal,
        ));
        if modo != AutoMode::Imagem {
            card_varredura = card_varredura.child(form_row(
                "Textos a procurar",
                Some("Separe por vírgula (ex.: Novo jogo, Continuar) ou por espaço."),
                div()
                    .w_full()
                    .max_w(px(360.0))
                    .child(styled_input(&self.palavras_in, pal))
                    .into_any_element(),
                stack_form,
                pal,
            ));
        }
        card_varredura = card_varredura
            .child(form_row(
                "Olhar a tela a cada",
                Some("Menos tempo = mais rápido, mas usa mais o computador."),
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        div()
                            .w(px(90.0))
                            .child(styled_input(&self.intervalo_in, pal)),
                    )
                    .child(div().text_color(pal.mudo).child("s"))
                    .into_any_element(),
                stack_form,
                pal,
            ))
            .child(form_row(
                "Esperar entre cliques iguais",
                Some("Evita clicar duas vezes no mesmo botão."),
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        div()
                            .w(px(90.0))
                            .child(styled_input(&self.cooldown_in, pal)),
                    )
                    .child(div().text_color(pal.mudo).child("s"))
                    .into_any_element(),
                stack_form,
                pal,
            ));

        let mut left_col = if narrow {
            div().w_full().min_w_0()
        } else {
            div().flex_1().min_w_0()
        }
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

            let card_seg = card_box(pal)
                .child(section_heading("Segurança e registro", None, pal))
                .child(form_row(
                    "Janela sumida por mais de",
                    Some("Desiste se a janela do jogo não voltar. 0 = nunca."),
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(
                            div()
                                .w(px(90.0))
                                .child(styled_input(&self.janela_max_in, pal)),
                        )
                        .child(div().text_color(pal.mudo).child("s"))
                        .into_any_element(),
                    stack_form,
                    pal,
                ))
                .child(form_row(
                    "Sem nenhum clique por",
                    Some("Avisa (ou para) se nada for clicado por esse tempo. 0 = desligado."),
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(
                            div()
                                .w(px(90.0))
                                .child(styled_input(&self.inatividade_in, pal)),
                        )
                        .child(div().text_color(pal.mudo).child("s"))
                        .into_any_element(),
                    stack_form,
                    pal,
                ))
                .child(form_row(
                    "Tela sem mudar por",
                    Some("Avisa (ou para) se a imagem ficar parada: jogo travado."),
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(
                            div()
                                .w(px(90.0))
                                .child(styled_input(&self.tela_parada_in, pal)),
                        )
                        .child(div().text_color(pal.mudo).child("s"))
                        .into_any_element(),
                    stack_form,
                    pal,
                ))
                .child(form_row(
                    "Ao travar",
                    None,
                    seg_travar.into_any_element(),
                    stack_form,
                    pal,
                ))
                .child(form_row(
                    "Arquivo de registro",
                    None,
                    div()
                        .w_full()
                        .max_w(px(360.0))
                        .child(styled_input(&self.log_in, pal))
                        .into_any_element(),
                    stack_form,
                    pal,
                ))
                .child(form_row(
                    "Relatório final",
                    None,
                    div()
                        .w_full()
                        .max_w(px(360.0))
                        .child(styled_input(&self.relatorio_in, pal))
                        .into_any_element(),
                    stack_form,
                    pal,
                ))
                .child(form_row(
                    "Avisar pelo Windows",
                    None,
                    sw_notif.into_any_element(),
                    stack_form,
                    pal,
                ))
                .child(form_row(
                    "Webhook (Discord, Telegram…)",
                    None,
                    div()
                        .w_full()
                        .max_w(px(360.0))
                        .child(styled_input(&self.webhook_in, pal))
                        .into_any_element(),
                    stack_form,
                    pal,
                ))
                .child(form_row(
                    "Testar aviso",
                    None,
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap(px(10.0))
                        .child(
                            btn(
                                "auto-test-alert",
                                "Testar aviso",
                                BtnVariant::Subtle,
                                BtnSize::Normal,
                                self.testing_alert,
                                pal,
                            )
                            .on_click(cx.listener(|this, _, _, cx| this.run_test_alert(cx))),
                        )
                        .child(
                            div()
                                .min_w_0()
                                .text_size(px(12.0))
                                .text_color(pal.mudo)
                                .child(self.alert_msg.clone()),
                        )
                        .into_any_element(),
                    stack_form,
                    pal,
                ));
            left_col = left_col.child(card_seg);
        }

        let mais_open = layout == LayoutMode::Completo || self.mais_aberto;
        let mut card_mais = card_box(pal).child(
            div()
                .id("auto-mais-toggle")
                .flex()
                .items_center()
                .justify_between()
                .cursor(CursorStyle::PointingHand)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.mais_aberto = !this.mais_aberto;
                    cx.notify();
                }))
                .child(
                    div()
                        .text_size(px(14.0))
                        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                        .text_color(pal.texto)
                        .child("Mais opções"),
                )
                .child(
                    div()
                        .text_size(px(12.0))
                        .text_color(pal.mudo)
                        .child(if mais_open { "▾" } else { "▸" }),
                ),
        );
        if mais_open {
            if modo == AutoMode::Imagem {
                card_mais = card_mais.child(form_row(
                    "Confiança mínima",
                    Some("0,8 é um bom começo. Abaixe se não acha; suba se clica errado."),
                    div()
                        .w(px(90.0))
                        .child(styled_input(&self.confianca_in, pal))
                        .into_any_element(),
                    stack_form,
                    pal,
                ));
            }
            card_mais = card_mais
                .child(form_row(
                    "Janela do jogo",
                    Some("Parte do título. Vazio = a tela inteira."),
                    div()
                        .w_full()
                        .max_w(px(360.0))
                        .child(styled_input(&self.janela_in, pal))
                        .into_any_element(),
                    stack_form,
                    pal,
                ))
                .child(form_row(
                    "Parar após",
                    Some("Número de cliques. 0 = sem limite."),
                    div()
                        .w(px(90.0))
                        .child(styled_input(&self.max_cliques_in, pal))
                        .into_any_element(),
                    stack_form,
                    pal,
                ));
            if layout == LayoutMode::Completo {
                card_mais = card_mais.child(form_row(
                    "Variação dos tempos",
                    None,
                    div()
                        .w(px(90.0))
                        .child(styled_input(&self.variacao_in, pal))
                        .into_any_element(),
                    stack_form,
                    pal,
                ));
                if modo == AutoMode::Imagem {
                    card_mais = card_mais.child(form_row(
                        "Tamanho dos botões",
                        Some("“auto” acha sozinho, ou informe um fator (ex.: 0.8)."),
                        div()
                            .w(px(90.0))
                            .child(styled_input(&self.escala_in, pal))
                            .into_any_element(),
                        stack_form,
                        pal,
                    ));
                }
                card_mais = card_mais.child(form_row(
                    "Parar depois de",
                    None,
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(div().w(px(90.0)).child(styled_input(&self.duracao_in, pal)))
                        .child(div().text_color(pal.mudo).child("s"))
                        .into_any_element(),
                    stack_form,
                    pal,
                ));
            }
        }
        left_col = left_col.child(card_mais);

        let mut partidas_card = card_box(pal).child(section_heading("Partidas", None, pal));
        if rodando {
            let mut kv_rows = Vec::new();
            let mut add_kv = |k: &'static str, v: String| {
                kv_rows.push(
                    div()
                        .flex()
                        .justify_between()
                        .gap(px(12.0))
                        .text_size(px(12.5))
                        .child(div().flex_shrink_0().text_color(pal.mudo).child(k))
                        .child(
                            div()
                                .min_w_0()
                                .text_right()
                                .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                .text_color(pal.texto)
                                .child(v),
                        ),
                );
            };
            add_kv("Tempo ligado", fmt_hms(live_status.segundos));
            add_kv("Partida", format!("#{}", live_status.partida));
            add_kv("Ações", live_status.acoes.to_string());
            add_kv("Último", live_status.ultimo.unwrap_or_else(|| "—".into()));
            if let Some(et) = live_status.etapa {
                add_kv("Etapa", et);
            }
            if let Some(esc) = live_status.escala {
                add_kv(
                    "Tamanho dos botões",
                    format!("{}%", (esc * 100.0).round() as i64),
                );
            }
            if live_status.avisos > 0 {
                add_kv("Avisos", live_status.avisos.to_string());
            }
            partidas_card =
                partidas_card.child(div().flex().flex_col().gap(px(6.0)).children(kv_rows));
        } else {
            partidas_card = partidas_card.child(
                div()
                    .text_size(px(12.5))
                    .text_color(pal.mudo)
                    .child("Quando ligar, o andamento aparece aqui."),
            );
        }

        let mut right_col = if narrow {
            div().w_full().min_w_0()
        } else {
            div().w(px(300.0)).flex_shrink_0()
        }
        .flex()
        .flex_col()
        .gap(px(14.0))
        .child(partidas_card);
        if layout == LayoutMode::Completo {
            let mut visao_card = card_box(pal).child(section_heading("Visão ao vivo", None, pal));
            if rodando && let Some(image) = live_img {
                visao_card = visao_card.child(
                    img(image)
                        .w_full()
                        .max_h(px(220.0))
                        .object_fit(gpui_kit::ObjectFit::Contain)
                        .border_1()
                        .border_color(pal.borda),
                );
            } else {
                visao_card =
                    visao_card.child(div().text_size(px(12.5)).text_color(pal.mudo).child(
                        if rodando {
                            "Esperando a primeira foto…"
                        } else {
                            "Aparece aqui enquanto o Automático estiver ligado."
                        },
                    ));
            }
            right_col = right_col.child(visao_card);
        }

        let action_bar = div()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_end()
            .gap(px(10.0))
            .bg(pal.bg)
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
            div().flex().flex_col().gap(px(16.0))
        } else {
            div().flex().items_start().gap(px(16.0))
        }
        .w_full()
        .min_w_0()
        .child(left_col)
        .child(right_col);

        let mut page = div()
            .w_full()
            .min_w_0()
            .px(page_pad_x(vp_w))
            .py(px(28.0))
            .flex()
            .flex_col()
            .gap(px(14.0))
            .child(top)
            .child(
                div()
                    .text_size(px(13.0))
                    .text_color(pal.mudo)
                    .child("Deixe o jogo aberto e ligue: o programa olha a janela e clica sozinho nos botões que você configurou."),
            )
            .child(grade)
            .child(action_bar);

        if !self.field_error.is_empty() {
            page = page.child(alert_banner(format!("⚠ {}", self.field_error), true, pal));
        }

        if let Some(ref res) = self.preview_result {
            let mut rbox = card_box(pal).child(section_heading("Pré-visualização", None, pal));
            if let Some(ref err) = res.erro {
                rbox = rbox.child(div().text_color(pal.aviso).child(err.clone()));
            } else {
                rbox = rbox.child(
                    div()
                        .text_size(px(12.0))
                        .text_color(pal.mudo)
                        .child(format!("Levou {} ms. Nada foi clicado.", res.ms)),
                );
                if let Some(ref image) = res.img {
                    rbox = rbox.child(
                        img(image.clone())
                            .max_w_full()
                            .max_h(px(260.0))
                            .object_fit(gpui_kit::ObjectFit::Contain)
                            .border_1()
                            .border_color(pal.borda),
                    );
                }
                if res.hits.is_empty() {
                    rbox = rbox.child(
                        div()
                            .text_color(pal.aviso)
                            .child("Nenhum botão foi achado agora."),
                    );
                } else {
                    for h in &res.hits {
                        let score_txt = if (h.score - 1.0).abs() > 0.001 {
                            format!(", confiança {:.2}", h.score)
                        } else {
                            String::new()
                        };
                        rbox = rbox.child(
                            div()
                                .text_size(px(12.5))
                                .text_color(pal.ok)
                                .child(format!("✔ {} — ({}, {}){score_txt}", h.label, h.x, h.y)),
                        );
                    }
                }
            }
            page = page.child(rbox);
        }

        page
    }
}
