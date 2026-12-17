//! Games page (`JogosPage`) with Simple/Complete layout, Roblox detection, and per-game stats.

use crate::dialogs::{ensure_utf8_bom, save_csv_dialog_sync};
use crate::state::{GlobalAppModel, LayoutMode};
use crate::theme::AppPalette;
use crate::ui::widgets::{
    BtnSize, BtnVariant, btn, card_box, form_row, is_form_stacked, left_accent_stripe, page_pad_x,
    section_heading, styled_input, toggle_switch,
};
use autoclick_application::game_service::{
    create_game, delete_game, detect_roblox_game, export_game_statistics_csv, get_game_statistics,
    list_all_games, roblox_clues, update_game,
};
use autoclick_domain::games::GameProfile;
use gpui_kit::component::input::InputState;
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    App, AppContext as _, Context, CursorStyle, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, StatefulInteractiveElement as _, Styled as _, Window, div, px,
};
use serde_json::{Value, json};
use std::collections::BTreeMap;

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

pub struct JogosPage {
    selected_slug: String,
    edit_nome: String,
    stats: Vec<Value>,
    clues_text: String,
    roblox_open: bool,
    msg: String,
    msg_err: bool,
    info_status: String,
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
            let det = m.cfg_bool("detectar_jogo", true);
            let has_ids = m.games.iter().any(|g| !g.ids.is_empty());
            det || has_ids
        };
        let assinatura_in =
            cx.new(|cx| InputState::new(window, cx).placeholder("logo_do_jogo, menu_inicial"));
        let ids_in = cx.new(|cx| InputState::new(window, cx).placeholder("123456, 789012"));
        let mut page = Self {
            selected_slug: active,
            edit_nome: String::new(),
            stats: Vec::new(),
            clues_text: String::new(),
            roblox_open: initial_rbx,
            msg: String::new(),
            msg_err: false,
            info_status: String::new(),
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
        let ids_str = g.ids.join(", ");
        let ass_str = g.assinatura.join(", ");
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
                .spawn(async move { save_csv_dialog_sync("estatisticas_jogos.csv") })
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
                        this.dizer(format!("Estatísticas salvas em {}", path.display()), false);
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
}

impl Render for JogosPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let model = cx.global::<GlobalAppModel>().0.clone();
        let (pal, layout, parado, games, active_slug, detectar_jogo, game_seq, fin_seq) = {
            let m = model.read(cx);
            (
                AppPalette::for_tema(m.tema()),
                m.jogos_layout,
                !m.run_status.running,
                m.games.clone(),
                m.active_game_slug(),
                m.cfg_bool("detectar_jogo", true),
                m.game_changed_seq,
                m.last_finished_seq,
            )
        };

        if game_seq != self.last_game_seq || fin_seq != self.last_finished_seq {
            self.last_game_seq = game_seq;
            self.last_finished_seq = fin_seq;
            self.refresh_all(window, cx);
        }

        let vp_w = window.viewport_size().width;
        let stack_form = is_form_stacked(vp_w);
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
            .flex_wrap()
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
                    BtnVariant::SubtleBg,
                    BtnSize::Normal,
                    false,
                    pal,
                )
                .on_click(cx.listener(|_, _, _, cx| {
                    let model = cx.global::<GlobalAppModel>().0.clone();
                    model.update(cx, |m, cx| {
                        m.jogos_layout = if m.jogos_layout == LayoutMode::Simples {
                            LayoutMode::Completo
                        } else {
                            LayoutMode::Simples
                        };
                        cx.notify();
                    });
                })),
            );

        let mut games_tbl = div().w_full().flex().flex_col().child({
            let mut hdr = div()
                .flex()
                .items_center()
                .gap(px(12.0))
                .px(px(12.0))
                .py(px(8.0))
                .text_size(px(12.0))
                .font_weight(gpui_kit::FontWeight::MEDIUM)
                .text_color(pal.mudo)
                .child(div().flex_1().min_w_0().child("Jogo"));
            if com_ids {
                hdr = hdr.child(div().w(px(180.0)).flex_shrink_0().child("Ids (Roblox)"));
            }
            hdr.child(
                div()
                    .w(px(130.0))
                    .flex_shrink_0()
                    .text_right()
                    .child("Pasta"),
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
                .gap(px(12.0))
                .px(px(12.0))
                .py(px(9.0))
                .border_t_1()
                .border_color(pal.linha)
                .cursor(CursorStyle::PointingHand)
                .hover(move |s| s.bg(pal.campo))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.selected_slug = g_clone.slug.clone();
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
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_color(pal.texto)
                        .child(format!("{}{}", if is_in_use { "▶ " } else { "" }, g.nome)),
                );
            if com_ids {
                tr = tr.child(
                    div()
                        .w(px(180.0))
                        .flex_shrink_0()
                        .overflow_hidden()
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
            tr = tr.child(
                div()
                    .w(px(130.0))
                    .flex_shrink_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_right()
                    .text_size(px(12.0))
                    .text_color(pal.mudo)
                    .child(g.slug.clone()),
            );
            games_tbl = games_tbl.child(tr);
        }

        let card_games = card_box(pal)
            .child(section_heading(
                "Seus jogos",
                Some(&format!(
                    "Em uso: {}. “Geral” vale para qualquer programa ou jogo; crie um jogo só quando quiser botões e scripts separados.",
                    game_display(&active_slug)
                )),
                pal,
            ))
            .child(div().w_full().overflow_x_scrollbar().child(games_tbl))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(10.0))
                    .mt(px(4.0))
                    .child(
                        btn(
                            "jogos-use",
                            "Usar este jogo",
                            BtnVariant::Primary,
                            BtnSize::Normal,
                            !parado || self.selected_slug == active_slug,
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
                        btn("jogos-new", "Novo jogo…", BtnVariant::Subtle, BtnSize::Normal, !parado, pal)
                            .on_click(cx.listener(|_, _, _, cx| {
                                let model = cx.global::<GlobalAppModel>().0.clone();
                                let page_ent = cx.entity().clone();
                                model.update(cx, |m, cx| {
                                    m.ask_prompt(
                                        "Novo jogo",
                                        "Nome do programa ou jogo (ex.: Planilha, Blox Fruits):",
                                        "",
                                        "ex.: Anime Vanguards",
                                        "Criar",
                                        move |nome, cx| {
                                            let Some(nome) = nome else {
                                                return;
                                            };
                                            let model = cx.global::<GlobalAppModel>().0.clone();
                                            let ctx = model.read(cx).ctx.clone();
                                            match create_game(&ctx, &nome, "") {
                                                Ok(created) => {
                                                    let _ = model.update(cx, |m, cx| {
                                                        m.switch_game(&created.slug, cx)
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
                    )
                    .child(div().flex_1())
                    .child(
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
                                        match delete_game(&ctx, &sel) {
                                            Ok(_) => {
                                                let _ = model.update(cx, |m, cx| {
                                                    m.switch_game("geral", cx)
                                                });
                                                page_ent.update(cx, |p, cx| {
                                                    p.selected_slug = "geral".into();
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
                    ),
            );

        let mut page = div()
            .px(px(32.0))
            .py(px(28.0))
            .flex()
            .flex_col()
            .gap(px(16.0))
            .child(top)
            .child(card_games);

        if layout == LayoutMode::Completo {
            let sig_card = card_box(pal)
                .child(section_heading(
                    "Reconhecer o jogo",
                    Some(if is_geral {
                        "O jogo Geral não tem assinatura. Escolha ou crie um jogo para cadastrar."
                    } else {
                        "Assinatura: nomes de PNGs (pasta de botões do jogo) que só existem nesse jogo."
                    }),
                    pal,
                ))
                .child(form_row(
                    "Assinatura visual (nomes de PNG)",
                    None,
                    div()
                        .w_full()
                        .max_w(px(360.0))
                        .child(styled_input(&self.assinatura_in, pal).disabled(is_geral))
                        .into_any_element(),
                    stack_form,
                    pal,
                ))
                .child(
                    div().flex().flex_wrap().items_center().gap(px(10.0)).child(
                        btn("jogos-save-sig", "Salvar assinatura", BtnVariant::Subtle, BtnSize::Normal, is_geral, pal)
                            .on_click(cx.listener(|this, _, window, cx| {
                                let model = cx.global::<GlobalAppModel>().0.clone();
                                let ctx = model.read(cx).ctx.clone();
                                let ids = this.ids_in.read(cx).value().to_string();
                                let ass = this.assinatura_in.read(cx).value().to_string();
                                match update_game(&ctx, &this.selected_slug, &this.edit_nome, &ids, &ass, None) {
                                    Ok(_) => {
                                        this.info_status = "Salvo.".into();
                                        this.refresh_all(window, cx);
                                    }
                                    Err(e) => this.info_status = e,
                                }
                                cx.notify();
                            })),
                    )
                    .child(div().min_w_0().text_size(px(12.0)).text_color(pal.mudo).child(self.info_status.clone())),
                );
            page = page.child(sig_card);

            let rbx_open = self.roblox_open;
            let entity_rbx = cx.entity().clone();
            let mut rbx_card = card_box(pal).child(
                div()
                    .id("jogos-rbx-toggle")
                    .flex()
                    .items_center()
                    .justify_between()
                    .cursor(CursorStyle::PointingHand)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.roblox_open = !this.roblox_open;
                        cx.notify();
                    }))
                    .child(
                        div()
                            .text_size(px(14.0))
                            .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                            .text_color(pal.texto)
                            .child("Roblox (opcional)"),
                    )
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(pal.mudo)
                            .child(if rbx_open { "▾" } else { "▸" }),
                    ),
            );
            if rbx_open {
                rbx_card = rbx_card
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(pal.mudo)
                            .child("Só para quem joga Roblox. Ids: o número que aparece no link do jogo (roblox.com/games/NÚMERO/nome)."),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(10.0))
                            .child(toggle_switch("jogos-rbx-sw", detectar_jogo, false, pal, move |next, _, cx| {
                                let model = cx.global::<GlobalAppModel>().0.clone();
                                model.update(cx, |m, cx| {
                                    let _ = m.save_config_patch(vec![("detectar_jogo".into(), json!(next))], cx);
                                    cx.notify();
                                });
                                entity_rbx.update(cx, |_, cx| cx.notify());
                            }))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .text_size(px(13.0))
                                    .text_color(pal.texto)
                                    .child("Trocar de jogo sozinho pelos logs do Roblox (experimental)"),
                            ),
                    )
                    .child(form_row(
                        "Ids (separados por vírgula)",
                        None,
                        div()
                            .w_full()
                            .max_w(px(360.0))
                            .child(styled_input(&self.ids_in, pal).disabled(is_geral))
                            .into_any_element(),
                        stack_form,
                        pal,
                    ))
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap(px(8.0))
                            .child(
                                btn("jogos-save-ids", "Salvar ids", BtnVariant::Subtle, BtnSize::Normal, is_geral, pal)
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        let model = cx.global::<GlobalAppModel>().0.clone();
                                        let ctx = model.read(cx).ctx.clone();
                                        let ids = this.ids_in.read(cx).value().to_string();
                                        let ass = this.assinatura_in.read(cx).value().to_string();
                                        match update_game(&ctx, &this.selected_slug, &this.edit_nome, &ids, &ass, None) {
                                            Ok(_) => {
                                                this.info_status = "Salvo.".into();
                                                this.refresh_all(window, cx);
                                            }
                                            Err(e) => this.info_status = e,
                                        }
                                        cx.notify();
                                    })),
                            )
                            .child(
                                btn("jogos-detect", "Detectar pelos logs", BtnVariant::Subtle, BtnSize::Normal, false, pal)
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        let model = cx.global::<GlobalAppModel>().0.clone();
                                        let ctx = model.read(cx).ctx.clone();
                                        let res = detect_roblox_game(&ctx, None);
                                        this.info_status = res.message;
                                        if let Some(s) = res.slug {
                                            this.selected_slug = s;
                                            this.refresh_all(window, cx);
                                        }
                                        cx.notify();
                                    })),
                            )
                            .child(
                                btn("jogos-clues", "Coletar pistas dos logs", BtnVariant::Subtle, BtnSize::Normal, false, pal)
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.clues_text = roblox_clues(None);
                                        cx.notify();
                                    })),
                            ),
                    );
                if !self.clues_text.is_empty() {
                    rbx_card = rbx_card.child(
                        div()
                            .w_full()
                            .max_h(px(200.0))
                            .overflow_y_scrollbar()
                            .bg(pal.bg)
                            .border_1()
                            .border_color(pal.borda)
                            .p(px(10.0))
                            .font_family("Consolas")
                            .text_size(px(11.5))
                            .text_color(pal.suave)
                            .child(self.clues_text.clone()),
                    );
                }
            }
            page = page.child(rbx_card);
        }

        let mut stats_card = card_box(pal).child(section_heading(
            "Estatísticas por jogo",
            Some("Calculadas do Histórico (voltas por hora, tempo médio de volta)."),
            pal,
        ));
        if self.stats.is_empty() {
            stats_card = stats_card.child(
                div()
                    .text_size(px(13.0))
                    .text_color(pal.mudo)
                    .child("Ainda não há sessões no Histórico."),
            );
        } else {
            let mut st_tbl = div().w_full().flex().flex_col().child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .px(px(12.0))
                    .py(px(8.0))
                    .text_size(px(12.0))
                    .font_weight(gpui_kit::FontWeight::MEDIUM)
                    .text_color(pal.mudo)
                    .child(div().flex_1().min_w_0().child("Jogo"))
                    .child(
                        div()
                            .w(px(70.0))
                            .flex_shrink_0()
                            .text_right()
                            .child("Sessões"),
                    )
                    .child(
                        div()
                            .w(px(100.0))
                            .flex_shrink_0()
                            .text_right()
                            .child("Tempo ativo"),
                    )
                    .child(
                        div()
                            .w(px(70.0))
                            .flex_shrink_0()
                            .text_right()
                            .child("Voltas"),
                    )
                    .child(
                        div()
                            .w(px(75.0))
                            .flex_shrink_0()
                            .text_right()
                            .child("Voltas/h"),
                    )
                    .child(
                        div()
                            .w(px(85.0))
                            .flex_shrink_0()
                            .text_right()
                            .child("s por volta"),
                    ),
            );
            for row in &self.stats {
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
                        .gap(px(10.0))
                        .px(px(12.0))
                        .py(px(7.0))
                        .border_t_1()
                        .border_color(pal.linha)
                        .text_size(px(12.5))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_color(pal.texto)
                                .child(nome),
                        )
                        .child(
                            div()
                                .w(px(70.0))
                                .flex_shrink_0()
                                .text_right()
                                .text_color(pal.suave)
                                .child(sess.to_string()),
                        )
                        .child(
                            div()
                                .w(px(100.0))
                                .flex_shrink_0()
                                .text_right()
                                .text_color(pal.suave)
                                .child(fmt_dur_jogos(seg)),
                        )
                        .child(
                            div()
                                .w(px(70.0))
                                .flex_shrink_0()
                                .text_right()
                                .text_color(pal.suave)
                                .child(voltas.to_string()),
                        )
                        .child(
                            div()
                                .w(px(75.0))
                                .flex_shrink_0()
                                .text_right()
                                .text_color(pal.suave)
                                .child(if vh > 0.0 {
                                    format!("{vh:.1}")
                                } else {
                                    "—".into()
                                }),
                        )
                        .child(
                            div()
                                .w(px(85.0))
                                .flex_shrink_0()
                                .text_right()
                                .text_color(pal.suave)
                                .child(if spv > 0.0 {
                                    format!("{spv:.1}")
                                } else {
                                    "—".into()
                                }),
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
                .gap(px(10.0))
                .mt(px(4.0))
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
                    .text_size(px(12.0))
                    .text_color(pal.mudo)
                    .child(format!("Cliques por botão (jogo em uso): {summary}")),
            );
        }

        page = page.child(stats_card);

        if !self.msg.is_empty() {
            page = page.child(
                div()
                    .text_size(px(12.5))
                    .text_color(if self.msg_err {
                        pal.perigo_texto
                    } else {
                        pal.mudo
                    })
                    .child(self.msg.clone()),
            );
        }

        let _ = BTreeMap::<String, String>::new();
        page.w_full().min_w_0().px(page_pad_x(vp_w))
    }
}
