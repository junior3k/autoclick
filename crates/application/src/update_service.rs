//! Signed self-update check (site + GitHub Releases/Atom fallback), download verification,
//! concurrency locking, diagnostic log (`config/atualizacao.log`), and installer trigger.

use crate::state::AppContext;
use autoclick_domain::update::{
    UpdateOffer, evaluate_manifest, is_allowed_package_url, is_allowed_url, is_newer_version,
    pick_offer, verify_downloaded_package,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use specta::Type;
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

/// Maximum accepted package size (200 MB cap).
pub const MAX_PACKAGE_BYTES: u64 = 200 * 1024 * 1024;

static LAST_OFFER: Mutex<Option<UpdateCheckDto>> = Mutex::new(None);
static UPDATE_BUSY: AtomicBool = AtomicBool::new(false);
static NET_LOG: Mutex<Vec<String>> = Mutex::new(Vec::new());
static GITHUB_REPO: Mutex<String> = Mutex::new(String::new());

/// RAII concurrency guard ensuring only one update install or revert runs at a time.
pub struct UpdateLockGuard;

impl Drop for UpdateLockGuard {
    fn drop(&mut self) {
        UPDATE_BUSY.store(false, Ordering::SeqCst);
    }
}

pub fn try_acquire_update_lock() -> Option<UpdateLockGuard> {
    (!UPDATE_BUSY.swap(true, Ordering::SeqCst)).then_some(UpdateLockGuard)
}

pub fn set_github_repo(repo: &str) {
    if let Ok(mut g) = GITHUB_REPO.lock() {
        *g = repo.trim().to_string();
    }
}

#[must_use]
pub fn configured_github_repo() -> String {
    if let Ok(g) = GITHUB_REPO.lock()
        && !g.is_empty()
    {
        return g.clone();
    }
    option_env!("AC_GITHUB_REPO")
        .unwrap_or("")
        .trim()
        .to_string()
}

pub fn record_network_log(entry: &str) {
    if let Ok(mut log) = NET_LOG.lock() {
        let stamp = chrono::Local::now().format("%H:%M:%S");
        log.push(format!("[{stamp}] {entry}"));
        if log.len() > 80 {
            let excess = log.len() - 80;
            log.drain(0..excess);
        }
    }
}

#[must_use]
pub fn network_log_entries() -> Vec<String> {
    NET_LOG.lock().map_or_default(|g| g.clone())
}

fn config_dir(ctx: &AppContext) -> PathBuf {
    ctx.config_path()
        .parent()
        .map_or_else(|| ctx.base_dir.join("config"), std::path::Path::to_path_buf)
}

pub fn write_update_log(ctx: &AppContext) {
    let dir = config_dir(ctx);
    let _ = std::fs::create_dir_all(&dir);
    let entries = network_log_entries().join("\n");
    let text = format!(
        "Autoclick {} · {}\n{}\n",
        ctx.app_version,
        chrono::Local::now().format("%Y-%m-%d %H:%M:%S"),
        entries
    );
    let _ = std::fs::write(dir.join("atualizacao.log"), text);
}

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
pub struct UpdateCheckDto {
    pub has_update: bool,
    pub mandatory: bool,
    pub version: String,
    pub current_version: String,
    pub notes: String,
    pub message: String,
    pub url: String,
    pub sha256: String,
    pub size: u64,
    pub signature: String,
    pub failures: Vec<String>,
}

impl From<UpdateOffer> for UpdateCheckDto {
    fn from(o: UpdateOffer) -> Self {
        Self {
            has_update: o.has_update,
            mandatory: o.mandatory,
            version: o.version,
            current_version: o.current_version,
            notes: o.notes,
            message: o.message,
            url: o.url,
            sha256: o.sha256,
            size: o.size,
            signature: o.signature,
            failures: o.failures,
        }
    }
}

#[must_use]
pub fn cached_update_offer(current_version: &str) -> Option<UpdateCheckDto> {
    LAST_OFFER
        .lock()
        .ok()
        .and_then(|g| g.clone())
        .filter(|o| o.has_update && o.current_version == current_version)
}

#[must_use]
pub fn is_update_configured(ctx: &AppContext, github_repo: &str) -> bool {
    !ctx.update_public_key.trim().is_empty()
        && (!ctx.update_server_url.trim().is_empty() || !github_repo.trim().is_empty())
}

fn fetch_text(ctx: &AppContext, url: &str, max_bytes: usize) -> Result<String, String> {
    if !is_allowed_url(url) {
        return Err("endereço de atualização inválido".into());
    }
    let resp = ctx.ports.http.get(url)?;
    if resp.status < 200 || resp.status >= 300 {
        return Err(format!("HTTP {}", resp.status));
    }
    if resp.body.len() > max_bytes {
        return Err("resposta grande demais".into());
    }
    String::from_utf8(resp.body).map_err(|_| "resposta inválida".into())
}

fn check_from_site(ctx: &AppContext) -> Result<UpdateOffer, String> {
    let server = ctx.update_server_url.trim().trim_end_matches('/');
    let manifest_url = format!("{server}/manifesto.json");
    let text = fetch_text(ctx, &manifest_url, 1_000_000)?;
    evaluate_manifest(&text, &ctx.app_version, &ctx.update_public_key, server)
}

fn check_from_github_api(ctx: &AppContext, repo: &str) -> Result<UpdateOffer, String> {
    let url = format!("https://api.github.com/repos/{repo}/releases?per_page=30");
    let text = fetch_text(ctx, &url, 4_000_000)?;
    let list: Value =
        serde_json::from_str(&text).map_err(|_| "lista de Releases inválida".to_string())?;
    let mut best: Option<(String, String)> = None;
    for r in list.as_array().ok_or("lista de Releases inválida")? {
        if r.get("draft").and_then(Value::as_bool).unwrap_or(false) {
            continue;
        }
        let Some(tag) = r.get("tag_name").and_then(Value::as_str) else {
            continue;
        };
        let asset_url = r
            .get("assets")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .find(|a| a.get("name").and_then(Value::as_str) == Some("manifesto-rust.json"))
            .and_then(|a| a.get("browser_download_url"))
            .and_then(Value::as_str);
        let Some(asset_url) = asset_url else {
            continue;
        };
        let newer = best.as_ref().is_none_or(|(t, _)| {
            is_newer_version(tag.trim_start_matches('v'), t.trim_start_matches('v'))
        });
        if newer {
            best = Some((tag.to_string(), asset_url.to_string()));
        }
    }
    let (_, manifest_url) = best.ok_or("nenhuma Release com atualização do programa")?;
    if !is_allowed_package_url(&manifest_url, &ctx.update_server_url) {
        return Err("endereço da Release não permitido".into());
    }
    let manifest = fetch_text(ctx, &manifest_url, 1_000_000)?;
    evaluate_manifest(
        &manifest,
        &ctx.app_version,
        &ctx.update_public_key,
        "https://github.com",
    )
}

fn check_from_github_atom(ctx: &AppContext, repo: &str) -> Result<UpdateOffer, String> {
    let feed = fetch_text(
        ctx,
        &format!("https://github.com/{repo}/releases.atom"),
        2_000_000,
    )?;
    let mut tags: Vec<String> = Vec::new();
    for part in feed.split("/releases/tag/").skip(1) {
        let tag: String = part
            .chars()
            .take_while(|c| !matches!(c, '"' | '\'' | '<' | '&' | ' '))
            .collect();
        if !tag.is_empty() && !tags.contains(&tag) {
            tags.push(tag);
        }
    }
    if tags.is_empty() {
        return Err("a lista de Releases veio vazia".into());
    }
    tags.sort_by(|a, b| {
        let (x, y) = (a.trim_start_matches('v'), b.trim_start_matches('v'));
        if is_newer_version(x, y) {
            std::cmp::Ordering::Less
        } else if is_newer_version(y, x) {
            std::cmp::Ordering::Greater
        } else {
            std::cmp::Ordering::Equal
        }
    });
    let mut last_err = String::from("nenhuma Release com atualização do programa");
    for tag in tags.iter().take(5) {
        let url = format!("https://github.com/{repo}/releases/download/{tag}/manifesto-rust.json");
        match fetch_text(ctx, &url, 1_000_000).and_then(|t| {
            evaluate_manifest(
                &t,
                &ctx.app_version,
                &ctx.update_public_key,
                "https://github.com",
            )
        }) {
            Ok(o) => return Ok(o),
            Err(x) => last_err = format!("{tag}: {x}"),
        }
    }
    Err(last_err)
}

fn check_from_github(ctx: &AppContext, repo: &str) -> Result<UpdateOffer, String> {
    match check_from_github_api(ctx, repo) {
        Ok(o) => Ok(o),
        Err(api_err) => {
            record_network_log(&format!(
                "API do GitHub falhou ({api_err}); tentando a lista pública de Releases"
            ));
            check_from_github_atom(ctx, repo)
                .map_err(|atom_err| format!("{api_err}; alternativa: {atom_err}"))
        }
    }
}

pub fn check_updates_with_repo(
    ctx: &AppContext,
    github_repo: &str,
) -> Result<UpdateCheckDto, String> {
    let repo = github_repo.trim();
    if !is_update_configured(ctx, repo) {
        return Err(
            "Este programa foi compilado sem o endereço do site (ou do GitHub) ou sem a chave do administrador; a atualização automática está desativada."
                .into(),
        );
    }

    let mut responses = Vec::new();
    if !ctx.update_server_url.trim().is_empty() {
        let r = check_from_site(ctx).map_err(|x| format!("site: {x}"));
        record_network_log(&format!(
            "fonte site: {}",
            match &r {
                Ok(o) => format!("ok (nova: {})", o.has_update),
                Err(x) => x.clone(),
            }
        ));
        responses.push(r);
    }
    if !repo.is_empty() {
        let r = check_from_github(ctx, repo).map_err(|x| format!("GitHub: {x}"));
        record_network_log(&format!(
            "fonte GitHub: {}",
            match &r {
                Ok(o) => format!("ok (nova: {})", o.has_update),
                Err(x) => x.clone(),
            }
        ));
        responses.push(r);
    }

    let chosen_res = pick_offer(responses).map_err(|falhas| {
        format!(
            "Não consegui consultar atualizações ({}).",
            falhas.join("; ")
        )
    });
    write_update_log(ctx);
    let chosen = chosen_res?;
    let dto: UpdateCheckDto = chosen.into();
    if let Ok(mut slot) = LAST_OFFER.lock() {
        *slot = Some(dto.clone());
    }
    Ok(dto)
}

pub fn check_updates(ctx: &AppContext) -> Result<UpdateCheckDto, String> {
    check_updates_with_repo(ctx, &configured_github_repo())
}

fn dto_to_offer(offer_dto: &UpdateCheckDto) -> UpdateOffer {
    UpdateOffer {
        has_update: offer_dto.has_update,
        mandatory: offer_dto.mandatory,
        version: offer_dto.version.clone(),
        current_version: offer_dto.current_version.clone(),
        channel: "estavel".into(),
        minimum: "0".into(),
        notes: offer_dto.notes.clone(),
        sha256: offer_dto.sha256.clone(),
        size: offer_dto.size,
        signature: offer_dto.signature.clone(),
        url: offer_dto.url.clone(),
        message: offer_dto.message.clone(),
        failures: offer_dto.failures.clone(),
    }
}

/// Downloads and verifies an update package against the 200 MB cap, expected size, and SHA-256.
pub fn download_and_verify_update(
    ctx: &AppContext,
    offer_dto: &UpdateCheckDto,
) -> Result<Vec<u8>, String> {
    if !offer_dto.has_update {
        return Err("Verifique se há atualização primeiro.".into());
    }
    if offer_dto.size > MAX_PACKAGE_BYTES {
        return Err("O arquivo da atualização é grande demais; ignorei.".into());
    }
    let offer = dto_to_offer(offer_dto);
    record_network_log(&format!(
        "baixando pacote {} ({})",
        offer.version, offer.url
    ));
    let resp = ctx.ports.http.get(&offer.url).inspect_err(|e| {
        record_network_log(&format!("download falhou: {e}"));
        write_update_log(ctx);
    })?;
    if resp.status < 200 || resp.status >= 300 {
        let err = format!("Falha ao baixar pacote: HTTP {}", resp.status);
        record_network_log(&err);
        write_update_log(ctx);
        return Err(err);
    }
    if resp.body.len() as u64 > MAX_PACKAGE_BYTES {
        let err = "O arquivo da atualização é grande demais; ignorei.".to_string();
        record_network_log(&err);
        write_update_log(ctx);
        return Err(err);
    }
    verify_downloaded_package(&resp.body, &offer).inspect_err(|e| {
        record_network_log(&format!("verificação falhou: {e}"));
        write_update_log(ctx);
    })?;
    Ok(resp.body)
}

pub fn install_update(ctx: &AppContext, offer_dto: &UpdateCheckDto) -> Result<(), String> {
    let Some(_guard) = try_acquire_update_lock() else {
        return Err("Já há uma atualização em andamento.".into());
    };
    if ctx.run.running.load(Ordering::SeqCst) {
        return Err("Pare a gravação ou a reprodução antes de atualizar.".into());
    }
    let offer = dto_to_offer(offer_dto);
    let body = download_and_verify_update(ctx, offer_dto)?;

    let cfg_dir = config_dir(ctx);
    let _ = std::fs::create_dir_all(&cfg_dir);
    let novidades_path = cfg_dir.join("novidades.json");
    let _ = std::fs::write(
        &novidades_path,
        serde_json::to_string(&json!({
            "versao": offer.version,
            "notas": offer.notes,
        }))
        .unwrap_or_default(),
    );

    ctx.emit_log(
        "atualizador",
        format!("⬆ Instalando a versão {}…", offer.version),
    );
    let res = ctx
        .ports
        .sysinfo
        .install_update(&ctx.exe_path, &body, &offer);
    if let Err(ref e) = res {
        let _ = std::fs::remove_file(&novidades_path);
        record_network_log(&format!("instalação falhou: {e}"));
        write_update_log(ctx);
    }
    res
}

/// Builds a detailed support diagnostic report (matching v0.42.3 `atualizacao_diagnostico`).
#[must_use]
pub fn build_update_diagnostics(ctx: &AppContext, github_repo: &str) -> String {
    let diag = ctx.ports.sysinfo.diagnostics();
    let exe_dir = ctx.exe_path.parent();
    let writable = exe_dir.is_some_and(|p| {
        let probe = p.join(".autoclick_teste_escrita");
        let ok = std::fs::write(&probe, b"x").is_ok();
        let _ = std::fs::remove_file(&probe);
        ok
    });
    let server_label = if ctx.update_server_url.trim().is_empty() {
        "(nenhum)"
    } else {
        ctx.update_server_url.trim()
    };
    let repo_label = if github_repo.trim().is_empty() {
        "(nenhum)"
    } else {
        github_repo.trim()
    };
    let key_label = if ctx.update_public_key.trim().is_empty() {
        "NÃO"
    } else {
        "sim"
    };
    let webview = diag
        .webview2_version
        .as_deref()
        .unwrap_or("não encontrei no registro");

    let mut lines = vec![
        format!("Autoclick {}", ctx.app_version),
        format!(
            "Windows: {} (Build {})",
            diag.windows_version, diag.build_number
        ),
        format!(
            "WGC: {}",
            if diag.wgc_supported {
                "Suportado"
            } else {
                "Indisponível (GDI)"
            }
        ),
        format!("WebView2: {webview}"),
        format!("Programa: {}", ctx.exe_path.display()),
        format!(
            "Pasta do programa permite gravar: {}",
            if writable {
                "sim"
            } else {
                "NÃO (a troca do arquivo vai falhar)"
            }
        ),
        format!("Site: {server_label} · GitHub: {repo_label} · chave: {key_label}"),
        String::new(),
        "Registro da rede (últimas consultas):".into(),
    ];
    let reg = network_log_entries();
    if reg.is_empty() {
        lines.push("(ainda sem consultas: clique em Procurar atualização e copie de novo)".into());
    } else {
        lines.extend(reg);
    }
    lines.join("\n")
}
