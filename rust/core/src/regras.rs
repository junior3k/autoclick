//! Regras por botão (`botoes.json`), escolha entre botões parecidos, estado da partida
//! e registro em CSV. Mesmas validações e mesmas mensagens do Autoclick em Python.

use crate::py::{arredondar, como_f64, como_i64, texto, verdadeiro};
use indexmap::IndexMap;
use serde::Serialize;
use serde_json::{Map, Value};
use std::collections::{BTreeSet, HashMap};
use std::fs;
use std::io::Write;
use std::path::Path;

pub const ACOES_VALIDAS: [&str; 6] = ["clicar", "arrastar", "inicio", "ancora", "marcador", "erro"];
/// Ações que só "olham" (nunca são clicadas).
pub const NAO_CLICAVEIS: [&str; 4] = ["inicio", "ancora", "marcador", "erro"];
pub const AO_VER_VALIDOS: [&str; 3] = ["avisar", "parar", "reconectar"];
pub const ESCOLHAS_VALIDAS: [&str; 3] = ["primeiro", "ultimo", "aleatorio"];

/// Regra de um botão (a chave é o nome do PNG sem extensão).
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Regra {
    pub acao: String,
    /// Por partida; 0 = ilimitado.
    pub vezes: i64,
    pub intervalo: Option<f64>,
    pub destino: Option<(i64, i64)>,
    pub destino_janela: Option<(f64, f64)>,
    pub destino_ancora: Option<(String, i64, i64)>,
    pub offset: (i64, i64),
    pub confirmar_cinza: bool,
    pub queda_saturacao: f64,
    pub tentativas: i64,
    pub espera_confirmacao: f64,
    pub auto_detect: Option<bool>,
    pub escolha: Option<String>,
    pub grupo: Option<String>,
    pub reiniciar_loop: bool,
    pub requer: Vec<String>,
    pub ignorar_se: Vec<String>,
    pub etapa: Option<String>,
    pub ao_ver: String,
    pub reconectar_com: Option<String>,
}

impl Default for Regra {
    fn default() -> Self {
        Regra {
            acao: "clicar".into(),
            vezes: 0,
            intervalo: None,
            destino: None,
            destino_janela: None,
            destino_ancora: None,
            offset: (0, 0),
            confirmar_cinza: false,
            queda_saturacao: 0.5,
            tentativas: 3,
            espera_confirmacao: 0.7,
            auto_detect: None,
            escolha: None,
            grupo: None,
            reiniciar_loop: false,
            requer: vec![],
            ignorar_se: vec![],
            etapa: None,
            ao_ver: "avisar".into(),
            reconectar_com: None,
        }
    }
}

pub type Regras = IndexMap<String, Regra>;

/// Regras do `botoes.json` do jogo somadas às do geral (o jogo vence o geral).
pub fn carregar_regras(caminho: &Path, geral: Option<&Path>) -> Result<Regras, String> {
    let mesmo = |a: &Path, b: &Path| fs::canonicalize(a).ok().zip(fs::canonicalize(b).ok()).is_some_and(|(x, y)| x == y);
    match geral {
        Some(g) if !mesmo(g, caminho) => {
            let mut r = regras_do_arquivo(g)?;
            for (k, v) in regras_do_arquivo(caminho)? {
                r.insert(k, v);
            }
            Ok(r)
        }
        _ => regras_do_arquivo(caminho),
    }
}

fn par(v: &Value) -> Option<&[Value]> {
    v.as_array().filter(|a| a.len() == 2).map(|a| a.as_slice())
}

fn inteiro(v: &Value, caminho: &str, nome: &str) -> Result<i64, String> {
    como_i64(v).ok_or_else(|| format!("{caminho}: valor inválido em '{nome}' (era esperado um número inteiro)."))
}

fn decimal(v: &Value, caminho: &str, nome: &str) -> Result<f64, String> {
    como_f64(v).ok_or_else(|| format!("{caminho}: valor inválido em '{nome}' (era esperado um número)."))
}

/// Lê um `botoes.json`. Arquivo ausente = sem regras; erro = mensagem pronta para mostrar.
pub fn regras_do_arquivo(caminho: &Path) -> Result<Regras, String> {
    let c = caminho.display().to_string();
    if !caminho.is_file() {
        return Ok(Regras::new());
    }
    let txt = fs::read_to_string(caminho).map_err(|e| format!("{c}: {e}"))?;
    let bruto: Value = serde_json::from_str(&txt).map_err(|e| format!("{c}: JSON inválido ({e})."))?;
    let Value::Object(bruto) = bruto else {
        return Err(format!("{c}: o arquivo deve ser um objeto JSON: {{\"botao\": {{...}}}}."));
    };
    let mut regras = Regras::new();
    for (nome, dados) in &bruto {
        if nome.starts_with('_') {
            continue; // chaves iniciadas por _ são comentários
        }
        let Value::Object(d) = dados else {
            return Err(format!("{c}: a regra de '{nome}' deve ser um objeto."));
        };
        regras.insert(nome.clone(), regra_de(d, &c, nome)?);
    }
    Ok(regras)
}

fn regra_de(d: &Map<String, Value>, c: &str, nome: &str) -> Result<Regra, String> {
    let acao = texto(Some(d.get("acao").unwrap_or(&Value::String("clicar".into())))).to_lowercase();
    if !ACOES_VALIDAS.contains(&acao.as_str()) {
        return Err(format!("{c}: ação inválida em '{nome}': '{acao}' (use: {}).", ACOES_VALIDAS.join(", ")));
    }
    let (mut destino, mut destino_janela, mut destino_ancora) = (None, None, None);
    let formatos = "deve ser [x, y], {\"janela\": [fx, fy]} ou {\"ancora\": \"nome_do_png\", \"offset\": [dx, dy]}";
    if let Some(dr) = d.get("destino") {
        if let Some(l) = par(dr) {
            destino = Some((inteiro(&l[0], c, nome)?, inteiro(&l[1], c, nome)?));
        } else if let Value::Object(dd) = dr {
            if let Some(jr) = dd.get("janela") {
                let Some(jl) = par(jr) else {
                    return Err(format!("{c}: \"janela\" em destino de '{nome}' deve ser [fx, fy] (frações de 0 a 1 da janela)."));
                };
                let (fx, fy) = (decimal(&jl[0], c, nome)?, decimal(&jl[1], c, nome)?);
                if !((0.0..=1.0).contains(&fx) && (0.0..=1.0).contains(&fy)) {
                    return Err(format!(
                        "{c}: destino.janela de '{nome}' deve ter valores entre 0 e 1 (fração da largura e da altura da janela)."
                    ));
                }
                destino_janela = Some((fx, fy));
            } else if let Some(anc) = dd.get("ancora") {
                let padrao = Value::Array(vec![0.into(), 0.into()]);
                let Some(ol) = par(dd.get("offset").unwrap_or(&padrao)) else {
                    return Err(format!("{c}: destino.offset de '{nome}' deve ser [dx, dy]."));
                };
                destino_ancora = Some((texto(Some(anc)), inteiro(&ol[0], c, nome)?, inteiro(&ol[1], c, nome)?));
            } else {
                return Err(format!("{c}: 'destino' de '{nome}' {formatos}."));
            }
        } else {
            return Err(format!("{c}: 'destino' de '{nome}' {formatos}."));
        }
    }
    if acao == "arrastar" && destino.is_none() && destino_janela.is_none() && destino_ancora.is_none() {
        return Err(format!("{c}: '{nome}' é 'arrastar' mas não tem 'destino'."));
    }
    let mut offset = (0, 0);
    if let Some(o) = d.get("offset") {
        let Some(ol) = par(o) else {
            return Err(format!("{c}: 'offset' de '{nome}' deve ser [dx, dy]."));
        };
        offset = (inteiro(&ol[0], c, nome)?, inteiro(&ol[1], c, nome)?);
    }
    let intervalo = match d.get("intervalo") {
        Some(v) if !v.is_null() => Some(decimal(v, c, nome)?),
        _ => None,
    };
    let auto_detect = match d.get("auto_detect") {
        None | Some(Value::Null) => None,
        Some(Value::Bool(b)) => Some(*b),
        Some(_) => return Err(format!("{c}: 'auto_detect' de '{nome}' deve ser true ou false.")),
    };
    let grupo = d.get("grupo").filter(|v| !v.is_null());
    let mut escolha: Option<Value> = d.get("escolha").filter(|v| !v.is_null()).cloned();
    if escolha.is_none() && grupo.is_some() {
        escolha = Some(Value::String("primeiro".into()));
    }
    if let Some(e) = &escolha {
        if !e.as_str().is_some_and(|s| ESCOLHAS_VALIDAS.contains(&s)) {
            return Err(format!("{c}: 'escolha' de '{nome}' deve ser uma de: {}.", ESCOLHAS_VALIDAS.join(", ")));
        }
    }
    let reiniciar_loop = match d.get("reiniciar_loop") {
        None => false,
        Some(Value::Bool(b)) => *b,
        Some(_) => return Err(format!("{c}: 'reiniciar_loop' de '{nome}' deve ser true ou false.")),
    };
    let lista_nomes = |chave: &str| -> Result<Vec<String>, String> {
        match d.get(chave) {
            None | Some(Value::Null) => Ok(vec![]),
            Some(Value::String(s)) => Ok(vec![s.clone()]),
            Some(Value::Array(a)) => Ok(a.iter().map(|x| texto(Some(x))).collect()),
            Some(_) => Err(format!("{c}: '{chave}' de '{nome}' deve ser um nome ou uma lista de nomes.")),
        }
    };
    let ao_ver = texto(Some(d.get("ao_ver").unwrap_or(&Value::String("avisar".into())))).to_lowercase();
    if !AO_VER_VALIDOS.contains(&ao_ver.as_str()) {
        return Err(format!("{c}: 'ao_ver' de '{nome}' deve ser: {}.", AO_VER_VALIDOS.join(", ")));
    }
    let requer = lista_nomes("requer")?;
    let ignorar_se = lista_nomes("ignorar_se")?;
    let arrastar = acao == "arrastar";
    let padrao_vezes = Value::from(if arrastar { 1 } else { 0 });
    Ok(Regra {
        requer,
        ignorar_se,
        etapa: d.get("etapa").filter(|v| !v.is_null()).map(|v| texto(Some(v))),
        ao_ver,
        reconectar_com: d.get("reconectar_com").filter(|v| verdadeiro(v)).map(|v| texto(Some(v))),
        escolha: escolha.and_then(|e| e.as_str().map(str::to_string)),
        grupo: grupo.map(|v| texto(Some(v))),
        reiniciar_loop,
        auto_detect,
        acao,
        vezes: inteiro(d.get("vezes").unwrap_or(&padrao_vezes), c, nome)?,
        intervalo,
        destino,
        destino_janela,
        destino_ancora,
        offset,
        confirmar_cinza: d.get("confirmar_cinza").map_or(arrastar, verdadeiro),
        queda_saturacao: d.get("queda_saturacao").map_or(Ok(0.5), |v| decimal(v, c, nome))?,
        tentativas: d.get("tentativas").map_or(Ok(3), |v| inteiro(v, c, nome))?,
        espera_confirmacao: d.get("espera_confirmacao").map_or(Ok(0.7), |v| decimal(v, c, nome))?,
    })
}

/// Lê `"_janela": "Título"` do `botoes.json`.
pub fn carregar_janela_config(caminho: &Path) -> Option<String> {
    let v = crate::py::ler_json(caminho)?;
    let t = v.as_object()?.get("_janela")?.as_str()?.trim();
    (!t.is_empty()).then(|| t.to_string())
}

/// Posição (x, y, w, h) da janela do jogo na tela.
pub type Regiao = (i64, i64, i64, i64);
/// nome -> (x_tela, y_tela, tela_px_por_px_do_png_x, idem_y, quando_visto)
pub type Ancora = (f64, f64, f64, f64, f64);

/// Converte o destino da regra em coordenadas de tela agora: `Ok(ponto)` ou `Err(motivo)`.
pub fn resolver_destino(r: &Regra, janela: Option<Regiao>, ancoras: &HashMap<String, Ancora>, agora: f64, validade: f64) -> Result<(i64, i64), String> {
    if let Some(d) = r.destino {
        return Ok(d);
    }
    if let Some((fx, fy)) = r.destino_janela {
        let Some(j) = janela else { return Err("janela do jogo não encontrada".into()) };
        return Ok((arredondar(j.0 as f64 + fx * j.2 as f64), arredondar(j.1 as f64 + fy * j.3 as f64)));
    }
    if let Some((nome, dx, dy)) = &r.destino_ancora {
        return match ancoras.get(nome) {
            Some(a) if agora - a.4 <= validade => Ok((arredondar(a.0 + *dx as f64 * a.2), arredondar(a.1 + *dy as f64 * a.3))),
            _ => Err(format!("a âncora '{nome}' não está visível")),
        };
    }
    Err("regra sem destino".into())
}

/// Um botão detectado na tela.
#[derive(Clone, Debug, PartialEq)]
pub struct Hit {
    pub x: i64,
    pub y: i64,
    pub w: i64,
    pub h: i64,
    pub rotulo: String,
    pub score: f64,
    /// Escala do recorte que casou (1.0 = tamanho original do PNG).
    pub escala: f64,
}

impl Hit {
    pub fn novo(x: i64, y: i64, w: i64, h: i64, rotulo: &str) -> Hit {
        Hit { x, y, w, h, rotulo: rotulo.into(), score: 1.0, escala: 1.0 }
    }
    pub fn centro(&self) -> (i64, i64) {
        (self.x + self.w.div_euclid(2), self.y + self.h.div_euclid(2))
    }
}

/// "Escolha UM": vários botões parecidos aparecem juntos e basta clicar em um, uma vez por aparição.
pub struct Escolhedor {
    pub rearme: f64,
    pub retentar_apos: f64,
    travados: IndexMap<String, f64>,
    visto: HashMap<String, f64>,
    sorteio: Box<dyn FnMut(usize) -> usize>,
}

impl Escolhedor {
    pub fn novo(rearme: f64, retentar_apos: f64) -> Self {
        let mut estado: u64 = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(88172645463325252, |d| d.as_nanos() as u64 | 1);
        let sorteio = move |n: usize| {
            estado ^= estado << 13;
            estado ^= estado >> 7;
            estado ^= estado << 17;
            (estado % n.max(1) as u64) as usize
        };
        Escolhedor { rearme, retentar_apos, travados: IndexMap::new(), visto: HashMap::new(), sorteio: Box::new(sorteio) }
    }

    /// Troca o sorteio (para testes).
    pub fn com_sorteio(mut self, f: impl FnMut(usize) -> usize + 'static) -> Self {
        self.sorteio = Box::new(f);
        self
    }

    pub fn grupo_de(h: &Hit, regras: &Regras) -> Option<String> {
        let r = regras.get(&h.rotulo)?;
        r.escolha.as_ref()?;
        Some(r.grupo.clone().filter(|g| !g.is_empty()).unwrap_or_else(|| h.rotulo.clone()))
    }

    pub fn filtrar(&mut self, hits: &[Hit], regras: &Regras, agora: f64) -> Vec<Hit> {
        let mut por_grupo: IndexMap<String, Vec<Hit>> = IndexMap::new();
        let mut livres: Vec<Hit> = vec![];
        for h in hits {
            match Self::grupo_de(h, regras) {
                None => livres.push(h.clone()),
                Some(g) => por_grupo.entry(g).or_default().push(h.clone()),
            }
        }
        let grupos: Vec<String> = self.travados.keys().cloned().collect();
        for g in grupos {
            let travado = self.travados[&g];
            let a_vista = por_grupo.contains_key(&g);
            let sumiu_ha_tempo = !a_vista && agora - self.visto.get(&g).copied().unwrap_or(0.0) >= self.rearme;
            let sem_resposta = a_vista && agora - travado >= self.retentar_apos;
            if sumiu_ha_tempo || sem_resposta {
                self.travados.shift_remove(&g);
            }
        }
        for (g, lista) in &por_grupo {
            self.visto.insert(g.clone(), agora);
            if self.travados.contains_key(g) {
                continue;
            }
            let modo = regras[&lista[0].rotulo].escolha.as_deref();
            let mut ord = lista.clone();
            ord.sort_by_key(|k| (k.x, k.y));
            livres.push(match modo {
                Some("ultimo") => ord[ord.len() - 1].clone(),
                Some("aleatorio") => ord[(self.sorteio)(ord.len())].clone(),
                _ => ord[0].clone(),
            });
        }
        livres
    }

    pub fn travar(&mut self, h: &Hit, regras: &Regras, agora: f64) {
        if let Some(g) = Self::grupo_de(h, regras) {
            self.travados.insert(g.clone(), agora);
            self.visto.insert(g, agora);
        }
    }
}

/// Memória da partida atual: o que já foi feito e o que desistimos de fazer.
#[derive(Clone, Debug, PartialEq)]
pub struct Estado {
    pub partida: i64,
    pub feitos: HashMap<String, i64>,
    pub tentativas: HashMap<String, i64>,
    pub desistiu: BTreeSet<String>,
    pub inicio_visivel: bool,
}

impl Default for Estado {
    fn default() -> Self {
        Estado { partida: 1, feitos: HashMap::new(), tentativas: HashMap::new(), desistiu: BTreeSet::new(), inicio_visivel: false }
    }
}

impl Estado {
    pub fn zerar(&mut self) {
        self.partida += 1;
        self.feitos.clear();
        self.tentativas.clear();
        self.desistiu.clear();
    }
}

/// Log CSV das ações automáticas (mesmo formato do Python: separador `,`, linhas `\r\n`).
pub struct Registro {
    inicio: std::time::Instant,
    arq: Option<std::fs::File>,
    agora_texto: Box<dyn Fn() -> String + Send>,
}

pub const CABECALHO: [&str; 9] = ["horario", "t_seg", "tipo", "botao", "x", "y", "x2", "y2", "detalhe"];

fn campo_csv(s: &str) -> String {
    if s.contains([',', '"', '\r', '\n']) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

fn linha_csv(campos: &[String]) -> String {
    let mut s = campos.iter().map(|c| campo_csv(c)).collect::<Vec<_>>().join(",");
    s.push_str("\r\n");
    s
}

impl Registro {
    /// Sem caminho = não grava nada. `agora_texto` dá o horário local (ISO, milissegundos).
    pub fn novo(caminho: Option<&Path>, agora_texto: impl Fn() -> String + Send + 'static) -> std::io::Result<Self> {
        let mut arq = None;
        if let Some(p) = caminho {
            if let Some(pai) = p.parent() {
                fs::create_dir_all(pai)?;
            }
            let novo = fs::metadata(p).map_or(true, |m| m.len() == 0);
            let mut f = fs::OpenOptions::new().create(true).append(true).open(p)?;
            if novo {
                f.write_all(linha_csv(&CABECALHO.iter().map(|s| s.to_string()).collect::<Vec<_>>()).as_bytes())?;
            }
            arq = Some(f);
        }
        Ok(Registro { inicio: std::time::Instant::now(), arq, agora_texto: Box::new(agora_texto) })
    }

    /// Horário local no formato do Python (`isoformat(timespec="milliseconds")`).
    pub fn horario_local() -> String {
        chrono::Local::now().format("%Y-%m-%dT%H:%M:%S%.3f").to_string()
    }

    pub fn ativo(&self) -> bool {
        self.arq.is_some()
    }

    #[allow(clippy::too_many_arguments)]
    pub fn log(&mut self, tipo: &str, botao: &str, x: Option<i64>, y: Option<i64>, x2: Option<i64>, y2: Option<i64>, detalhe: &str) {
        let Some(f) = self.arq.as_mut() else { return };
        let n = |v: Option<i64>| v.map_or(String::new(), |v| v.to_string());
        let campos = [
            (self.agora_texto)(),
            format!("{:.3}", self.inicio.elapsed().as_secs_f64()),
            tipo.to_string(),
            botao.to_string(),
            n(x),
            n(y),
            n(x2),
            n(y2),
            detalhe.to_string(),
        ];
        let _ = f.write_all(linha_csv(&campos).as_bytes());
        let _ = f.flush();
    }

    pub fn fechar(&mut self) {
        self.arq = None;
    }
}
