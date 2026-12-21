//! Global `ConfirmDialog` and `PromptDialog` modals.

use crate::state::GlobalAppModel;
use crate::theme::AppPalette;
use crate::ui::widgets::{BtnSize, BtnVariant, btn, modal_overlay_priority, styled_input};
use gpui_kit::component::input::{Escape, InputEvent, InputState};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::{
    App, AppContext as _, BoxShadow, Context, Entity, FocusHandle, FontWeight,
    InteractiveElement as _, IntoElement, ParentElement as _, Render, Styled as _, Subscription,
    Window, div, point, px, relative,
};

pub struct ConfirmPromptModal {
    prompt_input: Entity<InputState>,
    last_prompt_id: Option<u64>,
    last_confirm_id: Option<u64>,
    prompt_focus: FocusHandle,
    confirm_focus: FocusHandle,
    confirm_focused_ok: bool,
    _sub: Subscription,
}

impl ConfirmPromptModal {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let model = cx.global::<GlobalAppModel>().0.clone();
        cx.observe(&model, |_, _, cx| cx.notify()).detach();
        let prompt_input = cx.new(|cx| {
            InputState::new(window, cx).validate(|s, _| s.chars().count() <= 40)
        });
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
            last_prompt_id: None,
            last_confirm_id: None,
            prompt_focus: cx.focus_handle(),
            confirm_focus: cx.focus_handle(),
            confirm_focused_ok: false,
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

fn focus_ring_wrapper(focused: bool, pal: AppPalette, child: impl IntoElement) -> gpui_kit::Div {
    let mut wrap = div().child(child);
    if focused {
        wrap = wrap.shadow(vec![
            BoxShadow {
                color: pal.acento,
                offset: point(px(0.0), px(0.0)),
                blur_radius: px(0.0),
                spread_radius: px(3.0),
                inset: false,
            },
            BoxShadow {
                color: pal.cartao,
                offset: point(px(0.0), px(0.0)),
                blur_radius: px(0.0),
                spread_radius: px(1.0),
                inset: false,
            },
        ]);
    }
    wrap
}

impl Render for ConfirmPromptModal {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let model = cx.global::<GlobalAppModel>().0.clone();
        let (has_any, pal, confirm_info, prompt_info) = {
            let m = model.read(cx);
            if m.confirm.is_none() && m.prompt.is_none() {
                (false, AppPalette::for_tema(m.tema()), None, None)
            } else {
                let c = m.confirm.as_ref().map(|c| {
                    (
                        c.id,
                        c.title.clone(),
                        c.body.clone(),
                        c.confirm_label.clone(),
                        c.danger,
                    )
                });
                let p = m.prompt.as_ref().map(|p| {
                    (
                        p.id,
                        p.title.clone(),
                        p.body.clone(),
                        p.initial_value.clone(),
                        p.placeholder.clone(),
                        p.ok_label.clone(),
                    )
                });
                (true, AppPalette::for_tema(m.tema()), c, p)
            }
        };
        if !has_any {
            return div().into_any_element();
        }

        let vp = window.viewport_size();
        let max_mw = (vp.width - px(32.0)).max(px(300.0));
        let max_mh = (vp.height - px(32.0)).max(px(200.0));

        if let Some((id, title, body, initial, placeholder, ok_label)) = prompt_info {
            if self.last_prompt_id != Some(id) {
                self.last_prompt_id = Some(id);
                self.prompt_input.update(cx, |inp, cx| {
                    inp.set_placeholder(placeholder.clone(), window, cx);
                    inp.set_value(initial.clone(), window, cx);
                    inp.focus(window, cx);
                    inp.select_all(window, cx);
                });
            }
            let has_body = !body.is_empty();
            let mut dialog = div()
                .min_w(px(380.0).min(max_mw))
                .max_w(px(480.0).min(max_mw))
                .max_h(max_mh)
                .shadow(pal.menu_shadow())
                .bg(pal.cartao)
                .border_1()
                .border_color(pal.borda)
                .px(px(24.0))
                .py(px(22.0))
                .flex()
                .flex_col()
                .track_focus(&self.prompt_focus)
                .on_action(|_: &Escape, _, cx| {
                    cx.stop_propagation();
                    Self::resolve_prompt(None, cx);
                })
                .on_key_down(|ev, _window, cx| {
                    if ev.keystroke.key == "escape" {
                        cx.stop_propagation();
                        Self::resolve_prompt(None, cx);
                    }
                })
                .child(
                    div()
                        .mb(if has_body { px(8.0) } else { px(16.0) })
                        .text_size(px(16.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(pal.texto)
                        .child(title),
                );
            if has_body {
                dialog = dialog.child(
                    div()
                        .flex_1()
                        .min_h_0()
                        .mb(px(16.0))
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .flex_1()
                                .min_h_0()
                                .overflow_y_scrollbar()
                                .text_size(px(13.0))
                                .line_height(relative(1.5))
                                .text_color(pal.suave)
                                .child(body),
                        ),
                );
            }
            let dialog = dialog
                .child(
                    div()
                        .w_full()
                        .mb(px(16.0))
                        .child(styled_input(&self.prompt_input, pal)),
                )
                .child(
                    div()
                        .flex()
                        .justify_end()
                        .gap(px(10.0))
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
            return modal_overlay_priority(
                "prompt-modal",
                window,
                0x0000_008c,
                20,
                None,
                dialog.into_any_element(),
            );
        }
        self.last_prompt_id = None;

        if let Some((id, title, body, confirm_label, danger)) = confirm_info {
            if self.last_confirm_id != Some(id) {
                self.last_confirm_id = Some(id);
                self.confirm_focused_ok = false;
                self.confirm_focus.focus(window, cx);
            }
            let has_focus = self.confirm_focus.is_focused(window);
            let has_body = !body.is_empty();
            let mut dialog = div()
                .min_w(px(380.0).min(max_mw))
                .max_w(px(480.0).min(max_mw))
                .max_h(max_mh)
                .shadow(pal.menu_shadow())
                .bg(pal.cartao)
                .border_1()
                .border_color(pal.borda)
                .px(px(24.0))
                .py(px(22.0))
                .flex()
                .flex_col()
                .track_focus(&self.confirm_focus)
                .on_key_down(cx.listener(|this, ev: &gpui_kit::KeyDownEvent, _window, cx| {
                    match ev.keystroke.key.as_str() {
                        "escape" => {
                            cx.stop_propagation();
                            Self::resolve_confirm(false, cx);
                        }
                        "enter" | "space" => {
                            cx.stop_propagation();
                            Self::resolve_confirm(this.confirm_focused_ok, cx);
                        }
                        "tab" | "left" | "right" => {
                            cx.stop_propagation();
                            this.confirm_focused_ok = !this.confirm_focused_ok;
                            cx.notify();
                        }
                        _ => {}
                    }
                }))
                .child(
                    div()
                        .mb(if has_body { px(8.0) } else { px(16.0) })
                        .text_size(px(16.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(pal.texto)
                        .child(title),
                );
            if has_body {
                dialog = dialog.child(
                    div()
                        .flex_1()
                        .min_h_0()
                        .mb(px(16.0))
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .flex_1()
                                .min_h_0()
                                .overflow_y_scrollbar()
                                .text_size(px(13.0))
                                .line_height(relative(1.5))
                                .text_color(pal.suave)
                                .child(body),
                        ),
                );
            }
            let dialog = dialog
                .child(
                    div()
                        .flex()
                        .justify_end()
                        .gap(px(10.0))
                        .child(focus_ring_wrapper(
                            has_focus && !self.confirm_focused_ok,
                            pal,
                            btn(
                                "confirm-cancel",
                                "Cancelar",
                                BtnVariant::Default,
                                BtnSize::Normal,
                                false,
                                pal,
                            )
                            .on_click(|_, _, cx| Self::resolve_confirm(false, cx)),
                        ))
                        .child(focus_ring_wrapper(
                            has_focus && self.confirm_focused_ok,
                            pal,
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
                        )),
                );
            return modal_overlay_priority(
                "confirm-modal",
                window,
                0x0000_008c,
                20,
                None,
                dialog.into_any_element(),
            );
        }
        self.last_confirm_id = None;

        div().into_any_element()
    }
}
