//! Jogos: cada jogo tem sua pasta `jogos/<slug>/` com `jogo.json`, botões e regras próprios.
//! O "Roblox (geral)" vale para qualquer jogo. Só lógica de arquivos e texto (sem rede).

use crate::py::{arredondar, arredondar_1, como_f64, como_i64, ler_json, repr_float, texto, gravar_json};
use regex::Regex;
use serde_json::{json, Map, Value};
use std::collections::HashMap;
use std::fs;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use unicode_normalization::{char::is_combining_mark, UnicodeNormalization};

pub const RAIZ: &str = "jogos";
pub const GERAL: &str = "geral";
pub const NOME_GERAL: &str = "Roblox (geral)";
pub const ARQ_JOGO: &str = "jogo.json";

/// Opções que cada jogo pode guardar (campos da janela de configurações).
pub const OPCOES_DO_JOGO: [&str; 16] = [
    "modo_auto", "intervalo", "cooldown", "variacao", "confianca", "escala", "repeticao", "voltas", "pausa_loop",
    "velocidade", "som_volta", "som_tipo", "som_volume", "inatividade", "ao_travar", "tela_parada",
];

#[derive(Clone, Debug, PartialEq)]
pub struct Jogo {
    pub slug: String,
    pub nome: String,
    /// Ids de lugar/universo do Roblox.
    pub ids: Vec<String>,
    /// PNGs que só existem nesse jogo.
    pub assinatura: Vec<String>,
    pub opcoes: Map<String, Value>,
}

impl Jogo {
    pub fn novo(slug: &str, nome: &str) -> Jogo {
        Jogo { slug: slug.into(), nome: nome.into(), ids: vec![], assinatura: vec![], opcoes: Map::new() }
    }
    pub fn geral(&self) -> bool {
        self.slug == GERAL
    }
}

fn rx(r: &'static OnceLock<Regex>, p: &str) -> &'static Regex {
    r.get_or_init(|| Regex::new(p).unwrap())
}

pub fn slugificar(nome: &str) -> String {
    static R: OnceLock<Regex> = OnceLock::new();
    let sem: String = nome.to_lowercase().nfd().filter(|c| !is_combining_mark(*c)).collect();
    let s = rx(&R, "[^a-z0-9]+").replace_all(&sem, "-");
    let s = s.trim_matches('-');
    let s = if s.is_empty() { "jogo" } else { s };
    s.chars().take(40).collect()
}

pub fn pasta_do(slug: &str, raiz: &Path) -> PathBuf {
    raiz.join(slug)
}

/// Caminhos que a janela usa quando este jogo está escolhido.
pub fn arquivos_do(slug: &str, raiz: &Path) -> HashMap<&'static str, PathBuf> {
    let mut m = HashMap::new();
    if slug.is_empty() || slug == GERAL {
        m.insert("gravacao", PathBuf::from("gravacao.json"));
        m.insert("rotina", PathBuf::from("rotina.json"));
    } else {
        let p = pasta_do(slug, raiz);
        m.insert("gravacao", p.join("gravacao.json"));
        m.insert("pasta", p.join("botoes"));
        m.insert("config", p.join("botoes.json"));
        m.insert("rotina", p.join("rotina.json"));
    }
    m
}

fn para_jogo(slug: &str, d: &Map<String, Value>) -> Jogo {
    let lista = |k: &str| -> Vec<String> {
        d.get(k).and_then(Value::as_array).map_or(vec![], |v| {
            v.iter().map(|x| texto(Some(x)).trim().to_string()).filter(|s| !s.is_empty()).collect()
        })
    };
    let nome = match d.get("nome") {
        Some(v) if crate::py::verdadeiro(v) => texto(Some(v)),
        _ => (if slug == GERAL { NOME_GERAL } else { slug }).to_string(),
    };
    Jogo {
        slug: slug.into(),
        nome,
        ids: lista("ids"),
        assinatura: lista("assinatura"),
        opcoes: d.get("opcoes").and_then(Value::as_object).cloned().unwrap_or_default(),
    }
}

pub fn ler(slug: &str, raiz: &Path) -> Option<Jogo> {
    let arq = pasta_do(slug, raiz).join(ARQ_JOGO);
    if !arq.is_file() {
        return (slug == GERAL).then(|| Jogo::novo(GERAL, NOME_GERAL));
    }
    match ler_json(&arq)? {
        Value::Object(d) => Some(para_jogo(slug, &d)),
        _ => None,
    }
}

pub fn salvar(j: &Jogo, raiz: &Path) -> std::io::Result<PathBuf> {
    let p = pasta_do(&j.slug, raiz);
    fs::create_dir_all(&p)?;
    if !j.geral() {
        fs::create_dir_all(p.join("botoes"))?;
    }
    let arq = p.join(ARQ_JOGO);
    let v = json!({"nome": j.nome, "ids": j.ids, "assinatura": j.assinatura, "opcoes": j.opcoes});
    gravar_json(&arq, &v)?;
    Ok(arq)
}

/// O geral primeiro, depois os jogos em ordem alfabética.
pub fn listar(raiz: &Path) -> Vec<Jogo> {
    let mut out: Vec<Jogo> = vec![];
    if let Ok(rd) = fs::read_dir(raiz) {
        let mut nomes: Vec<String> =
            rd.flatten().filter(|e| e.path().is_dir()).filter_map(|e| e.file_name().into_string().ok()).collect();
        nomes.sort();
        for n in nomes.into_iter().filter(|n| n != GERAL) {
            if let Some(j) = ler(&n, raiz) {
                out.push(j);
            }
        }
    }
    out.sort_by_key(|j| j.nome.to_lowercase());
    let mut r = vec![ler(GERAL, raiz).unwrap_or_else(|| Jogo::novo(GERAL, NOME_GERAL))];
    r.extend(out);
    r
}

/// Cria `jogos/<slug>/` (sem apagar nada se já existir).
pub fn criar(nome: &str, raiz: &Path, ids: &[String]) -> std::io::Result<Jogo> {
    let nome = if nome.trim().is_empty() { "Novo jogo" } else { nome.trim() };
    let base = slugificar(nome);
    let (mut slug, mut n) = (base.clone(), 2);
    while pasta_do(&slug, raiz).join(ARQ_JOGO).exists() || slug == GERAL {
        slug = format!("{base}-{n}");
        n += 1;
    }
    let mut j = Jogo::novo(&slug, nome);
    j.ids = ids.to_vec();
    salvar(&j, raiz)?;
    Ok(j)
}

pub fn apagar(slug: &str, raiz: &Path) -> bool {
    if slug.is_empty() || slug == GERAL {
        return false;
    }
    let p = pasta_do(slug, raiz);
    p.is_dir() && fs::remove_dir_all(p).is_ok()
}

pub fn nome_de(slug: &str, raiz: &Path) -> String {
    let s = if slug.is_empty() { GERAL } else { slug };
    ler(s, raiz).map_or_else(|| (if slug.is_empty() { NOME_GERAL } else { slug }).to_string(), |j| j.nome)
}

/// (pasta, botoes.json) do geral, quando um jogo está escolhido (variáveis de ambiente do Python).
pub fn camada_geral() -> (Option<String>, Option<String>) {
    let v = |k: &str| std::env::var(k).ok().map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    (v("AUTOCLICK_GERAL_PASTA"), v("AUTOCLICK_GERAL_CONFIG"))
}

pub fn slug_ativo() -> String {
    std::env::var("AUTOCLICK_JOGO").ok().map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).unwrap_or_else(|| GERAL.into())
}

// ------------------------------------------------------------------------- //
// Perfis antigos
// ------------------------------------------------------------------------- //
const CAMPOS_PERFIL: [(&str, &str); 7] = [
    ("modo", "modo_auto"), ("intervalo", "intervalo"), ("cooldown", "cooldown"), ("variacao", "variacao"),
    ("confianca", "confianca"), ("inatividade", "inatividade"), ("ao_travar", "ao_travar"),
];

/// Move cada `perfis/X.json` para `jogos/X/perfil.json` (o "roblox" vira o geral). Devolve os nomes movidos.
pub fn migrar_perfis(perfis: &Path, raiz: &Path) -> Vec<String> {
    let mut movidos = vec![];
    let Ok(rd) = fs::read_dir(perfis) else { return movidos };
    let mut arqs: Vec<PathBuf> = rd.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "json")).collect();
    arqs.sort();
    for arq in arqs {
        let Some(Value::Object(dd)) = ler_json(&arq) else { continue };
        let stem = arq.file_stem().and_then(|s| s.to_str()).unwrap_or("").to_string();
        let slug = if stem.to_lowercase() == "roblox" { GERAL.to_string() } else { slugificar(&stem) };
        let mut j = ler(&slug, raiz).unwrap_or_else(|| Jogo::novo(&slug, if slug == GERAL { NOME_GERAL } else { &stem }));
        for (k, campo) in CAMPOS_PERFIL {
            if let Some(v) = dd.get(k) {
                if !j.opcoes.contains_key(campo) {
                    j.opcoes.insert(campo.into(), v.clone());
                }
            }
        }
        let _ = salvar(&j, raiz);
        let destino = pasta_do(&slug, raiz).join("perfil.json");
        if !destino.exists() && (fs::rename(&arq, &destino).is_ok() || (fs::copy(&arq, &destino).is_ok() && fs::remove_file(&arq).is_ok())) {
            movidos.push(stem);
        }
    }
    movidos
}

pub fn perfil_em_jogos(nome: &str, raiz: &Path) -> Option<PathBuf> {
    let primeiro = if nome.to_lowercase() == "roblox" { GERAL.to_string() } else { slugificar(nome) };
    [primeiro, nome.to_string()].iter().map(|s| pasta_do(s, raiz).join("perfil.json")).find(|p| p.is_file())
}

// ------------------------------------------------------------------------- //
// Detecção do jogo pelos logs do Roblox (melhor esforço)
// ------------------------------------------------------------------------- //
fn padroes_id() -> &'static [Regex; 4] {
    static R: OnceLock<[Regex; 4]> = OnceLock::new();
    R.get_or_init(|| {
        [
            Regex::new(r"(?i)place\s*_?id\s*[:=]\s*(\d{4,})").unwrap(),
            Regex::new(r"(?i)universe\s*_?id\s*[:=]\s*(\d{4,})").unwrap(),
            Regex::new(r"(?i)\bplace\s+(\d{4,})").unwrap(),
            Regex::new(r"(?i)/games/(\d{4,})").unwrap(),
        ]
    })
}

/// Onde o Roblox guarda os logs: a instalação normal (`%LOCALAPPDATA%\Roblox\logs`) e a da Microsoft Store
/// (`%LOCALAPPDATA%\Packages\ROBLOXCORPORATION.ROBLOX_*\LocalCache\Local\Roblox\logs`).
pub fn pastas_candidatas(local_app_data: &Path) -> Vec<PathBuf> {
    let mut v = vec![local_app_data.join("Roblox").join("logs")];
    if let Ok(rd) = fs::read_dir(local_app_data.join("Packages")) {
        for e in rd.flatten() {
            if e.file_name().to_string_lossy().to_uppercase().starts_with("ROBLOXCORPORATION.ROBLOX") {
                v.push(e.path().join("LocalCache").join("Local").join("Roblox").join("logs"));
            }
        }
    }
    v
}

/// Entre as pastas que existem, a que tem o log mais recente (a do Roblox que está aberto agora).
pub fn escolher_pasta(candidatas: &[PathBuf]) -> Option<PathBuf> {
    let mtime = |p: &PathBuf| -> Option<std::time::SystemTime> {
        fs::read_dir(p).ok()?.flatten().filter(|e| e.path().extension().is_some_and(|x| x == "log")).filter_map(|e| e.metadata().ok()?.modified().ok()).max()
    };
    let mut existentes: Vec<&PathBuf> = candidatas.iter().filter(|p| p.is_dir()).collect();
    existentes.sort_by_key(|p| std::cmp::Reverse(mtime(p)));
    existentes.first().map(|p| (*p).clone())
}

pub fn pasta_logs_roblox() -> Option<PathBuf> {
    if let Some(v) = std::env::var("AUTOCLICK_ROBLOX_LOGS").ok().map(|s| s.trim().to_string()).filter(|s| !s.is_empty()) {
        let p = PathBuf::from(v);
        return p.is_dir().then_some(p);
    }
    let base = std::env::var("LOCALAPPDATA").ok().filter(|s| !s.is_empty())?;
    escolher_pasta(&pastas_candidatas(Path::new(&base)))
}

/// Por que a detecção pelos logs não achou nada (para a mensagem na tela).
pub fn motivo_sem_ids(pasta_logs: Option<&Path>) -> String {
    let Some(pasta) = pasta_logs.map(Path::to_path_buf).or_else(pasta_logs_roblox) else {
        return "não encontrei a pasta de logs do Roblox (procurei em %LOCALAPPDATA%\\Roblox\\logs e na versão da Microsoft Store)".into();
    };
    let Some(arq) = log_mais_novo(&pasta, 6.0 * 3600.0) else {
        return format!("não há log do Roblox das últimas 6 horas em {} (abra o jogo e tente de novo)", pasta.display());
    };
    let nome = arq.file_name().and_then(|n| n.to_str()).unwrap_or("");
    format!("o log mais novo ({nome}) ainda não mostra o id de nenhum jogo (entre num jogo e tente de novo)")
}

fn log_mais_novo(pasta: &Path, ate_s: f64) -> Option<PathBuf> {
    let agora = std::time::SystemTime::now();
    let (m, f) = fs::read_dir(pasta)
        .ok()?
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "log"))
        .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
        .max()?;
    (agora.duration_since(m).map_or(0.0, |d| d.as_secs_f64()) <= ate_s).then_some(f)
}

/// Os últimos `limite` bytes do arquivo, como texto.
pub fn ler_cauda(arq: &Path, limite: u64) -> String {
    let Ok(mut f) = fs::File::open(arq) else { return String::new() };
    let tam = f.seek(SeekFrom::End(0)).unwrap_or(0);
    let _ = f.seek(SeekFrom::Start(tam.saturating_sub(limite)));
    let mut buf = vec![];
    let _ = f.read_to_end(&mut buf);
    String::from_utf8_lossy(&buf).into_owned()
}

/// Ids de lugar/universo na ordem em que aparecem (o último é o jogo atual).
pub fn ids_no_texto(texto: &str) -> Vec<String> {
    let mut a: Vec<(usize, String)> = vec![];
    for r in padroes_id() {
        for c in r.captures_iter(texto) {
            a.push((c.get(0).unwrap().start(), c[1].to_string()));
        }
    }
    a.sort();
    a.into_iter().map(|(_, i)| i).collect()
}

fn ultimo(texto: &str, padroes: &[Regex]) -> String {
    let (mut pos, mut achado) = (None::<usize>, String::new());
    for r in padroes {
        for c in r.captures_iter(texto) {
            let s = c.get(0).unwrap().start();
            if pos.is_none_or(|p| s > p) {
                pos = Some(s);
                achado = c[1].to_string();
            }
        }
    }
    achado
}

/// Os ids do jogo atual nos logs: [place id, universe id] (os que existirem).
pub fn ids_recentes(pasta_logs: Option<&Path>) -> Vec<String> {
    static P: OnceLock<([Regex; 3], [Regex; 1])> = OnceLock::new();
    let (place, uni) = P.get_or_init(|| {
        (
            [
                Regex::new(r#"(?i)place\s*_?id\s*[:=]\s*"?(\d{4,})"#).unwrap(),
                Regex::new(r"(?i)\bplace\s+(\d{4,})").unwrap(),
                Regex::new(r"(?i)/games/(\d{4,})").unwrap(),
            ],
            [Regex::new(r#"(?i)universe\s*_?id\s*[:=]\s*"?(\d{4,})"#).unwrap()],
        )
    });
    let pasta = pasta_logs.map(Path::to_path_buf).or_else(pasta_logs_roblox);
    let Some(arq) = pasta.and_then(|p| log_mais_novo(&p, 6.0 * 3600.0)) else { return vec![] };
    let t = ler_cauda(&arq, 400_000);
    let mut out: Vec<String> = vec![];
    for i in [ultimo(&t, place), ultimo(&t, uni)] {
        if !i.is_empty() && !out.contains(&i) {
            out.push(i);
        }
    }
    out
}

/// Ids do jogo em que o Roblox está AGORA: o lugar da última entrada nos logs e o universo dessa mesma entrada
/// (o primeiro universo que aparece a partir da linha dela). Não mistura com jogos por onde você passou antes.
pub fn ids_do_jogo_atual(texto: &str) -> Vec<String> {
    static P: OnceLock<([Regex; 3], Regex)> = OnceLock::new();
    let (place, uni) = P.get_or_init(|| {
        (
            [
                Regex::new(r#"(?i)place\s*_?id\s*[:=]\s*"?(\d{4,})"#).unwrap(),
                Regex::new(r"(?i)\bplace\s+(\d{4,})").unwrap(),
                Regex::new(r"(?i)/games/(\d{4,})").unwrap(),
            ],
            Regex::new(r#"(?i)universe\s*_?id\s*[:=]\s*"?(\d{4,})"#).unwrap(),
        )
    });
    let mut ultimo_lugar: Option<(usize, String)> = None;
    for r in place {
        for c in r.captures_iter(texto) {
            let s = c.get(0).unwrap().start();
            if ultimo_lugar.as_ref().is_none_or(|(p, _)| s > *p) {
                ultimo_lugar = Some((s, c[1].to_string()));
            }
        }
    }
    let Some((pos, lugar)) = ultimo_lugar else {
        // sem lugar nos logs: o último universo que houver
        return uni.captures_iter(texto).last().map(|c| vec![c[1].to_string()]).unwrap_or_default();
    };
    let inicio_da_linha = texto[..pos].rfind('\n').map_or(0, |i| i + 1);
    let mut ids = vec![lugar];
    if let Some(c) = uni.captures(&texto[inicio_da_linha..]) {
        let u = c[1].to_string();
        if !ids.contains(&u) {
            ids.push(u);
        }
    }
    ids
}

/// Os ids do jogo atual nos logs (veja `ids_do_jogo_atual`).
pub fn ids_atuais(pasta_logs: Option<&Path>) -> Vec<String> {
    let pasta = pasta_logs.map(Path::to_path_buf).or_else(pasta_logs_roblox);
    let Some(arq) = pasta.and_then(|p| log_mais_novo(&p, 6.0 * 3600.0)) else { return vec![] };
    ids_do_jogo_atual(&ler_cauda(&arq, 400_000))
}

/// (slug do jogo reconhecido, id do jogo atual nos logs ou ""). Só vale o jogo em que o Roblox está agora:
/// um jogo cadastrado onde você passou antes (teleportes) NÃO é reconhecido.
pub fn detectar_por_logs(jogos: &[Jogo], pasta_logs: Option<&Path>) -> (Option<String>, String) {
    let ids = ids_atuais(pasta_logs);
    let Some(primeiro) = ids.first() else { return (None, String::new()) };
    for i in &ids {
        if let Some(j) = jogos.iter().find(|j| !j.geral() && j.ids.contains(i)) {
            return (Some(j.slug.clone()), i.clone());
        }
    }
    (None, primeiro.clone())
}

/// Só as linhas úteis dos logs, sem dados de login, para o usuário mandar numa conversa de suporte.
pub fn coletar_pistas(pasta_logs: Option<&Path>, maxlinhas: usize) -> String {
    static PISTA: OnceLock<Regex> = OnceLock::new();
    static CARIMBO: OnceLock<Regex> = OnceLock::new();
    static SEGREDO: OnceLock<Regex> = OnceLock::new();
    let pista = rx(&PISTA, r"(?i)place\s*_?id|universe\s*_?id|\bplace\s+\d|/games/\d|joining game|game_join|teleport|disconnect");
    let Some(pasta) = pasta_logs.map(Path::to_path_buf).or_else(pasta_logs_roblox) else {
        return "Pasta de logs do Roblox não encontrada (procurei em %LOCALAPPDATA%\\Roblox\\logs).".into();
    };
    let Some(arq) = log_mais_novo(&pasta, 7.0 * 24.0 * 3600.0) else { return "Nenhum log recente do Roblox.".into() };
    let mut vistas: Vec<String> = vec![];
    for ln in ler_cauda(&arq, 400_000).lines() {
        if pista.is_match(ln) {
            let t = ln.trim();
            let t = rx(&CARIMBO, r"^\S+\s+").replace(t, "").into_owned();
            let t: String = t.chars().take(200).collect();
            let t = rx(&SEGREDO, r"(?i)(token|cookie|ticket|auth)\S*[:=]\s*\S+").replace_all(&t, "${1}=***").into_owned();
            if !vistas.contains(&t) {
                vistas.push(t);
            }
        }
    }
    let mut ids: Vec<String> = vec![];
    for i in ids_no_texto(&vistas.join("\n")) {
        if !ids.contains(&i) {
            ids.push(i);
        }
    }
    let ids_txt = if ids.is_empty() { "nenhum".to_string() } else { ids.join(", ") };
    let nome = arq.file_name().and_then(|n| n.to_str()).unwrap_or("");
    let mut linhas = vec![format!("Log: {nome}"), format!("Ids encontrados: {ids_txt}"), format!("Linhas úteis (últimas {maxlinhas}):")];
    linhas.extend(vistas.iter().skip(vistas.len().saturating_sub(maxlinhas)).cloned());
    linhas.join("\n")
}

// ------------------------------------------------------------------------- //
// Estatísticas por jogo
// ------------------------------------------------------------------------- //
fn f(v: &Value, k: &str) -> f64 {
    v.get(k).filter(|x| crate::py::verdadeiro(x)).and_then(como_f64).unwrap_or(0.0)
}
fn i(v: &Value, k: &str) -> i64 {
    v.get(k).filter(|x| crate::py::verdadeiro(x)).and_then(como_i64).unwrap_or(0)
}

/// Uma linha por jogo: sessões, tempo, voltas, voltas/hora, tempo médio de volta, botões.
pub fn estatisticas(sessoes: &[Value]) -> Vec<Value> {
    struct L {
        jogo: String,
        sessoes: i64,
        segundos: f64,
        voltas: i64,
        acoes: i64,
        botoes: Map<String, Value>,
    }
    let mut por: Vec<L> = vec![];
    for s in sessoes {
        let slug = match s.get("jogo") {
            Some(v) if crate::py::verdadeiro(v) => texto(Some(v)),
            _ => GERAL.to_string(),
        };
        let pos = por.iter().position(|l| l.jogo == slug).unwrap_or_else(|| {
            por.push(L { jogo: slug.clone(), sessoes: 0, segundos: 0.0, voltas: 0, acoes: 0, botoes: Map::new() });
            por.len() - 1
        });
        let r = &mut por[pos];
        r.sessoes += 1;
        r.segundos += f(s, "duracao_seg") - f(s, "pausado_seg");
        r.voltas += i(s, "partidas");
        r.acoes += i(s, "total_acoes");
        if let Some(Value::Object(c)) = s.get("cliques") {
            for (k, v) in c {
                let atual = r.botoes.get(k).and_then(Value::as_i64).unwrap_or(0);
                r.botoes.insert(k.clone(), Value::from(atual + como_i64(v).unwrap_or(0)));
            }
        }
    }
    let mut out: Vec<(f64, Value)> = por
        .into_iter()
        .map(|r| {
            let seg = r.segundos.max(0.0);
            let vh = if seg > 0.0 && r.voltas != 0 { arredondar_1(r.voltas as f64 / (seg / 3600.0)) } else { 0.0 };
            let sv = if r.voltas != 0 { arredondar_1(seg / r.voltas as f64) } else { 0.0 };
            (
                seg,
                json!({"jogo": r.jogo, "sessoes": r.sessoes, "segundos": seg, "voltas": r.voltas, "acoes": r.acoes,
                       "botoes": r.botoes, "voltas_hora": vh, "seg_por_volta": sv}),
            )
        })
        .collect();
    out.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
    out.into_iter().map(|(_, v)| v).collect()
}

/// Planilha (separador `;`, decimais com vírgula) das estatísticas por jogo.
pub fn csv_estatisticas(sessoes: &[Value], nomes: &HashMap<String, String>) -> String {
    let mut linhas = vec!["jogo;sessoes;tempo_seg;voltas;voltas_por_hora;seg_por_volta;acoes".to_string()];
    for r in estatisticas(sessoes) {
        let jogo = r["jogo"].as_str().unwrap_or("");
        let nome = nomes.get(jogo).map_or(jogo.to_string(), |s| s.clone());
        linhas.push(
            [
                nome,
                r["sessoes"].to_string(),
                arredondar(r["segundos"].as_f64().unwrap_or(0.0)).to_string(),
                r["voltas"].to_string(),
                repr_float(r["voltas_hora"].as_f64().unwrap_or(0.0)).replace('.', ","),
                repr_float(r["seg_por_volta"].as_f64().unwrap_or(0.0)).replace('.', ","),
                r["acoes"].to_string(),
            ]
            .join(";"),
        );
    }
    linhas.join("\n") + "\n"
}

// ------------------------------------------------------------------------- //
// Ajudas da página Jogos
// ------------------------------------------------------------------------- //

/// "123, 456; 789" → ["123", "456", "789"] (sem vazios nem repetidos).
pub fn lista_de_texto(t: &str) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for x in t.replace(';', ",").split(',').map(str::trim).filter(|x| !x.is_empty()) {
        if !out.iter().any(|o| o == x) {
            out.push(x.to_string());
        }
    }
    out
}

/// Em vez de apagar de vez, move `jogos/<slug>` para `jogos/_apagados/<slug>` (com número se já houver).
/// O jogo "geral" não sai. Devolve onde a pasta ficou.
pub fn mover_para_lixeira(slug: &str, raiz: &Path) -> std::io::Result<PathBuf> {
    if slug.is_empty() || slug == GERAL || slug.starts_with('_') || slug.contains(['/', '\\']) || slug.contains("..") {
        return Err(std::io::Error::other("esse jogo não pode ser apagado"));
    }
    let origem = pasta_do(slug, raiz);
    if !origem.is_dir() {
        return Err(std::io::Error::other("a pasta do jogo não existe"));
    }
    let lixo = raiz.join("_apagados");
    fs::create_dir_all(&lixo)?;
    let (mut destino, mut n) = (lixo.join(slug), 2);
    while destino.exists() {
        destino = lixo.join(format!("{slug}-{n}"));
        n += 1;
    }
    fs::rename(&origem, &destino)?;
    Ok(destino)
}

/// Endereços da API pública do Roblox (sem login), só para sugerir o nome do jogo.
pub fn url_universo(id: &str) -> String {
    format!("https://apis.roblox.com/universes/v1/places/{id}/universe")
}
pub fn url_jogos(universo: &str) -> String {
    format!("https://games.roblox.com/v1/games?universeIds={universo}")
}

/// `{"universeId": 123}` → "123".
pub fn universo_da_resposta(json_texto: &str) -> Option<String> {
    let v: Value = serde_json::from_str(json_texto).ok()?;
    match v.get("universeId")? {
        Value::Number(n) => Some(n.to_string()),
        Value::String(s) if !s.trim().is_empty() => Some(s.trim().to_string()),
        _ => None,
    }
}

/// `{"data": [{"name": "Meu jogo"}]}` → "Meu jogo".
pub fn nome_da_resposta(json_texto: &str) -> Option<String> {
    let v: Value = serde_json::from_str(json_texto).ok()?;
    let n = v.get("data")?.as_array()?.first()?.get("name")?.as_str()?.trim().to_string();
    (!n.is_empty()).then_some(n)
}

/// Reconhece o jogo pela tela. `ver(jogo)` devolve (rótulo, confiança) dos PNGs de assinatura achados;
/// vence quem tem mais sinais e, no empate, a maior soma de confiança. Devolve (slug, nome, sinais).
pub fn reconhecer_pela_tela(jogos: &[Jogo], mut ver: impl FnMut(&Jogo) -> Vec<(String, f64)>) -> Option<(String, String, usize)> {
    let mut melhor: Option<(usize, f64, &Jogo)> = None;
    for j in jogos.iter().filter(|j| !j.geral() && !j.assinatura.is_empty()) {
        let mut vistos: Vec<(String, f64)> = vec![];
        for (r, s) in ver(j).into_iter().filter(|(r, _)| j.assinatura.contains(r)) {
            if !vistos.iter().any(|(v, _)| *v == r) {
                vistos.push((r, s));
            }
        }
        if vistos.is_empty() {
            continue;
        }
        let cand = (vistos.len(), vistos.iter().map(|(_, s)| s).sum::<f64>(), j);
        if melhor.as_ref().is_none_or(|m| (cand.0, cand.1) > (m.0, m.1)) {
            melhor = Some(cand);
        }
    }
    melhor.map(|(n, _, j)| (j.slug.clone(), j.nome.clone(), n))
}
