//! Self-updating executable swap and rollback (portable file operations with AV/OneDrive retry).

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

const TENTATIVAS: u32 = 10;
const ESPERA: Duration = Duration::from_millis(500);

fn com_sufixo(exe: &Path, sufixo: &str) -> PathBuf {
    let mut nome = exe
        .file_name()
        .map(std::ffi::OsStr::to_os_string)
        .unwrap_or_default();
    nome.push(sufixo);
    exe.with_file_name(nome)
}

#[must_use]
pub fn arquivo_novo(exe: &Path) -> PathBuf {
    com_sufixo(exe, ".novo")
}

#[must_use]
pub fn arquivo_antigo(exe: &Path) -> PathBuf {
    com_sufixo(exe, ".antigo")
}

fn arquivo_descartado(exe: &Path) -> PathBuf {
    com_sufixo(exe, ".descartado")
}

fn com_retry<T>(mut f: impl FnMut() -> io::Result<T>) -> io::Result<T> {
    let mut i = 1;
    loop {
        match f() {
            Ok(v) => return Ok(v),
            Err(e) if e.kind() == io::ErrorKind::NotFound || i >= TENTATIVAS => return Err(e),
            Err(_) => {
                i += 1;
                std::thread::sleep(ESPERA);
            }
        }
    }
}

#[must_use]
pub fn explicar(e: &io::Error) -> String {
    match e.raw_os_error() {
        Some(5) => format!(
            "sem permissão para mexer nesta pasta (erro 5): mova o programa para uma pasta sua, \
             como Documentos, ou veja se o \"Acesso controlado a pastas\" do Windows está bloqueando [{e}]"
        ),
        Some(32 | 33) => format!(
            "o arquivo está em uso por outro programa, provavelmente o antivírus examinando (erro {}) [{e}]",
            e.raw_os_error().unwrap_or(0)
        ),
        Some(112) => format!("não há espaço livre no disco [{e}]"),
        _ => e.to_string(),
    }
}

pub fn gravar_com_retry(arquivo: &Path, dados: &[u8]) -> Result<(), String> {
    com_retry(|| fs::write(arquivo, dados))
        .map_err(|e| format!("não consegui gravar o arquivo baixado: {}", explicar(&e)))
}

pub fn trocar(exe: &Path, origem: &Path, guarda: &Path) -> Result<(), String> {
    if !origem.exists() {
        return Err(format!(
            "arquivo da nova versão não encontrado: {}",
            origem.display()
        ));
    }
    let _ = com_retry(|| fs::remove_file(guarda));
    com_retry(|| fs::rename(exe, guarda))
        .map_err(|e| format!("não consegui guardar a versão atual: {}", explicar(&e)))?;
    if let Err(e) = com_retry(|| fs::rename(origem, exe)) {
        let _ = com_retry(|| fs::rename(guarda, exe));
        return Err(format!(
            "não consegui colocar a nova versão: {}",
            explicar(&e)
        ));
    }
    Ok(())
}

pub fn desfazer(exe: &Path, guarda: &Path) -> Result<(), String> {
    let lixo = arquivo_descartado(exe);
    let _ = fs::remove_file(&lixo);
    com_retry(|| fs::rename(exe, &lixo)).map_err(|e| {
        format!(
            "não consegui tirar a versão nova do lugar: {}",
            explicar(&e)
        )
    })?;
    if let Err(e) = com_retry(|| fs::rename(guarda, exe)) {
        let _ = fs::rename(&lixo, exe);
        return Err(format!(
            "não consegui restaurar a versão anterior: {}",
            explicar(&e)
        ));
    }
    let _ = fs::remove_file(&lixo);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    fn tmp_dir() -> PathBuf {
        static CTR: AtomicU64 = AtomicU64::new(1);
        let p = std::env::temp_dir().join(format!(
            "autoclick_install_test_{}_{}",
            std::process::id(),
            CTR.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&p).unwrap();
        p
    }

    #[test]
    fn trocar_e_desfazer() {
        let dir = tmp_dir();
        let exe = dir.join("app.exe");
        let novo = arquivo_novo(&exe);
        let antigo = arquivo_antigo(&exe);
        fs::write(&exe, b"v1").unwrap();
        gravar_com_retry(&novo, b"v2").unwrap();
        trocar(&exe, &novo, &antigo).unwrap();
        assert_eq!(fs::read(&exe).unwrap(), b"v2");
        assert_eq!(fs::read(&antigo).unwrap(), b"v1");
        desfazer(&exe, &antigo).unwrap();
        assert_eq!(fs::read(&exe).unwrap(), b"v1");
        let _ = fs::remove_dir_all(&dir);
    }
}
