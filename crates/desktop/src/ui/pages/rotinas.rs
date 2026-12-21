//! Routines page (`RotinasPage`) with sequence editing, `durante` multi-select popover, and collapsed timeline preview.

use crate::state::GlobalAppModel;
use crate::theme::AppPalette;
use crate::ui::widgets::{
    BtnSize, BtnVariant, btn, btn_with_icon, card_box, deferred_dropdown_with_shadow,
    icon_only_btn, left_accent_stripe, set_input_height, square_checkbox, styled_input_disabled,
};
use autoclick_application::recording_service::list_game_scripts;
use autoclick_application::routine_service::{
    RoutineOverview, get_routine_overview, save_active_routine_only, simulate_active_routine,
    start_routine,
};
use autoclick_application::state::AppContext;
use autoclick_domain::routine::RoutineMap;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AppContext as _, Context, CursorStyle, Entity, FocusHandle, FontFeatures, FontWeight,
    InteractiveElement as _, IntoElement, KeyDownEvent, MouseButton, ParentElement as _, Render,
    StatefulInteractiveElement as _, Styled as _, Subscription, Task, Window, div, px, relative,
};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::sync::Arc;
use std::time::Duration;

fn default_pausa_sc() -> f64 {
    0.5
}

fn default_pausa_v() -> f64 {
    1.0
}

fn default_vezes() -> i64 {
    1
}

fn default_timeout() -> f64 {
    60.0
}

fn default_ate() -> String {
    "aparecer".into()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "tipo")]
enum RoutineItem {
    #[serde(rename = "script")]
    Script {
        #[serde(default)]
        script: String,
        #[serde(default = "default_vezes")]
        vezes: i64,
        #[serde(flatten, default)]
        extras: Map<String, Value>,
    },
    #[serde(rename = "esperar")]
    Wait {
        #[serde(default)]
        segundos: f64,
        #[serde(default)]
        durante: Vec<String>,
        #[serde(flatten, default)]
        extras: Map<String, Value>,
    },
    #[serde(rename = "esperar_botao")]
    WaitButton {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        botao: Option<String>,
        #[serde(default = "default_timeout")]
        timeout: f64,
        #[serde(default = "default_ate")]
        ate: String,
        #[serde(flatten, default)]
        extras: Map<String, Value>,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct RoutineData {
    #[serde(default)]
    itens: Vec<RoutineItem>,
    #[serde(default)]
    voltas: i64,
    #[serde(default = "default_pausa_sc")]
    pausa_entre_scripts: f64,
    #[serde(default = "default_pausa_v")]
    pausa_volta: f64,
    #[serde(flatten, default)]
    extras: Map<String, Value>,
}

impl Default for RoutineData {
    fn default() -> Self {
        Self {
            itens: Vec::new(),
            voltas: 0,
            pausa_entre_scripts: default_pausa_sc(),
            pausa_volta: default_pausa_v(),
            extras: Map::new(),
        }
    }
}

impl RoutineData {
    fn from_map(map: RoutineMap) -> Self {
        serde_json::from_value(Value::Object(map)).unwrap_or_default()
    }

    fn to_map(&self) -> RoutineMap {
        match serde_json::to_value(self) {
            Ok(Value::Object(m)) => m,
            _ => RoutineMap::new(),
        }
    }
}

fn parse_num(raw: &str, min: f64, default: f64) -> f64 {
    let s = raw.trim().replace(',', ".");
    match s.parse::<f64>() {
        Ok(n) if n.is_finite() && n >= min => n,
        _ => default,
    }
}

fn format_wait_button_action(botao: Option<&str>) -> String {
    let name = botao.filter(|s| !s.is_empty()).unwrap_or("?");
    format!("espera o botão [{name}]")
}

fn format_wait_button_when(timeout: f64, ate: &str) -> String {
    format!(
        "até {timeout} s · {}",
        if ate == "sumir" { "sumir" } else { "aparecer" }
    )
}

fn script_dropdown_options(scripts: &[String], current: &str) -> Vec<String> {
    let mut nomes = Vec::with_capacity(scripts.len() + 1);
    if !scripts.iter().any(|s| s == current) {
        nomes.push(current.to_string());
    }
    nomes.extend(scripts.iter().cloned());
    nomes
}

fn small_numeric_input(state: &Entity<InputState>, disabled: bool, pal: AppPalette) -> Input {
    let inp = Input::new(state)
        .bg(pal.campo)
        .border_color(pal.borda)
        .px(px(10.0))
        .py(px(5.0))
        .text_size(px(13.0))
        .line_height(px(16.0))
        .disabled(disabled)
        .when(disabled, |el| el.opacity(0.45));
    set_input_height(inp, px(28.0))
}

fn with_tabular_nums<T: gpui_kit::Styled>(mut el: T) -> T {
    el.style().text.font_features = Some(FontFeatures(Arc::new(vec![("tnum".into(), 1)])));
    el
}

pub fn fmt_mm_ss(t: f64) -> String {
    let sec = t.max(0.0).floor() as u64;
    format!("{:02}:{:02}", sec / 60, sec % 60)
}

pub fn fmt_tempo_rot(seg: i64) -> String {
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

pub fn collapse_previa(
    linhas: &[(f64, String)],
    voltas: i64,
) -> (Vec<(f64, String)>, Option<String>) {
    let marcas: Vec<usize> = linhas
        .iter()
        .enumerate()
        .filter_map(|(i, (_, x))| x.starts_with("— volta").then_some(i))
        .collect();
    if marcas.len() < 2 {
        return (linhas.to_vec(), None);
    }
    let t0 = linhas[marcas[0]].0;
    let t1 = linhas[marcas[1]].0;
    let periodo = (t1 - t0).round().max(0.0) as i64;
    let resumo = if voltas == 0 {
        format!(
            "Depois repete a cada {}, sem parar.",
            fmt_tempo_rot(periodo)
        )
    } else {
        let unit = if voltas == 1 { "vez" } else { "vezes" };
        format!(
            "Repete {voltas} {unit} no total, a cada {}.",
            fmt_tempo_rot(periodo)
        )
    };
    (linhas[..marcas[1]].to_vec(), Some(resumo))
}

fn resumo_durante(lista: &[String]) -> String {
    if lista.is_empty() {
        "nenhum".into()
    } else if lista.len() <= 2 {
        lista.join(", ")
    } else {
        format!("{} scripts", lista.len())
    }
}

pub struct RotinasPage {
    routine: RoutineData,
    scripts: Vec<String>,
    problemas: Vec<String>,
    previa: Vec<(f64, String)>,
    selected: Option<usize>,
    menu_row: Option<usize>,
    dur_row: Option<usize>,
    script_drop_row: Option<usize>,
    last_game_seq: u64,
    last_tab_visit_seq: u64,
    last_finished_seq: u64,
    last_dismiss_seq: u64,
    page_focus: FocusHandle,
    sim_gen: u64,
    sim_task: Option<Task<()>>,
    persist_gen: u64,
    persist_task: Option<Task<()>>,

    voltas_input: Entity<InputState>,
    pausa_input: Entity<InputState>,
    row_inputs: Vec<Option<(Entity<InputState>, Subscription)>>,
    _subs: Vec<Subscription>,
}

impl RotinasPage {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let model = cx.global::<GlobalAppModel>().0.clone();
        cx.observe(&model, |_, _, cx| cx.notify()).detach();
        let (init_game_seq, init_tab_seq, init_fin_seq, init_dismiss_seq) = {
            let m = model.read(cx);
            (
                m.game_changed_seq,
                m.tab_visit_seq,
                m.last_finished_seq,
                m.dismiss_menus_seq,
            )
        };
        let voltas_input = cx.new(|cx| InputState::new(window, cx).default_value("0"));
        let pausa_input = cx.new(|cx| InputState::new(window, cx).default_value("0.5"));

        let s1 = cx.subscribe_in(
            &voltas_input,
            window,
            |this, inp, ev: &InputEvent, window, cx| match ev {
                InputEvent::Change => {
                    let raw = inp.read(cx).value().to_string();
                    if let Ok(parsed) = raw.trim().parse::<i64>()
                        && parsed >= 0
                        && this.routine.voltas != parsed
                    {
                        this.routine.voltas = parsed;
                        this.persist(cx);
                    }
                }
                InputEvent::Blur | InputEvent::PressEnter { .. } => {
                    let raw = inp.read(cx).value().to_string();
                    let parsed = parse_num(&raw, 0.0, 0.0).round() as i64;
                    let norm = parsed.to_string();
                    if raw != norm {
                        inp.update(cx, |s, cx| s.set_value(norm, window, cx));
                    }
                    if this.routine.voltas == parsed {
                        cx.notify();
                    } else {
                        this.routine.voltas = parsed;
                        this.persist(cx);
                    }
                }
                InputEvent::Focus => {}
            },
        );
        let s2 = cx.subscribe_in(
            &pausa_input,
            window,
            |this, inp, ev: &InputEvent, window, cx| match ev {
                InputEvent::Change => {
                    let raw = inp.read(cx).value().to_string();
                    if let Ok(parsed) = raw.trim().replace(',', ".").parse::<f64>()
                        && parsed.is_finite()
                        && parsed >= 0.0
                        && (this.routine.pausa_entre_scripts - parsed).abs() > f64::EPSILON
                    {
                        this.routine.pausa_entre_scripts = parsed;
                        this.persist(cx);
                    }
                }
                InputEvent::Blur | InputEvent::PressEnter { .. } => {
                    let raw = inp.read(cx).value().to_string();
                    let parsed = parse_num(&raw, 0.0, 0.5);
                    let norm = format!("{parsed}");
                    if raw != norm {
                        inp.update(cx, |s, cx| s.set_value(norm, window, cx));
                    }
                    if (this.routine.pausa_entre_scripts - parsed).abs() > f64::EPSILON {
                        this.routine.pausa_entre_scripts = parsed;
                        this.persist(cx);
                    } else {
                        cx.notify();
                    }
                }
                InputEvent::Focus => {}
            },
        );

        let mut page = Self {
            routine: RoutineData::default(),
            scripts: Vec::new(),
            problemas: Vec::new(),
            previa: Vec::new(),
            selected: None,
            menu_row: None,
            dur_row: None,
            script_drop_row: None,
            last_game_seq: init_game_seq,
            last_tab_visit_seq: init_tab_seq,
            last_finished_seq: init_fin_seq,
            last_dismiss_seq: init_dismiss_seq,
            page_focus: cx.focus_handle(),
            sim_gen: 0,
            sim_task: None,
            persist_gen: 0,
            persist_task: None,
            voltas_input,
            pausa_input,
            row_inputs: Vec::new(),
            _subs: vec![s1, s2],
        };
        page.load_all(window, cx);
        page
    }

    fn has_open_popover(&self) -> bool {
        self.menu_row.is_some() || self.dur_row.is_some() || self.script_drop_row.is_some()
    }

    fn close_popovers(&mut self) {
        self.menu_row = None;
        self.dur_row = None;
        self.script_drop_row = None;
    }

    fn apply_overview(&mut self, ov: RoutineOverview) {
        self.routine = RoutineData::from_map(ov.rotina);
        self.problemas = ov.problemas;
        self.previa = ov.previa;
        if self.routine.itens.is_empty() {
            self.selected = None;
        } else if self.selected.is_none_or(|i| i >= self.routine.itens.len()) {
            self.selected = Some(0);
        }
    }

    fn rebuild_row_inputs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mut next = Vec::with_capacity(self.routine.itens.len());
        for (idx, item) in self.routine.itens.iter().enumerate() {
            match item {
                RoutineItem::Script { vezes, .. } => {
                    let initial = vezes.to_string();
                    let inp = cx.new(|cx| InputState::new(window, cx).default_value(initial));
                    let sub = cx.subscribe_in(
                        &inp,
                        window,
                        move |this, state, ev: &InputEvent, window, cx| match ev {
                            InputEvent::Change => {
                                let raw = state.read(cx).value().to_string();
                                if let Ok(parsed) = raw.trim().parse::<i64>()
                                    && parsed >= 1
                                    && let Some(RoutineItem::Script { vezes: vz, .. }) =
                                        this.routine.itens.get_mut(idx)
                                    && *vz != parsed
                                {
                                    *vz = parsed;
                                    this.persist(cx);
                                }
                            }
                            InputEvent::Blur | InputEvent::PressEnter { .. } => {
                                let raw = state.read(cx).value().to_string();
                                let parsed = (parse_num(&raw, 1.0, 1.0).round() as i64).max(1);
                                let norm = parsed.to_string();
                                if raw != norm {
                                    state.update(cx, |s, cx| s.set_value(norm, window, cx));
                                }
                                if let Some(RoutineItem::Script { vezes: vz, .. }) =
                                    this.routine.itens.get_mut(idx)
                                {
                                    if *vz == parsed {
                                        cx.notify();
                                    } else {
                                        *vz = parsed;
                                        this.persist(cx);
                                    }
                                }
                            }
                            InputEvent::Focus => {}
                        },
                    );
                    next.push(Some((inp, sub)));
                }
                RoutineItem::Wait { segundos, .. } => {
                    let initial = format!("{segundos}");
                    let inp = cx.new(|cx| InputState::new(window, cx).default_value(initial));
                    let sub = cx.subscribe_in(
                        &inp,
                        window,
                        move |this, state, ev: &InputEvent, window, cx| match ev {
                            InputEvent::Change => {
                                let raw = state.read(cx).value().to_string();
                                if let Ok(parsed) = raw.trim().replace(',', ".").parse::<f64>()
                                    && parsed.is_finite()
                                    && parsed >= 1.0
                                    && let Some(RoutineItem::Wait { segundos: s, .. }) =
                                        this.routine.itens.get_mut(idx)
                                    && (*s - parsed).abs() > f64::EPSILON
                                {
                                    *s = parsed;
                                    this.persist(cx);
                                }
                            }
                            InputEvent::Blur | InputEvent::PressEnter { .. } => {
                                let raw = state.read(cx).value().to_string();
                                let parsed = parse_num(&raw, 1.0, 60.0);
                                let norm = format!("{parsed}");
                                if raw != norm {
                                    state.update(cx, |s, cx| s.set_value(norm, window, cx));
                                }
                                if let Some(RoutineItem::Wait { segundos: s, .. }) =
                                    this.routine.itens.get_mut(idx)
                                {
                                    if (*s - parsed).abs() > f64::EPSILON {
                                        *s = parsed;
                                        this.persist(cx);
                                    } else {
                                        cx.notify();
                                    }
                                }
                            }
                            InputEvent::Focus => {}
                        },
                    );
                    next.push(Some((inp, sub)));
                }
                RoutineItem::WaitButton { .. } => {
                    next.push(None);
                }
            }
        }
        self.row_inputs = next;
    }

    fn load_all(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.sim_gen = self.sim_gen.wrapping_add(1);
        self.sim_task = None;
        let model = cx.global::<GlobalAppModel>().0.clone();
        let ctx = model.read(cx).ctx.clone();
        let ov = get_routine_overview(&ctx);
        self.scripts = list_game_scripts(&ctx)
            .into_iter()
            .map(|s| s.nome)
            .collect();
        self.apply_overview(ov);
        let voltas_str = self.routine.voltas.to_string();
        let pausa_str = format!("{}", self.routine.pausa_entre_scripts);
        self.voltas_input.update(cx, |inp, cx| {
            inp.set_value(voltas_str, window, cx);
        });
        self.pausa_input.update(cx, |inp, cx| {
            inp.set_value(pausa_str, window, cx);
        });
        self.rebuild_row_inputs(window, cx);
    }

    fn refresh_scripts_only(&mut self, cx: &mut Context<Self>) {
        let model = cx.global::<GlobalAppModel>().0.clone();
        let ctx = model.read(cx).ctx.clone();
        self.scripts = list_game_scripts(&ctx)
            .into_iter()
            .map(|s| s.nome)
            .collect();
    }

    fn schedule_simulate(&mut self, ctx: Arc<AppContext>, map: RoutineMap, cx: &mut Context<Self>) {
        self.sim_gen = self.sim_gen.wrapping_add(1);
        let sim_id = self.sim_gen;
        self.sim_task = Some(cx.spawn(async move |this_weak, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(150))
                .await;
            let previa = cx
                .background_executor()
                .spawn(async move { simulate_active_routine(&ctx, &map) })
                .await;
            let _ = this_weak.update(cx, |this, cx| {
                if this.sim_gen == sim_id {
                    this.previa = previa;
                    cx.notify();
                }
            });
        }));
    }

    fn persist(&mut self, cx: &mut Context<Self>) {
        let model = cx.global::<GlobalAppModel>().0.clone();
        let ctx = model.read(cx).ctx.clone();
        let map = self.routine.to_map();
        self.persist_gen = self.persist_gen.wrapping_add(1);
        let pid = self.persist_gen;
        self.persist_task = Some(cx.spawn(async move |this_weak, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(250))
                .await;
            let ctx_save = ctx.clone();
            let map_save = map.clone();
            let res = cx
                .background_executor()
                .spawn(async move { save_active_routine_only(&ctx_save, &map_save) })
                .await;
            let _ = this_weak.update(cx, |this, cx| {
                if this.persist_gen == pid {
                    match res {
                        Ok(problemas) => {
                            this.problemas = problemas;
                            this.schedule_simulate(ctx, map, cx);
                        }
                        Err(e) => {
                            let model = cx.global::<GlobalAppModel>().0.clone();
                            model.update(cx, |m, _| m.add_log(&e));
                        }
                    }
                    cx.notify();
                }
            });
        }));
        cx.notify();
    }

    fn add_script(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let idx = self
            .selected
            .map_or(0, |i| i + 1)
            .min(self.routine.itens.len());
        let name = self.scripts.first().cloned().unwrap_or_default();
        self.routine.itens.insert(
            idx,
            RoutineItem::Script {
                script: name,
                vezes: 1,
                extras: Map::new(),
            },
        );
        self.selected = Some(idx);
        self.rebuild_row_inputs(window, cx);
        self.persist(cx);
    }

    fn add_wait(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let idx = self
            .selected
            .map_or(0, |i| i + 1)
            .min(self.routine.itens.len());
        self.routine.itens.insert(
            idx,
            RoutineItem::Wait {
                segundos: 60.0,
                durante: vec![],
                extras: Map::new(),
            },
        );
        self.selected = Some(idx);
        self.rebuild_row_inputs(window, cx);
        self.persist(cx);
    }

    fn duplicate_item(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(idx) = self.selected else {
            return;
        };
        let Some(item) = self.routine.itens.get(idx).cloned() else {
            return;
        };
        self.routine.itens.insert(idx + 1, item);
        self.selected = Some(idx + 1);
        self.rebuild_row_inputs(window, cx);
        self.persist(cx);
    }

    fn move_item(&mut self, delta: isize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(idx) = self.selected else {
            return;
        };
        let target = idx.saturating_add_signed(delta);
        if target >= self.routine.itens.len() || target == idx {
            return;
        }
        self.routine.itens.swap(idx, target);
        self.selected = Some(target);
        self.rebuild_row_inputs(window, cx);
        self.persist(cx);
    }
}

impl Render for RotinasPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let model = cx.global::<GlobalAppModel>().0.clone();
        let (pal, parado, game_seq, tab_seq, fin_seq, dismiss_seq) = {
            let m = model.read(cx);
            (
                AppPalette::for_tema(m.tema()),
                !m.run_status.running,
                m.game_changed_seq,
                m.tab_visit_seq,
                m.last_finished_seq,
                m.dismiss_menus_seq,
            )
        };

        if dismiss_seq != self.last_dismiss_seq {
            self.last_dismiss_seq = dismiss_seq;
            self.close_popovers();
        }
        if !parado {
            self.close_popovers();
        }

        if game_seq != self.last_game_seq || tab_seq != self.last_tab_visit_seq {
            self.last_game_seq = game_seq;
            self.last_tab_visit_seq = tab_seq;
            self.last_finished_seq = fin_seq;
            self.close_popovers();
            self.load_all(window, cx);
        } else if fin_seq != self.last_finished_seq {
            self.last_finished_seq = fin_seq;
            self.refresh_scripts_only(cx);
        }

        if self.row_inputs.len() != self.routine.itens.len() {
            self.rebuild_row_inputs(window, cx);
        }

        let max_script_chars = self
            .scripts
            .iter()
            .chain(self.routine.itens.iter().filter_map(|it| match it {
                RoutineItem::Script { script, .. } => Some(script),
                _ => None,
            }))
            .map(|s| s.chars().count())
            .max()
            .unwrap_or(8);
        let act_col_w = px(((max_script_chars as f32) * 7.8 + 46.0).clamp(150.0, 240.0));
        let can_start = parado && self.problemas.is_empty();

        let header = div()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(12.0))
            .child(
                div()
                    .text_size(px(22.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(pal.texto)
                    .child("Rotinas"),
            )
            .child(
                btn_with_icon(
                    "rot-start",
                    "icons/play.svg",
                    "Iniciar",
                    BtnVariant::Primary,
                    BtnSize::Large,
                    !can_start,
                    pal,
                )
                .on_click(cx.listener(|_, _, _, cx| {
                    let model = cx.global::<GlobalAppModel>().0.clone();
                    let ctx = model.read(cx).ctx.clone();
                    if let Err(e) = start_routine(&ctx) {
                        model.update(cx, |m, cx| {
                            m.add_log(&e);
                            cx.notify();
                        });
                    }
                })),
            );

        let voltas_unit = match self.routine.voltas {
            0 => "∞ voltas",
            1 => "volta",
            _ => "voltas",
        };
        let settings_bar = div()
            .flex()
            .items_center()
            .gap(px(10.0))
            .child(
                div()
                    .text_size(px(12.0))
                    .text_color(pal.mudo)
                    .child("Repetir"),
            )
            .child(
                div()
                    .w(px(64.0))
                    .child(styled_input_disabled(&self.voltas_input, !parado, pal)),
            )
            .child(
                div()
                    .font_weight(FontWeight::BOLD)
                    .text_color(pal.texto)
                    .child(voltas_unit),
            )
            .child(
                div()
                    .ml(px(12.0))
                    .text_size(px(12.0))
                    .text_color(pal.mudo)
                    .child("Pausa entre scripts"),
            )
            .child(
                div()
                    .w(px(64.0))
                    .child(styled_input_disabled(&self.pausa_input, !parado, pal)),
            )
            .child(
                div()
                    .font_weight(FontWeight::BOLD)
                    .text_color(pal.texto)
                    .child("s"),
            );

        let mut table_card = div()
            .w_full()
            .min_w_0()
            .bg(pal.cartao)
            .border_1()
            .border_color(pal.borda)
            .py(px(6.0))
            .flex()
            .flex_col();

        if self.routine.itens.is_empty() {
            table_card = table_card.child(
                div()
                    .border_1()
                    .border_dashed()
                    .border_color(pal.borda)
                    .px(px(14.0))
                    .py(px(18.0))
                    .text_size(px(13.0))
                    .text_color(pal.mudo)
                    .child("Rotina vazia. Adicione um script ou uma espera."),
            );
        } else {
            let act_cell_w = act_col_w + px(28.0);
            let mut inner_tbl = div().w_full().min_w_0().flex().flex_col().child(
                div()
                    .flex()
                    .items_center()
                    .text_size(px(11.0))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(pal.mudo)
                    .child(
                        div()
                            .w(px(40.0))
                            .flex_shrink_0()
                            .px(px(14.0))
                            .py(px(8.0))
                            .child("#"),
                    )
                    .child(
                        div()
                            .w(act_cell_w)
                            .flex_shrink_0()
                            .px(px(14.0))
                            .py(px(8.0))
                            .child("Ação"),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .px(px(14.0))
                            .py(px(8.0))
                            .child("Repetição / duração"),
                    )
                    .child(div().w(px(72.0)).flex_shrink_0().px(px(14.0)).py(px(8.0))),
            );

            for (idx, item) in self.routine.itens.iter().enumerate() {
                let is_sel = self.selected == Some(idx);
                let mut tr = div()
                    .id(("rot-row", idx))
                    .relative()
                    .flex()
                    .items_center()
                    .border_t_1()
                    .border_color(pal.linha)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.selected = Some(idx);
                        this.close_popovers();
                        cx.notify();
                    }));
                if is_sel {
                    tr = tr.bg(pal.campo).child(left_accent_stripe(pal));
                }

                let (col_action, col_when) = match item {
                    RoutineItem::Script { script, .. } => {
                        let drop_open = parado && self.script_drop_row == Some(idx);
                        let mut sel_trigger = div()
                            .id(("rot-sc-btn", idx))
                            .bg(pal.campo)
                            .border_1()
                            .border_color(pal.borda)
                            .pl(px(10.0))
                            .pr(px(11.0))
                            .py(px(5.0))
                            .h(px(28.0))
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(8.0))
                            .text_size(px(13.0))
                            .text_color(pal.texto)
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .child(script.clone()),
                            )
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .text_size(px(10.0))
                                    .text_color(pal.mudo)
                                    .child("▾"),
                            );

                        if parado {
                            sel_trigger = sel_trigger
                                .cursor(CursorStyle::PointingHand)
                                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    cx.stop_propagation();
                                    this.selected = Some(idx);
                                    this.last_dismiss_seq = cx
                                        .global::<GlobalAppModel>()
                                        .0
                                        .read(cx)
                                        .dismiss_menus_seq;
                                    this.script_drop_row = if drop_open { None } else { Some(idx) };
                                    this.dur_row = None;
                                    this.menu_row = None;
                                    if this.script_drop_row.is_some() {
                                        this.page_focus.focus(window, cx);
                                    }
                                    cx.notify();
                                }));
                        } else {
                            sel_trigger = sel_trigger
                                .opacity(0.45)
                                .cursor(CursorStyle::Arrow)
                                .on_click(|_, _, cx| cx.stop_propagation());
                        }

                        let mut sel_box = div()
                            .relative()
                            .w(act_cell_w)
                            .flex_shrink_0()
                            .px(px(14.0))
                            .py(px(9.0))
                            .child(sel_trigger);

                        if drop_open {
                            let nomes = script_dropdown_options(&self.scripts, script);
                            let mut inner_opts = div().flex().flex_col();
                            for (si, sn) in nomes.into_iter().enumerate() {
                                let is_cur = sn == *script;
                                let sn_c = sn.clone();
                                inner_opts = inner_opts.child(
                                    div()
                                        .id(("rot-sc-opt", idx * 100 + si))
                                        .px(px(12.0))
                                        .py(px(8.0))
                                        .text_size(px(13.0))
                                        .text_color(if is_cur { pal.acento } else { pal.texto })
                                        .cursor(CursorStyle::PointingHand)
                                        .hover(move |s| s.bg(pal.botao))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            cx.stop_propagation();
                                            this.script_drop_row = None;
                                            if let Some(RoutineItem::Script {
                                                script: sc, ..
                                            }) = this.routine.itens.get_mut(idx)
                                            {
                                                *sc = sn_c.clone();
                                            }
                                            this.persist(cx);
                                        }))
                                        .child(sn),
                                );
                            }
                            let menu = div()
                                .w(act_col_w)
                                .max_h(px(240.0))
                                .bg(pal.cartao)
                                .border_1()
                                .border_color(pal.borda)
                                .p(px(4.0))
                                .overflow_hidden()
                                .flex()
                                .flex_col()
                                .child(inner_opts.flex_1().min_h_0().overflow_y_scrollbar());
                            sel_box = sel_box.child(
                                div().absolute().top_full().left(px(14.0)).mt(px(4.0)).child(
                                    deferred_dropdown_with_shadow(
                                        false,
                                        pal.menu_shadow(),
                                        menu.into_any_element(),
                                    ),
                                ),
                            );
                        }

                        let mut when_box = div()
                            .flex_1()
                            .min_w_0()
                            .px(px(14.0))
                            .py(px(9.0))
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap(px(8.0));
                        if let Some((inp, _)) = self.row_inputs.get(idx).and_then(Option::as_ref) {
                            when_box = when_box.child(
                                div()
                                    .w(px(70.0))
                                    .flex_shrink_0()
                                    .child(small_numeric_input(inp, !parado, pal)),
                            );
                        }
                        when_box = when_box.child(
                            div()
                                .text_size(px(13.0))
                                .text_color(pal.texto)
                                .child("×"),
                        );

                        (sel_box.into_any_element(), when_box.into_any_element())
                    }
                    RoutineItem::Wait { durante, .. } => {
                        let act = div()
                            .w(act_cell_w)
                            .flex_shrink_0()
                            .px(px(14.0))
                            .py(px(9.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(pal.texto)
                            .child("espera")
                            .into_any_element();

                        let dur_open = parado && self.dur_row == Some(idx);
                        let mut dur_box = div().relative().child(
                            btn(
                                ("rot-dur-btn", idx),
                                format!("{}  ▾", resumo_durante(durante)),
                                BtnVariant::Default,
                                BtnSize::Normal,
                                !parado,
                                pal,
                            )
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .on_click(cx.listener(move |this, _, window, cx| {
                                cx.stop_propagation();
                                this.selected = Some(idx);
                                this.last_dismiss_seq = cx
                                    .global::<GlobalAppModel>()
                                    .0
                                    .read(cx)
                                    .dismiss_menus_seq;
                                this.dur_row = if dur_open { None } else { Some(idx) };
                                this.menu_row = None;
                                this.script_drop_row = None;
                                if this.dur_row.is_some() {
                                    this.page_focus.focus(window, cx);
                                }
                                cx.notify();
                            })),
                        );
                        if dur_open {
                            let mut inner_pop = div().flex().flex_col();
                            if self.scripts.is_empty() {
                                inner_pop = inner_pop.child(
                                    div()
                                        .px(px(12.0))
                                        .py(px(8.0))
                                        .text_size(px(12.0))
                                        .text_color(pal.mudo)
                                        .child("Nenhum script ainda."),
                                );
                            } else {
                                for (si, sn) in self.scripts.iter().enumerate() {
                                    let checked = durante.contains(sn);
                                    let sn_c = sn.clone();
                                    inner_pop = inner_pop.child(
                                        div()
                                            .id(("rot-dur-opt", idx * 100 + si))
                                            .flex()
                                            .items_center()
                                            .gap(px(8.0))
                                            .px(px(12.0))
                                            .py(px(8.0))
                                            .text_size(px(13.0))
                                            .text_color(pal.texto)
                                            .cursor(CursorStyle::PointingHand)
                                            .hover(move |s| s.bg(pal.botao))
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                cx.stop_propagation();
                                                if let Some(RoutineItem::Wait {
                                                    durante: d, ..
                                                }) = this.routine.itens.get_mut(idx)
                                                {
                                                    if let Some(p) =
                                                        d.iter().position(|x| x == &sn_c)
                                                    {
                                                        d.remove(p);
                                                    } else {
                                                        d.push(sn_c.clone());
                                                    }
                                                }
                                                this.persist(cx);
                                            }))
                                            .child(square_checkbox(
                                                ("rot-dur-chk", idx * 100 + si),
                                                checked,
                                                false,
                                                pal,
                                                |_, _, _| {},
                                            ))
                                            .child(sn.clone()),
                                    );
                                }
                            }
                            let pop = div()
                                .min_w(px(170.0))
                                .max_h(px(240.0))
                                .bg(pal.cartao)
                                .border_1()
                                .border_color(pal.borda)
                                .p(px(4.0))
                                .overflow_hidden()
                                .flex()
                                .flex_col()
                                .child(inner_pop.flex_1().min_h_0().overflow_y_scrollbar());
                            dur_box = dur_box.child(
                                div().absolute().top_full().left_0().mt(px(4.0)).child(
                                    deferred_dropdown_with_shadow(
                                        false,
                                        pal.menu_shadow(),
                                        pop.into_any_element(),
                                    ),
                                ),
                            );
                        }

                        let mut when_box = div()
                            .flex_1()
                            .min_w_0()
                            .px(px(14.0))
                            .py(px(9.0))
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap(px(8.0));
                        if let Some((inp, _)) = self.row_inputs.get(idx).and_then(Option::as_ref) {
                            when_box = when_box.child(
                                div()
                                    .w(px(70.0))
                                    .flex_shrink_0()
                                    .child(small_numeric_input(inp, !parado, pal)),
                            );
                        }
                        when_box = when_box
                            .child(div().text_size(px(13.0)).text_color(pal.texto).child("s"))
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .text_color(pal.mudo)
                                    .child("durante:"),
                            )
                            .child(dur_box);

                        (act, when_box.into_any_element())
                    }
                    RoutineItem::WaitButton {
                        botao,
                        timeout,
                        ate,
                        ..
                    } => {
                        let act = div()
                            .w(act_cell_w)
                            .flex_shrink_0()
                            .px(px(14.0))
                            .py(px(9.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(pal.texto)
                            .child(format_wait_button_action(botao.as_deref()))
                            .into_any_element();
                        let when_box = div()
                            .flex_1()
                            .min_w_0()
                            .px(px(14.0))
                            .py(px(9.0))
                            .text_size(px(12.0))
                            .text_color(pal.mudo)
                            .child(format_wait_button_when(*timeout, ate))
                            .into_any_element();
                        (act, when_box)
                    }
                };

                let menu_open = parado && self.menu_row == Some(idx);
                let mut more_cell = div()
                    .relative()
                    .w(px(72.0))
                    .flex_shrink_0()
                    .px(px(14.0))
                    .py(px(9.0))
                    .flex()
                    .justify_end()
                    .child(
                        icon_only_btn(
                            ("rot-more", idx),
                            "icons/more.svg",
                            BtnVariant::Subtle,
                            BtnSize::Normal,
                            !parado,
                            pal,
                        )
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .on_click(cx.listener(move |this, _, window, cx| {
                            cx.stop_propagation();
                            this.selected = Some(idx);
                            this.last_dismiss_seq = cx
                                .global::<GlobalAppModel>()
                                .0
                                .read(cx)
                                .dismiss_menus_seq;
                            this.menu_row = if menu_open { None } else { Some(idx) };
                            this.dur_row = None;
                            this.script_drop_row = None;
                            if this.menu_row.is_some() {
                                this.page_focus.focus(window, cx);
                            }
                            cx.notify();
                        })),
                    );
                if menu_open {
                    let menu = div()
                        .min_w(px(210.0))
                        .p(px(4.0))
                        .bg(pal.cartao)
                        .border_1()
                        .border_color(pal.borda)
                        .child(
                            div()
                                .id(("rot-rm", idx))
                                .px(px(12.0))
                                .py(px(9.0))
                                .text_size(px(13.0))
                                .text_color(pal.perigo_texto)
                                .cursor(CursorStyle::PointingHand)
                                .hover(move |s| s.bg(pal.botao))
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    cx.stop_propagation();
                                    this.menu_row = None;
                                    if idx < this.routine.itens.len() {
                                        this.routine.itens.remove(idx);
                                        this.selected = if this.routine.itens.is_empty() {
                                            None
                                        } else {
                                            Some(idx.min(this.routine.itens.len() - 1))
                                        };
                                        this.rebuild_row_inputs(window, cx);
                                        this.persist(cx);
                                    }
                                }))
                                .child("Remover item"),
                        );
                    more_cell = more_cell.child(
                        div()
                            .absolute()
                            .top_full()
                            .right_0()
                            .mt(px(4.0))
                            .child(deferred_dropdown_with_shadow(
                                true,
                                pal.menu_shadow(),
                                menu.into_any_element(),
                            )),
                    );
                }

                tr = tr
                    .child(
                        div()
                            .w(px(40.0))
                            .flex_shrink_0()
                            .px(px(14.0))
                            .py(px(9.0))
                            .text_size(px(13.0))
                            .text_color(pal.texto)
                            .child(format!("{}", idx + 1)),
                    )
                    .child(col_action)
                    .child(col_when)
                    .child(more_cell);
                inner_tbl = inner_tbl.child(tr);
            }
            table_card = table_card.child(inner_tbl);
        }

        let sel_idx = self.selected;
        let can_up = parado && sel_idx.is_some_and(|i| i > 0);
        let can_down = parado && sel_idx.is_some_and(|i| i + 1 < self.routine.itens.len());

        let toolbar = div()
            .flex()
            .items_center()
            .gap(px(12.0))
            .child(
                btn(
                    "rot-add-sc",
                    "Script",
                    BtnVariant::Default,
                    BtnSize::Normal,
                    !parado || self.scripts.is_empty(),
                    pal,
                )
                .on_click(cx.listener(|this, _, window, cx| this.add_script(window, cx))),
            )
            .child(
                btn(
                    "rot-add-w",
                    "Espera",
                    BtnVariant::Default,
                    BtnSize::Normal,
                    !parado,
                    pal,
                )
                .on_click(cx.listener(|this, _, window, cx| this.add_wait(window, cx))),
            )
            .child(
                btn(
                    "rot-dup",
                    "Duplicar",
                    BtnVariant::Default,
                    BtnSize::Normal,
                    !parado || sel_idx.is_none(),
                    pal,
                )
                .on_click(cx.listener(|this, _, window, cx| this.duplicate_item(window, cx))),
            )
            .child(
                btn(
                    "rot-up",
                    "↑",
                    BtnVariant::Default,
                    BtnSize::Normal,
                    !can_up,
                    pal,
                )
                .on_click(cx.listener(|this, _, window, cx| this.move_item(-1, window, cx))),
            )
            .child(
                btn(
                    "rot-down",
                    "↓",
                    BtnVariant::Default,
                    BtnSize::Normal,
                    !can_down,
                    pal,
                )
                .on_click(cx.listener(|this, _, window, cx| this.move_item(1, window, cx))),
            );

        let (prev_lines, prev_resumo) = collapse_previa(&self.previa, self.routine.voltas);
        let mut previa_card = card_box(pal)
            .gap(px(10.0))
            .px(px(18.0))
            .py(px(16.0))
            .child(
                div()
                    .mb(px(2.0))
                    .font_weight(FontWeight::BOLD)
                    .text_color(pal.texto)
                    .child("O que vai acontecer"),
            );
        if prev_lines.is_empty() {
            previa_card = previa_card.child(
                div()
                    .text_size(px(12.0))
                    .text_color(pal.mudo)
                    .child("Nada a mostrar ainda."),
            );
        } else {
            let mut list = with_tabular_nums(
                div()
                    .max_h(px(260.0))
                    .overflow_y_scrollbar()
                    .font_family("Inter")
                    .line_height(relative(1.7))
                    .flex()
                    .flex_col(),
            );
            for (t, desc) in prev_lines {
                let normalized_desc = desc.split_whitespace().collect::<Vec<_>>().join(" ");
                list = list.child(
                    div()
                        .flex()
                        .items_baseline()
                        .gap(px(4.0))
                        .child(
                            div()
                                .flex_shrink_0()
                                .text_size(px(12.0))
                                .text_color(pal.mudo)
                                .child(fmt_mm_ss(t)),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_size(px(13.0))
                                .text_color(pal.suave)
                                .child(normalized_desc),
                        ),
                );
            }
            if let Some(res) = prev_resumo {
                list = list.child(
                    div()
                        .mt(px(6.0))
                        .pt(px(8.0))
                        .border_t_1()
                        .border_color(pal.linha)
                        .text_size(px(13.0))
                        .text_color(pal.mudo)
                        .child(res),
                );
            }
            previa_card = previa_card.child(list);
        }

        let mut page = div()
            .w_full()
            .min_w_0()
            .px(px(32.0))
            .py(px(28.0))
            .flex()
            .flex_col()
            .gap(px(16.0))
            .track_focus(&self.page_focus)
            .on_key_down(cx.listener(|this, ev: &KeyDownEvent, _, cx| {
                if ev.keystroke.key == "escape" && this.has_open_popover() {
                    this.close_popovers();
                    cx.notify();
                }
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    if this.has_open_popover() {
                        this.close_popovers();
                        cx.notify();
                    }
                }),
            )
            .child(header)
            .child(settings_bar)
            .child(table_card)
            .child(toolbar)
            .child(previa_card);

        for p in &self.problemas {
            page = page.child(
                div()
                    .w_full()
                    .min_w_0()
                    .text_size(px(13.0))
                    .text_color(pal.aviso)
                    .child(format!("⚠ {p}")),
            );
        }
        page
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn time_formatters_work() {
        assert_eq!(fmt_mm_ss(0.0), "00:00");
        assert_eq!(fmt_mm_ss(125.9), "02:05");
        assert_eq!(fmt_tempo_rot(45), "45 s");
        assert_eq!(fmt_tempo_rot(120), "2 min");
        assert_eq!(fmt_tempo_rot(135), "2 min 15 s");
    }

    #[test]
    fn collapse_previa_collapses_after_second_round() {
        let lines = vec![
            (0.0, "— volta 1".into()),
            (1.0, "  script a".into()),
            (10.0, "— volta 2".into()),
            (11.0, "  script a".into()),
        ];
        let (shown, summary) = collapse_previa(&lines, 5);
        assert_eq!(shown.len(), 2);
        assert_eq!(
            summary.as_deref(),
            Some("Repete 5 vezes no total, a cada 10 s.")
        );

        let (_, inf_summary) = collapse_previa(&lines, 0);
        assert_eq!(
            inf_summary.as_deref(),
            Some("Depois repete a cada 10 s, sem parar.")
        );
    }

    #[test]
    fn routine_data_roundtrips_with_routine_map() {
        let mut data = RoutineData {
            voltas: 3,
            ..Default::default()
        };
        data.itens.push(RoutineItem::Script {
            script: "farm".into(),
            vezes: 2,
            extras: Map::new(),
        });
        data.itens.push(RoutineItem::Wait {
            segundos: 30.0,
            durante: vec!["buff".into()],
            extras: Map::new(),
        });
        data.itens.push(RoutineItem::WaitButton {
            botao: Some("ok".into()),
            timeout: 15.0,
            ate: "sumir".into(),
            extras: Map::new(),
        });

        let map = data.to_map();
        let back = RoutineData::from_map(map);
        assert_eq!(back.voltas, 3);
        assert_eq!(back.itens.len(), 3);
    }

    #[test]
    fn routine_item_roundtrip_preserves_extra_fields() {
        let raw_val = json!({
            "voltas": 2,
            "pausa_entre_scripts": 0.75,
            "pausa_volta": 1.5,
            "janela": "MeuJogo",
            "intervalos": [{"script": "cura", "a_cada": 30}],
            "itens": [
                {
                    "tipo": "script",
                    "script": "farm",
                    "vezes": 3,
                    "antes_botao": "iniciar",
                    "antes_timeout": 45.5,
                    "nota_script": "extra"
                },
                {
                    "tipo": "esperar",
                    "segundos": 12.5,
                    "durante": ["buff"],
                    "custom_wait_flag": true
                },
                {
                    "tipo": "esperar_botao",
                    "botao": "pronto",
                    "timeout": 15.5,
                    "ate": "sumir",
                    "ao_estourar": "seguir",
                    "clicar": true
                }
            ]
        });
        let raw_map = raw_val.as_object().unwrap().clone();
        let parsed = RoutineData::from_map(raw_map);
        let saved = parsed.to_map();

        assert_eq!(saved.get("janela"), Some(&json!("MeuJogo")));
        assert_eq!(
            saved.get("intervalos"),
            Some(&json!([{"script": "cura", "a_cada": 30}]))
        );

        let items = saved.get("itens").and_then(Value::as_array).unwrap();
        assert_eq!(items.len(), 3);

        assert_eq!(items[0].get("tipo"), Some(&json!("script")));
        assert_eq!(items[0].get("antes_botao"), Some(&json!("iniciar")));
        assert_eq!(items[0].get("antes_timeout"), Some(&json!(45.5)));
        assert_eq!(items[0].get("nota_script"), Some(&json!("extra")));

        assert_eq!(items[1].get("tipo"), Some(&json!("esperar")));
        assert_eq!(items[1].get("custom_wait_flag"), Some(&json!(true)));

        assert_eq!(items[2].get("tipo"), Some(&json!("esperar_botao")));
        assert_eq!(items[2].get("ao_estourar"), Some(&json!("seguir")));
        assert_eq!(items[2].get("clicar"), Some(&json!(true)));
    }

    #[test]
    fn wait_button_formatting_and_dropdown_missing_script() {
        assert_eq!(format_wait_button_action(None), "espera o botão [?]");
        assert_eq!(format_wait_button_action(Some("")), "espera o botão [?]");
        assert_eq!(
            format_wait_button_action(Some("jogar")),
            "espera o botão [jogar]"
        );

        assert_eq!(
            format_wait_button_when(15.5, "aparecer"),
            "até 15.5 s · aparecer"
        );
        assert_eq!(format_wait_button_when(60.0, "sumir"), "até 60 s · sumir");

        let scripts = vec!["a".to_string(), "b".to_string()];
        assert_eq!(script_dropdown_options(&scripts, "a"), vec!["a", "b"]);
        assert_eq!(
            script_dropdown_options(&scripts, "apagado"),
            vec!["apagado", "a", "b"]
        );
    }

    #[test]
    fn parse_num_clamps_and_defaults_like_v042_3() {
        assert!((parse_num("3", 1.0, 1.0) - 3.0).abs() < f64::EPSILON);
        assert!((parse_num("0", 1.0, 1.0) - 1.0).abs() < f64::EPSILON);
        assert!((parse_num("-5", 0.0, 0.0) - 0.0).abs() < f64::EPSILON);
        assert!((parse_num("abc", 0.0, 0.5) - 0.5).abs() < f64::EPSILON);
        assert!((parse_num("1,5", 0.0, 0.5) - 1.5).abs() < f64::EPSILON);
        assert!((parse_num("", 1.0, 60.0) - 60.0).abs() < f64::EPSILON);
    }
}
