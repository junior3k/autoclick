use serde_json::Value;
use std::path::Path;

fn pick(env_name: &str, parsed: &Value, json_key: &str) -> String {
    println!("cargo:rerun-if-env-changed={env_name}");
    if let Ok(v) = std::env::var(env_name)
        && !v.trim().is_empty()
    {
        return v.trim().to_string();
    }
    parsed
        .get(json_key)
        .and_then(Value::as_str)
        .map_or_default(|s| s.trim().to_string())
}

fn main() {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let pub_path = manifest_dir.join("publicacao.json");
    println!("cargo:rerun-if-changed={}", pub_path.display());

    let parsed: Value = std::fs::read_to_string(&pub_path)
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or(Value::Null);

    let key = pick("AC_CHAVE_PUBLICA", &parsed, "chave_publica");
    let server = pick("AC_SERVIDOR_URL", &parsed, "servidor_url");

    println!("cargo:rerun-if-env-changed=AC_GITHUB_REPO");
    let repo = std::env::var("AC_GITHUB_REPO").unwrap_or_default();
    let repo = repo.trim();
    let repo_ok = repo.split('/').count() == 2
        && repo
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_./".contains(c));
    println!(
        "cargo:rustc-env=AC_GITHUB_REPO={}",
        if repo_ok { repo } else { "" }
    );
    println!(
        "cargo:rustc-env=AC_CHAVE_PUBLICA={}",
        if key.len() == 64 { key } else { String::new() }
    );
    println!(
        "cargo:rustc-env=AC_SERVIDOR_URL={}",
        server.trim_end_matches('/')
    );

    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let icon_path = manifest_dir.join("icons").join("icon.ico");
        println!("cargo:rerun-if-changed={}", icon_path.display());
        let mut res = winresource::WindowsResource::new();
        res.set_icon(icon_path.to_string_lossy().as_ref());
        if let Err(e) = res.compile() {
            println!("cargo:warning=winresource failed: {e}");
        }
    }
}
