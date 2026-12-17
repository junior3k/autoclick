//! Record & Playback page (`GravarPage`) with scripts list, overflow menu, and `ScriptEditorModal`.

use crate::dialogs::pick_import_script_sync;
use crate::state::{GlobalAppModel, LoopMode};
use crate::theme::AppPalette;
use crate::ui::modals::script_editor::ScriptEditorModal;
use crate::ui::widgets::{
    BtnSize, BtnVariant, btn, btn_with_icon, deferred_dropdown, icon_only_btn, left_accent_stripe,
    page_pad_x, segmented_buttons, styled_input,
};
use autoclick_application::playback_service::{PlaybackStartArgs, start_playback};
use autoclick_application::recording_service::{
    RecordStartArgs, create_game_script, delete_game_script, duplicate_game_script,
    generate_rules_from_script, import_game_script, list_game_scripts, rename_game_script,
    start_recording,
};
use autoclick_storage::scripts_store::ScriptInfo;
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    App, AppContext as _, Context, CursorStyle, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, StatefulInteractiveElement as _, Styled as _, Subscription, Window,
    div, px,
};

fn fmt_tempo(seg: i64) -> String {
    if seg < 60 {
        return format!("{seg} s");
    }
    let m = seg / 60;
    let s = seg % 60;
    if s > 0 {
        format!("{m} min {s} s")
    } else {
        format!("{m} min")
    }
}

fn resumo_script(s: &ScriptInfo) -> String {
    if s.eventos == 0 {
        "ainda sem gravação".into()
    } else {
        let unit = if s.eventos == 1 { "evento" } else { "eventos" };
        format!("{} {unit} · {}", s.eventos, fmt_tempo(s.segundos))
    }
}

pub struct GravarPage {
    scripts: Vec<ScriptInfo>,
    menu_open_for: Option<String>,
    last_game_seq: u64,
    last_finished_seq: u64,
    repeat_input: Entity<InputState>,
    editor: Entity<ScriptEditorModal>,
    _sub: Subscription,
}

impl GravarPage {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let model = cx.global::<GlobalAppModel>().0.clone();
        cx.observe(&model, |_, _, cx| cx.notify()).detach();
        let initial_rep = model.read(cx).repeat_count.to_string();
        let repeat_input = cx.new(|cx| InputState::new(window, cx).default_value(initial_rep));
        let model_rep = model.clone();
        let sub = cx.subscribe_in(
            &repeat_input,
            window,
            move |_this, state, ev: &InputEvent, _, cx| {
                if matches!(
                    ev,
                    InputEvent::Change | InputEvent::Blur | InputEvent::PressEnter { .. }
                ) && let Ok(n) = state.read(cx).value().trim().parse::<i64>()
                {
                    model_rep.update(cx, |m, _| {
                        m.repeat_count = n.clamp(1, 9999);
                    });
                }
            },
        );
        let editor = cx.new(|cx| ScriptEditorModal::new(window, cx));
        let mut page = Self {
            scripts: Vec::new(),
            menu_open_for: None,
            last_game_seq: u64::MAX,
            last_finished_seq: u64::MAX,
            repeat_input,
            editor,
            _sub: sub,
        };
        page.refresh_scripts(cx);
        page
    }

    pub fn refresh_scripts(&mut self, cx: &mut App) {
        let model = cx.global::<GlobalAppModel>().0.clone();
        let ctx = model.read(cx).ctx.clone();
        let list = list_game_scripts(&ctx);
        model.update(cx, |m, _| {
            let valid = m
                .selected_script
                .as_ref()
                .is_some_and(|sel| list.iter().any(|s| &s.nome == sel));
            if !valid {
                m.selected_script = list.first().map(|s| s.nome.clone());
            }
        });
        self.scripts = list;
    }

    fn create_script_prompt(&mut self, cx: &mut Context<Self>) {
        let model = cx.global::<GlobalAppModel>().0.clone();
        let entity = cx.entity().clone();
        model.update(cx, |m, cx| {
            m.ask_prompt(
                "Novo script",
                "Dê um nome ao script. Ele vira um arquivo na pasta de gravações.",
                "",
                "ex.: farm_principal",
                "Criar",
                move |val, cx| {
                    let Some(nome) = val else {
                        return;
                    };
                    let model = cx.global::<GlobalAppModel>().0.clone();
                    let ctx = model.read(cx).ctx.clone();
                    match create_game_script(&ctx, &nome) {
                        Ok(created) => {
                            model.update(cx, |m, cx| {
                                m.selected_script = Some(created.clone());
                                m.add_log(&format!("Script \"{created}\" criado."));
                                cx.notify();
                            });
                            entity.update(cx, |this, cx| {
                                this.refresh_scripts(cx);
                                cx.notify();
                            });
                        }
                        Err(e) => {
                            model.update(cx, |m, cx| {
                                m.add_log(&e);
                                cx.notify();
                            });
                        }
                    }
                },
            );
            cx.notify();
        });
    }

    fn import_script(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |this_weak, cx| {
            let picked = cx
                .background_executor()
                .spawn(async move { pick_import_script_sync() })
                .await;
            let Some(path) = picked else {
                return;
            };
            let _ = this_weak.update(cx, |this, cx| {
                let model = cx.global::<GlobalAppModel>().0.clone();
                let ctx = model.read(cx).ctx.clone();
                match import_game_script(&ctx, &path) {
                    Ok(name) => {
                        model.update(cx, |m, cx| {
                            m.selected_script = Some(name.clone());
                            m.add_log(&format!("✔ Importado: {name}."));
                            cx.notify();
                        });
                        this.refresh_scripts(cx);
                        cx.notify();
                    }
                    Err(e) => {
                        model.update(cx, |m, cx| {
                            m.add_log(&e);
                            cx.notify();
                        });
                    }
                }
            });
        })
        .detach();
    }

    fn start_or_stop_recording(&mut self, cx: &mut Context<Self>) {
        let model = cx.global::<GlobalAppModel>().0.clone();
        let (running, mode, selected) = {
            let m = model.read(cx);
            (
                m.run_status.running,
                m.run_status.mode.clone(),
                m.selected_script.clone(),
            )
        };
        if running && mode.as_deref() == Some("gravar") {
            model.read(cx).ctx.run.request_stop();
            return;
        }
        let Some(target) = selected else {
            self.create_script_prompt(cx);
            return;
        };
        let existing = self.scripts.iter().find(|s| s.nome == target).cloned();
        let do_record = |cx: &mut App, target: String| {
            let model = cx.global::<GlobalAppModel>().0.clone();
            let (ctx, atraso, janela, teclado, roda) = {
                let m = model.read(cx);
                let j = m.cfg_str("janela", "");
                (
                    m.ctx.clone(),
                    m.cfg_f64("atraso", 3.0),
                    (!j.is_empty()).then_some(j),
                    m.cfg_bool("teclado", true),
                    m.cfg_bool("gravar_roda", true),
                )
            };
            if let Err(e) = start_recording(
                &ctx,
                RecordStartArgs {
                    script: Some(target),
                    duracao: None,
                    atraso: Some(atraso),
                    janela,
                    teclado: Some(teclado),
                    roda: Some(roda),
                },
            ) {
                model.update(cx, |m, cx| {
                    m.add_log(&e);
                    cx.notify();
                });
            }
        };

        if let Some(info) = existing
            && info.eventos > 0
        {
            let resumo = resumo_script(&info);
            let t_clone = target.clone();
            model.update(cx, |m, cx| {
                m.ask_confirm(
                    format!("Substituir a gravação de “{target}”?"),
                    format!("Já existe uma gravação com {resumo}. Uma cópia de segurança é guardada antes de substituir."),
                    "Substituir",
                    true,
                    move |ok, cx| {
                        if ok {
                            do_record(cx, t_clone);
                        }
                    },
                );
                cx.notify();
            });
        } else {
            do_record(cx, target);
        }
    }

    fn start_playback(&mut self, cx: &mut Context<Self>) {
        let model = cx.global::<GlobalAppModel>().0.clone();
        let (
            ctx,
            selected,
            loop_mode,
            repeat_count,
            vel,
            atraso,
            pausa_loop,
            janela,
            checar,
            teclas,
            auto_det,
        ) = {
            let m = model.read(cx);
            let j = m.cfg_str("janela", "");
            (
                m.ctx.clone(),
                m.selected_script.clone(),
                m.loop_mode,
                m.repeat_count,
                m.cfg_f64("velocidade", 1.0),
                m.cfg_f64("atraso", 3.0),
                m.cfg_f64("pausa_loop", 1.0),
                (!j.is_empty()).then_some(j),
                m.cfg_bool("checar_janela", true),
                m.cfg_bool("teclado", true),
                m.cfg_bool("detectar_jogo", true),
            )
        };
        let Some(script) = selected else {
            return;
        };
        let loop_count = match loop_mode {
            LoopMode::Uma => 1,
            LoopMode::N => repeat_count.max(1),
            LoopMode::Loop => 0,
        };
        if let Err(e) = start_playback(
            &ctx,
            PlaybackStartArgs {
                script: Some(script),
                velocidade: Some(vel),
                atraso: Some(atraso),
                loop_count: Some(loop_count),
                pausa_loop: Some(pausa_loop),
                janela,
                checar_janela: Some(checar),
                teclas: Some(teclas),
                auto_detect: Some(auto_det),
            },
        ) {
            model.update(cx, |m, cx| {
                m.add_log(&e);
                cx.notify();
            });
        }
    }
}

impl Render for GravarPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let vp_w = window.viewport_size().width;
        let model = cx.global::<GlobalAppModel>().0.clone();
        let (
            pal,
            parado,
            gravando,
            selected,
            loop_mode,
            repeat_count,
            atraso,
            stop_key,
            pause_key,
            game_seq,
            fin_seq,
        ) = {
            let m = model.read(cx);
            (
                AppPalette::for_tema(m.tema()),
                !m.run_status.running,
                m.run_status.running && m.run_status.mode.as_deref() == Some("gravar"),
                m.selected_script.clone(),
                m.loop_mode,
                m.repeat_count,
                m.cfg_i64("atraso", 3),
                m.stop_key_label(),
                m.pause_key_label(),
                m.game_changed_seq,
                m.last_finished_seq,
            )
        };

        if game_seq != self.last_game_seq || fin_seq != self.last_finished_seq {
            self.last_game_seq = game_seq;
            self.last_finished_seq = fin_seq;
            self.refresh_scripts(cx);
        }

        let current_script = selected
            .as_ref()
            .and_then(|sel| self.scripts.iter().find(|s| &s.nome == sel))
            .cloned();
        let gravado = current_script.as_ref().is_some_and(|s| s.eventos > 0);

        let rec_help = if gravando {
            format!("Faça o que quer gravar e aperte {stop_key} para terminar.")
        } else if selected.is_some() {
            if gravado {
                format!(
                    "Substitui a gravação atual; guardamos uma cópia antes. {stop_key} termina."
                )
            } else {
                format!("Contagem de {atraso} segundos, depois {stop_key} termina.")
            }
        } else {
            "Vamos pedir um nome e começar a gravar.".into()
        };

        let rec_card = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(18.0))
            .bg(pal.cartao)
            .border_1()
            .border_color(pal.borda)
            .px(px(18.0))
            .py(px(16.0))
            .child(
                div().w(px(150.0)).flex_shrink_0().child(
                    btn_with_icon(
                        "gravar-rec-btn",
                        if gravando {
                            "icons/stop.svg"
                        } else {
                            "icons/record.svg"
                        },
                        if gravando { "Gravando…" } else { "Gravar" },
                        BtnVariant::Record,
                        BtnSize::Large,
                        !(parado || gravando),
                        pal,
                    )
                    .w_full()
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.start_or_stop_recording(cx);
                    })),
                ),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(3.0))
                    .child(
                        div()
                            .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                            .text_color(pal.texto)
                            .child(match &selected {
                                Some(s) => format!("Gravar em “{s}”"),
                                None => "Gravar um script novo".into(),
                            }),
                    )
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(pal.mudo)
                            .child(rec_help),
                    ),
            );

        let quanto_texto = match loop_mode {
            LoopMode::Loop => "sem parar, até você apertar".to_string(),
            LoopMode::N => format!(
                "{repeat_count} {}",
                if repeat_count == 1 { "vez" } else { "vezes" }
            ),
            LoopMode::Uma => "uma vez".to_string(),
        };

        let model_seg = model.clone();
        let loop_seg = segmented_buttons(
            "gravar-loop-seg",
            &[
                (LoopMode::Uma, "1 vez"),
                (LoopMode::N, "N vezes"),
                (LoopMode::Loop, "Loop"),
            ],
            &loop_mode,
            !parado,
            pal,
            move |mode, _, cx| {
                model_seg.update(cx, |m, cx| {
                    m.loop_mode = mode;
                    cx.notify();
                });
            },
        );

        let mut loop_controls = div()
            .flex()
            .flex_wrap()
            .flex_shrink_0()
            .items_center()
            .child(loop_seg);
        if loop_mode == LoopMode::N {
            loop_controls = loop_controls.child(
                div()
                    .w(px(64.0))
                    .border_t_1()
                    .border_r_1()
                    .border_b_1()
                    .border_color(pal.borda)
                    .child(styled_input(&self.repeat_input, pal).bordered(false)),
            );
        }

        let play_card = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(18.0))
            .bg(pal.cartao)
            .border_1()
            .border_color(pal.borda)
            .px(px(18.0))
            .py(px(16.0))
            .child(
                div().w(px(150.0)).flex_shrink_0().child(
                    btn_with_icon(
                        "gravar-play-btn",
                        "icons/play.svg",
                        "Reproduzir",
                        BtnVariant::Primary,
                        BtnSize::Large,
                        !(parado && gravado),
                        pal,
                    )
                    .w_full()
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.start_playback(cx);
                    })),
                ),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(3.0))
                    .child(
                        div()
                            .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                            .text_color(pal.texto)
                            .child(match &selected {
                                Some(s) => format!("Reproduzir “{s}”"),
                                None => "Reproduzir".into(),
                            }),
                    )
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(pal.mudo)
                            .child(if gravado {
                                format!(
                                    "Toca {quanto_texto}. {stop_key} para tudo, {pause_key} pausa."
                                )
                            } else {
                                "Grave este script primeiro.".into()
                            }),
                    ),
            )
            .child(loop_controls);

        let mut list_box = div().flex().flex_col().gap(px(10.0));
        if self.scripts.is_empty() {
            list_box = list_box.child(
                div()
                    .bg(pal.cartao)
                    .border_1()
                    .border_dashed()
                    .border_color(pal.borda)
                    .px(px(14.0))
                    .py(px(18.0))
                    .text_size(px(13.0))
                    .text_color(pal.mudo)
                    .child("Nenhum script ainda. Grave o primeiro ou importe um arquivo."),
            );
        } else {
            for (idx, s) in self.scripts.iter().enumerate() {
                let nome = s.nome.clone();
                let escolhido = selected.as_deref() == Some(nome.as_str());
                let menu_open = self.menu_open_for.as_deref() == Some(nome.as_str());
                let nome_sel = nome.clone();
                let nome_edit = nome.clone();
                let nome_menu = nome.clone();
                let entity = cx.entity().clone();

                let mut row = div()
                    .id(("script-row", idx))
                    .relative()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(12.0))
                    .bg(pal.cartao)
                    .border_1()
                    .border_color(pal.borda)
                    .px(px(14.0))
                    .py(px(11.0))
                    .cursor(CursorStyle::PointingHand)
                    .hover(move |st| st.border_color(pal.suave))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.menu_open_for = None;
                        if parado {
                            let n = nome_sel.clone();
                            let model = cx.global::<GlobalAppModel>().0.clone();
                            model.update(cx, |m, cx| {
                                m.selected_script = Some(n);
                                cx.notify();
                            });
                        }
                    }))
                    .when(escolhido, |d| d.child(left_accent_stripe(pal)))
                    .child(
                        div()
                            .size(px(14.0))
                            .flex_shrink_0()
                            .rounded_full()
                            .border_2()
                            .border_color(if escolhido { pal.acento } else { pal.mudo })
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(if escolhido {
                                div().size(px(6.0)).rounded_full().bg(pal.acento)
                            } else {
                                div()
                            }),
                    )
                    .child(
                        div()
                            .min_w_0()
                            .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                            .text_color(pal.texto)
                            .child(nome.clone()),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_size(px(12.0))
                            .text_color(pal.mudo)
                            .child(resumo_script(s)),
                    )
                    .child(
                        btn(
                            ("sc-edit", idx),
                            "Editar",
                            BtnVariant::Default,
                            BtnSize::Normal,
                            false,
                            pal,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.menu_open_for = None;
                            let ent = entity.clone();
                            this.editor.update(cx, |ed, cx| {
                                ed.open_script(&nome_edit, cx, move |cx| {
                                    ent.update(cx, |p, cx| {
                                        p.refresh_scripts(cx);
                                        cx.notify();
                                    });
                                });
                            });
                        })),
                    )
                    .child(
                        icon_only_btn(
                            ("sc-more", idx),
                            "icons/more.svg",
                            BtnVariant::Default,
                            BtnSize::Normal,
                            !parado,
                            pal,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.menu_open_for = if menu_open {
                                None
                            } else {
                                Some(nome_menu.clone())
                            };
                            cx.notify();
                        })),
                    );

                if menu_open {
                    let n_dup = nome.clone();
                    let n_ren = nome.clone();
                    let n_gen = nome.clone();
                    let n_del = nome.clone();
                    let menu = div()
                        .min_w(px(180.0))
                        .bg(pal.cartao)
                        .border_1()
                        .border_color(pal.borda)
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .id(("sc-dup", idx))
                                .px(px(12.0))
                                .py(px(8.0))
                                .text_size(px(12.5))
                                .text_color(pal.texto)
                                .cursor(CursorStyle::PointingHand)
                                .hover(|st| st.bg(pal.botao))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    cx.stop_propagation();
                                    this.menu_open_for = None;
                                    let model = cx.global::<GlobalAppModel>().0.clone();
                                    let ctx = model.read(cx).ctx.clone();
                                    match duplicate_game_script(&ctx, &n_dup) {
                                        Ok(copy) => {
                                            if let Some(c) = copy {
                                                model.update(cx, |m, _| m.selected_script = Some(c));
                                            }
                                            this.refresh_scripts(cx);
                                        }
                                        Err(e) => model.update(cx, |m, _| m.add_log(&e)),
                                    }
                                    cx.notify();
                                }))
                                .child("Duplicar"),
                        )
                        .child(
                            div()
                                .id(("sc-ren", idx))
                                .px(px(12.0))
                                .py(px(8.0))
                                .text_size(px(12.5))
                                .text_color(pal.texto)
                                .cursor(CursorStyle::PointingHand)
                                .hover(|st| st.bg(pal.botao))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    cx.stop_propagation();
                                    this.menu_open_for = None;
                                    let model = cx.global::<GlobalAppModel>().0.clone();
                                    let page_ent = cx.entity().clone();
                                    let old_name = n_ren.clone();
                                    model.update(cx, |m, cx| {
                                        let o2 = old_name.clone();
                                        m.ask_prompt(
                                            "Renomear script",
                                            "O nome novo vale também nas rotinas que usam este script.",
                                            old_name,
                                            "",
                                            "Renomear",
                                            move |novo, cx| {
                                                let Some(novo) = novo else {
                                                    return;
                                                };
                                                if novo == o2 {
                                                    return;
                                                }
                                                let model = cx.global::<GlobalAppModel>().0.clone();
                                                let ctx = model.read(cx).ctx.clone();
                                                match rename_game_script(&ctx, &o2, &novo) {
                                                    Ok(renamed) => {
                                                        model.update(cx, |m, _| {
                                                            if m.selected_script.as_deref() == Some(&o2) {
                                                                m.selected_script = Some(renamed);
                                                            }
                                                        });
                                                        page_ent.update(cx, |p, cx| {
                                                            p.refresh_scripts(cx);
                                                            cx.notify();
                                                        });
                                                    }
                                                    Err(e) => model.update(cx, |m, cx| {
                                                        m.add_log(&e);
                                                        cx.notify();
                                                    }),
                                                }
                                            },
                                        );
                                        cx.notify();
                                    });
                                }))
                                .child("Renomear"),
                        )
                        .child(
                            div()
                                .id(("sc-gen", idx))
                                .px(px(12.0))
                                .py(px(8.0))
                                .text_size(px(12.5))
                                .text_color(pal.texto)
                                .cursor(CursorStyle::PointingHand)
                                .hover(|st| st.bg(pal.botao))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    cx.stop_propagation();
                                    this.menu_open_for = None;
                                    let model = cx.global::<GlobalAppModel>().0.clone();
                                    let ctx = model.read(cx).ctx.clone();
                                    match generate_rules_from_script(&ctx, &n_gen, false) {
                                        Ok(msgs) => {
                                            let txt = if msgs.is_empty() {
                                                format!("Regras geradas a partir de \"{n_gen}\".")
                                            } else {
                                                msgs.join(" ")
                                            };
                                            model.update(cx, |m, _| m.add_log(&txt));
                                        }
                                        Err(e) => model.update(cx, |m, _| m.add_log(&e)),
                                    }
                                    cx.notify();
                                }))
                                .child("Gerar regras"),
                        )
                        .child(
                            div()
                                .id(("sc-del", idx))
                                .px(px(12.0))
                                .py(px(8.0))
                                .text_size(px(12.5))
                                .text_color(pal.perigo_texto)
                                .cursor(CursorStyle::PointingHand)
                                .hover(move |st| st.bg(pal.botao))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    cx.stop_propagation();
                                    this.menu_open_for = None;
                                    let model = cx.global::<GlobalAppModel>().0.clone();
                                    let page_ent = cx.entity().clone();
                                    let target = n_del.clone();
                                    model.update(cx, |m, cx| {
                                        let t2 = target.clone();
                                        m.ask_confirm(
                                            format!("Apagar “{target}”?"),
                                            "Uma cópia de segurança (.bak) fica na pasta, caso você mude de ideia.",
                                            "Apagar",
                                            true,
                                            move |ok, cx| {
                                                if !ok {
                                                    return;
                                                }
                                                let model = cx.global::<GlobalAppModel>().0.clone();
                                                let ctx = model.read(cx).ctx.clone();
                                                if let Err(e) = delete_game_script(&ctx, &t2) {
                                                    model.update(cx, |m, cx| {
                                                        m.add_log(&e);
                                                        cx.notify();
                                                    });
                                                } else {
                                                    page_ent.update(cx, |p, cx| {
                                                        p.refresh_scripts(cx);
                                                        cx.notify();
                                                    });
                                                }
                                            },
                                        );
                                        cx.notify();
                                    });
                                }))
                                .child("Apagar"),
                        );
                    row = row.child(
                        div()
                            .absolute()
                            .top_full()
                            .right(px(14.0))
                            .child(deferred_dropdown(true, menu.into_any_element())),
                    );
                }

                list_box = list_box.child(row);
            }
        }

        let dashed_action = |id: &'static str, label: &'static str| {
            let mut el = div()
                .id(id)
                .flex_1()
                .min_w(px(180.0))
                .bg(pal.cartao)
                .border_1()
                .border_dashed()
                .border_color(pal.borda)
                .px(px(14.0))
                .py(px(11.0))
                .text_size(px(13.0))
                .text_color(pal.mudo)
                .child(label);
            if parado {
                el = el
                    .cursor(CursorStyle::PointingHand)
                    .hover(move |st| st.border_color(pal.acento).text_color(pal.texto));
            }
            el
        };

        let bottom_actions = div()
            .flex()
            .flex_wrap()
            .gap(px(10.0))
            .mt(px(4.0))
            .child(
                dashed_action("gravar-create", "+ Criar script").on_click(cx.listener(
                    |this, _, _, cx| {
                        if !cx.global::<GlobalAppModel>().0.read(cx).run_status.running {
                            this.create_script_prompt(cx);
                        }
                    },
                )),
            )
            .child(
                dashed_action("gravar-import", "Importar gravação…").on_click(cx.listener(
                    |this, _, _, cx| {
                        if !cx.global::<GlobalAppModel>().0.read(cx).run_status.running {
                            this.import_script(cx);
                        }
                    },
                )),
            );

        div()
            .w_full()
            .min_w_0()
            .on_mouse_down(
                gpui_kit::MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    if this.menu_open_for.is_some() {
                        this.menu_open_for = None;
                        cx.notify();
                    }
                }),
            )
            .child(
                div()
                    .w_full()
                    .min_w_0()
                    .px(page_pad_x(vp_w))
                    .py(px(28.0))
                    .flex()
                    .flex_col()
                    .gap(px(16.0))
                    .child(
                        div()
                            .text_size(px(22.0))
                            .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                            .text_color(pal.texto)
                            .child("Gravar"),
                    )
                    .child(rec_card)
                    .child(play_card)
                    .child(
                        div()
                            .mt(px(10.0))
                            .text_size(px(12.0))
                            .text_color(pal.mudo)
                            .child("Seus scripts"),
                    )
                    .child(list_box)
                    .child(bottom_actions),
            )
            .child(self.editor.clone())
    }
}
