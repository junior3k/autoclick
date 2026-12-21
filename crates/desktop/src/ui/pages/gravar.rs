//! Record & Playback page (`GravarPage`) with scripts list, overflow menu, and `ScriptEditorModal`.

use crate::state::{GlobalAppModel, LoopMode, TabId};
use crate::theme::AppPalette;
use crate::ui::modals::script_editor::ScriptEditorModal;
use crate::ui::widgets::{
    BtnSize, BtnVariant, btn, btn_with_icon, deferred_dropdown_with_shadow, icon_only_btn,
    left_accent_stripe, set_input_height, styled_input_disabled,
};
use autoclick_application::playback_service::{PlaybackStartArgs, start_playback};
use autoclick_application::recording_service::{
    RecordStartArgs, create_game_script, delete_game_script, duplicate_game_script,
    import_game_scripts, list_game_scripts, rename_game_script, start_recording,
};
use autoclick_domain::py::fmt_g;
use autoclick_storage::scripts_store::ScriptInfo;
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    App, AppContext as _, Context, CursorStyle, Entity, FontWeight, InteractiveElement as _,
    IntoElement, ParentElement as _, Render, StatefulInteractiveElement as _, Styled as _,
    Subscription, Window, div, px, relative,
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

/// Exact parity with v0.42.3 `util.js::nomeValido`:
/// length 1..=40, no Windows-forbidden characters `\ / : * ? " < > |`, not ending with `.` or space.
pub fn nome_valido(nome: &str) -> bool {
    let len = nome.chars().count();
    len > 0
        && len <= 40
        && !nome
            .chars()
            .any(|c| matches!(c, '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|'))
        && !nome.ends_with('.')
        && !nome.ends_with(' ')
}

fn launch_recording(cx: &mut App, target: String) {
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
            m.add_log(&format!("⚠ {e}"));
            cx.notify();
        });
    }
}

pub struct GravarPage {
    scripts: Vec<ScriptInfo>,
    menu_open_for: Option<String>,
    last_game_seq: u64,
    last_finished_seq: u64,
    last_tab_visit_seq: u64,
    last_dismiss_seq: u64,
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
            move |_this, state, ev: &InputEvent, window, cx| {
                if matches!(
                    ev,
                    InputEvent::Change | InputEvent::Blur | InputEvent::PressEnter { .. }
                ) {
                    let raw = state.read(cx).value().to_string();
                    let parsed = raw.trim().parse::<i64>().unwrap_or(1).clamp(1, 9999);
                    let normalized = parsed.to_string();
                    if matches!(ev, InputEvent::Blur | InputEvent::PressEnter { .. })
                        && raw != normalized
                    {
                        state.update(cx, |s, cx| s.set_value(normalized, window, cx));
                    }
                    model_rep.update(cx, |m, cx| {
                        m.repeat_count = parsed;
                        m.sync_selection();
                        cx.notify();
                    });
                }
            },
        );
        let editor = cx.new(|cx| ScriptEditorModal::new(window, cx));
        let (tab_seq, dismiss_seq) = {
            let m = model.read(cx);
            (m.tab_visit_seq, m.dismiss_menus_seq)
        };
        let mut page = Self {
            scripts: Vec::new(),
            menu_open_for: None,
            last_game_seq: u64::MAX,
            last_finished_seq: u64::MAX,
            last_tab_visit_seq: tab_seq,
            last_dismiss_seq: dismiss_seq,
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
            m.sync_selection();
        });
        self.scripts = list;
    }

    fn prompt_create_script_with_body(
        entity: Entity<Self>,
        body: String,
        record_after: bool,
        cx: &mut App,
    ) {
        let model = cx.global::<GlobalAppModel>().0.clone();
        model.update(cx, |m, cx| {
            m.ask_prompt(
                "Novo script",
                body,
                "",
                "",
                "Salvar",
                move |val, cx| {
                    let Some(nome) = val else {
                        return;
                    };
                    if !nome_valido(&nome) {
                        Self::prompt_create_script_with_body(
                            entity,
                            "Nome inválido: não use \\ / : * ? \" < > | nem termine com ponto ou espaço.".into(),
                            record_after,
                            cx,
                        );
                        return;
                    }
                    let duplicate = entity
                        .read(cx)
                        .scripts
                        .iter()
                        .any(|s| s.nome == nome);
                    if duplicate {
                        Self::prompt_create_script_with_body(
                            entity,
                            "Já existe um script com esse nome. Escolha outro.".into(),
                            record_after,
                            cx,
                        );
                        return;
                    }
                    let model = cx.global::<GlobalAppModel>().0.clone();
                    let ctx = model.read(cx).ctx.clone();
                    match create_game_script(&ctx, &nome) {
                        Ok(created) => {
                            model.update(cx, |m, cx| {
                                m.selected_script = Some(created.clone());
                                m.sync_selection();
                                cx.notify();
                            });
                            entity.update(cx, |this, cx| {
                                this.refresh_scripts(cx);
                                cx.notify();
                            });
                            if record_after {
                                launch_recording(cx, created);
                            }
                        }
                        Err(e) => {
                            model.update(cx, |m, cx| {
                                m.add_log(&format!("⚠ {e}"));
                                cx.notify();
                            });
                        }
                    }
                },
            );
            cx.notify();
        });
    }

    fn create_script_prompt(&mut self, record_after: bool, cx: &mut Context<Self>) {
        Self::prompt_create_script_with_body(
            cx.entity().clone(),
            "Dê um nome ao script. Ele vira um arquivo na pasta de gravações.".into(),
            record_after,
            cx,
        );
    }

    fn prompt_rename_script_with_body(
        entity: Entity<Self>,
        old_name: String,
        body: String,
        cx: &mut App,
    ) {
        let model = cx.global::<GlobalAppModel>().0.clone();
        model.update(cx, |m, cx| {
            let old_for_cb = old_name.clone();
            m.ask_prompt(
                "Renomear script",
                body,
                old_name,
                "",
                "Salvar",
                move |novo, cx| {
                    let Some(novo) = novo else {
                        return;
                    };
                    if novo == old_for_cb {
                        return;
                    }
                    if !nome_valido(&novo) {
                        Self::prompt_rename_script_with_body(
                            entity,
                            old_for_cb,
                            "Nome inválido: não use \\ / : * ? \" < > | nem termine com ponto ou espaço.".into(),
                            cx,
                        );
                        return;
                    }
                    let duplicate = entity
                        .read(cx)
                        .scripts
                        .iter()
                        .any(|s| s.nome == novo);
                    if duplicate {
                        Self::prompt_rename_script_with_body(
                            entity,
                            old_for_cb,
                            "Já existe um script com esse nome.".into(),
                            cx,
                        );
                        return;
                    }
                    let model = cx.global::<GlobalAppModel>().0.clone();
                    let ctx = model.read(cx).ctx.clone();
                    match rename_game_script(&ctx, &old_for_cb, &novo) {
                        Ok(renamed) => {
                            model.update(cx, |m, _| {
                                if m.selected_script.as_deref() == Some(&old_for_cb) {
                                    m.selected_script = Some(renamed);
                                    m.sync_selection();
                                }
                            });
                            entity.update(cx, |p, cx| {
                                p.refresh_scripts(cx);
                                cx.notify();
                            });
                        }
                        Err(e) => model.update(cx, |m, cx| {
                            m.add_log(&format!("⚠ {e}"));
                            cx.notify();
                        }),
                    }
                },
            );
            cx.notify();
        });
    }

    fn import_scripts(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |this_weak, cx| {
            let picked = cx
                .background_executor()
                .spawn(async move {
                    rfd::FileDialog::new()
                        .add_filter("Gravação (.json)", &["json"])
                        .pick_files()
                })
                .await;
            let Some(paths) = picked else {
                return;
            };
            if paths.is_empty() {
                return;
            }
            let _ = this_weak.update(cx, |this, cx| {
                let model = cx.global::<GlobalAppModel>().0.clone();
                let ctx = model.read(cx).ctx.clone();
                let (trazidos, recusados) = import_game_scripts(&ctx, &paths);
                model.update(cx, |m, cx| {
                    if !trazidos.is_empty() {
                        m.add_log(&format!("✔ Importado: {}.", trazidos.join(", ")));
                        if let Some(first) = trazidos.first() {
                            m.selected_script = Some(first.clone());
                            m.sync_selection();
                        }
                    }
                    if !recusados.is_empty() {
                        m.add_log(&format!(
                            "⚠ Não parecem gravações (sem eventos) e foram ignorados: {}",
                            recusados.join(", ")
                        ));
                    }
                    cx.notify();
                });
                this.refresh_scripts(cx);
                cx.notify();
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
            self.create_script_prompt(true, cx);
            return;
        };
        let existing = self.scripts.iter().find(|s| s.nome == target).cloned();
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
                            launch_recording(cx, t_clone);
                        }
                    },
                );
                cx.notify();
            });
        } else {
            launch_recording(cx, target);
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
                auto_detect: Some(false),
            },
        ) {
            model.update(cx, |m, cx| {
                m.add_log(&format!("⚠ {e}"));
                cx.notify();
            });
        }
    }
}

impl Render for GravarPage {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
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
            tab_seq,
            active_tab,
            dismiss_seq,
        ) = {
            let m = model.read(cx);
            (
                AppPalette::for_tema(m.tema()),
                !m.run_status.running,
                m.run_status.running && m.run_status.mode.as_deref() == Some("gravar"),
                m.selected_script.clone(),
                m.loop_mode,
                m.repeat_count,
                m.cfg_f64("atraso", 3.0),
                m.stop_key_label(),
                m.pause_key_label(),
                m.game_changed_seq,
                m.last_finished_seq,
                m.tab_visit_seq,
                m.active_tab,
                m.dismiss_menus_seq,
            )
        };

        if dismiss_seq != self.last_dismiss_seq {
            self.last_dismiss_seq = dismiss_seq;
            self.menu_open_for = None;
        }

        let tab_revisited = tab_seq != self.last_tab_visit_seq && active_tab == TabId::Gravar;
        if game_seq != self.last_game_seq || fin_seq != self.last_finished_seq || tab_revisited {
            self.last_game_seq = game_seq;
            self.last_finished_seq = fin_seq;
            if tab_revisited {
                self.last_tab_visit_seq = tab_seq;
                self.menu_open_for = None;
            }
            self.refresh_scripts(cx);
        }

        let current_script = selected
            .as_ref()
            .and_then(|sel| self.scripts.iter().find(|s| &s.nome == sel))
            .cloned();
        let gravado = current_script.as_ref().is_some_and(|s| s.eventos > 0);
        let atraso_txt = fmt_g(atraso);

        let rec_help = if gravando {
            format!("Faça o que quer gravar e aperte {stop_key} para terminar.")
        } else if selected.is_some() {
            if gravado {
                format!(
                    "Substitui a gravação atual; guardamos uma cópia antes. {stop_key} termina."
                )
            } else {
                format!("Contagem de {atraso_txt} segundos, depois {stop_key} termina.")
            }
        } else {
            "Vamos pedir um nome e começar a gravar.".into()
        };

        let rec_card = div()
            .flex()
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
                    .pr(px(18.0))
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .line_height(relative(1.45))
                    .child(
                        div()
                            .font_weight(FontWeight::BOLD)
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

        let seg_options = [
            (LoopMode::Uma, "1 vez"),
            (LoopMode::N, "N vezes"),
            (LoopMode::Loop, "Loop"),
        ];
        let mut loop_controls = div()
            .flex()
            .flex_shrink_0()
            .items_center()
            .border_1()
            .border_color(pal.borda)
            .bg(pal.campo);

        let seg_len = seg_options.len();
        for (idx, (val, label)) in seg_options.into_iter().enumerate() {
            let active = val == loop_mode;
            let model_seg = model.clone();
            let (bg, fg) = if active {
                (pal.acento, pal.sobre_acento)
            } else {
                (pal.campo, pal.suave)
            };
            let mut item = div()
                .id(("gravar-loop-seg", idx))
                .flex()
                .items_center()
                .px(px(14.0))
                .py(px(8.0))
                .text_size(px(12.0))
                .whitespace_nowrap()
                .bg(bg)
                .text_color(fg)
                .child(label);
            if idx + 1 < seg_len {
                item = item.border_r_1().border_color(pal.borda);
            }
            if active {
                item = item.font_weight(FontWeight::SEMIBOLD);
            }
            if parado {
                item = item
                    .cursor(CursorStyle::PointingHand)
                    .on_click(move |_, _, cx| {
                        model_seg.update(cx, |m, cx| {
                            m.loop_mode = val;
                            m.sync_selection();
                            cx.notify();
                        });
                    });
            } else {
                item = item.opacity(0.45).cursor(CursorStyle::Arrow);
            }
            loop_controls = loop_controls.child(item);
        }

        if loop_mode == LoopMode::N {
            let rep_inp = set_input_height(
                styled_input_disabled(&self.repeat_input, !parado, pal)
                    .bordered(false)
                    .px(px(8.0))
                    .py(px(6.0)),
                px(31.0),
            );
            loop_controls = loop_controls.child(
                div()
                    .w(px(64.0))
                    .border_l_1()
                    .border_color(pal.borda)
                    .child(rep_inp),
            );
        }

        let play_card = div()
            .flex()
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
                    .pr(px(18.0))
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .line_height(relative(1.45))
                    .child(
                        div()
                            .font_weight(FontWeight::BOLD)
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

                let more_wrap = icon_only_btn(
                    ("sc-more", idx),
                    "icons/more.svg",
                    BtnVariant::Default,
                    BtnSize::Normal,
                    !parado,
                    pal,
                )
                .on_mouse_down(gpui_kit::MouseButton::Left, |_, _, cx| {
                    cx.stop_propagation();
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.menu_open_for = if menu_open {
                        None
                    } else {
                        Some(nome_menu.clone())
                    };
                    cx.notify();
                }));

                let mut menu_overlay = None;
                if menu_open {
                    let n_dup = nome.clone();
                    let n_ren = nome.clone();
                    let n_del = nome.clone();
                    let menu = div()
                        .min_w(px(210.0))
                        .p(px(4.0))
                        .bg(pal.cartao)
                        .border_1()
                        .border_color(pal.borda)
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .id(("sc-dup", idx))
                                .px(px(12.0))
                                .py(px(9.0))
                                .text_size(px(13.0))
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
                                                model.update(cx, |m, _| {
                                                    m.selected_script = Some(c);
                                                    m.sync_selection();
                                                });
                                            }
                                            this.refresh_scripts(cx);
                                        }
                                        Err(e) => model.update(cx, |m, _| {
                                            m.add_log(&format!("⚠ {e}"));
                                        }),
                                    }
                                    cx.notify();
                                }))
                                .child("Duplicar"),
                        )
                        .child(
                            div()
                                .id(("sc-ren", idx))
                                .px(px(12.0))
                                .py(px(9.0))
                                .text_size(px(13.0))
                                .text_color(pal.texto)
                                .cursor(CursorStyle::PointingHand)
                                .hover(|st| st.bg(pal.botao))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    cx.stop_propagation();
                                    this.menu_open_for = None;
                                    Self::prompt_rename_script_with_body(
                                        cx.entity().clone(),
                                        n_ren.clone(),
                                        "O nome novo vale também nas rotinas que usam este script.".into(),
                                        cx,
                                    );
                                }))
                                .child("Renomear"),
                        )
                        .child(
                            div()
                                .id(("sc-del", idx))
                                .px(px(12.0))
                                .py(px(9.0))
                                .text_size(px(13.0))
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
                                                        m.add_log(&format!("⚠ {e}"));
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
                    menu_overlay = Some(div().absolute().top_full().right_0().mt(px(4.0)).child(
                        deferred_dropdown_with_shadow(
                            true,
                            pal.menu_shadow(),
                            menu.into_any_element(),
                        ),
                    ));
                }

                let mut row = div()
                    .id(("script-row", idx))
                    .relative()
                    .flex()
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
                                m.sync_selection();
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
                            .border_1()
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
                            .font_weight(FontWeight::BOLD)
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
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .child(
                                btn(
                                    ("sc-edit", idx),
                                    "Editar",
                                    BtnVariant::Default,
                                    BtnSize::Normal,
                                    false,
                                    pal,
                                )
                                .on_click(cx.listener(
                                    move |this, _, window, cx| {
                                        cx.stop_propagation();
                                        this.menu_open_for = None;
                                        let ent = entity.clone();
                                        let res = this.editor.update(cx, |ed, cx| {
                                            ed.open_script(&nome_edit, window, cx, move |cx| {
                                                ent.update(cx, |p, cx| {
                                                    p.refresh_scripts(cx);
                                                    cx.notify();
                                                });
                                            })
                                        });
                                        if let Err(e) = res {
                                            let model = cx.global::<GlobalAppModel>().0.clone();
                                            model.update(cx, |m, cx| {
                                                m.add_log(&format!(
                                                    "⚠ Não consegui abrir “{nome_edit}”: {e}"
                                                ));
                                                cx.notify();
                                            });
                                        }
                                    },
                                )),
                            )
                            .child(more_wrap),
                    );
                if let Some(ov) = menu_overlay {
                    row = row.child(ov);
                }

                list_box = list_box.child(row);
            }
        }

        let dashed_action = |id: &'static str, label: &'static str| {
            let mut el = div()
                .id(id)
                .flex_1()
                .min_w_0()
                .flex()
                .items_center()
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
            } else {
                el = el.opacity(0.45).cursor(CursorStyle::Arrow);
            }
            el
        };

        let bottom_actions = div()
            .flex()
            .gap(px(12.0))
            .child(
                dashed_action("gravar-create", "Criar").on_click(cx.listener(|this, _, _, cx| {
                    if !cx.global::<GlobalAppModel>().0.read(cx).run_status.running {
                        this.create_script_prompt(false, cx);
                    }
                })),
            )
            .child(
                dashed_action("gravar-import", "Importar").on_click(cx.listener(
                    |this, _, _, cx| {
                        if !cx.global::<GlobalAppModel>().0.read(cx).run_status.running {
                            this.import_scripts(cx);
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
            .on_key_down(cx.listener(|this, ev: &gpui_kit::KeyDownEvent, _, cx| {
                if ev.keystroke.key == "escape" && this.menu_open_for.is_some() {
                    this.menu_open_for = None;
                    cx.notify();
                }
            }))
            .child(
                div()
                    .w_full()
                    .min_w_0()
                    .px(px(32.0))
                    .py(px(28.0))
                    .flex()
                    .flex_col()
                    .gap(px(16.0))
                    .child(
                        div()
                            .text_size(px(22.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(pal.texto)
                            .child("Gravar"),
                    )
                    .child(rec_card)
                    .child(play_card)
                    .child(
                        div()
                            .mt(px(4.0))
                            .text_size(px(12.0))
                            .text_color(pal.mudo)
                            .child("Seus scripts"),
                    )
                    .child(list_box.child(bottom_actions)),
            )
            .child(self.editor.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nome_valido_matches_v042_3_rules() {
        assert!(nome_valido("farm_principal"));
        assert!(nome_valido("a"));
        assert!(nome_valido(&"a".repeat(40)));
        assert!(!nome_valido(""));
        assert!(!nome_valido(&"a".repeat(41)));
        assert!(!nome_valido("a/b"));
        assert!(!nome_valido("a\\b"));
        assert!(!nome_valido("a:b"));
        assert!(!nome_valido("a*b"));
        assert!(!nome_valido("a?b"));
        assert!(!nome_valido("a\"b"));
        assert!(!nome_valido("a<b"));
        assert!(!nome_valido("a>b"));
        assert!(!nome_valido("a|b"));
        assert!(!nome_valido("script."));
        assert!(!nome_valido("script "));
    }
}
