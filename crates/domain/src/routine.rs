//! Multi-script routine validation, execution, preview, and runner bridge (`rotina` & `rotina_exec`).

use crate::playback::RunOutcome;
use crate::py::{as_i64, fmt_g, int_or, num, num_or, py_str, truthy};
use crate::target::window_label;
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;

pub type RoutineMap = Map<String, Value>;

#[must_use]
pub fn default_routine() -> RoutineMap {
    let v = json!({
        "itens": [],
        "intervalos": [],
        "voltas": 0,
        "pausa_entre_scripts": 0.5,
        "pausa_volta": 1.0,
    });
    match v {
        Value::Object(m) => m,
        _ => unreachable!(),
    }
}

fn item_list<'a>(rot: &'a RoutineMap, k: &str) -> &'a [Value] {
    rot.get(k)
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice)
}

fn as_obj(v: &Value) -> Option<&Map<String, Value>> {
    v.as_object()
}

#[must_use]
pub fn routine_uses_script(rot: &RoutineMap, name: &str) -> bool {
    let in_items = item_list(rot, "itens").iter().any(|it| {
        it.get("script").and_then(Value::as_str) == Some(name)
            || it
                .get("durante")
                .and_then(Value::as_array)
                .is_some_and(|d| d.iter().any(|x| x.as_str() == Some(name)))
    });
    in_items
        || item_list(rot, "intervalos")
            .iter()
            .any(|iv| iv.get("script").and_then(Value::as_str) == Some(name))
}

pub fn rename_script_in_routine(rot: &mut RoutineMap, old: &str, new: &str) -> bool {
    let mut changed = false;
    let swap = |v: &mut Value| -> bool {
        if v.as_str() == Some(old) {
            *v = Value::String(new.to_string());
            true
        } else {
            false
        }
    };
    for key in ["itens", "intervalos"] {
        if let Some(Value::Array(arr)) = rot.get_mut(key) {
            for item in arr {
                if let Some(o) = item.as_object_mut() {
                    if let Some(s) = o.get_mut("script") {
                        changed |= swap(s);
                    }
                    if let Some(Value::Array(dur)) = o.get_mut("durante") {
                        for x in dur {
                            changed |= swap(x);
                        }
                    }
                }
            }
        }
    }
    changed
}

#[must_use]
pub fn valid_script_name(name: &str) -> String {
    let clean: String = name
        .chars()
        .filter(|c| {
            c.is_ascii_alphanumeric()
                || *c == '_'
                || *c == '-'
                || ('\u{c0}'..='\u{ff}').contains(c)
                || *c == ' '
        })
        .collect();
    clean.trim().replace(' ', "_").chars().take(40).collect()
}

#[must_use]
pub fn validate_routine(rot: &RoutineMap, scripts: Option<&HashSet<String>>) -> Vec<String> {
    let mut problems = Vec::new();
    let items = match rot.get("itens") {
        Some(Value::Array(a)) if !a.is_empty() => a,
        _ => return vec!["A rotina está vazia: adicione ao menos um script.".into()],
    };
    let missing = |n: &str| scripts.is_some_and(|s| !s.contains(n));
    for (i, it) in items.iter().enumerate() {
        let n = i + 1;
        let Some(it) = as_obj(it) else {
            problems.push(format!("Item {n}: formato inválido."));
            continue;
        };
        let t = it.get("tipo");
        match t.and_then(Value::as_str) {
            Some("script") => {
                let name = py_str(it.get("script").or(Some(&Value::String(String::new()))));
                if name.is_empty() {
                    problems.push(format!("Item {n}: falta escolher o script."));
                } else if missing(&name) {
                    problems.push(format!("Item {n}: o script “{name}” não existe."));
                }
                if int_or(it, "vezes", 1, 0) < 1 {
                    problems.push(format!("Item {n}: “vezes” precisa ser 1 ou mais."));
                }
            }
            Some("esperar") => {
                if num_or(it, "segundos", 0.0, 0.0) <= 0.0 {
                    problems.push(format!(
                        "Item {n}: o tempo de espera precisa ser maior que zero."
                    ));
                }
                for d in it
                    .get("durante")
                    .and_then(Value::as_array)
                    .map_or(&[][..], Vec::as_slice)
                {
                    let d = py_str(Some(d));
                    if missing(&d) {
                        problems.push(format!(
                            "Item {n}: o script “{d}”, que roda durante a espera, não existe."
                        ));
                    }
                }
            }
            Some("esperar_botao") => {
                if py_str(it.get("botao").or(Some(&Value::String(String::new())))).is_empty() {
                    problems.push(format!("Item {n}: falta o nome do botão a esperar."));
                }
            }
            _ => problems.push(format!("Item {n}: tipo desconhecido “{}”.", py_str(t))),
        }
    }
    for (i, iv) in item_list(rot, "intervalos").iter().enumerate() {
        let n = i + 1;
        match as_obj(iv) {
            Some(d) if num_or(d, "a_cada", 0.0, 0.0) > 0.0 => {
                let active = d.get("ativo").is_none_or(truthy);
                let name = py_str(d.get("script").or(Some(&Value::String(String::new()))));
                if scripts.is_some() && active && missing(&name) {
                    problems.push(format!("Intervalo {n}: o script “{name}” não existe."));
                }
            }
            _ => problems.push(format!(
                "Intervalo {n}: “a cada” precisa ser maior que zero."
            )),
        }
    }
    problems
}

#[must_use]
pub fn describe_routine_item(it: &Map<String, Value>) -> String {
    match it.get("tipo").and_then(Value::as_str) {
        Some("script") => {
            let before = match it.get("antes_botao") {
                Some(b) if truthy(b) => format!(" (antes espera [{}])", py_str(Some(b))),
                _ => String::new(),
            };
            let name = it
                .get("script")
                .map_or_else(|| "?".to_string(), |v| py_str(Some(v)));
            format!("script {name} ×{}{before}", int_or(it, "vezes", 1, 1))
        }
        Some("esperar") => {
            let dur: Vec<String> = it
                .get("durante")
                .and_then(Value::as_array)
                .map_or(vec![], |v| v.iter().map(|x| py_str(Some(x))).collect());
            let mut s = format!("esperar {} s", fmt_g(num(it, "segundos", 0.0)));
            if !dur.is_empty() {
                use std::fmt::Write as _;
                let _ = write!(s, " · enquanto espera: {}", dur.join(", "));
            }
            s
        }
        Some("esperar_botao") => {
            let verb =
                if py_str(it.get("ate").or(Some(&Value::String("aparecer".into())))) == "sumir" {
                    "sumir"
                } else {
                    "aparecer"
                };
            let btn = it
                .get("botao")
                .map_or_else(|| "?".to_string(), |v| py_str(Some(v)));
            let on_to = if it.get("ao_estourar").and_then(Value::as_str) == Some("seguir") {
                "seguir"
            } else {
                "parar"
            };
            format!(
                "esperar [{btn}] {verb} (até {} s; se estourar: {on_to})",
                fmt_g(num(it, "timeout", 60.0))
            )
        }
        _ => py_str(it.get("tipo")),
    }
}

pub trait RoutineEnv {
    fn run_script(&mut self, name: &str) -> RunOutcome;
    fn wait_button(&mut self, button: &str, timeout: f64, until: &str) -> Option<bool>;
    fn aborted(&mut self) -> bool;
    fn alert(&mut self, title: &str, text: &str);
    fn now(&mut self) -> f64;
    fn sleep(&mut self, seconds: f64);
    fn round_start(&mut self, _round: u32) {}
    fn round_end(&mut self, _round: u32) {}
    fn log(&mut self, text: &str);
}

pub struct RoutineExecutor<'a> {
    rot: &'a RoutineMap,
    env: &'a mut dyn RoutineEnv,
    last_interval: BTreeMap<usize, f64>,
    pub runs: Vec<String>,
    pub outcome: RunOutcome,
}

impl<'a> RoutineExecutor<'a> {
    #[must_use]
    pub fn new(rot: &'a RoutineMap, env: &'a mut dyn RoutineEnv) -> Self {
        Self {
            rot,
            env,
            last_interval: BTreeMap::new(),
            runs: vec![],
            outcome: RunOutcome::Completed,
        }
    }

    fn sleep_checked(&mut self, sec: f64) -> bool {
        let end = self.env.now() + sec.max(0.0);
        while self.env.now() < end {
            if self.env.aborted() {
                return false;
            }
            let rem = (end - self.env.now()).max(0.0);
            self.env.sleep(0.1_f64.min(rem));
        }
        !self.env.aborted()
    }

    fn fail(&mut self, reason: &str, text: &str) {
        self.outcome = RunOutcome::Failed;
        self.env.log(&format!("✖ Rotina parada: {reason}: {text}"));
        self.env.alert("rotina parou", &format!("{reason}: {text}"));
    }

    fn wait_button(
        &mut self,
        button: &str,
        timeout: f64,
        until: &str,
        on_timeout: &str,
        ctx: &str,
    ) -> bool {
        let verb = if until == "sumir" {
            "sumir"
        } else {
            "aparecer"
        };
        self.env.log(&format!(
            "  aguardando [{button}] {verb} (até {} s)…",
            fmt_g(timeout)
        ));
        match self.env.wait_button(button, timeout, until) {
            None => {
                self.outcome = RunOutcome::Interrupted;
                false
            }
            Some(false) => {
                if on_timeout == "seguir" {
                    self.env.log(&format!(
                        "  ⚠ [{button}] não ficou disponível em {} s; seguindo mesmo assim.",
                        fmt_g(timeout)
                    ));
                    true
                } else {
                    self.fail(
                        "botão não apareceu",
                        &format!("[{button}] em {} s ({ctx})", fmt_g(timeout)),
                    );
                    false
                }
            }
            Some(true) => true,
        }
    }

    fn run_script_item(
        &mut self,
        name: &str,
        times: i64,
        before_btn: &str,
        before_timeout: f64,
    ) -> bool {
        if !before_btn.is_empty()
            && !self.wait_button(
                before_btn,
                before_timeout,
                "aparecer",
                "parar",
                &format!("antes do script {name}"),
            )
        {
            return false;
        }
        for v in 0..times.max(1) {
            if self.env.aborted() {
                self.outcome = RunOutcome::Interrupted;
                return false;
            }
            let lbl = if times > 1 {
                format!(" ({}/{})", v + 1, times)
            } else {
                String::new()
            };
            self.env.log(&format!("▶ Script {name}{lbl}"));
            self.runs.push(name.to_string());
            match self.env.run_script(name) {
                RunOutcome::Interrupted => {
                    self.outcome = RunOutcome::Interrupted;
                    return false;
                }
                RunOutcome::Failed => {
                    self.fail("script falhou", name);
                    return false;
                }
                RunOutcome::Completed => {}
            }
            if !self.sleep_checked(num(self.rot, "pausa_entre_scripts", 0.5)) {
                self.outcome = RunOutcome::Interrupted;
                return false;
            }
        }
        true
    }

    pub fn due_intervals(&mut self) -> Vec<usize> {
        let now = self.env.now();
        let mut out: Vec<(f64, usize)> = vec![];
        for (i, iv) in item_list(self.rot, "intervalos").iter().enumerate() {
            let Some(iv) = as_obj(iv) else { continue };
            if !iv.get("ativo").is_none_or(truthy) {
                continue;
            }
            let last = *self.last_interval.entry(i).or_insert(now);
            let rem = last + num(iv, "a_cada", 0.0) - now;
            if rem <= 0.0 {
                out.push((rem, i));
            }
        }
        out.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        out.into_iter().map(|(_, i)| i).collect()
    }

    fn run_due_intervals(&mut self) -> bool {
        for i in self.due_intervals() {
            let Some(iv) = item_list(self.rot, "intervalos").get(i).and_then(as_obj) else {
                continue;
            };
            let now = self.env.now();
            self.last_interval.insert(i, now);
            self.env.log(&format!(
                "⏱ Intervalo: {} (a cada {} s)",
                iv.get("script")
                    .map_or_else(|| "None".to_string(), |v| py_str(Some(v))),
                fmt_g(num(iv, "a_cada", 0.0))
            ));
            let script = py_str(iv.get("script").or(Some(&Value::String(String::new()))));
            let before = py_str(
                iv.get("antes_botao")
                    .or(Some(&Value::String(String::new()))),
            );
            if !self.run_script_item(&script, 1, &before, num_or(iv, "antes_timeout", 60.0, 60.0)) {
                return false;
            }
        }
        true
    }

    pub fn execute(&mut self) -> RunOutcome {
        let items = item_list(self.rot, "itens");
        let rounds = int_or(self.rot, "voltas", 0, 0);
        let mut round: i64 = 0;
        let start = self.env.now();
        for i in 0..item_list(self.rot, "intervalos").len() {
            self.last_interval.insert(i, start);
        }
        while rounds == 0 || round < rounds {
            round += 1;
            let of = if rounds != 0 {
                format!("/{rounds}")
            } else {
                String::new()
            };
            self.env.log(&format!("— Volta {round}{of} da rotina —"));
            self.env.round_start(round as u32);
            for it in items {
                let Some(it) = as_obj(it) else { continue };
                if self.env.aborted() {
                    self.outcome = RunOutcome::Interrupted;
                    return self.outcome;
                }
                if !self.run_due_intervals() {
                    return self.outcome;
                }
                match it.get("tipo").and_then(Value::as_str) {
                    Some("script") => {
                        let name = py_str(it.get("script").or(Some(&Value::String(String::new()))));
                        let before = py_str(
                            it.get("antes_botao")
                                .or(Some(&Value::String(String::new()))),
                        );
                        if !self.run_script_item(
                            &name,
                            int_or(it, "vezes", 1, 1),
                            &before,
                            num_or(it, "antes_timeout", 60.0, 60.0),
                        ) {
                            return self.outcome;
                        }
                    }
                    Some("esperar") => {
                        let sec = num(it, "segundos", 0.0);
                        let end = self.env.now() + sec;
                        self.env.log(&format!("  esperando {} s", fmt_g(sec)));
                        for name in it
                            .get("durante")
                            .and_then(Value::as_array)
                            .map_or(&[][..], Vec::as_slice)
                        {
                            let name = py_str(Some(name));
                            self.env.log(&format!("  durante a espera: {name}"));
                            if !self.run_script_item(&name, 1, "", 60.0) {
                                return self.outcome;
                            }
                        }
                        while self.env.now() < end {
                            if self.env.aborted() {
                                self.outcome = RunOutcome::Interrupted;
                                return self.outcome;
                            }
                            if !self.run_due_intervals() {
                                return self.outcome;
                            }
                            let rem = (end - self.env.now()).max(0.0);
                            self.env.sleep(0.2_f64.min(rem));
                        }
                    }
                    Some("esperar_botao") => {
                        let btn = py_str(it.get("botao").or(Some(&Value::String(String::new()))));
                        let until =
                            py_str(it.get("ate").or(Some(&Value::String("aparecer".into()))));
                        let on_to = py_str(
                            it.get("ao_estourar")
                                .or(Some(&Value::String("parar".into()))),
                        );
                        if !self.wait_button(
                            &btn,
                            num_or(it, "timeout", 60.0, 60.0),
                            &until,
                            &on_to,
                            "item da rotina",
                        ) {
                            return self.outcome;
                        }
                    }
                    _ => {}
                }
            }
            self.env.round_end(round as u32);
            if (rounds == 0 || round < rounds)
                && !self.sleep_checked(num(self.rot, "pausa_volta", 1.0))
            {
                self.outcome = RunOutcome::Interrupted;
                return self.outcome;
            }
        }
        self.outcome = RunOutcome::Completed;
        self.outcome
    }
}

pub trait RoutineStage: RoutineEnv {
    fn script_window_title(&mut self, path: &Path) -> Option<String>;
    fn ensure_window(&mut self, title: &str, wait_sec: f64) -> bool;
    fn play_script(&mut self, path: &Path, window: Option<&str>) -> Result<RunOutcome, String>;
    fn sound(&mut self, event: &str);
    fn stop_key_name(&self) -> String;
}

pub struct RoutineRunOptions {
    pub atraso: f64,
    pub janela: Option<String>,
    pub checar_janela: bool,
    pub espera_janela: f64,
}

struct StageBridge<'a> {
    stage: &'a mut dyn RoutineStage,
    scripts: HashMap<String, std::path::PathBuf>,
    titles: HashMap<String, Option<String>>,
    forced_window: Option<String>,
    default_window: Option<String>,
}

impl StageBridge<'_> {
    fn window_for(&self, name: &str) -> Option<String> {
        self.forced_window
            .clone()
            .or_else(|| self.titles.get(name).cloned().flatten())
            .or_else(|| self.default_window.clone())
    }
}

impl RoutineEnv for StageBridge<'_> {
    fn run_script(&mut self, name: &str) -> RunOutcome {
        let Some(path) = self.scripts.get(name).cloned() else {
            self.stage.log(&format!("  script '{name}' não encontrado"));
            return RunOutcome::Failed;
        };
        let win = self.window_for(name);
        match self.stage.play_script(&path, win.as_deref()) {
            Ok(r) => r,
            Err(e) => {
                self.stage.log(&format!("  {e}"));
                RunOutcome::Failed
            }
        }
    }

    fn wait_button(&mut self, button: &str, timeout: f64, until: &str) -> Option<bool> {
        self.stage.wait_button(button, timeout, until)
    }

    fn aborted(&mut self) -> bool {
        self.stage.aborted()
    }

    fn alert(&mut self, title: &str, text: &str) {
        self.stage.alert(title, text);
    }

    fn now(&mut self) -> f64 {
        self.stage.now()
    }

    fn sleep(&mut self, seconds: f64) {
        self.stage.sleep(seconds);
    }

    fn round_start(&mut self, round: u32) {
        self.stage.round_start(round);
    }

    fn round_end(&mut self, round: u32) {
        self.stage.round_end(round);
    }

    fn log(&mut self, text: &str) {
        self.stage.log(text);
    }
}

pub fn run_routine(
    rot: &RoutineMap,
    scripts: Vec<(String, std::path::PathBuf)>,
    op: &RoutineRunOptions,
    stage: &mut dyn RoutineStage,
) -> Result<RunOutcome, String> {
    let names: HashSet<String> = scripts.iter().map(|(n, _)| n.clone()).collect();
    let problems = validate_routine(rot, Some(&names));
    if !problems.is_empty() {
        return Err(format!(
            "A rotina não pode rodar:\n  - {}",
            problems.join("\n  - ")
        ));
    }

    let script_map: HashMap<String, std::path::PathBuf> = scripts.into_iter().collect();
    let mut used: Vec<String> = item_list(rot, "itens")
        .iter()
        .filter(|i| i.get("tipo").and_then(Value::as_str) == Some("script"))
        .map(|i| py_str(i.get("script")))
        .collect();
    used.extend(
        item_list(rot, "intervalos")
            .iter()
            .filter(|iv| iv.get("script").is_some_and(truthy))
            .map(|iv| py_str(iv.get("script"))),
    );

    let mut titles = HashMap::new();
    let mut order = vec![];
    for n in used {
        if let Some(path) = script_map.get(&n)
            && !titles.contains_key(&n)
        {
            titles.insert(n.clone(), stage.script_window_title(path));
            order.push(n);
        }
    }
    let from_rot = rot
        .get("janela")
        .map(|v| py_str(Some(v)).trim().to_string())
        .filter(|s| !s.is_empty());
    let any_script = order.iter().find_map(|n| titles[n].clone());
    let default_window = op.janela.clone().or(from_rot).or(any_script);
    if op.checar_janela && default_window.is_none() {
        return Err(
            "Não sei qual é a janela do jogo: nenhum script da rotina guardou a janela e o campo \
'Janela do jogo' das Configurações está vazio.\n  Defina a janela em Configurações (ou regrave os scripts com ela definida); \
sem isso a rotina clicaria em qualquer janela que estiver na frente."
                .into(),
        );
    }

    let rounds = rot.get("voltas").map_or(0, |v| as_i64(v).unwrap_or(0));
    stage.log(&format!(
        "▶ Rotina: {} item(ns), {} intervalo(s){}",
        item_list(rot, "itens").len(),
        item_list(rot, "intervalos").len(),
        if rounds != 0 {
            format!(", {rounds} volta(s).")
        } else {
            format!(" em loop ({} para parar).", stage.stop_key_name())
        }
    ));

    for i in (1..=op.atraso as i64).rev() {
        if stage.aborted() {
            stage.log("Rotina interrompida.");
            return Ok(RunOutcome::Interrupted);
        }
        stage.log(&format!(
            "Começando em {i}... ({} ou mouse no canto superior esquerdo para parar)",
            stage.stop_key_name()
        ));
        stage.sound("tique");
        for _ in 0..20 {
            if stage.aborted() {
                stage.log("Rotina interrompida.");
                return Ok(RunOutcome::Interrupted);
            }
            stage.sleep(0.05);
        }
    }
    if stage.aborted() {
        stage.log("Rotina interrompida.");
        return Ok(RunOutcome::Interrupted);
    }

    stage.sound("repro_inicio");
    if let (Some(t), true) = (&default_window, op.checar_janela) {
        stage.log(&format!(
            "Trazendo a janela {} para a frente...",
            window_label(t)
        ));
        if !stage.ensure_window(t, op.espera_janela) {
            stage.log("Rotina interrompida: a janela do jogo não ficou ativa.");
            return Ok(RunOutcome::Interrupted);
        }
    }

    let mut bridge = StageBridge {
        stage,
        scripts: script_map,
        titles,
        forced_window: op.janela.clone(),
        default_window,
    };
    let outcome = RoutineExecutor::new(rot, &mut bridge).execute();
    bridge.stage.sound("repro_fim");
    bridge.stage.log(match outcome {
        RunOutcome::Completed => "Rotina concluída.",
        RunOutcome::Interrupted => "Rotina interrompida.",
        RunOutcome::Failed => "Rotina parou por falha.",
    });
    Ok(outcome)
}

struct Sim<'a> {
    ivs: &'a [Value],
    durations: &'a BTreeMap<String, f64>,
    between: f64,
    limit: f64,
    max_lines: usize,
    t: f64,
    ev: Vec<(f64, String)>,
    last: Vec<f64>,
}

impl Sim<'_> {
    fn full(&self) -> bool {
        self.t > self.limit || self.ev.len() >= self.max_lines
    }

    fn dur(&self, name: &str) -> f64 {
        self.durations.get(name).copied().unwrap_or(0.0)
    }

    fn run(&mut self, name: &str, times: i64, tag: &str) {
        for v in 0..times.max(1) {
            if self.full() {
                return;
            }
            let n = if times > 1 {
                format!(" ({}/{})", v + 1, times)
            } else {
                String::new()
            };
            let d = self.dur(name);
            self.ev
                .push((self.t, format!("▶ {name}{n}{tag} · dura {d:.0} s")));
            self.t += d + self.between;
        }
    }

    fn every(&self, i: usize) -> Option<f64> {
        let iv = as_obj(&self.ivs[i])?;
        (iv.get("ativo").is_none_or(truthy) && num_or(iv, "a_cada", 0.0, 0.0) > 0.0)
            .then(|| num(iv, "a_cada", 0.0))
    }

    fn run_due(&mut self) {
        while !self.full() {
            let mut ready: Vec<(f64, usize)> = vec![];
            for i in 0..self.ivs.len() {
                if let Some(a) = self.every(i) {
                    let rem = self.last[i] + a - self.t;
                    if rem <= 0.0 {
                        ready.push((rem, i));
                    }
                }
            }
            if ready.is_empty() {
                return;
            }
            ready.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
            let i = ready[0].1;
            self.last[i] = self.t;
            let name = as_obj(&self.ivs[i])
                .and_then(|d| d.get("script"))
                .map_or_else(String::new, |v| py_str(Some(v)));
            self.run(&name, 1, "  ⏱ intervalo");
        }
    }
}

#[must_use]
pub fn simulate_routine(
    rot: &RoutineMap,
    durations: &BTreeMap<String, f64>,
    limit: f64,
    max_lines: usize,
) -> Vec<(f64, String)> {
    let items = item_list(rot, "itens");
    let ivs = item_list(rot, "intervalos");
    let between = num_or(rot, "pausa_entre_scripts", 0.5, 0.0);
    let between_rounds = num_or(rot, "pausa_volta", 1.0, 0.0);
    let rounds = int_or(rot, "voltas", 0, 0);
    let mut s = Sim {
        ivs,
        durations,
        between,
        limit,
        max_lines,
        t: 0.0,
        ev: vec![],
        last: vec![0.0; ivs.len()],
    };
    let mut round = 0;
    while (rounds == 0 || round < rounds) && !s.full() {
        round += 1;
        s.ev.push((s.t, format!("— volta {round} —")));
        for it in items {
            if s.full() {
                break;
            }
            s.run_due();
            let Some(it) = as_obj(it) else { continue };
            match it.get("tipo").and_then(Value::as_str) {
                Some("script") => {
                    let name = py_str(it.get("script").or(Some(&Value::String(String::new()))));
                    s.run(&name, int_or(it, "vezes", 1, 1), "");
                }
                Some("esperar") => {
                    let sec = num_or(it, "segundos", 0.0, 0.0);
                    s.ev.push((s.t, format!("  esperar {} s", fmt_g(sec))));
                    let end = s.t + sec;
                    for name in it
                        .get("durante")
                        .and_then(Value::as_array)
                        .map_or(&[][..], Vec::as_slice)
                    {
                        s.run(&py_str(Some(name)), 1, "  (durante a espera)");
                    }
                    while s.t < end && !s.full() {
                        s.run_due();
                        let next = (0..s.ivs.len())
                            .filter_map(|i| s.every(i).map(|a| s.last[i] + a))
                            .fold(None, |m: Option<f64>, x| Some(m.map_or(x, |m| m.min(x))))
                            .unwrap_or(end);
                        s.t = end.min(next.max(s.t + 0.2));
                    }
                }
                Some("esperar_botao") => {
                    let b = it
                        .get("botao")
                        .map_or_else(|| "?".to_string(), |v| py_str(Some(v)));
                    s.ev.push((
                        s.t,
                        format!("  espera o botão [{b}] (tempo real depende do jogo)"),
                    ));
                }
                _ => {}
            }
        }
        if rounds == 0 || round < rounds {
            s.t += between_rounds;
        }
    }
    if s.full() {
        s.ev.push((
            s.t.min(limit),
            "… continua (a prévia mostra só o começo)".into(),
        ));
    }
    s.ev
}
