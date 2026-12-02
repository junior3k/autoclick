//! Condições entre botões (`requer` / `ignorar_se` / `etapa`) e o fluxo do jogo em etapas.
//! Mesmas regras do `condicoes.py` do Autoclick em Python.

use crate::py::{como_f64, texto};
use crate::regras::Regra;
use serde_json::{Map, Value};
use std::collections::{BTreeSet, HashMap};

/// Lembra quais botões foram vistos há pouco (para `requer` / `ignorar_se`).
pub struct Visibilidade {
    pub validade: f64,
    visto: HashMap<String, f64>,
}

impl Default for Visibilidade {
    fn default() -> Self {
        Visibilidade::nova(1.5)
    }
}

impl Visibilidade {
    pub fn nova(validade: f64) -> Self {
        Visibilidade { validade, visto: HashMap::new() }
    }

    pub fn atualizar<'a>(&mut self, rotulos: impl IntoIterator<Item = &'a str>, agora: f64) {
        for r in rotulos {
            self.visto.insert(r.to_string(), agora);
        }
    }

    pub fn visivel(&self, nome: &str, agora: f64) -> bool {
        self.visto.get(nome).is_some_and(|t| agora - t <= self.validade)
    }

    pub fn agora_visiveis(&self, agora: f64) -> BTreeSet<String> {
        self.visto.iter().filter(|(_, t)| agora - **t <= self.validade).map(|(n, _)| n.clone()).collect()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Etapa {
    pub nome: String,
    /// Basta UM destes estar à vista para a etapa começar.
    pub quando: Vec<String>,
    /// 0 = sem limite.
    pub timeout: f64,
    /// `avisar`, `parar` ou `reiniciar`.
    pub ao_estourar: String,
}

pub const AO_ESTOURAR_VALIDOS: [&str; 3] = ["avisar", "parar", "reiniciar"];

/// Máquina de estados simples: a etapa atual é a última cujo marcador apareceu.
#[derive(Clone, Debug)]
pub struct Fluxo {
    pub etapas: Vec<Etapa>,
    pub atual: Option<String>,
    desde: f64,
    avisou: bool,
}

impl Fluxo {
    pub fn novo(etapas: Vec<Etapa>, agora: f64) -> Self {
        Fluxo { etapas, atual: None, desde: agora, avisou: false }
    }

    /// Atualiza a etapa. Devolve o nome se ela MUDOU agora.
    pub fn observar(&mut self, visiveis: &BTreeSet<String>, agora: f64) -> Option<String> {
        let mut achada: Option<&Etapa> = None;
        for e in &self.etapas {
            if e.quando.iter().any(|q| visiveis.contains(q)) {
                achada = Some(e); // se vários, vale o último da lista (o mais avançado)
            }
        }
        let nome = achada?.nome.clone();
        if self.atual.as_deref() != Some(nome.as_str()) {
            self.atual = Some(nome.clone());
            self.desde = agora;
            self.avisou = false;
            return Some(nome);
        }
        None
    }

    /// (etapa, segundos) se a etapa atual passou do timeout (uma vez por etapa).
    pub fn estourou(&mut self, agora: f64) -> Option<(Etapa, f64)> {
        let e = self.etapas.iter().find(|e| Some(&e.nome) == self.atual.as_ref())?;
        if e.timeout > 0.0 && agora - self.desde > e.timeout {
            if self.avisou {
                return None;
            }
            self.avisou = true;
            return Some((e.clone(), agora - self.desde));
        }
        None
    }

    pub fn recomecar(&mut self, agora: f64) {
        self.atual = None;
        self.desde = agora;
        self.avisou = false;
    }
}

/// Converte o valor de `"_fluxo"` em um fluxo (`Ok(None)` se não há).
pub fn fluxo_de(bruto: Option<&Value>, origem: &str, agora: f64) -> Result<Option<Fluxo>, String> {
    let bruto = match bruto {
        None | Some(Value::Null) => return Ok(None),
        Some(b) => b,
    };
    let Some(lista) = bruto.as_array().filter(|l| !l.is_empty()) else {
        return Err(format!("{origem}: \"_fluxo\" deve ser uma lista de etapas: [{{\"etapa\": \"nome\", \"quando\": [\"botao\"], \"timeout\": 300}}, ...]"));
    };
    let mut etapas = Vec::new();
    for (i, item) in lista.iter().enumerate() {
        let n = i + 1;
        let Some(d) = item.as_object() else {
            return Err(format!("{origem}: a etapa #{n} de \"_fluxo\" deve ser um objeto."));
        };
        let nome = d.get("etapa").and_then(Value::as_str).filter(|s| !s.is_empty());
        let Some(nome) = nome else {
            return Err(format!("{origem}: a etapa #{n} de \"_fluxo\" precisa de \"etapa\": \"nome\"."));
        };
        let quando: Vec<String> = match d.get("quando") {
            Some(Value::String(s)) => vec![s.clone()],
            Some(Value::Array(a)) => a.iter().map(|x| texto(Some(x))).collect(),
            _ => vec![],
        };
        if quando.is_empty() {
            return Err(format!("{origem}: a etapa \"{nome}\" precisa de \"quando\": [\"botao_visivel\"]."));
        }
        let ao = texto(Some(d.get("ao_estourar").unwrap_or(&Value::String("avisar".into())))).to_lowercase();
        if !AO_ESTOURAR_VALIDOS.contains(&ao.as_str()) {
            return Err(format!("{origem}: \"ao_estourar\" da etapa \"{nome}\" deve ser: {}.", AO_ESTOURAR_VALIDOS.join(", ")));
        }
        let timeout = d.get("timeout").and_then(como_f64).unwrap_or(0.0);
        etapas.push(Etapa { nome: nome.to_string(), quando, timeout, ao_estourar: ao });
    }
    Ok(Some(Fluxo::novo(etapas, agora)))
}

/// Lê o `_fluxo` de um objeto já carregado do `botoes.json`.
pub fn fluxo_do_objeto(dados: &Map<String, Value>, origem: &str, agora: f64) -> Result<Option<Fluxo>, String> {
    fluxo_de(dados.get("_fluxo"), origem, agora)
}

/// Lê o `_fluxo` de um `botoes.json` (arquivo ausente ou ilegível = sem fluxo).
pub fn carregar_fluxo(caminho: &std::path::Path, agora: f64) -> Result<Option<Fluxo>, String> {
    match crate::py::ler_json(caminho) {
        Some(Value::Object(d)) => fluxo_do_objeto(&d, &caminho.display().to_string(), agora),
        _ => Ok(None),
    }
}

/// A regra pode agir agora? `Ok(())` ou `Err(motivo)`.
pub fn permite(regra: &Regra, vis: &Visibilidade, fluxo: Option<&Fluxo>, agora: f64) -> Result<(), String> {
    for n in &regra.requer {
        if !vis.visivel(n, agora) {
            return Err(format!("requer '{n}' à vista"));
        }
    }
    for n in &regra.ignorar_se {
        if vis.visivel(n, agora) {
            return Err(format!("'{n}' está à vista"));
        }
    }
    if let Some(et) = &regra.etapa {
        let atual = fluxo.and_then(|f| f.atual.as_deref());
        if atual != Some(et.as_str()) {
            return Err(format!("só na etapa '{et}' (atual: {})", atual.unwrap_or("nenhuma")));
        }
    }
    Ok(())
}
