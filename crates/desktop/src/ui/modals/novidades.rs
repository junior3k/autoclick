//! Release notes modal shown once after updating (`config/novidades.json`).

use crate::state::GlobalAppModel;
use crate::theme::AppPalette;
use crate::ui::widgets::{BtnSize, BtnVariant, btn, modal_overlay};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::{
    Context, FocusHandle, InteractiveElement as _, IntoElement, ParentElement as _, Render,
    StatefulInteractiveElement as _, Styled as _, Window, div, px,
};

pub struct NovidadesModal {
    focus_handle: FocusHandle,
}

impl NovidadesModal {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let model = cx.global::<GlobalAppModel>().0.clone();
        cx.observe(&model, |_, _, cx| cx.notify()).detach();
        Self {
            focus_handle: cx.focus_handle(),
        }
    }
}

impl Render for NovidadesModal {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let vp = window.viewport_size();
        let max_mw = (vp.width - px(32.0)).max(px(300.0));
        let max_mh = (vp.height - px(32.0)).max(px(240.0));
        let model = cx.global::<GlobalAppModel>().0.clone();
        let (pal, version, lines) = {
            let m = model.read(cx);
            (
                AppPalette::for_tema(m.tema()),
                m.ctx.app_version.clone(),
                m.novidades.clone(),
            )
        };
        let Some(lines) = lines else {
            return div().into_any_element();
        };

        let mut list_div = div()
            .flex_1()
            .min_h_0()
            .overflow_y_scrollbar()
            .flex()
            .flex_col()
            .gap(px(6.0));
        if lines.is_empty() {
            list_div = list_div.child(
                div()
                    .text_size(px(13.0))
                    .text_color(pal.mudo)
                    .child("Sem notas para esta versão."),
            );
        } else {
            for item in lines {
                list_div = list_div.child(
                    div()
                        .text_size(px(13.0))
                        .text_color(pal.suave)
                        .child(format!("• {item}")),
                );
            }
        }

        let dialog = div()
            .w(px(420.0))
            .max_w(max_mw)
            .max_h(max_mh)
            .bg(pal.cartao)
            .border_1()
            .border_color(pal.borda)
            .px(px(24.0))
            .py(px(22.0))
            .flex()
            .flex_col()
            .gap(px(14.0))
            .track_focus(&self.focus_handle)
            .on_key_down(|ev, _window, cx| {
                if ev.keystroke.key == "escape" {
                    let model = cx.global::<GlobalAppModel>().0.clone();
                    model.update(cx, |m, cx| {
                        m.novidades = None;
                        cx.notify();
                    });
                }
            })
            .child(
                div()
                    .text_size(px(16.0))
                    .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                    .text_color(pal.texto)
                    .child(format!("O que mudou na versão {version}")),
            )
            .child(list_div)
            .child(
                div().flex().justify_end().child(
                    btn(
                        "novidades-ok",
                        "Entendi",
                        BtnVariant::Primary,
                        BtnSize::Normal,
                        false,
                        pal,
                    )
                    .on_click(|_, _, cx| {
                        let model = cx.global::<GlobalAppModel>().0.clone();
                        model.update(cx, |m, cx| {
                            m.novidades = None;
                            cx.notify();
                        });
                    }),
                ),
            );

        modal_overlay("novidades-modal", window, dialog.into_any_element()).into_any_element()
    }
}
