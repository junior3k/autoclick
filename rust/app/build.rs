use std::path::Path;

/// Lê `"nome": "valor"` de um JSON simples de uma linha por campo (`publicacao.json`), sem depender de outras bibliotecas.
fn valor_do_json(texto: &str, nome: &str) -> String {
    let chave = format!("\"{nome}\"");
    for linha in texto.lines() {
        let l = linha.trim();
        if let Some(resto) = l.strip_prefix(&chave) {
            if let Some(v) = resto.trim().strip_prefix(':') {
                return v.trim().trim_end_matches(',').trim().trim_matches('"').trim().to_string();
            }
        }
    }
    String::new()
}

/// Valor escolhido na compilação: a variável de ambiente vence; senão, o `publicacao.json`.
fn escolher(ambiente: &str, json: &str, nome: &str) -> String {
    println!("cargo:rerun-if-env-changed={ambiente}");
    match std::env::var(ambiente) {
        Ok(v) if !v.trim().is_empty() => v.trim().to_string(),
        _ => valor_do_json(json, nome),
    }
}

fn main() {
    // `publicacao.json` (aqui ao lado) guarda a chave pública e o endereço do site de atualização.
    // Nenhum dos dois é segredo; a chave PRIVADA fica só no segredo AC_CHAVE_PRIVADA do GitHub.
    let arq = Path::new(env!("CARGO_MANIFEST_DIR")).join("publicacao.json");
    println!("cargo:rerun-if-changed={}", arq.display());
    let json = std::fs::read_to_string(&arq).unwrap_or_default();
    let chave = escolher("AC_CHAVE_PUBLICA", &json, "chave_publica");
    let servidor = escolher("AC_SERVIDOR_URL", &json, "servidor_url");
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
