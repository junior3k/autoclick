//! Reusable flat UI primitives matching the exact CSS design system of v0.43.0.

use crate::theme::{AppPalette, opaque_blend, opaque_hover};
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    Anchor, AnyElement, App, CursorStyle, Div, ElementId, Entity, InteractiveElement as _,
    IntoElement, MouseButton, ParentElement as _, Pixels, RenderImage, SharedString,
    StatefulInteractiveElement as _, Styled as _, StyledImage as _, Window, anchored, deferred,
    div, img, point, px, svg,
};
use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BtnVariant {
    Default,
    Primary,
    Record,
    Danger,
    /// Flat subtle button on card surface (`--cartao`), hover `--botao`, no border.
    Subtle,
    /// Flat subtle button on page surface (`--bg`), hover `--botao`, no border.
    SubtleBg,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BtnSize {
    Small,
    Normal,
    Large,
}

#[must_use]
pub fn is_auto_narrow(vp_width: Pixels) -> bool {
    vp_width < px(1100.0)
}

#[must_use]
pub fn is_form_stacked(vp_width: Pixels) -> bool {
    vp_width < px(860.0)
}

#[must_use]
pub fn is_kpi_compact(vp_width: Pixels) -> bool {
    vp_width < px(1030.0)
}

#[must_use]
pub fn page_pad_x(vp_width: Pixels) -> Pixels {
    if vp_width < px(840.0) {
        px(20.0)
    } else {
        px(32.0)
    }
}

fn btn_colors(
    variant: BtnVariant,
    disabled: bool,
    pal: AppPalette,
) -> (gpui_kit::Hsla, gpui_kit::Hsla, gpui_kit::Hsla) {
    let (base_bg, base_fg, surface, hover_bg) = match variant {
        BtnVariant::Default => (
            pal.botao,
            pal.texto,
            pal.cartao,
            opaque_hover(pal.botao, pal.is_light),
        ),
        BtnVariant::Primary => (
            pal.acento,
            pal.sobre_acento,
            pal.cartao,
            opaque_hover(pal.acento, pal.is_light),
        ),
        BtnVariant::Record => (
            pal.gravar,
            pal.sobre_gravar,
            pal.cartao,
            opaque_hover(pal.gravar, pal.is_light),
        ),
        BtnVariant::Danger => (
            pal.perigo_fundo,
            pal.perigo_texto,
            pal.cartao,
            opaque_hover(pal.perigo_fundo, pal.is_light),
        ),
        BtnVariant::Subtle => (pal.cartao, pal.texto, pal.cartao, pal.botao),
        BtnVariant::SubtleBg => (pal.bg, pal.texto, pal.bg, pal.botao),
    };
    if disabled {
        (
            opaque_blend(base_bg, surface, 0.45),
            opaque_blend(base_fg, surface, 0.45),
            base_bg,
        )
    } else {
        (base_bg, base_fg, hover_bg)
    }
}

fn btn_padding(size: BtnSize) -> (Pixels, Pixels, Pixels) {
    match size {
        BtnSize::Small => (px(5.0), px(10.0), px(12.0)),
        BtnSize::Normal => (px(8.0), px(14.0), px(12.0)),
        BtnSize::Large => (px(12.0), px(22.0), px(14.0)),
    }
}

pub fn btn(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    variant: BtnVariant,
    size: BtnSize,
    disabled: bool,
    pal: AppPalette,
) -> gpui_kit::Stateful<Div> {
    let (bg, fg, hover_bg) = btn_colors(variant, disabled, pal);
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
    if disabled {
        el = el.cursor(CursorStyle::Arrow);
    } else {
        el = el
            .cursor(CursorStyle::PointingHand)
            .hover(move |s| s.bg(hover_bg));
    }
    el
}

pub fn btn_with_icon(
    id: impl Into<ElementId>,
    icon_path: &'static str,
    label: impl Into<SharedString>,
    variant: BtnVariant,
    size: BtnSize,
    disabled: bool,
    pal: AppPalette,
) -> gpui_kit::Stateful<Div> {
    let (bg, fg, hover_bg) = btn_colors(variant, disabled, pal);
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
        .child(svg().path(icon_path).size(px(14.0)).text_color(fg))
        .child(label.into());

    if matches!(variant, BtnVariant::Primary | BtnVariant::Record) {
        el = el.font_weight(gpui_kit::FontWeight::SEMIBOLD);
    }
    if disabled {
        el = el.cursor(CursorStyle::Arrow);
    } else {
        el = el
            .cursor(CursorStyle::PointingHand)
            .hover(move |s| s.bg(hover_bg));
    }
    el
}

pub fn icon_only_btn(
    id: impl Into<ElementId>,
    icon_path: &'static str,
    variant: BtnVariant,
    size: BtnSize,
    disabled: bool,
    pal: AppPalette,
) -> gpui_kit::Stateful<Div> {
    let (bg, fg, hover_bg) = btn_colors(variant, disabled, pal);
    let (py, px_pad, _) = btn_padding(size);
    let mut el = div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .bg(bg)
        .text_color(fg)
        .px(px_pad)
        .py(py)
        .child(svg().path(icon_path).size(px(14.0)).text_color(fg));

    if disabled {
        el = el.cursor(CursorStyle::Arrow);
    } else {
        el = el
            .cursor(CursorStyle::PointingHand)
            .hover(move |s| s.bg(hover_bg));
    }
    el
}

pub fn styled_input(state: &Entity<InputState>, pal: AppPalette) -> Input {
    Input::new(state)
        .bg(pal.campo)
        .border_color(pal.borda)
        .h(px(34.0))
        .py(px(6.0))
}

pub fn card_box(pal: AppPalette) -> Div {
    div()
        .w_full()
        .min_w_0()
        .flex()
        .flex_col()
        .gap(px(10.0))
        .bg(pal.cartao)
        .border_1()
        .border_color(pal.borda)
        .px(px(20.0))
        .py(px(18.0))
}

pub fn section_heading(title: impl Into<SharedString>, sub: Option<&str>, pal: AppPalette) -> Div {
    let mut d = div().flex().flex_col().gap(px(4.0)).child(
        div()
            .text_size(px(14.0))
            .font_weight(gpui_kit::FontWeight::SEMIBOLD)
            .text_color(pal.texto)
            .child(title.into()),
    );
    if let Some(s) = sub
        && !s.is_empty()
    {
        d = d.child(
            div()
                .text_size(px(12.0))
                .text_color(pal.mudo)
                .child(s.to_string()),
        );
    }
    d
}

pub fn form_row(
    label: impl Into<SharedString>,
    help: Option<&str>,
    control: AnyElement,
    stacked: bool,
    pal: AppPalette,
) -> Div {
    let mut right = div()
        .flex()
        .flex_col()
        .items_start()
        .gap(px(4.0))
        .flex_1()
        .min_w_0()
        .child(control);
    if let Some(h) = help
        && !h.is_empty()
    {
        right = right.child(
            div()
                .text_size(px(11.5))
                .text_color(pal.mudo)
                .child(h.to_string()),
        );
    }

    if stacked {
        div()
            .w_full()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(6.0))
            .mt(px(12.0))
            .child(
                div()
                    .w_full()
                    .text_size(px(13.0))
                    .text_color(pal.mudo)
                    .child(label.into()),
            )
            .child(right)
    } else {
        div()
            .w_full()
            .min_w_0()
            .flex()
            .items_start()
            .gap(px(16.0))
            .mt(px(14.0))
            .child(
                div()
                    .w(px(190.0))
                    .flex_shrink_0()
                    .pt(px(6.0))
                    .text_size(px(13.0))
                    .text_color(pal.mudo)
                    .child(label.into()),
            )
            .child(right)
    }
}

pub fn segmented_buttons<T: Clone + PartialEq + 'static>(
    id_prefix: &'static str,
    options: &[(T, &'static str)],
    current: &T,
    disabled: bool,
    pal: AppPalette,
    on_select: impl Fn(T, &mut Window, &mut App) + Clone + 'static,
) -> Div {
    let mut row = div()
        .flex()
        .flex_wrap()
        .items_center()
        .self_start()
        .border_1()
        .border_color(pal.borda)
        .bg(pal.campo);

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
            .child(*label);

        if idx > 0 {
            item = item.border_l_1().border_color(pal.borda);
        }
        let (bg, fg) = if active {
            if disabled {
                (
                    opaque_blend(pal.acento, pal.campo, 0.45),
                    opaque_blend(pal.sobre_acento, pal.campo, 0.45),
                )
            } else {
                (pal.acento, pal.sobre_acento)
            }
        } else if disabled {
            (pal.campo, opaque_blend(pal.suave, pal.campo, 0.45))
        } else {
            (pal.campo, pal.suave)
        };
        item = item.bg(bg).text_color(fg);
        if active {
            item = item.font_weight(gpui_kit::FontWeight::SEMIBOLD);
        }
        if disabled {
            item = item.cursor(CursorStyle::Arrow);
        } else {
            let hover_bg = opaque_hover(bg, pal.is_light);
            item = item
                .cursor(CursorStyle::PointingHand)
                .hover(move |s| s.bg(hover_bg))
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
    let bg = if active {
        opaque_blend(pal.acento, pal.campo, 0.14)
    } else {
        pal.campo
    };
    div()
        .min_w(px(30.0))
        .px(px(10.0))
        .py(px(6.0))
        .rounded(px(7.0))
        .bg(bg)
        .border_1()
        .border_b_2()
        .border_color(if active { pal.acento } else { pal.borda })
        .text_center()
        .text_size(px(12.0))
        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
        .text_color(if active { pal.acento } else { pal.texto })
        .child(text.into())
}

pub fn alert_banner(msg: impl Into<SharedString>, is_error: bool, pal: AppPalette) -> Div {
    let (bg, border_c, fg) = if is_error {
        (
            pal.perigo_fundo,
            opaque_blend(pal.perigo_texto, pal.perigo_fundo, 0.4),
            pal.perigo_texto,
        )
    } else {
        (
            opaque_blend(pal.aviso, pal.cartao, 0.08),
            opaque_blend(pal.aviso, pal.borda, 0.35),
            pal.aviso,
        )
    };
    div()
        .w_full()
        .min_w_0()
        .flex()
        .items_center()
        .gap(px(8.0))
        .px(px(12.0))
        .py(px(9.0))
        .bg(bg)
        .border_1()
        .border_color(border_c)
        .text_size(px(12.0))
        .text_color(fg)
        .child(msg.into())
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

pub fn deferred_dropdown(anchor_right: bool, menu: AnyElement) -> AnyElement {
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
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(menu),
            ),
    )
    .with_priority(5)
    .into_any_element()
}

pub fn modal_overlay(id: impl Into<ElementId>, window: &Window, content: AnyElement) -> AnyElement {
    let vp = window.viewport_size();
    deferred(
        anchored()
            .position(point(px(0.0), px(0.0)))
            .snap_to_window()
            .child(
                div()
                    .id(id)
                    .occlude()
                    .w(vp.width)
                    .h(vp.height)
                    .p(px(16.0))
                    .bg(gpui_kit::rgba(0x0000_008c))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(content),
            ),
    )
    .with_priority(10)
    .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn responsive_breakpoints_match_css_thresholds() {
        assert!(is_auto_narrow(px(960.0)));
        assert!(is_auto_narrow(px(1099.0)));
        assert!(!is_auto_narrow(px(1100.0)));

        assert!(is_form_stacked(px(859.0)));
        assert!(!is_form_stacked(px(860.0)));
        assert!(!is_form_stacked(px(960.0)));

        assert!(is_kpi_compact(px(960.0)));
        assert!(!is_kpi_compact(px(1030.0)));

        assert_eq!(page_pad_x(px(800.0)), px(20.0));
        assert_eq!(page_pad_x(px(960.0)), px(32.0));
    }
}
