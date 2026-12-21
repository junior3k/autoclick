//! Recording playback engine (`reproducao`) with abortable countdown and auto-detect watcher hooks.

use crate::py::{as_f64, as_i64, fmt_g, py_str, round_ties_even, truthy};
use crate::target::window_label;
use crate::vision_types::Region;
use serde_json::{Map, Value};
use std::collections::BTreeSet;
use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RunOutcome {
    Completed,
    Interrupted,
    Failed,
}

impl RunOutcome {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Completed => "concluído",
            Self::Interrupted => "interrompida",
            Self::Failed => "falhou",
        }
    }
}

pub trait PlaybackWorld {
    fn now(&mut self) -> f64;
    fn sleep(&mut self, seconds: f64);
    fn abort(&mut self) -> bool;
    fn paused(&mut self) -> bool;
    fn wait_pause(&mut self) -> Option<f64>;
    fn is_window_active(&mut self, title: &str) -> bool;
    fn find_window(&mut self, title: &str) -> bool;
    fn focus_window(&mut self, title: &str);
    fn window_rect(&mut self, title: Option<&str>) -> Option<Region>;
    fn move_smooth(&mut self, x: i64, y: i64, duration: f64, steps: i64);
    fn mouse(&mut self, right: bool, down: bool);
    fn key(&mut self, vk: i64, down: bool);
    fn wheel(&mut self, _steps: i64) {}
    fn wait_marker(&mut self, ev: &Value, title: Option<&str>) -> (Option<bool>, f64);
    fn alert(&mut self, title: &str, detail: &str);
    fn check_resolution(&mut self, data: &Map<String, Value>, title: Option<&str>) -> Vec<String>;
    fn sound(&mut self, event: &str);
    fn log(&mut self, text: &str);
    fn click_done(&mut self, _button: &str, _is_drag: bool) {}
    fn new_match(&mut self) {}
    fn watcher_names(&mut self) -> Vec<String> {
        vec![]
    }
    fn watcher_start(&mut self) {}
    fn watcher_stop(&mut self) {}
    fn watcher_wait_free(&mut self) -> Option<f64> {
        Some(0.0)
    }
    fn watcher_take_restart(&mut self) -> Option<String> {
        None
    }
    fn watcher_clicks(&mut self) -> i64 {
        0
    }
}

#[derive(Clone, Debug)]
pub struct PlaybackOptions {
    pub velocidade: f64,
    pub atraso: f64,
    pub loop_: Option<i64>,
    pub pausa_loop: f64,
    pub janela: Option<String>,
    pub checar_janela: bool,
    pub espera_janela: f64,
    pub teclas: bool,
    pub pasta: String,
    pub auto_detect: bool,
    pub som: bool,
    pub nome_parar: String,
    pub manter_teclas: bool,
}

impl Default for PlaybackOptions {
    fn default() -> Self {
        Self {
            velocidade: 1.0,
            atraso: 0.0,
            loop_: None,
            pausa_loop: 1.0,
            janela: None,
            checar_janela: true,
            espera_janela: 60.0,
            teclas: true,
            pasta: "botoes".into(),
            auto_detect: true,
            som: true,
            nome_parar: "F9".into(),
            manter_teclas: false,
        }
    }
}

#[must_use]
pub fn event_point(ev: &Value, suf: &str, rect: Option<Region>) -> (i64, i64) {
    let (kx, ky, kfx, kfy) = if suf == "2" {
        ("x2", "y2", "fx2", "fy2")
    } else {
        ("x", "y", "fx", "fy")
    };
    let g = |k: &str| ev.get(k).filter(|v| !v.is_null()).and_then(as_f64);
    if let (Some(r), Some(fx), Some(fy)) = (rect, g(kfx), g(kfy)) {
        return (
            round_ties_even(r.0 as f64 + fx * r.2 as f64),
            round_ties_even(r.1 as f64 + fy * r.3 as f64),
        );
    }
    let i = |k: &str| ev.get(k).and_then(as_i64).unwrap_or(0);
    (i(kx), i(ky))
}

fn num(ev: &Value, k: &str, def: f64) -> f64 {
    ev.get(k).and_then(as_f64).unwrap_or(def)
}

fn kind_of(ev: &Value) -> &str {
    ev.get("tipo").and_then(Value::as_str).unwrap_or("")
}

const MSG_INTERRUPTED: &str = "Reprodução interrompida.";

struct Runner<'a> {
    w: &'a mut dyn PlaybackWorld,
    op: &'a PlaybackOptions,
    vel: f64,
    title: Option<String>,
    events: Vec<Value>,
    t_last: f64,
    tail: f64,
    repeats: i64,
    watcher: bool,
    held: BTreeSet<i64>,
    skip_restart: BTreeSet<String>,
    restarted: bool,
    t0: f64,
    round: i64,
}

impl Runner<'_> {
    fn check_restart(&mut self) -> bool {
        if self.watcher
            && let Some(lbl) = self.w.watcher_take_restart()
        {
            self.skip_restart.insert(lbl);
            self.restarted = true;
        }
        self.restarted
    }

    fn interrupted(&mut self) -> RunOutcome {
        self.w.log(MSG_INTERRUPTED);
        RunOutcome::Interrupted
    }

    fn ensure_window(&mut self, title: &str) -> Option<f64> {
        if self.w.is_window_active(title) {
            return Some(0.0);
        }
        let start = self.w.now();
        let mut warned = false;
        loop {
            if self.w.find_window(title) {
                self.w.focus_window(title);
                if self.w.is_window_active(title) {
                    if warned {
                        self.w.log("  Janela ativa de novo; continuando.");
                    }
                    return Some(self.w.now() - start);
                }
            }
            if !warned {
                self.w.log(&format!(
                    "  A janela {} não está ativa; aguardando ({} ou mouse no canto para parar)...",
                    window_label(title),
                    self.op.nome_parar
                ));
                warned = true;
            }
            if self.w.abort() {
                return None;
            }
            let max_wait = self.op.espera_janela;
            if max_wait != 0.0 && self.w.now() - start > max_wait {
                self.w.log(&format!(
                    "  A janela {} não ficou ativa em {}s; parando.",
                    window_label(title),
                    fmt_g(max_wait)
                ));
                return None;
            }
            self.w.sleep(0.3);
        }
    }

    fn wait_until(&mut self, target: f64, step: f64) -> Result<(), RunOutcome> {
        while self.w.now() - self.t0 < target {
            if self.w.abort() {
                return Err(self.interrupted());
            }
            if self.w.paused() {
                let Some(dt) = self.w.wait_pause() else {
                    return Err(self.interrupted());
                };
                self.t0 += dt;
            }
            if self.check_restart() {
                break;
            }
            self.w.sleep(step);
        }
        Ok(())
    }

    fn run_wheel(&mut self, n: usize, ev: &Value, x: i64, y: i64) -> Result<(), RunOutcome> {
        let steps = ev.get("passos").and_then(as_i64).unwrap_or(0);
        if steps == 0 {
            return Ok(());
        }
        let side = steps.signum();
        let count = steps.abs();
        let dur = num(ev, "duracao", 0.0).max(0.0);
        let gap = if count > 1 {
            (dur / (count - 1) as f64).clamp(0.01, 0.35) / self.vel
        } else {
            0.0
        };
        self.w.move_smooth(x, y, 0.2, 12);
        self.w.sleep(0.05);
        for i in 0..count {
            if self.w.abort() {
                return Err(self.interrupted());
            }
            self.w.wheel(side);
            if gap > 0.0 && i + 1 < count {
                self.w.sleep(gap);
            }
        }
        let arrow = if side > 0 { "↑" } else { "↓" };
        self.w.log(&format!(
            "  {n}/{} roda {arrow} ×{count} em ({x},{y})",
            self.events.len()
        ));
        Ok(())
    }

    fn run_marker(&mut self, n: usize, ev: &Value) -> Result<(), RunOutcome> {
        let name = py_str(ev.get("botao").or(Some(&Value::String(String::new()))));
        let until =
            py_str(ev.get("ate").or(Some(&Value::String("aparecer".into())))).to_lowercase();
        let verb = if until == "sumir" {
            "sumir"
        } else {
            "aparecer"
        };
        let timeout = fmt_g(num(ev, "timeout", 30.0));
        self.w.log(&format!(
            "  {n}/{} marcador: esperando [{name}] {verb} (até {timeout}s)",
            self.events.len()
        ));
        let (ok, dt) = self.w.wait_marker(ev, self.title.as_deref());
        let Some(ok) = ok else {
            return Err(self.interrupted());
        };
        self.t0 += dt;
        if !ok {
            let on_timeout = py_str(
                ev.get("ao_estourar")
                    .or(Some(&Value::String("avisar".into()))),
            )
            .to_lowercase();
            self.w.alert(
                "marcador estourou",
                &format!("[{name}] não ficou {verb} em {timeout}s (ao_estourar: {on_timeout})"),
            );
            if on_timeout == "parar" {
                self.w.log("Reprodução interrompida pelo marcador.");
                return Err(RunOutcome::Failed);
            }
        }
        Ok(())
    }

    fn run_event(&mut self, n: usize, ev: &Value) -> Result<(), RunOutcome> {
        let total = self.events.len();
        if kind_of(ev) == "tecla" {
            let vk = ev.get("vk").and_then(as_i64).unwrap_or(0);
            let down = ev.get("estado").and_then(Value::as_str) == Some("baixo");
            self.w.key(vk, down);
            if down {
                self.held.insert(vk);
            } else {
                self.held.remove(&vk);
            }
            let name = ev
                .get("tecla")
                .map_or_else(|| vk.to_string(), |v| py_str(Some(v)));
            self.w.log(&format!(
                "  {n}/{total} tecla {name} {}",
                if down { "↓" } else { "↑" }
            ));
            return Ok(());
        }
        let rect = self.w.window_rect(self.title.as_deref());
        let (x, y) = event_point(ev, "", rect);
        if kind_of(ev) == "roda" {
            return self.run_wheel(n, ev, x, y);
        }
        let right = ev.get("mouse").and_then(Value::as_str) == Some("direito");
        let dur = num(ev, "duracao", 0.08);
        self.w.move_smooth(x, y, 0.2, 12);
        self.w.sleep(0.05);
        self.w.mouse(right, true);
        if kind_of(ev) == "arrasto" {
            let (x2, y2) = event_point(ev, "2", rect);
            self.w.sleep(0.08);
            self.w.move_smooth(
                x2,
                y2,
                0.2_f64.max(dur / self.vel),
                12_i64.max((dur * 40.0) as i64),
            );
            self.w.sleep(0.1);
        } else {
            #[allow(clippy::manual_clamp)]
            let pause = dur.max(0.04).min(0.3);
            self.w.sleep(pause);
        }
        self.w.mouse(right, false);
        let btn_tag = match ev.get("botao") {
            Some(b) if truthy(b) => format!(" [{}]", py_str(Some(b))),
            _ => String::new(),
        };
        self.w.log(&format!(
            "  {n}/{total} {} em ({x},{y}){btn_tag}",
            kind_of(ev)
        ));
        let b = match ev.get("botao") {
            Some(b) if truthy(b) => py_str(Some(b)),
            _ => "(sem botão)".to_string(),
        };
        self.w.click_done(&b, kind_of(ev) == "arrasto");
        Ok(())
    }

    fn run_body(&mut self) -> RunOutcome {
        if self.watcher {
            self.w.watcher_start();
        }
        while self.repeats == 0 || self.round < self.repeats {
            self.round += 1;
            if self.round > 1 {
                self.w.new_match();
            }
            if self.repeats != 1 {
                let of = if self.repeats != 0 {
                    format!("/{}", self.repeats)
                } else {
                    String::new()
                };
                self.w.log(&format!("— Volta {}{of} —", self.round));
            }
            self.restarted = false;
            if self.watcher
                && let Some(p) = self.w.watcher_take_restart()
            {
                self.skip_restart.insert(p);
            }
            self.t0 = self.w.now();
            for i in 0..self.events.len() {
                let n = i + 1;
                let target = num(&self.events[i], "t", 0.0) / self.vel;
                if let Err(r) = self.wait_until(target, 0.005) {
                    return r;
                }
                if self.restarted {
                    break;
                }
                if self.w.abort() {
                    return self.interrupted();
                }
                let Some(dt) = self.w.wait_pause() else {
                    return self.interrupted();
                };
                self.t0 += dt;
                if self.op.checar_janela
                    && let Some(t) = self.title.as_deref()
                {
                    let t_owned = t.to_string();
                    let Some(dt) = self.ensure_window(&t_owned) else {
                        return self.interrupted();
                    };
                    self.t0 += dt;
                }
                if self.watcher {
                    let Some(dt) = self.w.watcher_wait_free() else {
                        return self.interrupted();
                    };
                    self.t0 += dt;
                    if self.check_restart() {
                        break;
                    }
                }
                let ev = self.events[i].clone();
                if kind_of(&ev) == "aguardar" {
                    if let Err(r) = self.run_marker(n, &ev) {
                        return r;
                    }
                    continue;
                }
                let ev = &ev;
                if kind_of(ev) != "tecla"
                    && let Some(b) = ev.get("botao").and_then(Value::as_str)
                    && self.skip_restart.remove(b)
                {
                    self.w.log(&format!(
                        "  {n}/{} {} em [{b}] pulado: já foi clicado automaticamente",
                        self.events.len(),
                        kind_of(ev)
                    ));
                    continue;
                }
                if let Err(r) = self.run_event(n, ev) {
                    return r;
                }
            }
            if self.tail > 0.0 && !self.restarted {
                self.w.log(&format!(
                    "  aguardando o fim da gravação (mais {:.0} s depois da última ação)",
                    self.tail / self.vel
                ));
                let target_end = (self.t_last + self.tail) / self.vel;
                if let Err(r) = self.wait_until(target_end, 0.05) {
                    return r;
                }
            }
            if self.restarted {
                for vk in std::mem::take(&mut self.held) {
                    self.w.key(vk, false);
                }
                let end_tag = if self.repeats == 0 || self.round < self.repeats {
                    ""
                } else {
                    " (fim das voltas)"
                };
                self.w.log(&format!(
                    "  Botão de reinício clicado: recomeçando a gravação do início{end_tag}."
                ));
                if self.op.som {
                    self.w.sound("volta");
                }
                continue;
            }
            self.skip_restart.clear();
            if self.op.som {
                self.w.sound("volta");
            }
            if self.repeats == 0 || self.round < self.repeats {
                let end = self.w.now() + self.op.pausa_loop.max(0.0);
                while self.w.now() < end {
                    if self.w.abort() {
                        return self.interrupted();
                    }
                    self.w.sleep(0.02);
                }
            }
        }
        RunOutcome::Completed
    }
}

pub fn play_recording(
    data: &Map<String, Value>,
    op: &PlaybackOptions,
    world: &mut dyn PlaybackWorld,
) -> Result<RunOutcome, String> {
    let all: Vec<Value> = data
        .get("eventos")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let t_last = all.iter().map(|e| num(e, "t", 0.0)).fold(0.0_f64, f64::max);
    let tail = data
        .get("cauda")
        .filter(|v| truthy(v))
        .and_then(as_f64)
        .map_or(0.0, |c| c.clamp(0.0, 86400.0));
    let events: Vec<Value> = if op.teclas {
        all
    } else {
        all.into_iter().filter(|e| kind_of(e) != "tecla").collect()
    };
    if events.is_empty() {
        return Err("A gravação não tem eventos.".into());
    }
    if events.iter().any(|e| kind_of(e) == "aguardar") && !Path::new(&op.pasta).is_dir() {
        world.log(&format!(
            "Aviso: a gravação tem marcadores de verificação, mas a pasta '{}' não existe.",
            op.pasta
        ));
    }
    let vel = op.velocidade.max(0.1);
    let title = op.janela.clone().or_else(|| {
        data.get("janela")
            .and_then(|j| j.get("titulo").or_else(|| j.as_str().map(|_| j)))
            .filter(|t| truthy(t))
            .map(|t| py_str(Some(t)))
    });
    match (&title, op.checar_janela) {
        (None, true) => world.log(
            "Aviso: a gravação não tem janela; não dá para conferir se o jogo está ativo (use --janela \"Título\").",
        ),
        (Some(t), true) => world.log(&format!(
            "Só age com a janela {} ativa (--sem-checar-janela desliga).",
            window_label(t)
        )),
        _ => {}
    }
    for warn in world.check_resolution(data, title.as_deref()) {
        world.log(&format!(
            "⚠ Ambiente diferente da gravação: {warn}. Pontos por fração da janela se ajustam; coordenadas fixas podem errar (regrave se algo ficar torto)."
        ));
    }
    let repeats = op.loop_.map_or(1, |l| l.max(0));
    for i in (1..=(op.atraso as i64)).rev() {
        if world.abort() {
            world.log(MSG_INTERRUPTED);
            return Ok(RunOutcome::Interrupted);
        }
        world.log(&format!(
            "Reproduzindo em {i}... ({} ou mouse no canto superior esquerdo para parar)",
            op.nome_parar
        ));
        if op.som {
            world.sound("tique");
        }
        for _ in 0..20 {
            if world.abort() {
                world.log(MSG_INTERRUPTED);
                return Ok(RunOutcome::Interrupted);
            }
            world.sleep(0.05);
        }
    }
    if world.abort() {
        world.log(MSG_INTERRUPTED);
        return Ok(RunOutcome::Interrupted);
    }
    if op.som {
        world.sound("repro_inicio");
    }
    let suffix = if repeats == 0 {
        format!(" em loop ({} para parar).", op.nome_parar)
    } else if repeats > 1 {
        format!(", {repeats} vez(es).")
    } else {
        ".".to_string()
    };
    world.log(&format!(
        "▶ Reproduzindo {} evento(s) a {}x{suffix}",
        events.len(),
        fmt_g(vel)
    ));

    let mut watcher = false;
    if op.auto_detect {
        let names = world.watcher_names();
        if !names.is_empty() {
            if Path::new(&op.pasta).is_dir() {
                watcher = true;
                world.log(&format!(
                    "auto_detect ligado para: {} (a reprodução espera enquanto eles estiverem à vista).",
                    names.join(", ")
                ));
            } else {
                world.log(&format!(
                    "Aviso: pasta '{}' não existe; auto_detect desligado.",
                    op.pasta
                ));
            }
        }
    }
    let t0 = world.now();
    let mut r = Runner {
        w: world,
        op,
        vel,
        title,
        events,
        t_last,
        tail,
        repeats,
        watcher,
        held: BTreeSet::new(),
        skip_restart: BTreeSet::new(),
        restarted: false,
        t0,
        round: 0,
    };
    let outcome = r.run_body();
    if op.som {
        r.w.sound("repro_fim");
    }
    if r.watcher {
        r.w.watcher_stop();
    }
    if !op.manter_teclas {
        for vk in std::mem::take(&mut r.held) {
            r.w.key(vk, false);
        }
    }
    if outcome == RunOutcome::Completed {
        if r.watcher {
            let n = r.w.watcher_clicks();
            r.w.log(&format!(
                "auto_detect: {n} clique(s) automático(s) durante a reprodução."
            ));
        }
        r.w.log("Reprodução concluída.");
    }
    Ok(outcome)
}

pub fn play_slice(
    data: &Map<String, Value>,
    from: usize,
    to: usize,
    op: &PlaybackOptions,
    world: &mut dyn PlaybackWorld,
) -> Result<RunOutcome, String> {
    let all: Vec<Value> = data
        .get("eventos")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    if from >= all.len() || to < from {
        return Err("Selecione os eventos a executar.".into());
    }
    let end = to.min(all.len() - 1);
    let base = num(&all[from], "t", 0.0);
    let slice: Vec<Value> = all[from..=end]
        .iter()
        .map(|e| {
            let mut c = e.clone();
            if let Some(o) = c.as_object_mut() {
                o.insert(
                    "t".into(),
                    serde_json::json!((num(e, "t", 0.0) - base).max(0.0)),
                );
            }
            c
        })
        .collect();
    let mut d = data.clone();
    d.insert("eventos".into(), Value::Array(slice));
    d.insert("cauda".into(), serde_json::json!(0.0));
    let op = PlaybackOptions {
        loop_: None,
        auto_detect: false,
        teclas: true,
        ..op.clone()
    };
    play_recording(&d, &op, world)
}
