use std::path::Path;

/// Lê `NOME = "valor"` de um arquivo Python (o mesmo `legacy/autoclick/chave_publica.py` e `servidor_padrao.py`
/// que o programa em Python usa), para o atualizador em Rust usar a mesma chave e o mesmo site.
fn valor_do_python(arquivo: &Path, nome: &str) -> String {
    println!("cargo:rerun-if-changed={}", arquivo.display());
    let Ok(texto) = std::fs::read_to_string(arquivo) else { return String::new() };
    for linha in texto.lines() {
        if let Some(resto) = linha.trim().strip_prefix(nome) {
            if let Some(v) = resto.trim().strip_prefix('=') {
                return v.trim().trim_matches(|c| c == '"' || c == '\'').trim().to_string();
            }
        }
    }
    String::new()
}

/// Valor escolhido na compilação: a variável de ambiente vence; senão, o arquivo do Python.
fn escolher(ambiente: &str, arquivo: &Path, nome: &str) -> String {
    println!("cargo:rerun-if-env-changed={ambiente}");
    match std::env::var(ambiente) {
        Ok(v) if !v.trim().is_empty() => v.trim().to_string(),
        _ => valor_do_python(arquivo, nome),
    }
}

fn main() {
    let raiz = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..").join("legacy").join("autoclick");
    let chave = escolher("AC_CHAVE_PUBLICA", &raiz.join("chave_publica.py"), "CHAVE_PUBLICA_HEX");
    let servidor = escolher("AC_SERVIDOR_URL", &raiz.join("servidor_padrao.py"), "URL_PADRAO");
    // Repositório (USUARIO/REPO) para o plano B: ler a Release no GitHub quando o site não responde.
    println!("cargo:rerun-if-env-changed=AC_GITHUB_REPO");
    let repo = std::env::var("AC_GITHUB_REPO").unwrap_or_default();
    let repo = repo.trim();
    let repo_ok = repo.split('/').count() == 2 && repo.chars().all(|c| c.is_ascii_alphanumeric() || "-_./".contains(c));
    println!("cargo:rustc-env=AC_GITHUB_REPO={}", if repo_ok { repo } else { "" });
    // Chave pública não é segredo; sem ela (ou sem o endereço) o atualizador fica desativado e avisa.
    println!("cargo:rustc-env=AC_CHAVE_PUBLICA={}", if chave.len() == 64 { chave } else { String::new() });
    println!("cargo:rustc-env=AC_SERVIDOR_URL={}", servidor.trim_end_matches('/'));
    tauri_build::build()
}
