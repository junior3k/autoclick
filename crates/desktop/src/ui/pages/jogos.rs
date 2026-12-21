//! Games page (`JogosPage`) with Simple/Complete layout, visual & Roblox detection, and per-game stats.

use crate::dialogs::{ensure_utf8_bom, save_csv_dialog_sync};
use crate::state::{GlobalAppModel, LayoutMode};
use crate::theme::AppPalette;
use crate::ui::widgets::{
    BtnSize, BtnVariant, btn, card_box, form_row, left_accent_stripe, square_checkbox,
    styled_input,
};
use autoclick_application::game_service::{
    create_game, delete_game, detect_game_from_screen, detect_roblox_game,
    export_game_statistics_csv, get_game_statistics, list_all_games, save_game_options,
    save_roblox_clues, suggest_detected_roblox_game, switch_game_with_reason, update_game,
};
use autoclick_application::settings_service::get_config;
use autoclick_domain::games::GameProfile;
use gpui_kit::component::input::InputState;
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    App, AppContext as _, Context, CursorStyle, Entity, FontFeatures, InteractiveElement as _,
    IntoElement, ParentElement as _, Render, StatefulInteractiveElement as _, Styled as _, Window,
    div, px,
};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::{Arc, LazyLock};

fn tabular_nums() -> FontFeatures {
    static TNUM: LazyLock<Arc<Vec<(String, u32)>>> =
        LazyLock::new(|| Arc::new(vec![("tnum".to_string(), 1)]));
    FontFeatures(TNUM.clone())
}

fn fmt_dur_jogos(seg: f64) -> String {
    let s = seg.max(0.0).round() as u64;
    let h = s / 3600;
    let m = (s % 3600) / 60;
    let r = s % 60;
    if h > 0 {
        format!("{h} h {m:02} min")
    } else if m > 0 {
        format!("{m} min")
    } else {
        format!("{r} s")
    }
}

fn fmt_stat_num(v: f64) -> String {
    if !v.is_finite() || v <= 0.0 {
        return "—".into();
    }
    let rounded = (v * 10.0).round() / 10.0;
    if (rounded - rounded.round()).abs() < 1e-9 {
        format!("{}", rounded.round() as i64)
    } else {
        format!("{rounded:.1}")
    }
}

fn count_pngs_in_dir(dir: &std::path::Path) -> usize {
    std::fs::read_dir(dir)
        .ok()
        .map_or(0, |rd| {
            rd.flatten()
                .filter(|e| {
                    e.path()
                        .extension()
                        .and_then(|s| s.to_str())
                        .is_some_and(|ext| ext.eq_ignore_ascii_case("png"))
                })
                .count()
        })
}

pub struct JogosPage {
    selected_slug: String,
    edit_nome: String,
    stats: Vec<Value>,
    png_counts: HashMap<String, usize>,
    roblox_open: bool,
    msg: String,
    msg_err: bool,
    sig_info: String,
    sig_busy: bool,
    rbx_info: String,
    rbx_busy: bool,
    last_tab_seq: u64,
    last_game_seq: u64,
    last_finished_seq: u64,

    assinatura_in: Entity<InputState>,
    ids_in: Entity<InputState>,
}

impl JogosPage {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let model = cx.global::<GlobalAppModel>().0.clone();
        cx.observe(&model, |_, _, cx| cx.notify()).detach();
        let active = model.read(cx).active_game_slug();
        let initial_rbx = {
            let m = model.read(cx);
            let det = m.cfg_bool("detectar_jogo", false);
            let sel_has_ids = m
                .games
                .iter()
                .find(|g| g.slug == active)
                .is_some_and(|g| g.slug != "geral" && !g.ids.is_empty());
            det || sel_has_ids
        };
        let assinatura_in =
            cx.new(|cx| InputState::new(window, cx).placeholder("logo_do_jogo, menu_inicial"));
        let ids_in = cx.new(|cx| InputState::new(window, cx).placeholder("123456, 789012"));
        let mut page = Self {
            selected_slug: active,
            edit_nome: String::new(),
            stats: Vec::new(),
            png_counts: HashMap::new(),
            roblox_open: initial_rbx,
            msg: String::new(),
            msg_err: false,
            sig_info: String::new(),
            sig_busy: false,
            rbx_info: String::new(),
            rbx_busy: false,
            last_tab_seq: u64::MAX,
            last_game_seq: u64::MAX,
            last_finished_seq: u64::MAX,
            assinatura_in,
            ids_in,
        };
        page.refresh_all(window, cx);
        page
    }

    fn sync_form(&mut self, g: Option<&GameProfile>, window: &mut Window, cx: &mut App) {
        let Some(g) = g else {
            return;
        };
        self.edit_nome = g.nome.clone();
        let is_geral = g.slug == "geral";
        let ids_str = if is_geral {
            String::new()
        } else {
            g.ids.join(", ")
        };
        let ass_str = if is_geral {
            String::new()
        } else {
            g.assinatura.join(", ")
        };
        self.ids_in
            .update(cx, |i, cx| i.set_value(ids_str, window, cx));
        self.assinatura_in
            .update(cx, |i, cx| i.set_value(ass_str, window, cx));
    }

    fn refresh_all(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let model = cx.global::<GlobalAppModel>().0.clone();
        let ctx = model.read(cx).ctx.clone();
        let list = list_all_games(&ctx);
        let stats = get_game_statistics(&ctx);
        let active = model.read(cx).active_game_slug();
        let mut counts = HashMap::with_capacity(list.len());
        for g in &list {
            if g.slug != "geral" {
                let cnt = ctx
                    .buttons_dirs(&g.slug)
                    .first()
                    .map_or(0, |d| count_pngs_in_dir(d));
                counts.insert(g.slug.clone(), cnt);
            }
        }
        self.png_counts = counts;
        model.update(cx, |m, _| m.games = list.clone());
        if !list.iter().any(|g| g.slug == self.selected_slug) {
            self.selected_slug = active;
        }
        let chosen = list
            .iter()
            .find(|g| g.slug == self.selected_slug)
            .or_else(|| list.first())
            .cloned();
        self.sync_form(chosen.as_ref(), window, cx);
        self.stats = stats;
    }

    fn dizer(&mut self, txt: impl Into<String>, err: bool) {
        self.msg = txt.into();
        self.msg_err = err;
    }

    fn export_stats_csv_action(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |this_weak, cx| {
            let picked = cx
                .background_executor()
                .spawn(async move { save_csv_dialog_sync("estatisticas.csv") })
                .await;
            let Some(path) = picked else {
                return;
            };
            let _ = this_weak.update(cx, |this, cx| {
                let model = cx.global::<GlobalAppModel>().0.clone();
                let ctx = model.read(cx).ctx.clone();
                match export_game_statistics_csv(&ctx, &path) {
                    Ok(()) => {
                        ensure_utf8_bom(&path);
                        let disp = path.display().to_string();
                        model.update(cx, |m, cx| {
                            m.add_log(&format!("✔ Estatísticas salvas em {disp}"));
                            cx.notify();
                        });
                        this.dizer(format!("Estatísticas salvas em {disp}"), false);
                        cx.notify();
                    }
                    Err(e) => {
                        this.dizer(e, true);
                        cx.notify();
                    }
                }
            });
        })
        .detach();
    }

    fn detect_screen_action(&mut self, cx: &mut Context<Self>) {
        if self.sig_busy {
            return;
        }
        self.sig_busy = true;
        self.sig_info = "…".into();
        let model = cx.global::<GlobalAppModel>().0.clone();
        let ctx = model.read(cx).ctx.clone();
        cx.spawn(async move |this_weak, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { detect_game_from_screen(&ctx) })
                .await;
            let _ = this_weak.update(cx, |this, cx| {
                this.sig_busy = false;
                match res {
                    Ok(r) => {
                        this.sig_info = r.message;
                        let model = cx.global::<GlobalAppModel>().0.clone();
                        model.update(cx, |m, cx| {
                            m.config = get_config(&m.ctx);
                            m.games = list_all_games(&m.ctx);
                            if r.slug.is_some() {
                                m.game_changed_seq += 1;
                            }
                            cx.notify();
                        });
                        let ctx = model.read(cx).ctx.clone();
                        this.stats = get_game_statistics(&ctx);
                    }
                    Err(e) => {
                        this.sig_info = e;
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn detect_logs_action(&mut self, cx: &mut Context<Self>) {
        if self.rbx_busy {
            return;
        }
        self.rbx_busy = true;
        self.rbx_info = "…".into();
        let model = cx.global::<GlobalAppModel>().0.clone();
        let ctx = model.read(cx).ctx.clone();
        cx.spawn(async move |this_weak, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { detect_roblox_game(&ctx, None) })
                .await;
            let _ = this_weak.update(cx, |this, cx| {
                this.rbx_busy = false;
                this.rbx_info = res.message;
                let model = cx.global::<GlobalAppModel>().0.clone();
                model.update(cx, |m, cx| {
                    m.config = get_config(&m.ctx);
                    m.games = list_all_games(&m.ctx);
                    m.game_changed_seq += 1;
                    cx.notify();
                });
                let ctx = model.read(cx).ctx.clone();
                this.stats = get_game_statistics(&ctx);
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn register_detected_roblox_action(&mut self, cx: &mut Context<Self>) {
        if self.rbx_busy {
            return;
        }
        self.rbx_busy = true;
        self.rbx_info = "Perguntando o nome ao Roblox…".into();
        let model = cx.global::<GlobalAppModel>().0.clone();
        let ctx = model.read(cx).ctx.clone();
        cx.spawn(async move |this_weak, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { suggest_detected_roblox_game(&ctx, None) })
                .await;
            let _ = this_weak.update(cx, |this, cx| {
                this.rbx_busy = false;
                match res {
                    Ok(suggested) => {
                        this.rbx_info = if suggested.nome.is_some() {
                            String::new()
                        } else {
                            "Não consegui o nome pela internet; digite à mão.".into()
                        };
                        let ids = suggested.ids;
                        let ids_csv = ids.join(", ");
                        let initial = suggested.nome.unwrap_or_default();
                        let model = cx.global::<GlobalAppModel>().0.clone();
                        let page_ent = cx.entity().clone();
                        model.update(cx, |m, cx| {
                            m.ask_prompt(
                                "Cadastrar jogo",
                                format!("Nome do jogo (ids {ids_csv}):"),
                                initial,
                                "",
                                "Salvar",
                                move |nome, cx| {
                                    let Some(nome) = nome else {
                                        return;
                                    };
                                    let model = cx.global::<GlobalAppModel>().0.clone();
                                    let ctx = model.read(cx).ctx.clone();
                                    if ctx.run.running.load(std::sync::atomic::Ordering::SeqCst) {
                                        page_ent.update(cx, |p, cx| {
                                            p.rbx_info = "Pare a função atual antes de criar e trocar de jogo.".into();
                                            cx.notify();
                                        });
                                        return;
                                    }
                                    match create_game(&ctx, &nome, &ids_csv) {
                                        Ok(created) => {
                                            let _ = switch_game_with_reason(
                                                &ctx,
                                                &created.slug,
                                                "novo",
                                            );
                                            model.update(cx, |m, cx| {
                                                m.config = get_config(&m.ctx);
                                                m.games = list_all_games(&m.ctx);
                                                m.game_changed_seq += 1;
                                                cx.notify();
                                            });
                                            page_ent.update(cx, |p, cx| {
                                                p.selected_slug = created.slug.clone();
                                                p.rbx_info = format!(
                                                    "Jogo cadastrado: {}.",
                                                    created.nome
                                                );
                                                p.stats = get_game_statistics(&ctx);
                                                cx.notify();
                                            });
                                        }
                                        Err(e) => page_ent.update(cx, |p, cx| {
                                            p.rbx_info = e;
                                            cx.notify();
                                        }),
                                    }
                                },
                            );
                            cx.notify();
                        });
                    }
                    Err(e) => {
                        this.rbx_info = e;
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn collect_clues_action(&mut self, cx: &mut Context<Self>) {
        if self.rbx_busy {
            return;
        }
        self.rbx_busy = true;
        self.rbx_info = "…".into();
        let model = cx.global::<GlobalAppModel>().0.clone();
        let ctx = model.read(cx).ctx.clone();
        cx.spawn(async move |this_weak, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { save_roblox_clues(&ctx, None) })
                .await;
            let _ = this_weak.update(cx, |this, cx| {
                this.rbx_busy = false;
                match res {
                    Ok((arquivo, resumo)) => {
                        this.rbx_info = format!(
                            "Salvei {arquivo} (só as linhas úteis; pode mandar esse arquivo). {resumo}"
                        );
                    }
                    Err(e) => {
                        this.rbx_info = e;
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
}

impl Render for JogosPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let model = cx.global::<GlobalAppModel>().0.clone();
        let (pal, layout, parado, games, active_slug, detectar_jogo, tab_seq, game_seq, fin_seq) = {
            let m = model.read(cx);
            (
                AppPalette::for_tema(m.tema()),
                m.jogos_layout,
                !m.run_status.running,
                m.games.clone(),
                m.active_game_slug(),
                m.cfg_bool("detectar_jogo", false),
                m.tab_visit_seq,
                m.game_changed_seq,
                m.last_finished_seq,
            )
        };

        if tab_seq != self.last_tab_seq {
            self.last_tab_seq = tab_seq;
            self.last_game_seq = game_seq;
            self.last_finished_seq = fin_seq;
            self.msg.clear();
            self.msg_err = false;
            self.sig_info.clear();
            self.rbx_info.clear();
            self.selected_slug = active_slug.clone();
            let sel_has_ids = games
                .iter()
                .find(|g| g.slug == self.selected_slug)
                .is_some_and(|g| g.slug != "geral" && !g.ids.is_empty());
            self.roblox_open = detectar_jogo || sel_has_ids;
            self.refresh_all(window, cx);
        } else if game_seq != self.last_game_seq || fin_seq != self.last_finished_seq {
            self.last_game_seq = game_seq;
            self.last_finished_seq = fin_seq;
            self.refresh_all(window, cx);
        }

        let selected_game = games
            .iter()
            .find(|g| g.slug == self.selected_slug)
            .or_else(|| games.first())
            .cloned();
        let is_geral = selected_game.as_ref().is_none_or(|g| g.slug == "geral");
        let com_ids = games.iter().any(|g| !g.ids.is_empty());

        let game_display = |slug: &str| -> String {
            games
                .iter()
                .find(|g| g.slug == slug)
                .map_or_else(|| slug.to_string(), |g| g.nome.clone())
        };

        let top = div()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(12.0))
            .child(
                div()
                    .text_size(px(22.0))
                    .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                    .text_color(pal.texto)
                    .child("Jogos"),
            )
            .child(
                btn(
                    "jogos-layout-toggle",
                    if layout == LayoutMode::Simples {
                        "Layout completo"
                    } else {
                        "Layout simples"
                    },
                    BtnVariant::Subtle,
                    BtnSize::Normal,
                    false,
                    pal,
                )
                .on_click(cx.listener(|_, _, _, cx| {
                    let model = cx.global::<GlobalAppModel>().0.clone();
                    model.update(cx, |m, cx| {
                        let next = if m.jogos_layout == LayoutMode::Simples {
                            LayoutMode::Completo
                        } else {
                            LayoutMode::Simples
                        };
                        m.set_jogos_layout(next);
                        cx.notify();
                    });
                })),
            );

        let jg_heading = |title: &'static str, sub: &str, sub_mb: f32| -> gpui_kit::Div {
            div()
                .flex()
                .flex_col()
                .child(
                    div()
                        .mb(px(12.0))
                        .text_size(px(14.0))
                        .font_weight(gpui_kit::FontWeight::BOLD)
                        .text_color(pal.texto)
                        .child(title),
                )
                .child(
                    div()
                        .when(sub_mb > 0.0, |d| d.mb(px(sub_mb)))
                        .text_size(px(12.0))
                        .text_color(pal.mudo)
                        .child(sub.to_string()),
                )
        };

        let mut games_tbl = div().min_w_full().flex().flex_col().child({
            let mut hdr = div()
                .flex()
                .items_center()
                .gap(px(20.0))
                .px(px(10.0))
                .py(px(8.0))
                .border_b_1()
                .border_color(pal.borda)
                .text_size(px(12.0))
                .font_weight(gpui_kit::FontWeight::MEDIUM)
                .text_color(pal.mudo)
                .child(div().flex_1().min_w_0().whitespace_nowrap().child("Jogo"));
            if com_ids {
                hdr = hdr.child(
                    div()
                        .w(px(180.0))
                        .flex_shrink_0()
                        .whitespace_nowrap()
                        .child("Ids (Roblox)"),
                );
            }
            hdr.child(
                div()
                    .w(px(90.0))
                    .flex_shrink_0()
                    .whitespace_nowrap()
                    .text_right()
                    .font_features(tabular_nums())
                    .child("Botões"),
            )
        });

        for (idx, g) in games.iter().enumerate() {
            let active_row = self.selected_slug == g.slug;
            let is_in_use = active_slug == g.slug;
            let g_clone = g.clone();
            let mut tr = div()
                .id(("jogos-row", idx))
                .relative()
                .flex()
                .items_center()
                .gap(px(20.0))
                .px(px(10.0))
                .py(px(9.0))
                .text_size(px(13.0))
                .when(idx > 0, |d| d.border_t_1().border_color(pal.linha))
                .cursor(CursorStyle::PointingHand)
                .hover(move |s| s.bg(pal.campo))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.selected_slug = g_clone.slug.clone();
                    let sel_has_ids = g_clone.slug != "geral" && !g_clone.ids.is_empty();
                    let det = cx
                        .global::<GlobalAppModel>()
                        .0
                        .read(cx)
                        .cfg_bool("detectar_jogo", false);
                    this.roblox_open = det || sel_has_ids;
                    this.sync_form(Some(&g_clone), window, cx);
                    cx.notify();
                }))
                .when(active_row, |d| {
                    d.bg(pal.campo).child(left_accent_stripe(pal))
                })
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .whitespace_nowrap()
                        .text_color(pal.texto)
                        .child(format!("{}{}", if is_in_use { "▶ " } else { "" }, g.nome)),
                );
            if com_ids {
                tr = tr.child(
                    div()
                        .w(px(180.0))
                        .flex_shrink_0()
                        .whitespace_nowrap()
                        .text_size(px(12.0))
                        .text_color(pal.mudo)
                        .child(if g.ids.is_empty() {
                            "—".into()
                        } else {
                            g.ids.join(", ")
                        }),
                );
            }
            let btn_count = if g.slug == "geral" {
                "—".to_string()
            } else {
                self.png_counts
                    .get(&g.slug)
                    .copied()
                    .unwrap_or(0)
                    .to_string()
            };
            tr = tr.child(
                div()
                    .w(px(90.0))
                    .flex_shrink_0()
                    .whitespace_nowrap()
                    .text_right()
                    .font_features(tabular_nums())
                    .text_color(pal.texto)
                    .child(btn_count),
            );
            games_tbl = games_tbl.child(tr);
        }

        let mut list_rod = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(8.0))
            .mt(px(12.0))
            .child(
                btn(
                    "jogos-use",
                    "Usar este jogo",
                    BtnVariant::Primary,
                    BtnSize::Normal,
                    !parado || selected_game.is_none() || self.selected_slug == active_slug,
                    pal,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    let slug = this.selected_slug.clone();
                    let model = cx.global::<GlobalAppModel>().0.clone();
                    let res = model.update(cx, |m, cx| {
                        let r = m.switch_game(&slug, cx);
                        cx.notify();
                        r
                    });
                    match res {
                        Ok(()) => {
                            let nome = model
                                .read(cx)
                                .games
                                .iter()
                                .find(|g| g.slug == slug)
                                .map_or(slug.clone(), |g| g.nome.clone());
                            this.dizer(format!("Jogo em uso: {nome}."), false);
                        }
                        Err(e) => this.dizer(e, true),
                    }
                    cx.notify();
                })),
            )
            .child(
                btn(
                    "jogos-new",
                    "Novo jogo…",
                    BtnVariant::Subtle,
                    BtnSize::Normal,
                    !parado,
                    pal,
                )
                .on_click(cx.listener(|_, _, _, cx| {
                    let model = cx.global::<GlobalAppModel>().0.clone();
                    let page_ent = cx.entity().clone();
                    model.update(cx, |m, cx| {
                        m.ask_prompt(
                            "Novo jogo",
                            "Nome do programa ou jogo (ex.: Planilha, Blox Fruits):",
                            "",
                            "",
                            "Salvar",
                            move |nome, cx| {
                                let Some(nome) = nome else {
                                    return;
                                };
                                let model = cx.global::<GlobalAppModel>().0.clone();
                                let ctx = model.read(cx).ctx.clone();
                                match create_game(&ctx, &nome, "") {
                                    Ok(created) => {
                                        let _ = switch_game_with_reason(
                                            &ctx,
                                            &created.slug,
                                            "novo",
                                        );
                                        model.update(cx, |m, cx| {
                                            m.config = get_config(&m.ctx);
                                            m.games = list_all_games(&m.ctx);
                                            m.game_changed_seq += 1;
                                            cx.notify();
                                        });
                                        page_ent.update(cx, |p, cx| {
                                            p.selected_slug = created.slug.clone();
                                            p.dizer(
                                                format!("Jogo criado e em uso: {}.", created.nome),
                                                false,
                                            );
                                            cx.notify();
                                        });
                                    }
                                    Err(e) => page_ent.update(cx, |p, cx| {
                                        p.dizer(e, true);
                                        cx.notify();
                                    }),
                                }
                            },
                        );
                        cx.notify();
                    });
                })),
            );

        if layout == LayoutMode::Completo {
            list_rod = list_rod.child(
                btn(
                    "jogos-save-opts",
                    "Salvar minhas opções neste jogo",
                    BtnVariant::Subtle,
                    BtnSize::Normal,
                    !parado,
                    pal,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    let model = cx.global::<GlobalAppModel>().0.clone();
                    let ctx = model.read(cx).ctx.clone();
                    match save_game_options(&ctx) {
                        Ok(_) => this.dizer("Opções guardadas no jogo em uso.", false),
                        Err(e) => this.dizer(e, true),
                    }
                    cx.notify();
                })),
            );
        }

        list_rod = list_rod.child(div().flex_1()).child(
            btn(
                "jogos-del",
                "Apagar…",
                BtnVariant::Danger,
                BtnSize::Normal,
                !parado || is_geral,
                pal,
            )
            .on_click(cx.listener(|_, _, _, cx| {
                let model = cx.global::<GlobalAppModel>().0.clone();
                let page_ent = cx.entity().clone();
                let sel = cx.entity().read(cx).selected_slug.clone();
                let nome = model
                    .read(cx)
                    .games
                    .iter()
                    .find(|g| g.slug == sel)
                    .map_or_else(|| sel.clone(), |g| g.nome.clone());
                model.update(cx, |m, cx| {
                    m.ask_confirm(
                        format!("Apagar “{nome}”?"),
                        "Os botões, regras e gravações dele vão para a pasta jogos/_apagados; dá para recuperar à mão.",
                        "Apagar",
                        true,
                        move |ok, cx| {
                            if !ok {
                                return;
                            }
                            let model = cx.global::<GlobalAppModel>().0.clone();
                            let ctx = model.read(cx).ctx.clone();
                            let was_active = model.read(cx).active_game_slug() == sel;
                            match delete_game(&ctx, &sel) {
                                Ok(_) => {
                                    model.update(cx, |m, cx| {
                                        if was_active {
                                            m.config = get_config(&m.ctx);
                                        }
                                        m.games = list_all_games(&m.ctx);
                                        m.game_changed_seq += 1;
                                        cx.notify();
                                    });
                                    let current_active = model.read(cx).active_game_slug();
                                    page_ent.update(cx, |p, cx| {
                                        p.selected_slug = current_active;
                                        p.dizer(format!("“{nome}” apagado."), false);
                                        cx.notify();
                                    });
                                }
                                Err(e) => page_ent.update(cx, |p, cx| {
                                    p.dizer(e, true);
                                    cx.notify();
                                }),
                            }
                        },
                    );
                    cx.notify();
                });
            })),
        );

        let mut card_games = card_box(pal)
            .child(jg_heading(
                "Seus jogos",
                &format!(
                    "Em uso: {}. “Geral” vale para qualquer programa ou jogo; crie um jogo só quando quiser botões e scripts separados. As páginas Gravar, Botões e Automático usam os arquivos do jogo escolhido (pasta jogos/NOME).",
                    game_display(&active_slug)
                ),
                12.0,
            ))
            .child(div().w_full().overflow_x_scrollbar().child(games_tbl))
            .child(list_rod);
        if !parado {
            card_games = card_games.child(
                div()
                    .my(px(12.0))
                    .text_size(px(12.0))
                    .text_color(pal.mudo)
                    .child("Pare a função atual para trocar, criar ou apagar jogos."),
            );
        }

        let mut col = div()
            .w_full()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(14.0))
            .child(card_games);

        if layout == LayoutMode::Completo {
            let mut sig_card = card_box(pal)
                .child(jg_heading(
                    "Reconhecer o jogo",
                    if is_geral {
                        "O jogo Geral não tem assinatura. Escolha ou crie um jogo para cadastrar."
                    } else {
                        "Assinatura: nomes de PNGs (pasta de botões do jogo) que só existem nesse jogo. Com ela o app percebe qual jogo está na tela."
                    },
                    0.0,
                ))
                .child(form_row(
                    "Assinatura visual (nomes de PNG)",
                    None,
                    div()
                        .w_full()
                        .max_w(px(360.0))
                        .child(styled_input(&self.assinatura_in, pal).disabled(is_geral))
                        .into_any_element(),
                    pal,
                ))
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap(px(8.0))
                        .mt(px(12.0))
                        .child(
                            btn(
                                "jogos-save-sig",
                                "Salvar assinatura",
                                BtnVariant::Subtle,
                                BtnSize::Normal,
                                is_geral || self.sig_busy,
                                pal,
                            )
                            .on_click(cx.listener(|this, _, window, cx| {
                                let model = cx.global::<GlobalAppModel>().0.clone();
                                let ctx = model.read(cx).ctx.clone();
                                let saved_ids = model
                                    .read(cx)
                                    .games
                                    .iter()
                                    .find(|g| g.slug == this.selected_slug)
                                    .map(|g| g.ids.join(", "))
                                    .unwrap_or_default();
                                let ass = this.assinatura_in.read(cx).value().to_string();
                                match update_game(
                                    &ctx,
                                    &this.selected_slug,
                                    &this.edit_nome,
                                    &saved_ids,
                                    &ass,
                                    None,
                                ) {
                                    Ok(_) => {
                                        this.sig_info = "Salvo.".into();
                                        this.refresh_all(window, cx);
                                    }
                                    Err(e) => this.sig_info = e,
                                }
                                cx.notify();
                            })),
                        )
                        .child(
                            btn(
                                "jogos-detect-screen",
                                "Detectar pela tela",
                                BtnVariant::Subtle,
                                BtnSize::Normal,
                                self.sig_busy,
                                pal,
                            )
                            .on_click(cx.listener(|this, _, _, cx| this.detect_screen_action(cx))),
                        ),
                );
            if !self.sig_info.is_empty() {
                sig_card = sig_card.child(
                    div()
                        .min_w_0()
                        .text_size(px(12.0))
                        .text_color(pal.mudo)
                        .child(self.sig_info.clone()),
                );
            }
            col = col.child(sig_card);

            let rbx_open = self.roblox_open;
            let entity_rbx = cx.entity().clone();
            let mut rbx_card = card_box(pal).child(
                div()
                    .id("jogos-rbx-toggle")
                    .when(rbx_open, |d| d.mb(px(8.0)))
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .cursor(CursorStyle::PointingHand)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.roblox_open = !this.roblox_open;
                        cx.notify();
                    }))
                    .child(
                        div()
                            .text_size(px(13.0))
                            .text_color(pal.texto)
                            .child(if rbx_open { "▾" } else { "▸" }),
                    )
                    .child(
                        div()
                            .text_size(px(13.0))
                            .font_weight(gpui_kit::FontWeight::BOLD)
                            .text_color(pal.texto)
                            .child("Roblox (opcional)"),
                    ),
            );
            if rbx_open {
                let entity_rbx_row = entity_rbx.clone();
                rbx_card = rbx_card
                    .child(
                        div()
                            .mt(px(4.0))
                            .mb(px(12.0))
                            .text_size(px(12.0))
                            .text_color(pal.mudo)
                            .child("Só para quem joga Roblox. Se você não usa Roblox, ignore esta parte. Ids: o número que aparece no link do jogo (roblox.com/games/NÚMERO/nome)."),
                    )
                    .child(
                        div()
                            .id("jogos-rbx-liga")
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .mb(px(14.0))
                            .cursor(CursorStyle::PointingHand)
                            .on_click(move |_, _, cx| {
                                let next = !detectar_jogo;
                                let model = cx.global::<GlobalAppModel>().0.clone();
                                let res = model.update(cx, |m, cx| {
                                    let r = m.save_config_patch(
                                        vec![("detectar_jogo".into(), json!(next))],
                                        cx,
                                    );
                                    cx.notify();
                                    r
                                });
                                entity_rbx_row.update(cx, |this, cx| {
                                    if let Err(e) = res {
                                        this.rbx_info = e;
                                    }
                                    cx.notify();
                                });
                            })
                            .child(square_checkbox(
                                "jogos-rbx-sw",
                                detectar_jogo,
                                false,
                                pal,
                                move |next, _, cx| {
                                    cx.stop_propagation();
                                    let model = cx.global::<GlobalAppModel>().0.clone();
                                    let res = model.update(cx, |m, cx| {
                                        let r = m.save_config_patch(
                                            vec![("detectar_jogo".into(), json!(next))],
                                            cx,
                                        );
                                        cx.notify();
                                        r
                                    });
                                    entity_rbx.update(cx, |this, cx| {
                                        if let Err(e) = res {
                                            this.rbx_info = e;
                                        }
                                        cx.notify();
                                    });
                                },
                            ))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .text_size(px(13.0))
                                    .text_color(pal.texto)
                                    .child("Trocar de jogo sozinho pelos logs do Roblox (experimental)"),
                            ),
                    )
                    .child(
                        div()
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
                                    .child("Ids (separados por vírgula)"),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .max_w(px(360.0))
                                    .child(styled_input(&self.ids_in, pal).disabled(is_geral)),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap(px(8.0))
                            .mt(px(12.0))
                            .child(
                                btn(
                                    "jogos-save-ids",
                                    "Salvar ids",
                                    BtnVariant::Subtle,
                                    BtnSize::Normal,
                                    is_geral || self.rbx_busy,
                                    pal,
                                )
                                .on_click(cx.listener(|this, _, window, cx| {
                                    let model = cx.global::<GlobalAppModel>().0.clone();
                                    let ctx = model.read(cx).ctx.clone();
                                    let ids = this.ids_in.read(cx).value().to_string();
                                    let saved_ass = model
                                        .read(cx)
                                        .games
                                        .iter()
                                        .find(|g| g.slug == this.selected_slug)
                                        .map(|g| g.assinatura.join(", "))
                                        .unwrap_or_default();
                                    match update_game(
                                        &ctx,
                                        &this.selected_slug,
                                        &this.edit_nome,
                                        &ids,
                                        &saved_ass,
                                        None,
                                    ) {
                                        Ok(_) => {
                                            this.rbx_info = "Salvo.".into();
                                            this.refresh_all(window, cx);
                                        }
                                        Err(e) => this.rbx_info = e,
                                    }
                                    cx.notify();
                                })),
                            )
                            .child(
                                btn(
                                    "jogos-detect",
                                    "Detectar pelos logs",
                                    BtnVariant::Subtle,
                                    BtnSize::Normal,
                                    self.rbx_busy,
                                    pal,
                                )
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.detect_logs_action(cx);
                                })),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap(px(8.0))
                            .mt(px(12.0))
                            .child(
                                btn(
                                    "jogos-register-detected",
                                    "Cadastrar o jogo detectado…",
                                    BtnVariant::Subtle,
                                    BtnSize::Normal,
                                    self.rbx_busy,
                                    pal,
                                )
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.register_detected_roblox_action(cx);
                                })),
                            )
                            .child(
                                btn(
                                    "jogos-clues",
                                    "Coletar pistas dos logs",
                                    BtnVariant::Subtle,
                                    BtnSize::Normal,
                                    self.rbx_busy,
                                    pal,
                                )
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.collect_clues_action(cx);
                                })),
                            ),
                    );
                if !self.rbx_info.is_empty() {
                    rbx_card = rbx_card.child(
                        div()
                            .min_w_0()
                            .text_size(px(12.0))
                            .text_color(pal.mudo)
                            .child(self.rbx_info.clone()),
                    );
                }
            }
            col = col.child(rbx_card);
        }

        let mut stats_card = card_box(pal).child(jg_heading(
            "Estatísticas por jogo",
            "Calculadas do Histórico (voltas por hora, tempo médio de volta).",
            12.0,
        ));
        if self.stats.is_empty() {
            stats_card = stats_card.child(
                div()
                    .text_size(px(12.0))
                    .text_color(pal.mudo)
                    .child("Ainda não há sessões no Histórico."),
            );
        } else {
            let mut st_tbl = div().min_w_full().flex().flex_col().child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(20.0))
                    .px(px(10.0))
                    .py(px(8.0))
                    .border_b_1()
                    .border_color(pal.borda)
                    .text_size(px(12.0))
                    .font_weight(gpui_kit::FontWeight::MEDIUM)
                    .text_color(pal.mudo)
                    .child(div().flex_1().min_w_0().whitespace_nowrap().child("Jogo"))
                    .child(
                        div()
                            .w(px(70.0))
                            .flex_shrink_0()
                            .whitespace_nowrap()
                            .text_right()
                            .font_features(tabular_nums())
                            .child("Sessões"),
                    )
                    .child(
                        div()
                            .w(px(100.0))
                            .flex_shrink_0()
                            .whitespace_nowrap()
                            .text_right()
                            .font_features(tabular_nums())
                            .child("Tempo ativo"),
                    )
                    .child(
                        div()
                            .w(px(70.0))
                            .flex_shrink_0()
                            .whitespace_nowrap()
                            .text_right()
                            .font_features(tabular_nums())
                            .child("Voltas"),
                    )
                    .child(
                        div()
                            .w(px(75.0))
                            .flex_shrink_0()
                            .whitespace_nowrap()
                            .text_right()
                            .font_features(tabular_nums())
                            .child("Voltas/h"),
                    )
                    .child(
                        div()
                            .w(px(85.0))
                            .flex_shrink_0()
                            .whitespace_nowrap()
                            .text_right()
                            .font_features(tabular_nums())
                            .child("s por volta"),
                    ),
            );
            for (idx, row) in self.stats.iter().enumerate() {
                let jslug = row.get("jogo").and_then(Value::as_str).unwrap_or("");
                let nome = row
                    .get("nome")
                    .and_then(Value::as_str)
                    .map_or_else(|| game_display(jslug), str::to_string);
                let sess = row.get("sessoes").and_then(Value::as_i64).unwrap_or(0);
                let seg = row.get("segundos").and_then(Value::as_f64).unwrap_or(0.0);
                let voltas = row.get("voltas").and_then(Value::as_i64).unwrap_or(0);
                let vh = row
                    .get("voltas_hora")
                    .and_then(Value::as_f64)
                    .unwrap_or(0.0);
                let spv = row
                    .get("seg_por_volta")
                    .and_then(Value::as_f64)
                    .unwrap_or(0.0);
                st_tbl = st_tbl.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(20.0))
                        .px(px(10.0))
                        .py(px(9.0))
                        .when(idx > 0, |d| d.border_t_1().border_color(pal.linha))
                        .text_size(px(13.0))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .whitespace_nowrap()
                                .text_color(pal.texto)
                                .child(nome),
                        )
                        .child(
                            div()
                                .w(px(70.0))
                                .flex_shrink_0()
                                .whitespace_nowrap()
                                .text_right()
                                .font_features(tabular_nums())
                                .text_color(pal.texto)
                                .child(sess.to_string()),
                        )
                        .child(
                            div()
                                .w(px(100.0))
                                .flex_shrink_0()
                                .whitespace_nowrap()
                                .text_right()
                                .font_features(tabular_nums())
                                .text_color(pal.texto)
                                .child(fmt_dur_jogos(seg)),
                        )
                        .child(
                            div()
                                .w(px(70.0))
                                .flex_shrink_0()
                                .whitespace_nowrap()
                                .text_right()
                                .font_features(tabular_nums())
                                .text_color(pal.texto)
                                .child(voltas.to_string()),
                        )
                        .child(
                            div()
                                .w(px(75.0))
                                .flex_shrink_0()
                                .whitespace_nowrap()
                                .text_right()
                                .font_features(tabular_nums())
                                .text_color(pal.texto)
                                .child(fmt_stat_num(vh)),
                        )
                        .child(
                            div()
                                .w(px(85.0))
                                .flex_shrink_0()
                                .whitespace_nowrap()
                                .text_right()
                                .font_features(tabular_nums())
                                .text_color(pal.texto)
                                .child(fmt_stat_num(spv)),
                        ),
                );
            }
            stats_card = stats_card.child(div().w_full().overflow_x_scrollbar().child(st_tbl));
        }

        let top_clicks: Vec<(String, i64)> = self
            .stats
            .iter()
            .find(|r| r.get("jogo").and_then(Value::as_str) == Some(active_slug.as_str()))
            .and_then(|r| r.get("botoes").and_then(Value::as_object))
            .map_or_default(|obj| {
                let mut pairs: Vec<(String, i64)> = obj
                    .iter()
                    .filter_map(|(k, v)| v.as_i64().map(|n| (k.clone(), n)))
                    .collect();
                pairs.sort_by_key(|a| std::cmp::Reverse(a.1));
                pairs.truncate(6);
                pairs
            });

        stats_card = stats_card.child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(8.0))
                .mt(px(12.0))
                .child(
                    btn(
                        "jogos-st-ref",
                        "Atualizar",
                        BtnVariant::Subtle,
                        BtnSize::Normal,
                        false,
                        pal,
                    )
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.refresh_all(window, cx);
                        cx.notify();
                    })),
                )
                .child(
                    btn(
                        "jogos-st-csv",
                        "Exportar CSV…",
                        BtnVariant::Subtle,
                        BtnSize::Normal,
                        false,
                        pal,
                    )
                    .on_click(cx.listener(|this, _, _, cx| this.export_stats_csv_action(cx))),
                ),
        );
        if !top_clicks.is_empty() {
            let summary = top_clicks
                .into_iter()
                .map(|(k, v)| format!("{k} {v}"))
                .collect::<Vec<_>>()
                .join(", ");
            stats_card = stats_card.child(
                div()
                    .my(px(12.0))
                    .text_size(px(12.0))
                    .text_color(pal.mudo)
                    .child(format!("Cliques por botão (jogo em uso): {summary}")),
            );
        }

        col = col.child(stats_card);

        div()
            .w_full()
            .min_w_0()
            .px(px(32.0))
            .py(px(28.0))
            .flex()
            .flex_col()
            .gap(px(16.0))
            .child(top)
            .child(col)
            .child(
                div()
                    .min_h(px(15.0))
                    .text_size(px(12.5))
                    .text_color(if self.msg_err {
                        pal.perigo_texto
                    } else {
                        pal.mudo
                    })
                    .child(self.msg.clone()),
            )
    }
}
