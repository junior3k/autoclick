//! Vision calibration tools panel (`FerramentasPanel`) embedded in `ConfigPage` -> `Jogos`.
//! Matches v0.42.3 `ferramentas.js` with exact 5 cards, interactive photo/map/calibration modals,
//! window hide/restore around reference capture, and background thread execution.

use crate::state::{GlobalAppModel, bgra_vec_to_render_image};
use crate::ui::pages::crop_box::{
    CropDrag, CropEditorState, CropHit, apply_move, apply_new, apply_nudge, apply_resize,
    clamp_rect, hit_test, render_crop_overlay,
};
use crate::theme::AppPalette;
use crate::ui::widgets::{
    BtnSize, BtnVariant, btn, card_box, deferred_dropdown_with_shadow, modal_overlay_ex,
    styled_input,
};
use autoclick_application::tools_service::{
    DiagnosticResult, RuleMapResult, ToolsInfo, analyze_and_save_crop_checked, build_rule_map,
    calibrate_saturation, capture_reference_interactive, get_tools_info, measure_saturation_step,
    run_game_diagnostic, save_drag_target_from_reference,
};
use autoclick_domain::py::fmt_g;
use autoclick_domain::tools::recommend_saturation_drop;
use autoclick_vision::image_io::BgrImage;
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::{
    App, AppContext as _, Bounds, Context, CursorStyle, Div, Entity, FocusHandle, Focusable as _,
    InteractiveElement as _, IntoElement, MouseButton, ParentElement as _, Pixels, Render,
    RenderImage, StatefulInteractiveElement as _, Styled as _, Subscription, Window, canvas, div,
    img, px, rgb, rgba,
};
use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicIsize, Ordering};

// ------------------------------------------------------------------ //
// Shared helpers reused by `BotoesPage` and `FerramentasPanel`
// ------------------------------------------------------------------ //

pub(super) const ACTION_COLORS: [(&str, u32); 6] = [
    ("clicar", 0x22c55e),
    ("arrastar", 0xfb923c),
    ("inicio", 0xd946ef),
    ("ancora", 0x06b6d4),
    ("marcador", 0x9ca3af),
    ("erro", 0xef4444),
];

pub(super) fn action_color_rgb(acao: &str) -> u32 {
    ACTION_COLORS
        .iter()
        .find(|(k, _)| *k == acao)
        .map_or(0x22c55e, |(_, c)| *c)
}

pub(super) fn fmt_comma(v: f64) -> String {
    fmt_g(v).replace('.', ",")
}

pub(super) fn bgr_to_render_image(img: &BgrImage) -> Option<Arc<RenderImage>> {
    if img.w == 0 || img.h == 0 {
        return None;
    }
    let mut bgra = Vec::with_capacity(img.w * img.h * 4);
    for px in img.bgr.as_chunks::<3>().0 {
        bgra.extend_from_slice(&[px[0], px[1], px[2], 255]);
    }
    bgra_vec_to_render_image(img.w as u32, img.h as u32, bgra)
}

pub(super) fn make_hide_show_hooks(
    main_hwnd: &Arc<AtomicIsize>,
) -> (
    Option<Box<dyn FnOnce() + Send>>,
    Option<Box<dyn FnOnce() + Send>>,
) {
    let hwnd = main_hwnd.load(Ordering::SeqCst);
    if hwnd == 0 {
        return (None, None);
    }
    (
        Some(Box::new(move || crate::hide_native_hwnd(hwnd))),
        Some(Box::new(move || crate::show_native_hwnd(hwnd))),
    )
}

/// Exact 26×26 red cross matching `.ferr-cruz` in v0.42.3.
pub(super) fn render_red_crosshair(cx: f32, cy: f32) -> Div {
    div()
        .absolute()
        .left(px(cx - 13.0))
        .top(px(cy - 13.0))
        .w(px(26.0))
        .h(px(26.0))
        .child(
            div()
                .absolute()
                .left(px(12.0))
                .top_0()
                .w(px(2.0))
                .h(px(26.0))
                .bg(rgb(0xff3b30)),
        )
        .child(
            div()
                .absolute()
                .left_0()
                .top(px(12.0))
                .w(px(26.0))
                .h(px(2.0))
                .bg(rgb(0xff3b30)),
        )
}

/// Shared "Mapa de regras" modal body (`w: 1100px`, 6-color legend, annotated image with badges,
/// drag target labels, and unresolved target warnings).
pub(super) fn render_rule_map_dialog(
    id_close: &'static str,
    result: &RuleMapResult,
    image: Option<&Arc<RenderImage>>,
    vp: gpui_kit::Size<Pixels>,
    pal: AppPalette,
    on_close: impl Fn(&gpui_kit::ClickEvent, &mut Window, &mut App) + 'static,
) -> Div {
    let max_mw = (vp.width * 0.94).min(px(1100.0)).max(px(320.0));
    let max_mh = (vp.height * 0.94).max(px(260.0));
    let avail_w = (f32::from(max_mw) - 48.0).max(260.0);
    let avail_h = (f32::from(vp.height) * 0.56).max(180.0);
    let rw = result.largura.max(1) as f32;
    let rh = result.altura.max(1) as f32;
    let scale = (avail_w / rw).min(avail_h / rh).min(1.0);
    let box_w = (rw * scale).round();
    let box_h = (rh * scale).round();

    let mut legend = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(px(12.0))
        .mt(px(6.0))
        .mb(px(10.0));
    for (label, hex) in ACTION_COLORS {
        legend = legend.child(
            div()
                .flex()
                .items_center()
                .gap(px(5.0))
                .text_size(px(12.0))
                .text_color(pal.mudo)
                .child(div().size(px(10.0)).rounded(px(2.0)).bg(rgb(hex)))
                .child(label),
        );
    }

    let mut body = div()
        .flex_1()
        .min_h_0()
        .overflow_y_scrollbar()
        .flex()
        .flex_col()
        .child(
            div()
                .text_size(px(12.0))
                .text_color(pal.mudo)
                .child(format!(
                    "{} botão(ões) à vista · foto: {}, {}×{} px. Seta = arrasto até o destino; cruz vermelha = destino.",
                    result.achados.len(),
                    result.origem,
                    result.largura,
                    result.altura,
                )),
        )
        .child(legend);

    if let Some(im) = image {
        let mut frame = div()
            .relative()
            .w(px(box_w + 2.0))
            .h(px(box_h + 2.0))
            .overflow_hidden()
            .border_1()
            .border_color(pal.borda)
            .child(img(im.clone()).w(px(box_w)).h(px(box_h)));

        for hit in &result.achados {
            let color = rgb(action_color_rgb(&hit.acao));
            let lx = (hit.x as f32 * scale).clamp(0.0, (box_w - 40.0).max(0.0));
            let ly = (hit.y as f32 * scale - 16.0).max(0.0);
            let txt = format!(
                "{} [{}]{}",
                hit.nome,
                hit.acao,
                if hit.auto { " auto" } else { "" }
            );
            frame = frame.child(
                div()
                    .absolute()
                    .left(px(lx))
                    .top(px(ly))
                    .px(px(3.0))
                    .py(px(1.0))
                    .bg(rgba(0x0000_00a6))
                    .text_color(color)
                    .text_size(px(12.0))
                    .line_height(px(14.0))
                    .whitespace_nowrap()
                    .child(txt),
            );
        }

        for tgt in &result.destinos {
            if let Some((tx, ty)) = tgt.ponto {
                let px_x = (tx as f32 * scale + 8.0).clamp(0.0, (box_w - 60.0).max(0.0));
                let px_y = (ty as f32 * scale - 16.0).clamp(0.0, (box_h - 16.0).max(0.0));
                let color = rgb(if tgt.visivel { 0xef4444 } else { 0xfb923c });
                let label = if tgt.visivel {
                    "destino".to_string()
                } else {
                    format!("{} (fora da tela)", tgt.nome)
                };
                frame = frame.child(
                    div()
                        .absolute()
                        .left(px(px_x))
                        .top(px(px_y))
                        .px(px(3.0))
                        .py(px(1.0))
                        .text_color(color)
                        .text_size(px(12.0))
                        .line_height(px(14.0))
                        .whitespace_nowrap()
                        .child(label),
                );
            }
        }
        body = body.child(frame);
    }

    let unresolved: Vec<_> = result
        .destinos
        .iter()
        .filter(|t| t.ponto.is_none())
        .collect();
    if !unresolved.is_empty() {
        let mut warns = div().flex().flex_col().gap(px(4.0)).mt(px(8.0));
        for t in unresolved {
            let reason = t.motivo.as_deref().unwrap_or("não resolvido");
            warns = warns.child(
                div()
                    .text_size(px(13.0))
                    .text_color(pal.aviso)
                    .child(format!("⚠ destino de “{}”: {reason}", t.nome)),
            );
        }
        body = body.child(warns);
    }

    div()
        .w(max_mw)
        .max_w(max_mw)
        .max_h(max_mh)
        .shadow(pal.menu_shadow())
        .bg(pal.cartao)
        .border_1()
        .border_color(pal.borda)
        .px(px(24.0))
        .py(px(22.0))
        .flex()
        .flex_col()
        .child(
            div()
                .mb(px(10.0))
                .text_size(px(16.0))
                .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                .text_color(pal.texto)
                .child("Mapa de regras"),
        )
        .child(body)
        .child(
            div().mt(px(12.0)).flex().justify_end().child(
                btn(
                    id_close,
                    "Fechar",
                    BtnVariant::Primary,
                    BtnSize::Normal,
                    false,
                    pal,
                )
                .on_click(on_close),
            ),
        )
}

// ------------------------------------------------------------------ //
// FerramentasPanel
// ------------------------------------------------------------------ //

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FerrModalKind {
    Recortar,
    Destino,
    Mapa,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FerrDropKind {
    RecNome,
    ArrNome,
    Ancora,
    CalNome,
}

pub struct FerramentasPanel {
    info: ToolsInfo,
    last_game_seq: u64,
    last_dismiss_seq: u64,
    busy: bool,
    aviso: String,
    open_drop: Option<FerrDropKind>,

    // Card 1: Recortar
    rec_nome_in: Entity<InputState>,
    atraso_in: Entity<InputState>,

    // Card 2: Destino
    arr_nome_in: Entity<InputState>,
    ancora: String,

    // Card 3: Calibrar o cinza (3 live steps)
    cal_nome_in: Entity<InputState>,
    cal_normal: Option<f64>,
    cal_cinza: Option<f64>,
    cal_hover: Option<f64>,
    cal_rec: Option<f64>,
    cal_warns: Vec<String>,

    // Card 5: Diagnóstico
    diag_running: bool,
    diag_result: Option<DiagnosticResult>,

    // Interactive modals (Recortar, Destino, Mapa)
    modal_kind: Option<FerrModalKind>,
    last_modal_kind: Option<FerrModalKind>,
    modal_focus: FocusHandle,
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

    map_result: Option<RuleMapResult>,
    map_image: Option<Arc<RenderImage>>,

    _subs: Vec<Subscription>,
}

impl FerramentasPanel {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let model = cx.global::<GlobalAppModel>().0.clone();
        cx.observe(&model, |_, _, cx| cx.notify()).detach();
        let ctx = model.read(cx).ctx.clone();
        let info = get_tools_info(&ctx);

        let rec_nome_in = cx.new(|cx| InputState::new(window, cx));
        let atraso_def = fmt_g(info.atraso);
        let atraso_in = cx.new(|cx| InputState::new(window, cx).default_value(atraso_def));
        let arr_def = info.arrastam.first().cloned().unwrap_or_default();
        let arr_nome_in = cx.new(|cx| InputState::new(window, cx).default_value(arr_def));
        let cal_def = info.pngs.first().cloned().unwrap_or_default();
        let cal_nome_in = cx.new(|cx| InputState::new(window, cx).default_value(cal_def));
        let crop_x_in = cx.new(|cx| InputState::new(window, cx));
        let crop_y_in = cx.new(|cx| InputState::new(window, cx));
        let crop_w_in = cx.new(|cx| InputState::new(window, cx));
        let crop_h_in = cx.new(|cx| InputState::new(window, cx));

        let mut subs = Vec::new();
        for inp in [&crop_x_in, &crop_y_in, &crop_w_in, &crop_h_in] {
            subs.push(cx.subscribe_in(
                inp,
                window,
                |this, _, ev: &InputEvent, _, cx| match ev {
                    InputEvent::Change => this.apply_crop_inputs(cx),
                    InputEvent::PressEnter { .. } => {
                        if this.modal_kind == Some(FerrModalKind::Recortar)
                            && !this.photo_saved
                            && this.crop.rect.is_some_and(|(_, _, w, h)| w >= 2 && h >= 2)
                        {
                            this.save_crop_selection(false, cx);
                        }
                    }
                    _ => {}
                },
            ));
        }
        subs.push(cx.subscribe_in(
            &cal_nome_in,
            window,
            |this, _, ev: &InputEvent, _, cx| {
                if matches!(ev, InputEvent::Change) {
                    this.reset_calibration();
                    cx.notify();
                }
            },
        ));

        Self {
            info,
            last_game_seq: model.read(cx).game_changed_seq,
            last_dismiss_seq: model.read(cx).dismiss_menus_seq,
            busy: false,
            aviso: String::new(),
            open_drop: None,
            rec_nome_in,
            atraso_in,
            arr_nome_in,
            ancora: String::new(),
            cal_nome_in,
            cal_normal: None,
            cal_cinza: None,
            cal_hover: None,
            cal_rec: None,
            cal_warns: Vec::new(),
            diag_running: false,
            diag_result: None,
            modal_kind: None,
            last_modal_kind: None,
            modal_focus: cx.focus_handle(),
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
            map_result: None,
            map_image: None,
            _subs: subs,
        }
    }

    pub fn load_buttons(&mut self, cx: &mut App) {
        let model = cx.global::<GlobalAppModel>().0.clone();
        let ctx = model.read(cx).ctx.clone();
        self.info = get_tools_info(&ctx);
        if !self.ancora.is_empty() && !self.info.ancoras.iter().any(|a| a == &self.ancora) {
            self.ancora.clear();
        }
    }

    fn sync_defaults_for_game(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.load_buttons(cx);
        let arr_def = self.info.arrastam.first().cloned().unwrap_or_default();
        self.arr_nome_in
            .update(cx, |i, cx| i.set_value(arr_def, window, cx));
        let cal_def = self.info.pngs.first().cloned().unwrap_or_default();
        self.cal_nome_in
            .update(cx, |i, cx| i.set_value(cal_def, window, cx));
        let atraso_def = fmt_g(self.info.atraso);
        self.atraso_in
            .update(cx, |i, cx| i.set_value(atraso_def, window, cx));
        self.ancora.clear();
        self.reset_calibration();
    }

    fn reset_calibration(&mut self) {
        self.cal_normal = None;
        self.cal_cinza = None;
        self.cal_hover = None;
        self.cal_rec = None;
        self.cal_warns.clear();
    }

    fn recompute_calibration(&mut self) {
        if let (Some(n), Some(g)) = (self.cal_normal, self.cal_cinza) {
            let (rec, warns) = recommend_saturation_drop(n, g, self.cal_hover);
            self.cal_rec = rec;
            self.cal_warns = warns;
        } else {
            self.cal_rec = None;
            self.cal_warns.clear();
        }
    }

    fn current_atraso(&self, cx: &App) -> f64 {
        self.atraso_in
            .read(cx)
            .value()
            .trim()
            .replace(',', ".")
            .parse::<f64>()
            .unwrap_or(self.info.atraso)
            .clamp(0.0, 30.0)
    }

    fn start_crop_capture(&mut self, cx: &mut Context<Self>) {
        let name = self.rec_nome_in.read(cx).value().trim().to_string();
        if name.is_empty() {
            self.aviso = "Digite o nome do botão (ex.: maximo).".into();
            cx.notify();
            return;
        }
        let atraso = self.current_atraso(cx);
        self.busy = true;
        self.aviso = "Esperando para tirar a foto…".into();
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
                    let cap = capture_reference_interactive(&ctx, Some(atraso), hide_fn, show_fn)?;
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
                            this.aviso.clear();
                            this.photo_image = render_img;
                            this.photo_size = (w.max(1), h.max(1));
                            this.photo_origin = origem;
                            this.photo_working = false;
                            this.photo_locked = false;
                            this.photo_saved = false;
                            this.photo_info = "Arraste um retângulo sobre o botão. Setas movem 1px (Shift 10px); Enter salva; Esc cancela a seleção.".into();
                            this.photo_warnings.clear();
                            this.photo_good.clear();
                            this.crop_name = name;
                            this.crop.reset();
                            this.crop.source_bgr = Some(bgr_arc);
                            this.modal_kind = Some(FerrModalKind::Recortar);
                        }
                        Err(e) => this.aviso = e,
                    }
                    cx.notify();
                });
            });
        })
        .detach();
        cx.notify();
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
                        if this.modal_kind == Some(FerrModalKind::Recortar)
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
                        format!(
                            "casou 1× na tela (certeza {})",
                            fmt_comma(r.confidence)
                        )
                    } else {
                        format!("casou {}× na tela", r.occurrences)
                    };
                    entity.update(cx, |this, cx| {
                        this.photo_working = false;
                        this.photo_locked = true;
                        this.photo_saved = true;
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
                        this.load_buttons(cx);
                        cx.notify();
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

    fn start_dest_capture(&mut self, cx: &mut Context<Self>) {
        let name = self.arr_nome_in.read(cx).value().trim().to_string();
        if name.is_empty() {
            self.aviso = "Digite o nome do botão que arrasta.".into();
            cx.notify();
            return;
        }
        let ancora = (!self.ancora.is_empty()).then(|| self.ancora.clone());
        let atraso = self.current_atraso(cx);
        self.busy = true;
        self.aviso = "Esperando para tirar a foto…".into();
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
                    let cap = capture_reference_interactive(&ctx, Some(atraso), hide_fn, show_fn)?;
                    let render_img = bgr_to_render_image(&cap.image);
                    Ok::<_, String>((cap.image.w, cap.image.h, cap.source, render_img))
                })
                .await;
            let () = cx.update(|cx| {
                entity.update(cx, |this, cx| {
                    this.busy = false;
                    match res {
                        Ok((w, h, origem, render_img)) => {
                            this.aviso.clear();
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
                            this.modal_kind = Some(FerrModalKind::Destino);
                        }
                        Err(e) => this.aviso = e,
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
                .spawn(async move {
                    save_drag_target_from_reference(&ctx, &name, pt, anc.as_deref())
                })
                .await;
            let () = cx.update(|cx| {
                entity.update(cx, |this, cx| {
                    this.photo_working = false;
                    match res {
                        Ok(r) => {
                            this.photo_locked = true;
                            this.photo_saved = true;
                            this.photo_info =
                                format!("Destino gravado {}: {}", r.como, r.destino);
                            this.photo_good = "pronto: veja em Botões.".into();
                            this.load_buttons(cx);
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

    fn measure_step(&mut self, step: &'static str, cx: &mut Context<Self>) {
        let name = self.cal_nome_in.read(cx).value().trim().to_string();
        if name.is_empty() {
            self.aviso = "Escolha o botão.".into();
            cx.notify();
            return;
        }
        if step != "normal" && self.cal_normal.is_none() {
            self.aviso = "Meça primeiro o passo 1 (normal).".into();
            cx.notify();
            return;
        }
        let atraso = self.current_atraso(cx);
        self.busy = true;
        self.aviso = "Esperando para tirar a foto…".into();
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
                    this.busy = false;
                    match res {
                        Ok(sat) => {
                            this.aviso.clear();
                            match step {
                                "normal" => {
                                    this.cal_normal = Some(sat);
                                    this.cal_cinza = None;
                                    this.cal_hover = None;
                                }
                                "cinza" => this.cal_cinza = Some(sat),
                                _ => this.cal_hover = Some(sat),
                            }
                            this.recompute_calibration();
                        }
                        Err(e) => this.aviso = e,
                    }
                    cx.notify();
                });
            });
        })
        .detach();
        cx.notify();
    }

    fn open_rule_map(&mut self, cx: &mut Context<Self>) {
        let atraso = self.current_atraso(cx);
        self.busy = true;
        self.aviso = "Esperando para tirar a foto…".into();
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
                    let map = build_rule_map(&ctx, Some(atraso), hide_fn, show_fn)?;
                    let render_img = bgr_to_render_image(&map.annotated_image);
                    Ok::<_, String>((map, render_img))
                })
                .await;
            let () = cx.update(|cx| {
                entity.update(cx, |this, cx| {
                    this.busy = false;
                    match res {
                        Ok((map, render_img)) => {
                            this.aviso.clear();
                            this.map_result = Some(map);
                            this.map_image = render_img;
                            this.modal_kind = Some(FerrModalKind::Mapa);
                        }
                        Err(e) => this.aviso = e,
                    }
                    cx.notify();
                });
            });
        })
        .detach();
        cx.notify();
    }

    fn run_diagnostic(&mut self, cx: &mut Context<Self>) {
        self.busy = true;
        self.diag_running = true;
        self.diag_result = None;
        self.aviso = "Esperando para tirar a foto…".into();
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
                .spawn(async move { run_game_diagnostic(&ctx, hide_fn, show_fn) })
                .await;
            let () = cx.update(|cx| {
                entity.update(cx, |this, cx| {
                    this.busy = false;
                    this.diag_running = false;
                    match res {
                        Ok(diag) => {
                            this.aviso.clear();
                            this.diag_result = Some(diag);
                        }
                        Err(e) => this.aviso = e,
                    }
                    cx.notify();
                });
            });
        })
        .detach();
        cx.notify();
    }

    fn render_suggest_input(
        &self,
        id_prefix: &'static str,
        drop_kind: FerrDropKind,
        input: &Entity<InputState>,
        items: &[String],
        pal: AppPalette,
        cx: &mut Context<Self>,
    ) -> Div {
        let input_w = if items.is_empty() { 200.0 } else { 174.0 };
        let mut wrap = div()
            .relative()
            .flex()
            .items_center()
            .child(div().w(px(input_w)).child(styled_input(input, pal)));

        if !items.is_empty() {
            wrap = wrap.child(
                div()
                    .id((id_prefix, 9999usize))
                    .h(px(34.0))
                    .w(px(26.0))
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
                        this.open_drop = if this.open_drop == Some(drop_kind) {
                            None
                        } else {
                            Some(drop_kind)
                        };
                        cx.notify();
                    }))
                    .child("▾"),
            );
        }

        if self.open_drop == Some(drop_kind) && !items.is_empty() {
            let inp_ent = input.clone();
            let mut inner_list = div().w_full().flex().flex_col();
            for (idx, item) in items.iter().enumerate() {
                let val = item.clone();
                let inp_clone = inp_ent.clone();
                inner_list = inner_list.child(
                    div()
                        .id((id_prefix, idx))
                        .px(px(10.0))
                        .py(px(7.0))
                        .text_size(px(13.0))
                        .text_color(pal.texto)
                        .cursor(CursorStyle::PointingHand)
                        .hover(move |s| s.bg(pal.botao))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            inp_clone.update(cx, |i, cx| i.set_value(val.clone(), window, cx));
                            if drop_kind == FerrDropKind::CalNome {
                                this.reset_calibration();
                            }
                            this.open_drop = None;
                            cx.notify();
                        }))
                        .child(item.clone()),
                );
            }
            let pop = div()
                .w(px(228.0))
                .max_h(px(220.0))
                .bg(pal.cartao)
                .border_1()
                .border_color(pal.borda)
                .p(px(4.0))
                .overflow_hidden()
                .flex()
                .flex_col()
                .child(
                    inner_list
                        .id((id_prefix, 8888usize))
                        .flex_1()
                        .min_h_0()
                        .overflow_y_scrollbar(),
                );
            wrap = wrap.child(
                div()
                    .absolute()
                    .top_full()
                    .left_0()
                    .mt(px(4.0))
                    .child(deferred_dropdown_with_shadow(
                        false,
                        pal.menu_shadow(),
                        pop.into_any_element(),
                    )),
            );
        }
        wrap
    }
}

impl Render for FerramentasPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let vp = window.viewport_size();
        let model = cx.global::<GlobalAppModel>().0.clone();
        let (pal, parado, game_seq, dismiss_seq, jogo_nome, janela_cfg, conf_cfg) = {
            let m = model.read(cx);
            let active_slug = m.active_game_slug();
            let jogo = m
                .games
                .iter()
                .find(|g| g.slug == active_slug)
                .map_or_else(|| "Geral".to_string(), |g| g.nome.clone());
            (
                AppPalette::for_tema(m.tema()),
                !m.run_status.running,
                m.game_changed_seq,
                m.dismiss_menus_seq,
                jogo,
                m.cfg_str("janela", "").trim().to_string(),
                m.cfg_f64("confianca", 0.8).clamp(0.3, 1.0),
            )
        };

        if game_seq != self.last_game_seq {
            self.last_game_seq = game_seq;
            self.sync_defaults_for_game(window, cx);
        }
        if dismiss_seq != self.last_dismiss_seq {
            self.last_dismiss_seq = dismiss_seq;
            self.open_drop = None;
        }

        let disabled = !parado || self.busy;
        let dica_espera = "Ao clicar, o programa se esconde, espera esse tempo (deixe o jogo como precisa estar) e tira a foto.";
        let cabeca_txt = format!(
            "Jogo: {jogo_nome} · {} · confiança {}",
            if janela_cfg.is_empty() {
                "tela inteira (sem janela configurada)".to_string()
            } else {
                format!("janela “{janela_cfg}”")
            },
            fmt_comma(conf_cfg),
        );

        let ferr_row = |label: &'static str, control: gpui_kit::AnyElement| -> Div {
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(10.0))
                .mb(px(8.0))
                .child(
                    div()
                        .min_w(px(190.0))
                        .text_size(px(13.0))
                        .text_color(pal.texto)
                        .child(label),
                )
                .child(control)
        };

        let card_heading = |title: &'static str, sub: String| -> Div {
            div()
                .flex()
                .flex_col()
                .child(
                    div()
                        .mb(px(12.0))
                        .text_size(px(14.0))
                        .font_weight(gpui_kit::FontWeight::BOLD)
                        .text_color(pal.texto)
                        .child(title),
                )
                .child(
                    div()
                        .mb(px(12.0))
                        .text_size(px(12.0))
                        .text_color(pal.mudo)
                        .child(sub),
                )
        };

        // ---- Card 1: Recortar um botão
        let rec_input = self.render_suggest_input(
            "ferr-rec-sug",
            FerrDropKind::RecNome,
            &self.rec_nome_in,
            &self.info.botoes,
            pal,
            cx,
        );
        let card_rec = card_box(pal)
            .child(card_heading(
                "Recortar um botão",
                format!("Salva a imagem do botão na pasta do jogo. {dica_espera}"),
            ))
            .child(ferr_row("Nome do botão", rec_input.into_any_element()))
            .child(ferr_row(
                "Espera antes da foto (s)",
                div()
                    .w(px(90.0))
                    .child(styled_input(&self.atraso_in, pal))
                    .into_any_element(),
            ))
            .child(
                div().flex().mt(px(12.0)).child(
                    btn(
                        "ferr-rec-btn",
                        "Capturar e recortar…",
                        BtnVariant::Primary,
                        BtnSize::Normal,
                        disabled,
                        pal,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.start_crop_capture(cx);
                    })),
                ),
            );

        // ---- Card 2: Definir o destino de um arrasto
        let arr_input = self.render_suggest_input(
            "ferr-arr-sug",
            FerrDropKind::ArrNome,
            &self.arr_nome_in,
            &self.info.botoes,
            pal,
            cx,
        );
        let mut anc_select = div().relative().w(px(280.0)).child(
            div()
                .id("ferr-anc-sel")
                .w_full()
                .h(px(34.0))
                .px(px(12.0))
                .bg(pal.campo)
                .border_1()
                .border_color(pal.borda)
                .flex()
                .items_center()
                .justify_between()
                .gap(px(10.0))
                .text_size(px(13.0))
                .text_color(pal.texto)
                .cursor(CursorStyle::PointingHand)
                .on_click(cx.listener(|this, _, _, cx| {
                    cx.stop_propagation();
                    this.open_drop = if this.open_drop == Some(FerrDropKind::Ancora) {
                        None
                    } else {
                        Some(FerrDropKind::Ancora)
                    };
                    cx.notify();
                }))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .child(if self.ancora.is_empty() {
                            "nenhuma (usar a janela do jogo)".to_string()
                        } else {
                            self.ancora.clone()
                        }),
                )
                .child(div().text_size(px(10.0)).text_color(pal.mudo).child("▾")),
        );
        if self.open_drop == Some(FerrDropKind::Ancora) {
            let mut inner_list = div()
                .w_full()
                .flex()
                .flex_col()
                .child(
                    div()
                        .id("ferr-anc-none")
                        .px(px(10.0))
                        .py(px(7.0))
                        .text_size(px(13.0))
                        .text_color(pal.texto)
                        .cursor(CursorStyle::PointingHand)
                        .hover(move |s| s.bg(pal.botao))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.ancora.clear();
                            this.open_drop = None;
                            cx.notify();
                        }))
                        .child("nenhuma (usar a janela do jogo)"),
                );
            for (idx, a) in self.info.ancoras.iter().enumerate() {
                let ac = a.clone();
                inner_list = inner_list.child(
                    div()
                        .id(("ferr-anc-opt", idx))
                        .px(px(10.0))
                        .py(px(7.0))
                        .text_size(px(13.0))
                        .text_color(pal.texto)
                        .cursor(CursorStyle::PointingHand)
                        .hover(move |s| s.bg(pal.botao))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.ancora = ac.clone();
                            this.open_drop = None;
                            cx.notify();
                        }))
                        .child(a.clone()),
                );
            }
            let pop = div()
                .w(px(280.0))
                .max_h(px(220.0))
                .bg(pal.cartao)
                .border_1()
                .border_color(pal.borda)
                .p(px(4.0))
                .overflow_hidden()
                .flex()
                .flex_col()
                .child(
                    inner_list
                        .id("ferr-anc-list")
                        .flex_1()
                        .min_h_0()
                        .overflow_y_scrollbar(),
                );
            anc_select = anc_select.child(
                div()
                    .absolute()
                    .top_full()
                    .left_0()
                    .mt(px(4.0))
                    .child(deferred_dropdown_with_shadow(
                        false,
                        pal.menu_shadow(),
                        pop.into_any_element(),
                    )),
            );
        }

        let card_dest = card_box(pal)
            .child(card_heading(
                "Definir o destino de um arrasto",
                format!(
                    "Clique na foto onde o botão deve ser solto. Grava no botoes.json (dá para desfazer na página Botões). {dica_espera}"
                ),
            ))
            .child(ferr_row("Botão que arrasta", arr_input.into_any_element()))
            .child(ferr_row("Âncora", anc_select.into_any_element()))
            .child(
                div().flex().mt(px(12.0)).child(
                    btn(
                        "ferr-dest-btn",
                        "Capturar e escolher o destino…",
                        BtnVariant::Primary,
                        BtnSize::Normal,
                        disabled,
                        pal,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.start_dest_capture(cx);
                    })),
                ),
            );

        // ---- Card 3: Calibrar o cinza (3 live steps)
        let cal_input = self.render_suggest_input(
            "ferr-cal-sug",
            FerrDropKind::CalNome,
            &self.cal_nome_in,
            &self.info.pngs,
            pal,
            cx,
        );
        let step_rows = [
            (
                "normal",
                "1. Normal",
                "Deixe o botão colorido (normal) e à vista.",
                self.cal_normal,
                "ferr-cal-m0",
            ),
            (
                "cinza",
                "2. Cinza",
                "Deixe o botão cinza (como fica quando não dá para usar).",
                self.cal_cinza,
                "ferr-cal-m1",
            ),
            (
                "hover",
                "3. Hover (opcional)",
                "Ponha o mouse em cima do botão normal depois de clicar: você tem a espera para isso.",
                self.cal_hover,
                "ferr-cal-m2",
            ),
        ];
        let mut steps_col = div().w_full().flex().flex_col();
        for (step_id, title, tip, val_opt, btn_id) in step_rows {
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
                            .child(div().text_size(px(12.0)).text_color(pal.mudo).child(tip)),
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
                            disabled,
                            pal,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.measure_step(step_id, cx);
                        })),
                    ),
            );
        }
        let mut card_cal = card_box(pal)
            .child(card_heading(
                "Calibrar o cinza",
                format!(
                    "Mede a cor do botão normal e cinza para achar o valor de queda_saturacao da regra. {dica_espera}"
                ),
            ))
            .child(ferr_row("Botão (com imagem)", cal_input.into_any_element()))
            .child(steps_col);

        if self.cal_rec.is_some() || !self.cal_warns.is_empty() {
            let mut res_col = div().flex().flex_col().gap(px(4.0)).mt(px(8.0));
            if let Some(rec) = self.cal_rec {
                res_col = res_col.child(
                    div()
                        .text_size(px(13.0))
                        .text_color(pal.ok)
                        .child(format!("Recomendado: queda_saturacao = {}", fmt_comma(rec))),
                );
            }
            for w in &self.cal_warns {
                res_col = res_col.child(
                    div()
                        .text_size(px(13.0))
                        .text_color(pal.aviso)
                        .child(format!("⚠ {w}")),
                );
            }
            card_cal = card_cal.child(res_col);
        }

        card_cal = card_cal.child(
            div().flex().mt(px(12.0)).child(
                btn(
                    "ferr-cal-save",
                    "Gravar na regra",
                    BtnVariant::Primary,
                    BtnSize::Normal,
                    disabled || self.cal_rec.is_none(),
                    pal,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    let (Some(n), Some(g)) = (this.cal_normal, this.cal_cinza) else {
                        return;
                    };
                    let name = this.cal_nome_in.read(cx).value().trim().to_string();
                    if name.is_empty() {
                        this.aviso = "Escolha o botão.".into();
                        cx.notify();
                        return;
                    }
                    let model = cx.global::<GlobalAppModel>().0.clone();
                    let ctx = model.read(cx).ctx.clone();
                    match calibrate_saturation(n, g, this.cal_hover, Some((&ctx, &name))) {
                        Ok((Some(_), _)) => this.aviso = format!("Gravado em “{name}”."),
                        Ok((None, _)) => this.aviso = "Nada para gravar.".into(),
                        Err(e) => this.aviso = e,
                    }
                    cx.notify();
                })),
            ),
        );

        // ---- Card 4: Mapa de regras
        let card_mapa = card_box(pal)
            .child(card_heading(
                "Mapa de regras",
                format!(
                    "Mostra a foto do jogo com a caixa de cada botão reconhecido, a ação da regra e os destinos dos arrastos. {dica_espera}"
                ),
            ))
            .child(
                div().flex().mt(px(12.0)).child(
                    btn(
                        "ferr-mapa-btn",
                        "Capturar e mostrar o mapa…",
                        BtnVariant::Primary,
                        BtnSize::Normal,
                        disabled,
                        pal,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.open_rule_map(cx);
                    })),
                ),
            );

        // ---- Card 5: Diagnóstico
        let mut card_diag = card_box(pal)
            .child(card_heading(
                "Diagnóstico",
                "Confere se tudo está pronto: mouse e escala da tela, janela do jogo, captura, OCR, imagens dos botões e o botoes.json. Salva diagnostico.txt ao lado do programa.".to_string(),
            ))
            .child(
                div().flex().mt(px(12.0)).child(
                    btn(
                        "ferr-diag-btn",
                        "Rodar diagnóstico",
                        BtnVariant::Primary,
                        BtnSize::Normal,
                        disabled,
                        pal,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.run_diagnostic(cx);
                    })),
                ),
            );
        if self.diag_running {
            card_diag = card_diag.child(
                div()
                    .mt(px(8.0))
                    .text_size(px(12.0))
                    .text_color(pal.mudo)
                    .child("Conferindo (a janela do programa se esconde por um instante)…"),
            );
        } else if let Some(ref diag) = self.diag_result {
            let mut res_col = div().flex().flex_col().gap(px(4.0)).mt(px(8.0));
            for l in &diag.linhas {
                let (sym, color) = match l.nivel.as_str() {
                    "ok" => ("✔", pal.suave),
                    "aviso" => ("⚠", pal.aviso),
                    _ => ("✖", pal.perigo_texto),
                };
                res_col = res_col.child(
                    div()
                        .text_size(px(13.0))
                        .text_color(color)
                        .child(format!("{sym} {}", l.texto)),
                );
            }
            if let Some(ref arq) = diag.arquivo {
                res_col = res_col.child(
                    div()
                        .text_size(px(12.0))
                        .text_color(pal.mudo)
                        .child(format!(
                            "Relatório salvo em {arq} (mande esse arquivo se precisar de ajuda)."
                        )),
                );
            }
            card_diag = card_diag.child(res_col);
        }

        let mut inner = div()
            .flex()
            .flex_col()
            .child(
                div()
                    .my(px(12.0))
                    .text_size(px(12.0))
                    .text_color(pal.mudo)
                    .child(cabeca_txt),
            );
        if !parado {
            inner = inner.child(
                div()
                    .my(px(13.0))
                    .text_size(px(13.0))
                    .text_color(pal.aviso)
                    .child("Pare a função atual para usar as ferramentas."),
            );
        }
        inner = inner.child(
            div()
                .flex()
                .flex_col()
                .gap(px(14.0))
                .child(card_rec)
                .child(card_dest)
                .child(card_cal)
                .child(card_mapa)
                .child(card_diag),
        );

        if !self.aviso.is_empty() {
            inner = inner.child(
                div()
                    .mt(px(12.0))
                    .text_size(px(12.0))
                    .text_color(pal.mudo)
                    .child(self.aviso.clone()),
            );
        }

        let mut root = div()
            .w_full()
            .min_w_0()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    if this.open_drop.is_some() {
                        this.open_drop = None;
                        cx.notify();
                    }
                }),
            )
            .child(inner);

        if self.modal_kind != self.last_modal_kind {
            self.last_modal_kind = self.modal_kind;
            if self.modal_kind.is_some() {
                self.modal_focus.focus(window, cx);
            }
        }
        if let Some(mk) = self.modal_kind {
            let max_mw = (vp.width * 0.94).min(px(1100.0)).max(px(320.0));
            let max_mh = (vp.height * 0.94).max(px(260.0));
            let avail_w = (f32::from(max_mw) - 48.0).max(260.0);
            let avail_h = (f32::from(vp.height) * 0.56).max(180.0);

            let dialog = match mk {
                FerrModalKind::Mapa => {
                    if let Some(ref map) = self.map_result {
                        render_rule_map_dialog(
                            "ferr-map-close",
                            map,
                            self.map_image.as_ref(),
                            vp,
                            pal,
                            cx.listener(|this, _, _, cx| {
                                this.modal_kind = None;
                                cx.notify();
                            }),
                        )
                    } else {
                        div()
                    }
                }
                FerrModalKind::Recortar | FerrModalKind::Destino => {
                    let is_crop = mk == FerrModalKind::Recortar;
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
                                .text_size(px(12.0))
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
                        let mut frame = div()
                            .id("ferr-photo-stage")
                            .relative()
                            .w(px(box_w + 2.0))
                            .h(px(box_h + 2.0))
                            .cursor(if self.photo_locked {
                                CursorStyle::Arrow
                            } else {
                                CursorStyle::Crosshair
                            })
                            .cursor(if is_crop {
                                self.crop.cursor(self.photo_locked)
                            } else if self.photo_locked {
                                CursorStyle::Arrow
                            } else {
                                CursorStyle::Crosshair
                            })
                            .border_1()
                            .border_color(pal.borda)
                            .child(img(im.clone()).w(px(box_w)).h(px(box_h)))
                            .child(
                                div().absolute().inset_0().child(canvas(
                                    move |bounds, _, _| {
                                        bcell.set(Some(bounds));
                                    },
                                    |_, (), _, _| {},
                                )),
                            )
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, ev: &gpui_kit::MouseDownEvent, window, cx| {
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
                                            })
                                            .unwrap_or(CropHit::Outside);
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
                                            CropHit::Outside => CropDrag::New { start: (ix, iy) },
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
                                }),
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

                        if is_crop
                            && let Some(overlay) = render_crop_overlay(&self.crop, box_w, box_h, scale)
                        {
                            frame = frame.child(overlay);
                        }
                        if !is_crop
                            && let Some((px_x, px_y)) = self.dest_point
                        {
                            frame = frame.child(render_red_crosshair(
                                px_x as f32 * scale,
                                px_y as f32 * scale,
                            ));
                        }
                        body = body.child(frame);
                    }

                    if is_crop && !self.photo_saved {
                        let num_field = |label: &'static str, inp: &Entity<InputState>| {
                            div()
                                .flex()
                                .items_center()
                                .gap(px(5.0))
                                .child(
                                    div()
                                        .text_size(px(12.0))
                                        .text_color(pal.mudo)
                                        .child(label),
                                )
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
                            "ferr-photo-close",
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
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.modal_kind = None;
                            this.photo_image = None;
                            this.crop.source_bgr = None;
                            this.crop_anim_task = None;
                            this.map_image = None;
                            this.map_result = None;
                            this.crop.cancel_drag();
                            cx.notify();
                        })),
                    );
                    if !self.photo_saved {
                        footer = footer.child(
                            btn(
                                "ferr-photo-ok",
                                ok_label,
                                BtnVariant::Primary,
                                BtnSize::Normal,
                                ok_disabled,
                                pal,
                            )
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if is_crop {
                                    this.save_crop_selection(false, cx);
                                } else {
                                    this.save_dest_point(cx);
                                }
                            })),
                        );
                    }

                    div()
                        .w(max_mw)
                        .max_w(max_mw)
                        .max_h(max_mh)
                        .shadow(pal.menu_shadow())
                        .bg(pal.cartao)
                        .border_1()
                        .border_color(pal.borda)
                        .px(px(24.0))
                        .py(px(22.0))
                        .flex()
                        .flex_col()
                        .gap(px(10.0))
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
            };

            let dialog = dialog
                .track_focus(&self.modal_focus)
                .on_mouse_up(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| {
                        if this.crop.drag.is_some() {
                            this.crop.cancel_drag();
                            cx.notify();
                        }
                    }),
                )
                .on_key_down(cx.listener(|this, ev: &gpui_kit::KeyDownEvent, window, cx| {
                    let key = ev.keystroke.key.as_str();
                    if key == "escape" {
                        if this.modal_kind == Some(FerrModalKind::Recortar)
                            && !this.photo_saved
                            && !this.photo_working
                            && this.crop.rect.is_some()
                        {
                            this.crop.reset();
                            this.crop_anim_task = None;
                            this.photo_info = "Seleção cancelada. Arraste um retângulo sobre o botão.".into();
                            this.sync_crop_inputs(window, cx);
                            cx.notify();
                            return;
                        }
                        if !this.photo_working {
                            this.modal_kind = None;
                            this.last_modal_kind = None;
                            this.crop.cancel_drag();
                            cx.notify();
                        }
                        return;
                    }
                    if this.modal_kind == Some(FerrModalKind::Recortar)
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
                }));

            root = root.child(modal_overlay_ex(
                "ferr-modal",
                window,
                0x0000_008c,
                None,
                dialog.into_any_element(),
            ));
        }

        root
    }
}
