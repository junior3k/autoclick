//! Troca do próprio executável (Windows deixa renomear um .exe em uso, só não apagar nem sobrescrever)
//! e volta atrás se a versão nova não abrir. Só mexe em arquivos: dá para testar em qualquer sistema.
//!
//! Antivírus (e o OneDrive) costumam segurar um `.exe` recém-gravado por alguns segundos: por isso gravar e
//! renomear tentam de novo por até ~5 s antes de desistir, e o erro final diz o que provavelmente aconteceu.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

const TENTATIVAS: u32 = 10;
const ESPERA: Duration = Duration::from_millis(500);

fn com_sufixo(exe: &Path, sufixo: &str) -> PathBuf {
    let mut nome = exe.file_name().map(|n| n.to_os_string()).unwrap_or_default();
    nome.push(sufixo);
    exe.with_file_name(nome)
}

/// Onde o pacote novo é gravado antes da troca (`autoclick-app.exe.novo`).
pub fn arquivo_novo(exe: &Path) -> PathBuf {
    com_sufixo(exe, ".novo")
}

/// Cópia da versão anterior, guardada para "Voltar à versão anterior" (`autoclick-app.exe.antigo`).
pub fn arquivo_antigo(exe: &Path) -> PathBuf {
    com_sufixo(exe, ".antigo")
}

fn arquivo_descartado(exe: &Path) -> PathBuf {
    com_sufixo(exe, ".descartado")
}

/// Tenta `f` até `TENTATIVAS` vezes, esperando entre as tentativas. "Não existe" não melhora esperando.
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

/// Explica um erro de arquivo do Windows em palavras de quem usa o programa.
pub fn explicar(e: &io::Error) -> String {
    match e.raw_os_error() {
        Some(5) => format!("sem permissão para mexer nesta pasta (erro 5): mova o programa para uma pasta sua, como Documentos, ou veja se o \"Acesso controlado a pastas\" do Windows está bloqueando [{e}]"),
        Some(32) | Some(33) => format!("o arquivo está em uso por outro programa, provavelmente o antivírus examinando (erro {}) [{e}]", e.raw_os_error().unwrap_or(0)),
        Some(112) => format!("não há espaço livre no disco [{e}]"),
        _ => e.to_string(),
    }
}

/// Grava `dados` em `arquivo`, tentando de novo se o antivírus estiver segurando o arquivo.
pub fn gravar_com_retry(arquivo: &Path, dados: &[u8]) -> Result<(), String> {
    com_retry(|| fs::write(arquivo, dados)).map_err(|e| format!("não consegui gravar o arquivo baixado: {}", explicar(&e)))
}

/// `exe` → `guarda` (no lugar de uma guarda antiga) e `origem` → `exe`. Se a segunda etapa falhar, desfaz a primeira.
pub fn trocar(exe: &Path, origem: &Path, guarda: &Path) -> Result<(), String> {
    if !origem.exists() {
        return Err(format!("arquivo da nova versão não encontrado: {}", origem.display()));
    }
    let _ = com_retry(|| fs::remove_file(guarda)); // pode não existir; se estiver em uso, o rename abaixo avisa
    com_retry(|| fs::rename(exe, guarda)).map_err(|e| format!("não consegui guardar a versão atual: {}", explicar(&e)))?;
    if let Err(e) = com_retry(|| fs::rename(origem, exe)) {
        let _ = com_retry(|| fs::rename(guarda, exe));
        return Err(format!("não consegui colocar a nova versão: {}", explicar(&e)));
    }
    Ok(())
}

/// Volta atrás depois de uma troca que não deu certo: o que está em `exe` (a versão que não abriu)
/// é descartado e `guarda` volta ao lugar.
pub fn desfazer(exe: &Path, guarda: &Path) -> Result<(), String> {
    let lixo = arquivo_descartado(exe);
    let _ = fs::remove_file(&lixo);
    com_retry(|| fs::rename(exe, &lixo)).map_err(|e| format!("não consegui tirar a versão nova do lugar: {}", explicar(&e)))?;
    if let Err(e) = com_retry(|| fs::rename(guarda, exe)) {
        let _ = fs::rename(&lixo, exe);
        return Err(format!("não consegui restaurar a versão anterior: {}", explicar(&e)));
    }
    let _ = fs::remove_file(&lixo);
    Ok(())
}
