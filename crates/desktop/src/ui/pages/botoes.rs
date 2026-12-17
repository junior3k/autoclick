//! Buttons page (`BotoesPage`) with thumbnail list, full inline rule editor, and 4 tool modals.

use crate::dialogs::open_buttons_folder;
use crate::state::GlobalAppModel;
use crate::theme::AppPalette;
use crate::ui::widgets::{
    BtnSize, BtnVariant, alert_banner, btn, card_box, deferred_dropdown, form_row, is_form_stacked,
    modal_overlay, page_pad_x, section_heading, segmented_buttons, styled_input, thumbnail_box,
    toggle_switch,
};
use autoclick_application::button_service::{
    ButtonsOverview, delete_button_rule, get_button_fields, get_buttons_overview,
    save_button_fields, save_stages, undo_buttons_edit,
};
use autoclick_application::tools_service::{
    analyze_and_save_crop, capture_reference_screen, test_ocr_on_reference,
    test_vision_on_reference,
};
use autoclick_domain::rules::FormFields;
use autoclick_domain::vision_types::LabeledHit;
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    App, AppContext as _, Context, CursorStyle, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, RenderImage, StatefulInteractiveElement as _, Styled as _,
    StyledImage as _, Subscription, Window, div, img, px,
};
use std::collections::BTreeMap;
use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ModalKind {
    Mapa,
    Recortar,
    Ocr,
    Etapas,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AcaoOpt {
    Clicar,
    Arrastar,
    Inicio,
    Ancora,
    Marcador,
    Erro,
}

impl AcaoOpt {
    fn from_str(s: &str) -> Self {
        match s {
            "arrastar" => Self::Arrastar,
            "inicio" => Self::Inicio,
            "ancora" => Self::Ancora,
            "marcador" => Self::Marcador,
            "erro" => Self::Erro,
            _ => Self::Clicar,
        }
    }

    fn as_str(self) -> &'static str {
        match self {
            Self::Clicar => "clicar",
            Self::Arrastar => "arrastar",
            Self::Inicio => "inicio",
            Self::Ancora => "ancora",
            Self::Marcador => "marcador",
            Self::Erro => "erro",
        }
    }

    fn desc(self) -> &'static str {
        match self {
            Self::Clicar => "Clica no botão quando ele aparece.",
            Self::Arrastar => "Segura o botão e solta no destino (ex.: colocar uma torre).",
            Self::Inicio => "Marca o começo de uma partida: zera os contadores. Nunca é clicado.",
            Self::Ancora => "Imagem de referência do mapa (acompanha a câmera). Nunca é clicada.",
            Self::Marcador => {
                "Só serve para as condições “só se à vista”, “ignorar se” e “etapa”. Nunca é clicado."
            }
            Self::Erro => "Tela de erro ou desconexão: avisa, para o programa ou tenta reconectar.",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AutoDetectOpt {
    Padrao,
    Sim,
    Nao,
}

impl AutoDetectOpt {
    fn from_str(s: &str) -> Self {
        match s {
            "sim" => Self::Sim,
            "não" | "nao" => Self::Nao,
            _ => Self::Padrao,
        }
    }

    fn as_str(self) -> &'static str {
        match self {
            Self::Padrao => "padrão",
            Self::Sim => "sim",
            Self::Nao => "não",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DestTipoOpt {
    Janela,
    Fixo,
    Ancora,
}

impl DestTipoOpt {
    fn from_str(s: &str) -> Self {
        match s {
            "fixo" => Self::Fixo,
            "ancora" => Self::Ancora,
            _ => Self::Janela,
        }
    }

    fn as_str(self) -> &'static str {
        match self {
            Self::Janela => "janela",
            Self::Fixo => "fixo",
            Self::Ancora => "ancora",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AoVerOpt {
    Avisar,
    Parar,
    Reconectar,
}

impl AoVerOpt {
    fn from_str(s: &str) -> Self {
        match s {
            "parar" => Self::Parar,
            "reconectar" => Self::Reconectar,
            _ => Self::Avisar,
        }
    }

    fn as_str(self) -> &'static str {
        match self {
            Self::Avisar => "avisar",
            Self::Parar => "parar",
            Self::Reconectar => "reconectar",
        }
    }
}

pub struct BotoesPage {
    overview: ButtonsOverview,
    more_menu_open: bool,
    editing_name: Option<String>,
    fields: FormFields,
    edit_error: String,
    validation_notes: Vec<String>,
    last_game_seq: u64,

    modal_kind: Option<ModalKind>,
    ref_image: Option<Arc<RenderImage>>,
    hits: Vec<LabeledHit>,
    crop_name: String,
    stages_draft: Vec<BTreeMap<String, String>>,
    stage_inputs: Vec<(Entity<InputState>, Entity<InputState>)>,

    // Editor inputs
    vezes_in: Entity<InputState>,
    intervalo_in: Entity<InputState>,
    off_x_in: Entity<InputState>,
    off_y_in: Entity<InputState>,
    grupo_in: Entity<InputState>,
    dest_x_in: Entity<InputState>,
    dest_y_in: Entity<InputState>,
    dest_ancora_in: Entity<InputState>,
    dest_dx_in: Entity<InputState>,
    dest_dy_in: Entity<InputState>,
    dest_fx_in: Entity<InputState>,
    dest_fy_in: Entity<InputState>,
    queda_in: Entity<InputState>,
    reconectar_in: Entity<InputState>,
    requer_in: Entity<InputState>,
    ignorar_in: Entity<InputState>,
    etapa_in: Entity<InputState>,

    // Modal inputs
    crop_x_in: Entity<InputState>,
    crop_y_in: Entity<InputState>,
    crop_w_in: Entity<InputState>,
    crop_h_in: Entity<InputState>,
    ocr_words_in: Entity<InputState>,
    _subs: Vec<Subscription>,
}

impl BotoesPage {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let model = cx.global::<GlobalAppModel>().0.clone();
        cx.observe(&model, |_, _, cx| cx.notify()).detach();
        let mut mk = |cx: &mut Context<Self>, def: &str| {
            let d = def.to_string();
            cx.new(|cx| InputState::new(window, cx).default_value(d))
        };
        let vezes_in = mk(cx, "0");
        let intervalo_in = mk(cx, "");
        let off_x_in = mk(cx, "0");
        let off_y_in = mk(cx, "0");
        let grupo_in = mk(cx, "");
        let dest_x_in = mk(cx, "");
        let dest_y_in = mk(cx, "");
        let dest_ancora_in = mk(cx, "");
        let dest_dx_in = mk(cx, "0");
        let dest_dy_in = mk(cx, "0");
        let dest_fx_in = mk(cx, "0.5");
        let dest_fy_in = mk(cx, "0.5");
        let queda_in = mk(cx, "0.5");
        let reconectar_in = mk(cx, "");
        let requer_in = mk(cx, "");
        let ignorar_in = mk(cx, "");
        let etapa_in = mk(cx, "");

        let crop_x_in = mk(cx, "100");
        let crop_y_in = mk(cx, "100");
        let crop_w_in = mk(cx, "80");
        let crop_h_in = mk(cx, "40");
        let ocr_words_in =
            cx.new(|cx| InputState::new(window, cx).placeholder("Palavras separadas por vírgula…"));

        let mut subs = Vec::new();
        let mut bind_field = |subs: &mut Vec<Subscription>,
                              ent: &Entity<InputState>,
                              key: &'static str| {
            subs.push(
                cx.subscribe_in(ent, window, move |this, inp, ev: &InputEvent, _, cx| {
                    if matches!(ev, InputEvent::Change) {
                        let v = inp.read(cx).value().to_string();
                        this.fields.insert(key.to_string(), v);
                    }
                }),
            );
        };

        bind_field(&mut subs, &vezes_in, "vezes");
        bind_field(&mut subs, &intervalo_in, "intervalo");
        bind_field(&mut subs, &off_x_in, "off_x");
        bind_field(&mut subs, &off_y_in, "off_y");
        bind_field(&mut subs, &grupo_in, "grupo");
        bind_field(&mut subs, &dest_x_in, "dest_x");
        bind_field(&mut subs, &dest_y_in, "dest_y");
        bind_field(&mut subs, &dest_ancora_in, "dest_ancora");
        bind_field(&mut subs, &dest_dx_in, "dest_dx");
        bind_field(&mut subs, &dest_dy_in, "dest_dy");
        bind_field(&mut subs, &dest_fx_in, "dest_fx");
        bind_field(&mut subs, &dest_fy_in, "dest_fy");
        bind_field(&mut subs, &queda_in, "queda");
        bind_field(&mut subs, &reconectar_in, "reconectar_com");
        bind_field(&mut subs, &requer_in, "requer");
        bind_field(&mut subs, &ignorar_in, "ignorar_se");
        bind_field(&mut subs, &etapa_in, "etapa");

        let model = cx.global::<GlobalAppModel>().0.clone();
        let ctx = model.read(cx).ctx.clone();
        let overview = get_buttons_overview(&ctx);

        Self {
            overview,
            more_menu_open: false,
            editing_name: None,
            fields: BTreeMap::new(),
            edit_error: String::new(),
            validation_notes: Vec::new(),
            last_game_seq: u64::MAX,
            modal_kind: None,
            ref_image: None,
            hits: Vec::new(),
            crop_name: String::new(),
            stages_draft: Vec::new(),
            stage_inputs: Vec::new(),
            vezes_in,
            intervalo_in,
            off_x_in,
            off_y_in,
            grupo_in,
            dest_x_in,
            dest_y_in,
            dest_ancora_in,
            dest_dx_in,
            dest_dy_in,
            dest_fx_in,
            dest_fy_in,
            queda_in,
            reconectar_in,
            requer_in,
            ignorar_in,
            etapa_in,
            crop_x_in,
            crop_y_in,
            crop_w_in,
            crop_h_in,
            ocr_words_in,
            _subs: subs,
        }
    }

    fn refresh(&mut self, cx: &mut App) {
        let model = cx.global::<GlobalAppModel>().0.clone();
        let ctx = model.read(cx).ctx.clone();
        self.overview = get_buttons_overview(&ctx);
        model.update(cx, |m, _| m.clear_thumb_cache());
    }

    fn open_editor(&mut self, name: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.edit_error.clear();
        let model = cx.global::<GlobalAppModel>().0.clone();
        let ctx = model.read(cx).ctx.clone();
        let mut fields = get_button_fields(&ctx, name);
        fields
            .entry("acao".into())
            .or_insert_with(|| "clicar".into());
        self.fields = fields.clone();
        self.editing_name = Some(name.to_string());

        let get = |k: &str, d: &str| fields.get(k).cloned().unwrap_or_else(|| d.into());
        let mut set = |ent: &Entity<InputState>, v: String, cx: &mut Context<Self>| {
            ent.update(cx, |i, cx| i.set_value(v, window, cx));
        };
        set(&self.vezes_in, get("vezes", "0"), cx);
        set(&self.intervalo_in, get("intervalo", ""), cx);
        set(&self.off_x_in, get("off_x", "0"), cx);
        set(&self.off_y_in, get("off_y", "0"), cx);
        set(&self.grupo_in, get("grupo", ""), cx);
        set(&self.dest_x_in, get("dest_x", ""), cx);
        set(&self.dest_y_in, get("dest_y", ""), cx);
        set(&self.dest_ancora_in, get("dest_ancora", ""), cx);
        set(&self.dest_dx_in, get("dest_dx", "0"), cx);
        set(&self.dest_dy_in, get("dest_dy", "0"), cx);
        set(&self.dest_fx_in, get("dest_fx", "0.5"), cx);
        set(&self.dest_fy_in, get("dest_fy", "0.5"), cx);
        set(&self.queda_in, get("queda", "0.5"), cx);
        set(&self.reconectar_in, get("reconectar_com", ""), cx);
        set(&self.requer_in, get("requer", ""), cx);
        set(&self.ignorar_in, get("ignorar_se", ""), cx);
        set(&self.etapa_in, get("etapa", ""), cx);
        cx.notify();
    }

    fn open_vision_test(&mut self, cx: &mut Context<Self>) {
        self.more_menu_open = false;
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
        match capture_reference_screen(&ctx, janela.as_deref())
            .and_then(|_| test_vision_on_reference(&ctx, conf))
        {
            Ok(hits) => {
                model.update(cx, |m, _| m.refresh_preview_image());
                self.ref_image = model
                    .read(cx)
                    .preview_image
                    .as_ref()
                    .map(|(_, i)| i.clone());
                self.hits = hits;
                self.modal_kind = Some(ModalKind::Mapa);
            }
            Err(e) => model.update(cx, |m, _| m.add_log(&e)),
        }
        cx.notify();
    }

    fn open_crop_modal(&mut self, cx: &mut Context<Self>) {
        let model = cx.global::<GlobalAppModel>().0.clone();
        let page_ent = cx.entity().clone();
        model.update(cx, |m, cx| {
            m.ask_prompt(
                "Novo botão",
                "Nome da imagem do botão (ex.: maximo). Ela será salva na pasta do jogo.",
                "",
                "maximo",
                "Continuar",
                move |nome, cx| {
                    let Some(nome) = nome else {
                        return;
                    };
                    let model = cx.global::<GlobalAppModel>().0.clone();
                    let (ctx, janela) = {
                        let m = model.read(cx);
                        let j = m.cfg_str("janela", "");
                        (m.ctx.clone(), (!j.is_empty()).then_some(j))
                    };
                    match capture_reference_screen(&ctx, janela.as_deref()) {
                        Ok(_) => {
                            model.update(cx, |m, _| m.refresh_preview_image());
                            let img = model
                                .read(cx)
                                .preview_image
                                .as_ref()
                                .map(|(_, i)| i.clone());
                            page_ent.update(cx, |p, cx| {
                                p.ref_image = img;
                                p.crop_name = nome;
                                p.modal_kind = Some(ModalKind::Recortar);
                                cx.notify();
                            });
                        }
                        Err(e) => model.update(cx, |m, cx| {
                            m.add_log(&e);
                            cx.notify();
                        }),
                    }
                },
            );
            cx.notify();
        });
    }

    fn open_stages_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.more_menu_open = false;
        self.stages_draft = self.overview.etapas.clone();
        self.rebuild_stage_inputs(window, cx);
        self.modal_kind = Some(ModalKind::Etapas);
        cx.notify();
    }

    fn rebuild_stage_inputs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.stage_inputs = self
            .stages_draft
            .iter()
            .map(|st| {
                let e = st
                    .get("etapa")
                    .or_else(|| st.get("nome"))
                    .cloned()
                    .unwrap_or_default();
                let q = st
                    .get("quando")
                    .or_else(|| st.get("marcador"))
                    .cloned()
                    .unwrap_or_default();
                let e_in = cx.new(|cx| InputState::new(window, cx).default_value(e));
                let q_in = cx.new(|cx| InputState::new(window, cx).default_value(q));
                (e_in, q_in)
            })
            .collect();
    }
}

impl Render for BotoesPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let vp = window.viewport_size();
        let vp_w = vp.width;
        let stack_form = is_form_stacked(vp_w);
        let model = cx.global::<GlobalAppModel>().0.clone();
        let (pal, parado, game_seq) = {
            let m = model.read(cx);
            (
                AppPalette::for_tema(m.tema()),
                !m.run_status.running,
                m.game_changed_seq,
            )
        };

        if game_seq != self.last_game_seq {
            self.last_game_seq = game_seq;
            self.editing_name = None;
            self.refresh(cx);
        }

        let mut mais_wrap = div().relative().child(
            btn(
                "bot-mais-btn",
                "Mais ▾",
                BtnVariant::Default,
                BtnSize::Normal,
                false,
                pal,
            )
            .on_click(cx.listener(|this, _, _, cx| {
                cx.stop_propagation();
                this.more_menu_open = !this.more_menu_open;
                cx.notify();
            })),
        );
        if self.more_menu_open {
            let can_undo = self.overview.pode_desfazer;
            let menu = div()
                .w(px(210.0))
                .bg(pal.cartao)
                .border_1()
                .border_color(pal.borda)
                .flex()
                .flex_col()
                .child(
                    div()
                        .id("bot-m-val")
                        .px(px(12.0))
                        .py(px(8.0))
                        .text_size(px(12.5))
                        .text_color(pal.texto)
                        .cursor(CursorStyle::PointingHand)
                        .hover(move |s| s.bg(pal.botao))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.more_menu_open = false;
                            this.refresh(cx);
                            cx.notify();
                        }))
                        .child("Validar"),
                )
                .child(
                    div()
                        .id("bot-m-vis")
                        .px(px(12.0))
                        .py(px(8.0))
                        .text_size(px(12.5))
                        .text_color(pal.texto)
                        .cursor(CursorStyle::PointingHand)
                        .hover(move |s| s.bg(pal.botao))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.open_vision_test(cx);
                        }))
                        .child("Testar visão…"),
                )
                .child(
                    div()
                        .id("bot-m-ocr")
                        .px(px(12.0))
                        .py(px(8.0))
                        .text_size(px(12.5))
                        .text_color(pal.texto)
                        .cursor(CursorStyle::PointingHand)
                        .hover(move |s| s.bg(pal.botao))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.more_menu_open = false;
                            this.hits.clear();
                            this.modal_kind = Some(ModalKind::Ocr);
                            cx.notify();
                        }))
                        .child("Testar texto (OCR)…"),
                )
                .child(
                    div()
                        .id("bot-m-etapas")
                        .px(px(12.0))
                        .py(px(8.0))
                        .text_size(px(12.5))
                        .text_color(pal.texto)
                        .cursor(CursorStyle::PointingHand)
                        .hover(move |s| s.bg(pal.botao))
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.open_stages_modal(window, cx);
                        }))
                        .child("Etapas do jogo…"),
                )
                .child(
                    div()
                        .id("bot-m-folder")
                        .px(px(12.0))
                        .py(px(8.0))
                        .text_size(px(12.5))
                        .text_color(pal.texto)
                        .cursor(CursorStyle::PointingHand)
                        .hover(move |s| s.bg(pal.botao))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.more_menu_open = false;
                            let model = cx.global::<GlobalAppModel>().0.clone();
                            let ctx = model.read(cx).ctx.clone();
                            if let Err(e) = open_buttons_folder(&ctx) {
                                model.update(cx, |m, _| m.add_log(&e));
                            }
                            cx.notify();
                        }))
                        .child("Abrir pasta das imagens"),
                )
                .child(
                    div()
                        .id("bot-m-undo")
                        .px(px(12.0))
                        .py(px(8.0))
                        .text_size(px(12.5))
                        .text_color(if can_undo { pal.texto } else { pal.mudo })
                        .when(can_undo, |d| {
                            d.cursor(CursorStyle::PointingHand)
                                .hover(move |s| s.bg(pal.botao))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.more_menu_open = false;
                                    let model = cx.global::<GlobalAppModel>().0.clone();
                                    let ctx = model.read(cx).ctx.clone();
                                    match undo_buttons_edit(&ctx) {
                                        Ok(true) => {
                                            this.refresh(cx);
                                            model.update(cx, |m, _| {
                                                m.add_log("Última alteração em Botões desfeita.");
                                            });
                                        }
                                        Ok(false) => {}
                                        Err(e) => model.update(cx, |m, _| m.add_log(&e)),
                                    }
                                    cx.notify();
                                }))
                        })
                        .child("Desfazer"),
                );
            mais_wrap = mais_wrap.child(
                div()
                    .absolute()
                    .top_full()
                    .right_0()
                    .mt(px(4.0))
                    .child(deferred_dropdown(true, menu.into_any_element())),
            );
        }

        let header = div()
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
                    .child("Botões"),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        btn(
                            "bot-mapa",
                            "Mapa",
                            BtnVariant::Default,
                            BtnSize::Normal,
                            !parado,
                            pal,
                        )
                        .on_click(cx.listener(|this, _, _, cx| this.open_vision_test(cx))),
                    )
                    .child(
                        btn(
                            "bot-crop",
                            "Recortar novo botão",
                            BtnVariant::Primary,
                            BtnSize::Normal,
                            !parado,
                            pal,
                        )
                        .on_click(cx.listener(|this, _, _, cx| this.open_crop_modal(cx))),
                    )
                    .child(div().w(px(1.0)).h(px(22.0)).bg(pal.borda).mx(px(2.0)))
                    .child(mais_wrap),
            );

        let mut content = div()
            .w_full()
            .min_w_0()
            .px(page_pad_x(vp_w))
            .py(px(28.0))
            .flex()
            .flex_col()
            .gap(px(14.0))
            .child(header);

        if self.editing_name.is_none() {
            let n = self.overview.botoes.len();
            content = content.child(
                div()
                    .text_size(px(12.5))
                    .text_color(pal.mudo)
                    .child(format!(
                        "Jogo: {} · {n} {}",
                        self.overview.jogo,
                        if n == 1 { "botão" } else { "botões" }
                    )),
            );
        }

        for (nome, msg) in &self.overview.problemas {
            content = content.child(alert_banner(format!("{nome}: {msg}"), false, pal));
        }
        for note in &self.validation_notes {
            content = content.child(alert_banner(note.clone(), false, pal));
        }

        if let Some(editing) = self.editing_name.clone() {
            let slug = self.overview.jogo.clone();
            let thumb = model.update(cx, |m, _| m.button_thumb(&slug, &editing));
            let resumo = self
                .overview
                .botoes
                .iter()
                .find(|b| b.nome == editing)
                .map_or_else(String::new, |b| b.resumo.clone());

            let acao_cur =
                AcaoOpt::from_str(self.fields.get("acao").map_or("clicar", String::as_str));
            let auto_cur = AutoDetectOpt::from_str(
                self.fields
                    .get("auto_detect")
                    .map_or("padrão", String::as_str),
            );
            let dest_cur = DestTipoOpt::from_str(
                self.fields
                    .get("dest_tipo")
                    .map_or("janela", String::as_str),
            );
            let ao_ver_cur =
                AoVerOpt::from_str(self.fields.get("ao_ver").map_or("avisar", String::as_str));
            let reiniciar_on = self.fields.get("reiniciar_loop").map(String::as_str) == Some("1");
            let escolha_cur = self
                .fields
                .get("escolha")
                .map_or("", String::as_str)
                .to_string();

            let ent_a = cx.entity().clone();
            let seg_acao = segmented_buttons(
                "bot-ed-acao",
                &[
                    (AcaoOpt::Clicar, "clicar"),
                    (AcaoOpt::Arrastar, "arrastar"),
                    (AcaoOpt::Inicio, "início"),
                    (AcaoOpt::Ancora, "âncora"),
                    (AcaoOpt::Marcador, "marcador"),
                    (AcaoOpt::Erro, "erro"),
                ],
                &acao_cur,
                false,
                pal,
                move |v, _, cx| {
                    ent_a.update(cx, |this, cx| {
                        this.fields.insert("acao".into(), v.as_str().into());
                        cx.notify();
                    });
                },
            );

            let ent_ad = cx.entity().clone();
            let seg_auto = segmented_buttons(
                "bot-ed-ad",
                &[
                    (AutoDetectOpt::Padrao, "padrão"),
                    (AutoDetectOpt::Sim, "sim"),
                    (AutoDetectOpt::Nao, "não"),
                ],
                &auto_cur,
                false,
                pal,
                move |v, _, cx| {
                    ent_ad.update(cx, |this, cx| {
                        this.fields.insert("auto_detect".into(), v.as_str().into());
                        cx.notify();
                    });
                },
            );

            let ent_re = cx.entity().clone();
            let sw_reiniciar =
                toggle_switch("bot-ed-re", reiniciar_on, false, pal, move |next, _, cx| {
                    ent_re.update(cx, |this, cx| {
                        this.fields
                            .insert("reiniciar_loop".into(), if next { "1" } else { "0" }.into());
                        cx.notify();
                    });
                });

            let escolha_val: &'static str = match escolha_cur.as_str() {
                "primeiro" => "primeiro",
                "ultimo" => "ultimo",
                "aleatorio" => "aleatorio",
                _ => "",
            };
            let ent_esc = cx.entity().clone();
            let seg_escolha = segmented_buttons(
                "bot-ed-esc",
                &[
                    ("", "—"),
                    ("primeiro", "primeiro"),
                    ("ultimo", "último"),
                    ("aleatorio", "aleatório"),
                ],
                &escolha_val,
                false,
                pal,
                move |v: &str, _, cx| {
                    let s = v.to_string();
                    ent_esc.update(cx, |this, cx| {
                        this.fields.insert("escolha".into(), s);
                        cx.notify();
                    });
                },
            );

            let mut editor_col = div()
                .flex()
                .flex_col()
                .gap(px(14.0))
                .child(
                    div().flex().child(
                        btn(
                            "bot-ed-back",
                            "← Voltar",
                            BtnVariant::Default,
                            BtnSize::Normal,
                            false,
                            pal,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.editing_name = None;
                            cx.notify();
                        })),
                    ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(16.0))
                        .child(thumbnail_box(thumb, true, pal))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .gap(px(4.0))
                                .child(
                                    div()
                                        .text_size(px(17.0))
                                        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                        .text_color(pal.texto)
                                        .child(editing.clone()),
                                )
                                .child(
                                    div().text_size(px(12.5)).text_color(pal.mudo).child(resumo),
                                ),
                        ),
                )
                .child(
                    card_box(pal)
                        .child(section_heading("Ação do botão", None, pal))
                        .child(form_row(
                            "Ação",
                            Some(acao_cur.desc()),
                            seg_acao.into_any_element(),
                            stack_form,
                            pal,
                        )),
                )
                .child(
                    card_box(pal)
                        .child(section_heading("Quando e quanto", None, pal))
                        .child(form_row(
                            "Clicar sozinho",
                            Some("“sim” = clica assim que aparece, até durante a reprodução."),
                            seg_auto.into_any_element(),
                            stack_form,
                            pal,
                        ))
                        .child(form_row(
                            "Vezes por partida",
                            Some("0 = quantas vezes aparecer."),
                            div()
                                .w(px(90.0))
                                .child(styled_input(&self.vezes_in, pal))
                                .into_any_element(),
                            stack_form,
                            pal,
                        ))
                        .child(form_row(
                            "Intervalo mínimo",
                            None,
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
                            "Deslocar o clique",
                            Some("Mexe o ponto do clique em relação ao centro do botão (px)."),
                            div()
                                .flex()
                                .flex_wrap()
                                .items_center()
                                .gap(px(8.0))
                                .child(div().w(px(80.0)).child(styled_input(&self.off_x_in, pal)))
                                .child(div().text_color(pal.mudo).child("×"))
                                .child(div().w(px(80.0)).child(styled_input(&self.off_y_in, pal)))
                                .into_any_element(),
                            stack_form,
                            pal,
                        ))
                        .child(form_row(
                            "Reinicia o ciclo",
                            Some("Ex.: o botão “Jogar novamente”."),
                            sw_reiniciar.into_any_element(),
                            stack_form,
                            pal,
                        ))
                        .child(form_row(
                            "Escolher UM entre vários",
                            None,
                            seg_escolha.into_any_element(),
                            stack_form,
                            pal,
                        ))
                        .child(form_row(
                            "Grupo da escolha",
                            None,
                            div()
                                .w(px(180.0))
                                .child(styled_input(&self.grupo_in, pal))
                                .into_any_element(),
                            stack_form,
                            pal,
                        )),
                );

            if acao_cur == AcaoOpt::Arrastar {
                let ent_dt = cx.entity().clone();
                let seg_dest = segmented_buttons(
                    "bot-ed-dt",
                    &[
                        (DestTipoOpt::Janela, "janela"),
                        (DestTipoOpt::Fixo, "fixo"),
                        (DestTipoOpt::Ancora, "ancora"),
                    ],
                    &dest_cur,
                    false,
                    pal,
                    move |v, _, cx| {
                        ent_dt.update(cx, |this, cx| {
                            this.fields.insert("dest_tipo".into(), v.as_str().into());
                            cx.notify();
                        });
                    },
                );
                let mut drag_card = card_box(pal)
                    .child(section_heading("Destino do arrasto", None, pal))
                    .child(form_row(
                        "Tipo de destino",
                        None,
                        seg_dest.into_any_element(),
                        stack_form,
                        pal,
                    ));

                match dest_cur {
                    DestTipoOpt::Fixo => {
                        drag_card = drag_card.child(form_row(
                            "Coordenadas fixas",
                            None,
                            div()
                                .flex()
                                .flex_wrap()
                                .items_center()
                                .gap(px(8.0))
                                .child(div().w(px(90.0)).child(styled_input(&self.dest_x_in, pal)))
                                .child(div().text_color(pal.mudo).child(","))
                                .child(div().w(px(90.0)).child(styled_input(&self.dest_y_in, pal)))
                                .into_any_element(),
                            stack_form,
                            pal,
                        ));
                    }
                    DestTipoOpt::Ancora => {
                        drag_card = drag_card.child(form_row(
                            "Âncora e deslocamento",
                            None,
                            div()
                                .flex()
                                .flex_wrap()
                                .items_center()
                                .gap(px(8.0))
                                .child(
                                    div()
                                        .w(px(140.0))
                                        .child(styled_input(&self.dest_ancora_in, pal)),
                                )
                                .child(
                                    div()
                                        .text_size(px(12.0))
                                        .text_color(pal.mudo)
                                        .child("desloca"),
                                )
                                .child(div().w(px(76.0)).child(styled_input(&self.dest_dx_in, pal)))
                                .child(div().text_color(pal.mudo).child(","))
                                .child(div().w(px(76.0)).child(styled_input(&self.dest_dy_in, pal)))
                                .into_any_element(),
                            stack_form,
                            pal,
                        ));
                    }
                    DestTipoOpt::Janela => {
                        drag_card = drag_card.child(form_row(
                            "Fração da janela",
                            None,
                            div()
                                .flex()
                                .flex_wrap()
                                .items_center()
                                .gap(px(8.0))
                                .child(div().w(px(80.0)).child(styled_input(&self.dest_fx_in, pal)))
                                .child(div().text_color(pal.mudo).child(","))
                                .child(div().w(px(80.0)).child(styled_input(&self.dest_fy_in, pal)))
                                .child(
                                    div()
                                        .text_size(px(12.0))
                                        .text_color(pal.mudo)
                                        .child("(0 a 1: 0.5 = meio)"),
                                )
                                .into_any_element(),
                            stack_form,
                            pal,
                        ));
                    }
                }
                drag_card = drag_card.child(form_row(
                    "Queda de saturação",
                    None,
                    div()
                        .w(px(90.0))
                        .child(styled_input(&self.queda_in, pal))
                        .into_any_element(),
                    stack_form,
                    pal,
                ));
                editor_col = editor_col.child(drag_card);
            }

            if acao_cur == AcaoOpt::Erro {
                let ent_av = cx.entity().clone();
                let seg_av = segmented_buttons(
                    "bot-ed-av",
                    &[
                        (AoVerOpt::Avisar, "avisar"),
                        (AoVerOpt::Parar, "parar"),
                        (AoVerOpt::Reconectar, "reconectar"),
                    ],
                    &ao_ver_cur,
                    false,
                    pal,
                    move |v, _, cx| {
                        ent_av.update(cx, |this, cx| {
                            this.fields.insert("ao_ver".into(), v.as_str().into());
                            cx.notify();
                        });
                    },
                );
                let mut err_card = card_box(pal)
                    .child(section_heading("Ao ver erro", None, pal))
                    .child(form_row(
                        "Ação ao ver",
                        None,
                        seg_av.into_any_element(),
                        stack_form,
                        pal,
                    ));
                if ao_ver_cur == AoVerOpt::Reconectar {
                    err_card = err_card.child(form_row(
                        "Reconectar com o botão",
                        None,
                        div()
                            .w_full()
                            .max_w(px(300.0))
                            .child(styled_input(&self.reconectar_in, pal))
                            .into_any_element(),
                        stack_form,
                        pal,
                    ));
                }
                editor_col = editor_col.child(err_card);
            }

            editor_col = editor_col.child(
                card_box(pal)
                    .child(section_heading("Condições", None, pal))
                    .child(form_row(
                        "Só se estiver à vista",
                        Some("Nomes de outros botões, separados por vírgula."),
                        div()
                            .w_full()
                            .max_w(px(320.0))
                            .child(styled_input(&self.requer_in, pal))
                            .into_any_element(),
                        stack_form,
                        pal,
                    ))
                    .child(form_row(
                        "Ignorar se estiver à vista",
                        None,
                        div()
                            .w_full()
                            .max_w(px(320.0))
                            .child(styled_input(&self.ignorar_in, pal))
                            .into_any_element(),
                        stack_form,
                        pal,
                    ))
                    .child(form_row(
                        "Só nesta etapa do jogo",
                        None,
                        div()
                            .w(px(180.0))
                            .child(styled_input(&self.etapa_in, pal))
                            .into_any_element(),
                        stack_form,
                        pal,
                    )),
            );

            if !self.edit_error.is_empty() {
                editor_col =
                    editor_col.child(alert_banner(format!("⚠ {}", self.edit_error), true, pal));
            }

            let name_del = editing.clone();
            editor_col = editor_col.child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(10.0))
                    .pb(px(20.0))
                    .child(
                        btn("bot-ed-save", "Salvar", BtnVariant::Primary, BtnSize::Normal, false, pal)
                            .on_click(cx.listener(|this, _, _, cx| {
                                let Some(name) = this.editing_name.clone() else {
                                    return;
                                };
                                this.edit_error.clear();
                                let model = cx.global::<GlobalAppModel>().0.clone();
                                let ctx = model.read(cx).ctx.clone();
                                match save_button_fields(&ctx, &name, &this.fields) {
                                    Ok(notes) => {
                                        this.validation_notes = notes;
                                        this.editing_name = None;
                                        this.refresh(cx);
                                    }
                                    Err(e) => this.edit_error = e,
                                }
                                cx.notify();
                            })),
                    )
                    .child(
                        btn("bot-ed-del", "Remover regra", BtnVariant::Danger, BtnSize::Normal, false, pal)
                            .on_click(cx.listener(move |_, _, _, cx| {
                                let model = cx.global::<GlobalAppModel>().0.clone();
                                let page_ent = cx.entity().clone();
                                let n = name_del.clone();
                                model.update(cx, |m, cx| {
                                    let n2 = n.clone();
                                    m.ask_confirm(
                                        format!("Remover regra de “{n}”?"),
                                        "A regra será removida do botoes.json (é possível desfazer logo em seguida).",
                                        "Remover",
                                        true,
                                        move |ok, cx| {
                                            if !ok {
                                                return;
                                            }
                                            let model = cx.global::<GlobalAppModel>().0.clone();
                                            let ctx = model.read(cx).ctx.clone();
                                            match delete_button_rule(&ctx, &n2) {
                                                Ok(()) => page_ent.update(cx, |p, cx| {
                                                    p.editing_name = None;
                                                    p.refresh(cx);
                                                    cx.notify();
                                                }),
                                                Err(e) => page_ent.update(cx, |p, cx| {
                                                    p.edit_error = e;
                                                    cx.notify();
                                                }),
                                            }
                                        },
                                    );
                                    cx.notify();
                                });
                            })),
                    )
                    .child(
                        btn("bot-ed-cancel", "Cancelar", BtnVariant::SubtleBg, BtnSize::Normal, false, pal)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.editing_name = None;
                                cx.notify();
                            })),
                    ),
            );
            content = content.child(editor_col);
        } else if self.overview.botoes.is_empty() {
            content = content.child(
                div()
                    .text_size(px(13.0))
                    .text_color(pal.mudo)
                    .child("Nenhum botão ainda. Clique em “Recortar novo botão” para criar o primeiro a partir da tela do jogo (ou coloque PNGs em “Abrir pasta das imagens”, no menu Mais)."),
            );
        } else {
            let slug = self.overview.jogo.clone();
            let mut list = div().flex().flex_col().gap(px(10.0));
            for (idx, b) in self.overview.botoes.iter().enumerate() {
                let thumb = if b.tem_imagem {
                    model.update(cx, |m, _| m.button_thumb(&slug, &b.nome))
                } else {
                    None
                };
                let bname = b.nome.clone();
                let mut resumo = b.resumo.clone();
                if !b.tem_imagem && b.tem_regra {
                    resumo.push_str(" · ⚠ falta a imagem");
                }
                list = list.child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap(px(14.0))
                        .bg(pal.cartao)
                        .border_1()
                        .border_color(pal.borda)
                        .px(px(14.0))
                        .py(px(11.0))
                        .child(thumbnail_box(thumb, false, pal))
                        .child(
                            div()
                                .min_w_0()
                                .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                .text_color(if b.tem_regra { pal.texto } else { pal.suave })
                                .child(b.nome.clone()),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_size(px(12.0))
                                .text_color(pal.mudo)
                                .child(resumo),
                        )
                        .child(
                            btn(
                                ("bot-edit", idx),
                                "Editar",
                                BtnVariant::Default,
                                BtnSize::Normal,
                                false,
                                pal,
                            )
                            .on_click(cx.listener(
                                move |this, _, window, cx| {
                                    this.open_editor(&bname, window, cx);
                                },
                            )),
                        ),
                );
            }
            content = content.child(list);
        }

        let mut root = div()
            .w_full()
            .min_w_0()
            .on_mouse_down(
                gpui_kit::MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    if this.more_menu_open {
                        this.more_menu_open = false;
                        cx.notify();
                    }
                }),
            )
            .child(content);

        if let Some(mk) = self.modal_kind {
            let max_mw = (vp.width - px(32.0)).max(px(300.0));
            let max_mh = (vp.height - px(32.0)).max(px(240.0));
            let dialog = match mk {
                ModalKind::Mapa => {
                    let mut body = div()
                        .flex_1()
                        .min_h_0()
                        .overflow_y_scrollbar()
                        .flex()
                        .flex_col()
                        .gap(px(10.0));
                    if let Some(ref image) = self.ref_image {
                        body = body.child(
                            img(image.clone())
                                .max_w_full()
                                .max_h(px(260.0))
                                .object_fit(gpui_kit::ObjectFit::Contain)
                                .border_1()
                                .border_color(pal.borda),
                        );
                    }
                    if self.hits.is_empty() {
                        body = body.child(
                            div()
                                .text_size(px(13.0))
                                .text_color(pal.mudo)
                                .child("Nenhum botão encontrado na captura atual."),
                        );
                    } else {
                        for h in &self.hits {
                            body = body.child(div().text_size(px(12.5)).text_color(pal.ok).child(
                                format!("✔ {} em ({}, {}) {}×{}", h.label, h.x, h.y, h.w, h.h),
                            ));
                        }
                    }
                    div()
                        .w(px(720.0))
                        .max_w(max_mw)
                        .max_h(max_mh)
                        .bg(pal.cartao)
                        .border_1()
                        .border_color(pal.borda)
                        .px(px(24.0))
                        .py(px(22.0))
                        .flex()
                        .flex_col()
                        .gap(px(12.0))
                        .child(
                            div()
                                .text_size(px(16.0))
                                .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                .text_color(pal.texto)
                                .child("Mapa / Testar visão"),
                        )
                        .child(body)
                        .child(
                            div().flex().justify_end().child(
                                btn(
                                    "bot-mod-close",
                                    "Fechar",
                                    BtnVariant::Primary,
                                    BtnSize::Normal,
                                    false,
                                    pal,
                                )
                                .on_click(cx.listener(
                                    |this, _, _, cx| {
                                        this.modal_kind = None;
                                        cx.notify();
                                    },
                                )),
                            ),
                        )
                }
                ModalKind::Recortar => {
                    let mut body = div()
                        .flex_1()
                        .min_h_0()
                        .overflow_y_scrollbar()
                        .flex()
                        .flex_col()
                        .gap(px(12.0));
                    if let Some(ref image) = self.ref_image {
                        body = body.child(
                            img(image.clone())
                                .max_w_full()
                                .max_h(px(240.0))
                                .object_fit(gpui_kit::ObjectFit::Contain)
                                .border_1()
                                .border_color(pal.borda),
                        );
                    }
                    body = body.child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap(px(10.0))
                            .child(div().text_color(pal.mudo).child("X"))
                            .child(div().w(px(80.0)).child(styled_input(&self.crop_x_in, pal)))
                            .child(div().text_color(pal.mudo).child("Y"))
                            .child(div().w(px(80.0)).child(styled_input(&self.crop_y_in, pal)))
                            .child(div().text_color(pal.mudo).child("Largura"))
                            .child(div().w(px(80.0)).child(styled_input(&self.crop_w_in, pal)))
                            .child(div().text_color(pal.mudo).child("Altura"))
                            .child(div().w(px(80.0)).child(styled_input(&self.crop_h_in, pal))),
                    );
                    div()
                        .w(px(720.0))
                        .max_w(max_mw)
                        .max_h(max_mh)
                        .bg(pal.cartao)
                        .border_1()
                        .border_color(pal.borda)
                        .px(px(24.0))
                        .py(px(22.0))
                        .flex()
                        .flex_col()
                        .gap(px(12.0))
                        .child(
                            div()
                                .text_size(px(16.0))
                                .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                .text_color(pal.texto)
                                .child(format!("Recortar “{}”", self.crop_name)),
                        )
                        .child(body)
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .justify_end()
                                .gap(px(10.0))
                                .child(
                                    btn(
                                        "bot-crop-cancel",
                                        "Cancelar",
                                        BtnVariant::Default,
                                        BtnSize::Normal,
                                        false,
                                        pal,
                                    )
                                    .on_click(cx.listener(
                                        |this, _, _, cx| {
                                            this.modal_kind = None;
                                            cx.notify();
                                        },
                                    )),
                                )
                                .child(
                                    btn(
                                        "bot-crop-save",
                                        format!("Salvar {}.png", self.crop_name),
                                        BtnVariant::Primary,
                                        BtnSize::Normal,
                                        false,
                                        pal,
                                    )
                                    .on_click(cx.listener(
                                        |this, _, _, cx| {
                                            let parse = |e: &Entity<InputState>, def: i64| {
                                                e.read(cx)
                                                    .value()
                                                    .trim()
                                                    .parse::<i64>()
                                                    .unwrap_or(def)
                                            };
                                            let rect = (
                                                parse(&this.crop_x_in, 100),
                                                parse(&this.crop_y_in, 100),
                                                parse(&this.crop_w_in, 80),
                                                parse(&this.crop_h_in, 40),
                                            );
                                            let model = cx.global::<GlobalAppModel>().0.clone();
                                            let ctx = model.read(cx).ctx.clone();
                                            match analyze_and_save_crop(
                                                &ctx,
                                                rect,
                                                Some(&this.crop_name),
                                            ) {
                                                Ok(_) => {
                                                    this.modal_kind = None;
                                                    this.refresh(cx);
                                                }
                                                Err(e) => model.update(cx, |m, _| m.add_log(&e)),
                                            }
                                            cx.notify();
                                        },
                                    )),
                                ),
                        )
                }
                ModalKind::Ocr => {
                    let mut hits_box = div()
                        .flex_1()
                        .min_h_0()
                        .overflow_y_scrollbar()
                        .flex()
                        .flex_col()
                        .gap(px(6.0));
                    for h in &self.hits {
                        hits_box = hits_box.child(
                            div()
                                .text_size(px(12.5))
                                .text_color(pal.ok)
                                .child(format!("✔ \"{}\" em ({}, {})", h.label, h.x, h.y)),
                        );
                    }
                    div()
                        .w(px(620.0))
                        .max_w(max_mw)
                        .max_h(max_mh)
                        .bg(pal.cartao)
                        .border_1()
                        .border_color(pal.borda)
                        .px(px(24.0))
                        .py(px(22.0))
                        .flex()
                        .flex_col()
                        .gap(px(12.0))
                        .child(
                            div()
                                .text_size(px(16.0))
                                .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                .text_color(pal.texto)
                                .child("Testar texto (OCR)"),
                        )
                        .child(styled_input(&self.ocr_words_in, pal))
                        .child(hits_box)
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .justify_end()
                                .gap(px(10.0))
                                .child(
                                    btn(
                                        "bot-ocr-close",
                                        "Fechar",
                                        BtnVariant::Default,
                                        BtnSize::Normal,
                                        false,
                                        pal,
                                    )
                                    .on_click(cx.listener(
                                        |this, _, _, cx| {
                                            this.modal_kind = None;
                                            cx.notify();
                                        },
                                    )),
                                )
                                .child(
                                    btn(
                                        "bot-ocr-run",
                                        "Testar agora",
                                        BtnVariant::Primary,
                                        BtnSize::Normal,
                                        false,
                                        pal,
                                    )
                                    .on_click(cx.listener(
                                        |this, _, _, cx| {
                                            let words =
                                                this.ocr_words_in.read(cx).value().to_string();
                                            let model = cx.global::<GlobalAppModel>().0.clone();
                                            let (ctx, janela) = {
                                                let m = model.read(cx);
                                                let j = m.cfg_str("janela", "");
                                                (m.ctx.clone(), (!j.is_empty()).then_some(j))
                                            };
                                            match capture_reference_screen(&ctx, janela.as_deref())
                                                .and_then(|_| test_ocr_on_reference(&ctx, &words))
                                            {
                                                Ok(hits) => this.hits = hits,
                                                Err(e) => model.update(cx, |m, _| m.add_log(&e)),
                                            }
                                            cx.notify();
                                        },
                                    )),
                                ),
                        )
                }
                ModalKind::Etapas => {
                    let mut d = div()
                        .w(px(640.0))
                        .max_w(max_mw)
                        .max_h(max_mh)
                        .bg(pal.cartao)
                        .border_1()
                        .border_color(pal.borda)
                        .px(px(24.0))
                        .py(px(22.0))
                        .flex()
                        .flex_col()
                        .gap(px(12.0))
                        .child(
                            div()
                                .text_size(px(16.0))
                                .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                .text_color(pal.texto)
                                .child("Etapas do jogo"),
                        );
                    if self.stage_inputs.is_empty() {
                        d = d.child(
                            div()
                                .text_size(px(13.0))
                                .text_color(pal.mudo)
                                .child("Nenhuma etapa configurada."),
                        );
                    } else {
                        let mut rows = div()
                            .flex_1()
                            .min_h_0()
                            .overflow_y_scrollbar()
                            .flex()
                            .flex_col()
                            .gap(px(8.0));
                        for (e_in, q_in) in &self.stage_inputs {
                            rows = rows.child(
                                div()
                                    .flex()
                                    .flex_wrap()
                                    .items_center()
                                    .gap(px(10.0))
                                    .child(
                                        div()
                                            .text_size(px(12.0))
                                            .text_color(pal.mudo)
                                            .child("Etapa"),
                                    )
                                    .child(div().flex_1().min_w_0().child(styled_input(e_in, pal)))
                                    .child(
                                        div()
                                            .text_size(px(12.0))
                                            .text_color(pal.mudo)
                                            .child("Quando"),
                                    )
                                    .child(div().flex_1().min_w_0().child(styled_input(q_in, pal))),
                            );
                        }
                        d = d.child(rows);
                    }
                    d.child(
                        div()
                            .flex()
                            .flex_wrap()
                            .justify_end()
                            .gap(px(10.0))
                            .child(
                                btn(
                                    "bot-st-add",
                                    "+ Etapa",
                                    BtnVariant::Default,
                                    BtnSize::Normal,
                                    false,
                                    pal,
                                )
                                .on_click(cx.listener(
                                    |this, _, window, cx| {
                                        let mut st = BTreeMap::new();
                                        st.insert("etapa".into(), "nova_etapa".into());
                                        st.insert("quando".into(), String::new());
                                        this.stages_draft.push(st);
                                        let e_in = cx.new(|cx| {
                                            InputState::new(window, cx).default_value("nova_etapa")
                                        });
                                        let q_in = cx.new(|cx| InputState::new(window, cx));
                                        this.stage_inputs.push((e_in, q_in));
                                        cx.notify();
                                    },
                                )),
                            )
                            .child(
                                btn(
                                    "bot-st-cancel",
                                    "Cancelar",
                                    BtnVariant::Default,
                                    BtnSize::Normal,
                                    false,
                                    pal,
                                )
                                .on_click(cx.listener(
                                    |this, _, _, cx| {
                                        this.modal_kind = None;
                                        cx.notify();
                                    },
                                )),
                            )
                            .child(
                                btn(
                                    "bot-st-save",
                                    "Salvar",
                                    BtnVariant::Primary,
                                    BtnSize::Normal,
                                    false,
                                    pal,
                                )
                                .on_click(cx.listener(
                                    |this, _, _, cx| {
                                        let built: Vec<FormFields> = this
                                            .stage_inputs
                                            .iter()
                                            .map(|(e_in, q_in)| {
                                                let mut m = BTreeMap::new();
                                                m.insert(
                                                    "etapa".into(),
                                                    e_in.read(cx).value().to_string(),
                                                );
                                                m.insert(
                                                    "quando".into(),
                                                    q_in.read(cx).value().to_string(),
                                                );
                                                m
                                            })
                                            .collect();
                                        let model = cx.global::<GlobalAppModel>().0.clone();
                                        let ctx = model.read(cx).ctx.clone();
                                        match save_stages(&ctx, &built) {
                                            Ok(w) => {
                                                this.validation_notes = w;
                                                this.modal_kind = None;
                                                this.refresh(cx);
                                            }
                                            Err(e) => model.update(cx, |m, _| m.add_log(&e)),
                                        }
                                        cx.notify();
                                    },
                                )),
                            ),
                    )
                }
            };
            root = root.child(modal_overlay(
                "bot-modal",
                window,
                dialog.into_any_element(),
            ));
        }

        root
    }
}
