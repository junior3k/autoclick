//! Release notes modal shown once after updating (`config/novidades.json`).

use crate::state::GlobalAppModel;
use crate::theme::AppPalette;
use crate::ui::widgets::{BtnSize, BtnVariant, btn, modal_overlay_priority};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::{
    App, Context, FocusHandle, FontWeight, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, Styled as _, Window, div, px, relative,
};

pub struct NovidadesModal {
    focus_handle: FocusHandle,
    was_open: bool,
}

impl NovidadesModal {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let model = cx.global::<GlobalAppModel>().0.clone();
        cx.observe(&model, |_, _, cx| cx.notify()).detach();
        Self {
            focus_handle: cx.focus_handle(),
            was_open: false,
        }
    }
}

fn close_novidades(cx: &mut App) {
    let model = cx.global::<GlobalAppModel>().0.clone();
    model.update(cx, |m, cx| {
        m.novidades = None;
        cx.notify();
    });
}

impl Render for NovidadesModal {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let model = cx.global::<GlobalAppModel>().0.clone();
        let lines = {
            let m = model.read(cx);
            m.novidades.clone()
        };
        let Some(lines) = lines else {
            self.was_open = false;
            return div().into_any_element();
        };
        let vp = window.viewport_size();
        let max_mw = (vp.width - px(32.0)).max(px(300.0));
        let max_mh = (vp.height - px(32.0)).max(px(240.0));
        let (pal, version) = {
            let m = model.read(cx);
            (
                AppPalette::for_tema(m.tema()),
                m.ctx.app_version.clone(),
            )
        };
        if !self.was_open {
            self.was_open = true;
            self.focus_handle.focus(window, cx);
        }

        let body_el = if lines.is_empty() {
            div()
                .mt(px(2.0))
                .mb(px(12.0))
                .text_size(px(12.0))
                .text_color(pal.mudo)
                .child("Sem notas para esta versão.")
                .into_any_element()
        } else {
            let mut inner_list = div().flex().flex_col();
            for item in lines {
                inner_list = inner_list.child(
                    div()
                        .flex()
                        .items_start()
                        .text_size(px(13.0))
                        .line_height(relative(1.5))
                        .text_color(pal.texto)
                        .child(div().w(px(18.0)).flex_shrink_0().pl(px(6.0)).child("•"))
                        .child(div().flex_1().min_w_0().child(item)),
                );
            }
            div()
                .flex_1()
                .min_h_0()
                .mb(px(14.0))
                .flex()
                .flex_col()
                .child(inner_list.flex_1().min_h_0().overflow_y_scrollbar())
                .into_any_element()
        };

        let target_w = px(420.0).min(max_mw);
        let dialog = div()
            .w(target_w)
            .max_w(target_w)
            .max_h(max_mh)
            .rounded(px(10.0))
            .shadow(AppPalette::modal_shadow())
            .bg(pal.cartao)
            .px(px(22.0))
            .py(px(20.0))
            .flex()
            .flex_col()
            .track_focus(&self.focus_handle)
            .on_key_down(|ev, _window, cx| {
                if matches!(ev.keystroke.key.as_str(), "escape" | "enter" | "space") {
                    cx.stop_propagation();
                    close_novidades(cx);
                }
            })
            .child(
                div()
                    .mb(px(10.0))
                    .text_size(px(16.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(pal.texto)
                    .child(format!("O que mudou na versão {version}")),
            )
            .child(body_el)
            .child(
                div().flex().justify_end().gap(px(8.0)).child(
                    btn(
                        "novidades-ok",
                        "Entendi",
                        BtnVariant::Default,
                        BtnSize::Normal,
                        false,
                        pal,
                    )
                    .on_click(|_, _, cx| close_novidades(cx)),
                ),
            );

        modal_overlay_priority(
            "novidades-modal",
            window,
            0x0000_0080,
            15,
            Some(Box::new(|_, cx| close_novidades(cx))),
            dialog.into_any_element(),
        )
    }
}
