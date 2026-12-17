//! Routines page (`RotinasPage`) with sequence editing, `durante` multi-select popover, and collapsed timeline preview.

use crate::state::GlobalAppModel;
use crate::theme::AppPalette;
use crate::ui::widgets::{
    BtnSize, BtnVariant, btn, btn_with_icon, card_box, deferred_dropdown, icon_only_btn,
    left_accent_stripe, page_pad_x, styled_input,
};
use autoclick_application::recording_service::list_game_scripts;
use autoclick_application::routine_service::{
    RoutineOverview, get_routine_overview, save_active_routine, start_routine,
};
use autoclick_domain::routine::RoutineMap;
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::{
    AppContext as _, Context, CursorStyle, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, StatefulInteractiveElement as _, Styled as _, Subscription, Window,
    div, px,
};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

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
    },
    #[serde(rename = "esperar")]
    Wait {
        #[serde(default)]
        segundos: f64,
        #[serde(default)]
        durante: Vec<String>,
    },
    #[serde(rename = "esperar_botao")]
    WaitButton {
        #[serde(default)]
        botao: String,
        #[serde(default = "default_timeout")]
        timeout: f64,
        #[serde(default = "default_ate")]
        ate: String,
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
    #[serde(flatten)]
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
    last_finished_seq: u64,

    voltas_input: Entity<InputState>,
    pausa_input: Entity<InputState>,
    _subs: Vec<Subscription>,
}

impl RotinasPage {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let model = cx.global::<GlobalAppModel>().0.clone();
        cx.observe(&model, |_, _, cx| cx.notify()).detach();
        let voltas_input = cx.new(|cx| InputState::new(window, cx).default_value("1"));
        let pausa_input = cx.new(|cx| InputState::new(window, cx).default_value("0.5"));

        let s1 = cx.subscribe_in(
            &voltas_input,
            window,
            |this, inp, ev: &InputEvent, _, cx| {
                if matches!(ev, InputEvent::Blur | InputEvent::PressEnter { .. })
                    && let Ok(v) = inp.read(cx).value().trim().parse::<i64>()
                {
                    this.routine.voltas = v.max(0);
                    this.persist(cx);
                }
            },
        );
        let s2 = cx.subscribe_in(&pausa_input, window, |this, inp, ev: &InputEvent, _, cx| {
            if matches!(ev, InputEvent::Blur | InputEvent::PressEnter { .. })
                && let Ok(v) = inp.read(cx).value().trim().replace(',', ".").parse::<f64>()
            {
                this.routine.pausa_entre_scripts = v.max(0.0);
                this.persist(cx);
            }
        });

        let mut page = Self {
            routine: RoutineData::default(),
            scripts: Vec::new(),
            problemas: Vec::new(),
            previa: Vec::new(),
            selected: None,
            menu_row: None,
            dur_row: None,
            script_drop_row: None,
            last_game_seq: u64::MAX,
            last_finished_seq: u64::MAX,
            voltas_input,
            pausa_input,
            _subs: vec![s1, s2],
        };
        page.load_all(window, cx);
        page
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

    fn load_all(&mut self, window: &mut Window, cx: &mut Context<Self>) {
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
    }

    fn persist(&mut self, cx: &mut Context<Self>) {
        let model = cx.global::<GlobalAppModel>().0.clone();
        let ctx = model.read(cx).ctx.clone();
        let map = self.routine.to_map();
        match save_active_routine(&ctx, &map) {
            Ok(ov) => self.apply_overview(ov),
            Err(e) => model.update(cx, |m, _| m.add_log(&e)),
        }
        cx.notify();
    }

    fn add_script(&mut self, cx: &mut Context<Self>) {
        let idx = self
            .selected
            .map_or(0, |i| i + 1)
            .min(self.routine.itens.len());
        let name = self
            .scripts
            .first()
            .cloned()
            .unwrap_or_else(|| "principal".into());
        self.routine.itens.insert(
            idx,
            RoutineItem::Script {
                script: name,
                vezes: 1,
            },
        );
        self.selected = Some(idx);
        self.persist(cx);
    }

    fn add_wait(&mut self, cx: &mut Context<Self>) {
        let idx = self
            .selected
            .map_or(0, |i| i + 1)
            .min(self.routine.itens.len());
        self.routine.itens.insert(
            idx,
            RoutineItem::Wait {
                segundos: 60.0,
                durante: vec![],
            },
        );
        self.selected = Some(idx);
        self.persist(cx);
    }

    fn duplicate_item(&mut self, cx: &mut Context<Self>) {
        let Some(idx) = self.selected else {
            return;
        };
        let Some(item) = self.routine.itens.get(idx).cloned() else {
            return;
        };
        self.routine.itens.insert(idx + 1, item);
        self.selected = Some(idx + 1);
        self.persist(cx);
    }

    fn move_item(&mut self, delta: isize, cx: &mut Context<Self>) {
        let Some(idx) = self.selected else {
            return;
        };
        let target = idx.saturating_add_signed(delta);
        if target >= self.routine.itens.len() || target == idx {
            return;
        }
        self.routine.itens.swap(idx, target);
        self.selected = Some(target);
        self.persist(cx);
    }
}

impl Render for RotinasPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let model = cx.global::<GlobalAppModel>().0.clone();
        let (pal, parado, game_seq, fin_seq) = {
            let m = model.read(cx);
            (
                AppPalette::for_tema(m.tema()),
                !m.run_status.running,
                m.game_changed_seq,
                m.last_finished_seq,
            )
        };

        if game_seq != self.last_game_seq || fin_seq != self.last_finished_seq {
            self.last_game_seq = game_seq;
            self.last_finished_seq = fin_seq;
            self.load_all(window, cx);
        }

        let vp_w = window.viewport_size().width;
        let act_col_w = if vp_w < px(860.0) {
            px(180.0)
        } else {
            px(220.0)
        };
        let can_start = parado && self.problemas.is_empty() && !self.routine.itens.is_empty();

        let header = div()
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
            .flex_wrap()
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
                    .child(styled_input(&self.voltas_input, pal)),
            )
            .child(
                div()
                    .font_weight(gpui_kit::FontWeight::SEMIBOLD)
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
                    .child(styled_input(&self.pausa_input, pal)),
            )
            .child(
                div()
                    .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                    .text_color(pal.texto)
                    .child("s"),
            );

        let mut table_card = div()
            .bg(pal.cartao)
            .border_1()
            .border_color(pal.borda)
            .flex()
            .flex_col();

        if self.routine.itens.is_empty() {
            table_card = table_card.child(
                div()
                    .p(px(18.0))
                    .text_size(px(13.0))
                    .text_color(pal.mudo)
                    .child("Rotina vazia. Adicione um script ou uma espera."),
            );
        } else {
            let mut inner_tbl = div().w_full().flex().flex_col().child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.0))
                    .px(px(14.0))
                    .py(px(8.0))
                    .text_size(px(11.0))
                    .font_weight(gpui_kit::FontWeight::MEDIUM)
                    .text_color(pal.mudo)
                    .child(div().w(px(32.0)).flex_shrink_0().child("#"))
                    .child(div().w(act_col_w).flex_shrink_0().child("Ação"))
                    .child(div().flex_1().min_w_0().child("Repetição / duração"))
                    .child(div().w(px(36.0)).flex_shrink_0()),
            );

            for (idx, item) in self.routine.itens.iter().enumerate() {
                let is_sel = self.selected == Some(idx);
                let mut tr = div()
                    .id(("rot-row", idx))
                    .relative()
                    .flex()
                    .items_center()
                    .gap(px(12.0))
                    .px(px(14.0))
                    .py(px(9.0))
                    .border_t_1()
                    .border_color(pal.linha)
                    .cursor(CursorStyle::PointingHand)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.selected = Some(idx);
                        this.menu_row = None;
                        this.dur_row = None;
                        this.script_drop_row = None;
                        cx.notify();
                    }));
                if is_sel {
                    tr = tr.bg(pal.campo).child(left_accent_stripe(pal));
                }

                let (col_action, col_when) =
                    match item {
                        RoutineItem::Script { script, vezes } => {
                            let drop_open = self.script_drop_row == Some(idx);
                            let mut sel_box = div().relative().w(act_col_w).flex_shrink_0().child(
                                div()
                                    .id(("rot-sc-btn", idx))
                                    .bg(pal.campo)
                                    .border_1()
                                    .border_color(pal.borda)
                                    .px(px(10.0))
                                    .py(px(5.0))
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .gap(px(6.0))
                                    .text_size(px(12.5))
                                    .text_color(pal.texto)
                                    .cursor(CursorStyle::PointingHand)
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        cx.stop_propagation();
                                        if parado {
                                            this.selected = Some(idx);
                                            this.script_drop_row =
                                                if drop_open { None } else { Some(idx) };
                                            this.dur_row = None;
                                            this.menu_row = None;
                                            cx.notify();
                                        }
                                    }))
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
                                    ),
                            );
                            if drop_open {
                                let mut menu = div()
                                    .w(act_col_w)
                                    .max_h(px(240.0))
                                    .overflow_y_scrollbar()
                                    .bg(pal.cartao)
                                    .border_1()
                                    .border_color(pal.borda)
                                    .flex()
                                    .flex_col();
                                for (si, sn) in self.scripts.iter().enumerate() {
                                    let sn_c = sn.clone();
                                    menu = menu.child(
                                        div()
                                            .id(("rot-sc-opt", idx * 100 + si))
                                            .px(px(10.0))
                                            .py(px(6.0))
                                            .text_size(px(12.5))
                                            .text_color(pal.texto)
                                            .cursor(CursorStyle::PointingHand)
                                            .hover(move |s| s.bg(pal.botao))
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                cx.stop_propagation();
                                                this.script_drop_row = None;
                                                if let Some(RoutineItem::Script {
                                                    script: sc,
                                                    ..
                                                }) = this.routine.itens.get_mut(idx)
                                                {
                                                    *sc = sn_c.clone();
                                                }
                                                this.persist(cx);
                                            }))
                                            .child(sn.clone()),
                                    );
                                }
                                sel_box =
                                    sel_box.child(
                                        div().absolute().top_full().left_0().mt(px(4.0)).child(
                                            deferred_dropdown(false, menu.into_any_element()),
                                        ),
                                    );
                            }

                            let v = *vezes;
                            let when_box = div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_wrap()
                                .items_center()
                                .gap(px(6.0))
                                .child(
                                    btn(
                                        ("rot-v-dec", idx),
                                        "-",
                                        BtnVariant::Default,
                                        BtnSize::Small,
                                        !parado || v <= 1,
                                        pal,
                                    )
                                    .on_click(cx.listener(
                                        move |this, _, _, cx| {
                                            cx.stop_propagation();
                                            if let Some(RoutineItem::Script { vezes: vz, .. }) =
                                                this.routine.itens.get_mut(idx)
                                            {
                                                *vz = (*vz - 1).max(1);
                                            }
                                            this.persist(cx);
                                        },
                                    )),
                                )
                                .child(
                                    div()
                                        .min_w(px(28.0))
                                        .text_center()
                                        .text_color(pal.texto)
                                        .child(format!("{v}×")),
                                )
                                .child(
                                    btn(
                                        ("rot-v-inc", idx),
                                        "+",
                                        BtnVariant::Default,
                                        BtnSize::Small,
                                        !parado,
                                        pal,
                                    )
                                    .on_click(cx.listener(
                                        move |this, _, _, cx| {
                                            cx.stop_propagation();
                                            if let Some(RoutineItem::Script { vezes: vz, .. }) =
                                                this.routine.itens.get_mut(idx)
                                            {
                                                *vz += 1;
                                            }
                                            this.persist(cx);
                                        },
                                    )),
                                )
                                .into_any_element();

                            (sel_box.into_any_element(), when_box)
                        }
                        RoutineItem::Wait { segundos, durante } => {
                            let act = div()
                                .w(act_col_w)
                                .flex_shrink_0()
                                .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                .text_color(pal.texto)
                                .child("espera")
                                .into_any_element();

                            let dur_open = self.dur_row == Some(idx);
                            let mut dur_box = div().relative().child(
                                btn(
                                    ("rot-dur-btn", idx),
                                    format!("{} ▾", resumo_durante(durante)),
                                    BtnVariant::Default,
                                    BtnSize::Small,
                                    !parado,
                                    pal,
                                )
                                .on_click(cx.listener(
                                    move |this, _, _, cx| {
                                        cx.stop_propagation();
                                        this.selected = Some(idx);
                                        this.dur_row = if dur_open { None } else { Some(idx) };
                                        this.menu_row = None;
                                        this.script_drop_row = None;
                                        cx.notify();
                                    },
                                )),
                            );
                            if dur_open {
                                let mut pop = div()
                                    .min_w(px(180.0))
                                    .max_h(px(240.0))
                                    .overflow_y_scrollbar()
                                    .bg(pal.cartao)
                                    .border_1()
                                    .border_color(pal.borda)
                                    .p(px(6.0))
                                    .flex()
                                    .flex_col()
                                    .gap(px(4.0));
                                if self.scripts.is_empty() {
                                    pop = pop.child(
                                        div()
                                            .p(px(6.0))
                                            .text_size(px(12.0))
                                            .text_color(pal.mudo)
                                            .child("Nenhum script ainda."),
                                    );
                                } else {
                                    for (si, sn) in self.scripts.iter().enumerate() {
                                        let checked = durante.contains(sn);
                                        let sn_c = sn.clone();
                                        pop = pop.child(
                                            div()
                                                .id(("rot-dur-opt", idx * 100 + si))
                                                .flex()
                                                .items_center()
                                                .gap(px(8.0))
                                                .px(px(8.0))
                                                .py(px(4.0))
                                                .text_size(px(12.0))
                                                .text_color(pal.texto)
                                                .cursor(CursorStyle::PointingHand)
                                                .hover(move |s| s.bg(pal.botao))
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    cx.stop_propagation();
                                                    if let Some(RoutineItem::Wait {
                                                        durante: d,
                                                        ..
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
                                                .child(if checked { "☑" } else { "☐" })
                                                .child(sn.clone()),
                                        );
                                    }
                                }
                                dur_box =
                                    dur_box.child(
                                        div().absolute().top_full().left_0().mt(px(4.0)).child(
                                            deferred_dropdown(false, pop.into_any_element()),
                                        ),
                                    );
                            }

                            let sec_val = *segundos;
                            let when_box = div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_wrap()
                                .items_center()
                                .gap(px(6.0))
                                .child(
                                    btn(
                                        ("rot-s-dec", idx),
                                        "-10s",
                                        BtnVariant::Default,
                                        BtnSize::Small,
                                        !parado || sec_val <= 10.0,
                                        pal,
                                    )
                                    .on_click(cx.listener(
                                        move |this, _, _, cx| {
                                            cx.stop_propagation();
                                            if let Some(RoutineItem::Wait { segundos: s, .. }) =
                                                this.routine.itens.get_mut(idx)
                                            {
                                                *s = (*s - 10.0).max(1.0);
                                            }
                                            this.persist(cx);
                                        },
                                    )),
                                )
                                .child(
                                    div()
                                        .min_w(px(46.0))
                                        .text_center()
                                        .text_color(pal.texto)
                                        .child(format!("{} s", sec_val.round() as i64)),
                                )
                                .child(
                                    btn(
                                        ("rot-s-inc", idx),
                                        "+10s",
                                        BtnVariant::Default,
                                        BtnSize::Small,
                                        !parado,
                                        pal,
                                    )
                                    .on_click(cx.listener(
                                        move |this, _, _, cx| {
                                            cx.stop_propagation();
                                            if let Some(RoutineItem::Wait { segundos: s, .. }) =
                                                this.routine.itens.get_mut(idx)
                                            {
                                                *s += 10.0;
                                            }
                                            this.persist(cx);
                                        },
                                    )),
                                )
                                .child(
                                    div()
                                        .text_size(px(12.0))
                                        .text_color(pal.mudo)
                                        .ml(px(6.0))
                                        .child("durante:"),
                                )
                                .child(dur_box)
                                .into_any_element();

                            (act, when_box)
                        }
                        RoutineItem::WaitButton {
                            botao,
                            timeout,
                            ate,
                        } => {
                            let act = div()
                                .w(act_col_w)
                                .flex_shrink_0()
                                .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                .text_color(pal.texto)
                                .child(format!("espera o botão [{botao}]"))
                                .into_any_element();
                            let when_box = div()
                                .flex_1()
                                .min_w_0()
                                .text_size(px(12.0))
                                .text_color(pal.mudo)
                                .child(format!(
                                    "até {} s · {}",
                                    timeout.round() as i64,
                                    if ate == "sumir" { "sumir" } else { "aparecer" }
                                ))
                                .into_any_element();
                            (act, when_box)
                        }
                    };

                let menu_open = self.menu_row == Some(idx);
                let mut more_cell = div()
                    .relative()
                    .w(px(36.0))
                    .flex_shrink_0()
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
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.selected = Some(idx);
                            this.menu_row = if menu_open { None } else { Some(idx) };
                            this.dur_row = None;
                            this.script_drop_row = None;
                            cx.notify();
                        })),
                    );
                if menu_open {
                    let menu = div()
                        .w(px(140.0))
                        .bg(pal.cartao)
                        .border_1()
                        .border_color(pal.borda)
                        .child(
                            div()
                                .id(("rot-rm", idx))
                                .px(px(12.0))
                                .py(px(8.0))
                                .text_size(px(12.5))
                                .text_color(pal.perigo_texto)
                                .cursor(CursorStyle::PointingHand)
                                .hover(move |s| s.bg(pal.botao))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    cx.stop_propagation();
                                    this.menu_row = None;
                                    if idx < this.routine.itens.len() {
                                        this.routine.itens.remove(idx);
                                        this.selected = if this.routine.itens.is_empty() {
                                            None
                                        } else {
                                            Some(idx.min(this.routine.itens.len() - 1))
                                        };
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
                            .child(deferred_dropdown(true, menu.into_any_element())),
                    );
                }

                tr = tr
                    .child(
                        div()
                            .w(px(32.0))
                            .flex_shrink_0()
                            .text_size(px(12.0))
                            .text_color(pal.mudo)
                            .child(format!("{}", idx + 1)),
                    )
                    .child(col_action)
                    .child(col_when)
                    .child(more_cell);
                inner_tbl = inner_tbl.child(tr);
            }
            table_card = table_card.child(div().w_full().overflow_x_scrollbar().child(inner_tbl));
        }

        let sel_idx = self.selected;
        let can_up = parado && sel_idx.is_some_and(|i| i > 0);
        let can_down = parado && sel_idx.is_some_and(|i| i + 1 < self.routine.itens.len());

        let toolbar = div()
            .flex()
            .flex_wrap()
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
                .on_click(cx.listener(|this, _, _, cx| this.add_script(cx))),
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
                .on_click(cx.listener(|this, _, _, cx| this.add_wait(cx))),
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
                .on_click(cx.listener(|this, _, _, cx| this.duplicate_item(cx))),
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
                .on_click(cx.listener(|this, _, _, cx| this.move_item(-1, cx))),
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
                .on_click(cx.listener(|this, _, _, cx| this.move_item(1, cx))),
            );

        let (prev_lines, prev_resumo) = collapse_previa(&self.previa, self.routine.voltas);
        let mut previa_card = card_box(pal).child(
            div()
                .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                .text_color(pal.texto)
                .child("O que vai acontecer"),
        );
        if prev_lines.is_empty() {
            previa_card = previa_card.child(
                div()
                    .text_size(px(12.5))
                    .text_color(pal.mudo)
                    .child("Nada a mostrar ainda."),
            );
        } else {
            let mut list = div()
                .max_h(px(260.0))
                .overflow_y_scrollbar()
                .flex()
                .flex_col()
                .gap(px(4.0));
            for (t, desc) in prev_lines {
                list = list.child(
                    div()
                        .flex()
                        .gap(px(8.0))
                        .text_size(px(12.5))
                        .child(
                            div()
                                .flex_shrink_0()
                                .font_family("Consolas")
                                .text_color(pal.mudo)
                                .child(fmt_mm_ss(t)),
                        )
                        .child(div().flex_1().min_w_0().text_color(pal.suave).child(desc)),
                );
            }
            if let Some(res) = prev_resumo {
                list = list.child(
                    div()
                        .mt(px(6.0))
                        .pt(px(8.0))
                        .border_t_1()
                        .border_color(pal.linha)
                        .text_size(px(12.0))
                        .text_color(pal.mudo)
                        .child(res),
                );
            }
            previa_card = previa_card.child(list);
        }

        let mut page = div()
            .w_full()
            .min_w_0()
            .px(page_pad_x(vp_w))
            .py(px(28.0))
            .flex()
            .flex_col()
            .gap(px(16.0))
            .on_mouse_down(
                gpui_kit::MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    if this.menu_row.is_some()
                        || this.dur_row.is_some()
                        || this.script_drop_row.is_some()
                    {
                        this.menu_row = None;
                        this.dur_row = None;
                        this.script_drop_row = None;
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
                    .text_size(px(12.5))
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
        });
        data.itens.push(RoutineItem::Wait {
            segundos: 30.0,
            durante: vec!["buff".into()],
        });
        data.itens.push(RoutineItem::WaitButton {
            botao: "ok".into(),
            timeout: 15.0,
            ate: "sumir".into(),
        });

        let map = data.to_map();
        let back = RoutineData::from_map(map);
        assert_eq!(back.voltas, 3);
        assert_eq!(back.itens.len(), 3);
    }
}
