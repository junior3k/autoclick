//! Vision calibration tools panel (`FerramentasPanel`) embedded in `ConfigPage` -> `Jogos`.

use crate::state::GlobalAppModel;
use crate::theme::AppPalette;
use crate::ui::widgets::{
    BtnSize, BtnVariant, alert_banner, btn, card_box, deferred_dropdown, section_heading,
    styled_input,
};
use autoclick_application::button_service::get_buttons_overview;
use autoclick_application::tools_service::{
    analyze_and_save_crop, calibrate_saturation, capture_reference_screen,
    save_drag_target_from_point, test_ocr_on_reference, test_vision_on_reference,
};
use autoclick_domain::vision_types::LabeledHit;
use gpui_kit::component::input::InputState;
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::{
    AppContext as _, Context, CursorStyle, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, RenderImage, StatefulInteractiveElement as _, Styled as _,
    StyledImage as _, Window, div, img, px,
};
use std::sync::Arc;

pub struct FerramentasPanel {
    ref_image: Option<Arc<RenderImage>>,
    busy: bool,
    aviso: String,
    button_names: Vec<String>,
    drag_button: String,
    drag_drop_open: bool,
    sat_button: String,
    sat_drop_open: bool,

    crop_result: Option<String>,
    drag_result: Option<String>,
    sat_result: Option<(Option<f64>, Vec<String>)>,
    vision_hits: Vec<LabeledHit>,
    ocr_hits: Vec<LabeledHit>,

    crop_name_in: Entity<InputState>,
    crop_x_in: Entity<InputState>,
    crop_y_in: Entity<InputState>,
    crop_w_in: Entity<InputState>,
    crop_h_in: Entity<InputState>,
    drag_x_in: Entity<InputState>,
    drag_y_in: Entity<InputState>,
    sat_normal_in: Entity<InputState>,
    sat_cinza_in: Entity<InputState>,
    sat_hover_in: Entity<InputState>,
    ocr_words_in: Entity<InputState>,
}

impl FerramentasPanel {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let model = cx.global::<GlobalAppModel>().0.clone();
        cx.observe(&model, |_, _, cx| cx.notify()).detach();
        let mut mk = |cx: &mut Context<Self>, def: &str| {
            let d = def.to_string();
            cx.new(|cx| InputState::new(window, cx).default_value(d))
        };
        let mut panel = Self {
            ref_image: None,
            busy: false,
            aviso: String::new(),
            button_names: Vec::new(),
            drag_button: String::new(),
            drag_drop_open: false,
            sat_button: String::new(),
            sat_drop_open: false,
            crop_result: None,
            drag_result: None,
            sat_result: None,
            vision_hits: Vec::new(),
            ocr_hits: Vec::new(),
            crop_name_in: mk(cx, "novo_botao"),
            crop_x_in: mk(cx, "100"),
            crop_y_in: mk(cx, "100"),
            crop_w_in: mk(cx, "80"),
            crop_h_in: mk(cx, "40"),
            drag_x_in: mk(cx, "300"),
            drag_y_in: mk(cx, "200"),
            sat_normal_in: mk(cx, ""),
            sat_cinza_in: mk(cx, ""),
            sat_hover_in: mk(cx, ""),
            ocr_words_in: cx.new(|cx| InputState::new(window, cx).placeholder("Jogar, Continuar")),
        };
        panel.load_buttons(cx);
        panel
    }

    pub fn load_buttons(&mut self, cx: &mut gpui_kit::App) {
        let model = cx.global::<GlobalAppModel>().0.clone();
        let ctx = model.read(cx).ctx.clone();
        let ov = get_buttons_overview(&ctx);
        self.button_names = ov.botoes.into_iter().map(|b| b.nome).collect();
        if self.drag_button.is_empty()
            && let Some(first) = self.button_names.first()
        {
            self.drag_button = first.clone();
        }
        if self.sat_button.is_empty()
            && let Some(first) = self.button_names.first()
        {
            self.sat_button = first.clone();
        }
    }
}

impl Render for FerramentasPanel {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let model = cx.global::<GlobalAppModel>().0.clone();
        let (pal, parado) = {
            let m = model.read(cx);
            (AppPalette::for_tema(m.tema()), !m.run_status.running)
        };
        let disabled = !parado || self.busy;

        let mut card_cap = card_box(pal)
            .child(section_heading(
                "Captura e referência",
                Some("Captura a tela ou a janela do jogo para recortar botões, testar visão e calibrar o cinza."),
                pal,
            ))
            .child(
                div()
                    .flex()
                    .gap(px(10.0))
                    .child(
                        btn("ferr-cap", "Capturar referência", BtnVariant::Primary, BtnSize::Normal, disabled, pal)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.aviso.clear();
                                let model = cx.global::<GlobalAppModel>().0.clone();
                                let (ctx, janela) = {
                                    let m = model.read(cx);
                                    let j = m.cfg_str("janela", "");
                                    (m.ctx.clone(), (!j.is_empty()).then_some(j))
                                };
                                match capture_reference_screen(&ctx, janela.as_deref()) {
                                    Ok(_) => {
                                        model.update(cx, |m, _| {
                                            m.refresh_preview_image();
                                            m.add_log("Tela de referência capturada.");
                                        });
                                        this.ref_image = model.read(cx).preview_image.as_ref().map(|(_, i)| i.clone());
                                    }
                                    Err(e) => this.aviso = e,
                                }
                                cx.notify();
                            })),
                    )
                    .child(
                        btn("ferr-vis", "Testar visão", BtnVariant::Default, BtnSize::Normal, disabled, pal)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.aviso.clear();
                                let model = cx.global::<GlobalAppModel>().0.clone();
                                let (ctx, conf) = {
                                    let m = model.read(cx);
                                    (m.ctx.clone(), m.cfg_f64("confianca", 0.8))
                                };
                                match test_vision_on_reference(&ctx, conf) {
                                    Ok(hits) => {
                                        let n = hits.len();
                                        this.vision_hits = hits;
                                        model.update(cx, |m, _| {
                                            m.add_log(&format!("Teste de visão: {n} botão(ões) encontrado(s)."));
                                        });
                                    }
                                    Err(e) => this.aviso = e,
                                }
                                cx.notify();
                            })),
                    ),
            );
        if let Some(ref image) = self.ref_image {
            card_cap = card_cap.child(
                img(image.clone())
                    .max_w_full()
                    .max_h(px(220.0))
                    .object_fit(gpui_kit::ObjectFit::Contain)
                    .border_1()
                    .border_color(pal.borda),
            );
        }
        for h in &self.vision_hits {
            card_cap = card_cap.child(div().text_size(px(12.5)).text_color(pal.ok).child(format!(
                "✔ {} em ({}, {}) {}×{} · certeza {:.2}",
                h.label, h.x, h.y, h.w, h.h, h.score
            )));
        }

        let mut card_crop = card_box(pal)
            .child(section_heading(
                "Recortar um botão",
                Some("Salva a imagem do botão na pasta do jogo ativo."),
                pal,
            ))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(10.0))
                    .child(
                        div()
                            .min_w(px(190.0))
                            .text_size(px(12.5))
                            .text_color(pal.suave)
                            .child("Nome do botão"),
                    )
                    .child(
                        div()
                            .w(px(220.0))
                            .child(styled_input(&self.crop_name_in, pal)),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(10.0))
                    .child(div().text_size(px(12.0)).text_color(pal.mudo).child("X"))
                    .child(div().w(px(76.0)).child(styled_input(&self.crop_x_in, pal)))
                    .child(div().text_size(px(12.0)).text_color(pal.mudo).child("Y"))
                    .child(div().w(px(76.0)).child(styled_input(&self.crop_y_in, pal)))
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(pal.mudo)
                            .child("Largura"),
                    )
                    .child(div().w(px(76.0)).child(styled_input(&self.crop_w_in, pal)))
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(pal.mudo)
                            .child("Altura"),
                    )
                    .child(div().w(px(76.0)).child(styled_input(&self.crop_h_in, pal))),
            )
            .child(
                div().flex().child(
                    btn(
                        "ferr-crop-save",
                        "Analisar e salvar recorte",
                        BtnVariant::Primary,
                        BtnSize::Normal,
                        disabled || self.crop_name_in.read(cx).value().trim().is_empty(),
                        pal,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.aviso.clear();
                        let name = this.crop_name_in.read(cx).value().trim().to_string();
                        if name.is_empty() {
                            return;
                        }
                        let p = |e: &Entity<InputState>, def: i64| {
                            e.read(cx).value().trim().parse::<i64>().unwrap_or(def)
                        };
                        let rect = (
                            p(&this.crop_x_in, 100),
                            p(&this.crop_y_in, 100),
                            p(&this.crop_w_in, 80),
                            p(&this.crop_h_in, 40),
                        );
                        let model = cx.global::<GlobalAppModel>().0.clone();
                        let ctx = model.read(cx).ctx.clone();
                        match analyze_and_save_crop(&ctx, rect, Some(&name)) {
                            Ok(r) => {
                                let saved = r.saved_path.unwrap_or_else(|| name.clone());
                                this.crop_result = Some(format!(
                                    "Salvo em {saved} ({}× na tela, certeza {:.2}).",
                                    r.occurrences, r.confidence
                                ));
                                this.load_buttons(cx);
                            }
                            Err(e) => this.aviso = e,
                        }
                        cx.notify();
                    })),
                ),
            );
        if let Some(ref res) = self.crop_result {
            card_crop = card_crop.child(
                div()
                    .text_size(px(12.5))
                    .text_color(pal.ok)
                    .child(res.clone()),
            );
        }

        let mut drag_select = div().relative().w(px(220.0)).child(
            div()
                .id("ferr-drag-sel")
                .bg(pal.campo)
                .border_1()
                .border_color(pal.borda)
                .px(px(10.0))
                .py(px(6.0))
                .flex()
                .items_center()
                .justify_between()
                .text_size(px(12.5))
                .text_color(pal.texto)
                .cursor(CursorStyle::PointingHand)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.drag_drop_open = !this.drag_drop_open;
                    this.sat_drop_open = false;
                    cx.notify();
                }))
                .child(if self.drag_button.is_empty() {
                    "Escolha…".into()
                } else {
                    self.drag_button.clone()
                })
                .child(div().text_size(px(10.0)).text_color(pal.mudo).child("▾")),
        );
        if self.drag_drop_open {
            let mut pop = div()
                .w(px(220.0))
                .max_h(px(220.0))
                .overflow_y_scrollbar()
                .bg(pal.cartao)
                .border_1()
                .border_color(pal.borda)
                .flex()
                .flex_col();
            for (i, b) in self.button_names.iter().enumerate() {
                let bc = b.clone();
                pop = pop.child(
                    div()
                        .id(("ferr-drag-opt", i))
                        .px(px(10.0))
                        .py(px(6.0))
                        .text_size(px(12.5))
                        .text_color(pal.texto)
                        .cursor(CursorStyle::PointingHand)
                        .hover(move |s| s.bg(pal.botao))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.drag_button = bc.clone();
                            this.drag_drop_open = false;
                            cx.notify();
                        }))
                        .child(b.clone()),
                );
            }
            drag_select = drag_select.child(
                div()
                    .absolute()
                    .top_full()
                    .left_0()
                    .mt(px(4.0))
                    .child(deferred_dropdown(false, pop.into_any_element())),
            );
        }

        let mut card_drag = card_box(pal)
            .child(section_heading(
                "Definir o destino de um arrasto",
                None,
                pal,
            ))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(10.0))
                    .child(
                        div()
                            .min_w(px(190.0))
                            .text_size(px(12.5))
                            .text_color(pal.suave)
                            .child("Botão que arrasta"),
                    )
                    .child(drag_select),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(10.0))
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(pal.mudo)
                            .child("Destino X"),
                    )
                    .child(div().w(px(80.0)).child(styled_input(&self.drag_x_in, pal)))
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(pal.mudo)
                            .child("Destino Y"),
                    )
                    .child(div().w(px(80.0)).child(styled_input(&self.drag_y_in, pal))),
            )
            .child(
                div().flex().child(
                    btn(
                        "ferr-drag-save",
                        "Gravar destino",
                        BtnVariant::Primary,
                        BtnSize::Normal,
                        disabled || self.drag_button.is_empty(),
                        pal,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.aviso.clear();
                        let dx = this
                            .drag_x_in
                            .read(cx)
                            .value()
                            .trim()
                            .parse::<i64>()
                            .unwrap_or(300);
                        let dy = this
                            .drag_y_in
                            .read(cx)
                            .value()
                            .trim()
                            .parse::<i64>()
                            .unwrap_or(200);
                        let model = cx.global::<GlobalAppModel>().0.clone();
                        let ctx = model.read(cx).ctx.clone();
                        match save_drag_target_from_point(&ctx, &this.drag_button, (dx, dy), (0, 0))
                        {
                            Ok(v) => this.drag_result = Some(format!("Destino gravado: {v}")),
                            Err(e) => this.aviso = e,
                        }
                        cx.notify();
                    })),
                ),
            );
        if let Some(ref res) = self.drag_result {
            card_drag = card_drag.child(
                div()
                    .text_size(px(12.5))
                    .text_color(pal.ok)
                    .child(res.clone()),
            );
        }

        let mut sat_select = div().relative().w(px(220.0)).child(
            div()
                .id("ferr-sat-sel")
                .bg(pal.campo)
                .border_1()
                .border_color(pal.borda)
                .px(px(10.0))
                .py(px(6.0))
                .flex()
                .items_center()
                .justify_between()
                .text_size(px(12.5))
                .text_color(pal.texto)
                .cursor(CursorStyle::PointingHand)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.sat_drop_open = !this.sat_drop_open;
                    this.drag_drop_open = false;
                    cx.notify();
                }))
                .child(if self.sat_button.is_empty() {
                    "Opcional…".into()
                } else {
                    self.sat_button.clone()
                })
                .child(div().text_size(px(10.0)).text_color(pal.mudo).child("▾")),
        );
        if self.sat_drop_open {
            let mut pop = div()
                .w(px(220.0))
                .max_h(px(220.0))
                .overflow_y_scrollbar()
                .bg(pal.cartao)
                .border_1()
                .border_color(pal.borda)
                .flex()
                .flex_col();
            for (i, b) in self.button_names.iter().enumerate() {
                let bc = b.clone();
                pop = pop.child(
                    div()
                        .id(("ferr-sat-opt", i))
                        .px(px(10.0))
                        .py(px(6.0))
                        .text_size(px(12.5))
                        .text_color(pal.texto)
                        .cursor(CursorStyle::PointingHand)
                        .hover(move |s| s.bg(pal.botao))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.sat_button = bc.clone();
                            this.sat_drop_open = false;
                            cx.notify();
                        }))
                        .child(b.clone()),
                );
            }
            sat_select = sat_select.child(
                div()
                    .absolute()
                    .top_full()
                    .left_0()
                    .mt(px(4.0))
                    .child(deferred_dropdown(false, pop.into_any_element())),
            );
        }

        let mut card_sat = card_box(pal)
            .child(section_heading(
                "Calibrar o cinza",
                Some("Calcula o limite de queda de saturação entre o botão normal e desabilitado."),
                pal,
            ))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(10.0))
                    .child(
                        div()
                            .min_w(px(190.0))
                            .text_size(px(12.5))
                            .text_color(pal.suave)
                            .child("Botão"),
                    )
                    .child(sat_select),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(10.0))
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(pal.mudo)
                            .child("Normal"),
                    )
                    .child(
                        div()
                            .w(px(80.0))
                            .child(styled_input(&self.sat_normal_in, pal)),
                    )
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(pal.mudo)
                            .child("Cinza"),
                    )
                    .child(
                        div()
                            .w(px(80.0))
                            .child(styled_input(&self.sat_cinza_in, pal)),
                    )
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(pal.mudo)
                            .child("Hover"),
                    )
                    .child(
                        div()
                            .w(px(80.0))
                            .child(styled_input(&self.sat_hover_in, pal)),
                    ),
            )
            .child(
                div().flex().child(
                    btn(
                        "ferr-sat-calc",
                        "Calcular queda de saturação",
                        BtnVariant::Primary,
                        BtnSize::Normal,
                        disabled,
                        pal,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.aviso.clear();
                        let pf = |e: &Entity<InputState>| -> Option<f64> {
                            let s = e.read(cx).value().trim().replace(',', ".");
                            (!s.is_empty()).then(|| s.parse::<f64>().ok()).flatten()
                        };
                        let (Some(n), Some(g)) = (pf(&this.sat_normal_in), pf(&this.sat_cinza_in))
                        else {
                            this.aviso = "Informe os valores de Normal e Cinza.".into();
                            cx.notify();
                            return;
                        };
                        let h = pf(&this.sat_hover_in);
                        let model = cx.global::<GlobalAppModel>().0.clone();
                        let ctx = model.read(cx).ctx.clone();
                        let save_arg = (!this.sat_button.is_empty())
                            .then_some((&*ctx, this.sat_button.as_str()));
                        match calibrate_saturation(n, g, h, save_arg) {
                            Ok(res) => this.sat_result = Some(res),
                            Err(e) => this.aviso = e,
                        }
                        cx.notify();
                    })),
                ),
            );
        if let Some((limit, ref warns)) = self.sat_result {
            if let Some(l) = limit {
                card_sat = card_sat.child(
                    div()
                        .text_size(px(12.5))
                        .text_color(pal.ok)
                        .child(format!("Recomendado: queda_saturacao = {l:.2}")),
                );
            }
            for w in warns {
                card_sat = card_sat.child(
                    div()
                        .text_size(px(12.0))
                        .text_color(pal.aviso)
                        .child(format!("⚠ {w}")),
                );
            }
        }

        let mut card_ocr = card_box(pal)
            .child(section_heading("Testar texto (OCR)", None, pal))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(10.0))
                    .child(
                        div()
                            .min_w(px(190.0))
                            .text_size(px(12.5))
                            .text_color(pal.suave)
                            .child("Palavras (separadas por vírgula)"),
                    )
                    .child(
                        div()
                            .w_full()
                            .max_w(px(260.0))
                            .child(styled_input(&self.ocr_words_in, pal)),
                    ),
            )
            .child(
                div().flex().child(
                    btn(
                        "ferr-ocr-btn",
                        "Testar OCR",
                        BtnVariant::Primary,
                        BtnSize::Normal,
                        disabled,
                        pal,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.aviso.clear();
                        let words = this.ocr_words_in.read(cx).value().to_string();
                        let model = cx.global::<GlobalAppModel>().0.clone();
                        let ctx = model.read(cx).ctx.clone();
                        match test_ocr_on_reference(&ctx, &words) {
                            Ok(hits) => this.ocr_hits = hits,
                            Err(e) => this.aviso = e,
                        }
                        cx.notify();
                    })),
                ),
            );
        for h in &self.ocr_hits {
            card_ocr = card_ocr.child(
                div()
                    .text_size(px(12.5))
                    .text_color(pal.ok)
                    .child(format!("✔ \"{}\" em ({}, {})", h.label, h.x, h.y)),
            );
        }

        let mut col = div()
            .flex()
            .flex_col()
            .gap(px(14.0))
            .child(card_cap)
            .child(card_crop)
            .child(card_drag)
            .child(card_sat)
            .child(card_ocr);

        if !self.aviso.is_empty() {
            col = col.child(alert_banner(format!("⚠ {}", self.aviso), false, pal));
        }
        col
    }
}
