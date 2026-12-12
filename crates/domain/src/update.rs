//! Signed update manifest evaluation, version comparison, and URL allowlists.

use crate::crypto::{sha256_hex, verify_ed25519};
use serde_json::Value;

pub const SIGNATURE_PREFIX: &str = "autoclick-v1";
pub const ARTIFACT_KIND: &str = "rust-exe";
const LOCAL_HOSTS: [&str; 4] = ["127.0.0.1", "localhost", "::1", "[::1]"];
const PACKAGE_HOSTS: [&str; 3] = [
    "github.com",
    "objects.githubusercontent.com",
    "release-assets.githubusercontent.com",
];

#[must_use]
pub fn version_tuple(v: &str) -> Vec<u64> {
    v.trim()
        .trim_start_matches(['v', 'V'])
        .split('.')
        .map(|p| {
            p.chars()
                .filter(char::is_ascii_digit)
                .collect::<String>()
                .parse()
                .unwrap_or(0)
        })
        .collect()
}

#[must_use]
pub fn is_newer_version(remote: &str, local: &str) -> bool {
    let (mut a, mut b) = (version_tuple(remote), version_tuple(local));
    let n = a.len().max(b.len());
    a.resize(n, 0);
    b.resize(n, 0);
    a > b
}

#[must_use]
pub fn package_signing_message(version: &str, artifact: &str, sha256: &str, size: u64) -> Vec<u8> {
    format!("{SIGNATURE_PREFIX}|{version}|{artifact}|{sha256}|{size}").into_bytes()
}

fn scheme_and_host(url: &str) -> Option<(String, String)> {
    let u = url.trim();
    let (scheme, rest) = u.split_once("://")?;
    let authority = rest.split(['/', '?', '#']).next()?;
    let authority = authority.rsplit('@').next()?;
    let host = if let Some(end) = authority
        .strip_prefix('[')
        .and_then(|r| r.find(']').map(|i| &authority[..i + 2]))
    {
        end.to_string()
    } else {
        authority.split(':').next()?.to_string()
    };
    if host.is_empty() {
        return None;
    }
    Some((scheme.to_lowercase(), host.to_lowercase()))
}

#[must_use]
pub fn is_allowed_url(url: &str) -> bool {
    match scheme_and_host(url) {
        Some((s, _)) if s == "https" => true,
        Some((s, h)) => s == "http" && LOCAL_HOSTS.contains(&h.as_str()),
        None => false,
    }
}

#[must_use]
pub fn is_allowed_package_url(url: &str, server: &str) -> bool {
    if !is_allowed_url(url) {
        return false;
    }
    let Some((scheme, host)) = scheme_and_host(url) else {
        return false;
    };
    PACKAGE_HOSTS.contains(&host.as_str())
        || scheme_and_host(server).is_some_and(|(_, h)| h == host)
        || (scheme == "http" && LOCAL_HOSTS.contains(&host.as_str()))
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UpdateOffer {
    pub has_update: bool,
    pub mandatory: bool,
    pub version: String,
    pub current_version: String,
    pub channel: String,
    pub minimum: String,
    pub notes: String,
    pub sha256: String,
    pub size: u64,
    pub signature: String,
    pub url: String,
    pub message: String,
    pub failures: Vec<String>,
}

fn json_str(v: &Value, k: &str) -> Option<String> {
    match v.get(k)? {
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

pub fn pick_offer(responses: Vec<Result<UpdateOffer, String>>) -> Result<UpdateOffer, Vec<String>> {
    let mut no_news: Option<UpdateOffer> = None;
    let mut failures = Vec::new();
    for r in responses {
        match r {
            Ok(o) if o.has_update => return Ok(o),
            Ok(o) => {
                no_news.get_or_insert(o);
            }
            Err(e) => failures.push(e),
        }
    }
    match no_news {
        Some(mut o) => {
            o.failures = failures;
            Ok(o)
        }
        None => Err(failures),
    }
}

pub fn evaluate_manifest(
    manifest: &str,
    current_version: &str,
    public_key_hex: &str,
    server: &str,
) -> Result<UpdateOffer, String> {
    let d: Value =
        serde_json::from_str(manifest).map_err(|_| "resposta inválida do servidor".to_string())?;
    if !d.is_object() {
        return Err("resposta inválida do servidor".into());
    }
    let mut o = UpdateOffer {
        current_version: current_version.into(),
        message: json_str(&d, "mensagem").unwrap_or_default(),
        ..UpdateOffer::default()
    };
    let Some(a) = d
        .get("atualizacoes")
        .and_then(|x| x.get(ARTIFACT_KIND))
        .filter(|x| x.is_object())
    else {
        return Ok(o);
    };
    let (Some(version), Some(art), Some(sha), Some(signature), Some(url)) = (
        json_str(a, "versao"),
        json_str(a, "artefato"),
        json_str(a, "sha256"),
        json_str(a, "assinatura"),
        json_str(a, "url"),
    ) else {
        return Err("manifesto incompleto".into());
    };
    let Some(size) = a.get("tamanho").and_then(|t| {
        t.as_u64()
            .or_else(|| t.as_str().and_then(|s| s.trim().parse().ok()))
    }) else {
        return Err("manifesto incompleto".into());
    };
    if !is_newer_version(&version, current_version) {
        return Ok(o);
    }
    if public_key_hex.trim().is_empty() {
        return Err("este programa não tem a chave de confiança do administrador; baixe o programa completo mais recente".into());
    }
    let msg = package_signing_message(&version, &art, &sha, size);
    if !verify_ed25519(public_key_hex, &msg, &signature).unwrap_or(false) {
        return Err("ASSINATURA INVÁLIDA: a atualização não foi feita pelo administrador. Nada foi instalado.".into());
    }
    if art != ARTIFACT_KIND {
        return Err("o servidor ofereceu um tipo de pacote inesperado".into());
    }
    if !is_allowed_package_url(&url, server) {
        return Err("o manifesto aponta para um endereço de download não permitido".into());
    }
    let minimum = json_str(a, "minima").unwrap_or_else(|| "0".into());
    o.mandatory = is_newer_version(&minimum, current_version);
    o.has_update = true;
    o.channel = json_str(a, "canal").unwrap_or_else(|| "estavel".into());
    o.notes = json_str(a, "notas").unwrap_or_default();
    o.version = version;
    o.minimum = minimum;
    o.sha256 = sha.to_lowercase();
    o.size = size;
    o.signature = signature;
    o.url = url;
    Ok(o)
}

pub fn verify_downloaded_package(data: &[u8], offer: &UpdateOffer) -> Result<(), String> {
    if data.len() as u64 != offer.size {
        return Err("O download ficou incompleto. Tente de novo.".into());
    }
    if sha256_hex(data) != offer.sha256 {
        return Err("O arquivo baixado está corrompido ou foi alterado (SHA-256 diferente). Nada foi instalado; tente baixar de novo.".into());
    }
    Ok(())
}

#[must_use]
pub fn parse_url_parts(url: &str) -> Option<(bool, String, u16, String)> {
    let u = url.trim();
    let (scheme, rest) = u.split_once("://")?;
    let https = match scheme.to_lowercase().as_str() {
        "https" => true,
        "http" => false,
        _ => return None,
    };
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let (authority, mut path) = (&rest[..end], rest[end..].to_string());
    if let Some(i) = path.find('#') {
        path.truncate(i);
    }
    if !path.starts_with('/') {
        path.insert(0, '/');
    }
    let authority = authority.rsplit('@').next()?;
    let (host, port) = match authority.rsplit_once(':') {
        Some((h, p)) if !h.ends_with(']') || h.starts_with('[') => match p.parse::<u16>() {
            Ok(n) => (h, n),
            Err(_) => return None,
        },
        _ => (authority, if https { 443 } else { 80 }),
    };
    let host = host.trim_matches(['[', ']']);
    (!host.is_empty()).then(|| (https, host.to_string(), port, path))
}
