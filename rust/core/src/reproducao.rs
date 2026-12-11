//! Reprodutor de gravações: refaz cliques, arrastos e teclas no ritmo da gravação.
//!
//! Tudo que toca o mundo (relógio, mouse, teclado, janelas, vigia de botões) passa pelo
//! trait [`Mundo`]. Assim a lógica é igual à do Autoclick em Python e pode ser testada com
//! um mundo falso. O backend real (SendInput etc.) fica no crate de Windows.

use crate::py::{arredondar, como_f64, como_i64, fmt_g, texto, verdadeiro};
use crate::regras::Regiao;
use crate::rotina::Resultado;
use serde_json::{Map, Value};
use std::collections::BTreeSet;
use std::path::Path;

/// O que o reprodutor precisa do mundo de fora.
pub trait Mundo {
    fn agora(&mut self) -> f64;
    fn dormir(&mut self, segundos: f64);
    /// Parar (F9, botão Parar ou mouse no canto).
    fn abortar(&mut self) -> bool;
    /// Pausa do usuário (F8).
    fn pausado(&mut self) -> bool;
    /// Bloqueia enquanto pausado: segundos esperados (0 se não estava pausado) ou `None` se abortou.
    fn esperar_pausa(&mut self) -> Option<f64>;
    fn janela_ativa(&mut self, titulo: &str) -> bool;
    fn achar_janela(&mut self, titulo: &str) -> bool;
    fn focar_janela(&mut self, titulo: &str);
    fn rect_janela(&mut self, titulo: Option<&str>) -> Option<Regiao>;
    fn mover_suave(&mut self, x: i64, y: i64, duracao: f64, passos: i64);
    /// Aperta (`baixo`) ou solta o botão do mouse.
    fn mouse(&mut self, direito: bool, baixo: bool);
    fn tecla(&mut self, vk: i64, baixo: bool);
    /// Gira a roda do mouse um passo: `lado` > 0 = para cima, < 0 = para baixo.
    fn roda(&mut self, _lado: i64) {}
    /// Marcador: espera um botão aparecer/sumir. `(Some(true))` ok, `Some(false)` estourou, `None` abortado; e os segundos esperados.
    fn aguardar_marcador(&mut self, ev: &Value, titulo: Option<&str>) -> (Option<bool>, f64);
    fn alerta(&mut self, titulo: &str, detalhe: &str);
    fn conferir_resolucao(&mut self, dados: &Map<String, Value>, titulo: Option<&str>) -> Vec<String>;
    fn som(&mut self, evento: &str);
    fn log(&mut self, texto: &str);
    /// Telemetria (opcional).
    fn clique_feito(&mut self, _botao: &str, _arrasto: bool) {}
    fn nova_partida(&mut self) {}

    // Vigia de botões (auto_detect): por padrão não existe.
    fn vigia_nomes(&mut self) -> Vec<String> {
        vec![]
    }
    fn vigia_iniciar(&mut self) {}
    fn vigia_parar(&mut self) {}
    /// Espera o botão automático sumir: segundos esperados ou `None` se abortou.
    fn vigia_aguardar_livre(&mut self) -> Option<f64> {
        Some(0.0)
    }
    /// Nome do botão `reiniciar_loop` clicado pela vigia (uma vez).
    fn vigia_pegar_reinicio(&mut self) -> Option<String> {
        None
    }
    fn vigia_cliques(&mut self) -> i64 {
        0
    }
}

#[derive(Clone, Debug)]
pub struct Opcoes {
    pub velocidade: f64,
    pub atraso: f64,
    /// `None` = uma vez; `Some(0)` = repete até parar; `Some(n)` = n vezes.
    pub loop_: Option<i64>,
    pub pausa_loop: f64,
    pub janela: Option<String>,
    pub checar_janela: bool,
    pub espera_janela: f64,
    pub teclas: bool,
    pub pasta: String,
    pub auto_detect: bool,
    pub som: bool,
    /// Nome da tecla de parar, para as mensagens (ex.: "F9").
    pub nome_parar: String,
    /// Não solta as teclas ainda apertadas ao terminar (passo a passo: o "↑" vem no passo seguinte).
    pub manter_teclas: bool,
}

impl Default for Opcoes {
    fn default() -> Self {
        Opcoes {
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

/// Ponto do evento: pela fração da janela atual (se conhecida), senão absoluto.
pub fn ponto_do_evento(ev: &Value, suf: &str, rect: Option<Regiao>) -> (i64, i64) {
    let g = |k: String| ev.get(&k).filter(|v| !v.is_null()).and_then(como_f64);
    if let (Some(r), Some(fx), Some(fy)) = (rect, g(format!("fx{suf}")), g(format!("fy{suf}"))) {
        return (arredondar(r.0 as f64 + fx * r.2 as f64), arredondar(r.1 as f64 + fy * r.3 as f64));
    }
    let i = |k: String| ev.get(&k).and_then(como_i64).unwrap_or(0);
    (i(format!("x{suf}")), i(format!("y{suf}")))
}

fn num(ev: &Value, k: &str, padrao: f64) -> f64 {
    ev.get(k).and_then(como_f64).unwrap_or(padrao)
}

fn tipo(ev: &Value) -> &str {
    ev.get("tipo").and_then(Value::as_str).unwrap_or("")
}

struct Jogador<'a> {
    m: &'a mut dyn Mundo,
    op: &'a Opcoes,
    vel: f64,
    titulo: Option<String>,
    eventos: Vec<Value>,
    t_ultimo: f64,
    cauda: f64,
    repeticoes: i64,
    vigia: bool,
    presas: BTreeSet<i64>,
    pular: BTreeSet<String>,
    reiniciou: bool,
    t0: f64,
    volta: i64,
}

const INTERROMPIDA: &str = "Reprodução interrompida.";

impl Jogador<'_> {
    fn checar_reinicio(&mut self) -> bool {
        if self.vigia {
            if let Some(rot) = self.m.vigia_pegar_reinicio() {
                self.pular.insert(rot);
                self.reiniciou = true;
            }
        }
        self.reiniciou
    }

    fn interrompida(&mut self) -> Resultado {
        self.m.log(INTERROMPIDA);
        Resultado::Interrompida
    }

    /// Espera a janela ficar ativa. Devolve os segundos esperados ou `None` (abortado/estourou).
    fn garantir_janela(&mut self, titulo: &str) -> Option<f64> {
        if self.m.janela_ativa(titulo) {
            return Some(0.0);
        }
        let inicio = self.m.agora();
        let mut avisou = false;
        loop {
            if self.m.achar_janela(titulo) {
                self.m.focar_janela(titulo);
                if self.m.janela_ativa(titulo) {
                    if avisou {
                        self.m.log("  Janela ativa de novo; continuando.");
                    }
                    return Some(self.m.agora() - inicio);
                }
            }
            if !avisou {
                self.m.log(&format!(
                    "  A janela {} não está ativa; aguardando ({} ou mouse no canto para parar)...",
                    crate::alvo::rotulo(titulo),
                    self.op.nome_parar
                ));
                avisou = true;
            }
            if self.m.abortar() {
                return None;
            }
            let espera_max = self.op.espera_janela;
            if espera_max != 0.0 && self.m.agora() - inicio > espera_max {
                self.m.log(&format!("  A janela {} não ficou ativa em {}s; parando.", crate::alvo::rotulo(titulo), fmt_g(espera_max)));
                return None;
            }
            self.m.dormir(0.3);
        }
    }

    /// Espera pausa/aborto enquanto aguarda o tempo `alvo` da volta. `Err` = resultado final.
    fn esperar_ate(&mut self, alvo: f64, passo: f64) -> Result<(), Resultado> {
        while self.m.agora() - self.t0 < alvo {
            if self.m.abortar() {
                return Err(self.interrompida());
            }
            if self.m.pausado() {
                match self.m.esperar_pausa() {
                    None => return Err(self.interrompida()),
                    Some(e) => self.t0 += e,
                }
            }
            if self.checar_reinicio() {
                break;
            }
            self.m.dormir(passo);
        }
        Ok(())
    }

    fn evento(&mut self, n: usize, ev: &Value) -> Result<(), Resultado> {
        let total = self.eventos.len();
        if tipo(ev) == "tecla" {
            let vk = ev.get("vk").and_then(como_i64).unwrap_or(0);
            let baixo = ev.get("estado").and_then(Value::as_str) == Some("baixo");
            self.m.tecla(vk, baixo);
            if baixo {
                self.presas.insert(vk);
            } else {
                self.presas.remove(&vk);
            }
            let nome = ev.get("tecla").map_or(vk.to_string(), |v| texto(Some(v)));
            self.m.log(&format!("  {n}/{total} tecla {nome} {}", if baixo { "↓" } else { "↑" }));
            return Ok(());
        }
        let rect = self.m.rect_janela(self.titulo.as_deref());
        let (x, y) = ponto_do_evento(ev, "", rect);
        if tipo(ev) == "roda" {
            return self.roda(n, ev, x, y);
        }
        let direito = ev.get("mouse").and_then(Value::as_str) == Some("direito");
        let dur = num(ev, "duracao", 0.08);
        self.m.mover_suave(x, y, 0.2, 12);
        self.m.dormir(0.05);
        self.m.mouse(direito, true);
        if tipo(ev) == "arrasto" {
            let (x2, y2) = ponto_do_evento(ev, "2", rect);
            self.m.dormir(0.08);
            self.m.mover_suave(x2, y2, 0.2_f64.max(dur / self.vel), 12_i64.max((dur * 40.0) as i64));
            self.m.dormir(0.1);
        } else {
            #[allow(clippy::manual_clamp)] // max/min mantém o comportamento do Python com NaN
            let pausa = dur.max(0.04).min(0.3);
            self.m.dormir(pausa);
        }
        self.m.mouse(direito, false);
        let rot = match ev.get("botao") {
            Some(b) if verdadeiro(b) => format!(" [{}]", texto(Some(b))),
            _ => String::new(),
        };
        self.m.log(&format!("  {n}/{total} {} em ({x},{y}){rot}", tipo(ev)));
        let b = match ev.get("botao") {
            Some(b) if verdadeiro(b) => texto(Some(b)),
            _ => "(sem botão)".to_string(),
        };
        self.m.clique_feito(&b, tipo(ev) == "arrasto");
        Ok(())
    }

    /// Rolagem: vai ao ponto gravado e gira a roda passo a passo, no ritmo em que foi gravada.
    fn roda(&mut self, n: usize, ev: &Value, x: i64, y: i64) -> Result<(), Resultado> {
        let passos = ev.get("passos").and_then(como_i64).unwrap_or(0);
        if passos == 0 {
            return Ok(());
        }
        let lado = passos.signum();
        let qtd = passos.abs();
        let dur = num(ev, "duracao", 0.0).max(0.0);
        let intervalo = if qtd > 1 { (dur / (qtd - 1) as f64).clamp(0.01, 0.35) / self.vel } else { 0.0 };
        self.m.mover_suave(x, y, 0.2, 12);
        self.m.dormir(0.05);
        for i in 0..qtd {
            if self.m.abortar() {
                return Err(self.interrompida());
            }
            self.m.roda(lado);
            if i + 1 < qtd {
                self.m.dormir(intervalo);
            }
        }
        let seta = if lado > 0 { "↑" } else { "↓" };
        self.m.log(&format!("  {n}/{} roda {seta} ×{qtd} em ({x},{y})", self.eventos.len()));
        Ok(())
    }

    fn marcador(&mut self, n: usize, ev: &Value) -> Result<(), Resultado> {
        let nome = texto(ev.get("botao").or(Some(&Value::String(String::new()))));
        let ate = texto(ev.get("ate").or(Some(&Value::String("aparecer".into())))).to_lowercase();
        let verbo = if ate == "sumir" { "sumir" } else { "aparecer" };
        let timeout = fmt_g(num(ev, "timeout", 30.0));
        self.m.log(&format!("  {n}/{} marcador: esperando [{nome}] {verbo} (até {timeout}s)", self.eventos.len()));
        let (ok, esp) = self.m.aguardar_marcador(ev, self.titulo.as_deref());
        let Some(ok) = ok else { return Err(self.interrompida()) };
        self.t0 += esp;
        if !ok {
            let acao = texto(ev.get("ao_estourar").or(Some(&Value::String("avisar".into())))).to_lowercase();
            self.m.alerta("marcador estourou", &format!("[{nome}] não ficou {verbo} em {timeout}s (ao_estourar: {acao})"));
            if acao == "parar" {
                self.m.log("Reprodução interrompida pelo marcador.");
                return Err(Resultado::Falhou);
            }
        }
        Ok(())
    }

    fn corpo(&mut self) -> Resultado {
        let op = self.op;
        if self.vigia {
            self.m.vigia_iniciar();
        }
        while self.repeticoes == 0 || self.volta < self.repeticoes {
            self.volta += 1;
            if self.volta > 1 {
                self.m.nova_partida();
            }
            if self.repeticoes != 1 {
                let de = if self.repeticoes != 0 { format!("/{}", self.repeticoes) } else { String::new() };
                self.m.log(&format!("— Volta {}{de} —", self.volta));
            }
            self.reiniciou = false;
            if self.vigia {
                if let Some(p) = self.m.vigia_pegar_reinicio() {
                    self.pular.insert(p);
                }
            }
            self.t0 = self.m.agora();
            let eventos = self.eventos.clone();
            'eventos: for (i, ev) in eventos.iter().enumerate() {
                let n = i + 1;
                let alvo = num(ev, "t", 0.0) / self.vel;
                if let Err(r) = self.esperar_ate(alvo, 0.005) {
                    return r;
                }
                if self.reiniciou {
                    break 'eventos;
                }
                if self.m.abortar() {
                    return self.interrompida();
                }
                match self.m.esperar_pausa() {
                    None => return self.interrompida(),
                    Some(e) => self.t0 += e,
                }
                if let (Some(t), true) = (self.titulo.clone(), op.checar_janela) {
                    match self.garantir_janela(&t) {
                        None => return self.interrompida(),
                        Some(e) => self.t0 += e,
                    }
                }
                if self.vigia {
                    match self.m.vigia_aguardar_livre() {
                        None => return self.interrompida(),
                        Some(e) => self.t0 += e,
                    }
                    if self.checar_reinicio() {
                        break 'eventos;
                    }
                }
                if tipo(ev) == "aguardar" {
                    if let Err(r) = self.marcador(n, ev) {
                        return r;
                    }
                    continue;
                }
                if tipo(ev) != "tecla" {
                    if let Some(b) = ev.get("botao").and_then(Value::as_str) {
                        if self.pular.remove(b) {
                            self.m.log(&format!(
                                "  {n}/{} {} em [{b}] pulado: já foi clicado automaticamente",
                                self.eventos.len(),
                                tipo(ev)
                            ));
                            continue;
                        }
                    }
                }
                if let Err(r) = self.evento(n, ev) {
                    return r;
                }
            }
            if self.cauda > 0.0 && !self.reiniciou {
                self.m.log(&format!(
                    "  aguardando o fim da gravação (mais {:.0} s depois da última ação)",
                    self.cauda / self.vel
                ));
                let alvo_fim = (self.t_ultimo + self.cauda) / self.vel;
                if let Err(r) = self.esperar_ate(alvo_fim, 0.05) {
                    return r;
                }
            }
            if self.reiniciou {
                for vk in std::mem::take(&mut self.presas) {
                    self.m.tecla(vk, false);
                }
                let fim = if self.repeticoes == 0 || self.volta < self.repeticoes { "" } else { " (fim das voltas)" };
                self.m.log(&format!("  Botão de reinício clicado: recomeçando a gravação do início{fim}."));
                if op.som {
                    self.m.som("volta");
                }
                continue;
            }
            self.pular.clear();
            if op.som {
                self.m.som("volta");
            }
            if self.repeticoes == 0 || self.volta < self.repeticoes {
                let fim = self.m.agora() + op.pausa_loop.max(0.0);
                while self.m.agora() < fim {
                    if self.m.abortar() {
                        return self.interrompida();
                    }
                    self.m.dormir(0.02);
                }
            }
        }
        Resultado::Ok
    }
}

/// Refaz a gravação. `Err` só para problemas que impedem de começar (ex.: sem eventos).
pub fn reproduzir(dados: &Map<String, Value>, op: &Opcoes, mundo: &mut dyn Mundo) -> Result<Resultado, String> {
    let todos: Vec<Value> = dados.get("eventos").and_then(Value::as_array).cloned().unwrap_or_default();
    let t_ultimo = todos.iter().map(|e| num(e, "t", 0.0)).fold(0.0_f64, f64::max);
    let cauda = dados
        .get("cauda")
        .filter(|v| verdadeiro(v))
        .and_then(como_f64)
        .map_or(0.0, |c| c.clamp(0.0, 86400.0));
    let eventos: Vec<Value> = if op.teclas { todos } else { todos.into_iter().filter(|e| tipo(e) != "tecla").collect() };
    if eventos.is_empty() {
        return Err("A gravação não tem eventos.".into());
    }
    if eventos.iter().any(|e| tipo(e) == "aguardar") && !Path::new(&op.pasta).is_dir() {
        mundo.log(&format!("Aviso: a gravação tem marcadores de verificação, mas a pasta '{}' não existe.", op.pasta));
    }
    let vel = op.velocidade.max(0.1);
    let titulo = op.janela.clone().or_else(|| {
        dados.get("janela").and_then(|j| j.get("titulo")).filter(|t| verdadeiro(t)).map(|t| texto(Some(t)))
    });
    match (&titulo, op.checar_janela) {
        (None, true) => mundo.log("Aviso: a gravação não tem janela; não dá para conferir se o jogo está ativo (use --janela \"Título\")."),
        (Some(t), true) => mundo.log(&format!("Só age com a janela {} ativa (--sem-checar-janela desliga).", crate::alvo::rotulo(t))),
        _ => {}
    }
    for aviso in mundo.conferir_resolucao(dados, titulo.as_deref()) {
        mundo.log(&format!(
            "⚠ Ambiente diferente da gravação: {aviso}. Pontos por fração da janela se ajustam; coordenadas fixas podem errar (regrave se algo ficar torto)."
        ));
    }
    let repeticoes = op.loop_.map_or(1, |l| l.max(0));
    for i in (1..=(op.atraso as i64)).rev() {
        mundo.log(&format!("Reproduzindo em {i}... ({} ou mouse no canto superior esquerdo para parar)", op.nome_parar));
        if op.som {
            mundo.som("tique");
        }
        mundo.dormir(1.0);
    }
    if op.som {
        mundo.som("repro_inicio");
    }
    let sufixo = if repeticoes == 0 {
        format!(" em loop ({} para parar).", op.nome_parar)
    } else if repeticoes > 1 {
        format!(", {repeticoes} vez(es).")
    } else {
        ".".to_string()
    };
    mundo.log(&format!("▶ Reproduzindo {} evento(s) a {}x{sufixo}", eventos.len(), fmt_g(vel)));

    let mut vigia = false;
    if op.auto_detect {
        let nomes = mundo.vigia_nomes();
        if !nomes.is_empty() {
            if !Path::new(&op.pasta).is_dir() {
                mundo.log(&format!("Aviso: pasta '{}' não existe; auto_detect desligado.", op.pasta));
            } else {
                vigia = true;
                mundo.log(&format!(
                    "auto_detect ligado para: {} (a reprodução espera enquanto eles estiverem à vista).",
                    nomes.join(", ")
                ));
            }
        }
    }
    let t0 = mundo.agora();
    let mut j = Jogador {
        m: mundo,
        op,
        vel,
        titulo,
        eventos,
        t_ultimo,
        cauda,
        repeticoes,
        vigia,
        presas: BTreeSet::new(),
        pular: BTreeSet::new(),
        reiniciou: false,
        t0,
        volta: 0,
    };
    let r = j.corpo();
    // finally: nunca deixa tecla presa nem a vigia ligada
    if op.som {
        j.m.som("repro_fim");
    }
    if j.vigia {
        j.m.vigia_parar();
    }
    if !op.manter_teclas {
        for vk in std::mem::take(&mut j.presas) {
            j.m.tecla(vk, false);
        }
    }
    if r == Resultado::Ok {
        if j.vigia {
            let n = j.m.vigia_cliques();
            j.m.log(&format!("auto_detect: {n} clique(s) automático(s) durante a reprodução."));
        }
        j.m.log("Reprodução concluída.");
    }
    Ok(r)
}

/// Reproduz só os eventos `de..=ate` (índices da lista), no ritmo original a partir do primeiro deles.
/// Serve ao passo a passo do editor: sem volta, sem vigia e sem espera final.
pub fn reproduzir_trecho(dados: &Map<String, Value>, de: usize, ate: usize, op: &Opcoes, mundo: &mut dyn Mundo) -> Result<Resultado, String> {
    let todos: Vec<Value> = dados.get("eventos").and_then(Value::as_array).cloned().unwrap_or_default();
    if de >= todos.len() || ate < de {
        return Err("Selecione os eventos a executar.".into());
    }
    let fim = ate.min(todos.len() - 1);
    let base = num(&todos[de], "t", 0.0);
    let trecho: Vec<Value> = todos[de..=fim]
        .iter()
        .map(|e| {
            let mut c = e.clone();
            if let Some(o) = c.as_object_mut() {
                o.insert("t".into(), serde_json::json!((num(e, "t", 0.0) - base).max(0.0)));
            }
            c
        })
        .collect();
    let mut d = dados.clone();
    d.insert("eventos".into(), Value::Array(trecho));
    d.insert("cauda".into(), serde_json::json!(0.0));
    let op = Opcoes { loop_: None, auto_detect: false, teclas: true, ..op.clone() };
    reproduzir(&d, &op, mundo)
}
