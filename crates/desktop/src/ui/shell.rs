//! Main application shell: 210px sidebar, top bar, active page viewport, and collapsible console.

use crate::state::{AppModel, CoordPos, GlobalMouseCoord, TabId, format_countdown};
use crate::theme::AppPalette;
use crate::ui::modals::confirm_prompt::ConfirmPromptModal;
use crate::ui::modals::novidades::NovidadesModal;
use crate::ui::pages::{
    ajuda::AjudaPage, automatico::AutomaticoPage, botoes::BotoesPage, config::ConfigPage,
    gravar::GravarPage, historico::HistoricoPage, jogos::JogosPage, rotinas::RotinasPage,
};
use crate::ui::widgets::{
    BtnSize, BtnVariant, btn, deferred_dropdown_with_shadow, left_accent_stripe, tabular_nums,
};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::{
    AnyElement, AppContext as _, ClipboardItem, Context, CursorStyle, Entity, FocusHandle,
    InteractiveElement as _, IntoElement, ParentElement as _, Render, ScrollHandle,
    StatefulInteractiveElement as _, Styled as _, Window, div, px, relative, svg,
};

struct MouseCoordView {
    in_footer: bool,
    pal: AppPalette,
}

impl MouseCoordView {
    fn new(in_footer: bool, pal: AppPalette, cx: &mut Context<Self>) -> Self {
        let mouse = cx.global::<GlobalMouseCoord>().0.clone();
        cx.observe(&mouse, |_, _, cx| cx.notify()).detach();
        Self { in_footer, pal }
    }
}

impl Render for MouseCoordView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let coord = cx.global::<GlobalMouseCoord>().0.read(cx).coord;
        AppShell::render_coord_widget(coord, self.in_footer, self.pal)
    }
}

pub struct AppShell {
    model: Entity<AppModel>,
    game_menu_open: bool,
    console_scroll: ScrollHandle,
    last_log_seq: u64,
    shell_focus: FocusHandle,
    coord_header: Entity<MouseCoordView>,
    coord_footer: Entity<MouseCoordView>,

    gravar: Entity<GravarPage>,
    rotinas: Entity<RotinasPage>,
    automatico: Entity<AutomaticoPage>,
    botoes: Entity<BotoesPage>,
    jogos: Entity<JogosPage>,
    historico: Entity<HistoricoPage>,
    config: Entity<ConfigPage>,
    ajuda: Entity<AjudaPage>,

    confirm_prompt: Entity<ConfirmPromptModal>,
    novidades: Entity<NovidadesModal>,
}

impl AppShell {
    pub fn new(model: Entity<AppModel>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.observe(&model, |_, _, cx| cx.notify()).detach();
        let gravar = cx.new(|cx| GravarPage::new(window, cx));
        let rotinas = cx.new(|cx| RotinasPage::new(window, cx));
        let automatico = cx.new(|cx| AutomaticoPage::new(window, cx));
        let botoes = cx.new(|cx| BotoesPage::new(window, cx));
        let jogos = cx.new(|cx| JogosPage::new(window, cx));
        let historico = cx.new(HistoricoPage::new);
        let config = cx.new(|cx| ConfigPage::new(window, cx));
        let ajuda = cx.new(AjudaPage::new);

        let initial_pal = AppPalette::for_tema(model.read(cx).tema());
        let coord_header = cx.new(|cx| MouseCoordView::new(false, initial_pal, cx));
        let coord_footer = cx.new(|cx| MouseCoordView::new(true, initial_pal, cx));

        let confirm_prompt = cx.new(|cx| ConfirmPromptModal::new(window, cx));
        let novidades = cx.new(NovidadesModal::new);

        Self {
            model,
            game_menu_open: false,
            console_scroll: ScrollHandle::new(),
            last_log_seq: 0,
            shell_focus: cx.focus_handle(),
            coord_header,
            coord_footer,
            gravar,
            rotinas,
            automatico,
            botoes,
            jogos,
            historico,
            config,
            ajuda,
            confirm_prompt,
            novidades,
        }
    }

    fn render_coord_widget(
        coord: Option<(i64, i64)>,
        in_footer: bool,
        pal: AppPalette,
    ) -> impl IntoElement {
        let x_txt = coord.map_or_else(|| "–".into(), |(x, _)| x.to_string());
        let y_txt = coord.map_or_else(|| "–".into(), |(_, y)| y.to_string());
        let mut box_div = div()
            .flex()
            .items_center()
            .gap(px(10.0))
            .border_1()
            .border_color(pal.borda)
            .text_size(px(12.0))
            .whitespace_nowrap();

        if in_footer {
            box_div = box_div.px(px(10.0)).mr(px(16.0));
        } else {
            box_div = box_div.bg(pal.campo).px(px(12.0)).py(px(4.0));
        }

        box_div
            .flex_shrink_0()
            .child(div().text_color(pal.mudo).child("Mouse"))
            .child(
                div()
                    .flex()
                    .items_baseline()
                    .gap(px(5.0))
                    .child(div().text_size(px(11.0)).text_color(pal.mudo).child("X"))
                    .child(
                        div()
                            .min_w(px(28.0))
                            .text_right()
                            .font_family("Consolas")
                            .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                            .text_color(if in_footer { pal.ok } else { pal.texto })
                            .child(x_txt),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_baseline()
                    .gap(px(5.0))
                    .child(div().text_size(px(11.0)).text_color(pal.mudo).child("Y"))
                    .child(
                        div()
                            .min_w(px(28.0))
                            .text_right()
                            .font_family("Consolas")
                            .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                            .text_color(if in_footer { pal.ok } else { pal.texto })
                            .child(y_txt),
                    ),
            )
    }

    fn render_sidebar(
        &mut self,
        active_tab: TabId,
        version: &str,
        pal: AppPalette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let mut nav = div()
            .w(px(210.0))
            .flex_shrink_0()
            .h_full()
            .bg(pal.lateral)
            .py(px(20.0))
            .flex()
            .flex_col()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .px(px(20.0))
                    .pb(px(22.0))
                    .text_size(px(15.0))
                    .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                    .text_color(pal.texto)
                    .child(
                        div()
                            .size(px(28.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(
                                svg()
                                    .path("icons/brand.svg")
                                    .size(px(26.0))
                                    .text_color(pal.acento),
                            ),
                    )
                    .child("Autoclick"),
            );

        for (tab, label, icon_path) in TabId::TOP_TABS {
            let is_active = active_tab == tab;
            nav = nav.child(self.nav_button(tab, label, icon_path, is_active, pal, cx));
        }

        let mut footer = div()
            .mt_auto()
            .border_t_1()
            .border_color(pal.linha)
            .pt(px(8.0))
            .flex()
            .flex_col();

        for (tab, label, icon_path) in TabId::BOTTOM_TABS {
            let is_active = active_tab == tab;
            footer = footer.child(self.nav_button(tab, label, icon_path, is_active, pal, cx));
        }

        footer = footer.child(tabular_nums(
            div()
                .px(px(20.0))
                .pt(px(10.0))
                .text_size(px(11.0))
                .text_color(pal.mudo)
                .child(format!("v{version}")),
        ));

        nav.child(footer)
    }

    fn nav_button(
        &self,
        tab: TabId,
        label: &'static str,
        icon_path: &'static str,
        active: bool,
        pal: AppPalette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let mut item = div()
            .id(("nav-tab", tab as usize))
            .relative()
            .flex()
            .items_center()
            .gap(px(12.0))
            .px(px(20.0))
            .py(px(11.0))
            .text_size(px(14.0))
            .cursor(CursorStyle::PointingHand)
            .hover(move |s| s.bg(pal.cartao))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.game_menu_open = false;
                this.model.update(cx, |m, cx| {
                    m.set_tab(tab);
                    cx.notify();
                });
            }));

        if active {
            item = item
                .bg(pal.cartao)
                .text_color(pal.texto)
                .child(left_accent_stripe(pal));
        } else {
            item = item.text_color(pal.suave);
        }

        item.child(
            svg()
                .path(icon_path)
                .size(px(18.0))
                .flex_shrink_0()
                .text_color(if active {
                    pal.acento
                } else {
                    pal.suave.opacity(0.8)
                }),
        )
        .child(label)
    }

    fn active_page(&self, tab: TabId) -> AnyElement {
        match tab {
            TabId::Gravar => self.gravar.clone().into_any_element(),
            TabId::Rotinas => self.rotinas.clone().into_any_element(),
            TabId::Automatico => self.automatico.clone().into_any_element(),
            TabId::Botoes => self.botoes.clone().into_any_element(),
            TabId::Jogos => self.jogos.clone().into_any_element(),
            TabId::Historico => self.historico.clone().into_any_element(),
            TabId::Config => self.config.clone().into_any_element(),
            TabId::Ajuda => self.ajuda.clone().into_any_element(),
        }
    }
}

impl Render for AppShell {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (
            pal,
            active_tab,
            version,
            active_slug,
            active_game_name,
            games_for_menu,
            run_status,
            coord_pos,
            pause_key,
            stop_key,
            console_open,
            wait_sec,
            last_log,
            all_logs_text,
            log_seq,
        ) = {
            let m = self.model.read(cx);
            let slug = m.active_game_slug();
            let game_name = m
                .games
                .iter()
                .find(|g| g.slug == slug)
                .map_or_else(|| "Geral".to_string(), |g| g.nome.clone());
            let menu_games = if self.game_menu_open {
                m.games.clone()
            } else {
                Vec::new()
            };
            let logs = if m.console_open {
                m.formatted_logs()
            } else {
                String::new()
            };
            (
                AppPalette::for_tema(m.tema()),
                m.active_tab,
                m.ctx.app_version.clone(),
                slug,
                game_name,
                menu_games,
                m.run_status.clone(),
                m.coord_pos(),
                m.pause_key_label(),
                m.stop_key_label(),
                m.console_open,
                m.wait_remaining_sec(),
                m.log_entries.back().cloned(),
                logs,
                m.log_seq,
            )
        };
        let games = games_for_menu;

        self.coord_header.update(cx, |v, _| v.pal = pal);
        self.coord_footer.update(cx, |v, _| v.pal = pal);

        if console_open && log_seq != self.last_log_seq {
            self.last_log_seq = log_seq;
            self.console_scroll.scroll_to_bottom();
        }

        let (dot_color, estado_texto) = if !run_status.running {
            (pal.ponto, "Parado")
        } else if run_status.paused {
            (pal.aviso, "Pausado")
        } else if run_status.mode.as_deref() == Some("gravar") {
            (pal.gravar, "Gravando")
        } else {
            (pal.ok, "Reproduzindo")
        };

        let show_pause = run_status.running && run_status.mode.as_deref() != Some("gravar");
        let show_stop = run_status.running;

        let mut game_selector = div().relative().child(
            div()
                .id("top-game-select")
                .min_w(px(150.0))
                .bg(pal.campo)
                .border_1()
                .border_color(pal.borda)
                .px(px(12.0))
                .py(px(8.0))
                .flex()
                .items_center()
                .justify_between()
                .gap(px(10.0))
                .text_size(px(13.0))
                .font_weight(gpui_kit::FontWeight::MEDIUM)
                .text_color(pal.texto)
                .cursor(CursorStyle::PointingHand)
                .on_mouse_down(gpui_kit::MouseButton::Left, |_, _, cx| {
                    cx.stop_propagation();
                })
                .on_click(cx.listener(|this, _, _, cx| {
                    this.game_menu_open = !this.game_menu_open;
                    cx.notify();
                }))
                .child(format!("Jogo: {active_game_name}"))
                .child(div().text_size(px(10.0)).text_color(pal.mudo).child("▾")),
        );

        if self.game_menu_open {
            let mut inner_menu = div().flex().flex_col();
            for (idx, g) in games.iter().enumerate() {
                let slug = g.slug.clone();
                let nome = g.nome.clone();
                let is_cur = slug == active_slug;
                inner_menu = inner_menu.child(
                    div()
                        .id(("top-game-opt", idx))
                        .px(px(12.0))
                        .py(px(8.0))
                        .text_size(px(13.0))
                        .text_color(if is_cur { pal.acento } else { pal.texto })
                        .cursor(CursorStyle::PointingHand)
                        .hover(move |s| s.bg(pal.botao))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.game_menu_open = false;
                            let slug = slug.clone();
                            this.model.update(cx, |m, cx| {
                                if let Err(e) = m.switch_game(&slug, cx) {
                                    m.add_log(&format!("⚠ {e}"));
                                }
                                cx.notify();
                            });
                        }))
                        .child(format!("Jogo: {nome}")),
                );
            }
            let menu = div()
                .min_w(px(150.0))
                .bg(pal.cartao)
                .border_1()
                .border_color(pal.borda)
                .overflow_hidden()
                .child(inner_menu.max_h(px(280.0)).overflow_y_scrollbar());
            game_selector =
                game_selector.child(div().absolute().top_full().left_0().mt(px(4.0)).child(
                    deferred_dropdown_with_shadow(
                        false,
                        pal.menu_shadow(),
                        menu.into_any_element(),
                    ),
                ));
        }

        let mut header = div()
            .flex()
            .items_center()
            .gap(px(14.0))
            .px(px(28.0))
            .py(px(12.0))
            .bg(pal.topo)
            .border_b_1()
            .border_color(pal.linha)
            .child(game_selector)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .text_color(pal.suave)
                    .whitespace_nowrap()
                    .child(div().size(px(9.0)).rounded_full().bg(dot_color))
                    .child(estado_texto),
            );

        if coord_pos == CoordPos::Topo {
            header = header.child(div().ml_auto().child(self.coord_header.clone()));
        }

        let mut actions_row = div().flex().items_center().gap(px(10.0));
        if coord_pos != CoordPos::Topo {
            actions_row = actions_row.ml_auto();
        }
        if show_pause {
            let label = format!(
                "{} · {pause_key}",
                if run_status.paused {
                    "Continuar"
                } else {
                    "Pausar"
                }
            );
            actions_row = actions_row.child(
                btn(
                    "top-pause",
                    label,
                    BtnVariant::Default,
                    BtnSize::Normal,
                    false,
                    pal,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.model.update(cx, |m, cx| {
                        m.ctx.toggle_pause_and_notify();
                        cx.notify();
                    });
                })),
            );
        }
        if show_stop {
            actions_row = actions_row.child(
                btn(
                    "top-stop",
                    format!("Parar · {stop_key}"),
                    BtnVariant::Danger,
                    BtnSize::Normal,
                    false,
                    pal,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.model.update(cx, |m, cx| {
                        m.ctx.run.request_stop();
                        cx.notify();
                    });
                })),
            );
        }
        if show_pause || show_stop {
            header = header.child(actions_row);
        }

        let console_summary = if let Some(sec) = wait_sec {
            div()
                .flex()
                .items_center()
                .gap(px(4.0))
                .child(
                    div()
                        .font_weight(gpui_kit::FontWeight::MEDIUM)
                        .text_color(pal.ok)
                        .child("Esperando"),
                )
                .child(
                    div()
                        .font_family("Consolas")
                        .text_color(pal.suave)
                        .child(format_countdown(sec)),
                )
                .into_any_element()
        } else if let Some(entry) = last_log {
            div()
                .flex()
                .items_center()
                .gap(px(4.0))
                .min_w_0()
                .overflow_hidden()
                .child(
                    div()
                        .flex_shrink_0()
                        .font_weight(gpui_kit::FontWeight::MEDIUM)
                        .text_color(pal.ok)
                        .child(format!("[{}]", entry.hora)),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_color(pal.suave)
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .child(entry.texto),
                )
                .into_any_element()
        } else {
            div()
                .text_color(pal.suave)
                .child("Pronto.")
                .into_any_element()
        };

        let mut console_bar = div()
            .id("console-toggle")
            .w_full()
            .flex()
            .items_center()
            .gap(px(10.0))
            .px(px(28.0))
            .py(px(10.0))
            .cursor(CursorStyle::PointingHand)
            .on_click(cx.listener(|this, _, _, cx| {
                this.model.update(cx, |m, cx| {
                    m.console_open = !m.console_open;
                    cx.notify();
                });
            }))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .child(console_summary),
            );

        if coord_pos == CoordPos::Rodape {
            console_bar = console_bar.child(self.coord_footer.clone());
        }

        console_bar = console_bar.child(
            div()
                .flex_shrink_0()
                .text_size(px(12.0))
                .text_color(pal.mudo)
                .child(if console_open {
                    "Mensagens ▾"
                } else {
                    "Mensagens ▴"
                }),
        );

        let mut console_section = div()
            .w_full()
            .bg(pal.lateral)
            .border_t_1()
            .border_color(pal.linha)
            .text_size(px(12.0))
            .flex()
            .flex_col()
            .child(console_bar);

        if console_open {
            console_section = console_section.child(
                div()
                    .px(px(28.0))
                    .pb(px(14.0))
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .child(
                        div()
                            .flex()
                            .justify_end()
                            .gap(px(8.0))
                            .child(
                                btn(
                                    "console-copy",
                                    "Copiar",
                                    BtnVariant::Default,
                                    BtnSize::Normal,
                                    false,
                                    pal,
                                )
                                .on_click(cx.listener(
                                    move |this, _, _, cx| {
                                        let txt = this.model.read(cx).formatted_logs();
                                        cx.write_to_clipboard(ClipboardItem::new_string(txt));
                                    },
                                )),
                            )
                            .child(
                                btn(
                                    "console-clear",
                                    "Limpar",
                                    BtnVariant::Default,
                                    BtnSize::Normal,
                                    false,
                                    pal,
                                )
                                .on_click(cx.listener(
                                    |this, _, _, cx| {
                                        this.model.update(cx, |m, cx| {
                                            m.clear_logs();
                                            cx.notify();
                                        });
                                    },
                                )),
                            ),
                    )
                    .child(
                        div()
                            .id("console-log")
                            .h(px(140.0))
                            .overflow_y_scroll()
                            .track_scroll(&self.console_scroll)
                            .vertical_scrollbar(&self.console_scroll)
                            .bg(pal.bg)
                            .border_1()
                            .border_color(pal.borda)
                            .px(px(12.0))
                            .py(px(10.0))
                            .font_family("Consolas")
                            .text_size(px(12.0))
                            .line_height(px(18.6))
                            .text_color(pal.suave)
                            .child(if all_logs_text.is_empty() {
                                "Pronto.".to_string()
                            } else {
                                all_logs_text
                            }),
                    ),
            );
        }

        let main_col = div()
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .flex_col()
            .child(header)
            .child(if active_tab == TabId::Automatico {
                div()
                    .flex_1()
                    .min_h_0()
                    .min_w_0()
                    .w_full()
                    .flex()
                    .flex_col()
                    .child(self.active_page(active_tab))
                    .into_any_element()
            } else {
                div()
                    .flex_1()
                    .min_h_0()
                    .min_w_0()
                    .w_full()
                    .flex()
                    .flex_col()
                    .overflow_y_scrollbar()
                    .id(("page-scroll", active_tab as usize))
                    .child(self.active_page(active_tab))
                    .into_any_element()
            })
            .child(console_section);

        div()
            .relative()
            .size_full()
            .line_height(relative(1.22))
            .bg(pal.bg)
            .text_color(pal.texto)
            .flex()
            .track_focus(&self.shell_focus)
            .on_key_down(cx.listener(|this, ev: &gpui_kit::KeyDownEvent, _, cx| {
                if ev.keystroke.key == "escape" {
                    let had_game_menu = this.game_menu_open;
                    this.game_menu_open = false;
                    this.model.update(cx, |m, cx| {
                        m.dismiss_menus_seq += 1;
                        cx.notify();
                    });
                    if had_game_menu {
                        cx.notify();
                    }
                }
            }))
            .on_mouse_down(
                gpui_kit::MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    let had_game_menu = this.game_menu_open;
                    if had_game_menu {
                        this.game_menu_open = false;
                        cx.notify();
                    }
                    this.model.update(cx, |m, cx| {
                        m.dismiss_menus_seq += 1;
                        cx.notify();
                    });
                }),
            )
            .child(self.render_sidebar(active_tab, &version, pal, cx))
            .child(main_col)
            .child(self.confirm_prompt.clone())
            .child(self.novidades.clone())
    }
}
