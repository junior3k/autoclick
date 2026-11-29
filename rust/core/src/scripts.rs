//! Biblioteca de scripts de um jogo (porta de `pag_gravacao.py`): listar, duplicar, renomear,
//! apagar e importar. Um script é um arquivo `gravacoes/NOME.json` ao lado da `rotina.json`
//! (o `gravacao.json` do jogo aparece como "principal").

use crate::py::{como_f64, verdadeiro};
use crate::rotina;
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq)]
pub struct Info {
    pub nome: String,
    pub eventos: i64,
    pub segundos: i64,
}

fn dados(arq: &Path) -> Option<Value> {
    serde_json::from_str(&fs::read_to_string(arq).ok()?).ok()
}

/// Quantos eventos há no arquivo (0 se não existe, está vazio ou ilegível).
pub fn eventos_da_gravacao(arq: &Path) -> i64 {
    dados(arq).and_then(|d| d.get("eventos")?.as_array().map(|a| a.len() as i64)).unwrap_or(0)
}

/// Duração em segundos: último evento + cauda (arredondada como no Python).
pub fn segundos_da_gravacao(arq: &Path) -> i64 {
    let Some(d) = dados(arq) else { return 0 };
    let Some(ev) = d.get("eventos").and_then(Value::as_array) else { return 0 };
    let ult = ev.iter().filter_map(|e| e.get("t").and_then(como_f64)).fold(0.0_f64, f64::max);
    let cauda = d.get("cauda").filter(|v| verdadeiro(v)).and_then(como_f64).unwrap_or(0.0).max(0.0);
    crate::py::arredondar(ult + cauda)
}

pub fn listar(rotina_json: &Path) -> Vec<Info> {
    rotina::listar_scripts(rotina_json)
        .into_iter()
        .map(|(nome, p)| Info { nome, eventos: eventos_da_gravacao(&p), segundos: segundos_da_gravacao(&p) })
        .collect()
}

/// Copia a gravação para `NOME.bak.json` (substitui a anterior).
pub fn copia_de_seguranca(arq: &Path) -> Option<PathBuf> {
    if !arq.is_file() {
        return None;
    }
    let destino = arq.with_file_name(format!("{}.bak.json", arq.file_stem()?.to_string_lossy()));
    fs::copy(arq, &destino).ok()?;
    Some(destino)
}

fn existe(rotina_json: &Path, nome: &str) -> bool {
    rotina::listar_scripts(rotina_json).iter().any(|(n, _)| n == nome)
}

/// Prepara um script novo: valida o nome e devolve o caminho onde a gravação vai ficar.
pub fn criar(rotina_json: &Path, nome: &str) -> Result<(String, PathBuf), String> {
    let n = rotina::nome_valido(nome);
    if n.is_empty() {
        return Err("Nome inválido.".into());
    }
    if existe(rotina_json, &n) {
        return Err(format!("Já existe um script “{n}”."));
    }
    let destino = rotina::caminho_do_script(rotina_json, &n);
    fs::create_dir_all(destino.parent().unwrap_or(Path::new("."))).map_err(|e| e.to_string())?;
    Ok((n, destino))
}

/// Copia para `NOME_copia` (ou `NOME_copia2`, `NOME_copia3`…). Devolve o nome novo.
pub fn duplicar(rotina_json: &Path, nome: &str) -> Result<Option<String>, String> {
    let origem = rotina::caminho_do_script(rotina_json, nome);
    if !origem.is_file() {
        return Ok(None);
    }
    let base = format!("{nome}_copia");
    let (mut novo, mut k) = (base.clone(), 2);
    while existe(rotina_json, &novo) {
        novo = format!("{base}{k}");
        k += 1;
    }
    let destino = rotina::caminho_do_script(rotina_json, &novo);
    fs::create_dir_all(destino.parent().unwrap_or(Path::new("."))).map_err(|e| e.to_string())?;
    fs::copy(origem, destino).map_err(|e| e.to_string())?;
    Ok(Some(novo))
}

/// Renomeia e atualiza a rotina para continuar apontando para o script. Devolve o nome final.
pub fn renomear(rotina_json: &Path, nome: &str, novo: &str) -> Result<String, String> {
    if nome == "principal" {
        return Err("O script “principal” é o arquivo gravacao.json do jogo; duplique-o para ter outro nome.".into());
    }
    let novo = rotina::nome_valido(novo);
    if novo.is_empty() || novo == nome {
        return Ok(nome.to_string());
    }
    if existe(rotina_json, &novo) {
        return Err(format!("Já existe um script “{novo}”."));
    }
    let (origem, destino) = (rotina::caminho_do_script(rotina_json, nome), rotina::caminho_do_script(rotina_json, &novo));
    if origem.is_file() {
        fs::create_dir_all(destino.parent().unwrap_or(Path::new("."))).map_err(|e| e.to_string())?;
        fs::rename(&origem, &destino).map_err(|e| e.to_string())?;
    }
    rotina::renomear_em(rotina_json, nome, &novo);
    Ok(novo)
}

/// Apaga o script, guardando antes uma cópia `.bak.json`.
pub fn apagar(rotina_json: &Path, nome: &str) -> Result<(), String> {
    let p = rotina::caminho_do_script(rotina_json, nome);
    if !p.is_file() {
        return Ok(());
    }
    copia_de_seguranca(&p);
    fs::remove_file(&p).map_err(|e| format!("Não consegui apagar: {e}"))
}

/// Traz gravações de outros lugares. Devolve (nomes trazidos, arquivos recusados por não terem eventos).
pub fn importar(rotina_json: &Path, arquivos: &[PathBuf]) -> (Vec<String>, Vec<String>) {
    let (mut trazidos, mut recusados) = (vec![], vec![]);
    for arq in arquivos {
        let nome_arq = arq.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        if eventos_da_gravacao(arq) == 0 {
            recusados.push(nome_arq);
            continue;
        }
        let stem = arq.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
        let mut base = rotina::nome_valido(&stem);
        if base.is_empty() {
            base = "script".into();
        }
        let (mut nome, mut k) = (base.clone(), 2);
        while existe(rotina_json, &nome) {
            nome = format!("{base}_{k}");
            k += 1;
        }
        let destino = rotina::caminho_do_script(rotina_json, &nome);
        let ok = fs::create_dir_all(destino.parent().unwrap_or(Path::new("."))).is_ok() && fs::copy(arq, &destino).is_ok();
        if ok {
            trazidos.push(nome);
        } else {
            recusados.push(nome_arq);
        }
    }
    (trazidos, recusados)
}
