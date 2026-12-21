//! Self-updating executable swap and rollback (portable file operations with AV/OneDrive retry).

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

const TENTATIVAS: u32 = 10;
const ESPERA: Duration = Duration::from_millis(500);
const ESPERA_CONFIRMACAO: u32 = 150; // × 200 ms = 30 s

fn com_sufixo(exe: &Path, sufixo: &str) -> PathBuf {
    let mut nome = exe
        .file_name()
        .map_or_default(std::ffi::OsStr::to_os_string);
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

/// Spawns `exe --confirmar <confirmacao>` and waits up to 30 s for the new process to create the
/// confirmation file. Kills the child and returns `false` if it exits early or times out.
#[must_use]
pub fn abrir_e_esperar(exe: &Path, confirmacao: &Path) -> bool {
    let _ = fs::remove_file(confirmacao);
    let Ok(mut filho) = Command::new(exe)
        .arg("--confirmar")
        .arg(confirmacao)
        .current_dir(exe.parent().unwrap_or_else(|| Path::new(".")))
        .spawn()
    else {
        return false;
    };
    for _ in 0..ESPERA_CONFIRMACAO {
        if confirmacao.exists() {
            let _ = fs::remove_file(confirmacao);
            return true;
        }
        if matches!(filho.try_wait(), Ok(Some(_))) {
            return false;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    let _ = filho.kill();
    false
}

/// Swaps `exe` with `origem` (saving current binary to `guarda`), spawns `exe --confirmar`, and
/// automatically rolls back if the new binary does not confirm startup within 30 seconds.
pub fn trocar_com_confirmacao(
    exe: &Path,
    origem: &Path,
    guarda: &Path,
    confirmacao: &Path,
    versao: &str,
    novidades: &Path,
) -> Result<(), String> {
    trocar(exe, origem, guarda)?;
    if abrir_e_esperar(exe, confirmacao) {
        return Ok(());
    }
    let _ = fs::remove_file(novidades);
    match desfazer(exe, guarda) {
        Ok(()) => Err(format!(
            "A versão {versao} não abriu; mantive a versão anterior."
        )),
        Err(x) => Err(format!(
            "A versão {versao} não abriu e não consegui voltar sozinho ({x}). Os arquivos da versão anterior estão ao lado do programa, com final .antigo."
        )),
    }
}

/// Writes `.novo` + `config/novidades.json`, swaps executable, and waits up to 30 s for startup
/// confirmation (auto-rolling back and deleting `novidades.json` on failure).
pub fn instalar_com_confirmacao(
    exe: &Path,
    dados: &[u8],
    config_dir: &Path,
    versao: &str,
    notas: &str,
) -> Result<(), String> {
    let novo = arquivo_novo(exe);
    let guarda = arquivo_antigo(exe);
    gravar_com_retry(&novo, dados)?;
    let _ = fs::create_dir_all(config_dir);
    let novidades = config_dir.join("novidades.json");
    let _ = fs::write(
        &novidades,
        serde_json::to_string(&serde_json::json!({
            "versao": versao,
            "notas": notas,
        }))
        .unwrap_or_default(),
    );
    let confirmacao = config_dir.join("atualizacao_ok");
    let res = trocar_com_confirmacao(exe, &novo, &guarda, &confirmacao, versao, &novidades);
    if res.is_err() {
        let _ = fs::remove_file(&novidades);
    }
    res
}

/// Reverts to `.antigo`, deleting `config/novidades.json`, and waits up to 30 s for confirmation.
pub fn reverter_com_confirmacao(exe: &Path, config_dir: &Path) -> Result<(), String> {
    let antigo = arquivo_antigo(exe);
    if !antigo.exists() {
        return Err("Não há versão anterior guardada.".into());
    }
    let guarda = arquivo_novo(exe);
    let _ = fs::create_dir_all(config_dir);
    let novidades = config_dir.join("novidades.json");
    let _ = fs::remove_file(&novidades);
    let confirmacao = config_dir.join("atualizacao_ok");
    trocar_com_confirmacao(exe, &antigo, &guarda, &confirmacao, "anterior", &novidades)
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
