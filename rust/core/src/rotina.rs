//! Rotinas: vários scripts gravados de um jogo, juntos (`rotina.json`).
//!
//! O arquivo é lido como JSON solto (campos desconhecidos são preservados ao salvar),
//! como no Autoclick em Python. A lógica não toca no mouse: quem executa são as
//! funções do [`Ambiente`], o que a deixa testável com relógio falso.

use crate::py::{self, fmt_g, int_ou, num, num_ou, texto, verdadeiro};
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

pub type Rot = Map<String, Value>;

/// Rotina vazia com os valores padrão.
pub fn padrao() -> Rot {
    let v = json!({"itens": [], "intervalos": [], "voltas": 0, "pausa_entre_scripts": 0.5, "pausa_volta": 1.0});
    match v {
        Value::Object(m) => m,
        _ => unreachable!(),
    }
}

/// Lê a rotina; arquivo ausente ou inválido dá a rotina padrão.
pub fn ler(caminho: &Path) -> Rot {
    let mut r = padrao();
    if let Some(Value::Object(d)) = py::ler_json(caminho) {
        for (k, v) in d {
            r.insert(k, v);
        }
    }
    r
}

pub fn salvar(caminho: &Path, rot: &Rot) -> io::Result<()> {
    py::gravar_json(caminho, &Value::Object(rot.clone()))
}

fn base(caminho_rotina: &Path) -> PathBuf {
    caminho_rotina.parent().map(Path::to_path_buf).unwrap_or_default()
}

pub fn pasta_scripts(caminho_rotina: &Path) -> PathBuf {
    base(caminho_rotina).join("gravacoes")
}

/// nome -> arquivo. O `gravacao.json` antigo do jogo aparece como "principal".
pub fn listar_scripts(caminho_rotina: &Path) -> Vec<(String, PathBuf)> {
    let mut d = Vec::new();
    let b = base(caminho_rotina);
    if b.join("gravacao.json").is_file() {
        d.push(("principal".to_string(), b.join("gravacao.json")));
    }
    if let Ok(rd) = fs::read_dir(pasta_scripts(caminho_rotina)) {
        let mut nomes: Vec<String> = rd
            .flatten()
            .filter(|e| e.path().is_file())
            .filter_map(|e| e.file_name().into_string().ok())
            .filter(|n| n.ends_with(".json") && !n.ends_with(".bak.json"))
            .collect();
        nomes.sort();
        for n in nomes {
            let stem = n.trim_end_matches(".json").to_string();
            d.push((stem, pasta_scripts(caminho_rotina).join(&n)));
        }
    }
    d
}

pub fn caminho_do_script(caminho_rotina: &Path, nome: &str) -> PathBuf {
    if nome == "principal" {
        base(caminho_rotina).join("gravacao.json")
    } else {
        pasta_scripts(caminho_rotina).join(format!("{nome}.json"))
    }
}

fn lista<'a>(rot: &'a Rot, k: &str) -> &'a [Value] {
    rot.get(k).and_then(Value::as_array).map_or(&[], |v| v.as_slice())
}

/// A rotina salva usa este script (na sequência, em um intervalo ou "durante" uma espera)?
pub fn usa_script(caminho_rotina: &Path, nome: &str) -> bool {
    let rot = ler(caminho_rotina);
    let nos_itens = lista(&rot, "itens").iter().any(|it| {
        it.get("script").and_then(Value::as_str) == Some(nome)
            || it.get("durante").and_then(Value::as_array).is_some_and(|d| d.iter().any(|x| x.as_str() == Some(nome)))
    });
    nos_itens || lista(&rot, "intervalos").iter().any(|iv| iv.get("script").and_then(Value::as_str) == Some(nome))
}

/// Troca o nome do script em todos os lugares da rotina salva; grava se algo mudou.
pub fn renomear_em(caminho_rotina: &Path, antigo: &str, novo: &str) -> bool {
    let mut rot = ler(caminho_rotina);
    let mut mudou = false;
    let troca = |v: &mut Value| -> bool {
        if v.as_str() == Some(antigo) {
            *v = Value::String(novo.to_string());
            true
        } else {
            false
        }
    };
    if let Some(Value::Array(itens)) = rot.get_mut("itens") {
        for it in itens {
            if let Some(s) = it.get_mut("script") {
                mudou |= troca(s);
            }
            if let Some(Value::Array(dur)) = it.get_mut("durante") {
                for x in dur {
                    mudou |= troca(x);
                }
            }
        }
    }
    if let Some(Value::Array(ivs)) = rot.get_mut("intervalos") {
        for iv in ivs {
            if let Some(s) = iv.get_mut("script") {
                mudou |= troca(s);
            }
        }
    }
    if mudou {
        let _ = salvar(caminho_rotina, &rot);
    }
    mudou
}

/// Nome de arquivo seguro: tira símbolos, troca espaços por `_`, no máximo 40 letras.
pub fn nome_valido(nome: &str) -> String {
    let limpo: String = nome
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-' || ('\u{c0}'..='\u{ff}').contains(c) || *c == ' ')
        .collect();
    limpo.trim().replace(' ', "_").chars().take(40).collect()
}

fn dict(v: &Value) -> Option<&Map<String, Value>> {
    v.as_object()
}

/// Problemas que impediriam a rotina de rodar (vazio = ok).
pub fn validar(rot: &Rot, scripts: Option<&HashSet<String>>) -> Vec<String> {
    let mut p = Vec::new();
    let itens = match rot.get("itens") {
        Some(Value::Array(a)) if !a.is_empty() => a,
        None | Some(_) => return vec!["A rotina está vazia: adicione ao menos um script.".into()],
    };
    let falta = |n: &str| scripts.is_some_and(|s| !s.contains(n));
    for (i, it) in itens.iter().enumerate() {
        let n = i + 1;
        let Some(it) = dict(it) else {
            p.push(format!("Item {n}: formato inválido."));
            continue;
        };
        let t = it.get("tipo");
        match t.and_then(Value::as_str) {
            Some("script") => {
                let nome = texto(it.get("script").or(Some(&Value::String(String::new()))));
                if nome.is_empty() {
                    p.push(format!("Item {n}: falta escolher o script."));
                } else if falta(&nome) {
                    p.push(format!("Item {n}: o script “{nome}” não existe."));
                }
                if int_ou(it, "vezes", 1, 0) < 1 {
                    p.push(format!("Item {n}: “vezes” precisa ser 1 ou mais."));
                }
            }
            Some("esperar") => {
                if num_ou(it, "segundos", 0.0, 0.0) <= 0.0 {
                    p.push(format!("Item {n}: o tempo de espera precisa ser maior que zero."));
                }
                for d in it.get("durante").and_then(Value::as_array).map_or(&[][..], |v| v.as_slice()) {
                    let d = texto(Some(d));
                    if falta(&d) {
                        p.push(format!("Item {n}: o script “{d}”, que roda durante a espera, não existe."));
                    }
                }
            }
            Some("esperar_botao") => {
                if texto(it.get("botao").or(Some(&Value::String(String::new())))).is_empty() {
                    p.push(format!("Item {n}: falta o nome do botão a esperar."));
                }
            }
            _ => p.push(format!("Item {n}: tipo desconhecido “{}”.", texto(t))),
        }
    }
    for (i, iv) in lista(rot, "intervalos").iter().enumerate() {
        let n = i + 1;
        match dict(iv) {
            Some(d) if num_ou(d, "a_cada", 0.0, 0.0) > 0.0 => {
                let ativo = d.get("ativo").is_none_or(verdadeiro);
                let nome = texto(d.get("script").or(Some(&Value::String(String::new()))));
                if scripts.is_some() && ativo && falta(&nome) {
                    p.push(format!("Intervalo {n}: o script “{}” não existe.", texto(d.get("script").or(Some(&Value::String(String::new()))))));
                }
            }
            _ => p.push(format!("Intervalo {n}: “a cada” precisa ser maior que zero.")),
        }
    }
    p
}

/// Uma linha de texto que descreve o item da rotina.
pub fn descrever(it: &Map<String, Value>) -> String {
    match it.get("tipo").and_then(Value::as_str) {
        Some("script") => {
            let ant = match it.get("antes_botao") {
                Some(b) if verdadeiro(b) => format!(" (antes espera [{}])", texto(Some(b))),
                _ => String::new(),
            };
            let nome = it.get("script").map_or("?".to_string(), |v| texto(Some(v)));
            format!("script {nome} ×{}{ant}", int_ou(it, "vezes", 1, 1))
        }
        Some("esperar") => {
            let dur: Vec<String> = it
                .get("durante")
                .and_then(Value::as_array)
                .map_or(vec![], |v| v.iter().map(|x| texto(Some(x))).collect());
            let mut s = format!("esperar {} s", fmt_g(num(it, "segundos", 0.0)));
            if !dur.is_empty() {
                s += &format!(" · enquanto espera: {}", dur.join(", "));
            }
            s
        }
        Some("esperar_botao") => {
            let v = if texto(it.get("ate").or(Some(&Value::String("aparecer".into())))) == "sumir" { "sumir" } else { "aparecer" };
            let botao = it.get("botao").map_or("?".to_string(), |v| texto(Some(v)));
            let ao = if it.get("ao_estourar").and_then(Value::as_str) == Some("seguir") { "seguir" } else { "parar" };
            format!("esperar [{botao}] {v} (até {} s; se estourar: {ao})", fmt_g(num(it, "timeout", 60.0)))
        }
        _ => texto(it.get("tipo")),
    }
}

// ------------------------------------------------------------------------- //
// Execução
// ------------------------------------------------------------------------- //

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Resultado {
    Ok,
    Interrompida,
    Falhou,
}

impl Resultado {
    pub fn como_texto(self) -> &'static str {
        match self {
            Resultado::Ok => "ok",
            Resultado::Interrompida => "interrompida",
            Resultado::Falhou => "falhou",
        }
    }
}

/// Tudo que mexe no mundo (mouse, tela, relógio) vem daqui.
pub trait Ambiente {
    /// Roda o script inteiro.
    fn rodar(&mut self, nome: &str) -> Resultado;
    /// `Some(true)` apareceu/sumiu, `Some(false)` estourou o tempo, `None` abortado.
    fn esperar_botao(&mut self, botao: &str, timeout: f64, ate: &str) -> Option<bool>;
    fn abortou(&mut self) -> bool;
    fn avisar(&mut self, mensagem: &str, texto: &str);
    fn agora(&mut self) -> f64;
    fn dormir(&mut self, segundos: f64);
    fn inicio_de_volta(&mut self, _volta: u32) {}
    fn fim_de_volta(&mut self, _volta: u32) {}
    fn log(&mut self, texto: &str);
}

pub struct Executor<'a> {
    rot: &'a Rot,
    amb: &'a mut dyn Ambiente,
    ultimo: BTreeMap<usize, f64>,
    /// Nomes dos scripts rodados, em ordem.
    pub execucoes: Vec<String>,
    pub resultado: Resultado,
}

impl<'a> Executor<'a> {
    pub fn novo(rot: &'a Rot, amb: &'a mut dyn Ambiente) -> Self {
        Executor { rot, amb, ultimo: BTreeMap::new(), execucoes: vec![], resultado: Resultado::Ok }
    }

    fn dormir(&mut self, seg: f64) -> bool {
        let fim = self.amb.agora() + seg.max(0.0);
        while self.amb.agora() < fim {
            if self.amb.abortou() {
                return false;
            }
            let falta = (fim - self.amb.agora()).max(0.0);
            self.amb.dormir(0.1_f64.min(falta));
        }
        !self.amb.abortou()
    }

    fn falhar(&mut self, motivo: &str, texto: &str) {
        self.resultado = Resultado::Falhou;
        self.amb.log(&format!("✖ Rotina parada: {motivo}: {texto}"));
        self.amb.avisar("rotina parou", &format!("{motivo}: {texto}"));
    }

    fn esperar_botao(&mut self, botao: &str, timeout: f64, ate: &str, ao_estourar: &str, contexto: &str) -> bool {
        let verbo = if ate == "sumir" { "sumir" } else { "aparecer" };
        self.amb.log(&format!("  aguardando [{botao}] {verbo} (até {} s)…", fmt_g(timeout)));
        match self.amb.esperar_botao(botao, timeout, ate) {
            None => {
                self.resultado = Resultado::Interrompida;
                false
            }
            Some(false) => {
                if ao_estourar == "seguir" {
                    self.amb.log(&format!("  ⚠ [{botao}] não ficou disponível em {} s; seguindo mesmo assim.", fmt_g(timeout)));
                    true
                } else {
                    self.falhar("botão não apareceu", &format!("[{botao}] em {} s ({contexto})", fmt_g(timeout)));
                    false
                }
            }
            Some(true) => true,
        }
    }

    fn rodar_script(&mut self, nome: &str, vezes: i64, antes_botao: &str, antes_timeout: f64) -> bool {
        if !antes_botao.is_empty()
            && !self.esperar_botao(antes_botao, antes_timeout, "aparecer", "parar", &format!("antes do script {nome}"))
        {
            return false;
        }
        for v in 0..vezes.max(1) {
            if self.amb.abortou() {
                self.resultado = Resultado::Interrompida;
                return false;
            }
            let rotulo = if vezes > 1 { format!(" ({}/{})", v + 1, vezes) } else { String::new() };
            self.amb.log(&format!("▶ Script {nome}{rotulo}"));
            self.execucoes.push(nome.to_string());
            match self.amb.rodar(nome) {
                Resultado::Interrompida => {
                    self.resultado = Resultado::Interrompida;
                    return false;
                }
                Resultado::Falhou => {
                    self.falhar("script falhou", nome);
                    return false;
                }
                Resultado::Ok => {}
            }
            if !self.dormir(num(self.rot, "pausa_entre_scripts", 0.5)) {
                self.resultado = Resultado::Interrompida;
                return false;
            }
        }
        true
    }

    /// Intervalos vencidos, do mais atrasado ao menos.
    pub fn vencidos(&mut self) -> Vec<usize> {
        let agora = self.amb.agora();
        let mut out: Vec<(f64, usize)> = vec![];
        for (i, iv) in lista(self.rot, "intervalos").iter().enumerate() {
            let Some(iv) = dict(iv) else { continue };
            if !iv.get("ativo").is_none_or(verdadeiro) {
                continue;
            }
            let ult = *self.ultimo.entry(i).or_insert(agora);
            let falta = ult + num(iv, "a_cada", 0.0) - agora;
            if falta <= 0.0 {
                out.push((falta, i));
            }
        }
        out.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal).then(a.1.cmp(&b.1)));
        out.into_iter().map(|(_, i)| i).collect()
    }

    fn rodar_intervalos(&mut self) -> bool {
        for i in self.vencidos() {
            let Some(iv) = lista(self.rot, "intervalos").get(i).and_then(dict) else { continue };
            let agora = self.amb.agora();
            self.ultimo.insert(i, agora);
            self.amb.log(&format!(
                "⏱ Intervalo: {} (a cada {} s)",
                iv.get("script").map_or("None".to_string(), |v| texto(Some(v))),
                fmt_g(num(iv, "a_cada", 0.0))
            ));
            let script = texto(iv.get("script").or(Some(&Value::String(String::new()))));
            let antes = texto(iv.get("antes_botao").or(Some(&Value::String(String::new()))));
            if !self.rodar_script(&script, 1, &antes, num_ou(iv, "antes_timeout", 60.0, 60.0)) {
                return false;
            }
        }
        true
    }

    /// Roda a rotina até o fim, até uma falha ou até abortar.
    pub fn executar(&mut self) -> Resultado {
        let rot = self.rot;
        let itens = lista(rot, "itens");
        let voltas = int_ou(rot, "voltas", 0, 0);
        let mut volta: i64 = 0;
        let inicio = self.amb.agora();
        for i in 0..lista(rot, "intervalos").len() {
            self.ultimo.insert(i, inicio);
        }
        while voltas == 0 || volta < voltas {
            volta += 1;
            let de = if voltas != 0 { format!("/{voltas}") } else { String::new() };
            self.amb.log(&format!("— Volta {volta}{de} da rotina —"));
            self.amb.inicio_de_volta(volta as u32);
            for it in itens {
                let Some(it) = dict(it) else { continue };
                if self.amb.abortou() {
                    self.resultado = Resultado::Interrompida;
                    return self.resultado;
                }
                if !self.rodar_intervalos() {
                    return self.resultado;
                }
                match it.get("tipo").and_then(Value::as_str) {
                    Some("script") => {
                        let nome = texto(it.get("script").or(Some(&Value::String(String::new()))));
                        let antes = texto(it.get("antes_botao").or(Some(&Value::String(String::new()))));
                        if !self.rodar_script(&nome, int_ou(it, "vezes", 1, 1), &antes, num_ou(it, "antes_timeout", 60.0, 60.0)) {
                            return self.resultado;
                        }
                    }
                    Some("esperar") => {
                        let seg = num(it, "segundos", 0.0);
                        let fim = self.amb.agora() + seg;
                        self.amb.log(&format!("  esperando {} s", fmt_g(seg)));
                        for nome in it.get("durante").and_then(Value::as_array).map_or(&[][..], |v| v.as_slice()) {
                            let nome = texto(Some(nome));
                            self.amb.log(&format!("  durante a espera: {nome}"));
                            if !self.rodar_script(&nome, 1, "", 60.0) {
                                return self.resultado;
                            }
                        }
                        while self.amb.agora() < fim {
                            if self.amb.abortou() {
                                self.resultado = Resultado::Interrompida;
                                return self.resultado;
                            }
                            if !self.rodar_intervalos() {
                                return self.resultado;
                            }
                            let falta = (fim - self.amb.agora()).max(0.0);
                            self.amb.dormir(0.2_f64.min(falta));
                        }
                    }
                    Some("esperar_botao") => {
                        let botao = texto(it.get("botao").or(Some(&Value::String(String::new()))));
                        let ate = texto(it.get("ate").or(Some(&Value::String("aparecer".into()))));
                        let ao = texto(it.get("ao_estourar").or(Some(&Value::String("parar".into()))));
                        if !self.esperar_botao(&botao, num_ou(it, "timeout", 60.0, 60.0), &ate, &ao, "item da rotina") {
                            return self.resultado;
                        }
                    }
                    _ => {}
                }
            }
            self.amb.fim_de_volta(volta as u32);
            if (voltas == 0 || volta < voltas) && !self.dormir(num(rot, "pausa_volta", 1.0)) {
                self.resultado = Resultado::Interrompida;
                return self.resultado;
            }
        }
        self.resultado = Resultado::Ok;
        self.resultado
    }
}

// ------------------------------------------------------------------------- //
// Prévia ("o que vai acontecer")
// ------------------------------------------------------------------------- //

struct Sim<'a> {
    ivs: &'a [Value],
    duracoes: &'a BTreeMap<String, f64>,
    entre: f64,
    limite: f64,
    max_linhas: usize,
    t: f64,
    ev: Vec<(f64, String)>,
    ultimo: Vec<f64>,
}

impl Sim<'_> {
    fn cheio(&self) -> bool {
        self.t > self.limite || self.ev.len() >= self.max_linhas
    }

    fn dur(&self, nome: &str) -> f64 {
        self.duracoes.get(nome).copied().unwrap_or(0.0)
    }

    fn rodar(&mut self, nome: &str, vezes: i64, rotulo: &str) {
        for v in 0..vezes.max(1) {
            if self.cheio() {
                return;
            }
            let n = if vezes > 1 { format!(" ({}/{})", v + 1, vezes) } else { String::new() };
            let d = self.dur(nome);
            self.ev.push((self.t, format!("▶ {nome}{n}{rotulo} · dura {d:.0} s")));
            self.t += d + self.entre;
        }
    }

    fn a_cada(&self, i: usize) -> Option<f64> {
        let iv = dict(&self.ivs[i])?;
        (iv.get("ativo").is_none_or(verdadeiro) && num_ou(iv, "a_cada", 0.0, 0.0) > 0.0).then(|| num(iv, "a_cada", 0.0))
    }

    fn vencidos(&mut self) {
        while !self.cheio() {
            let mut prontos: Vec<(f64, usize)> = vec![];
            for i in 0..self.ivs.len() {
                if let Some(a) = self.a_cada(i) {
                    let falta = self.ultimo[i] + a - self.t;
                    if falta <= 0.0 {
                        prontos.push((falta, i));
                    }
                }
            }
            if prontos.is_empty() {
                return;
            }
            prontos.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal).then(a.1.cmp(&b.1)));
            let i = prontos[0].1;
            self.ultimo[i] = self.t;
            let nome = dict(&self.ivs[i]).and_then(|d| d.get("script")).map_or(String::new(), |v| texto(Some(v)));
            self.rodar(&nome, 1, "  ⏱ intervalo");
        }
    }
}

/// Mostra, sem rodar nada, o que a rotina faria: lista de (segundo, texto).
pub fn simular(rot: &Rot, duracoes: &BTreeMap<String, f64>, limite: f64, max_linhas: usize) -> Vec<(f64, String)> {
    let itens = lista(rot, "itens");
    let ivs = lista(rot, "intervalos");
    let entre = num_ou(rot, "pausa_entre_scripts", 0.5, 0.0);
    let entre_voltas = num_ou(rot, "pausa_volta", 1.0, 0.0);
    let voltas = int_ou(rot, "voltas", 0, 0);
    let mut s = Sim { ivs, duracoes, entre, limite, max_linhas, t: 0.0, ev: vec![], ultimo: vec![0.0; ivs.len()] };
    let mut volta = 0;
    while (voltas == 0 || volta < voltas) && !s.cheio() {
        volta += 1;
        s.ev.push((s.t, format!("— volta {volta} —")));
        for it in itens {
            if s.cheio() {
                break;
            }
            s.vencidos();
            let Some(it) = dict(it) else { continue };
            match it.get("tipo").and_then(Value::as_str) {
                Some("script") => {
                    let nome = texto(it.get("script").or(Some(&Value::String(String::new()))));
                    s.rodar(&nome, int_ou(it, "vezes", 1, 1), "");
                }
                Some("esperar") => {
                    let seg = num_ou(it, "segundos", 0.0, 0.0);
                    s.ev.push((s.t, format!("  esperar {} s", fmt_g(seg))));
                    let fim = s.t + seg;
                    for nome in it.get("durante").and_then(Value::as_array).map_or(&[][..], |v| v.as_slice()) {
                        s.rodar(&texto(Some(nome)), 1, "  (durante a espera)");
                    }
                    while s.t < fim && !s.cheio() {
                        s.vencidos();
                        let prox = (0..s.ivs.len())
                            .filter_map(|i| s.a_cada(i).map(|a| s.ultimo[i] + a))
                            .fold(None, |m: Option<f64>, x| Some(m.map_or(x, |m| m.min(x))))
                            .unwrap_or(fim);
                        s.t = fim.min(prox.max(s.t + 0.2));
                    }
                }
                Some("esperar_botao") => {
                    let b = it.get("botao").map_or("?".to_string(), |v| texto(Some(v)));
                    s.ev.push((s.t, format!("  espera o botão [{b}] (tempo real depende do jogo)")));
                }
                _ => {}
            }
        }
        if voltas == 0 || volta < voltas {
            s.t += entre_voltas;
        }
    }
    if s.cheio() {
        s.ev.push((s.t.min(limite), "… continua (a prévia mostra só o começo)".into()));
    }
    s.ev
}
