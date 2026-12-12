//! Signed self-update check, download verification, and installer trigger.

use crate::state::AppContext;
use autoclick_domain::update::{
    UpdateOffer, evaluate_manifest, is_allowed_url, pick_offer, verify_downloaded_package,
};
use serde::{Deserialize, Serialize};
use specta::Type;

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

pub fn check_updates(ctx: &AppContext) -> Result<UpdateCheckDto, String> {
    let server = ctx.update_server_url.trim_end_matches('/');
    let manifest_url = format!("{server}/manifesto.json");
    if !is_allowed_url(&manifest_url) {
        return Err("Endereço de atualização inválido.".into());
    }
    let resp = ctx.ports.http.get(&manifest_url)?;
    if resp.status < 200 || resp.status >= 300 {
        return Err(format!("Servidor retornou HTTP {}", resp.status));
    }
    let text = String::from_utf8_lossy(&resp.body);
    let offer = evaluate_manifest(
        &text,
        &ctx.app_version,
        &ctx.update_public_key,
        &ctx.update_server_url,
    );
    let chosen = pick_offer(vec![offer]).map_err(|errs| errs.join("; "))?;
    Ok(chosen.into())
}

pub fn install_update(ctx: &AppContext, offer_dto: &UpdateCheckDto) -> Result<(), String> {
    let offer = UpdateOffer {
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
    };
    ctx.emit_log(
        "atualizador",
        format!("⬆ Instalando a versão {}…", offer.version),
    );
    let resp = ctx.ports.http.get(&offer.url)?;
    if resp.status < 200 || resp.status >= 300 {
        return Err(format!("Falha ao baixar pacote: HTTP {}", resp.status));
    }
    verify_downloaded_package(&resp.body, &offer)?;
    ctx.ports
        .sysinfo
        .install_update(&ctx.exe_path, &resp.body, &offer)
}
