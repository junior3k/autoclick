//! Página Botões: o formulário de uma regra do `botoes.json` (campos de texto ↔ regra), as etapas
//! do jogo (`_fluxo`), a lista de imagens e a conferência do arquivo. Mesma lógica e mesmas mensagens
//! de `regras_form.py` e `validar.py` do Autoclick em Python. Lógica pura: não toca em tela nem em teclado.

use crate::py::{como_f64, fmt_g, texto};
use crate::regras::regras_do_arquivo;
use serde_json::{Map, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

/// Campos que o formulário controla; o resto da regra (chaves desconhecidas) é preservado.
pub const GERENCIADAS: [&str; 18] = [
    "acao", "auto_detect", "vezes", "intervalo", "offset", "reiniciar_loop", "escolha", "grupo", "requer", "ignorar_se", "etapa",
    "confirmar_cinza", "queda_saturacao", "tentativas", "espera_confirmacao", "ao_ver", "reconectar_com", "destino",
];

pub type Campos = BTreeMap<String, String>;

fn lista(v: Option<&Value>) -> String {
    match v {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Array(a)) => a.iter().map(|x| texto(Some(x))).collect::<Vec<_>>().join(", "),
        _ => String::new(),
    }
}

fn truthy(v: &Value) -> bool {
    crate::py::verdadeiro(v)
}

/// Regra → campos de texto do formulário.
pub fn regra_para_campos(r: &Map<String, Value>) -> Campos {
    let acao = texto(Some(r.get("acao").unwrap_or(&Value::String("clicar".into())))).to_lowercase();
    let arrastar = acao == "arrastar";
    let mut c = Campos::new();
    let mut p = |k: &str, v: String| {
        c.insert(k.to_string(), v);
    };
    p("acao", acao.clone());
    p("auto_detect", match r.get("auto_detect") {
        None | Some(Value::Null) => "padrão".into(),
        Some(v) => (if truthy(v) { "sim" } else { "não" }).into(),
    });
    p("vezes", r.get("vezes").map_or_else(|| (if arrastar { "1" } else { "0" }).to_string(), |v| texto(Some(v))));
    p("intervalo", match r.get("intervalo") {
        None | Some(Value::Null) => String::new(),
        Some(v) => fmt_g(como_f64(v).unwrap_or(0.0)),
    });
    p("off_x", "0".into());
    p("off_y", "0".into());
    p("reiniciar_loop", (if r.get("reiniciar_loop").is_some_and(truthy) { "1" } else { "0" }).into());
    p("escolha", r.get("escolha").filter(|v| truthy(v)).map(|v| texto(Some(v))).unwrap_or_default());
    p("grupo", r.get("grupo").filter(|v| truthy(v)).map(|v| texto(Some(v))).unwrap_or_default());
    p("requer", lista(r.get("requer")));
    p("ignorar_se", lista(r.get("ignorar_se")));
    p("etapa", r.get("etapa").filter(|v| truthy(v)).map(|v| texto(Some(v))).unwrap_or_default());
    p("confirmar_cinza", (if r.get("confirmar_cinza").map_or(arrastar, truthy) { "1" } else { "0" }).into());
    p("queda", fmt_g(r.get("queda_saturacao").and_then(como_f64).unwrap_or(0.5)));
    p("tentativas", r.get("tentativas").map_or_else(|| "3".to_string(), |v| texto(Some(v))));
    p("espera_conf", fmt_g(r.get("espera_confirmacao").and_then(como_f64).unwrap_or(0.7)));
    p("ao_ver", r.get("ao_ver").map_or_else(|| "avisar".to_string(), |v| texto(Some(v))));
    p("reconectar_com", r.get("reconectar_com").filter(|v| truthy(v)).map(|v| texto(Some(v))).unwrap_or_default());
    for k in ["dest_x", "dest_y", "dest_fx", "dest_fy", "dest_ancora"] {
        p(k, String::new());
    }
    p("dest_tipo", "nenhum".into());
    p("dest_dx", "0".into());
    p("dest_dy", "0".into());
    if let Some(Value::Array(o)) = r.get("offset") {
        if o.len() == 2 {
            p("off_x", texto(Some(&o[0])));
            p("off_y", texto(Some(&o[1])));
        }
    }
    match r.get("destino") {
        Some(Value::Array(d)) if d.len() == 2 => {
            p("dest_tipo", "fixo".into());
            p("dest_x", texto(Some(&d[0])));
            p("dest_y", texto(Some(&d[1])));
        }
        Some(Value::Object(d)) => {
            if let Some(Value::Array(j)) = d.get("janela") {
                if j.len() == 2 {
                    p("dest_tipo", "janela".into());
                    p("dest_fx", fmt_g(como_f64(&j[0]).unwrap_or(0.0)));
                    p("dest_fy", fmt_g(como_f64(&j[1]).unwrap_or(0.0)));
                }
            } else if let Some(a) = d.get("ancora") {
                p("dest_tipo", "ancora".into());
                p("dest_ancora", texto(Some(a)));
                if let Some(Value::Array(o)) = d.get("offset") {
                    if o.len() == 2 {
                        p("dest_dx", texto(Some(&o[0])));
                        p("dest_dy", texto(Some(&o[1])));
                    }
                }
            }
        }
        _ => {}
    }
    c
}

/// `int(float(texto))` do Python, com vírgula decimal aceita.
fn inteiro(txt: &str, nome: &str, erros: &mut Vec<String>, minimo: Option<i64>) -> i64 {
    let t = txt.trim().replace(',', ".");
    let v = match if t.is_empty() { Some(0.0) } else { t.parse::<f64>().ok().filter(|f| f.is_finite()) } {
        Some(f) => f.trunc() as i64,
        None => {
            erros.push(format!("“{nome}” deve ser um número inteiro."));
            return 0;
        }
    };
    if let Some(m) = minimo {
        if v < m {
            erros.push(format!("“{nome}” deve ser pelo menos {m}."));
        }
    }
    v
}

fn decimal(txt: &str, nome: &str, erros: &mut Vec<String>) -> f64 {
    let t = txt.trim().replace(',', ".");
    if t.is_empty() {
        return 0.0;
    }
    match t.parse::<f64>().ok().filter(|f| f.is_finite()) {
        Some(f) => f,
        None => {
            erros.push(format!("“{nome}” deve ser um número."));
            0.0
        }
    }
}

/// "a, b; c" → ["a", "b", "c"].
fn nomes(txt: &str) -> Vec<String> {
    txt.replace(';', ",").split(',').map(|p| p.trim().to_string()).filter(|p| !p.is_empty()).collect()
}

fn num(f: f64) -> Value {
    serde_json::Number::from_f64(f).map_or(Value::Null, Value::Number)
}

fn par_int(a: i64, b: i64) -> Value {
    Value::Array(vec![Value::from(a), Value::from(b)])
}

/// Campos → regra, sobre a regra original (as chaves que o formulário não conhece ficam).
/// Devolve também os erros para mostrar ao usuário (vazio = pode salvar).
pub fn campos_para_regra(original: &Map<String, Value>, c: &Campos) -> (Map<String, Value>, Vec<String>) {
    let g = |k: &str, d: &str| c.get(k).map_or(d.to_string(), Clone::clone);
    let mut erros: Vec<String> = Vec::new();
    let mut r: Map<String, Value> = original.iter().filter(|(k, _)| !GERENCIADAS.contains(&k.as_str())).map(|(k, v)| (k.clone(), v.clone())).collect();
    let acao = g("acao", "clicar");
    r.insert("acao".into(), Value::String(acao.clone()));
    match g("auto_detect", "padrão").as_str() {
        "sim" => {
            r.insert("auto_detect".into(), Value::Bool(true));
        }
        "não" => {
            r.insert("auto_detect".into(), Value::Bool(false));
        }
        _ => {}
    }
    let vezes = inteiro(&g("vezes", "0"), "vezes", &mut erros, Some(0));
    if (acao == "arrastar" && vezes != 1) || (acao != "arrastar" && vezes != 0) {
        r.insert("vezes".into(), Value::from(vezes));
    }
    if !g("intervalo", "").trim().is_empty() {
        let iv = decimal(&g("intervalo", ""), "intervalo", &mut erros);
        if iv < 0.0 {
            erros.push("“intervalo” não pode ser negativo.".into());
        }
        r.insert("intervalo".into(), num(iv));
    }
    let ox = inteiro(&g("off_x", "0"), "deslocamento X", &mut erros, None);
    let oy = inteiro(&g("off_y", "0"), "deslocamento Y", &mut erros, None);
    if ox != 0 || oy != 0 {
        r.insert("offset".into(), par_int(ox, oy));
    }
    if g("reiniciar_loop", "") == "1" {
        r.insert("reiniciar_loop".into(), Value::Bool(true));
    }
    if !g("escolha", "").is_empty() {
        r.insert("escolha".into(), Value::String(g("escolha", "")));
        if !g("grupo", "").trim().is_empty() {
            r.insert("grupo".into(), Value::String(g("grupo", "").trim().to_string()));
        }
    }
    for chave in ["requer", "ignorar_se"] {
        let n = nomes(&g(chave, ""));
        if !n.is_empty() {
            r.insert(chave.into(), Value::Array(n.into_iter().map(Value::String).collect()));
        }
    }
    if !g("etapa", "").trim().is_empty() {
        r.insert("etapa".into(), Value::String(g("etapa", "").trim().to_string()));
    }
    if acao == "arrastar" {
        if g("confirmar_cinza", "") != "1" {
            r.insert("confirmar_cinza".into(), Value::Bool(false));
        }
        let q = decimal(&g("queda", "0.5"), "queda de saturação", &mut erros);
        if !(q > 0.0 && q <= 1.0) {
            erros.push("“queda de saturação” deve estar entre 0 e 1.".into());
        } else if (q - 0.5).abs() > 1e-9 {
            r.insert("queda_saturacao".into(), num(q));
        }
        let t = inteiro(&g("tentativas", "3"), "tentativas", &mut erros, Some(1));
        if t != 3 {
            r.insert("tentativas".into(), Value::from(t));
        }
        let e = decimal(&g("espera_conf", "0.7"), "espera de confirmação", &mut erros);
        if (e - 0.7).abs() > 1e-9 {
            r.insert("espera_confirmacao".into(), num(e));
        }
        match g("dest_tipo", "nenhum").as_str() {
            "fixo" => {
                let x = inteiro(&g("dest_x", ""), "destino X", &mut erros, None);
                let y = inteiro(&g("dest_y", ""), "destino Y", &mut erros, None);
                r.insert("destino".into(), par_int(x, y));
            }
            "janela" => {
                let fx = decimal(&g("dest_fx", ""), "destino fração X", &mut erros);
                let fy = decimal(&g("dest_fy", ""), "destino fração Y", &mut erros);
                if !((0.0..=1.0).contains(&fx) && (0.0..=1.0).contains(&fy)) {
                    erros.push("A fração do destino deve estar entre 0 e 1 (0.5 = meio da janela).".into());
                }
                let mut d = Map::new();
                d.insert("janela".into(), Value::Array(vec![num(fx), num(fy)]));
                r.insert("destino".into(), Value::Object(d));
            }
            "ancora" => {
                if g("dest_ancora", "").trim().is_empty() {
                    erros.push("Escolha a imagem âncora do destino.".into());
                }
                let dx = inteiro(&g("dest_dx", "0"), "deslocamento X da âncora", &mut erros, None);
                let dy = inteiro(&g("dest_dy", "0"), "deslocamento Y da âncora", &mut erros, None);
                let mut d = Map::new();
                d.insert("ancora".into(), Value::String(g("dest_ancora", "").trim().to_string()));
                d.insert("offset".into(), par_int(dx, dy));
                r.insert("destino".into(), Value::Object(d));
            }
            _ => erros.push("“arrastar” precisa de um destino (fixo, fração da janela ou âncora).".into()),
        }
    } else if acao == "clicar" && g("confirmar_cinza", "") == "1" {
        r.insert("confirmar_cinza".into(), Value::Bool(true));
    }
    if acao == "erro" && g("ao_ver", "avisar") != "avisar" {
        r.insert("ao_ver".into(), Value::String(g("ao_ver", "avisar")));
    }
    if acao == "erro" && g("ao_ver", "") == "reconectar" && !g("reconectar_com", "").trim().is_empty() {
        r.insert("reconectar_com".into(), Value::String(g("reconectar_com", "").trim().to_string()));
    }
    (r, erros)
}

/// Etapa do `_fluxo` → campos.
pub fn etapa_para_campos(e: &Map<String, Value>) -> Campos {
    let mut c = Campos::new();
    c.insert("etapa".into(), e.get("etapa").map(|v| texto(Some(v))).unwrap_or_default());
    c.insert("quando".into(), lista(e.get("quando")));
    c.insert("timeout".into(), match e.get("timeout") {
        Some(v) if truthy(v) => fmt_g(como_f64(v).unwrap_or(0.0)),
        _ => String::new(),
    });
    c.insert("ao_estourar".into(), e.get("ao_estourar").map_or_else(|| "avisar".to_string(), |v| texto(Some(v))));
    c
}

/// Campos → etapa, com os erros para mostrar.
pub fn campos_para_etapa(c: &Campos) -> (Map<String, Value>, Vec<String>) {
    let g = |k: &str, d: &str| c.get(k).map_or(d.to_string(), Clone::clone);
    let mut erros = Vec::new();
    let nome = g("etapa", "").trim().to_string();
    let quando = nomes(&g("quando", ""));
    if nome.is_empty() {
        erros.push("Dê um nome à etapa.".into());
    }
    if quando.is_empty() {
        erros.push("Informe ao menos um botão em “aparece quando”.".into());
    }
    let mut e = Map::new();
    e.insert("etapa".into(), Value::String(nome));
    e.insert("quando".into(), Value::Array(quando.into_iter().map(Value::String).collect()));
    if !g("timeout", "").trim().is_empty() {
        let t = decimal(&g("timeout", ""), "tempo limite", &mut erros);
        if t < 0.0 {
            erros.push("O tempo limite não pode ser negativo.".into());
        } else if t != 0.0 {
            e.insert("timeout".into(), num(t));
        }
    }
    if g("ao_estourar", "avisar") != "avisar" {
        e.insert("ao_estourar".into(), Value::String(g("ao_estourar", "avisar")));
    }
    (e, erros)
}

// --------------------------------------------------------------------------- //
// Arquivos
// --------------------------------------------------------------------------- //

/// Lê o `botoes.json` inteiro (arquivo ausente = vazio).
pub fn ler(caminho: &Path) -> Result<Map<String, Value>, String> {
    if !caminho.is_file() {
        return Ok(Map::new());
    }
    let txt = fs::read_to_string(caminho).map_err(|_| format!("{} não é um JSON válido", caminho.display()))?;
    match serde_json::from_str::<Value>(&txt) {
        Ok(Value::Object(m)) => Ok(m),
        Ok(_) => Err(format!("{} deve ser um objeto JSON", caminho.display())),
        Err(_) => Err(format!("{} não é um JSON válido", caminho.display())),
    }
}

/// Texto do arquivo (para o desfazer); `None` se não existe.
pub fn texto_do_arquivo(caminho: &Path) -> Option<String> {
    fs::read_to_string(caminho).ok()
}

pub fn gravar(caminho: &Path, dados: &Map<String, Value>) -> std::io::Result<()> {
    if let Some(p) = caminho.parent() {
        fs::create_dir_all(p)?;
    }
    fs::write(caminho, crate::py::json_bonito(&Value::Object(dados.clone())) + "\n")
}

/// Regras (chaves que não começam com `_` e cujo valor é objeto), na ordem do arquivo.
pub fn regras_de(dados: &Map<String, Value>) -> Vec<(&String, &Map<String, Value>)> {
    dados.iter().filter(|(k, _)| !k.starts_with('_')).filter_map(|(k, v)| v.as_object().map(|o| (k, o))).collect()
}

/// Etapas do `_fluxo` (só os objetos).
pub fn fluxo_de(dados: &Map<String, Value>) -> Vec<Map<String, Value>> {
    dados.get("_fluxo").and_then(Value::as_array).map_or_else(Vec::new, |a| a.iter().filter_map(|e| e.as_object().cloned()).collect())
}

fn extensao_de_imagem(p: &Path) -> bool {
    p.extension().and_then(|e| e.to_str()).is_some_and(|e| matches!(e.to_lowercase().as_str(), "png" | "jpg" | "jpeg"))
}

/// Nomes (sem extensão) das imagens da pasta, em ordem.
pub fn listar_pngs(pasta: &Path) -> Vec<String> {
    let mut v: BTreeSet<String> = BTreeSet::new();
    if let Ok(rd) = fs::read_dir(pasta) {
        for e in rd.flatten() {
            let p = e.path();
            if p.is_file() && extensao_de_imagem(&p) {
                if let Some(s) = p.file_stem().and_then(|s| s.to_str()) {
                    v.insert(s.to_string());
                }
            }
        }
    }
    v.into_iter().collect()
}

pub fn caminho_png(pasta: &Path, nome: &str) -> Option<PathBuf> {
    ["png", "jpg", "jpeg"].iter().map(|e| pasta.join(format!("{nome}.{e}"))).find(|p| p.is_file())
}

/// Largura e altura de um PNG, lidas do cabeçalho (sem decodificar a imagem).
pub fn tamanho_png(dados: &[u8]) -> Option<(u32, u32)> {
    if dados.len() < 24 || dados[..8] != [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A] || &dados[12..16] != b"IHDR" {
        return None;
    }
    let u = |i: usize| u32::from_be_bytes([dados[i], dados[i + 1], dados[i + 2], dados[i + 3]]);
    Some((u(16), u(20)))
}

/// Base64 padrão (para mandar a miniatura como `data:` URL à interface).
pub fn base64(dados: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::with_capacity(dados.len().div_ceil(3) * 4);
    for bloco in dados.chunks(3) {
        let n = (u32::from(bloco[0]) << 16) | (u32::from(*bloco.get(1).unwrap_or(&0)) << 8) | u32::from(*bloco.get(2).unwrap_or(&0));
        for i in 0..4 {
            if i <= bloco.len() {
                s.push(T[((n >> (18 - 6 * i)) & 63) as usize] as char);
            } else {
                s.push('=');
            }
        }
    }
    s
}

/// Resumo de uma linha para a lista ("clica sozinho · a cada 2 s").
pub fn resumo(r: &Map<String, Value>) -> String {
    let acao = texto(Some(r.get("acao").unwrap_or(&Value::String("clicar".into())))).to_lowercase();
    let mut p: Vec<String> = Vec::new();
    p.push(
        match acao.as_str() {
            "clicar" => "clica",
            "arrastar" => "arrasta e solta",
            "inicio" => "marca o início da partida",
            "ancora" => "âncora do mapa",
            "marcador" => "só marcador",
            "erro" => "tela de erro",
            o => o,
        }
        .to_string(),
    );
    if r.get("auto_detect").is_some_and(truthy) {
        p.push("sozinho".into());
    }
    if let Some(v) = r.get("intervalo").and_then(como_f64) {
        p.push(format!("a cada {} s", fmt_g(v)));
    }
    if r.get("reiniciar_loop").is_some_and(truthy) {
        p.push("reinicia o ciclo".into());
    }
    let req = lista(r.get("requer"));
    if !req.is_empty() {
        p.push(format!("só se “{req}” aparecer"));
    }
    let ign = lista(r.get("ignorar_se"));
    if !ign.is_empty() {
        p.push(format!("não se “{ign}” aparecer"));
    }
    if let Some(e) = r.get("etapa").filter(|v| truthy(v)) {
        p.push(format!("etapa {}", texto(Some(e))));
    }
    p.join(" · ")
}

/// Problemas do arquivo: `("erro" | "aviso", mensagem)`.
pub fn problemas(config: &Path, pasta: &Path) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    let mut add = |n: &str, m: String| out.push((n.to_string(), m));
    if !config.is_file() {
        add("aviso", format!("'{}' não existe (sem regras: tudo será clicado).", config.display()));
        return out;
    }
    if let Err(e) = regras_do_arquivo(config) {
        add("erro", e);
        return out;
    }
    let Ok(dados) = ler(config) else { return out };
    let pngs: BTreeSet<String> = listar_pngs(pasta).into_iter().collect();
    if !pasta.is_dir() {
        add("aviso", format!("a pasta de imagens '{}' não existe.", pasta.display()));
    }
    let regras = regras_de(&dados);
    let nomes_regras: BTreeSet<&str> = regras.iter().map(|(k, _)| k.as_str()).collect();
    let etapas: BTreeSet<String> = fluxo_de(&dados).iter().filter_map(|e| e.get("etapa").map(|v| texto(Some(v)))).collect();
    for (nome, r) in &regras {
        if !pngs.contains(nome.as_str()) && pasta.is_dir() {
            add("aviso", format!("'{nome}' tem regra mas não há imagem com esse nome na pasta."));
        }
        for chave in ["requer", "ignorar_se"] {
            for ref_ in nomes(&lista(r.get(chave))) {
                if !nomes_regras.contains(ref_.as_str()) && !pngs.contains(&ref_) {
                    add("aviso", format!("'{nome}': \"{chave}\" cita '{ref_}', que não existe."));
                }
            }
        }
        if let Some(Value::Object(d)) = r.get("destino") {
            if let Some(a) = d.get("ancora") {
                let a = texto(Some(a));
                if !nomes_regras.contains(a.as_str()) && !pngs.contains(&a) {
                    add("erro", format!("'{nome}': a âncora do destino '{a}' não existe."));
                }
            }
        }
        if let Some(rc) = r.get("reconectar_com").filter(|v| truthy(v)) {
            let rc = texto(Some(rc));
            if !nomes_regras.contains(rc.as_str()) {
                add("aviso", format!("'{nome}': \"reconectar_com\" cita '{rc}', que não tem regra."));
            }
        }
        if let Some(e) = r.get("etapa").filter(|v| truthy(v)) {
            let e = texto(Some(e));
            if !etapas.contains(&e) {
                add("aviso", format!("'{nome}': a etapa '{e}' não está declarada em \"Etapas do jogo\"."));
            }
        }
    }
    for p in &pngs {
        if !nomes_regras.contains(p.as_str()) {
            add("aviso", format!("a imagem '{p}' não tem regra (será clicada sempre que aparecer)."));
        }
    }
    out
}

/// Pilha de desfazer/refazer do arquivo: guarda o texto do arquivo antes de cada alteração.
#[derive(Default)]
pub struct Desfazer {
    antes: Vec<Option<String>>,
    depois: Vec<Option<String>>,
}

impl Desfazer {
    /// Chame antes de gravar: guarda o texto de agora e esquece o "refazer".
    pub fn guardar(&mut self, config: &Path) {
        self.antes.push(texto_do_arquivo(config));
        if self.antes.len() > 50 {
            self.antes.remove(0);
        }
        self.depois.clear();
    }
    pub fn pode_desfazer(&self) -> bool {
        !self.antes.is_empty()
    }
    pub fn pode_refazer(&self) -> bool {
        !self.depois.is_empty()
    }
    fn restaurar(config: &Path, texto: Option<String>) -> std::io::Result<()> {
        match texto {
            Some(t) => {
                if let Some(p) = config.parent() {
                    fs::create_dir_all(p)?;
                }
                fs::write(config, t)
            }
            None => match fs::remove_file(config) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
                _ => Ok(()),
            },
        }
    }
    pub fn desfazer(&mut self, config: &Path) -> std::io::Result<bool> {
        let Some(t) = self.antes.pop() else { return Ok(false) };
        self.depois.push(texto_do_arquivo(config));
        Self::restaurar(config, t)?;
        Ok(true)
    }
    pub fn refazer(&mut self, config: &Path) -> std::io::Result<bool> {
        let Some(t) = self.depois.pop() else { return Ok(false) };
        self.antes.push(texto_do_arquivo(config));
        Self::restaurar(config, t)?;
        Ok(true)
    }
}
