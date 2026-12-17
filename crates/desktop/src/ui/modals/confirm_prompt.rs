//! Global `ConfirmDialog` and `PromptDialog` modals.

use crate::state::GlobalAppModel;
use crate::theme::AppPalette;
use crate::ui::widgets::{BtnSize, BtnVariant, btn, modal_overlay, styled_input};
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::{
    App, AppContext as _, Context, Entity, FocusHandle, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, StatefulInteractiveElement as _, Styled as _, Subscription, Window,
    div, px,
};

pub struct ConfirmPromptModal {
    prompt_input: Entity<InputState>,
    last_prompt_title: Option<String>,
    last_confirm_title: Option<String>,
    confirm_focus: FocusHandle,
    _sub: Subscription,
}

impl ConfirmPromptModal {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let model = cx.global::<GlobalAppModel>().0.clone();
        cx.observe(&model, |_, _, cx| cx.notify()).detach();
        let prompt_input = cx.new(|cx| InputState::new(window, cx));
        let sub = cx.subscribe_in(
            &prompt_input,
            window,
            |this, _, ev: &InputEvent, window, cx| {
                if let InputEvent::PressEnter { .. } = ev {
                    this.submit_prompt(window, cx);
                }
            },
        );
        Self {
            prompt_input,
            last_prompt_title: None,
            last_confirm_title: None,
            confirm_focus: cx.focus_handle(),
            _sub: sub,
        }
    }

    fn resolve_confirm(ok: bool, cx: &mut App) {
        let model = cx.global::<GlobalAppModel>().0.clone();
        let cb = model.update(cx, |m, cx| {
            let c = m.confirm.take();
            cx.notify();
            c.map(|s| s.on_result)
        });
        if let Some(f) = cb {
            f(ok, cx);
        }
    }

    fn resolve_prompt(val: Option<String>, cx: &mut App) {
        let model = cx.global::<GlobalAppModel>().0.clone();
        let cb = model.update(cx, |m, cx| {
            let p = m.prompt.take();
            cx.notify();
            p.map(|s| s.on_result)
        });
        if let Some(f) = cb {
            f(val, cx);
        }
    }

    fn submit_prompt(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        let val = self.prompt_input.read(cx).value().trim().to_string();
        if val.is_empty() {
            return;
        }
        Self::resolve_prompt(Some(val), cx);
    }
}

impl Render for ConfirmPromptModal {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let model = cx.global::<GlobalAppModel>().0.clone();
        let (pal, confirm_info, prompt_info) = {
            let m = model.read(cx);
            let c = m.confirm.as_ref().map(|c| {
                (
                    c.title.clone(),
                    c.body.clone(),
                    c.confirm_label.clone(),
                    c.danger,
                )
            });
            let p = m.prompt.as_ref().map(|p| {
                (
                    p.title.clone(),
                    p.body.clone(),
                    p.initial_value.clone(),
                    p.placeholder.clone(),
                    p.ok_label.clone(),
                )
            });
            (AppPalette::for_tema(m.tema()), c, p)
        };

        let vp = window.viewport_size();
        let max_mw = (vp.width - px(32.0)).max(px(300.0));
        let max_mh = (vp.height - px(32.0)).max(px(200.0));

        if let Some((title, body, initial, placeholder, ok_label)) = prompt_info {
            if self.last_prompt_title.as_deref() != Some(&title) {
                self.last_prompt_title = Some(title.clone());
                self.prompt_input.update(cx, |inp, cx| {
                    inp.set_placeholder(placeholder.clone(), window, cx);
                    inp.set_value(initial.clone(), window, cx);
                    inp.focus(window, cx);
                });
            }
            let dialog = div()
                .w(px(440.0))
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
                .on_key_down(|ev, _window, cx| {
                    if ev.keystroke.key == "escape" {
                        Self::resolve_prompt(None, cx);
                    }
                })
                .child(
                    div()
                        .text_size(px(16.0))
                        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                        .text_color(pal.texto)
                        .child(title),
                )
                .child(div().text_size(px(13.0)).text_color(pal.suave).child(body))
                .child(styled_input(&self.prompt_input, pal))
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .justify_end()
                        .gap(px(10.0))
                        .mt(px(4.0))
                        .child(
                            btn(
                                "prompt-cancel",
                                "Cancelar",
                                BtnVariant::Default,
                                BtnSize::Normal,
                                false,
                                pal,
                            )
                            .on_click(|_, _, cx| Self::resolve_prompt(None, cx)),
                        )
                        .child(
                            btn(
                                "prompt-ok",
                                ok_label,
                                BtnVariant::Primary,
                                BtnSize::Normal,
                                false,
                                pal,
                            )
                            .on_click(cx.listener(
                                |this, _, window, cx| {
                                    this.submit_prompt(window, cx);
                                },
                            )),
                        ),
                );
            return modal_overlay("prompt-modal", window, dialog.into_any_element());
        }
        self.last_prompt_title = None;

        if let Some((title, body, confirm_label, danger)) = confirm_info {
            if self.last_confirm_title.as_deref() != Some(&title) {
                self.last_confirm_title = Some(title.clone());
                self.confirm_focus.focus(window, cx);
            }
            let dialog = div()
                .w(px(440.0))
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
                .track_focus(&self.confirm_focus)
                .on_key_down(|ev, _window, cx| {
                    if ev.keystroke.key == "escape" {
                        Self::resolve_confirm(false, cx);
                    }
                })
                .child(
                    div()
                        .text_size(px(16.0))
                        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                        .text_color(pal.texto)
                        .child(title),
                )
                .child(div().text_size(px(13.0)).text_color(pal.suave).child(body))
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .justify_end()
                        .gap(px(10.0))
                        .mt(px(4.0))
                        .child(
                            btn(
                                "confirm-cancel",
                                "Cancelar",
                                BtnVariant::Default,
                                BtnSize::Normal,
                                false,
                                pal,
                            )
                            .on_click(|_, _, cx| Self::resolve_confirm(false, cx)),
                        )
                        .child(
                            btn(
                                "confirm-ok",
                                confirm_label,
                                if danger {
                                    BtnVariant::Danger
                                } else {
                                    BtnVariant::Primary
                                },
                                BtnSize::Normal,
                                false,
                                pal,
                            )
                            .on_click(|_, _, cx| Self::resolve_confirm(true, cx)),
                        ),
                );
            return modal_overlay("confirm-modal", window, dialog.into_any_element());
        }
        self.last_confirm_title = None;

        div().into_any_element()
    }
}
