//! Reusable flat UI primitives matching the exact CSS design system of v0.43.0.

use crate::theme::AppPalette;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, CursorStyle, Div, ElementId, InteractiveElement as _, ParentElement as _,
    RenderImage, SharedString, StatefulInteractiveElement as _, Styled as _, StyledImage as _,
    Window, div, img, px,
};
use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BtnVariant {
    Default,
    Primary,
    Record,
    Danger,
    Subtle,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BtnSize {
    Small,
    Normal,
    Large,
}

pub fn btn(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    variant: BtnVariant,
    size: BtnSize,
    disabled: bool,
    pal: AppPalette,
) -> gpui_kit::Stateful<Div> {
    let (bg, fg) = match variant {
        BtnVariant::Default => (pal.botao, pal.texto),
        BtnVariant::Primary => (pal.acento, pal.sobre_acento),
        BtnVariant::Record => (pal.gravar, pal.sobre_gravar),
        BtnVariant::Danger => (pal.perigo_fundo, pal.perigo_texto),
        BtnVariant::Subtle => (gpui_kit::transparent_black(), pal.suave),
    };
    let (py, px_pad, font_sz) = match size {
        BtnSize::Small => (px(5.0), px(10.0), px(12.0)),
        BtnSize::Normal => (px(8.0), px(14.0), px(12.0)),
        BtnSize::Large => (px(12.0), px(22.0), px(14.0)),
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
        .child(label.into());

    if matches!(variant, BtnVariant::Primary | BtnVariant::Record) {
        el = el.font_weight(gpui_kit::FontWeight::SEMIBOLD);
    }
    if matches!(variant, BtnVariant::Subtle) {
        el = el.border_1().border_color(pal.borda);
    }
    if disabled {
        el = el.opacity(0.45).cursor(CursorStyle::Arrow);
    } else {
        el = el
            .cursor(CursorStyle::PointingHand)
            .hover(move |s| s.opacity(0.88));
    }
    el
}

pub fn card_box(pal: AppPalette) -> Div {
    div()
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
    pal: AppPalette,
) -> Div {
    let mut right = div().flex().flex_col().gap(px(4.0)).flex_1().child(control);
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
    div()
        .flex()
        .items_start()
        .gap(px(16.0))
        .mt(px(10.0))
        .child(
            div()
                .w(px(190.0))
                .flex_shrink_0()
                .pt(px(6.0))
                .text_size(px(13.0))
                .text_color(pal.suave)
                .child(label.into()),
        )
        .child(right)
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
        .items_center()
        .border_1()
        .border_color(pal.borda)
        .bg(pal.campo);

    for (idx, (val, label)) in options.iter().enumerate() {
        let active = val == current;
        let val_clone = val.clone();
        let cb = on_select.clone();
        let mut item = div()
            .id((id_prefix, idx))
            .px(px(12.0))
            .py(px(7.0))
            .text_size(px(12.0))
            .whitespace_nowrap()
            .child(*label);

        if idx > 0 {
            item = item.border_l_1().border_color(pal.borda);
        }
        if active {
            item = item
                .bg(pal.acento)
                .text_color(pal.sobre_acento)
                .font_weight(gpui_kit::FontWeight::SEMIBOLD);
        } else {
            item = item.text_color(pal.suave);
        }
        if disabled {
            item = item.opacity(0.45);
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
    let track_bg = if checked { pal.acento } else { pal.borda };
    let knob_bg = if checked { pal.sobre_acento } else { pal.texto };
    let mut el = div()
        .id(id)
        .w(px(30.0))
        .h(px(18.0))
        .rounded(px(9.0))
        .bg(track_bg)
        .p(px(3.0))
        .flex()
        .items_center()
        .when(checked, gpui_kit::Styled::justify_end)
        .when(!checked, gpui_kit::Styled::justify_start)
        .child(div().size(px(12.0)).rounded_full().bg(knob_bg));

    if disabled {
        el = el.opacity(0.45);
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
        .bg(pal.bg)
        .border_1()
        .border_color(pal.borda)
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
    div()
        .px(px(8.0))
        .py(px(4.0))
        .rounded(px(7.0))
        .bg(if active {
            pal.acento.opacity(0.2)
        } else {
            pal.campo
        })
        .border_1()
        .border_color(if active { pal.acento } else { pal.borda })
        .text_size(px(12.0))
        .font_family("Consolas")
        .text_color(if active { pal.acento } else { pal.texto })
        .child(text.into())
}

pub fn alert_banner(msg: impl Into<SharedString>, is_error: bool, pal: AppPalette) -> Div {
    let (bg, fg) = if is_error {
        (pal.perigo_fundo, pal.perigo_texto)
    } else {
        (pal.cartao, pal.aviso)
    };
    div()
        .flex()
        .items_center()
        .gap(px(8.0))
        .px(px(12.0))
        .py(px(9.0))
        .rounded(px(7.0))
        .bg(bg)
        .border_1()
        .border_color(if is_error {
            pal.perigo_texto.opacity(0.4)
        } else {
            pal.borda
        })
        .text_size(px(12.0))
        .text_color(fg)
        .child(msg.into())
}

pub fn modal_overlay(id: impl Into<ElementId>, content: AnyElement) -> gpui_kit::Stateful<Div> {
    div()
        .id(id)
        .occlude()
        .absolute()
        .inset_0()
        .bg(gpui_kit::rgba(0x0000008c))
        .flex()
        .items_center()
        .justify_center()
        .child(content)
}
