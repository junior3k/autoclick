//! Settings, CPU profile, capture mode, hotkey registration, and diagnostics service.

use crate::ports::{AppEvent, HotkeyConflict, SystemDiagnostics, WindowInfo};
use crate::state::AppContext;
use autoclick_domain::config::{HOTKEY_DEFS, get_hotkey};
use autoclick_domain::hotkey::parse_combo;
use autoclick_domain::vision_types::CpuProfile;
use autoclick_storage::config_store::update_many;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use specta::Type;

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
pub struct SaveConfigResult {
    pub changed: bool,
    pub conflicts: Vec<HotkeyConflict>,
}

#[must_use]
pub fn get_config(ctx: &AppContext) -> Map<String, Value> {
    ctx.load_config()
}

pub fn save_config_batch(
    ctx: &AppContext,
    updates: Vec<(String, Value)>,
) -> Result<SaveConfigResult, String> {
    let mut cpu_changed: Option<CpuProfile> = None;
    let mut coord_changed: Option<bool> = None;
    let mut hotkey_changed = false;
    let mut osd_changed = false;
    for (k, v) in &updates {
        if k == "perfil_cpu"
            && let Some(s) = v.as_str()
        {
            cpu_changed = Some(CpuProfile::parse(s));
        }
        if k == "coordenadas"
            && let Some(s) = v.as_str()
        {
            coord_changed = Some(s != "oculto");
        }
        if k.starts_with("atalho_") {
            hotkey_changed = true;
        }
        if k.starts_with("osd_") {
            osd_changed = true;
        }
    }

    let changed = update_many(&ctx.config_path(), updates).map_err(|e| e.to_string())?;
    ctx.invalidate_config_cache();
    if osd_changed {
        ctx.sync_osd_flags();
        if ctx
            .osd_coords_enabled
            .load(std::sync::atomic::Ordering::Relaxed)
        {
            let pos = ctx.ports.input.cursor_pos();
            ctx.events.emit(AppEvent::Mouse { x: pos.0, y: pos.1 });
        }
    }
    if let Some(enabled) = coord_changed {
        ctx.mouse_coord_enabled
            .store(enabled, std::sync::atomic::Ordering::SeqCst);
        if enabled {
            let pos = ctx.ports.input.cursor_pos();
            ctx.events.emit(AppEvent::Mouse { x: pos.0, y: pos.1 });
        }
    }
    if let Some(profile) = cpu_changed {
        ctx.vision_pool.set_profile(profile);
    }
    let conflicts = if hotkey_changed {
        apply_hotkeys(ctx)
    } else {
        Vec::new()
    };
    Ok(SaveConfigResult { changed, conflicts })
}

pub fn suspend_hotkeys(ctx: &AppContext) {
    ctx.ports.hotkeys.unregister_all();
}

pub fn apply_hotkeys(ctx: &AppContext) -> Vec<HotkeyConflict> {
    let cfg = ctx.load_config();
    let mut bindings = Vec::new();
    for (action, _, _, _) in HOTKEY_DEFS {
        let txt = get_hotkey(&cfg, action);
        if let Some(combo) = parse_combo(txt) {
            bindings.push((action.to_string(), combo));
        }
    }
    let conflicts = ctx.ports.hotkeys.register_hotkeys(bindings);
    if let Ok(mut g) = ctx.hotkey_conflicts.lock() {
        (*g).clone_from(&conflicts);
    }
    for c in &conflicts {
        ctx.emit_log(
            "config",
            format!(
                "Aviso: atalho '{}' ({}) já está em uso por outro aplicativo ({}).",
                c.hotkey, c.action, c.reason
            ),
        );
    }
    ctx.events.emit(AppEvent::HotkeyConflicts {
        conflicts: conflicts.clone(),
    });
    conflicts
}

#[must_use]
pub fn get_diagnostics(ctx: &AppContext) -> SystemDiagnostics {
    ctx.ports.sysinfo.diagnostics()
}

#[must_use]
pub fn list_windows(ctx: &AppContext) -> Vec<WindowInfo> {
    ctx.ports.window.list_windows()
}

pub fn test_sound(ctx: &AppContext, event: &str) {
    ctx.play_cue(event, true);
}
