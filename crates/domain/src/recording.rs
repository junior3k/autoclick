//! Recording engine and recording event editor (pure domain logic).

use crate::py::{as_f64, fmt_g, py_str, round_n, round_ties_even, truthy};
use crate::rules::Anchor;
use crate::vision_types::Region;
use serde_json::{Map, Value, json};
use std::collections::BTreeSet;

pub type Event = Value;

pub const ON_TIMEOUT_OPTIONS: [&str; 3] = ["avisar", "parar", "pular"];
pub const LONG_WAIT_SEC: f64 = 5.0;
pub const DEFAULT_OPPOSITES: &str = "W↔S, A↔D, Cima↔Baixo, Esquerda↔Direita";
const WHEEL_MERGE_WINDOW_SEC: f64 = 0.35;

pub trait RecordingInput {
    fn now(&mut self) -> f64;
    fn sleep(&mut self, seconds: f64);
    fn stop_requested(&mut self) -> bool;
    fn mouse_button_down(&mut self, right: bool) -> bool;
    fn cursor_pos(&mut self) -> (i64, i64);
    fn window_title_at(&mut self, x: i64, y: i64) -> Option<String>;
    fn active_window_title(&mut self) -> Option<String>;
    fn window_rect(&mut self, title: Option<&str>) -> Option<Region>;
    fn poll_keys(&mut self, now: f64) -> Vec<(bool, i64)>;
    fn pressed_keys(&mut self) -> Vec<i64>;
    fn key_name(&mut self, vk: i64) -> String;
    fn identify_button(&mut self, x: i64, y: i64) -> Option<String>;
    fn anchor(&mut self, name: &str) -> Option<Anchor>;
    fn stop_modifiers(&mut self) -> BTreeSet<i64>;
    fn screen_size(&mut self) -> Value;
    fn created_iso(&mut self) -> String;
    fn log(&mut self, text: &str);
    fn live_event(&mut self, _line: &str) {}
    fn recording_started(&mut self, _t0: f64) {}
    fn sound(&mut self, event: &str);
    fn mouse_hook_start(&mut self) -> bool {
        true
    }
    fn exact_click(&mut self, _right: bool, _down: bool) -> Option<(i64, i64)> {
        None
    }
    fn poll_wheel(&mut self) -> Vec<(i64, i64, i64)> {
        vec![]
    }
    fn mouse_hook_stop(&mut self) {}
}

#[derive(Clone, Debug)]
pub struct RecordParams {
    pub arquivo: String,
    pub pasta: String,
    pub n_pngs: usize,
    pub ancora: Option<String>,
    pub ancora_existe: bool,
    pub monitor: i64,
    pub duracao: f64,
    pub atraso: f64,
    pub limiar_arrasto: i64,
    pub janela: Option<String>,
    pub teclado: bool,
    pub roda: bool,
    pub nome_parar: String,
}

impl Default for RecordParams {
    fn default() -> Self {
        Self {
            arquivo: "gravacao.json".into(),
            pasta: "botoes".into(),
            n_pngs: 0,
            ancora: None,
            ancora_existe: false,
            monitor: 1,
            duracao: 0.0,
            atraso: 0.0,
            limiar_arrasto: 12,
            janela: None,
            teclado: true,
            roda: true,
            nome_parar: "F9".into(),
        }
    }
}

#[must_use]
pub fn format_mmss_ms(t: f64) -> String {
    format!("{:02}:{:06.3}", (t / 60.0).floor() as i64, t % 60.0)
}

fn frac(x: i64, y: i64, rect: Option<Region>) -> Option<(f64, f64)> {
    let r = rect?;
    if r.2 <= 0 || r.3 <= 0 {
        return None;
    }
    Some((
        round_n((x - r.0) as f64 / r.2 as f64, 5),
        round_n((y - r.1) as f64 / r.3 as f64, 5),
    ))
}

struct OpenButton {
    t: f64,
    x: i64,
    y: i64,
    botao: Option<String>,
    rect: Option<Region>,
}

fn is_wheel(ev: &Value) -> bool {
    ev["tipo"] == "roda"
}

fn is_pointer(ev: &Value) -> bool {
    ev["tipo"] != "tecla" && !is_wheel(ev)
}

fn ev_f(v: &Value, k: &str) -> f64 {
    v.get(k).and_then(as_f64).unwrap_or(0.0)
}

pub fn record_session(p: &RecordParams, e: &mut dyn RecordingInput) -> Map<String, Value> {
    if p.n_pngs > 0 {
        e.log(&format!(
            "Identificando os botões da pasta '{}' ({} imagem(ns)) para dar nome aos cliques.",
            p.pasta, p.n_pngs
        ));
    } else {
        e.log(&format!(
            "Aviso: sem imagens em '{}'; os cliques serão gravados sem nome de botão.",
            p.pasta
        ));
    }
    if let Some(a) = &p.ancora
        && !p.ancora_existe
    {
        e.log(&format!(
            "Aviso: não há '{a}.png' em '{}'; os arrastos não terão âncora.",
            p.pasta
        ));
    }
    let mut cancelled = false;
    for i in (1..=(p.atraso as i64)).rev() {
        if e.stop_requested() {
            cancelled = true;
            break;
        }
        e.log(&format!("Começando em {i}..."));
        e.sound("tique");
        e.sleep(1.0);
    }

    let mut title = p.janela.clone();
    let mut last_rect = e.window_rect(title.as_deref());
    let mut events: Vec<Value> = vec![];
    let mut open_btns: [Option<OpenButton>; 2] = [None, None];
    let mut open_wheel: Option<(usize, f64, i64)> = None;
    let t0;
    let total_dur;

    if cancelled || e.stop_requested() {
        total_dur = 0.0;
    } else {
        e.log(&format!(
            "● GRAVANDO. Jogue normalmente. Aperte {} para parar.{}",
            p.nome_parar,
            if p.teclado {
                " (teclas também são gravadas)"
            } else {
                ""
            }
        ));
        e.sound("gravar_inicio");
        t0 = e.now();
        e.recording_started(t0);
        if !e.mouse_hook_start() && p.roda {
            e.log("Aviso: não consegui ouvir a roda do mouse; o scroll não será gravado.");
        }

        let mark = |e: &mut dyn RecordingInput, t: f64, txt: &str| {
            e.log(&format!("[{}] {txt}", format_mmss_ms(t)));
            e.live_event(&format!("{}  {txt}", format_mmss_ms(t)));
        };

        loop {
            let now = e.now();
            if e.stop_requested() || (p.duracao != 0.0 && now - t0 > p.duracao) {
                break;
            }
            for (idx, name) in [(0usize, "esquerdo"), (1, "direito")] {
                let down = e.mouse_button_down(idx == 1);
                if down && open_btns[idx].is_none() {
                    let (x, y) = e
                        .exact_click(idx == 1, true)
                        .unwrap_or_else(|| e.cursor_pos());
                    if title.is_none() {
                        title = e.window_title_at(x, y).filter(|t| !t.is_empty());
                        if let Some(t) = &title {
                            e.log(&format!(
                                "Janela detectada: '{t}' (para outra, use --janela)."
                            ));
                        }
                    }
                    let rect = e.window_rect(title.as_deref());
                    open_btns[idx] = Some(OpenButton {
                        t: now - t0,
                        x,
                        y,
                        botao: e.identify_button(x, y),
                        rect,
                    });
                } else if !down && let Some(a) = open_btns[idx].take() {
                    let (x2, y2) = e
                        .exact_click(idx == 1, false)
                        .unwrap_or_else(|| e.cursor_pos());
                    let rect_end = e.window_rect(title.as_deref());
                    last_rect = rect_end.or(a.rect).or(last_rect);
                    let dur = (now - t0) - a.t;
                    let is_drag =
                        (((x2 - a.x) as f64).hypot((y2 - a.y) as f64)) >= p.limiar_arrasto as f64;
                    let kind = if is_drag { "arrasto" } else { "clique" };
                    let mut ev = Map::new();
                    ev.insert("t".into(), json!(round_n(a.t, 3)));
                    ev.insert("tipo".into(), json!(kind));
                    ev.insert("mouse".into(), json!(name));
                    ev.insert("x".into(), json!(a.x));
                    ev.insert("y".into(), json!(a.y));
                    ev.insert("x2".into(), json!(x2));
                    ev.insert("y2".into(), json!(y2));
                    ev.insert("duracao".into(), json!(round_n(dur, 3)));
                    ev.insert("botao".into(), json!(a.botao));
                    if let Some((fx, fy)) = frac(a.x, a.y, a.rect) {
                        ev.insert("fx".into(), json!(fx));
                        ev.insert("fy".into(), json!(fy));
                    }
                    if let Some((fx, fy)) = frac(x2, y2, rect_end) {
                        ev.insert("fx2".into(), json!(fx));
                        ev.insert("fy2".into(), json!(fy));
                    }
                    if let (Some(anc), true) = (&p.ancora, is_drag) {
                        match e.anchor(anc) {
                            Some(c) if now - c.4 <= 20.0 && c.2 > 0.0 && c.3 > 0.0 => {
                                ev.insert(
                                    "ancora".into(),
                                    json!({
                                        "nome": anc,
                                        "dx": round_ties_even((x2 as f64 - c.0) / c.2),
                                        "dy": round_ties_even((y2 as f64 - c.1) / c.3),
                                    }),
                                );
                            }
                            _ => e.log(&format!(
                                "  Aviso: a âncora '{anc}' não estava visível; este arrasto fica sem âncora."
                            )),
                        }
                    }
                    events.push(Value::Object(ev));
                    let suf = a
                        .botao
                        .as_ref()
                        .filter(|b| !b.is_empty())
                        .map_or(String::new(), |b| format!("  [{b}]"));
                    if is_drag {
                        mark(
                            e,
                            a.t,
                            &format!(
                                "arrasto {name} ({},{}) -> ({x2},{y2}) em {dur:.2}s{suf}",
                                a.x, a.y
                            ),
                        );
                    } else {
                        mark(e, a.t, &format!("clique {name} em ({},{}){suf}", a.x, a.y));
                    }
                }
            }
            if p.roda {
                for (steps, x, y) in e.poll_wheel() {
                    if steps == 0 {
                        continue;
                    }
                    if title.is_none() {
                        title = e.window_title_at(x, y).filter(|t| !t.is_empty());
                    }
                    let t_ev = now - t0;
                    let side = steps.signum();
                    let arrow = if side > 0 { "↑" } else { "↓" };
                    match open_wheel {
                        Some((i, last_t, s))
                            if s == side && t_ev - last_t <= WHEEL_MERGE_WINDOW_SEC =>
                        {
                            let new_steps = events[i]["passos"].as_i64().unwrap_or(0) + steps;
                            let start_t = ev_f(&events[i], "t");
                            events[i]["passos"] = json!(new_steps);
                            events[i]["duracao"] = json!(round_n(t_ev - start_t, 3));
                            open_wheel = Some((i, t_ev, s));
                        }
                        _ => {
                            let rect = e.window_rect(title.as_deref());
                            last_rect = rect.or(last_rect);
                            let mut ev = Map::new();
                            ev.insert("t".into(), json!(round_n(t_ev, 3)));
                            ev.insert("tipo".into(), json!("roda"));
                            ev.insert("passos".into(), json!(steps));
                            ev.insert("x".into(), json!(x));
                            ev.insert("y".into(), json!(y));
                            ev.insert("duracao".into(), json!(0.0));
                            if let Some((fx, fy)) = frac(x, y, rect) {
                                ev.insert("fx".into(), json!(fx));
                                ev.insert("fy".into(), json!(fy));
                            }
                            events.push(Value::Object(ev));
                            open_wheel = Some((events.len() - 1, t_ev, side));
                        }
                    }
                    mark(
                        e,
                        t_ev,
                        &format!("roda {arrow} ×{} em ({x},{y})", steps.abs()),
                    );
                }
            }
            if p.teclado {
                for (down, vk) in e.poll_keys(now) {
                    if title.is_none() {
                        title = e.active_window_title().filter(|t| !t.is_empty());
                    }
                    let t_ev = now - t0;
                    let name = e.key_name(vk);
                    let state = if down { "baixo" } else { "cima" };
                    events.push(json!({
                        "t": round_n(t_ev, 3),
                        "tipo": "tecla",
                        "tecla": name,
                        "vk": vk,
                        "estado": state,
                    }));
                    let arrow = if down { "↓" } else { "↑" };
                    mark(e, t_ev, &format!("tecla {name} {arrow}"));
                }
            }
            e.sleep(0.005);
        }

        e.mouse_hook_stop();
        total_dur = e.now() - t0;

        if p.teclado {
            let t_end = round_n(total_dur, 3);
            for vk in e.pressed_keys() {
                let name = e.key_name(vk);
                events.push(json!({
                    "t": t_end,
                    "tipo": "tecla",
                    "tecla": name,
                    "vk": vk,
                    "estado": "cima",
                }));
            }
        }
        e.sound("gravar_fim");
    }

    let mods = e.stop_modifiers();
    if !mods.is_empty() {
        events.retain(|ev| {
            let is_key = ev["tipo"] == "tecla";
            let vk = ev["vk"].as_i64().unwrap_or(-1);
            !(is_key && mods.contains(&vk) && ev_f(ev, "t") >= total_dur - 1.5)
        });
    }
    events.sort_by(|a, b| ev_f(a, "t").total_cmp(&ev_f(b, "t")));
    let last_t = events.last().map_or(0.0, |ev| ev_f(ev, "t"));
    let tail = round_n((total_dur - last_t).max(0.0), 3);

    let mut data = Map::new();
    data.insert("versao".into(), json!(2));
    data.insert("criado".into(), json!(e.created_iso()));
    data.insert("monitor".into(), json!(p.monitor));
    data.insert(
        "janela".into(),
        json!({
            "titulo": title,
            "rect": last_rect.map(|r| vec![r.0, r.1, r.2, r.3]),
        }),
    );
    data.insert("tela".into(), e.screen_size());
    data.insert(
        "duracao_total".into(),
        json!(round_n(total_dur.max(last_t), 3)),
    );
    data.insert("cauda".into(), json!(tail));
    data.insert("eventos".into(), Value::Array(events.clone()));

    let n_mouse = events.iter().filter(|ev| is_pointer(ev)).count();
    let n_wheel = events.iter().filter(|ev| is_wheel(ev)).count();
    let n_keys = events.len() - n_mouse - n_wheel;
    let unnamed = events
        .iter()
        .filter(|ev| is_pointer(ev) && ev["botao"].as_str().is_none_or(str::is_empty))
        .count();
    let win_txt = match &title {
        Some(t) => format!(" Janela: '{t}'."),
        None => " Sem janela identificada.".to_string(),
    };
    let wheel_txt = if n_wheel > 0 {
        format!(", {n_wheel} rolagem(ns) da roda")
    } else {
        String::new()
    };
    e.log(&format!(
        "\nGravação salva em '{}': {n_mouse} clique(s)/arrasto(s) ({unnamed} sem nome de botão){wheel_txt} e {n_keys} evento(s) de tecla.{win_txt}",
        p.arquivo
    ));
    for line in summarize_recorded_keys(&events, total_dur) {
        e.log(&line);
    }
    data
}

#[must_use]
pub fn summarize_recorded_keys(events: &[Value], total_sec: f64) -> Vec<String> {
    let mut by_key: Vec<(String, Vec<f64>)> = vec![];
    for ev in events {
        if ev["tipo"] == "tecla" && ev["estado"] == "baixo" {
            let name = py_str(ev.get("tecla"));
            match by_key.iter_mut().find(|(n, _)| n == &name) {
                Some((_, ts)) => ts.push(ev_f(ev, "t")),
                None => by_key.push((name, vec![ev_f(ev, "t")])),
            }
        }
    }
    let n_mouse = events.iter().filter(|ev| is_pointer(ev)).count();
    let n_keys: usize = by_key.iter().map(|(_, v)| v.len()).sum();
    let mut lines = vec![format!(
        "\nConferência: gravação de {} | {n_mouse} clique(s)/arrasto(s) | {n_keys} tecla(s) apertada(s)",
        format_mmss_ms(total_sec)
    )];
    by_key.sort_by(|a, b| a.1[0].total_cmp(&b.1[0]));
    for (name, ts) in &by_key {
        let mut preview: String = ts
            .iter()
            .take(6)
            .map(|t| format_mmss_ms(*t))
            .collect::<Vec<_>>()
            .join(", ");
        if ts.len() > 6 {
            use std::fmt::Write as _;
            let _ = write!(preview, " … (+{})", ts.len() - 6);
        }
        lines.push(format!("  {name}: {}× em {preview}", ts.len()));
    }
    lines
}

pub fn merge_rules_from_events(
    events: &[Value],
    existing: Map<String, Value>,
    config_display: &str,
    overwrite: bool,
    window: Option<&str>,
) -> (Map<String, Value>, Vec<String>) {
    let mut current = existing;
    let mut new_rules: Vec<(String, Value)> = vec![];
    let (mut unnamed, mut has_win, mut has_fixed) = (0, false, false);
    let pos = |n: &[(String, Value)], k: &str| n.iter().position(|(a, _)| a == k);
    for ev in events {
        if ev["tipo"] == "tecla" || is_wheel(ev) {
            continue;
        }
        let Some(label) = ev["botao"].as_str().filter(|s| !s.is_empty()) else {
            unnamed += 1;
            continue;
        };
        if ev["tipo"] == "arrasto" {
            let dest = if let Some(a) = ev.get("ancora").filter(|a| a.is_object()) {
                let name = py_str(a.get("nome"));
                if pos(&new_rules, &name).is_none() {
                    new_rules.push((name.clone(), json!({"acao": "ancora"})));
                }
                json!({"ancora": a["nome"], "offset": [a["dx"], a["dy"]]})
            } else if ev.get("fx2").is_some() && ev.get("fy2").is_some() {
                has_win = true;
                json!({"janela": [ev["fx2"], ev["fy2"]]})
            } else {
                has_fixed = true;
                json!([ev["x2"], ev["y2"]])
            };
            let rule = json!({"acao": "arrastar", "destino": dest, "vezes": 1});
            match pos(&new_rules, label) {
                Some(i) => new_rules[i].1 = rule,
                None => new_rules.push((label.to_string(), rule)),
            }
        } else if pos(&new_rules, label).is_none() {
            new_rules.push((label.to_string(), json!({"acao": "clicar"})));
        }
    }
    let (mut written, mut kept) = (vec![], vec![]);
    for (label, rule) in new_rules {
        if current.contains_key(&label) && !overwrite {
            kept.push(label);
            continue;
        }
        current.insert(label.clone(), rule);
        written.push(label);
    }
    if let (Some(j), true) = (window.filter(|j| !j.is_empty()), has_win)
        && !current.contains_key("_janela")
    {
        current.insert("_janela".into(), json!(j));
    }
    let mut lines = vec![format!(
        "Regras em '{config_display}': {} gravada(s){}.",
        written.len(),
        if written.is_empty() {
            String::new()
        } else {
            format!(" ({})", written.join(", "))
        }
    )];
    if !kept.is_empty() {
        lines.push(format!(
            "  Já existiam e foram mantidas: {} (use --sobrescrever para trocar).",
            kept.join(", ")
        ));
    }
    if unnamed > 0 {
        lines.push(format!(
            "  {unnamed} evento(s) sem nome de botão não geraram regra (o clique não foi sobre nenhum PNG da pasta)."
        ));
    }
    if has_fixed {
        lines.push("  Aviso: há destino(s) em coordenada FIXA de tela (a janela não foi identificada); grave de novo com --janela para o destino acompanhar a janela.".into());
    }
    if has_win {
        let j = window
            .filter(|j| !j.is_empty())
            .map_or("\"Título\"".to_string(), |j| format!("\"{j}\""));
        lines.push(format!(
            "  Destino(s) relativos à janela: rode o programa com --janela {j} (ou use \"_janela\" no json)."
        ));
    }
    (current, lines)
}

// ------------------------------------------------------------------ //
// Editor operations
// ------------------------------------------------------------------ //

fn event_t(e: &Event) -> f64 {
    e.get("t").and_then(as_f64).unwrap_or(0.0)
}

fn set_event_t(e: &mut Event, t: f64) {
    if let Some(o) = e.as_object_mut() {
        o.insert("t".into(), json!(round_n(t, 4)));
    }
}

fn field_str(e: &Event, k: &str) -> String {
    e.get(k)
        .map_or_else(|| "?".to_string(), |v| py_str(Some(v)))
}

#[must_use]
pub fn describe_event(ev: &Event) -> (String, String) {
    let kind = ev
        .get("tipo")
        .map_or_else(|| "?".to_string(), |v| py_str(Some(v)));
    let btn = match ev.get("botao") {
        Some(b) if truthy(b) => format!(" [{}]", py_str(Some(b))),
        _ => String::new(),
    };
    match kind.as_str() {
        "clique" => {
            let side = if ev.get("mouse").and_then(Value::as_str) == Some("direito") {
                "direito"
            } else {
                "esquerdo"
            };
            (
                "Clique".into(),
                format!(
                    "{side} em ({}, {}){btn}",
                    field_str(ev, "x"),
                    field_str(ev, "y")
                ),
            )
        }
        "arrasto" => (
            "Arrasto".into(),
            format!(
                "({}, {}) até ({}, {}){btn}",
                field_str(ev, "x"),
                field_str(ev, "y"),
                field_str(ev, "x2"),
                field_str(ev, "y2")
            ),
        ),
        "roda" => {
            let steps = ev.get("passos").and_then(as_f64).unwrap_or(0.0) as i64;
            let arrow = if steps < 0 {
                "↓ para baixo"
            } else {
                "↑ para cima"
            };
            (
                "Roda".into(),
                format!(
                    "{arrow} ×{} em ({}, {})",
                    steps.abs(),
                    field_str(ev, "x"),
                    field_str(ev, "y")
                ),
            )
        }
        "tecla" => {
            let name = ev
                .get("tecla")
                .or_else(|| ev.get("vk"))
                .map_or_else(|| "?".to_string(), |v| py_str(Some(v)));
            let arrow = if ev.get("estado").and_then(Value::as_str) == Some("baixo") {
                "↓"
            } else {
                "↑"
            };
            ("Tecla".into(), format!("{name} {arrow}"))
        }
        "aguardar" => {
            let verb = if ev.get("ate").map(|v| py_str(Some(v))).as_deref() == Some("sumir") {
                "sumir"
            } else {
                "aparecer"
            };
            let timeout = ev.get("timeout").and_then(as_f64).unwrap_or(30.0);
            let on_timeout = ev
                .get("ao_estourar")
                .map_or_else(|| "avisar".to_string(), |v| py_str(Some(v)));
            (
                "Marcador".into(),
                format!(
                    "esperar [{}] {verb} (até {}s; se estourar: {on_timeout})",
                    field_str(ev, "botao"),
                    fmt_g(timeout)
                ),
            )
        }
        other => {
            let mut rest = ev.as_object().cloned().unwrap_or_default();
            rest.remove("t");
            rest.remove("tipo");
            let mut chars = other.chars();
            let cap = chars.next().map_or_default(|c| {
                c.to_uppercase().collect::<String>() + &chars.as_str().to_lowercase()
            });
            let body: Vec<String> = rest
                .iter()
                .map(|(k, v)| format!("{}: {v}", Value::String(k.clone())))
                .collect();
            (cap, format!("{{{}}}", body.join(", ")))
        }
    }
}

#[must_use]
pub fn events_duration(events: &[Event]) -> f64 {
    events.iter().map(event_t).fold(0.0, f64::max)
}

#[must_use]
pub fn sort_events(mut e: Vec<Event>) -> Vec<Event> {
    e.sort_by(|a, b| event_t(a).total_cmp(&event_t(b)));
    e
}

#[must_use]
pub fn delete_events(events: &[Event], indices: &[usize]) -> Vec<Event> {
    let drop_set: std::collections::HashSet<usize> = indices.iter().copied().collect();
    events
        .iter()
        .enumerate()
        .filter(|(i, _)| !drop_set.contains(i))
        .map(|(_, e)| e.clone())
        .collect()
}

#[must_use]
pub fn shift_events(events: &[Event], index: usize, delta: f64) -> (Vec<Event>, f64) {
    let mut out = events.to_vec();
    if index >= out.len() {
        return (out, 0.0);
    }
    let prev = if index > 0 {
        event_t(&out[index - 1])
    } else {
        0.0
    };
    let applied = delta.max(prev - event_t(&out[index]));
    for e in &mut out[index..] {
        let t = event_t(e) + applied;
        set_event_t(e, t);
    }
    (out, applied)
}

#[must_use]
pub fn set_event_time(events: &[Event], index: usize, new_t: f64) -> Vec<Event> {
    let mut out = events.to_vec();
    if let Some(e) = out.get_mut(index) {
        set_event_t(e, new_t.max(0.0));
    }
    sort_events(out)
}

pub fn insert_marker(
    events: &[Event],
    index: usize,
    button: &str,
    timeout: f64,
    until: &str,
    on_timeout: &str,
) -> Result<Vec<Event>, String> {
    if until != "aparecer" && until != "sumir" {
        return Err("'ate' deve ser aparecer ou sumir".into());
    }
    if !ON_TIMEOUT_OPTIONS.contains(&on_timeout) {
        return Err(format!(
            "ao_estourar deve ser {}",
            ON_TIMEOUT_OPTIONS.join(", ")
        ));
    }
    let mut out = events.to_vec();
    let t = match out.get(index) {
        Some(e) => event_t(e),
        None => out.last().map_or(0.0, event_t),
    };
    let pos = index.min(out.len());
    out.insert(
        pos,
        json!({
            "t": t,
            "tipo": "aguardar",
            "botao": button,
            "timeout": timeout,
            "ate": until,
            "ao_estourar": on_timeout,
        }),
    );
    Ok(out)
}

#[must_use]
pub fn parse_opposites(txt: &str) -> Vec<(String, String)> {
    txt.split([',', ';'])
        .filter_map(|pair| {
            let (a, b) = pair.split_once('↔').or_else(|| pair.split_once('/'))?;
            let (a, b) = (a.trim(), b.trim());
            (!a.is_empty() && !b.is_empty()).then(|| (a.to_string(), b.to_string()))
        })
        .collect()
}

pub fn inverse_event(
    events: &[Event],
    index: usize,
    opposite_fn: &dyn Fn(i64) -> Option<(i64, String)>,
) -> Result<(Vec<Event>, Option<String>), String> {
    let e = events.get(index).ok_or("Não há evento para voltar.")?;
    let n = index + 1;
    match str_field(e, "tipo").unwrap_or("") {
        "tecla" => {
            let name = str_field(e, "tecla").unwrap_or("").to_string();
            if str_field(e, "estado").unwrap_or("") != "cima" {
                return Ok((
                    vec![],
                    Some(format!(
                        "evento {n}: {name} ↓ não tem o que desfazer (só a soltura move o personagem)."
                    )),
                ));
            }
            let vk = e.get("vk").and_then(as_f64).unwrap_or(0.0) as i64;
            let Some(ini) = events[..index].iter().rposition(|x| {
                str_field(x, "tipo").unwrap_or("") == "tecla"
                    && str_field(x, "estado").unwrap_or("") == "baixo"
                    && x.get("vk").and_then(as_f64).unwrap_or(-1.0) as i64 == vk
            }) else {
                return Ok((
                    vec![],
                    Some(format!(
                        "evento {n}: não achei quando {name} foi apertada; nada desfeito."
                    )),
                ));
            };
            let dur = (event_t(e) - event_t(&events[ini])).max(0.02);
            let Some((ovk, oname)) = opposite_fn(vk) else {
                return Ok((
                    vec![],
                    Some(format!(
                        "evento {n}: {name} não tem tecla oposta; cadastre o par em Configurações › Atalhos."
                    )),
                ));
            };
            let mk = |t: f64, state: &str| {
                json!({
                    "t": round_n(t, 4),
                    "tipo": "tecla",
                    "tecla": oname,
                    "vk": ovk,
                    "estado": state,
                })
            };
            Ok((
                vec![mk(0.0, "baixo"), mk(dur, "cima")],
                Some(format!(
                    "evento {n}: segurou {oname} por {} s (oposta de {name}).",
                    fmt_g(round_n(dur, 2))
                )),
            ))
        }
        "roda" => {
            let steps = e.get("passos").and_then(as_f64).unwrap_or(0.0) as i64;
            let mut c = e.clone();
            if let Some(o) = c.as_object_mut() {
                o.insert("t".into(), json!(0.0));
                o.insert("passos".into(), json!(-steps));
            }
            Ok((
                vec![c],
                Some(format!(
                    "evento {n}: roda girada {} passo(s) para o outro lado.",
                    steps.abs()
                )),
            ))
        }
        "clique" | "arrasto" => Ok((
            vec![],
            Some(format!(
                "evento {n}: clique/arrasto não foi desfeito (o jogo pode ter aberto algo); ajeite à mão se precisar."
            )),
        )),
        _ => Ok((vec![], Some(format!("evento {n}: nada a desfazer.")))),
    }
}

#[must_use]
pub fn trim_before(events: &[Event], index: usize) -> Vec<Event> {
    let mut rest: Vec<Event> = events.get(index..).unwrap_or(&[]).to_vec();
    let Some(first) = rest.first() else {
        return vec![];
    };
    let base = event_t(first);
    for e in &mut rest {
        let t = event_t(e) - base;
        set_event_t(e, t);
    }
    rest
}

#[must_use]
pub fn trim_after(events: &[Event], index: usize) -> Vec<Event> {
    events.iter().take(index + 1).cloned().collect()
}

#[must_use]
pub fn duplicate_events(events: &[Event], indices: &[usize]) -> Vec<Event> {
    let mut order: Vec<usize> = indices
        .iter()
        .copied()
        .filter(|i| *i < events.len())
        .collect();
    order.sort_unstable();
    order.dedup();
    let (Some(&first), Some(&last)) = (order.first(), order.last()) else {
        return events.to_vec();
    };
    let base = event_t(&events[first]);
    let end_t = event_t(&events[last]);
    let gap = 0.3;
    let spent = (end_t - base) + gap;
    let mut out = events.to_vec();
    let mut after = out.split_off(last + 1);
    for e in &mut after {
        let t = event_t(e) + spent;
        set_event_t(e, t);
    }
    for i in &order {
        let mut c = events[*i].clone();
        let t = end_t + gap + (event_t(&c) - base);
        set_event_t(&mut c, t);
        out.push(c);
    }
    out.extend(after);
    sort_events(out)
}

fn sort_tracking(events: Vec<Event>, index: usize) -> (Vec<Event>, usize) {
    let mut v: Vec<(usize, Event)> = events.into_iter().enumerate().collect();
    v.sort_by(|a, b| event_t(&a.1).total_cmp(&event_t(&b.1)));
    let new_idx = v.iter().position(|(i, _)| *i == index).unwrap_or(0);
    (v.into_iter().map(|(_, e)| e).collect(), new_idx)
}

fn str_field<'a>(p: &'a Value, k: &str) -> Option<&'a str> {
    p.get(k)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|t| !t.is_empty())
}

fn int_field(p: &Value, k: &str) -> Option<i64> {
    p.get(k)
        .and_then(as_f64)
        .filter(|n| n.is_finite())
        .map(|n| n.round() as i64)
}

fn set_point(o: &mut Map<String, Value>, suffix: &str, x: i64, y: i64, rect: Option<[f64; 4]>) {
    o.insert(format!("x{suffix}"), json!(x));
    o.insert(format!("y{suffix}"), json!(y));
    match rect {
        Some(r) if r[2] > 0.0 && r[3] > 0.0 => {
            o.insert(
                format!("fx{suffix}"),
                json!(round_n((x as f64 - r[0]) / r[2], 5)),
            );
            o.insert(
                format!("fy{suffix}"),
                json!(round_n((y as f64 - r[1]) / r[3], 5)),
            );
        }
        _ => {
            o.remove(&format!("fx{suffix}"));
            o.remove(&format!("fy{suffix}"));
        }
    }
}

fn parse_rect(p: &Value) -> Option<[f64; 4]> {
    let a = p.get("rect")?.as_array()?;
    if a.len() != 4 {
        return None;
    }
    let v: Vec<f64> = a.iter().filter_map(as_f64).collect();
    (v.len() == 4).then(|| [v[0], v[1], v[2], v[3]])
}

fn parse_key(p: &Value) -> Result<(i64, String), String> {
    let vk = int_field(p, "vk")
        .filter(|v| (1..=254).contains(v))
        .ok_or("Escolha a tecla.")?;
    let name = str_field(p, "tecla").map_or_else(|| format!("VK_{vk:02X}"), str::to_string);
    Ok((vk, name))
}

pub fn edit_event(
    events: &[Event],
    index: usize,
    p: &Value,
) -> Result<(Vec<Event>, usize), String> {
    let mut out = events.to_vec();
    let ev = out.get_mut(index).ok_or("Selecione o evento a editar.")?;
    let kind = ev
        .get("tipo")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let rect = parse_rect(p);
    let o = ev.as_object_mut().ok_or("evento inválido")?;
    match kind.as_str() {
        "tecla" => {
            if p.get("vk").is_some() {
                let (vk, name) = parse_key(p)?;
                o.insert("vk".into(), json!(vk));
                o.insert("tecla".into(), json!(name));
            }
            if let Some(e) = str_field(p, "estado") {
                if e != "baixo" && e != "cima" {
                    return Err("O estado da tecla é baixo (apertar) ou cima (soltar).".into());
                }
                o.insert("estado".into(), json!(e));
            }
        }
        "clique" | "arrasto" => {
            if let Some(m) = str_field(p, "mouse") {
                if m != "esquerdo" && m != "direito" {
                    return Err("O botão do mouse é esquerdo ou direito.".into());
                }
                o.insert("mouse".into(), json!(m));
            }
            let curr = |o: &Map<String, Value>, k: &str| {
                o.get(k).and_then(as_f64).unwrap_or(0.0).round() as i64
            };
            if p.get("x").is_some() || p.get("y").is_some() {
                let (x, y) = (
                    int_field(p, "x").unwrap_or_else(|| curr(o, "x")),
                    int_field(p, "y").unwrap_or_else(|| curr(o, "y")),
                );
                set_point(o, "", x, y, rect);
            }
            if kind == "arrasto" && (p.get("x2").is_some() || p.get("y2").is_some()) {
                let (x, y) = (
                    int_field(p, "x2").unwrap_or_else(|| curr(o, "x2")),
                    int_field(p, "y2").unwrap_or_else(|| curr(o, "y2")),
                );
                set_point(o, "2", x, y, rect);
            }
            if let Some(d) = p.get("duracao").and_then(as_f64) {
                o.insert("duracao".into(), json!(round_n(d.clamp(0.0, 60.0), 3)));
            }
            if let Some(b) = p.get("botao").and_then(Value::as_str) {
                o.insert(
                    "botao".into(),
                    if b.trim().is_empty() {
                        Value::Null
                    } else {
                        json!(b.trim())
                    },
                );
            }
        }
        "roda" => {
            if let Some(n) = int_field(p, "passos") {
                if n == 0 || n.abs() > 1000 {
                    return Err("Os passos da roda vão de 1 a 1000 (negativo = para baixo).".into());
                }
                o.insert("passos".into(), json!(n));
            }
            if p.get("x").is_some() || p.get("y").is_some() {
                let curr = |o: &Map<String, Value>, k: &str| {
                    o.get(k).and_then(as_f64).unwrap_or(0.0).round() as i64
                };
                let (x, y) = (
                    int_field(p, "x").unwrap_or_else(|| curr(o, "x")),
                    int_field(p, "y").unwrap_or_else(|| curr(o, "y")),
                );
                set_point(o, "", x, y, rect);
            }
            if let Some(d) = p.get("duracao").and_then(as_f64) {
                o.insert("duracao".into(), json!(round_n(d.clamp(0.0, 60.0), 3)));
            }
        }
        "aguardar" => {
            if let Some(b) = str_field(p, "botao") {
                o.insert("botao".into(), json!(b));
            }
            if let Some(a) = str_field(p, "ate") {
                if a != "aparecer" && a != "sumir" {
                    return Err("'ate' deve ser aparecer ou sumir".into());
                }
                o.insert("ate".into(), json!(a));
            }
            if let Some(a) = str_field(p, "ao_estourar") {
                if !ON_TIMEOUT_OPTIONS.contains(&a) {
                    return Err(format!(
                        "ao_estourar deve ser {}",
                        ON_TIMEOUT_OPTIONS.join(", ")
                    ));
                }
                o.insert("ao_estourar".into(), json!(a));
            }
            if let Some(t) = p.get("timeout").and_then(as_f64) {
                o.insert("timeout".into(), json!(t.max(1.0)));
            }
        }
        _ => {}
    }
    if let Some(t) = p.get("t").and_then(as_f64) {
        if !t.is_finite() || t < 0.0 {
            return Err("O tempo precisa ser um número maior ou igual a zero.".into());
        }
        set_event_t(ev, t);
    }
    Ok(sort_tracking(out, index))
}

pub fn insert_events(
    events: &[Event],
    after: Option<usize>,
    p: &Value,
) -> Result<(Vec<Event>, Vec<usize>), String> {
    let kind = str_field(p, "tipo").unwrap_or("tecla");
    let def_t = match after.and_then(|i| events.get(i)) {
        Some(e) => event_t(e) + 0.1,
        None => events_duration(events) + 0.5,
    };
    let t = p.get("t").and_then(as_f64).unwrap_or(def_t);
    if !t.is_finite() || t < 0.0 {
        return Err("O tempo precisa ser um número maior ou igual a zero.".into());
    }
    let rect = parse_rect(p);
    let mut create: Vec<Event> = vec![];
    match kind {
        "tecla" => {
            let (vk, name) = parse_key(p)?;
            let mode = str_field(p, "modo").unwrap_or("apertar_soltar");
            let gap = p
                .get("intervalo")
                .and_then(as_f64)
                .unwrap_or(0.08)
                .clamp(0.0, 60.0);
            let mk = |t: f64, state: &str| {
                json!({
                    "t": round_n(t, 4),
                    "tipo": "tecla",
                    "tecla": name,
                    "vk": vk,
                    "estado": state,
                })
            };
            match mode {
                "apertar_soltar" => {
                    create.push(mk(t, "baixo"));
                    create.push(mk(t + gap, "cima"));
                }
                "apertar" => create.push(mk(t, "baixo")),
                "soltar" => create.push(mk(t, "cima")),
                _ => return Err("O modo é apertar_soltar, apertar ou soltar.".into()),
            }
        }
        "clique" => {
            let mouse = str_field(p, "mouse").unwrap_or("esquerdo");
            if mouse != "esquerdo" && mouse != "direito" {
                return Err("O botão do mouse é esquerdo ou direito.".into());
            }
            let x = int_field(p, "x").ok_or("Informe X e Y do clique.")?;
            let y = int_field(p, "y").ok_or("Informe X e Y do clique.")?;
            let mut o = Map::new();
            o.insert("t".into(), json!(round_n(t, 4)));
            o.insert("tipo".into(), json!("clique"));
            o.insert("mouse".into(), json!(mouse));
            set_point(&mut o, "", x, y, rect);
            set_point(&mut o, "2", x, y, rect);
            o.insert(
                "duracao".into(),
                json!(round_n(
                    p.get("duracao")
                        .and_then(as_f64)
                        .unwrap_or(0.08)
                        .clamp(0.0, 60.0),
                    3
                )),
            );
            o.insert(
                "botao".into(),
                str_field(p, "botao").map_or(Value::Null, |b| json!(b)),
            );
            create.push(Value::Object(o));
        }
        "roda" => {
            let steps = int_field(p, "passos")
                .filter(|n| *n != 0 && n.abs() <= 1000)
                .ok_or("Os passos da roda vão de 1 a 1000 (negativo = para baixo).")?;
            let x = int_field(p, "x").ok_or("Informe X e Y da roda.")?;
            let y = int_field(p, "y").ok_or("Informe X e Y da roda.")?;
            let mut o = Map::new();
            o.insert("t".into(), json!(round_n(t, 4)));
            o.insert("tipo".into(), json!("roda"));
            o.insert("passos".into(), json!(steps));
            set_point(&mut o, "", x, y, rect);
            o.insert(
                "duracao".into(),
                json!(round_n(
                    p.get("duracao")
                        .and_then(as_f64)
                        .unwrap_or(0.0)
                        .clamp(0.0, 60.0),
                    3
                )),
            );
            create.push(Value::Object(o));
        }
        _ => {
            return Err(
                "Só dá para inserir tecla, clique ou roda (espera e marcador têm botão próprio)."
                    .into(),
            );
        }
    }
    let base = events.len();
    let mut all = events.to_vec();
    all.extend(create);
    let mut v: Vec<(usize, Event)> = all.into_iter().enumerate().collect();
    v.sort_by(|a, b| event_t(&a.1).total_cmp(&event_t(&b.1)));
    let new_idx: Vec<usize> = v
        .iter()
        .enumerate()
        .filter(|(_, (i, _))| *i >= base)
        .map(|(pos, _)| pos)
        .collect();
    Ok((v.into_iter().map(|(_, e)| e).collect(), new_idx))
}

pub fn set_wait_before(
    events: &[Event],
    index: usize,
    gap: f64,
    shift_following: bool,
) -> Result<(Vec<Event>, usize), String> {
    if index >= events.len() {
        return Err("Selecione o evento.".into());
    }
    if !gap.is_finite() || gap < 0.0 {
        return Err("A espera precisa ser um número maior ou igual a zero.".into());
    }
    let prev = if index > 0 {
        event_t(&events[index - 1])
    } else {
        0.0
    };
    let target = prev + gap;
    if shift_following {
        let delta = target - event_t(&events[index]);
        let mut out = events.to_vec();
        for e in &mut out[index..] {
            let t = (event_t(e) + delta).max(0.0);
            set_event_t(e, t);
        }
        Ok((out, index))
    } else {
        let mut out = events.to_vec();
        set_event_t(&mut out[index], target);
        Ok(sort_tracking(out, index))
    }
}

#[must_use]
pub fn shorten_waits(events: &[Event], above: f64, to: f64) -> (Vec<Event>, usize, f64) {
    let mut out = events.to_vec();
    let (mut n, mut saved, mut prev_old, mut prev_new) = (0usize, 0.0_f64, 0.0_f64, 0.0_f64);
    for e in &mut out {
        let t_old = event_t(e);
        let gap = t_old - prev_old;
        let new_gap = if gap > above {
            n += 1;
            saved += gap - to;
            to.min(gap)
        } else {
            gap
        };
        let t_new = prev_new + new_gap;
        set_event_t(e, t_new);
        prev_old = t_old;
        prev_new = t_new;
    }
    (out, n, saved.max(0.0))
}

#[must_use]
pub fn recording_problems(events: &[Event]) -> Vec<String> {
    let mut out = Vec::new();
    let mut held: Vec<(String, i64)> = Vec::new();
    for (i, e) in events.iter().enumerate() {
        let kind = e.get("tipo").and_then(Value::as_str);
        if kind == Some("tecla") {
            let vk = py_str(e.get("vk"));
            let step = if e.get("estado").and_then(Value::as_str) == Some("baixo") {
                1
            } else {
                -1
            };
            match held.iter_mut().find(|(k, _)| *k == vk) {
                Some((_, n)) => *n += step,
                None => held.push((vk, step)),
            }
        }
        if kind == Some("aguardar") && !e.get("botao").is_some_and(truthy) {
            out.push(format!("evento {}: o marcador não tem botão", i + 1));
        }
    }
    for (vk, n) in held {
        if n > 0 {
            out.push(format!("a tecla {vk} é apertada e nunca solta"));
        } else if n < 0 {
            out.push(format!("a tecla {vk} é solta sem ter sido apertada"));
        }
    }
    out
}

#[must_use]
pub fn editor_view(events: &[Event]) -> Value {
    let mut prev = 0.0_f64;
    let rows: Vec<Value> = events
        .iter()
        .map(|e| {
            let (kind, det) = describe_event(e);
            let gap = (event_t(e) - prev).max(0.0);
            prev = event_t(e);
            let cls = match e.get("tipo").and_then(Value::as_str) {
                Some("aguardar") => "marcador",
                Some("tecla") => "tecla",
                _ => "",
            };
            json!({
                "t": format!("{:.2}", event_t(e)),
                "espera": format!("{gap:.2}"),
                "longa": gap > LONG_WAIT_SEC,
                "tipo": kind,
                "det": det,
                "classe": cls,
            })
        })
        .collect();
    json!({
        "eventos": events,
        "linhas": rows,
        "duracao": events_duration(events),
        "problemas": recording_problems(events),
        "longas": rows.iter().filter(|l| l["longa"] == true).count(),
    })
}
