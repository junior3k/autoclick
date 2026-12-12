//! Session history query, aggregation, CSV export, and cleanup service.

use crate::state::AppContext;
use autoclick_domain::history::{HistoryAggregate, aggregate_history, export_history_csv};
use autoclick_storage::history_store::{clear_history, history_file_path, read_sessions};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use specta::Type;
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
pub struct HistoryOverview {
    pub agregado: HistoryAggregate,
    #[specta(skip)]
    pub sessoes: Vec<Map<String, Value>>,
}

#[must_use]
pub fn get_history(ctx: &AppContext, days: i64) -> HistoryOverview {
    let file = history_file_path(&ctx.base_dir);
    let mut sessions = read_sessions(&file);
    let agg = aggregate_history(&sessions, days.max(1), None);
    sessions.reverse();
    sessions.truncate(200);
    HistoryOverview {
        agregado: agg,
        sessoes: sessions,
    }
}

pub fn export_csv(ctx: &AppContext, dest: &Path) -> Result<usize, String> {
    let file = history_file_path(&ctx.base_dir);
    let sessions = read_sessions(&file);
    let csv = export_history_csv(&sessions);
    std::fs::write(dest, csv.as_bytes()).map_err(|e| format!("{}: {e}", dest.display()))?;
    Ok(sessions.len())
}

pub fn clear_all(ctx: &AppContext) -> Result<(), String> {
    let file = history_file_path(&ctx.base_dir);
    clear_history(&file).map_err(|e| e.to_string())
}
