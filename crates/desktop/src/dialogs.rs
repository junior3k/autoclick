//! Native file dialogs (`rfd`), Explorer launcher, webhook/Windows alert tester, and novidades reader.

use autoclick_application::state::AppContext;
use autoclick_domain::config::{get_bool, get_free_text};
use autoclick_domain::robustness::{build_webhook_request, redact_secret};
use serde_json::Value;
use std::path::{Path, PathBuf};

pub fn pick_sound_file_sync() -> Option<PathBuf> {
    rfd::FileDialog::new()
        .add_filter("Som (.wav)", &["wav"])
        .pick_file()
}

pub fn save_csv_dialog_sync(default_name: &str) -> Option<PathBuf> {
    rfd::FileDialog::new()
        .add_filter("Planilha (.csv)", &["csv"])
        .set_file_name(default_name)
        .save_file()
}

pub fn ensure_utf8_bom(path: &Path) {
    if let Ok(raw) = std::fs::read(path)
        && !raw.starts_with(&[0xEF, 0xBB, 0xBF])
    {
        let mut with_bom = Vec::with_capacity(3 + raw.len());
        with_bom.extend_from_slice(&[0xEF, 0xBB, 0xBF]);
        with_bom.extend_from_slice(&raw);
        let _ = std::fs::write(path, with_bom);
    }
}

pub fn open_buttons_folder(ctx: &AppContext) -> Result<(), String> {
    let slug = ctx.active_game_slug();
    let dir = ctx.game_dir(&slug).join("botoes");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    std::process::Command::new("explorer")
        .arg(&dir)
        .spawn()
        .map_err(|e| format!("Não consegui abrir a pasta: {e}"))?;
    Ok(())
}

#[must_use]
pub fn test_auto_alert(ctx: &AppContext) -> String {
    let cfg = ctx.load_config();
    let notificar = get_bool(&cfg, "notificar_windows", true);
    let webhook = get_free_text(&cfg, "webhook");
    if !notificar && webhook.is_empty() {
        return "Ligue o aviso do Windows ou informe um webhook para testar.".into();
    }
    let mut parts = Vec::new();
    if notificar {
        ctx.ports.notifier.notify(
            "Autoclick: teste",
            "Se você está vendo isto, o aviso do Windows funciona.",
        );
        parts.push("Windows: ok (enviado)".to_string());
    }
    if !webhook.is_empty() {
        match build_webhook_request(
            webhook,
            "Autoclick: teste",
            "Se você está vendo isto, o webhook funciona.",
        )
        .and_then(|req| ctx.ports.http.post_json(&req.url, &req.body))
        {
            Ok(resp) if (200..300).contains(&resp.status) => {
                parts.push(format!("Webhook: ok (HTTP {})", resp.status));
            }
            Ok(resp) => {
                parts.push(format!("Webhook: falhou (HTTP {})", resp.status));
            }
            Err(e) => {
                parts.push(format!(
                    "Webhook: falhou ({})",
                    redact_secret(&e, webhook)
                ));
            }
        }
    }
    parts.join(" · ")
}

#[must_use]
pub fn parse_novidades_lines(raw: &str, app_version: &str) -> Option<Vec<String>> {
    let v: Value = serde_json::from_str(raw).ok()?;
    if v.get("versao").and_then(Value::as_str) != Some(app_version) {
        return None;
    }
    let text = v.get("notas").and_then(Value::as_str).unwrap_or("");
    let lines: Vec<String> = text
        .lines()
        .map(|l| {
            let trimmed = l.trim();
            trimmed
                .strip_prefix('-')
                .or_else(|| trimmed.strip_prefix('*'))
                .or_else(|| trimmed.strip_prefix('•'))
                .map_or(trimmed, str::trim)
        })
        .filter(|l| !l.is_empty())
        .map(str::to_string)
        .collect();
    Some(lines)
}

#[must_use]
pub fn read_novidades(ctx: &AppContext) -> Option<Vec<String>> {
    let p = ctx.base_dir.join("config").join("novidades.json");
    let raw = std::fs::read_to_string(&p).ok()?;
    let _ = std::fs::remove_file(&p);
    parse_novidades_lines(&raw, &ctx.app_version)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_novidades_lines_matches_version_and_strips_bullets() {
        let raw = r#"{"versao":"0.43.9","notas":"- Item 1\n* Item 2\n• Item 3\n\n  Item 4  \n- --manter\n** dois"}"#;
        let lines = parse_novidades_lines(raw, "0.43.9").unwrap();
        assert_eq!(
            lines,
            vec!["Item 1", "Item 2", "Item 3", "Item 4", "--manter", "* dois"]
        );
        assert!(parse_novidades_lines(raw, "0.42.0").is_none());
        assert!(parse_novidades_lines("not json", "0.43.9").is_none());
    }
}
