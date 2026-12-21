//! Automatic scanner state machine (`varredura`) with `confirmar_cinza` fixed on click rules.

use crate::conditions::{FlowStateMachine, VisibilityTracker, check_rule_conditions};
use crate::py::{fmt_g, round_ties_even};
use crate::robustness::StallDetector;
use crate::rules::{
    Anchor, GroupPicker, MatchState, NON_CLICKABLE_ACTIONS, Rule, Rules, format_csv_row,
    resolve_target,
};
use crate::target::window_label;
use crate::vision_types::{LabeledHit, Region};
use std::collections::{BTreeMap, HashMap, VecDeque};

const NEVER: f64 = -1e9;

#[derive(Clone, Debug)]
pub struct FrameImage {
    pub w: usize,
    pub h: usize,
    pub bgr: Vec<u8>,
}

#[must_use]
pub fn mean_saturation(img: &FrameImage, hit: &LabeledHit) -> f64 {
    let x0 = (hit.x.max(0) as usize).min(img.w);
    let y0 = (hit.y.max(0) as usize).min(img.h);
    let x1 = ((hit.x + hit.w).max(0) as usize).min(img.w);
    let y1 = ((hit.y + hit.h).max(0) as usize).min(img.h);
    if x1 <= x0 || y1 <= y0 {
        return 0.0;
    }
    let mut sum = 0.0_f64;
    let mut count = 0usize;
    for y in y0..y1 {
        for x in x0..x1 {
            let idx = (y * img.w + x) * 3;
            let b = img.bgr[idx];
            let g = img.bgr[idx + 1];
            let r = img.bgr[idx + 2];
            let max_c = r.max(g).max(b);
            let min_c = r.min(g).min(b);
            let sat = if max_c == 0 {
                0.0
            } else {
                255.0 * f64::from(max_c - min_c) / f64::from(max_c)
            };
            sum += sat;
            count += 1;
        }
    }
    if count == 0 { 0.0 } else { sum / count as f64 }
}

#[must_use]
pub fn is_gray_drop(before: f64, after: f64, drop_ratio: f64) -> Option<bool> {
    if before < 15.0 {
        return None;
    }
    Some(after <= before * drop_ratio)
}

pub struct Rng(u64);

impl Rng {
    #[must_use]
    pub fn new(seed: u64) -> Self {
        Self(seed | 1)
    }

    #[must_use]
    pub fn from_clock() -> Self {
        let n = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(88_172_645_463_325_252, |d| d.as_nanos() as u64);
        Self::new(n)
    }

    pub fn next_unit(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }

    pub fn between(&mut self, a: f64, b: f64) -> f64 {
        a + (b - a) * self.next_unit()
    }
}

#[derive(Clone, Debug)]
pub struct ScannerOptions {
    pub titulo_janela: Option<String>,
    pub intervalo: f64,
    pub cooldown: f64,
    pub max_cliques: i64,
    pub duracao: f64,
    pub espera_hover: f64,
    pub hold: f64,
    pub deslocamento: (i64, i64),
    pub jitter: f64,
    pub foco: bool,
    pub estacionar: bool,
    pub destino_estacionar: Option<(i64, i64)>,
    pub variacao: f64,
    pub janela_max: f64,
    pub inatividade: f64,
    pub ao_travar: String,
    pub tela_parada: f64,
    pub depurar: bool,
    pub imagem: bool,
}

impl Default for ScannerOptions {
    fn default() -> Self {
        Self {
            titulo_janela: None,
            intervalo: 1.5,
            cooldown: 10.0,
            max_cliques: 0,
            duracao: 0.0,
            espera_hover: 0.25,
            hold: 0.08,
            deslocamento: (0, 0),
            jitter: 0.0,
            foco: true,
            estacionar: true,
            destino_estacionar: None,
            variacao: 0.0,
            janela_max: 120.0,
            inatividade: 0.0,
            ao_travar: "avisar".into(),
            tela_parada: 0.0,
            depurar: false,
            imagem: true,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct ScannerTelemetry {
    pub partidas: i64,
    pub cliques: BTreeMap<String, i64>,
    pub arrastos: BTreeMap<String, i64>,
    pub falhas: BTreeMap<String, i64>,
    pub avisos: Vec<String>,
    pub ultimo: Option<String>,
    pub escala: Option<f64>,
}

impl ScannerTelemetry {
    pub fn record_click(&mut self, label: &str, is_drag: bool) {
        let map = if is_drag {
            &mut self.arrastos
        } else {
            &mut self.cliques
        };
        *map.entry(label.to_string()).or_insert(0) += 1;
        self.ultimo = Some(label.to_string());
    }

    pub fn record_failure(&mut self, label: &str) {
        *self.falhas.entry(label.to_string()).or_insert(0) += 1;
    }

    pub fn record_warning(&mut self, text: &str) {
        self.avisos.push(text.to_string());
        if self.avisos.len() > 200 {
            let drop_n = self.avisos.len() - 200;
            self.avisos.drain(..drop_n);
        }
    }

    pub fn record_match(&mut self) {
        self.partidas += 1;
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ScannerStatus {
    pub segundos: f64,
    pub partida: i64,
    pub acoes: i64,
    pub ultimo: Option<String>,
    pub etapa: Option<String>,
    pub escala: Option<f64>,
    pub avisos: usize,
}

#[derive(Clone, Debug)]
pub struct ScannerOutcome {
    pub acoes: i64,
    pub motivo: String,
    pub telemetria: ScannerTelemetry,
    pub duracao: f64,
    pub pausado: f64,
}

struct HealthMonitor {
    no_detection_sec: f64,
    score_drop: f64,
    scale_jump: f64,
    last_detection: f64,
    scores: HashMap<String, VecDeque<f64>>,
    baseline: HashMap<String, f64>,
    scale_ref: Option<f64>,
    warned_at: HashMap<String, f64>,
}

impl HealthMonitor {
    fn new(now: f64) -> Self {
        Self {
            no_detection_sec: 120.0,
            score_drop: 0.12,
            scale_jump: 0.25,
            last_detection: now,
            scores: HashMap::new(),
            baseline: HashMap::new(),
            scale_ref: None,
            warned_at: HashMap::new(),
        }
    }

    fn emit(&mut self, out: &mut Vec<String>, key: &str, msg: String, every: f64, now: f64) {
        if now - self.warned_at.get(key).copied().unwrap_or(NEVER) >= every {
            self.warned_at.insert(key.to_string(), now);
            out.push(msg);
        }
    }

    fn observe(&mut self, scores: &[(&str, f64)], scale: Option<f64>, now: f64) -> Vec<String> {
        let mut out = vec![];
        if !scores.is_empty() {
            self.last_detection = now;
        } else if now - self.last_detection > self.no_detection_sec {
            let m = format!(
                "nenhum botão reconhecido há {}s (jogo em outra tela? janela errada? imagens desatualizadas?)",
                (now - self.last_detection) as i64
            );
            self.emit(&mut out, "nada", m, 120.0, now);
        }
        for (name, sc) in scores {
            let (avg, n) = if let Some(q) = self.scores.get_mut(*name) {
                q.push_back(*sc);
                if q.len() > 20 {
                    q.pop_front();
                }
                (q.iter().sum::<f64>() / q.len() as f64, q.len())
            } else {
                let q = self.scores.entry((*name).to_string()).or_default();
                q.push_back(*sc);
                (*sc, 1)
            };
            match self.baseline.get(*name).copied() {
                None if n >= 5 => {
                    self.baseline.insert((*name).to_string(), avg);
                }
                Some(r) if n >= 5 && r - avg > self.score_drop => {
                    let m = format!(
                        "a certeza de '{name}' caiu de {r:.2} para {avg:.2}: o visual do botão pode ter mudado (refaça a imagem do botão)"
                    );
                    self.emit(&mut out, &format!("score:{name}"), m, 120.0, now);
                }
                _ => {}
            }
        }
        if let Some(e) = scale {
            match self.scale_ref {
                None => self.scale_ref = Some(e),
                Some(r) if (e - r).abs() / r > self.scale_jump => {
                    let m = format!(
                        "a escala mudou de {r:.2} para {e:.2} (janela redimensionada? zoom do jogo?)"
                    );
                    self.emit(&mut out, "escala", m, 30.0, now);
                    self.scale_ref = Some(e);
                }
                _ => {}
            }
        }
        out
    }
}

struct Watchdog {
    window_max: f64,
    errors_max: i64,
    inactivity: f64,
    window_lost_at: Option<f64>,
    errors: i64,
    last_action: f64,
}

impl Watchdog {
    fn new(window_max: f64, errors_max: i64, inactivity: f64, now: f64) -> Self {
        Self {
            window_max,
            errors_max,
            inactivity,
            window_lost_at: None,
            errors: 0,
            last_action: now,
        }
    }

    fn window(&mut self, present: bool, now: f64) -> Option<String> {
        if present {
            self.window_lost_at = None;
            return None;
        }
        let since = *self.window_lost_at.get_or_insert(now);
        if self.window_max > 0.0 && now - since > self.window_max {
            return Some(format!(
                "a janela do jogo sumiu há mais de {}s (jogo fechado?)",
                fmt_g(self.window_max)
            ));
        }
        None
    }

    fn error(&mut self, msg: &str) -> Option<String> {
        self.errors += 1;
        (self.errors >= self.errors_max).then(|| {
            format!(
                "{} erros seguidos ao capturar/detectar (último: {msg})",
                self.errors
            )
        })
    }

    fn ok(&mut self) {
        self.errors = 0;
    }

    fn action(&mut self, now: f64) {
        self.last_action = now;
    }

    fn shift_action(&mut self, seconds: f64) {
        self.last_action += seconds;
    }

    fn stalled(&self, now: f64) -> Option<String> {
        (self.inactivity > 0.0 && now - self.last_action > self.inactivity).then(|| {
            format!(
                "nenhuma ação há mais de {}s (jogo travado?)",
                fmt_g(self.inactivity)
            )
        })
    }
}

struct ReconnectLimiter {
    max: usize,
    window: f64,
    marks: Vec<f64>,
}

impl ReconnectLimiter {
    fn new(max: usize, window: f64) -> Self {
        Self {
            max,
            window,
            marks: vec![],
        }
    }

    fn record(&mut self, now: f64) -> bool {
        let w = self.window;
        self.marks.retain(|t| now - t <= w);
        self.marks.push(now);
        self.marks.len() <= self.max
    }
}

#[must_use]
pub fn click_point(h: &LabeledHit, dx: i64, dy: i64) -> (i64, i64) {
    let (cx, cy) = h.center();
    (
        cx + round_ties_even(dx as f64 * h.scale),
        cy + round_ties_even(dy as f64 * h.scale),
    )
}

#[derive(Clone, Debug)]
pub struct ClickRequest {
    pub hit: LabeledHit,
    pub alvo: (i64, i64),
    pub lado_x: i64,
    pub espera_hover: f64,
    pub hold: f64,
    pub arrastar_para: Option<(i64, i64)>,
    pub foco: bool,
    pub estacionar: bool,
    pub destino_estacionar: Option<(i64, i64)>,
    pub regiao: Option<Region>,
    pub origem: (i64, i64),
    pub conferir: bool,
}

pub trait ScannerScene {
    fn now(&mut self) -> f64;
    fn sleep(&mut self, seconds: f64);
    fn stop_requested(&mut self) -> bool;
    fn wait_pause(&mut self) -> Option<f64>;
    fn window_rect(&mut self, title: &str) -> Option<Region>;
    fn window_resized(&mut self, _ratio: f64) {}
    fn scale_current(&mut self) -> Option<f64> {
        None
    }
    fn capture(&mut self, region: Option<Region>) -> Result<(FrameImage, (i64, i64)), String>;
    fn detect(&mut self, img: &FrameImage, now: f64) -> Result<Vec<LabeledHit>, String>;
    fn inside_screen(&mut self, point: (i64, i64)) -> bool;
    fn click(&mut self, req: &ClickRequest) -> Result<bool, String>;
    fn preview(&mut self, _img: &FrameImage, _hits: &[LabeledHit]) {}
    fn log(&mut self, text: &str);
    fn log_csv_row(&mut self, _row: &str) {}
    fn alert(&mut self, _reason: &str, _text: &str, _region: Option<Region>) {}
    fn status(&mut self, _s: &ScannerStatus) {}
    fn now_hms(&mut self) -> String {
        chrono::Local::now().format("%H:%M:%S").to_string()
    }
}

struct CapturedScene {
    img: FrameImage,
    origin: (i64, i64),
    region: Option<Region>,
    game_rect: Option<Region>,
    hits: Vec<LabeledHit>,
}

pub struct AutoScanner {
    pub op: ScannerOptions,
    pub regras: Rules,
    pub fluxo: Option<FlowStateMachine>,
    pub estado: MatchState,
    pub tel: ScannerTelemetry,
    pub acoes: i64,
    pub pausado: f64,
    pub inicio: f64,
    pub inicio_real: f64,
    pub motivo: String,
    padrao_regra: Rule,
    vis: VisibilityTracker,
    escolhedor: GroupPicker,
    saude: HealthMonitor,
    vig: Watchdog,
    vigia_tela: StallDetector,
    limite_recon: ReconnectLimiter,
    ancoras: HashMap<String, Anchor>,
    recentes: HashMap<String, f64>,
    avisos: HashMap<String, f64>,
    sorteio: Rng,
    rect_anterior: Option<Region>,
    janela_sumida: bool,
    escala_anunciada: Option<f64>,
    ultimo_status: f64,
    encerrar: bool,
}

impl AutoScanner {
    #[must_use]
    pub fn new(
        op: ScannerOptions,
        rules: Rules,
        flow: Option<FlowStateMachine>,
        now: f64,
        seed: Option<u64>,
    ) -> Self {
        let inat = op.inatividade;
        let jmax = op.janela_max;
        let tpar = op.tela_parada;
        Self {
            op,
            regras: rules,
            fluxo: flow,
            estado: MatchState::default(),
            tel: ScannerTelemetry::default(),
            acoes: 0,
            pausado: 0.0,
            inicio: now,
            inicio_real: now,
            motivo: "parado".into(),
            padrao_regra: Rule::default(),
            vis: VisibilityTracker::default(),
            escolhedor: GroupPicker::new(2.0, 5.0),
            saude: HealthMonitor::new(now),
            vig: Watchdog::new(jmax, 5, inat, now),
            vigia_tela: StallDetector::new(tpar),
            limite_recon: ReconnectLimiter::new(5, 600.0),
            ancoras: HashMap::new(),
            recentes: HashMap::new(),
            avisos: HashMap::new(),
            sorteio: seed.map_or_else(Rng::from_clock, Rng::new),
            rect_anterior: None,
            janela_sumida: false,
            escala_anunciada: None,
            ultimo_status: now,
            encerrar: false,
        }
    }

    fn rule_for(&self, label: &str) -> &Rule {
        self.regras.get(label).unwrap_or(&self.padrao_regra)
    }

    fn vary(&mut self, base: f64) -> f64 {
        if self.op.variacao <= 0.0 || base <= 0.0 {
            return base;
        }
        let f = self
            .sorteio
            .between(1.0 - self.op.variacao, 1.0 + self.op.variacao);
        (base * f).max(0.0)
    }

    fn csv(
        &self,
        c: &mut dyn ScannerScene,
        kind: &str,
        btn: &str,
        x: Option<i64>,
        y: Option<i64>,
        x2: Option<i64>,
        y2: Option<i64>,
        detail: &str,
    ) {
        let elapsed = (c.now() - self.inicio_real).max(0.0);
        let row = format_csv_row(&[
            c.now_hms(),
            format!("{elapsed:.2}"),
            kind.to_string(),
            btn.to_string(),
            x.map_or(String::new(), |v| v.to_string()),
            y.map_or(String::new(), |v| v.to_string()),
            x2.map_or(String::new(), |v| v.to_string()),
            y2.map_or(String::new(), |v| v.to_string()),
            detail.to_string(),
        ]);
        c.log_csv_row(&row);
    }

    fn say(c: &mut dyn ScannerScene, msg: &str) {
        let hms = c.now_hms();
        c.log(&format!("[{hms}] {msg}"));
    }

    fn warn_health(&mut self, c: &mut dyn ScannerScene, msg: &str) {
        let hms = c.now_hms();
        c.log(&format!("[{hms}] ⚠ {msg}"));
        self.tel.record_warning(msg);
    }

    fn alert_once(
        &mut self,
        c: &mut dyn ScannerScene,
        key: &str,
        reason: &str,
        text: &str,
        every: f64,
        region: Option<Region>,
        now: f64,
    ) {
        let k = format!("alerta:{key}");
        if now - self.avisos.get(&k).copied().unwrap_or(NEVER) >= every {
            self.avisos.insert(k, now);
            c.log(&format!("[ALERTA] {reason}: {text}"));
            self.tel.record_warning(&format!("{reason}: {text}"));
            c.alert(reason, text, region);
        }
    }

    fn warn_once(&mut self, c: &mut dyn ScannerScene, key: &str, msg: &str, every: f64, now: f64) {
        if now - self.avisos.get(key).copied().unwrap_or(NEVER) >= every {
            self.avisos.insert(key.to_string(), now);
            Self::say(c, msg);
        }
    }

    pub fn run(&mut self, c: &mut dyn ScannerScene) -> ScannerOutcome {
        while !self.encerrar {
            self.step(c);
        }
        c.log(&format!("Fim. Total de ações: {}", self.acoes));
        self.emit_status(c, true);
        let end = c.now();
        ScannerOutcome {
            acoes: self.acoes,
            motivo: self.motivo.clone(),
            telemetria: self.tel.clone(),
            duracao: (end - self.inicio_real - self.pausado).max(0.0),
            pausado: self.pausado,
        }
    }

    fn finish(&mut self, reason: &str) {
        self.encerrar = true;
        self.motivo = reason.to_string();
    }

    fn emit_status(&mut self, c: &mut dyn ScannerScene, force: bool) {
        let now = c.now();
        if !force && now - self.ultimo_status < 1.0 {
            return;
        }
        self.ultimo_status = now;
        let s = ScannerStatus {
            segundos: (now - self.inicio).max(0.0),
            partida: self.estado.match_num,
            acoes: self.acoes,
            ultimo: self.tel.ultimo.clone(),
            etapa: self.fluxo.as_ref().and_then(|f| f.current.clone()),
            escala: self.tel.escala,
            avisos: self.tel.avisos.len(),
        };
        c.status(&s);
    }

    pub fn step(&mut self, c: &mut dyn ScannerScene) {
        if !self.can_continue(c) {
            self.encerrar = true;
            return;
        }
        let Some(scene) = self.capture_step(c) else {
            return;
        };
        let now = c.now();
        if !self.observe(c, &scene, now) {
            self.encerrar = true;
            return;
        }
        self.mark_match_start(c, &scene.hits);
        let hits = self.escolhedor.filter(&scene.hits, &self.regras, now);
        for h in hits {
            if !self.act(c, &h, &scene, now) {
                self.encerrar = true;
                return;
            }
        }
        self.emit_status(c, false);
        let wait = self.vary(self.op.intervalo);
        c.sleep(wait);
    }

    fn can_continue(&mut self, c: &mut dyn ScannerScene) -> bool {
        if c.stop_requested() {
            c.log("Parado pelo botão da janela.");
            self.finish("parado");
            return false;
        }
        let Some(waited) = c.wait_pause() else {
            c.log("Interrompido durante a pausa.");
            self.finish("parado");
            return false;
        };
        self.inicio += waited;
        if waited > 0.0 {
            self.pausado += waited;
            self.vigia_tela.reset();
        }
        self.vig.shift_action(waited);
        let now = c.now();
        if self.op.duracao > 0.0 && now - self.inicio > self.op.duracao {
            self.finish("concluído");
            return false;
        }
        if let Some(stalled) = self.vig.stalled(now) {
            self.tel.record_warning(&stalled);
            if self.op.ao_travar == "parar" {
                Self::say(c, &format!("{stalled}; encerrando (ao travar: parar)."));
                self.finish("travado");
                return false;
            }
            self.warn_once(c, "inatividade", &stalled, 60.0, now);
            self.alert_once(
                c,
                "inatividade",
                "possível travamento",
                &stalled,
                600.0,
                None,
                now,
            );
        }
        true
    }

    fn check_window(
        &mut self,
        c: &mut dyn ScannerScene,
    ) -> Result<(Option<Region>, Option<Region>), ()> {
        let Some(title) = self.op.titulo_janela.clone().filter(|t| !t.is_empty()) else {
            return Ok((None, None));
        };
        let now = c.now();
        let Some(rect) = c.window_rect(&title).filter(|r| r.2 > 0 && r.3 > 0) else {
            if let Some(end_msg) = self.vig.window(false, now) {
                Self::say(c, &format!("{end_msg}; encerrando."));
                self.tel.record_warning(&end_msg);
                c.alert("janela sumiu", &end_msg, None);
                self.finish("janela sumiu");
                return Err(());
            }
            if !self.janela_sumida {
                Self::say(
                    c,
                    &format!(
                        "janela {} não encontrada (ou minimizada); aguardando...",
                        window_label(&title)
                    ),
                );
            }
            self.janela_sumida = true;
            c.sleep(1.0);
            return Err(());
        };
        self.vig.window(true, now);
        if self.janela_sumida {
            Self::say(c, "janela encontrada de novo.");
            self.janela_sumida = false;
        }
        if let Some(prev) = self.rect_anterior
            && prev.2 != rect.2
            && prev.2 > 0
        {
            c.window_resized(rect.2 as f64 / prev.2 as f64);
            Self::say(
                c,
                &format!(
                    "janela redimensionada ({}x{} -> {}x{}); reajustando a escala",
                    prev.2, prev.3, rect.2, rect.3
                ),
            );
        }
        self.rect_anterior = Some(rect);
        Ok((Some(rect), Some(rect)))
    }

    fn capture_step(&mut self, c: &mut dyn ScannerScene) -> Option<CapturedScene> {
        let (region, game_rect) = self.check_window(c).ok()?;
        let now = c.now();
        let read = c
            .capture(region)
            .and_then(|(img, origin)| c.detect(&img, now).map(|hits| (img, origin, hits)));
        let (img, origin, hits) = match read {
            Ok(t) => t,
            Err(e) => {
                if let Some(end_msg) = self.vig.error(&e) {
                    Self::say(c, &format!("{end_msg}; encerrando."));
                    self.tel.record_warning(&end_msg);
                    self.finish("erros seguidos");
                    return None;
                }
                self.warn_once(
                    c,
                    "erro_cap",
                    &format!("erro ao capturar/detectar ({e}); tentando de novo"),
                    5.0,
                    now,
                );
                c.sleep(2.0);
                return None;
            }
        };
        self.vig.ok();
        c.preview(&img, &hits);
        if self.vigia_tela.observe(img.w, img.h, &img.bgr, now) {
            let msg = format!(
                "a tela não muda há mais de {}s (jogo travado?)",
                fmt_g(self.op.tela_parada)
            );
            if self.op.ao_travar == "parar" {
                self.tel.record_warning(&format!("tela parada: {msg}"));
                Self::say(c, &format!("{msg}; encerrando (ao travar: parar)."));
                c.alert("tela parada", &msg, region);
                self.finish("tela parada");
                return None;
            }
            self.alert_once(c, "tela_parada", "tela parada", &msg, 600.0, region, now);
        }
        Some(CapturedScene {
            img,
            origin,
            region,
            game_rect,
            hits,
        })
    }

    fn observe(&mut self, c: &mut dyn ScannerScene, scene: &CapturedScene, now: f64) -> bool {
        let scale = if self.op.imagem {
            c.scale_current()
        } else {
            None
        };
        if let Some(e) = scale
            && self.escala_anunciada.is_none_or(|a| (e - a).abs() > 0.01)
        {
            self.escala_anunciada = Some(e);
            Self::say(c, &format!("escala dos botões: {e:.2}"));
        }
        self.vis
            .update(scene.hits.iter().map(|h| h.label.as_str()), now);
        let scores: Vec<(&str, f64)> = scene
            .hits
            .iter()
            .map(|h| (h.label.as_str(), h.score))
            .collect();
        for m in self.saude.observe(&scores, scale, now) {
            self.warn_health(c, &m);
        }
        self.tel.escala = scale;
        if self.fluxo.is_some() {
            let visible = self.vis.currently_visible(now);
            let (new_stage, timed_out) = {
                let f = self.fluxo.as_mut().expect("flow present");
                (f.observe(&visible, now), f.check_timeout(now))
            };
            if let Some(ns) = new_stage {
                Self::say(c, &format!("etapa: {ns}"));
                self.csv(c, "etapa", &ns, None, None, None, None, "");
            }
            if let Some((st, sec)) = timed_out {
                let msg = format!(
                    "a etapa '{}' passou de {}s (ficou {sec:.0}s)",
                    st.name,
                    fmt_g(st.timeout_sec)
                );
                Self::say(c, &format!("⚠ {msg} (ao_estourar: {})", st.on_timeout));
                self.tel.record_warning(&msg);
                self.alert_once(
                    c,
                    &format!("etapa:{}", st.name),
                    "etapa demorou",
                    &msg,
                    300.0,
                    scene.region,
                    now,
                );
                self.csv(c, "timeout_etapa", &st.name, None, None, None, None, &msg);
                if st.on_timeout == "parar" {
                    self.finish("etapa estourou");
                    return false;
                }
                if st.on_timeout == "reiniciar" {
                    self.estado.reset_match();
                    self.tel.record_match();
                    if let Some(f) = self.fluxo.as_mut() {
                        f.reset(now);
                    }
                }
            }
        }
        let mut stop = false;
        for h in &scene.hits {
            let r = self.rule_for(&h.label).clone();
            if r.acao == "erro" {
                self.warn_once(
                    c,
                    &format!("erro:{}", h.label),
                    &format!(
                        "tela de erro detectada: '{}' (ao_ver: {})",
                        h.label, r.ao_ver
                    ),
                    30.0,
                    now,
                );
                self.tel
                    .record_warning(&format!("tela de erro: {}", h.label));
                self.csv(c, "erro_tela", &h.label, None, None, None, None, &r.ao_ver);
                self.alert_once(
                    c,
                    &format!("erro:{}", h.label),
                    "tela de erro",
                    &format!("'{}' (ao_ver: {})", h.label, r.ao_ver),
                    60.0,
                    scene.region,
                    now,
                );
                stop = stop || r.ao_ver == "parar";
                if r.ao_ver == "reconectar"
                    && !self.reconnect(c, &h.label, r.reconectar_com.as_deref(), now)
                {
                    stop = true;
                }
            } else if r.acao == "ancora" {
                let (ax, ay) = (scene.origin.0 + h.center().0, scene.origin.1 + h.center().1);
                self.ancoras.insert(
                    h.label.clone(),
                    (ax as f64, ay as f64, h.scale, h.scale, now),
                );
            }
        }
        if stop {
            c.log("Encerrando por causa da tela de erro.");
            self.finish("tela de erro");
            return false;
        }
        true
    }

    fn reconnect(
        &mut self,
        c: &mut dyn ScannerScene,
        error_screen: &str,
        button: Option<&str>,
        now: f64,
    ) -> bool {
        let key = format!("reconectar:{error_screen}");
        if now - self.avisos.get(&key).copied().unwrap_or(NEVER) < 30.0 {
            return true;
        }
        self.avisos.insert(key, now);
        if !self.limite_recon.record(now) {
            let text = format!(
                "mais de {} tentativas em {} min; encerrando",
                self.limite_recon.max,
                fmt_g(self.limite_recon.window / 60.0)
            );
            c.log(&format!("[ALERTA] reconexão falhou: {text}"));
            c.alert("reconexão falhou", &text, None);
            return false;
        }
        Self::say(
            c,
            &format!(
                "reconectando: recomeçando a partida{}.",
                button.map_or_default(|b| format!(" (botão '{b}')"))
            ),
        );
        self.estado.reset_match();
        self.tel.record_match();
        if let Some(f) = self.fluxo.as_mut() {
            f.reset(now);
        }
        true
    }

    fn mark_match_start(&mut self, c: &mut dyn ScannerScene, hits: &[LabeledHit]) {
        let visible = hits
            .iter()
            .any(|h| self.rule_for(&h.label).acao == "inicio");
        if visible && !self.estado.start_visible {
            self.estado.reset_match();
            let n = self.estado.match_num;
            Self::say(
                c,
                &format!("nova partida detectada (#{n}); contadores zerados"),
            );
            self.csv(
                c,
                "inicio_partida",
                "",
                None,
                None,
                None,
                None,
                &format!("partida {n}"),
            );
            self.tel.record_match();
        }
        self.estado.start_visible = visible;
    }

    fn is_ready(
        &mut self,
        c: &mut dyn ScannerScene,
        h: &LabeledHit,
        rule: &Rule,
        now: f64,
    ) -> Option<String> {
        if NON_CLICKABLE_ACTIONS.contains(&rule.acao.as_str())
            || rule.auto_detect == Some(false)
            || self.estado.gave_up.contains(&h.label)
        {
            return None;
        }
        if let Err(reason) = check_rule_conditions(
            &rule.requer,
            &rule.ignorar_se,
            rule.etapa.as_deref(),
            &self.vis,
            self.fluxo.as_ref(),
            now,
        ) {
            if self.op.depurar {
                self.warn_once(
                    c,
                    &format!("cond:{}", h.label),
                    &format!("[depurar] {} esperando: {reason}", h.label),
                    5.0,
                    now,
                );
            }
            return None;
        }
        if rule.vezes > 0 && self.estado.done.get(&h.label).copied().unwrap_or(0) >= rule.vezes {
            return None;
        }
        let (cx, cy) = h.center();
        let key = if rule.intervalo.is_some() || rule.vezes > 0 {
            h.label.clone()
        } else {
            format!("{}@{},{}", h.label, cx.div_euclid(20), cy.div_euclid(20))
        };
        let base = rule.intervalo.unwrap_or(self.op.cooldown);
        let mut wait = self.vary(base);
        if rule.reiniciar_loop {
            wait = wait.max(5.0);
        }
        if now - self.recentes.get(&key).copied().unwrap_or(NEVER) < wait {
            return None;
        }
        Some(key)
    }

    fn act(
        &mut self,
        c: &mut dyn ScannerScene,
        h: &LabeledHit,
        scene: &CapturedScene,
        now: f64,
    ) -> bool {
        let rule = self.rule_for(&h.label).clone();
        let Some(key) = self.is_ready(c, h, &rule, now) else {
            return true;
        };
        let (dxr, dyr) = (
            self.op.deslocamento.0 + rule.offset.0,
            self.op.deslocamento.1 + rule.offset.1,
        );
        let (cx, cy) = click_point(h, dxr, dyr);
        let (sx, sy) = (scene.origin.0 + cx, scene.origin.1 + cy);
        let is_drag = rule.acao == "arrastar";
        let mut target: Option<(i64, i64)> = None;
        if is_drag {
            match resolve_target(&rule, scene.game_rect, &self.ancoras, now, 5.0) {
                Err(reason) => {
                    self.warn_once(
                        c,
                        &format!("dest:{}", h.label),
                        &format!("{}: destino indisponível ({reason}); aguardando", h.label),
                        10.0,
                        now,
                    );
                    return true;
                }
                Ok(a) => {
                    if !c.inside_screen(a) {
                        self.warn_once(
                            c,
                            &format!("dest:{}", h.label),
                            &format!("{}: destino {a:?} fora da tela; ação adiada", h.label),
                            10.0,
                            now,
                        );
                        return true;
                    }
                    target = Some(a);
                }
            }
        }
        // Honor `confirmar_cinza` for both click and drag rules!
        let check_gray = rule.confirmar_cinza;
        let sat_before = if check_gray {
            mean_saturation(&scene.img, h)
        } else {
            0.0
        };
        let (mut px, mut py) = (sx, sy);
        if self.op.jitter > 0.0 {
            px = scene.origin.0
                + cx
                + round_ties_even(
                    self.sorteio.between(-self.op.jitter, self.op.jitter) * h.w as f64,
                );
            py = scene.origin.1
                + cy
                + round_ties_even(
                    self.sorteio.between(-self.op.jitter, self.op.jitter) * h.h as f64,
                );
        }
        let espera_hover = self.vary(self.op.espera_hover);
        let req = ClickRequest {
            hit: h.clone(),
            alvo: (px, py),
            lado_x: (scene.origin.0 + h.x - 40).max(20),
            espera_hover,
            hold: if is_drag {
                self.op.hold.max(0.15)
            } else {
                self.op.hold
            },
            arrastar_para: target,
            foco: self.op.foco,
            estacionar: self.op.estacionar,
            destino_estacionar: self.op.destino_estacionar,
            regiao: scene.region,
            origem: scene.origin,
            conferir: self.op.imagem,
        };
        let executed = match c.click(&req) {
            Ok(b) => b,
            Err(e) => {
                Self::say(c, &format!("{}: não consegui clicar ({e})", h.label));
                self.tel.record_failure(&h.label);
                return true;
            }
        };
        let (x2, y2) = target.map_or((None, None), |a| (Some(a.0), Some(a.1)));
        if !executed {
            Self::say(
                c,
                &format!("{}: botão mudou de lugar; ação cancelada", h.label),
            );
            self.csv(
                c,
                "cancelado",
                &h.label,
                Some(sx),
                Some(sy),
                None,
                None,
                "botão mudou de lugar",
            );
            self.tel.record_failure(&h.label);
            return true;
        }
        if self.recentes.len() > 512 {
            let cutoff = now - self.op.cooldown.max(60.0) * 4.0;
            self.recentes.retain(|_, t| *t >= cutoff);
        }
        self.recentes.insert(key, now);
        self.vig.action(now);
        self.tel.record_click(&h.label, is_drag);
        if rule.escolha.is_some() {
            self.escolhedor.lock(h, &self.regras, now);
        }
        let mut detail = String::new();
        if check_gray {
            let (ok, d) = self.confirm_gray(c, h, &rule, sat_before, scene, (sx, sy), target);
            detail = d;
            if !ok {
                return true;
            }
        }
        *self.estado.done.entry(h.label.clone()).or_insert(0) += 1;
        self.acoes += 1;
        let kind = if is_drag { "arrasto" } else { "clique" };
        let path_txt = target.map_or(String::new(), |a| format!(" -> ({}, {})", a.0, a.1));
        let extra = if detail.is_empty() {
            String::new()
        } else {
            format!("  [{detail}]")
        };
        Self::say(
            c,
            &format!(
                "{kind} #{}: {} em ({sx}, {sy}){path_txt}{extra}",
                self.acoes, h.label
            ),
        );
        self.csv(c, kind, &h.label, Some(sx), Some(sy), x2, y2, &detail);
        if rule.reiniciar_loop {
            self.estado.reset_match();
            let n = self.estado.match_num;
            Self::say(
                c,
                &format!(
                    "'{}' clicado: ciclo reiniciado (partida #{n}); contadores zerados",
                    h.label
                ),
            );
            self.csv(
                c,
                "inicio_partida",
                &h.label,
                None,
                None,
                None,
                None,
                "reiniciar_loop",
            );
            self.tel.record_match();
        }
        if self.op.max_cliques > 0 && self.acoes >= self.op.max_cliques {
            c.log("Limite de ações atingido.");
            self.finish("concluído");
            return false;
        }
        let pause = self.sorteio.between(0.3, 0.7);
        let pause = self.vary(pause);
        c.sleep(pause);
        true
    }

    fn confirm_gray(
        &mut self,
        c: &mut dyn ScannerScene,
        h: &LabeledHit,
        rule: &Rule,
        before: f64,
        scene: &CapturedScene,
        point: (i64, i64),
        target: Option<(i64, i64)>,
    ) -> (bool, String) {
        c.sleep(rule.espera_confirmacao);
        let after = match c.capture(scene.region) {
            Ok((img2, _)) => mean_saturation(&img2, h),
            Err(_) => before,
        };
        let res = is_gray_drop(before, after, rule.queda_saturacao);
        let detail = format!("saturação {before:.0}->{after:.0}");
        let hms = c.now_hms();
        let (x2, y2) = target.map_or((None, None), |a| (Some(a.0), Some(a.1)));
        match res {
            Some(false) => {
                self.tel.record_failure(&h.label);
                let tries = self.estado.attempts.get(&h.label).copied().unwrap_or(0) + 1;
                self.estado.attempts.insert(h.label.clone(), tries);
                let msg = if tries >= rule.tentativas {
                    self.estado.gave_up.insert(h.label.clone());
                    format!("não ficou cinza; desisti após {tries} tentativa(s)")
                } else {
                    format!(
                        "não ficou cinza; nova tentativa ({tries}/{})",
                        rule.tentativas
                    )
                };
                c.log(&format!("[{hms}] {}: {msg} ({detail})", h.label));
                self.csv(
                    c,
                    "arrasto_nao_confirmado",
                    &h.label,
                    Some(point.0),
                    Some(point.1),
                    x2,
                    y2,
                    &format!("{detail}; {msg}"),
                );
                (false, detail)
            }
            None => {
                c.log(&format!(
                    "[{hms}] {}: o botão já era pouco colorido, não dá para confirmar por cor; considerando feito",
                    h.label
                ));
                (true, format!("{detail}; sem como confirmar por cor"))
            }
            Some(true) => (true, format!("{detail}; confirmado (ficou cinza)")),
        }
    }
}
