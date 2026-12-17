//! Window picker modal (`Escolher janela…`) for Settings.

use crate::state::GlobalAppModel;
use crate::theme::{AppPalette, opaque_blend};
use crate::ui::widgets::{
    BtnSize, BtnVariant, btn, left_accent_stripe, modal_overlay, segmented_buttons,
};
use autoclick_application::ports::WindowInfo;
use autoclick_application::settings_service::list_windows;
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::{
    App, Context, CursorStyle, FocusHandle, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, StatefulInteractiveElement as _, Styled as _, Window, div, px,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MatchMode {
    Programa,
    Titulo,
}

pub struct WindowPickerModal {
    pub open: bool,
    pub windows: Vec<WindowInfo>,
    pub selected_idx: Option<usize>,
    pub modo: MatchMode,
    pub on_choose: Option<Box<dyn Fn(String, &mut App) + 'static>>,
    focus_handle: FocusHandle,
    was_open: bool,
}

impl WindowPickerModal {
    pub fn new(cx: &mut Context<Self>) -> Self {
        Self {
            open: false,
            windows: Vec::new(),
            selected_idx: None,
            modo: MatchMode::Programa,
            on_choose: None,
            focus_handle: cx.focus_handle(),
            was_open: false,
        }
    }

    pub fn open_modal(&mut self, cx: &mut App, on_choose: impl Fn(String, &mut App) + 'static) {
        let model = cx.global::<GlobalAppModel>().0.clone();
        let ctx = model.read(cx).ctx.clone();
        self.windows = list_windows(&ctx);
        self.selected_idx = (!self.windows.is_empty()).then_some(0);
        self.modo = MatchMode::Programa;
        self.on_choose = Some(Box::new(on_choose));
        self.open = true;
    }

    fn confirm(&mut self, cx: &mut App) {
        let Some(idx) = self.selected_idx else {
            return;
        };
        let Some(w) = self.windows.get(idx) else {
            return;
        };
        let val = match self.modo {
            MatchMode::Programa => format!("exe:{}", w.exe),
            MatchMode::Titulo => w.title.clone(),
        };
        self.open = false;
        if let Some(cb) = self.on_choose.take() {
            cb(val, cx);
        }
    }
}

impl Render for WindowPickerModal {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.open {
            self.was_open = false;
            return div().into_any_element();
        }
        if !self.was_open {
            self.was_open = true;
            self.focus_handle.focus(window, cx);
        }
        let vp = window.viewport_size();
        let max_mw = (vp.width - px(32.0)).max(px(300.0));
        let max_mh = (vp.height - px(32.0)).max(px(240.0));
        let model = cx.global::<GlobalAppModel>().0.clone();
        let pal = AppPalette::for_tema(model.read(cx).tema());
        let selected_win = self.selected_idx.and_then(|i| self.windows.get(i)).cloned();

        let list_el = if self.windows.is_empty() {
            div()
                .py(px(12.0))
                .text_size(px(13.0))
                .text_color(pal.mudo)
                .child("Nenhuma janela encontrada. Abra o programa e tente de novo.")
                .into_any_element()
        } else {
            let mut list = div()
                .flex_1()
                .min_h_0()
                .max_h(px(260.0))
                .overflow_y_scrollbar()
                .border_1()
                .border_color(pal.borda)
                .flex()
                .flex_col();

            for (i, w) in self.windows.iter().enumerate() {
                let active = self.selected_idx == Some(i);
                let mut row = div()
                    .id(("win-pick-item", i))
                    .relative()
                    .flex()
                    .items_center()
                    .gap(px(12.0))
                    .px(px(12.0))
                    .py(px(10.0))
                    .cursor(CursorStyle::PointingHand)
                    .hover(move |s| s.bg(pal.campo))
                    .on_click(cx.listener(move |this, ev: &gpui_kit::ClickEvent, _, cx| {
                        this.selected_idx = Some(i);
                        if ev.click_count() >= 2 {
                            this.confirm(cx);
                        }
                        cx.notify();
                    }));

                if i > 0 {
                    row = row.border_t_1().border_color(pal.borda);
                }
                if active {
                    row = row
                        .bg(opaque_blend(pal.acento, pal.cartao, 0.18))
                        .child(left_accent_stripe(pal));
                }

                row = row
                    .child(
                        div()
                            .w(px(200.0))
                            .flex_shrink_0()
                            .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                            .text_color(pal.texto)
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .child(w.exe.clone()),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_color(pal.suave)
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .child(w.title.clone()),
                    );
                if i == 0 {
                    row = row.child(
                        div()
                            .flex_shrink_0()
                            .text_size(px(12.0))
                            .text_color(pal.acento)
                            .child("ativa"),
                    );
                }
                list = list.child(row);
            }
            list.into_any_element()
        };

        let prog_label: &'static str = "Pelo programa";
        let hint = match self.modo {
            MatchMode::Programa => {
                "Acha a janela mesmo se o título mudar (navegador, documento, aba)."
            }
            MatchMode::Titulo => {
                "Usa o título que aparece agora; se ele mudar, a janela deixa de ser achada."
            }
        };
        let entity = cx.entity().clone();
        let modo_seg = segmented_buttons(
            "win-pick-modo",
            &[
                (MatchMode::Programa, prog_label),
                (MatchMode::Titulo, "Pelo título"),
            ],
            &self.modo,
            selected_win.is_none(),
            pal,
            move |m, _, cx| {
                entity.update(cx, |this, cx| {
                    this.modo = m;
                    cx.notify();
                });
            },
        );

        let dialog = div()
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
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(|this, ev: &gpui_kit::KeyDownEvent, _, cx| {
                if ev.keystroke.key == "escape" {
                    this.open = false;
                    cx.notify();
                }
            }))
            .child(
                div()
                    .text_size(px(16.0))
                    .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                    .text_color(pal.texto)
                    .child("Escolher a janela"),
            )
            .child(div().text_size(px(13.0)).text_color(pal.suave).child(
                "Mostra as janelas abertas agora. Clique na do programa ou jogo e confirme.",
            ))
            .child(list_el)
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap(px(12.0))
                    .child(
                        div()
                            .min_w_0()
                            .text_size(px(13.0))
                            .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                            .text_color(pal.texto)
                            .child(if let Some(ref w) = selected_win {
                                format!("Como reconhecer a janela ({})", w.exe)
                            } else {
                                "Como reconhecer a janela".to_string()
                            }),
                    )
                    .child(modo_seg),
            )
            .child(div().text_size(px(12.0)).text_color(pal.mudo).child(hint))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .justify_end()
                    .gap(px(10.0))
                    .child(
                        btn(
                            "win-pick-cancel",
                            "Cancelar",
                            BtnVariant::Default,
                            BtnSize::Normal,
                            false,
                            pal,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.open = false;
                            cx.notify();
                        })),
                    )
                    .child(
                        btn(
                            "win-pick-ok",
                            "Usar esta janela",
                            BtnVariant::Primary,
                            BtnSize::Normal,
                            selected_win.is_none(),
                            pal,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.confirm(cx);
                            cx.notify();
                        })),
                    ),
            );

        modal_overlay("win-picker-modal", window, dialog.into_any_element())
    }
}
