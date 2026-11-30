//! Organização das pastas ao lado do executável: configuração em `config/` e o jogo "geral"
//! em `jogos/geral/` (igual a qualquer outro jogo). Versões antigas deixavam `autoclick_gui.json`,
//! `rotina.json` e `gravacoes/` soltos na raiz; `migrar` leva esses arquivos para os lugares novos.

use crate::jogos::{GERAL, RAIZ};
use std::fs;
use std::path::{Path, PathBuf};

pub const PASTA_CONFIG: &str = "config";
pub const ARQ_CONFIG: &str = "autoclick_gui.json";
pub const ARQ_ROTINA: &str = "rotina.json";

pub fn config_json(base: &Path) -> PathBuf {
    base.join(PASTA_CONFIG).join(ARQ_CONFIG)
}

/// Pasta do jogo "geral": `jogos/geral/`.
pub fn pasta_geral(base: &Path) -> PathBuf {
    base.join(RAIZ).join(GERAL)
}

pub fn rotina_geral(base: &Path) -> PathBuf {
    pasta_geral(base).join(ARQ_ROTINA)
}

/// Move `de` para `para` se `de` existe e `para` ainda não. Tenta renomear; se não der
/// (outro disco, arquivo em uso), copia e só então apaga o original.
fn mover(de: &Path, para: &Path) -> Option<String> {
    if !de.exists() || para.exists() {
        return None;
    }
    fs::create_dir_all(para.parent()?).ok()?;
    if fs::rename(de, para).is_ok() {
        return Some(para.display().to_string());
    }
    if de.is_dir() {
        copiar_pasta(de, para).ok()?;
        fs::remove_dir_all(de).ok()?;
    } else {
        fs::copy(de, para).ok()?;
        fs::remove_file(de).ok()?;
    }
    Some(para.display().to_string())
}

fn copiar_pasta(de: &Path, para: &Path) -> std::io::Result<()> {
    fs::create_dir_all(para)?;
    for e in fs::read_dir(de)?.flatten() {
        let destino = para.join(e.file_name());
        if e.path().is_dir() {
            copiar_pasta(&e.path(), &destino)?;
        } else {
            fs::copy(e.path(), destino)?;
        }
    }
    Ok(())
}

/// Leva os arquivos soltos da raiz para `config/` e `jogos/geral/`. Devolve o que foi movido.
/// Nunca sobrescreve: se o destino já existe, o arquivo antigo fica onde está.
pub fn migrar(base: &Path) -> Vec<String> {
    [
        (base.join(ARQ_CONFIG), config_json(base)),
        (base.join(ARQ_ROTINA), rotina_geral(base)),
        (base.join("gravacoes"), pasta_geral(base).join("gravacoes")),
    ]
    .iter()
    .filter_map(|(de, para)| mover(de, para))
    .collect()
}
