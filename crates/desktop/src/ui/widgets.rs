//! Reusable flat UI primitives matching the exact CSS design system of v0.43.0.

use crate::theme::{AppPalette, opaque_blend, opaque_hover};
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    Anchor, AnyElement, App, BoxShadow, ClickEvent, CursorStyle, Div, ElementId, Entity,
    FontFeatures, InteractiveElement as _, IntoElement, MouseButton, MouseDownEvent,
    ParentElement as _, Pixels, RenderImage, SharedString, Stateful, StatefulInteractiveElement as _,
    StyleRefinement, Styled as _, StyledImage as _, Window, anchored, deferred, div, img,
    linear_color_stop, linear_gradient, point, px, rgba, svg,
};
use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BtnVariant {
    Default,
    Primary,
    Record,
    Danger,
    /// Flat subtle button (`.btn.leve { background: transparent }`).
    Subtle,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BtnSize {
    Normal,
    Large,
}

#[must_use]
pub fn is_auto_narrow(vp_width: Pixels) -> bool {
    vp_width <= px(1100.0)
}

#[must_use]
pub fn is_kpi_compact(vp_width: Pixels) -> bool {
    vp_width <= px(820.0)
}

fn btn_colors(
    variant: BtnVariant,
    pal: AppPalette,
) -> (gpui_kit::Hsla, gpui_kit::Hsla, gpui_kit::Hsla) {
    match variant {
        BtnVariant::Default => (pal.botao, pal.texto, opaque_hover(pal.botao)),
        BtnVariant::Primary => (pal.acento, pal.sobre_acento, opaque_hover(pal.acento)),
        BtnVariant::Record => (pal.gravar, pal.sobre_gravar, opaque_hover(pal.gravar)),
        BtnVariant::Danger => (
            pal.perigo_fundo,
            pal.perigo_texto,
            opaque_hover(pal.perigo_fundo),
        ),
        BtnVariant::Subtle => (
            gpui_kit::transparent_black(),
            pal.texto,
            gpui_kit::transparent_black(),
        ),
    }
}

pub struct UiButton {
    inner: Stateful<Div>,
    disabled: bool,
}

impl UiButton {
    pub fn on_click(
        mut self,
        listener: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        if self.disabled {
            self.inner = self.inner.on_click(|_, _, cx| cx.stop_propagation());
        } else {
            self.inner = self.inner.on_click(listener);
        }
        self
    }

    pub fn on_mouse_down(
        mut self,
        button: MouseButton,
        listener: impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        if !self.disabled {
            self.inner = self.inner.on_mouse_down(button, listener);
        }
        self
    }
}

impl gpui_kit::Styled for UiButton {
    fn style(&mut self) -> &mut StyleRefinement {
        self.inner.style()
    }
}

impl IntoElement for UiButton {
    type Element = Stateful<Div>;

    fn into_element(self) -> Self::Element {
        self.inner
    }
}

fn btn_padding(size: BtnSize) -> (Pixels, Pixels, Pixels) {
    match size {
        BtnSize::Normal => (px(8.0), px(14.0), px(12.0)),
        BtnSize::Large => (px(12.0), px(22.0), px(14.0)),
    }
}

fn apply_btn_interactive(
    mut el: Stateful<Div>,
    variant: BtnVariant,
    hover_bg: gpui_kit::Hsla,
    disabled: bool,
    pal: AppPalette,
) -> UiButton {
    if disabled {
        el = el.opacity(0.45).cursor(CursorStyle::Arrow);
    } else if matches!(variant, BtnVariant::Subtle) {
        let hover_fg = opaque_hover(pal.texto);
        el = el
            .cursor(CursorStyle::PointingHand)
            .hover(move |s| s.text_color(hover_fg));
    } else {
        el = el
            .cursor(CursorStyle::PointingHand)
            .hover(move |s| s.bg(hover_bg));
    }
    UiButton {
        inner: el,
        disabled,
    }
}

pub fn btn(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    variant: BtnVariant,
    size: BtnSize,
    disabled: bool,
    pal: AppPalette,
) -> UiButton {
    let (bg, fg, hover_bg) = btn_colors(variant, pal);
    let (py, px_pad, font_sz) = btn_padding(size);
    let mut el = div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .gap(px(6.0))
        .bg(bg)
        .text_color(fg)
        .text_size(font_sz)
        .px(px_pad)
        .py(py)
        .whitespace_nowrap()
        .child(label.into());

    if matches!(variant, BtnVariant::Primary | BtnVariant::Record) {
        el = el.font_weight(gpui_kit::FontWeight::SEMIBOLD);
    }
    apply_btn_interactive(el, variant, hover_bg, disabled, pal)
}

pub fn btn_with_icon(
    id: impl Into<ElementId>,
    icon_path: &'static str,
    label: impl Into<SharedString>,
    variant: BtnVariant,
    size: BtnSize,
    disabled: bool,
    pal: AppPalette,
) -> UiButton {
    let (bg, fg, hover_bg) = btn_colors(variant, pal);
    let (py, px_pad, font_sz) = btn_padding(size);
    let icon_sz = match size {
        BtnSize::Large => px(14.0),
        BtnSize::Normal => px(12.0),
    };
    let mut el = div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .gap(px(6.0))
        .bg(bg)
        .text_color(fg)
        .text_size(font_sz)
        .px(px_pad)
        .py(py)
        .whitespace_nowrap()
        .child(svg().path(icon_path).size(icon_sz).text_color(fg))
        .child(label.into());

    if matches!(variant, BtnVariant::Primary | BtnVariant::Record) {
        el = el.font_weight(gpui_kit::FontWeight::SEMIBOLD);
    }
    apply_btn_interactive(el, variant, hover_bg, disabled, pal)
}

pub fn icon_only_btn(
    id: impl Into<ElementId>,
    icon_path: &'static str,
    variant: BtnVariant,
    size: BtnSize,
    disabled: bool,
    pal: AppPalette,
) -> UiButton {
    let (bg, fg, hover_bg) = btn_colors(variant, pal);
    let (py, px_pad, font_sz) = btn_padding(size);
    let (icon_sz, strut_h) = match size {
        BtnSize::Large => (px(14.0), px(17.0)),
        BtnSize::Normal => (px(12.0), px(15.0)),
    };
    let el = div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .bg(bg)
        .text_color(fg)
        .text_size(font_sz)
        .px(px_pad)
        .py(py)
        .child(
            div()
                .h(strut_h)
                .flex()
                .items_center()
                .justify_center()
                .child(svg().path(icon_path).size(icon_sz).text_color(fg)),
        );

    apply_btn_interactive(el, variant, hover_bg, disabled, pal)
}

pub fn set_input_height(mut inp: Input, height: Pixels) -> Input {
    inp.style().size.height = Some(height.into());
    inp
}

pub fn tabular_nums<T: gpui_kit::Styled>(mut el: T) -> T {
    static TNUM: std::sync::LazyLock<FontFeatures> =
        std::sync::LazyLock::new(|| FontFeatures(Arc::new(vec![("tnum".into(), 1)])));
    el.style().text.font_features = Some(TNUM.clone());
    el
}

pub fn square_checkbox(
    id: impl Into<ElementId>,
    checked: bool,
    disabled: bool,
    pal: AppPalette,
    on_toggle: impl Fn(bool, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let (bg, border_c) = if checked {
        (pal.acento, pal.acento)
    } else {
        (pal.campo, pal.borda)
    };
    let mut el = div()
        .id(id)
        .size(px(14.0))
        .flex_shrink_0()
        .rounded(px(2.0))
        .border_1()
        .border_color(border_c)
        .bg(bg)
        .flex()
        .items_center()
        .justify_center()
        .text_size(px(10.0))
        .line_height(px(10.0))
        .font_weight(gpui_kit::FontWeight::BOLD)
        .text_color(pal.sobre_acento);
    if checked {
        el = el.child("✓");
    }
    if disabled {
        el = el.opacity(0.45).cursor(CursorStyle::Arrow);
    } else {
        el = el
            .cursor(CursorStyle::PointingHand)
            .on_click(move |_, window, cx| on_toggle(!checked, window, cx));
    }
    el
}

pub fn styled_input(state: &Entity<InputState>, pal: AppPalette) -> Input {
    let inp = Input::new(state)
        .bg(pal.campo)
        .border_color(pal.borda)
        .px(px(12.0))
        .py(px(8.0))
        .text_size(px(13.0))
        .line_height(px(16.0));
    set_input_height(inp, px(34.0))
}

pub fn styled_input_disabled(state: &Entity<InputState>, disabled: bool, pal: AppPalette) -> Input {
    styled_input(state, pal)
        .disabled(disabled)
        .when(disabled, |el| el.opacity(0.45))
}

pub fn card_box(pal: AppPalette) -> Div {
    div()
        .w_full()
        .min_w_0()
        .flex()
        .flex_col()
        .bg(pal.cartao)
        .border_1()
        .border_color(pal.borda)
        .px(px(20.0))
        .py(px(18.0))
}

pub fn section_heading(title: impl Into<SharedString>, sub: Option<&str>, pal: AppPalette) -> Div {
    let mut d = div()
        .w_full()
        .min_w_0()
        .flex()
        .flex_col()
        .gap(px(4.0))
        .child(
            div()
                .text_size(px(14.0))
                .font_weight(gpui_kit::FontWeight::BOLD)
                .text_color(pal.texto)
                .child(title.into()),
        );
    if let Some(s) = sub
        && !s.is_empty()
    {
        d = d.child(
            div()
                .w_full()
                .min_w_0()
                .text_size(px(12.0))
                .text_color(pal.mudo)
                .child(s.to_string()),
        );
    }
    d
}

pub fn error_field_banner(msg: impl Into<SharedString>, pal: AppPalette) -> Div {
    div()
        .w_full()
        .min_w_0()
        .flex()
        .items_center()
        .gap(px(8.0))
        .rounded(px(7.0))
        .px(px(10.0))
        .py(px(7.0))
        .bg(pal.perigo_fundo)
        .text_color(pal.perigo_texto)
        .text_size(px(12.0))
        .child(msg.into())
}

pub fn form_row_with_error(
    label: impl Into<SharedString>,
    help: Option<&str>,
    error: Option<&str>,
    control: AnyElement,
    pal: AppPalette,
) -> Div {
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
                .child(label.into()),
        )
        .child(div().flex_1().min_w_0().child(control));

    let has_help = help.is_some_and(|s| !s.is_empty());
    let has_err = error.is_some_and(|s| !s.is_empty());
    let mut wrap = div()
        .w_full()
        .min_w_0()
        .flex()
        .flex_col()
        .gap(px(4.0))
        .mt(px(14.0))
        .child(row1);

    if has_help || has_err {
        let mut row2 = div()
            .w_full()
            .min_w_0()
            .pl(px(206.0))
            .flex()
            .flex_col();
        if let Some(h) = help
            && !h.is_empty()
        {
            row2 = row2.child(
                div()
                    .w_full()
                    .min_w_0()
                    .text_size(px(11.5))
                    .text_color(pal.mudo)
                    .child(h.to_string()),
            );
        }
        if let Some(e) = error
            && !e.is_empty()
        {
            row2 = row2.child(error_field_banner(e.to_string(), pal).mt(px(6.0)));
        }
        wrap = wrap.child(row2);
    }

    wrap
}

pub fn form_row(
    label: impl Into<SharedString>,
    help: Option<&str>,
    control: AnyElement,
    pal: AppPalette,
) -> Div {
    form_row_with_error(label, help, None, control, pal)
}

pub fn segmented_buttons<T: Clone + PartialEq + 'static, S: AsRef<str>>(
    id_prefix: &'static str,
    options: &[(T, S)],
    current: &T,
    disabled: bool,
    pal: AppPalette,
    on_select: impl Fn(T, &mut Window, &mut App) + Clone + 'static,
) -> Div {
    let mut row = div()
        .flex()
        .items_center()
        .border_1()
        .border_color(pal.borda)
        .bg(pal.campo);

    let len = options.len();
    for (idx, (val, label)) in options.iter().enumerate() {
        let active = val == current;
        let val_clone = val.clone();
        let cb = on_select.clone();
        let mut item = div()
            .id((id_prefix, idx))
            .px(px(14.0))
            .py(px(8.0))
            .text_size(px(12.0))
            .whitespace_nowrap()
            .child(label.as_ref().to_string());

        if idx + 1 < len {
            item = item.border_r_1().border_color(pal.borda);
        }
        let (bg, fg) = if active {
            (pal.acento, pal.sobre_acento)
        } else {
            (pal.campo, pal.suave)
        };
        item = item.bg(bg).text_color(fg);
        if active {
            item = item.font_weight(gpui_kit::FontWeight::SEMIBOLD);
        }
        if disabled {
            item = item.opacity(0.45).cursor(CursorStyle::Arrow);
        } else {
            item = item
                .cursor(CursorStyle::PointingHand)
                .on_click(move |_, window, cx| cb(val_clone.clone(), window, cx));
        }
        row = row.child(item);
    }
    row
}

pub fn toggle_switch(
    id: impl Into<ElementId>,
    checked: bool,
    disabled: bool,
    pal: AppPalette,
    on_toggle: impl Fn(bool, &mut Window, &mut App) + 'static,
) -> gpui_kit::Stateful<Div> {
    let (base_track, base_border, base_knob) = if checked {
        (pal.acento, pal.acento, pal.sobre_acento)
    } else {
        (pal.campo, pal.borda, pal.mudo)
    };
    let (track_bg, border_c, knob_bg) = if disabled {
        (
            opaque_blend(base_track, pal.cartao, 0.45),
            opaque_blend(base_border, pal.cartao, 0.45),
            opaque_blend(base_knob, pal.cartao, 0.45),
        )
    } else {
        (base_track, base_border, base_knob)
    };
    let mut el = div()
        .id(id)
        .w(px(30.0))
        .h(px(18.0))
        .flex_shrink_0()
        .rounded(px(9.0))
        .bg(track_bg)
        .border_1()
        .border_color(border_c)
        .p(px(2.0))
        .flex()
        .items_center()
        .when(checked, gpui_kit::Styled::justify_end)
        .when(!checked, gpui_kit::Styled::justify_start)
        .child(div().size(px(12.0)).rounded_full().bg(knob_bg));

    if disabled {
        el = el.cursor(CursorStyle::Arrow);
    } else {
        el = el
            .cursor(CursorStyle::PointingHand)
            .on_click(move |_, window, cx| on_toggle(!checked, window, cx));
    }
    el
}

pub fn thumbnail_box(thumb: Option<Arc<RenderImage>>, grande: bool, pal: AppPalette) -> Div {
    let (w, h) = if grande {
        (px(110.0), px(72.0))
    } else {
        (px(56.0), px(40.0))
    };
    let box_div = div()
        .w(w)
        .h(h)
        .flex_shrink_0()
        .bg(pal.botao)
        .flex()
        .items_center()
        .justify_center()
        .overflow_hidden();

    if let Some(image) = thumb {
        box_div.child(
            img(image)
                .max_w(w)
                .max_h(h)
                .object_fit(gpui_kit::ObjectFit::Contain),
        )
    } else {
        box_div.child(div().text_size(px(10.0)).text_color(pal.mudo).child("img"))
    }
}

pub fn kbd_badge(text: impl Into<SharedString>, active: bool, pal: AppPalette) -> Div {
    let mut el = div()
        .min_w(px(30.0))
        .px(px(10.0))
        .pt(px(7.0))
        .pb(px(8.0))
        .rounded(px(7.0))
        .border_1()
        .border_b(px(3.0))
        .border_color(if active { pal.acento } else { pal.borda })
        .text_center()
        .text_size(px(12.0))
        .line_height(px(12.0))
        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
        .text_color(if active { pal.acento } else { pal.texto })
        .child(text.into());
    if active {
        el = el
            .bg(opaque_blend(gpui_kit::rgb(0x5b8cff).into(), pal.cartao, 0.12))
            .shadow(vec![BoxShadow {
                color: rgba(0x5b8c_ff26).into(),
                offset: point(px(0.0), px(0.0)),
                blur_radius: px(0.0),
                spread_radius: px(3.0),
                inset: false,
            }]);
    } else {
        el = el.bg(linear_gradient(
            180.0,
            linear_color_stop(pal.botao, 0.0),
            linear_color_stop(pal.campo, 1.0),
        ));
    }
    el
}

pub fn kbd_badge_waiting(pal: AppPalette) -> Div {
    div()
        .min_w(px(30.0))
        .px(px(10.0))
        .pt(px(7.0))
        .pb(px(8.0))
        .rounded(px(7.0))
        .border_1()
        .border_dashed()
        .border_color(pal.borda)
        .text_center()
        .text_size(px(12.0))
        .line_height(px(12.0))
        .font_weight(gpui_kit::FontWeight::NORMAL)
        .text_color(pal.mudo)
        .child("?")
}

pub fn left_accent_stripe(pal: AppPalette) -> Div {
    div()
        .absolute()
        .left_0()
        .top_0()
        .bottom_0()
        .w(px(3.0))
        .bg(pal.acento)
}

pub fn deferred_dropdown_with_shadow(
    anchor_right: bool,
    shadow: Vec<BoxShadow>,
    menu: AnyElement,
) -> AnyElement {
    let anchor = if anchor_right {
        Anchor::TopRight
    } else {
        Anchor::TopLeft
    };
    deferred(
        anchored()
            .anchor(anchor)
            .snap_to_window_with_margin(px(8.0))
            .child(
                div()
                    .occlude()
                    .shadow(shadow)
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(menu),
            ),
    )
    .with_priority(5)
    .into_any_element()
}

pub fn modal_overlay_priority(
    id: impl Into<ElementId>,
    window: &Window,
    backdrop_alpha: u32,
    priority: usize,
    on_backdrop_click: Option<Box<dyn Fn(&mut Window, &mut App) + 'static>>,
    content: AnyElement,
) -> AnyElement {
    let vp = window.viewport_size();
    let inner = div()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(content);
    let mut overlay = div()
        .id(id)
        .occlude()
        .w(vp.width)
        .h(vp.height)
        .bg(rgba(backdrop_alpha))
        .flex()
        .items_center()
        .justify_center()
        .child(inner);
    if let Some(cb) = on_backdrop_click {
        overlay = overlay.on_mouse_down(MouseButton::Left, move |_, window, cx| cb(window, cx));
    }
    deferred(
        anchored()
            .position(point(px(0.0), px(0.0)))
            .snap_to_window()
            .child(overlay),
    )
    .with_priority(priority)
    .into_any_element()
}

pub fn modal_overlay_ex(
    id: impl Into<ElementId>,
    window: &Window,
    backdrop_alpha: u32,
    on_backdrop_click: Option<Box<dyn Fn(&mut Window, &mut App) + 'static>>,
    content: AnyElement,
) -> AnyElement {
    modal_overlay_priority(id, window, backdrop_alpha, 10, on_backdrop_click, content)
}

pub fn modal_overlay(id: impl Into<ElementId>, window: &Window, content: AnyElement) -> AnyElement {
    modal_overlay_ex(id, window, 0x0000_008c, None, content)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn responsive_breakpoints_match_css_thresholds() {
        assert!(is_auto_narrow(px(960.0)));
        assert!(is_auto_narrow(px(1100.0)));
        assert!(!is_auto_narrow(px(1101.0)));

        assert!(is_kpi_compact(px(820.0)));
        assert!(!is_kpi_compact(px(821.0)));
        assert!(!is_kpi_compact(px(960.0)));
    }
}
