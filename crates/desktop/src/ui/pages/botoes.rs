//! Buttons page (`BotoesPage`) with thumbnail list, inline rule editor, 7-item `Mais ▾` menu,
//! and all v0.42.3 interactive modals (Mapa de regras, Testar visão, Recortar novo botão,
//! Testar texto OCR, Etapas do jogo, Validar botoes.json, Definir destino, Calibrar cinza).

use crate::dialogs::open_buttons_folder;
use crate::state::GlobalAppModel;
use crate::theme::AppPalette;
use crate::ui::pages::crop_box::{
    CropDrag, CropEditorState, CropHit, apply_move, apply_new, apply_nudge, apply_resize,
    clamp_rect, hit_test, render_crop_overlay,
};
use crate::ui::pages::ferramentas::{
    bgr_to_render_image, fmt_comma, make_hide_show_hooks, render_red_crosshair,
    render_rule_map_dialog,
};
use crate::ui::widgets::{
    BtnSize, BtnVariant, btn, card_box, deferred_dropdown_with_shadow, error_field_banner,
    form_row, modal_overlay_ex, section_heading, segmented_buttons, set_input_height, styled_input,
    thumbnail_box, toggle_switch,
};
use autoclick_application::button_service::{
    ButtonsOverview, delete_button_rule, get_button_fields, get_buttons_overview, redo_buttons,
    save_button_fields, save_stages, undo_buttons_edit,
};
use autoclick_application::tools_service::{
    OcrTestResult, RuleMapResult, VisionTestResult, analyze_and_save_crop_checked, build_rule_map,
    calibrate_saturation, capture_reference_interactive, measure_saturation_step, run_ocr_test,
    run_vision_test, save_drag_target_from_reference,
};
use autoclick_domain::py::fmt_g;
use autoclick_domain::rules::FormFields;
use autoclick_domain::tools::recommend_saturation_drop;
use gpui_kit::component::input::{Escape, InputEvent, InputState};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    App, AppContext as _, Bounds, Context, CursorStyle, Div, Entity, FocusHandle, Focusable as _,
    InteractiveElement as _, IntoElement, MouseButton, ParentElement as _, Pixels, Render,
    RenderImage, StatefulInteractiveElement as _, Styled as _, StyledImage as _, Subscription,
    Window, canvas, div, img, px,
};
use std::cell::Cell;
use std::collections::BTreeMap;
use std::rc::Rc;
use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ModalKind {
    Mapa,
    Visao,
    Recortar,
    Ocr,
    Etapas,
    Validar,
    Destino,
    Calibrar,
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
    Nenhum,
    Fixo,
    Janela,
    Ancora,
}

impl DestTipoOpt {
    fn from_str(s: &str) -> Self {
        match s {
            "fixo" => Self::Fixo,
            "janela" => Self::Janela,
            "ancora" => Self::Ancora,
            _ => Self::Nenhum,
        }
    }

    fn as_str(self) -> &'static str {
        match self {
            Self::Nenhum => "nenhum",
            Self::Fixo => "fixo",
            Self::Janela => "janela",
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

fn format_errors_bullets(errors: &[String]) -> String {
    errors
        .iter()
        .map(|e| format!("• {e}"))
        .collect::<Vec<_>>()
        .join("\n")
}

pub struct BotoesPage {
    overview: ButtonsOverview,
    more_menu_open: bool,
    escolha_drop_open: bool,
    suggest_open: Option<&'static str>,
    stage_drop_open: Option<usize>,
    editing_name: Option<String>,
    fields: FormFields,
    edit_error: String,
    last_game_seq: u64,
    last_dismiss_seq: u64,
    busy: bool,

    // Active modal
    modal_kind: Option<ModalKind>,
    modal_focus: FocusHandle,
    last_modal_kind: Option<ModalKind>,

    // Rule map modal state
    map_result: Option<RuleMapResult>,
    map_image: Option<Arc<RenderImage>>,

    // Vision test modal state
    visao_loading: bool,
    visao_error: String,
    visao_result: Option<VisionTestResult>,
    visao_image: Option<Arc<RenderImage>>,

    // OCR test modal state
    ocr_words_in: Entity<InputState>,
    ocr_loading: bool,
    ocr_error: String,
    ocr_result: Option<OcrTestResult>,
    ocr_image: Option<Arc<RenderImage>>,
    ocr_lidas_open: bool,

    // Photo modal state (Recortar & Destino)
    photo_image: Option<Arc<RenderImage>>,
    photo_size: (usize, usize),
    photo_origin: String,
    photo_bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
    photo_working: bool,
    photo_locked: bool,
    photo_saved: bool,
    photo_info: String,
    photo_warnings: Vec<String>,
    photo_good: String,

    crop_name: String,
    crop: CropEditorState,
    crop_anim_task: Option<gpui_kit::Task<()>>,
    crop_x_in: Entity<InputState>,
    crop_y_in: Entity<InputState>,
    crop_w_in: Entity<InputState>,
    crop_h_in: Entity<InputState>,
    crop_syncing_inputs: bool,

    dest_name: String,
    dest_ancora: Option<String>,
    dest_point: Option<(i64, i64)>,

    // Etapas modal state
    stage_inputs: Vec<(
        Entity<InputState>,
        Entity<InputState>,
        Entity<InputState>,
        String,
    )>,
    stages_error: String,

    // Calibrar cinza live 3-step modal state
    cal_name: String,
    cal_atraso: f64,
    cal_normal: Option<f64>,
    cal_cinza: Option<f64>,
    cal_hover: Option<f64>,
    cal_rec: Option<f64>,
    cal_warns: Vec<String>,
    cal_status: String,
    cal_busy: bool,
    cal_saved: bool,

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
    tentativas_in: Entity<InputState>,
    espera_conf_in: Entity<InputState>,
    reconectar_in: Entity<InputState>,
    requer_in: Entity<InputState>,
    ignorar_in: Entity<InputState>,
    etapa_in: Entity<InputState>,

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
        let dest_fx_in = mk(cx, "");
        let dest_fy_in = mk(cx, "");
        let queda_in = mk(cx, "0.5");
        let tentativas_in = mk(cx, "3");
        let espera_conf_in = mk(cx, "0.7");
        let reconectar_in = mk(cx, "");
        let requer_in = mk(cx, "");
        let ignorar_in = mk(cx, "");
        let etapa_in = mk(cx, "");
        let crop_x_in = mk(cx, "");
        let crop_y_in = mk(cx, "");
        let crop_w_in = mk(cx, "");
        let crop_h_in = mk(cx, "");

        let initial_ocr_text = model.read(cx).ui_prefs.bot_texto.clone();
        let ocr_words_in = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("Ex.: Jogar, Novo jogo")
                .default_value(initial_ocr_text)
        });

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
        bind_field(&mut subs, &tentativas_in, "tentativas");
        bind_field(&mut subs, &espera_conf_in, "espera_conf");
        bind_field(&mut subs, &reconectar_in, "reconectar_com");
        bind_field(&mut subs, &requer_in, "requer");
        bind_field(&mut subs, &ignorar_in, "ignorar_se");
        bind_field(&mut subs, &etapa_in, "etapa");

        subs.push(
            cx.subscribe_in(&ocr_words_in, window, |this, _, ev: &InputEvent, _, cx| {
                if matches!(ev, InputEvent::PressEnter { .. }) {
                    this.run_ocr_search(cx);
                }
            }),
        );
        for inp in [&crop_x_in, &crop_y_in, &crop_w_in, &crop_h_in] {
            subs.push(
                cx.subscribe_in(inp, window, |this, _, ev: &InputEvent, _, cx| match ev {
                    InputEvent::Change => this.apply_crop_inputs(cx),
                    InputEvent::PressEnter { .. }
                        if this.modal_kind == Some(ModalKind::Recortar)
                            && !this.photo_saved
                            && this.crop.rect.is_some_and(|(_, _, w, h)| w >= 2 && h >= 2) =>
                    {
                        this.save_crop_selection(false, cx);
                    }
                    _ => {}
                }),
            );
        }

        let (ctx, dismiss_seq) = {
            let m = model.read(cx);
            (m.ctx.clone(), m.dismiss_menus_seq)
        };
        let overview = get_buttons_overview(&ctx);

        Self {
            overview,
            more_menu_open: false,
            escolha_drop_open: false,
            suggest_open: None,
            stage_drop_open: None,
            editing_name: None,
            fields: BTreeMap::new(),
            edit_error: String::new(),
            last_game_seq: u64::MAX,
            last_dismiss_seq: dismiss_seq,
            busy: false,
            modal_kind: None,
            modal_focus: cx.focus_handle(),
            last_modal_kind: None,
            map_result: None,
            map_image: None,
            visao_loading: false,
            visao_error: String::new(),
            visao_result: None,
            visao_image: None,
            ocr_words_in,
            ocr_loading: false,
            ocr_error: String::new(),
            ocr_result: None,
            ocr_image: None,
            ocr_lidas_open: false,
            photo_image: None,
            photo_size: (1, 1),
            photo_origin: String::new(),
            photo_bounds: Rc::new(Cell::new(None)),
            photo_working: false,
            photo_locked: false,
            photo_saved: false,
            photo_info: String::new(),
            photo_warnings: Vec::new(),
            photo_good: String::new(),
            crop_name: String::new(),
            crop: CropEditorState::new(),
            crop_anim_task: None,
            crop_x_in,
            crop_y_in,
            crop_w_in,
            crop_h_in,
            crop_syncing_inputs: false,
            dest_name: String::new(),
            dest_ancora: None,
            dest_point: None,
            stage_inputs: Vec::new(),
            stages_error: String::new(),
            cal_name: String::new(),
            cal_atraso: 3.0,
            cal_normal: None,
            cal_cinza: None,
            cal_hover: None,
            cal_rec: None,
            cal_warns: Vec::new(),
            cal_status: String::new(),
            cal_busy: false,
            cal_saved: false,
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
            tentativas_in,
            espera_conf_in,
            reconectar_in,
            requer_in,
            ignorar_in,
            etapa_in,
            _subs: subs,
        }
    }

    fn refresh(&mut self, cx: &mut App) {
        let model = cx.global::<GlobalAppModel>().0.clone();
        let ctx = model.read(cx).ctx.clone();
        self.overview = get_buttons_overview(&ctx);
    }

    fn ensure_crop_anim(&mut self, cx: &mut Context<Self>) {
        if self.crop_anim_task.is_some() {
            return;
        }
        self.crop_anim_task = Some(cx.spawn(async move |this_weak, cx| {
            loop {
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(65))
                    .await;
                let keep_going = this_weak
                    .update(cx, |this, cx| {
                        if this.modal_kind == Some(ModalKind::Recortar)
                            && this.crop.rect.is_some()
                            && !this.photo_saved
                        {
                            cx.notify();
                            true
                        } else {
                            this.crop_anim_task = None;
                            false
                        }
                    })
                    .unwrap_or(false);
                if !keep_going {
                    break;
                }
            }
        }));
    }

    fn close_menus(&mut self) {
        self.more_menu_open = false;
        self.escolha_drop_open = false;
        self.suggest_open = None;
        self.stage_drop_open = None;
    }

    fn open_editor(&mut self, name: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.edit_error.clear();
        self.close_menus();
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
        set(&self.dest_fx_in, get("dest_fx", ""), cx);
        set(&self.dest_fy_in, get("dest_fy", ""), cx);
        set(&self.queda_in, get("queda", "0.5"), cx);
        set(&self.tentativas_in, get("tentativas", "3"), cx);
        set(&self.espera_conf_in, get("espera_conf", "0.7"), cx);
        set(&self.reconectar_in, get("reconectar_com", ""), cx);
        set(&self.requer_in, get("requer", ""), cx);
        set(&self.ignorar_in, get("ignorar_se", ""), cx);
        set(&self.etapa_in, get("etapa", ""), cx);
        cx.notify();
    }

    fn open_rule_map(&mut self, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        self.close_menus();
        self.busy = true;
        let model = cx.global::<GlobalAppModel>().0.clone();
        let (ctx, main_hwnd) = {
            let m = model.read(cx);
            (m.ctx.clone(), m.main_hwnd.clone())
        };
        let (hide_fn, show_fn) = make_hide_show_hooks(&main_hwnd);
        let entity = cx.entity().clone();
        cx.spawn(async move |_, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    let map = build_rule_map(&ctx, None, hide_fn, show_fn)?;
                    let render_img = bgr_to_render_image(&map.annotated_image);
                    Ok::<_, String>((map, render_img))
                })
                .await;
            let () = cx.update(|cx| {
                entity.update(cx, |this, cx| {
                    this.busy = false;
                    match res {
                        Ok((map, render_img)) => {
                            this.map_result = Some(map);
                            this.map_image = render_img;
                            this.modal_kind = Some(ModalKind::Mapa);
                        }
                        Err(e) => {
                            model.update(cx, |m, cx| {
                                m.add_log(&e);
                                cx.notify();
                            });
                        }
                    }
                    cx.notify();
                });
            });
        })
        .detach();
        cx.notify();
    }

    fn open_vision_test(&mut self, cx: &mut Context<Self>) {
        self.close_menus();
        self.visao_loading = true;
        self.visao_error.clear();
        self.visao_result = None;
        self.visao_image = None;
        self.modal_kind = Some(ModalKind::Visao);

        let model = cx.global::<GlobalAppModel>().0.clone();
        let ctx = model.read(cx).ctx.clone();
        let entity = cx.entity().clone();
        cx.spawn(async move |_, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    let r = run_vision_test(&ctx)?;
                    let render_img = bgr_to_render_image(&r.annotated_image);
                    Ok::<_, String>((r, render_img))
                })
                .await;
            let () = cx.update(|cx| {
                entity.update(cx, |this, cx| {
                    this.visao_loading = false;
                    match res {
                        Ok((r, render_img)) => {
                            this.visao_result = Some(r);
                            this.visao_image = render_img;
                        }
                        Err(e) => this.visao_error = e,
                    }
                    cx.notify();
                });
            });
        })
        .detach();
        cx.notify();
    }

    fn open_ocr_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.close_menus();
        let saved_text = cx
            .global::<GlobalAppModel>()
            .0
            .read(cx)
            .ui_prefs
            .bot_texto
            .clone();
        self.ocr_words_in.update(cx, |i, cx| {
            i.set_value(saved_text, window, cx);
            i.focus(window, cx);
        });
        self.ocr_loading = false;
        self.ocr_error.clear();
        self.ocr_result = None;
        self.ocr_image = None;
        self.ocr_lidas_open = false;
        self.modal_kind = Some(ModalKind::Ocr);
        cx.notify();
    }

    fn run_ocr_search(&mut self, cx: &mut Context<Self>) {
        if self.ocr_loading {
            return;
        }
        let words = self.ocr_words_in.read(cx).value().to_string();
        let model = cx.global::<GlobalAppModel>().0.clone();
        model.update(cx, |m, _| m.set_bot_texto(words.clone()));

        self.ocr_loading = true;
        self.ocr_error.clear();
        self.ocr_result = None;
        self.ocr_image = None;
        self.ocr_lidas_open = false;
        let ctx = model.read(cx).ctx.clone();
        let entity = cx.entity().clone();
        cx.spawn(async move |_, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    let r = run_ocr_test(&ctx, &words)?;
                    let render_img = bgr_to_render_image(&r.annotated_image);
                    Ok::<_, String>((r, render_img))
                })
                .await;
            let () = cx.update(|cx| {
                entity.update(cx, |this, cx| {
                    this.ocr_loading = false;
                    match res {
                        Ok((r, render_img)) => {
                            this.ocr_result = Some(r);
                            this.ocr_image = render_img;
                        }
                        Err(e) => this.ocr_error = e,
                    }
                    cx.notify();
                });
            });
        })
        .detach();
        cx.notify();
    }

    fn open_crop_modal(&mut self, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        self.close_menus();
        let model = cx.global::<GlobalAppModel>().0.clone();
        let page_ent = cx.entity().clone();
        model.update(cx, |m, cx| {
            m.ask_prompt(
                "Novo botão",
                "Nome da imagem do botão (ex.: maximo). Ela será salva na pasta do jogo.",
                "",
                "",
                "Salvar",
                move |nome, cx| {
                    let Some(nome) = nome.map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
                    else {
                        return;
                    };
                    page_ent.update(cx, |p, cx| {
                        p.start_crop_capture(nome, cx);
                    });
                },
            );
            cx.notify();
        });
    }

    fn start_crop_capture(&mut self, nome: String, cx: &mut Context<Self>) {
        self.busy = true;
        let model = cx.global::<GlobalAppModel>().0.clone();
        let (ctx, main_hwnd) = {
            let m = model.read(cx);
            (m.ctx.clone(), m.main_hwnd.clone())
        };
        let (hide_fn, show_fn) = make_hide_show_hooks(&main_hwnd);
        let entity = cx.entity().clone();
        cx.spawn(async move |_, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    let cap = capture_reference_interactive(&ctx, None, hide_fn, show_fn)?;
                    let render_img = bgr_to_render_image(&cap.image);
                    let bgr_arc = Arc::new(cap.image);
                    Ok::<_, String>((bgr_arc.w, bgr_arc.h, cap.source, render_img, bgr_arc))
                })
                .await;
            let () = cx.update(|cx| {
                entity.update(cx, |this, cx| {
                    this.busy = false;
                    match res {
                        Ok((w, h, origem, render_img, bgr_arc)) => {
                            this.photo_image = render_img;
                            this.photo_size = (w.max(1), h.max(1));
                            this.photo_origin = origem;
                            this.photo_working = false;
                            this.photo_locked = false;
                            this.photo_saved = false;
                            this.photo_info = "Arraste um retângulo sobre o botão. Setas movem 1px (Shift 10px); Enter salva; Esc cancela a seleção.".into();
                            this.photo_warnings.clear();
                            this.photo_good.clear();
                            this.crop_name = nome;
                            this.crop.reset();
                            this.crop.source_bgr = Some(bgr_arc);
                            this.modal_kind = Some(ModalKind::Recortar);
                        }
                        Err(e) => {
                            model.update(cx, |m, cx| {
                                m.add_log(&e);
                                cx.notify();
                            });
                        }
                    }
                    cx.notify();
                });
            });
        })
        .detach();
        cx.notify();
    }

    fn sync_crop_inputs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.crop_syncing_inputs {
            return;
        }
        self.crop_syncing_inputs = true;
        let (sx, sy, sw, sh) = match self.crop.rect {
            Some((x, y, w, h)) => (x.to_string(), y.to_string(), w.to_string(), h.to_string()),
            None => (String::new(), String::new(), String::new(), String::new()),
        };
        for (inp, val) in [
            (&self.crop_x_in, sx),
            (&self.crop_y_in, sy),
            (&self.crop_w_in, sw),
            (&self.crop_h_in, sh),
        ] {
            if inp.read(cx).value().as_ref() != val.as_str() {
                inp.update(cx, |i, cx| i.set_value(val, window, cx));
            }
        }
        self.crop_syncing_inputs = false;
    }

    fn apply_crop_inputs(&mut self, cx: &mut Context<Self>) {
        if self.crop_syncing_inputs || self.photo_locked || self.photo_saved {
            return;
        }
        let parse_i64 = |inp: &Entity<InputState>, cx: &App| -> Option<i64> {
            inp.read(cx).value().trim().parse::<i64>().ok()
        };
        let Some(x) = parse_i64(&self.crop_x_in, cx) else {
            return;
        };
        let Some(y) = parse_i64(&self.crop_y_in, cx) else {
            return;
        };
        let Some(w) = parse_i64(&self.crop_w_in, cx) else {
            return;
        };
        let Some(h) = parse_i64(&self.crop_h_in, cx) else {
            return;
        };
        let iw = self.photo_size.0.max(1) as i64;
        let ih = self.photo_size.1.max(1) as i64;
        let (cx0, cy0, cw, ch) = clamp_rect(x, y, w, h, iw, ih);
        self.crop.rect = Some((cx0, cy0, cw, ch));
        self.photo_info = format!("Seleção: {cw}×{ch} px em ({cx0}, {cy0})");
        cx.notify();
    }

    fn crop_input_focused(&self, window: &Window, cx: &App) -> bool {
        self.crop_x_in.read(cx).focus_handle(cx).is_focused(window)
            || self.crop_y_in.read(cx).focus_handle(cx).is_focused(window)
            || self.crop_w_in.read(cx).focus_handle(cx).is_focused(window)
            || self.crop_h_in.read(cx).focus_handle(cx).is_focused(window)
    }

    fn save_crop_selection(&mut self, substituir: bool, cx: &mut Context<Self>) {
        let Some(rect) = self.crop.rect else {
            return;
        };
        if self.photo_locked || self.photo_working {
            return;
        }
        self.photo_working = true;
        self.photo_info = "Trabalhando…".into();
        let name = self.crop_name.clone();
        let model = cx.global::<GlobalAppModel>().0.clone();
        let ctx = model.read(cx).ctx.clone();
        let entity = cx.entity().clone();
        cx.spawn(async move |_, cx| {
            let name_bg = name.clone();
            let res = cx
                .background_executor()
                .spawn(async move {
                    analyze_and_save_crop_checked(&ctx, rect, Some(&name_bg), substituir)
                })
                .await;
            let () = cx.update(|cx| match res {
                Ok(r) if r.existe => {
                    entity.update(cx, |this, cx| {
                        this.photo_working = false;
                        cx.notify();
                    });
                    let ent2 = entity.clone();
                    let nome_dlg = name.clone();
                    model.update(cx, |m, cx| {
                        m.ask_confirm(
                            format!("Substituir “{nome_dlg}.png”?"),
                            "Já existe uma imagem com esse nome neste jogo.",
                            "Substituir",
                            true,
                            move |ok, cx| {
                                ent2.update(cx, |this, cx| {
                                    if ok {
                                        this.save_crop_selection(true, cx);
                                    } else {
                                        this.photo_info = "Escolha de novo.".into();
                                        cx.notify();
                                    }
                                });
                            },
                        );
                        cx.notify();
                    });
                }
                Ok(r) => {
                    let casou = if r.occurrences == 1 {
                        format!("casou 1× na tela (certeza {})", fmt_comma(r.confidence))
                    } else {
                        format!("casou {}× na tela", r.occurrences)
                    };
                    entity.update(cx, |this, cx| {
                        this.photo_working = false;
                        this.photo_locked = true;
                        this.photo_saved = true;
                        this.crop_anim_task = None;
                        this.photo_info = format!(
                            "Salvo: {}.png ({}×{} px), {casou}.",
                            name, r.largura, r.altura
                        );
                        this.photo_warnings = r.warnings;
                        this.photo_good = if this.photo_warnings.is_empty() {
                            "recorte bom (único, com textura e tamanho razoável).".into()
                        } else {
                            String::new()
                        };
                        cx.notify();
                    });
                    let inv_name = name.clone();
                    model.update(cx, |m, _| {
                        let slug = m.active_game_slug();
                        m.invalidate_button_thumb(&slug, &inv_name);
                    });
                }
                Err(e) => {
                    entity.update(cx, |this, cx| {
                        this.photo_working = false;
                        this.photo_info = e;
                        cx.notify();
                    });
                }
            });
        })
        .detach();
        cx.notify();
    }

    fn save_current_rule_before_tool(&mut self, cx: &mut Context<Self>) -> Option<String> {
        let name = self.editing_name.clone()?;
        self.edit_error.clear();
        let model = cx.global::<GlobalAppModel>().0.clone();
        let ctx = model.read(cx).ctx.clone();
        match save_button_fields(&ctx, &name, &self.fields) {
            Ok(errs) if errs.is_empty() => {
                self.refresh(cx);
                Some(name)
            }
            Ok(errs) => {
                self.edit_error = format_errors_bullets(&errs);
                cx.notify();
                None
            }
            Err(e) => {
                self.edit_error = e;
                cx.notify();
                None
            }
        }
    }

    fn open_dest_modal(&mut self, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        let Some(name) = self.save_current_rule_before_tool(cx) else {
            return;
        };
        let ancora = if self.fields.get("dest_tipo").map(String::as_str) == Some("ancora") {
            self.fields
                .get("dest_ancora")
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
        } else {
            None
        };

        self.busy = true;
        let model = cx.global::<GlobalAppModel>().0.clone();
        let (ctx, main_hwnd) = {
            let m = model.read(cx);
            (m.ctx.clone(), m.main_hwnd.clone())
        };
        let (hide_fn, show_fn) = make_hide_show_hooks(&main_hwnd);
        let entity = cx.entity().clone();
        cx.spawn(async move |_, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    let cap = capture_reference_interactive(&ctx, None, hide_fn, show_fn)?;
                    let render_img = bgr_to_render_image(&cap.image);
                    Ok::<_, String>((cap.image.w, cap.image.h, cap.source, render_img))
                })
                .await;
            let () = cx.update(|cx| {
                entity.update(cx, |this, cx| {
                    this.busy = false;
                    match res {
                        Ok((w, h, origem, render_img)) => {
                            this.photo_image = render_img;
                            this.photo_size = (w.max(1), h.max(1));
                            this.photo_origin = origem;
                            this.photo_working = false;
                            this.photo_locked = false;
                            this.photo_saved = false;
                            this.photo_info = "Clique no lugar do destino.".into();
                            this.photo_warnings.clear();
                            this.photo_good.clear();
                            this.dest_name = name;
                            this.dest_ancora = ancora;
                            this.dest_point = None;
                            this.modal_kind = Some(ModalKind::Destino);
                        }
                        Err(e) => {
                            this.edit_error = e;
                        }
                    }
                    cx.notify();
                });
            });
        })
        .detach();
        cx.notify();
    }

    fn save_dest_point(&mut self, cx: &mut Context<Self>) {
        let Some(pt) = self.dest_point else {
            return;
        };
        if self.photo_locked || self.photo_working {
            return;
        }
        self.photo_working = true;
        self.photo_info = "Trabalhando…".into();
        let name = self.dest_name.clone();
        let anc = self.dest_ancora.clone();
        let model = cx.global::<GlobalAppModel>().0.clone();
        let ctx = model.read(cx).ctx.clone();
        let entity = cx.entity().clone();
        cx.spawn(async move |_, cx| {
            let res = cx
                .background_executor()
                .spawn(
                    async move { save_drag_target_from_reference(&ctx, &name, pt, anc.as_deref()) },
                )
                .await;
            let () = cx.update(|cx| {
                entity.update(cx, |this, cx| {
                    this.photo_working = false;
                    match res {
                        Ok(r) => {
                            this.photo_locked = true;
                            this.photo_saved = true;
                            this.photo_info = format!("Destino gravado {}: {}", r.como, r.destino);
                            this.photo_good = "pronto.".into();
                        }
                        Err(e) => this.photo_info = e,
                    }
                    cx.notify();
                });
            });
        })
        .detach();
        cx.notify();
    }

    fn open_calibrar_modal(&mut self, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        let Some(name) = self.save_current_rule_before_tool(cx) else {
            return;
        };
        let atraso = cx
            .global::<GlobalAppModel>()
            .0
            .read(cx)
            .cfg_f64("atraso", 3.0)
            .clamp(0.0, 30.0);
        self.cal_name = name;
        self.cal_atraso = atraso;
        self.cal_normal = None;
        self.cal_cinza = None;
        self.cal_hover = None;
        self.cal_rec = None;
        self.cal_warns.clear();
        self.cal_status.clear();
        self.cal_busy = false;
        self.cal_saved = false;
        self.modal_kind = Some(ModalKind::Calibrar);
        cx.notify();
    }

    fn measure_cal_step(&mut self, step: &'static str, cx: &mut Context<Self>) {
        if self.cal_busy {
            return;
        }
        if step != "normal" && self.cal_normal.is_none() {
            self.cal_status = "Meça primeiro o passo 1 (normal).".into();
            cx.notify();
            return;
        }
        self.cal_busy = true;
        self.cal_status = "Esperando para tirar a foto…".into();
        let name = self.cal_name.clone();
        let atraso = self.cal_atraso;
        let model = cx.global::<GlobalAppModel>().0.clone();
        let (ctx, main_hwnd) = {
            let m = model.read(cx);
            (m.ctx.clone(), m.main_hwnd.clone())
        };
        let (hide_fn, show_fn) = make_hide_show_hooks(&main_hwnd);
        let entity = cx.entity().clone();
        cx.spawn(async move |_, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    measure_saturation_step(&ctx, &name, step, Some(atraso), hide_fn, show_fn)
                })
                .await;
            let () = cx.update(|cx| {
                entity.update(cx, |this, cx| {
                    this.cal_busy = false;
                    match res {
                        Ok(sat) => {
                            this.cal_status.clear();
                            match step {
                                "normal" => {
                                    this.cal_normal = Some(sat);
                                    this.cal_cinza = None;
                                    this.cal_hover = None;
                                }
                                "cinza" => this.cal_cinza = Some(sat),
                                _ => this.cal_hover = Some(sat),
                            }
                            if let (Some(n), Some(g)) = (this.cal_normal, this.cal_cinza) {
                                let (rec, warns) = recommend_saturation_drop(n, g, this.cal_hover);
                                this.cal_rec = rec;
                                this.cal_warns = warns;
                            } else {
                                this.cal_rec = None;
                                this.cal_warns.clear();
                            }
                        }
                        Err(e) => this.cal_status = e,
                    }
                    cx.notify();
                });
            });
        })
        .detach();
        cx.notify();
    }

    fn open_stages_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.close_menus();
        self.stages_error.clear();
        self.stage_inputs = self
            .overview
            .etapas
            .iter()
            .map(|st| {
                let e = st.get("etapa").cloned().unwrap_or_default();
                let q = st.get("quando").cloned().unwrap_or_default();
                let t = st.get("timeout").cloned().unwrap_or_default();
                let ao = st
                    .get("ao_estourar")
                    .cloned()
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| "avisar".into());
                let e_in = cx.new(|cx| InputState::new(window, cx).default_value(e));
                let q_in = cx.new(|cx| InputState::new(window, cx).default_value(q));
                let t_in = cx.new(|cx| InputState::new(window, cx).default_value(t));
                (e_in, q_in, t_in, ao)
            })
            .collect();
        self.modal_kind = Some(ModalKind::Etapas);
        cx.notify();
    }

    #[allow(clippy::too_many_arguments)]
    fn render_input_with_suggestions(
        &self,
        key: &'static str,
        input: &Entity<InputState>,
        width_px: Option<f32>,
        max_w_px: Option<f32>,
        suggestions: &[String],
        append_csv: bool,
        pal: AppPalette,
        cx: &mut Context<Self>,
    ) -> Div {
        let mut inp_wrap = div().min_w_0();
        if let Some(w) = width_px {
            inp_wrap = inp_wrap.w(px(w));
        } else {
            inp_wrap = inp_wrap.flex_1();
        }
        inp_wrap = inp_wrap.child(styled_input(input, pal));

        let mut row = div().relative().flex().items_center().child(inp_wrap);
        if let Some(mw) = max_w_px {
            row = row.w_full().max_w(px(mw));
        }

        if !suggestions.is_empty() {
            row = row.child(
                div()
                    .id((key, 9999usize))
                    .h(px(34.0))
                    .px(px(8.0))
                    .bg(pal.campo)
                    .border_1()
                    .border_l_0()
                    .border_color(pal.borda)
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(10.0))
                    .text_color(pal.mudo)
                    .cursor(CursorStyle::PointingHand)
                    .hover(move |s| s.bg(pal.botao))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.more_menu_open = false;
                        this.escolha_drop_open = false;
                        this.suggest_open = if this.suggest_open == Some(key) {
                            None
                        } else {
                            Some(key)
                        };
                        cx.notify();
                    }))
                    .child("▾"),
            );
        }

        if self.suggest_open == Some(key) && !suggestions.is_empty() {
            let inp_ent = input.clone();
            let mut inner_pop = div().flex().flex_col();
            for (idx, item) in suggestions.iter().enumerate() {
                let val = item.clone();
                let inp_clone = inp_ent.clone();
                inner_pop = inner_pop.child(
                    div()
                        .id((key, idx))
                        .px(px(10.0))
                        .py(px(7.0))
                        .text_size(px(13.0))
                        .text_color(pal.texto)
                        .cursor(CursorStyle::PointingHand)
                        .hover(move |s| s.bg(pal.botao))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            let next_val = if append_csv {
                                let cur = inp_clone.read(cx).value().trim().to_string();
                                if cur.is_empty() {
                                    val.clone()
                                } else if cur.split([',', ';']).any(|p| p.trim() == val.as_str()) {
                                    cur
                                } else {
                                    format!("{cur}, {val}")
                                }
                            } else {
                                val.clone()
                            };
                            inp_clone.update(cx, |i, cx| i.set_value(next_val.clone(), window, cx));
                            this.fields.insert(key.to_string(), next_val);
                            this.suggest_open = None;
                            cx.notify();
                        }))
                        .child(item.clone()),
                );
            }
            let pop = div()
                .min_w(px(180.0))
                .max_w(px(280.0))
                .max_h(px(200.0))
                .bg(pal.cartao)
                .border_1()
                .border_color(pal.borda)
                .p(px(4.0))
                .overflow_hidden()
                .flex()
                .flex_col()
                .child(inner_pop.flex_1().min_h_0().overflow_y_scrollbar());
            row = row.child(div().absolute().top_full().left_0().mt(px(4.0)).child(
                deferred_dropdown_with_shadow(false, pal.menu_shadow(), pop.into_any_element()),
            ));
        }
        row
    }
}

impl Render for BotoesPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let vp = window.viewport_size();
        let model = cx.global::<GlobalAppModel>().0.clone();
        let (pal, parado, game_seq, dismiss_seq) = {
            let m = model.read(cx);
            (
                AppPalette::for_tema(m.tema()),
                !m.run_status.running,
                m.game_changed_seq,
                m.dismiss_menus_seq,
            )
        };

        if game_seq != self.last_game_seq {
            self.last_game_seq = game_seq;
            self.editing_name = None;
            self.close_menus();
            self.refresh(cx);
        }
        if dismiss_seq != self.last_dismiss_seq {
            self.last_dismiss_seq = dismiss_seq;
            self.close_menus();
        }

        // ---- Mais ▾ dropdown (exact 7 items matching v0.42.3)
        let mut mais_wrap = div().relative().child(
            btn(
                "bot-mais-btn",
                "Mais ▾",
                BtnVariant::Default,
                BtnSize::Normal,
                false,
                pal,
            )
            .h(px(36.0))
            .on_click(cx.listener(|this, _, _, cx| {
                cx.stop_propagation();
                this.escolha_drop_open = false;
                this.suggest_open = None;
                this.more_menu_open = !this.more_menu_open;
                cx.notify();
            })),
        );
        if self.more_menu_open {
            let can_undo = self.overview.pode_desfazer;
            let can_redo = self.overview.pode_refazer;
            let menu_item = |id: &'static str, label: &'static str| {
                div()
                    .id(id)
                    .px(px(12.0))
                    .py(px(9.0))
                    .text_size(px(13.0))
                    .text_color(pal.texto)
                    .cursor(CursorStyle::PointingHand)
                    .hover(move |s| s.bg(pal.botao))
                    .child(label)
            };
            let menu = div()
                .min_w(px(210.0))
                .p(px(4.0))
                .bg(pal.cartao)
                .border_1()
                .border_color(pal.borda)
                .flex()
                .flex_col()
                .child(
                    menu_item("bot-m-val", "Validar").on_click(cx.listener(|this, _, _, cx| {
                        this.close_menus();
                        this.refresh(cx);
                        this.modal_kind = Some(ModalKind::Validar);
                        cx.notify();
                    })),
                )
                .child(
                    menu_item("bot-m-vis", "Testar visão…").on_click(cx.listener(
                        |this, _, _, cx| {
                            this.open_vision_test(cx);
                        },
                    )),
                )
                .child(
                    menu_item("bot-m-ocr", "Testar texto (OCR)…").on_click(cx.listener(
                        |this, _, window, cx| {
                            this.open_ocr_modal(window, cx);
                        },
                    )),
                )
                .child(
                    menu_item("bot-m-etapas", "Etapas do jogo…").on_click(cx.listener(
                        |this, _, window, cx| {
                            this.open_stages_modal(window, cx);
                        },
                    )),
                )
                .child(
                    menu_item("bot-m-folder", "Abrir pasta das imagens").on_click(cx.listener(
                        |this, _, _, cx| {
                            this.close_menus();
                            let model = cx.global::<GlobalAppModel>().0.clone();
                            let ctx = model.read(cx).ctx.clone();
                            if let Err(e) = open_buttons_folder(&ctx) {
                                model.update(cx, |m, _| m.add_log(&e));
                            }
                            cx.notify();
                        },
                    )),
                )
                .child(
                    div()
                        .id("bot-m-undo")
                        .px(px(12.0))
                        .py(px(9.0))
                        .text_size(px(13.0))
                        .text_color(if can_undo { pal.texto } else { pal.mudo })
                        .when(!can_undo, |d| d.opacity(0.6))
                        .when(can_undo, |d| {
                            d.cursor(CursorStyle::PointingHand)
                                .hover(move |s| s.bg(pal.botao))
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.close_menus();
                                    let model = cx.global::<GlobalAppModel>().0.clone();
                                    let ctx = model.read(cx).ctx.clone();
                                    match undo_buttons_edit(&ctx) {
                                        Ok(true) => {
                                            this.refresh(cx);
                                            if let Some(name) = this.editing_name.clone() {
                                                this.open_editor(&name, window, cx);
                                            }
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
                )
                .child(
                    div()
                        .id("bot-m-redo")
                        .px(px(12.0))
                        .py(px(9.0))
                        .text_size(px(13.0))
                        .text_color(if can_redo { pal.texto } else { pal.mudo })
                        .when(!can_redo, |d| d.opacity(0.6))
                        .when(can_redo, |d| {
                            d.cursor(CursorStyle::PointingHand)
                                .hover(move |s| s.bg(pal.botao))
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.close_menus();
                                    let model = cx.global::<GlobalAppModel>().0.clone();
                                    let ctx = model.read(cx).ctx.clone();
                                    match redo_buttons(&ctx) {
                                        Ok(true) => {
                                            this.refresh(cx);
                                            if let Some(name) = this.editing_name.clone() {
                                                this.open_editor(&name, window, cx);
                                            }
                                            model.update(cx, |m, _| {
                                                m.add_log("Alteração em Botões refeita.");
                                            });
                                        }
                                        Ok(false) => {}
                                        Err(e) => model.update(cx, |m, _| m.add_log(&e)),
                                    }
                                    cx.notify();
                                }))
                        })
                        .child("Refazer"),
                );

            mais_wrap = mais_wrap.child(div().absolute().top_full().right_0().mt(px(4.0)).child(
                deferred_dropdown_with_shadow(true, pal.menu_shadow(), menu.into_any_element()),
            ));
        }

        // ---- Header (.cfg-topo + .bdir + .bferr)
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
                    .items_center()
                    .gap(px(10.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .pr(px(12.0))
                            .mr(px(2.0))
                            .border_r_1()
                            .border_color(pal.borda)
                            .child(
                                btn(
                                    "bot-mapa",
                                    "Mapa",
                                    BtnVariant::Default,
                                    BtnSize::Normal,
                                    !parado || self.busy,
                                    pal,
                                )
                                .h(px(36.0))
                                .on_click(cx.listener(|this, _, _, cx| this.open_rule_map(cx))),
                            )
                            .child(
                                btn(
                                    "bot-crop",
                                    "Recortar novo botão",
                                    BtnVariant::Primary,
                                    BtnSize::Normal,
                                    !parado || self.busy,
                                    pal,
                                )
                                .h(px(36.0))
                                .on_click(cx.listener(|this, _, _, cx| this.open_crop_modal(cx))),
                            ),
                    )
                    .child(mais_wrap),
            );

        let mut content = div()
            .w_full()
            .min_w_0()
            .px(px(32.0))
            .py(px(28.0))
            .flex()
            .flex_col()
            .gap(px(16.0))
            .child(header);

        if self.editing_name.is_none() {
            let sub_txt = if let Some(ref err) = self.overview.erro {
                format!("⚠ {err}")
            } else {
                let n = self.overview.botoes.len();
                format!(
                    "Jogo: {} · {n} {} · pasta {}",
                    self.overview.jogo_nome,
                    if n == 1 { "botão" } else { "botões" },
                    self.overview.pasta_relativa,
                )
            };
            content = content.child(
                div()
                    .text_size(px(12.0))
                    .text_color(pal.mudo)
                    .child(sub_txt),
            );
        }

        if let Some(editing) = self.editing_name.clone() {
            let slug = self.overview.jogo.clone();
            let item_info = self
                .overview
                .botoes
                .iter()
                .find(|b| b.nome == editing)
                .cloned();
            let has_image = item_info.as_ref().is_some_and(|b| b.tem_imagem);
            let tem_regra = item_info.as_ref().is_some_and(|b| b.tem_regra);
            let thumb = if has_image {
                model.update(cx, |m, _| m.button_thumb(&slug, &editing))
            } else {
                None
            };
            let img_line = if let Some(ref info) = item_info
                && info.tem_imagem
            {
                if let (Some(w), Some(h)) = (info.largura, info.altura) {
                    format!("{editing}.png · {w} × {h} px")
                } else {
                    format!("{editing}.png")
                }
            } else {
                "⚠ Não há imagem com esse nome na pasta de botões.".to_string()
            };

            let other_buttons: Vec<String> = self
                .overview
                .botoes
                .iter()
                .map(|b| b.nome.clone())
                .filter(|n| n != &editing)
                .collect();
            let stage_names: Vec<String> = self
                .overview
                .etapas
                .iter()
                .filter_map(|s| s.get("etapa").cloned())
                .filter(|s| !s.trim().is_empty())
                .collect();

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
                    .map_or("nenhum", String::as_str),
            );
            let ao_ver_cur =
                AoVerOpt::from_str(self.fields.get("ao_ver").map_or("avisar", String::as_str));
            let reiniciar_on = self.fields.get("reiniciar_loop").map(String::as_str) == Some("1");
            let conf_cinza_on = self.fields.get("confirmar_cinza").map(String::as_str) == Some("1");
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

            // "Escolher UM entre vários" as 260px dropdown (matches select.campo.largo { width: 260px })
            let escolha_label = match escolha_cur.as_str() {
                "primeiro" => "primeiro",
                "ultimo" => "último",
                "aleatorio" => "aleatório",
                _ => "—",
            };
            let mut escolha_select = div().relative().w_full().max_w(px(360.0)).child(
                div()
                    .id("bot-ed-esc-sel")
                    .w_full()
                    .max_w(px(360.0))
                    .h(px(34.0))
                    .px(px(12.0))
                    .bg(pal.campo)
                    .border_1()
                    .border_color(pal.borda)
                    .flex()
                    .items_center()
                    .justify_between()
                    .text_size(px(13.0))
                    .text_color(pal.texto)
                    .cursor(CursorStyle::PointingHand)
                    .on_click(cx.listener(|this, _, _, cx| {
                        cx.stop_propagation();
                        this.more_menu_open = false;
                        this.suggest_open = None;
                        this.escolha_drop_open = !this.escolha_drop_open;
                        cx.notify();
                    }))
                    .child(escolha_label)
                    .child(div().text_size(px(10.0)).text_color(pal.mudo).child("▾")),
            );
            if self.escolha_drop_open {
                let opts = [
                    ("", "—"),
                    ("primeiro", "primeiro"),
                    ("ultimo", "último"),
                    ("aleatorio", "aleatório"),
                ];
                let mut pop = div()
                    .w(px(260.0))
                    .p(px(4.0))
                    .bg(pal.cartao)
                    .border_1()
                    .border_color(pal.borda)
                    .flex()
                    .flex_col();
                for (idx, (val, lbl)) in opts.into_iter().enumerate() {
                    pop = pop.child(
                        div()
                            .id(("bot-ed-esc-opt", idx))
                            .px(px(10.0))
                            .py(px(7.0))
                            .text_size(px(13.0))
                            .text_color(pal.texto)
                            .cursor(CursorStyle::PointingHand)
                            .hover(move |s| s.bg(pal.botao))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.fields.insert("escolha".into(), val.to_string());
                                this.escolha_drop_open = false;
                                cx.notify();
                            }))
                            .child(lbl),
                    );
                }
                escolha_select =
                    escolha_select.child(div().absolute().top_full().left_0().mt(px(4.0)).child(
                        deferred_dropdown_with_shadow(
                            false,
                            pal.menu_shadow(),
                            pop.into_any_element(),
                        ),
                    ));
            }

            let mut cab_meta = div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(
                    div()
                        .mb(px(2.0))
                        .text_size(px(17.0))
                        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                        .text_color(pal.texto)
                        .child(editing.clone()),
                )
                .child(
                    div()
                        .text_size(px(12.0))
                        .text_color(pal.mudo)
                        .child(img_line),
                );
            if !tem_regra {
                cab_meta = cab_meta.child(
                    div()
                        .text_size(px(12.0))
                        .text_color(pal.mudo)
                        .child("Este botão ainda não tem regra: configure e salve."),
                );
            }

            let mut editor_col = div()
                .w_full()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(14.0))
                .child(
                    div().flex().child(
                        btn(
                            "bot-ed-back",
                            "← Botões",
                            BtnVariant::Subtle,
                            BtnSize::Normal,
                            false,
                            pal,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.editing_name = None;
                            this.close_menus();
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
                        .child(cab_meta),
                )
                .child(
                    card_box(pal)
                        .child(section_heading("O que fazer", None, pal))
                        .child(form_row(
                            "Ação",
                            None,
                            seg_acao.flex_wrap().into_any_element(),
                            pal,
                        ))
                        .child(
                            div()
                                .mt(px(8.0))
                                .ml(px(206.0))
                                .text_size(px(11.5))
                                .text_color(pal.mudo)
                                .child(acao_cur.desc()),
                        ),
                )
                .child(
                    card_box(pal)
                        .child(section_heading("Quando e quanto", None, pal))
                        .child(form_row(
                            "Clicar sozinho",
                            Some("“sim” = clica assim que aparece, até durante a reprodução."),
                            seg_auto.flex_wrap().into_any_element(),
                            pal,
                        ))
                        .child(form_row(
                            "Vezes por partida",
                            Some("0 = quantas vezes aparecer."),
                            div()
                                .w(px(64.0))
                                .child(styled_input(&self.vezes_in, pal))
                                .into_any_element(),
                            pal,
                        ))
                        .child(form_row(
                            "Intervalo mínimo",
                            Some("Vazio = usa o padrão. Ex.: 2 para clicar no máximo a cada 2 s."),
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
                        .child(form_row(
                            "Deslocar o clique",
                            Some("Mexe o ponto do clique em relação ao centro do botão (px)."),
                            div()
                                .flex()
                                .flex_wrap()
                                .items_center()
                                .gap(px(8.0))
                                .child(div().w(px(90.0)).child(styled_input(&self.off_x_in, pal)))
                                .child(div().text_size(px(12.0)).text_color(pal.mudo).child("×"))
                                .child(div().w(px(90.0)).child(styled_input(&self.off_y_in, pal)))
                                .into_any_element(),
                            pal,
                        ))
                        .child(form_row(
                            "Reinicia o ciclo",
                            Some("Ex.: o botão “Jogar novamente”."),
                            sw_reiniciar.into_any_element(),
                            pal,
                        ))
                        .child(form_row(
                            "Escolher UM entre vários",
                            Some("Para 3 cartas parecidas: clica em uma só por aparição."),
                            escolha_select.into_any_element(),
                            pal,
                        ))
                        .child(form_row(
                            "Grupo da escolha",
                            Some("Botões diferentes com o mesmo grupo disputam a mesma escolha."),
                            div()
                                .w(px(64.0))
                                .child(styled_input(&self.grupo_in, pal))
                                .into_any_element(),
                            pal,
                        )),
                )
                .child(
                    card_box(pal)
                        .child(section_heading("Condições", None, pal))
                        .child(form_row(
                            "Só se estiver à vista",
                            Some("Nomes de outros botões, separados por vírgula."),
                            self.render_input_with_suggestions(
                                "requer",
                                &self.requer_in,
                                None,
                                Some(360.0),
                                &other_buttons,
                                true,
                                pal,
                                cx,
                            )
                            .into_any_element(),
                            pal,
                        ))
                        .child(form_row(
                            "Ignorar se estiver à vista",
                            None,
                            self.render_input_with_suggestions(
                                "ignorar_se",
                                &self.ignorar_in,
                                None,
                                Some(360.0),
                                &other_buttons,
                                true,
                                pal,
                                cx,
                            )
                            .into_any_element(),
                            pal,
                        ))
                        .child(form_row(
                            "Só nesta etapa do jogo",
                            Some("Etapas definidas em “Etapas do jogo”."),
                            self.render_input_with_suggestions(
                                "etapa",
                                &self.etapa_in,
                                Some(64.0),
                                None,
                                &stage_names,
                                false,
                                pal,
                                cx,
                            )
                            .into_any_element(),
                            pal,
                        )),
                );

            if acao_cur == AcaoOpt::Arrastar {
                let ent_dt = cx.entity().clone();
                let seg_dest = segmented_buttons(
                    "bot-ed-dt",
                    &[
                        (DestTipoOpt::Nenhum, "nenhum"),
                        (DestTipoOpt::Fixo, "fixo"),
                        (DestTipoOpt::Janela, "fração da janela"),
                        (DestTipoOpt::Ancora, "âncora"),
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
                    .child(section_heading(
                        "Arrastar e soltar",
                        Some("Para onde levar o botão (ex.: colocar uma torre)."),
                        pal,
                    ))
                    .child(form_row(
                        "Tipo de destino",
                        Some("fração da janela = acompanha a janela; âncora = acompanha a câmera; fixo = ponto da tela."),
                        seg_dest.flex_wrap().into_any_element(),
                        pal,
                    ));

                let dest_ctrl = match dest_cur {
                    DestTipoOpt::Nenhum => div().into_any_element(),
                    DestTipoOpt::Fixo => div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap(px(8.0))
                        .child(div().w(px(90.0)).child(styled_input(&self.dest_x_in, pal)))
                        .child(div().text_size(px(12.0)).text_color(pal.mudo).child(","))
                        .child(div().w(px(90.0)).child(styled_input(&self.dest_y_in, pal)))
                        .into_any_element(),
                    DestTipoOpt::Janela => div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap(px(8.0))
                        .child(div().w(px(90.0)).child(styled_input(&self.dest_fx_in, pal)))
                        .child(div().text_size(px(12.0)).text_color(pal.mudo).child(","))
                        .child(div().w(px(90.0)).child(styled_input(&self.dest_fy_in, pal)))
                        .child(
                            div()
                                .text_size(px(12.0))
                                .text_color(pal.mudo)
                                .child("(0 a 1: 0.5 = meio)"),
                        )
                        .into_any_element(),
                    DestTipoOpt::Ancora => div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap(px(8.0))
                        .child(self.render_input_with_suggestions(
                            "dest_ancora",
                            &self.dest_ancora_in,
                            Some(90.0),
                            None,
                            &other_buttons,
                            false,
                            pal,
                            cx,
                        ))
                        .child(
                            div()
                                .text_size(px(12.0))
                                .text_color(pal.mudo)
                                .child("desloca"),
                        )
                        .child(div().w(px(90.0)).child(styled_input(&self.dest_dx_in, pal)))
                        .child(div().text_size(px(12.0)).text_color(pal.mudo).child(","))
                        .child(div().w(px(90.0)).child(styled_input(&self.dest_dy_in, pal)))
                        .into_any_element(),
                };
                drag_card = drag_card
                    .child(form_row("Destino", None, dest_ctrl, pal))
                    .child(form_row(
                        "Confirmar que ficou cinza",
                        Some("Depois de arrastar, confere se o botão escureceu."),
                        toggle_switch("bot-ed-conf-cinza", conf_cinza_on, false, pal, {
                            let ent_cc = cx.entity().clone();
                            move |next, _, cx| {
                                ent_cc.update(cx, |this, cx| {
                                    this.fields.insert(
                                        "confirmar_cinza".into(),
                                        if next { "1" } else { "0" }.into(),
                                    );
                                    cx.notify();
                                });
                            }
                        })
                        .into_any_element(),
                        pal,
                    ))
                    .child(form_row(
                        "Queda de saturação",
                        Some("Cinza = cor caiu para esta fração (0.5 = metade)."),
                        div()
                            .w(px(64.0))
                            .child(styled_input(&self.queda_in, pal))
                            .into_any_element(),
                        pal,
                    ))
                    .child(form_row(
                        "Tentativas",
                        None,
                        div()
                            .w(px(64.0))
                            .child(styled_input(&self.tentativas_in, pal))
                            .into_any_element(),
                        pal,
                    ))
                    .child(form_row(
                        "Esperar antes de conferir",
                        Some("Em segundos."),
                        div()
                            .w(px(64.0))
                            .child(styled_input(&self.espera_conf_in, pal))
                            .into_any_element(),
                        pal,
                    ))
                    .child(
                        div()
                            .flex()
                            .gap(px(12.0))
                            .child(
                                btn(
                                    "bot-ed-pick-dest",
                                    "Definir destino clicando na tela",
                                    BtnVariant::Primary,
                                    BtnSize::Normal,
                                    !parado || !has_image || self.busy,
                                    pal,
                                )
                                .on_click(cx.listener(|this, _, _, cx| this.open_dest_modal(cx))),
                            )
                            .child(
                                btn(
                                    "bot-ed-cal-cinza",
                                    "Calibrar cinza",
                                    BtnVariant::Default,
                                    BtnSize::Normal,
                                    !parado || !has_image || self.busy,
                                    pal,
                                )
                                .on_click(cx.listener(
                                    |this, _, _, cx| {
                                        this.open_calibrar_modal(cx);
                                    },
                                )),
                            ),
                    );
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
                    .child(section_heading("Tela de erro", None, pal))
                    .child(form_row(
                        "Ao ver esta tela",
                        Some("parar = encerra · reconectar = recomeça a partida (até 5 vezes em 10 min)."),
                        seg_av.flex_wrap().into_any_element(),
                        pal,
                    ));
                if ao_ver_cur == AoVerOpt::Reconectar {
                    err_card = err_card.child(form_row(
                        "Reconectar com o botão",
                        Some("Opcional: o botão (regra “clicar”) que reconecta ou fecha o aviso."),
                        self.render_input_with_suggestions(
                            "reconectar_com",
                            &self.reconectar_in,
                            Some(64.0),
                            None,
                            &other_buttons,
                            false,
                            pal,
                            cx,
                        )
                        .into_any_element(),
                        pal,
                    ));
                }
                editor_col = editor_col.child(err_card);
            }

            if !self.edit_error.is_empty() {
                editor_col = editor_col.child(error_field_banner(self.edit_error.clone(), pal));
            }

            let mut bottom_bar = div()
                .flex()
                .items_center()
                .gap(px(10.0))
                .pb(px(20.0))
                .child(
                    btn(
                        "bot-ed-save",
                        "Salvar regra",
                        BtnVariant::Primary,
                        BtnSize::Normal,
                        false,
                        pal,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        let Some(name) = this.editing_name.clone() else {
                            return;
                        };
                        this.edit_error.clear();
                        let model = cx.global::<GlobalAppModel>().0.clone();
                        let ctx = model.read(cx).ctx.clone();
                        match save_button_fields(&ctx, &name, &this.fields) {
                            Ok(errs) if errs.is_empty() => {
                                this.editing_name = None;
                                this.refresh(cx);
                            }
                            Ok(errs) => {
                                this.edit_error = format_errors_bullets(&errs);
                            }
                            Err(e) => this.edit_error = e,
                        }
                        cx.notify();
                    })),
                );
            if tem_regra {
                let name_del = editing.clone();
                bottom_bar = bottom_bar.child(
                    btn(
                        "bot-ed-del",
                        "Remover regra",
                        BtnVariant::Subtle,
                        BtnSize::Normal,
                        false,
                        pal,
                    )
                    .on_click(cx.listener(move |_, _, _, cx| {
                        let model = cx.global::<GlobalAppModel>().0.clone();
                        let page_ent = cx.entity().clone();
                        let n = name_del.clone();
                        model.update(cx, |m, cx| {
                            let n2 = n.clone();
                            m.ask_confirm(
                                format!("Remover a regra de “{n}”?"),
                                "A imagem continua na pasta.",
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
                );
            }
            editor_col = editor_col.child(bottom_bar);
            content = content.child(editor_col);
        } else if self.overview.botoes.is_empty() {
            content = content.child(
                div()
                    .w_full()
                    .min_w_0()
                    .text_size(px(12.0))
                    .text_color(pal.mudo)
                    .child("Nenhum botão ainda. Clique em “Recortar novo botão” para criar o primeiro a partir da tela do jogo (ou coloque PNGs em “Abrir pasta das imagens”, no menu Mais)."),
            );
        } else {
            let slug = self.overview.jogo.clone();
            let mut cached_thumbs: Vec<Option<Option<Arc<RenderImage>>>> =
                Vec::with_capacity(self.overview.botoes.len());
            {
                let m = model.read(cx);
                for b in &self.overview.botoes {
                    if b.tem_imagem {
                        let hit = m
                            .button_thumbs
                            .iter()
                            .find(|((s, n), _)| s == &slug && n == &b.nome)
                            .map(|(_, v)| v.clone());
                        cached_thumbs.push(hit);
                    } else {
                        cached_thumbs.push(Some(None));
                    }
                }
            }
            let mut list = div().w_full().min_w_0().flex().flex_col().gap(px(16.0));
            for (idx, b) in self.overview.botoes.iter().enumerate() {
                let thumb = match cached_thumbs[idx].take() {
                    Some(v) => v,
                    None => model.update(cx, |m, _| m.button_thumb(&slug, &b.nome)),
                };
                let bname = b.nome.clone();
                let mut resumo = b.resumo.clone();
                if !b.tem_imagem && b.tem_regra {
                    resumo.push_str(" · ⚠ falta a imagem");
                }
                list = list.child(
                    div()
                        .w_full()
                        .min_w_0()
                        .flex()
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
                                .flex_shrink_0()
                                .text_size(px(13.0))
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
                            div().flex_shrink_0().ml_auto().child(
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
                        ),
                );
            }
            content = content.child(list);
        }

        let mut root = div()
            .w_full()
            .min_w_0()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    if this.more_menu_open
                        || this.escolha_drop_open
                        || this.suggest_open.is_some()
                        || this.stage_drop_open.is_some()
                    {
                        this.close_menus();
                        cx.notify();
                    }
                }),
            )
            .child(content);

        if self.modal_kind != self.last_modal_kind {
            self.last_modal_kind = self.modal_kind;
            if let Some(mk) = self.modal_kind {
                if mk == ModalKind::Ocr {
                    self.ocr_words_in.update(cx, |i, cx| i.focus(window, cx));
                } else {
                    self.modal_focus.focus(window, cx);
                }
            }
        }
        if let Some(mk) = self.modal_kind {
            let max_mw = (vp.width - px(32.0)).max(px(300.0));
            let max_mh = (vp.height - px(32.0)).max(px(240.0));
            let is_modal_fundo = matches!(
                mk,
                ModalKind::Visao | ModalKind::Ocr | ModalKind::Etapas | ModalKind::Validar
            );
            let backdrop_alpha = if is_modal_fundo {
                0x0000_0080
            } else {
                0x0000_008c
            };
            let backdrop_close: Option<Box<dyn Fn(&mut Window, &mut App) + 'static>> = match mk {
                ModalKind::Validar | ModalKind::Visao | ModalKind::Ocr => {
                    let ent = cx.entity().clone();
                    Some(Box::new(move |_, cx| {
                        ent.update(cx, |this, cx| {
                            this.modal_kind = None;
                            this.last_modal_kind = None;
                            cx.notify();
                        });
                    }))
                }
                _ => None,
            };

            let dialog = match mk {
                ModalKind::Mapa => {
                    if let Some(ref map) = self.map_result {
                        render_rule_map_dialog(
                            "bot-map-close",
                            map,
                            self.map_image.as_ref(),
                            vp,
                            pal,
                            cx.listener(|this, _, _, cx| {
                                this.modal_kind = None;
                                this.last_modal_kind = None;
                                cx.notify();
                            }),
                        )
                    } else {
                        div()
                    }
                }
                ModalKind::Visao => {
                    let vis_w = px(960.0).min(max_mw);
                    let mut body = div()
                        .flex_1()
                        .min_h_0()
                        .pr(px(2.0))
                        .overflow_y_scrollbar()
                        .flex()
                        .flex_col();

                    if self.visao_loading {
                        body = body.child(
                            div()
                                .my(px(12.0))
                                .text_size(px(12.0))
                                .text_color(pal.mudo)
                                .child("Tirando uma foto da janela e procurando os botões…"),
                        );
                    } else if !self.visao_error.is_empty() {
                        body = body.child(
                            div()
                                .my(px(13.0))
                                .text_size(px(13.0))
                                .text_color(pal.aviso)
                                .child(self.visao_error.clone()),
                        );
                    } else if let Some(ref r) = self.visao_result {
                        let escala_txt = r.escala.map_or_else(String::new, |e| {
                            format!(" Escala dos botões: {}%.", (e * 100.0).round() as i64)
                        });
                        body = body.child(
                            div()
                                .my(px(12.0))
                                .text_size(px(12.0))
                                .text_color(pal.mudo)
                                .child(format!(
                                    "Foto: {}, {}×{}. Levou {} ms.{escala_txt} Confiança mínima: {}.",
                                    r.origem,
                                    r.largura,
                                    r.altura,
                                    r.ms,
                                    fmt_g(r.confianca),
                                )),
                        );
                        if let Some(ref im) = self.visao_image {
                            let max_img_h = vp.height * 0.42;
                            body = body.child(
                                div()
                                    .w_full()
                                    .mt(px(8.0))
                                    .mb(px(12.0))
                                    .rounded(px(6.0))
                                    .bg(pal.campo)
                                    .border_1()
                                    .border_color(pal.borda)
                                    .overflow_hidden()
                                    .child(
                                        img(im.clone())
                                            .w_full()
                                            .max_h(max_img_h)
                                            .object_fit(gpui_kit::ObjectFit::Contain),
                                    ),
                            );
                        }
                        if r.achados.is_empty() {
                            body = body.child(
                                div()
                                    .my(px(13.0))
                                    .text_size(px(13.0))
                                    .text_color(pal.aviso)
                                    .child("Nenhum botão foi achado."),
                            );
                        } else {
                            let mut list = div().flex().flex_col().gap(px(6.0));
                            for a in &r.achados {
                                list = list.child(
                                    div().text_size(px(13.0)).text_color(pal.ok).child(format!(
                                        "✔ {} — confiança {} em ({}, {})",
                                        a.nome,
                                        fmt_g(a.confianca),
                                        a.x,
                                        a.y
                                    )),
                                );
                            }
                            body = body.child(
                                div()
                                    .mt(px(8.0))
                                    .mb(px(14.0))
                                    .max_h(vp.height * 0.50)
                                    .flex()
                                    .flex_col()
                                    .child(
                                        list.id("bot-vis-list")
                                            .flex_1()
                                            .min_h_0()
                                            .overflow_y_scrollbar(),
                                    ),
                            );
                        }
                        if !r.nao_achados.is_empty() {
                            body = body.child(
                                div()
                                    .my(px(12.0))
                                    .text_size(px(12.0))
                                    .text_color(pal.mudo)
                                    .child(format!("Não achados: {}", r.nao_achados.join(", "))),
                            );
                        }
                        if !r.ignorados.is_empty() {
                            body = body.child(
                                div()
                                    .my(px(13.0))
                                    .text_size(px(13.0))
                                    .text_color(pal.aviso)
                                    .child(format!(
                                        "Imagens que não consegui ler (salve como PNG): {}",
                                        r.ignorados.join("; ")
                                    )),
                            );
                        }
                    }

                    div()
                        .w(vis_w)
                        .max_w(max_mw)
                        .max_h(max_mh)
                        .rounded(px(10.0))
                        .shadow(AppPalette::modal_shadow())
                        .bg(pal.cartao)
                        .px(px(22.0))
                        .py(px(20.0))
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .mb(px(10.0))
                                .text_size(px(16.0))
                                .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                .text_color(pal.texto)
                                .child("Testar visão"),
                        )
                        .child(body)
                        .child(
                            div().flex().justify_end().pt(px(10.0)).child(
                                btn(
                                    "bot-vis-close",
                                    "Fechar",
                                    BtnVariant::Primary,
                                    BtnSize::Normal,
                                    false,
                                    pal,
                                )
                                .on_click(cx.listener(
                                    |this, _, _, cx| {
                                        this.modal_kind = None;
                                        this.last_modal_kind = None;
                                        cx.notify();
                                    },
                                )),
                            ),
                        )
                }
                ModalKind::Ocr => {
                    let ocr_w = px(960.0).min(max_mw);
                    let mut body = div()
                        .flex_1()
                        .min_h_0()
                        .pr(px(2.0))
                        .overflow_y_scrollbar()
                        .flex()
                        .flex_col();

                    if self.ocr_loading {
                        body = body.child(
                            div()
                                .my(px(12.0))
                                .text_size(px(12.0))
                                .text_color(pal.mudo)
                                .child("Lendo o texto da janela…"),
                        );
                    } else if !self.ocr_error.is_empty() {
                        body = body.child(
                            div()
                                .my(px(13.0))
                                .text_size(px(13.0))
                                .text_color(pal.aviso)
                                .child(self.ocr_error.clone()),
                        );
                    } else if let Some(ref r) = self.ocr_result {
                        body = body.child(
                            div()
                                .my(px(12.0))
                                .text_size(px(12.0))
                                .text_color(pal.mudo)
                                .child(format!(
                                    "Foto: {}, {}×{}. Levou {} ms.",
                                    r.origem, r.largura, r.altura, r.ms
                                )),
                        );
                        if let Some(ref im) = self.ocr_image {
                            let max_img_h = vp.height * 0.42;
                            body = body.child(
                                div()
                                    .w_full()
                                    .mt(px(8.0))
                                    .mb(px(12.0))
                                    .rounded(px(6.0))
                                    .bg(pal.campo)
                                    .border_1()
                                    .border_color(pal.borda)
                                    .overflow_hidden()
                                    .child(
                                        img(im.clone())
                                            .w_full()
                                            .max_h(max_img_h)
                                            .object_fit(gpui_kit::ObjectFit::Contain),
                                    ),
                            );
                        }
                        if r.achados.is_empty() {
                            body = body.child(
                                div()
                                    .my(px(13.0))
                                    .text_size(px(13.0))
                                    .text_color(pal.aviso)
                                    .child("Nenhum texto foi achado."),
                            );
                        } else {
                            let mut list = div().flex().flex_col().gap(px(6.0));
                            for a in &r.achados {
                                list = list.child(
                                    div()
                                        .text_size(px(13.0))
                                        .text_color(pal.ok)
                                        .child(format!("✔ “{}” em ({}, {})", a.nome, a.x, a.y)),
                                );
                            }
                            body = body.child(
                                div()
                                    .mt(px(8.0))
                                    .mb(px(14.0))
                                    .max_h(vp.height * 0.50)
                                    .flex()
                                    .flex_col()
                                    .child(
                                        list.id("bot-ocr-list")
                                            .flex_1()
                                            .min_h_0()
                                            .overflow_y_scrollbar(),
                                    ),
                            );
                        }
                        if !r.nao_achados.is_empty() {
                            body = body.child(
                                div()
                                    .my(px(12.0))
                                    .text_size(px(12.0))
                                    .text_color(pal.mudo)
                                    .child(format!("Não achados: {}", r.nao_achados.join(", "))),
                            );
                        }
                        let tri = if self.ocr_lidas_open { "▾" } else { "▸" };
                        let mut details = div().my(px(8.0)).flex().flex_col().gap(px(6.0)).child(
                            div()
                                .id("bot-ocr-lidas-toggle")
                                .text_size(px(13.0))
                                .text_color(pal.texto)
                                .cursor(CursorStyle::PointingHand)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.ocr_lidas_open = !this.ocr_lidas_open;
                                    cx.notify();
                                }))
                                .child(format!("{tri} Palavras que o OCR leu ({})", r.lidas.len())),
                        );
                        if self.ocr_lidas_open {
                            let txt = if r.lidas.is_empty() {
                                "(nenhuma)".to_string()
                            } else {
                                r.lidas.join(", ")
                            };
                            details = details
                                .child(div().text_size(px(12.0)).text_color(pal.mudo).child(txt));
                        }
                        body = body.child(details);
                    } else {
                        body = body.child(
                            div()
                                .my(px(12.0))
                                .text_size(px(12.0))
                                .text_color(pal.mudo)
                                .child("Digite o texto que aparece num botão (vários separados por vírgula) e clique em Procurar. A leitura usa o OCR do próprio Windows."),
                        );
                    }

                    let ocr_inp = set_input_height(
                        styled_input(&self.ocr_words_in, pal)
                            .rounded(px(6.0))
                            .px(px(10.0)),
                        px(34.0),
                    );
                    div()
                        .w(ocr_w)
                        .max_w(max_mw)
                        .max_h(max_mh)
                        .rounded(px(10.0))
                        .shadow(AppPalette::modal_shadow())
                        .bg(pal.cartao)
                        .px(px(22.0))
                        .py(px(20.0))
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .mb(px(10.0))
                                .text_size(px(16.0))
                                .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                .text_color(pal.texto)
                                .child("Testar texto (OCR)"),
                        )
                        .child(div().w_full().mb(px(8.0)).child(ocr_inp))
                        .child(body)
                        .child(
                            div()
                                .flex()
                                .justify_end()
                                .gap(px(8.0))
                                .pt(px(10.0))
                                .child(
                                    btn(
                                        "bot-ocr-run",
                                        "Procurar",
                                        BtnVariant::Primary,
                                        BtnSize::Normal,
                                        self.ocr_loading,
                                        pal,
                                    )
                                    .on_click(cx.listener(
                                        |this, _, _, cx| {
                                            this.run_ocr_search(cx);
                                        },
                                    )),
                                )
                                .child(
                                    btn(
                                        "bot-ocr-close",
                                        "Fechar",
                                        BtnVariant::Subtle,
                                        BtnSize::Normal,
                                        false,
                                        pal,
                                    )
                                    .on_click(cx.listener(
                                        |this, _, _, cx| {
                                            this.modal_kind = None;
                                            this.last_modal_kind = None;
                                            cx.notify();
                                        },
                                    )),
                                ),
                        )
                }
                ModalKind::Recortar | ModalKind::Destino => {
                    let is_crop = mk == ModalKind::Recortar;
                    let ph_w = (vp.width * 0.94).min(px(1100.0)).max(px(320.0));
                    let ph_h = (vp.height * 0.94).max(px(260.0));
                    let avail_w = (f32::from(ph_w) - 48.0).max(260.0);
                    let avail_h = (f32::from(vp.height) * 0.56).max(180.0);
                    let rw = self.photo_size.0.max(1) as f32;
                    let rh = self.photo_size.1.max(1) as f32;
                    let scale = (avail_w / rw).min(avail_h / rh).min(1.0);
                    let box_w = (rw * scale).round();
                    let box_h = (rh * scale).round();

                    let title = if is_crop {
                        format!("Recortar “{}”", self.crop_name)
                    } else {
                        format!("Destino do arrasto de “{}”", self.dest_name)
                    };
                    let ok_label = if is_crop {
                        format!("Salvar {}.png", self.crop_name)
                    } else {
                        "Gravar destino".to_string()
                    };
                    let ok_disabled = self.photo_working
                        || self.photo_locked
                        || if is_crop {
                            self.crop.rect.is_none_or(|(_, _, w, h)| w < 2 || h < 2)
                        } else {
                            self.dest_point.is_none()
                        };

                    let mut body = div()
                        .flex_1()
                        .min_h_0()
                        .overflow_y_scrollbar()
                        .flex()
                        .flex_col()
                        .gap(px(10.0))
                        .child(
                            div()
                                .mb(px(6.0))
                                .text_size(px(12.0))
                                .line_height(gpui_kit::relative(1.5))
                                .text_color(pal.mudo)
                                .child(format!(
                                    "Foto: {}, {}×{} px.",
                                    self.photo_origin, self.photo_size.0, self.photo_size.1
                                )),
                        );

                    if let Some(ref im) = self.photo_image {
                        let bcell = self.photo_bounds.clone();
                        let bcell_down = self.photo_bounds.clone();
                        let bcell_move = self.photo_bounds.clone();
                        let mut inner_stage = div()
                            .relative()
                            .w(px(box_w))
                            .h(px(box_h))
                            .child(img(im.clone()).w(px(box_w)).h(px(box_h)))
                            .child(div().absolute().inset_0().child(canvas(
                                move |bounds, _, _| {
                                    bcell.set(Some(bounds));
                                },
                                |_, (), _, _| {},
                            )));

                        if is_crop
                            && let Some(overlay) =
                                render_crop_overlay(&self.crop, box_w, box_h, scale)
                        {
                            inner_stage = inner_stage.child(overlay);
                        }
                        if !is_crop && let Some((px_x, px_y)) = self.dest_point {
                            inner_stage = inner_stage.child(render_red_crosshair(
                                px_x as f32 * scale,
                                px_y as f32 * scale,
                            ));
                        }

                        let frame = div()
                            .id("bot-photo-stage")
                            .relative()
                            .w(px(box_w + 2.0))
                            .h(px(box_h + 2.0))
                            .cursor(if is_crop {
                                self.crop.cursor(self.photo_locked)
                            } else if self.photo_locked {
                                CursorStyle::Arrow
                            } else {
                                CursorStyle::Crosshair
                            })
                            .border_1()
                            .border_color(pal.borda)
                            .child(inner_stage)
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(
                                    move |this, ev: &gpui_kit::MouseDownEvent, window, cx| {
                                        if this.photo_locked {
                                            return;
                                        }
                                        let Some(b) = bcell_down.get() else {
                                            return;
                                        };
                                        let sx = f32::from(ev.position.x - b.origin.x);
                                        let sy = f32::from(ev.position.y - b.origin.y);
                                        let ix = (sx / scale).clamp(0.0, rw);
                                        let iy = (sy / scale).clamp(0.0, rh);
                                        if is_crop {
                                            this.modal_focus.focus(window, cx);
                                            this.crop.pointer_img = Some((ix, iy));
                                            let hit = this
                                                .crop
                                                .rect
                                                .filter(|&(_, _, w, h)| w > 0 || h > 0)
                                                .map_or(CropHit::Outside, |(rx, ry, rw0, rh0)| {
                                                    hit_test(
                                                        (sx, sy),
                                                        (
                                                            rx as f32 * scale,
                                                            ry as f32 * scale,
                                                            rw0 as f32 * scale,
                                                            rh0 as f32 * scale,
                                                        ),
                                                    )
                                                });
                                            // Double-click inside confirms the crop (suggestion F)
                                            if ev.click_count >= 2 && hit == CropHit::Inside {
                                                if this
                                                    .crop
                                                    .rect
                                                    .is_some_and(|(_, _, w, h)| w >= 2 && h >= 2)
                                                {
                                                    this.save_crop_selection(false, cx);
                                                }
                                                return;
                                            }
                                            this.crop.drag = Some(match hit {
                                                CropHit::Handle(h) => CropDrag::Resize {
                                                    handle: h,
                                                    orig: this.crop.rect.unwrap_or((0, 0, 2, 2)),
                                                },
                                                CropHit::Inside => CropDrag::Move {
                                                    grab: (ix, iy),
                                                    orig: this.crop.rect.unwrap_or((0, 0, 2, 2)),
                                                },
                                                CropHit::Outside => {
                                                    CropDrag::New { start: (ix, iy) }
                                                }
                                            });
                                            this.crop.hover = Some(hit);
                                        } else {
                                            let px_x = ix.round() as i64;
                                            let px_y = iy.round() as i64;
                                            this.dest_point = Some((px_x, px_y));
                                            this.photo_info =
                                                format!("Destino: x {px_x}, y {px_y} (na foto)");
                                        }
                                        cx.notify();
                                    },
                                ),
                            )
                            .on_mouse_move(cx.listener(
                                move |this, ev: &gpui_kit::MouseMoveEvent, window, cx| {
                                    if !is_crop || this.photo_locked {
                                        return;
                                    }
                                    let Some(b) = bcell_move.get() else {
                                        return;
                                    };
                                    let sx = f32::from(ev.position.x - b.origin.x);
                                    let sy = f32::from(ev.position.y - b.origin.y);
                                    let ex = (sx / scale).clamp(0.0, rw);
                                    let ey = (sy / scale).clamp(0.0, rh);
                                    this.crop.pointer_img = Some((ex, ey));

                                    let Some(drag) = this.crop.drag else {
                                        let next_hover = this
                                            .crop
                                            .rect
                                            .filter(|&(_, _, w, h)| w > 0 || h > 0)
                                            .map(|(rx, ry, rw0, rh0)| {
                                                hit_test(
                                                    (sx, sy),
                                                    (
                                                        rx as f32 * scale,
                                                        ry as f32 * scale,
                                                        rw0 as f32 * scale,
                                                        rh0 as f32 * scale,
                                                    ),
                                                )
                                            });
                                        if this.crop.hover != next_hover {
                                            this.crop.hover = next_hover;
                                            cx.notify();
                                        }
                                        return;
                                    };

                                    let iw = this.photo_size.0.max(1) as i64;
                                    let ih = this.photo_size.1.max(1) as i64;
                                    let shift = ev.modifiers.shift;
                                    let alt = ev.modifiers.alt;
                                    let next_rect = match drag {
                                        CropDrag::New { start } => {
                                            apply_new(start, (ex, ey), shift, alt, iw, ih)
                                        }
                                        CropDrag::Move { grab, orig } => {
                                            apply_move(orig, ex - grab.0, ey - grab.1, iw, ih)
                                        }
                                        CropDrag::Resize { handle, orig } => {
                                            apply_resize(orig, handle, (ex, ey), shift, alt, iw, ih)
                                        }
                                    };
                                    this.crop.rect = Some(next_rect);
                                    this.ensure_crop_anim(cx);
                                    this.photo_info = format!(
                                        "Seleção: {}×{} px em ({}, {})",
                                        next_rect.2, next_rect.3, next_rect.0, next_rect.1
                                    );
                                    this.sync_crop_inputs(window, cx);
                                    cx.notify();
                                },
                            ))
                            .on_mouse_up(
                                MouseButton::Left,
                                cx.listener(|this, _, _, cx| {
                                    if this.crop.drag.is_some() {
                                        this.crop.cancel_drag();
                                        cx.notify();
                                    }
                                }),
                            );
                        body = body.child(frame);
                    }

                    if is_crop && !self.photo_saved {
                        let num_field = |label: &'static str, inp: &Entity<InputState>| {
                            div()
                                .flex()
                                .items_center()
                                .gap(px(5.0))
                                .child(div().text_size(px(12.0)).text_color(pal.mudo).child(label))
                                .child(div().w(px(64.0)).child(styled_input(inp, pal)))
                        };
                        body = body.child(
                            div()
                                .flex()
                                .flex_wrap()
                                .items_center()
                                .gap(px(12.0))
                                .child(num_field("X", &self.crop_x_in))
                                .child(num_field("Y", &self.crop_y_in))
                                .child(num_field("L", &self.crop_w_in))
                                .child(num_field("A", &self.crop_h_in))
                                .child(
                                    div()
                                        .text_size(px(11.0))
                                        .text_color(pal.mudo)
                                        .child("Shift: proporção · Alt: centro · Setas: 1px (Shift: 10px) · Duplo clique/Enter: salvar"),
                                ),
                        );
                    }

                    body = body.child(
                        div()
                            .text_size(px(12.0))
                            .text_color(pal.mudo)
                            .child(self.photo_info.clone()),
                    );

                    if !self.photo_warnings.is_empty() || !self.photo_good.is_empty() {
                        let mut res_box = div().flex().flex_col().gap(px(4.0));
                        for w in &self.photo_warnings {
                            res_box = res_box.child(
                                div()
                                    .text_size(px(13.0))
                                    .text_color(pal.aviso)
                                    .child(format!("⚠ {w}")),
                            );
                        }
                        if !self.photo_good.is_empty() {
                            res_box = res_box.child(
                                div()
                                    .text_size(px(13.0))
                                    .text_color(pal.ok)
                                    .child(format!("✔ {}", self.photo_good)),
                            );
                        }
                        body = body.child(res_box);
                    }

                    let mut footer = div().flex().justify_end().gap(px(10.0)).child(
                        btn(
                            "bot-photo-close",
                            if self.photo_saved {
                                "Fechar"
                            } else {
                                "Cancelar"
                            },
                            BtnVariant::Default,
                            BtnSize::Normal,
                            false,
                            pal,
                        )
                        .on_click(cx.listener(
                            move |this, _, window, cx| {
                                let saved = this.photo_saved;
                                let new_name = this.crop_name.clone();
                                this.modal_kind = None;
                                this.photo_image = None;
                                this.crop.source_bgr = None;
                                this.crop_anim_task = None;
                                this.crop.cancel_drag();
                                if saved {
                                    this.refresh(cx);
                                    if is_crop && !new_name.is_empty() {
                                        this.open_editor(&new_name, window, cx);
                                    } else if !is_crop && let Some(cur) = this.editing_name.clone()
                                    {
                                        this.open_editor(&cur, window, cx);
                                    }
                                }
                                cx.notify();
                            },
                        )),
                    );
                    if !self.photo_saved {
                        footer = footer.child(
                            btn(
                                "bot-photo-ok",
                                ok_label,
                                BtnVariant::Primary,
                                BtnSize::Normal,
                                ok_disabled,
                                pal,
                            )
                            .on_click(cx.listener(
                                move |this, _, _, cx| {
                                    if is_crop {
                                        this.save_crop_selection(false, cx);
                                    } else {
                                        this.save_dest_point(cx);
                                    }
                                },
                            )),
                        );
                    }

                    div()
                        .w(ph_w)
                        .max_w(ph_w)
                        .max_h(ph_h)
                        .shadow(pal.menu_shadow())
                        .bg(pal.cartao)
                        .border_1()
                        .border_color(pal.borda)
                        .px(px(24.0))
                        .py(px(22.0))
                        .flex()
                        .flex_col()
                        .gap(px(10.0))
                        .on_mouse_up(
                            MouseButton::Left,
                            cx.listener(|this, _, _, cx| {
                                if this.crop.drag.is_some() {
                                    this.crop.cancel_drag();
                                    cx.notify();
                                }
                            }),
                        )
                        .child(
                            div()
                                .text_size(px(16.0))
                                .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                .text_color(pal.texto)
                                .child(title),
                        )
                        .child(body)
                        .child(footer)
                }
                ModalKind::Etapas => {
                    let et_w = px(640.0).min(max_mw);
                    let mut d = div()
                        .w(et_w)
                        .max_w(max_mw)
                        .max_h(max_mh)
                        .rounded(px(10.0))
                        .shadow(AppPalette::modal_shadow())
                        .bg(pal.cartao)
                        .px(px(22.0))
                        .py(px(20.0))
                        .flex()
                        .flex_col()
                        .gap(px(10.0))
                        .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| {
                            if this.stage_drop_open.is_some() {
                                this.stage_drop_open = None;
                                cx.notify();
                            }
                        }))
                        .child(
                            div()
                                .text_size(px(16.0))
                                .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                .text_color(pal.texto)
                                .child("Etapas do jogo"),
                        )
                        .child(
                            div()
                                .text_size(px(12.0))
                                .text_color(pal.mudo)
                                .child("A etapa atual é a última cujo botão apareceu. Use para só clicar certos botões em certas fases e para avisar/parar se uma fase demorar demais."),
                        );

                    let mut inner_list = div().flex().flex_col().gap(px(10.0));

                    if self.stage_inputs.is_empty() {
                        inner_list =
                            inner_list.child(div().text_size(px(12.0)).text_color(pal.mudo).child(
                                "Nenhuma etapa. A etapa atual é a última cujo botão apareceu.",
                            ));
                    } else {
                        for (idx, (e_in, q_in, t_in, ao)) in self.stage_inputs.iter().enumerate() {
                            let col_lbl = |t: &'static str, ctrl: gpui_kit::AnyElement| {
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(3.0))
                                    .child(div().text_size(px(11.0)).text_color(pal.mudo).child(t))
                                    .child(ctrl)
                            };

                            let mut ao_sel = div().relative().w(px(100.0)).child(
                                div()
                                    .id(("bot-st-ao", idx))
                                    .w(px(100.0))
                                    .h(px(34.0))
                                    .px(px(12.0))
                                    .bg(pal.campo)
                                    .border_1()
                                    .border_color(pal.borda)
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .text_size(px(13.0))
                                    .text_color(pal.texto)
                                    .cursor(CursorStyle::PointingHand)
                                    .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                        cx.stop_propagation();
                                    })
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        cx.stop_propagation();
                                        this.stage_drop_open = if this.stage_drop_open == Some(idx)
                                        {
                                            None
                                        } else {
                                            Some(idx)
                                        };
                                        cx.notify();
                                    }))
                                    .child(ao.clone())
                                    .child(
                                        div().text_size(px(10.0)).text_color(pal.mudo).child("▾"),
                                    ),
                            );
                            if self.stage_drop_open == Some(idx) {
                                let mut pop = div()
                                    .w(px(100.0))
                                    .p(px(4.0))
                                    .bg(pal.cartao)
                                    .border_1()
                                    .border_color(pal.borda)
                                    .flex()
                                    .flex_col();
                                for (opt_i, opt) in
                                    ["avisar", "parar", "reiniciar"].into_iter().enumerate()
                                {
                                    pop = pop.child(
                                        div()
                                            .id(("bot-st-ao-opt", idx * 10 + opt_i))
                                            .px(px(12.0))
                                            .py(px(6.0))
                                            .text_size(px(13.0))
                                            .text_color(pal.texto)
                                            .cursor(CursorStyle::PointingHand)
                                            .hover(move |s| s.bg(pal.botao))
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                if let Some(row) = this.stage_inputs.get_mut(idx) {
                                                    row.3 = opt.to_string();
                                                }
                                                this.stage_drop_open = None;
                                                cx.notify();
                                            }))
                                            .child(opt),
                                    );
                                }
                                ao_sel = ao_sel.child(
                                    div().absolute().top_full().left_0().mt(px(4.0)).child(
                                        deferred_dropdown_with_shadow(
                                            false,
                                            pal.menu_shadow(),
                                            pop.into_any_element(),
                                        ),
                                    ),
                                );
                            }

                            inner_list = inner_list.child(
                                div()
                                    .w_full()
                                    .flex()
                                    .items_end()
                                    .gap(px(8.0))
                                    .child(
                                        col_lbl("Nome", styled_input(e_in, pal).into_any_element())
                                            .flex_basis(px(0.0))
                                            .flex_grow(1.0)
                                            .min_w_0(),
                                    )
                                    .child(
                                        col_lbl(
                                            "Aparece quando (botões)",
                                            styled_input(q_in, pal).into_any_element(),
                                        )
                                        .flex_basis(px(0.0))
                                        .flex_grow(1.4)
                                        .min_w_0(),
                                    )
                                    .child(
                                        col_lbl(
                                            "Limite (s)",
                                            styled_input(t_in, pal).into_any_element(),
                                        )
                                        .w(px(80.0)),
                                    )
                                    .child(col_lbl("Se estourar", ao_sel.into_any_element()))
                                    .child(
                                        btn(
                                            ("bot-st-rm", idx),
                                            "Remover",
                                            BtnVariant::Subtle,
                                            BtnSize::Normal,
                                            false,
                                            pal,
                                        )
                                        .on_click(
                                            cx.listener(move |this, _, _, cx| {
                                                if idx < this.stage_inputs.len() {
                                                    this.stage_inputs.remove(idx);
                                                }
                                                this.stage_drop_open = None;
                                                cx.notify();
                                            }),
                                        ),
                                    ),
                            );
                        }
                    }
                    let list = div()
                        .flex_1()
                        .min_h_0()
                        .max_h((vp.height * 0.46).max(px(160.0)))
                        .flex()
                        .flex_col()
                        .child(inner_list.flex_1().min_h_0().overflow_y_scrollbar());
                    d = d.child(list);

                    if !self.stages_error.is_empty() {
                        d = d.child(error_field_banner(self.stages_error.clone(), pal));
                    }

                    d.child(
                        div()
                            .flex()
                            .justify_end()
                            .gap(px(8.0))
                            .child(
                                btn(
                                    "bot-st-add",
                                    "Etapa",
                                    BtnVariant::Subtle,
                                    BtnSize::Normal,
                                    false,
                                    pal,
                                )
                                .on_click(cx.listener(
                                    |this, _, window, cx| {
                                        let e_in = cx.new(|cx| InputState::new(window, cx));
                                        let q_in = cx.new(|cx| InputState::new(window, cx));
                                        let t_in = cx.new(|cx| InputState::new(window, cx));
                                        this.stage_inputs.push((e_in, q_in, t_in, "avisar".into()));
                                        cx.notify();
                                    },
                                )),
                            )
                            .child(
                                btn(
                                    "bot-st-cancel",
                                    "Cancelar",
                                    BtnVariant::Subtle,
                                    BtnSize::Normal,
                                    false,
                                    pal,
                                )
                                .on_click(cx.listener(
                                    |this, _, _, cx| {
                                        this.modal_kind = None;
                                        this.stage_drop_open = None;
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
                                        this.stages_error.clear();
                                        let built: Vec<FormFields> = this
                                            .stage_inputs
                                            .iter()
                                            .map(|(e_in, q_in, t_in, ao)| {
                                                let mut m = BTreeMap::new();
                                                m.insert(
                                                    "etapa".into(),
                                                    e_in.read(cx).value().to_string(),
                                                );
                                                m.insert(
                                                    "quando".into(),
                                                    q_in.read(cx).value().to_string(),
                                                );
                                                m.insert(
                                                    "timeout".into(),
                                                    t_in.read(cx).value().to_string(),
                                                );
                                                m.insert("ao_estourar".into(), ao.clone());
                                                m
                                            })
                                            .collect();
                                        let model = cx.global::<GlobalAppModel>().0.clone();
                                        let ctx = model.read(cx).ctx.clone();
                                        match save_stages(&ctx, &built) {
                                            Ok(errs) if errs.is_empty() => {
                                                this.modal_kind = None;
                                                this.stage_drop_open = None;
                                                this.refresh(cx);
                                            }
                                            Ok(errs) => {
                                                this.stages_error = format_errors_bullets(&errs);
                                            }
                                            Err(e) => {
                                                this.stages_error = e;
                                            }
                                        }
                                        cx.notify();
                                    },
                                )),
                            ),
                    )
                }
                ModalKind::Validar => {
                    let val_w = px(640.0).min(max_mw);
                    let mut inner_body = div().flex().flex_col().gap(px(6.0));
                    if self.overview.problemas.is_empty() {
                        inner_body = inner_body.child(
                            div()
                                .text_size(px(13.0))
                                .text_color(pal.ok)
                                .child("✔ Nada de errado encontrado."),
                        );
                    } else {
                        for (nivel, msg) in &self.overview.problemas {
                            let is_err = nivel == "erro";
                            inner_body = inner_body.child(
                                div()
                                    .text_size(px(13.0))
                                    .text_color(if is_err { pal.perigo_texto } else { pal.aviso })
                                    .child(format!("{} {msg}", if is_err { "✖" } else { "⚠" })),
                            );
                        }
                    }
                    let body = div()
                        .flex_1()
                        .min_h_0()
                        .max_h((vp.height * 0.50).max(px(160.0)))
                        .mb(px(14.0))
                        .flex()
                        .flex_col()
                        .child(inner_body.flex_1().min_h_0().overflow_y_scrollbar());
                    div()
                        .w(val_w)
                        .max_w(max_mw)
                        .max_h(max_mh)
                        .rounded(px(10.0))
                        .shadow(AppPalette::modal_shadow())
                        .bg(pal.cartao)
                        .px(px(22.0))
                        .py(px(20.0))
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .mb(px(10.0))
                                .text_size(px(16.0))
                                .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                .text_color(pal.texto)
                                .child("Validar botoes.json"),
                        )
                        .child(body)
                        .child(
                            div().flex().justify_end().child(
                                btn(
                                    "bot-val-close",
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
                ModalKind::Calibrar => {
                    let cal_w = (vp.width * 0.94).min(px(1100.0)).max(px(320.0));
                    let cal_max_h = vp.height * 0.94;
                    let steps = [
                        (
                            "normal",
                            "1. Normal",
                            "Deixe o botão colorido (normal) e à vista.",
                            self.cal_normal,
                            "bot-cal-m0",
                        ),
                        (
                            "cinza",
                            "2. Cinza",
                            "Deixe o botão cinza (como fica quando não dá para usar).",
                            self.cal_cinza,
                            "bot-cal-m1",
                        ),
                        (
                            "hover",
                            "3. Hover (opcional)",
                            "Ponha o mouse em cima do botão normal depois de clicar: você tem a espera para isso.",
                            self.cal_hover,
                            "bot-cal-m2",
                        ),
                    ];
                    let mut cal_inner = div()
                        .flex_1()
                        .min_h_0()
                        .overflow_y_scrollbar()
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .mb(px(8.0))
                                .text_size(px(16.0))
                                .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                .text_color(pal.texto)
                                .child(format!("Calibrar o cinza de “{}”", self.cal_name)),
                        )
                        .child(
                            div()
                                .mb(px(16.0))
                                .text_size(px(12.0))
                                .line_height(gpui_kit::relative(1.5))
                                .text_color(pal.mudo)
                                .child(format!(
                                    "Mede o botão normal e cinza para achar o valor de queda_saturacao. Ao clicar em Medir, o programa se esconde e espera {} s (deixe o jogo como o passo pede).",
                                    fmt_g(self.cal_atraso),
                                )),
                        );

                    let mut steps_col = div().flex().flex_col();
                    for (step_id, title, tip, val_opt, btn_id) in steps {
                        let val_txt = val_opt.map_or_else(
                            || "—".to_string(),
                            |s| format!("saturação {}", fmt_comma(s)),
                        );
                        steps_col = steps_col.child(
                            div()
                                .w_full()
                                .border_t_1()
                                .border_color(pal.borda)
                                .py(px(8.0))
                                .flex()
                                .items_center()
                                .gap(px(12.0))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .flex()
                                        .flex_col()
                                        .gap(px(2.0))
                                        .child(
                                            div()
                                                .text_size(px(13.0))
                                                .font_weight(gpui_kit::FontWeight::BOLD)
                                                .text_color(pal.texto)
                                                .child(title),
                                        )
                                        .child(
                                            div()
                                                .text_size(px(12.0))
                                                .text_color(pal.mudo)
                                                .child(tip),
                                        ),
                                )
                                .child(
                                    div()
                                        .text_size(px(12.0))
                                        .text_color(pal.mudo)
                                        .whitespace_nowrap()
                                        .child(val_txt),
                                )
                                .child(
                                    btn(
                                        btn_id,
                                        "Medir",
                                        BtnVariant::Subtle,
                                        BtnSize::Normal,
                                        self.cal_busy || !parado,
                                        pal,
                                    )
                                    .on_click(cx.listener(
                                        move |this, _, _, cx| {
                                            this.measure_cal_step(step_id, cx);
                                        },
                                    )),
                                ),
                        );
                    }
                    cal_inner = cal_inner.child(steps_col);

                    if self.cal_rec.is_some() || !self.cal_warns.is_empty() {
                        let mut res_col = div().mt(px(8.0)).flex().flex_col().gap(px(4.0));
                        if let Some(rec) = self.cal_rec {
                            res_col =
                                res_col.child(div().text_size(px(13.0)).text_color(pal.ok).child(
                                    format!("Recomendado: queda_saturacao = {}", fmt_comma(rec)),
                                ));
                        }
                        for w in &self.cal_warns {
                            res_col = res_col.child(
                                div()
                                    .text_size(px(13.0))
                                    .text_color(pal.aviso)
                                    .child(format!("⚠ {w}")),
                            );
                        }
                        cal_inner = cal_inner.child(res_col);
                    }

                    if !self.cal_status.is_empty() {
                        cal_inner = cal_inner.child(
                            div()
                                .mt(px(8.0))
                                .text_size(px(12.0))
                                .text_color(pal.mudo)
                                .child(self.cal_status.clone()),
                        );
                    }

                    div()
                        .w(cal_w)
                        .max_w(cal_w)
                        .max_h(cal_max_h)
                        .shadow(pal.menu_shadow())
                        .bg(pal.cartao)
                        .border_1()
                        .border_color(pal.borda)
                        .px(px(24.0))
                        .py(px(22.0))
                        .flex()
                        .flex_col()
                        .child(cal_inner)
                        .child(
                            div()
                                .mt(px(10.0))
                                .flex()
                                .justify_end()
                                .gap(px(10.0))
                                .child(
                                    btn(
                                        "bot-cal-close",
                                        "Fechar",
                                        BtnVariant::Default,
                                        BtnSize::Normal,
                                        false,
                                        pal,
                                    )
                                    .on_click(cx.listener(
                                        |this, _, window, cx| {
                                            let saved = this.cal_saved;
                                            this.modal_kind = None;
                                            if saved {
                                                this.refresh(cx);
                                                if let Some(cur) = this.editing_name.clone() {
                                                    this.open_editor(&cur, window, cx);
                                                }
                                            }
                                            cx.notify();
                                        },
                                    )),
                                )
                                .child(
                                    btn(
                                        "bot-cal-save",
                                        "Gravar na regra",
                                        BtnVariant::Primary,
                                        BtnSize::Normal,
                                        self.cal_busy || !parado || self.cal_rec.is_none(),
                                        pal,
                                    )
                                    .on_click(cx.listener(
                                        |this, _, _, cx| {
                                            let (Some(n), Some(g)) =
                                                (this.cal_normal, this.cal_cinza)
                                            else {
                                                return;
                                            };
                                            let model = cx.global::<GlobalAppModel>().0.clone();
                                            let ctx = model.read(cx).ctx.clone();
                                            match calibrate_saturation(
                                                n,
                                                g,
                                                this.cal_hover,
                                                Some((&ctx, &this.cal_name)),
                                            ) {
                                                Ok((Some(_), _)) => {
                                                    this.cal_saved = true;
                                                    this.cal_status =
                                                        format!("Gravado em “{}”.", this.cal_name);
                                                }
                                                Ok((None, _)) => {
                                                    this.cal_status = "Nada para gravar.".into();
                                                }
                                                Err(e) => this.cal_status = e,
                                            }
                                            cx.notify();
                                        },
                                    )),
                                ),
                        )
                }
            };

            let handle_esc = |this: &mut Self, window: &mut Window, cx: &mut Context<Self>| {
                if this.stage_drop_open.is_some() {
                    this.stage_drop_open = None;
                    cx.notify();
                } else if this.modal_kind == Some(ModalKind::Recortar)
                    && !this.photo_saved
                    && !this.photo_working
                    && this.crop.rect.is_some()
                {
                    // Esc clears current selection first (suggestion F)
                    this.crop.reset();
                    this.crop_anim_task = None;
                    this.photo_info =
                        "Seleção cancelada. Arraste um retângulo sobre o botão.".into();
                    this.sync_crop_inputs(window, cx);
                    cx.notify();
                } else if !this.photo_working && !this.cal_busy {
                    let cur_kind = this.modal_kind;
                    let photo_saved = this.photo_saved;
                    let cal_saved = this.cal_saved;
                    let crop_name = this.crop_name.clone();
                    this.modal_kind = None;
                    this.last_modal_kind = None;
                    this.photo_image = None;
                    this.crop.source_bgr = None;
                    this.crop_anim_task = None;
                    this.map_image = None;
                    this.map_result = None;
                    this.visao_image = None;
                    this.visao_result = None;
                    this.ocr_image = None;
                    this.ocr_result = None;
                    this.crop.cancel_drag();
                    match cur_kind {
                        Some(ModalKind::Recortar) if photo_saved => {
                            this.refresh(cx);
                            if !crop_name.is_empty() {
                                this.open_editor(&crop_name, window, cx);
                            }
                        }
                        Some(ModalKind::Destino) if photo_saved => {
                            this.refresh(cx);
                            if let Some(cur) = this.editing_name.clone() {
                                this.open_editor(&cur, window, cx);
                            }
                        }
                        Some(ModalKind::Calibrar) if cal_saved => {
                            this.refresh(cx);
                            if let Some(cur) = this.editing_name.clone() {
                                this.open_editor(&cur, window, cx);
                            }
                        }
                        _ => {}
                    }
                    cx.notify();
                }
            };
            let dialog = dialog
                .track_focus(&self.modal_focus)
                .on_action(cx.listener(move |this, _: &Escape, window, cx| {
                    handle_esc(this, window, cx);
                }))
                .on_key_down(
                    cx.listener(move |this, ev: &gpui_kit::KeyDownEvent, window, cx| {
                        let key = ev.keystroke.key.as_str();
                        if key == "escape" {
                            handle_esc(this, window, cx);
                            return;
                        }
                        if this.modal_kind == Some(ModalKind::Recortar)
                            && !this.photo_saved
                            && !this.photo_working
                            && !this.photo_locked
                            && !this.crop_input_focused(window, cx)
                        {
                            let step = if ev.keystroke.modifiers.shift { 10 } else { 1 };
                            let (dx, dy) = match key {
                                "left" => (-step, 0),
                                "right" => (step, 0),
                                "up" => (0, -step),
                                "down" => (0, step),
                                "enter" => {
                                    if this.crop.rect.is_some_and(|(_, _, w, h)| w >= 2 && h >= 2) {
                                        this.save_crop_selection(false, cx);
                                    }
                                    return;
                                }
                                _ => return,
                            };
                            if let Some(orig) = this.crop.rect {
                                let iw = this.photo_size.0.max(1) as i64;
                                let ih = this.photo_size.1.max(1) as i64;
                                let next = apply_nudge(orig, dx, dy, iw, ih);
                                this.crop.rect = Some(next);
                                this.photo_info = format!(
                                    "Seleção: {}×{} px em ({}, {})",
                                    next.2, next.3, next.0, next.1
                                );
                                this.sync_crop_inputs(window, cx);
                                cx.notify();
                            }
                        }
                    }),
                );

            root = root.child(modal_overlay_ex(
                "bot-modal",
                window,
                backdrop_alpha,
                backdrop_close,
                dialog.into_any_element(),
            ));
        }

        root
    }
}
