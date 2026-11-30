//! Troca do próprio executável (Windows deixa renomear um .exe em uso, só não apagar nem sobrescrever)
//! e volta atrás se a versão nova não abrir. Só mexe em arquivos: dá para testar em qualquer sistema.

use std::fs;
use std::path::{Path, PathBuf};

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

/// `exe` → `guarda` (no lugar de uma guarda antiga) e `origem` → `exe`. Se a segunda etapa falhar, desfaz a primeira.
pub fn trocar(exe: &Path, origem: &Path, guarda: &Path) -> Result<(), String> {
    if !origem.exists() {
        return Err(format!("arquivo da nova versão não encontrado: {}", origem.display()));
    }
    let _ = fs::remove_file(guarda); // pode não existir; se estiver em uso, o rename abaixo avisa
    fs::rename(exe, guarda).map_err(|e| format!("não consegui guardar a versão atual: {e}"))?;
    if let Err(e) = fs::rename(origem, exe) {
        let _ = fs::rename(guarda, exe);
        return Err(format!("não consegui colocar a nova versão: {e}"));
    }
    Ok(())
}

/// Volta atrás depois de uma troca que não deu certo: o que está em `exe` (a versão que não abriu)
/// é descartado e `guarda` volta ao lugar.
pub fn desfazer(exe: &Path, guarda: &Path) -> Result<(), String> {
    let lixo = arquivo_descartado(exe);
    let _ = fs::remove_file(&lixo);
    fs::rename(exe, &lixo).map_err(|e| format!("não consegui tirar a versão nova do lugar: {e}"))?;
    if let Err(e) = fs::rename(guarda, exe) {
        let _ = fs::rename(&lixo, exe);
        return Err(format!("não consegui restaurar a versão anterior: {e}"));
    }
    let _ = fs::remove_file(&lixo);
    Ok(())
}
