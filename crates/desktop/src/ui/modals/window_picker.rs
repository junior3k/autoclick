//! Window picker modal (`Escolher janela…`) for Settings.

use crate::state::GlobalAppModel;
use crate::theme::{AppPalette, opaque_blend};
use crate::ui::widgets::{
    BtnSize, BtnVariant, btn, left_accent_stripe, modal_overlay, segmented_buttons,
};
use autoclick_application::ports::WindowInfo;
use autoclick_application::settings_service::list_windows;
use autoclick_domain::target::format_program_target;
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    App, Context, CursorStyle, FocusHandle, FontWeight, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, StatefulInteractiveElement as _, Styled as _, Window, div, px,
    relative, rgb,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MatchMode {
    Programa,
    Titulo,
}

#[must_use]
pub fn find_preselected_window_index(
    windows: &[WindowInfo],
    current_target: &str,
) -> Option<usize> {
    if windows.is_empty() {
        return None;
    }
    let trimmed_lower = current_target.trim().to_lowercase();
    if !trimmed_lower.is_empty()
        && let Some(idx) = windows
            .iter()
            .position(|w| w.valor_programa == trimmed_lower || w.title == current_target)
    {
        return Some(idx);
    }
    Some(0)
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

    pub fn open_modal(
        &mut self,
        current_target: &str,
        cx: &mut App,
        on_choose: impl Fn(String, &mut App) + 'static,
    ) {
        let model = cx.global::<GlobalAppModel>().0.clone();
        let ctx = model.read(cx).ctx.clone();
        self.windows = list_windows(&ctx);
        self.selected_idx = find_preselected_window_index(&self.windows, current_target);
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
            MatchMode::Programa => {
                if w.valor_programa.is_empty() {
                    format_program_target(&w.exe)
                } else {
                    w.valor_programa.clone()
                }
            }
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
        let target_w = px(760.0).min(vp.width * 0.94).min(max_mw);
        let model = cx.global::<GlobalAppModel>().0.clone();
        let pal = AppPalette::for_tema(model.read(cx).tema());
        let selected_win = self.selected_idx.and_then(|i| self.windows.get(i)).cloned();

        let list_el = if self.windows.is_empty() {
            div()
                .mb(px(16.0))
                .text_size(px(12.0))
                .line_height(relative(1.5))
                .text_color(pal.mudo)
                .child("Nenhuma janela encontrada. Abra o programa e tente de novo.")
                .into_any_element()
        } else {
            let mut inner_rows = div().flex().flex_col();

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
                    .when(!active, |el| el.hover(move |s| s.bg(pal.campo)))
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
                        .bg(opaque_blend(rgb(0x004d_7cff).into(), pal.cartao, 0.18))
                        .child(left_accent_stripe(pal));
                }

                row = row
                    .child(
                        div()
                            .w(px(200.0))
                            .flex_shrink_0()
                            .text_size(px(13.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(pal.texto)
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .child(w.exe.clone()),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_size(px(13.0))
                            .text_color(pal.suave)
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .child(w.title.clone()),
                    );
                if w.ativa {
                    row = row.child(
                        div()
                            .flex_shrink_0()
                            .text_size(px(12.0))
                            .text_color(pal.acento)
                            .child("ativa"),
                    );
                } else {
                    row = row.child(div().w_0());
                }
                inner_rows = inner_rows.child(row);
            }
            div()
                .w_full()
                .max_h(px(260.0))
                .mb(px(16.0))
                .border_1()
                .border_color(pal.borda)
                .overflow_hidden()
                .flex()
                .flex_col()
                .child(inner_rows.flex_1().min_h_0().overflow_y_scrollbar())
                .into_any_element()
        };

        let prog_label = if let Some(ref w) = selected_win {
            format!("Pelo programa ({})", w.exe)
        } else {
            "Pelo programa".to_string()
        };
        let hint = match self.modo {
            MatchMode::Programa => {
                "Acha a janela mesmo se o título mudar (navegador, documento, aba). Se houver várias do mesmo programa, vale a que está na frente."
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
                (MatchMode::Titulo, "Pelo título".to_string()),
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
            .w(target_w)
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
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(|this, ev: &gpui_kit::KeyDownEvent, _, cx| {
                match ev.keystroke.key.as_str() {
                    "escape" => {
                        cx.stop_propagation();
                        this.open = false;
                        this.on_choose = None;
                        cx.notify();
                    }
                    "up" if !this.windows.is_empty() => {
                        cx.stop_propagation();
                        let cur = this.selected_idx.unwrap_or(0);
                        this.selected_idx = Some(cur.saturating_sub(1));
                        cx.notify();
                    }
                    "down" if !this.windows.is_empty() => {
                        cx.stop_propagation();
                        let cur = this.selected_idx.unwrap_or(0);
                        this.selected_idx = Some((cur + 1).min(this.windows.len() - 1));
                        cx.notify();
                    }
                    "enter" => {
                        cx.stop_propagation();
                        this.confirm(cx);
                        cx.notify();
                    }
                    _ => {}
                }
            }))
            .child(
                div()
                    .mb(px(8.0))
                    .text_size(px(16.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(pal.texto)
                    .child("Escolher a janela"),
            )
            .child(
                div()
                    .mb(px(16.0))
                    .text_size(px(13.0))
                    .line_height(relative(1.5))
                    .text_color(pal.suave)
                    .child("Mostra as janelas abertas agora. Clique na do programa ou jogo e confirme."),
            )
            .child(list_el)
            .child(
                div()
                    .text_size(px(13.0))
                    .font_weight(FontWeight::BOLD)
                    .text_color(pal.texto)
                    .child("Como reconhecer a janela"),
            )
            .child(modo_seg.w_full())
            .child(
                div()
                    .mt(px(10.0))
                    .mb(px(16.0))
                    .text_size(px(12.0))
                    .line_height(relative(1.5))
                    .text_color(pal.mudo)
                    .child(hint),
            )
            .child(
                div()
                    .flex()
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
                            this.on_choose = None;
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

#[cfg(test)]
mod tests {
    use super::*;

    fn mk_win(title: &str, exe: &str, ativa: bool) -> WindowInfo {
        WindowInfo {
            title: title.to_string(),
            exe: exe.to_string(),
            rect: (0, 0, 800, 600),
            ativa,
            valor_programa: format!("exe:{}", exe.to_lowercase()),
        }
    }

    #[test]
    fn find_preselected_window_index_matches_program_title_and_fallbacks() {
        let empty: Vec<WindowInfo> = Vec::new();
        assert_eq!(
            find_preselected_window_index(&empty, "exe:notepad.exe"),
            None
        );

        let wins = vec![
            mk_win("Sem título - Bloco de Notas", "notepad.exe", true),
            mk_win("Roblox", "RobloxPlayerBeta.exe", false),
            mk_win("Google Chrome", "chrome.exe", false),
        ];

        assert_eq!(
            find_preselected_window_index(&wins, "  EXE:robloxplayerbeta.exe "),
            Some(1)
        );
        assert_eq!(
            find_preselected_window_index(&wins, "Google Chrome"),
            Some(2)
        );
        assert_eq!(find_preselected_window_index(&wins, "naoexiste"), Some(0));
        assert_eq!(find_preselected_window_index(&wins, ""), Some(0));
    }
}
