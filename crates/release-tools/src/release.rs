//! Release packaging, changelog parsing, zipping, and Ed25519 signing.

use autoclick_domain::crypto::{sha256_hex, sign_ed25519};
use autoclick_domain::update::package_signing_message;
use serde_json::{Map, Value, json};
use std::io::{Cursor, Write};
use zip::CompressionMethod;
use zip::write::SimpleFileOptions;

#[must_use]
pub fn cargo_version(text: &str) -> Option<String> {
    text.lines().find_map(|l| {
        let r = l
            .strip_prefix("version")?
            .trim_start()
            .strip_prefix('=')?
            .trim();
        let v = r.strip_prefix('"')?.split('"').next()?;
        (!v.is_empty()).then(|| v.to_string())
    })
}

pub fn check_tag(tag: &str, code_version: &str) -> Result<String, String> {
    if tag == format!("v{code_version}") {
        Ok(code_version.to_string())
    } else {
        Err(format!(
            "a tag {tag} não é igual à versão do código (v{code_version} em Cargo.toml)"
        ))
    }
}

fn is_version_heading(line: &str, version: &str) -> bool {
    let Some(r) = line.strip_prefix("##") else {
        return false;
    };
    if !r.starts_with(char::is_whitespace) {
        return false;
    }
    let r = r.trim_start();
    let r = r.strip_prefix('[').unwrap_or(r);
    let r = r.strip_prefix(['v', 'V']).unwrap_or(r);
    match r.strip_prefix(version) {
        Some(rest) => !rest.starts_with(|c: char| c.is_ascii_digit() || c == '.'),
        None => false,
    }
}

#[must_use]
pub fn changelog_notes(changelog: &str, version: &str) -> String {
    let mut inside = false;
    let mut lines: Vec<&str> = vec![];
    for l in changelog.lines() {
        let heading = l.starts_with("##") && l[2..].starts_with(char::is_whitespace);
        if inside {
            if heading {
                break;
            }
            lines.push(l);
        } else if is_version_heading(l, version) {
            inside = true;
        }
    }
    lines.join("\n").trim().to_string()
}

pub fn sign_package(
    seed_hex: &str,
    version: &str,
    artifact: &str,
    data: &[u8],
) -> Result<Value, String> {
    let sha = sha256_hex(data);
    let size = data.len() as u64;
    let msg = package_signing_message(version, artifact, &sha, size);
    let (_, sig) = sign_ed25519(seed_hex, &msg).map_err(|_| {
        "a chave privada (AC_CHAVE_PRIVADA) não tem 64 caracteres hexadecimais".to_string()
    })?;
    Ok(json!({
        "versao": version,
        "artefato": artifact,
        "sha256": sha,
        "tamanho": size,
        "assinatura": sig,
    }))
}

#[must_use]
pub fn release_download_url(repo: &str, tag: &str, filename: &str) -> String {
    format!("https://github.com/{repo}/releases/download/{tag}/{filename}")
}

#[must_use]
pub fn build_manifest(info: &Value, url: &str, notes: &str) -> Value {
    let artifact = info["artefato"].as_str().unwrap_or("").to_string();
    let mut item: Map<String, Value> = info.as_object().cloned().unwrap_or_default();
    item.insert("url".into(), json!(url));
    item.insert("canal".into(), json!("estavel"));
    item.insert("notas".into(), json!(notes));
    item.insert("minima".into(), json!("0"));
    let mut updates = Map::new();
    updates.insert(artifact, Value::Object(item));
    json!({"mensagem": "", "atualizacoes": Value::Object(updates)})
}

pub fn zip_single_file(name: &str, data: &[u8]) -> Result<Vec<u8>, String> {
    let mut buf = Cursor::new(Vec::new());
    {
        let mut zip = zip::ZipWriter::new(&mut buf);
        let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        zip.start_file(name, opts)
            .map_err(|e| format!("erro ao criar zip: {e}"))?;
        zip.write_all(data)
            .map_err(|e| format!("erro ao escrever zip: {e}"))?;
        zip.finish()
            .map_err(|e| format!("erro ao finalizar zip: {e}"))?;
    }
    Ok(buf.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;
    use autoclick_domain::update::evaluate_manifest;

    #[test]
    fn parses_version_and_tag() {
        assert_eq!(
            cargo_version("name = \"x\"\nversion = \"0.43.0\"\n").as_deref(),
            Some("0.43.0")
        );
        assert!(check_tag("v0.43.0", "0.43.0").is_ok());
        assert!(check_tag("v0.42.0", "0.43.0").is_err());
    }

    #[test]
    fn extracts_changelog_notes() {
        let cl =
            "# Changelog\n\n## [0.43.0] - 2026-12-12\n- Clean Architecture\n\n## 0.42.3\n- Old\n";
        assert_eq!(changelog_notes(cl, "0.43.0"), "- Clean Architecture");
        assert_eq!(changelog_notes(cl, "0.42.3"), "- Old");
    }

    #[test]
    fn signed_package_is_accepted_by_verifier() {
        let sk = "9d61b19deffd5a60ba844af492ec2cc44449c5697b326919703bac031cae7f60";
        let pk = "d75a980182b10ab7d54bfed3c964073a0ee172f3daa62325af021a68f707511a";
        let info = sign_package(sk, "0.43.0", "rust-exe", b"exe-bytes").unwrap();
        let man = build_manifest(
            &info,
            "https://github.com/o/r/releases/download/v0.43.0/a.exe",
            "notas",
        );
        let offer =
            evaluate_manifest(&man.to_string(), "0.42.3", pk, "https://ac.cabro.me").unwrap();
        assert!(offer.has_update);
        assert_eq!(offer.version, "0.43.0");
    }

    #[test]
    fn creates_valid_zip() {
        let z = zip_single_file("Autoclick.exe", b"hello").unwrap();
        assert!(z.starts_with(b"PK\x03\x04"));
    }
}
