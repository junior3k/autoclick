//! Central reactive GPUI `AppModel`, event handling, log buffer, and `RenderImage` cache.

use crate::dialogs::read_novidades;
use crate::theme::{TemaId, apply_theme};
use crate::tray::TrayController;
use autoclick_application::playback_service::{PlaybackStartArgs, start_playback};
use autoclick_application::ports::{AppEvent, HotkeyConflict};
use autoclick_application::recording_service::{RecordStartArgs, start_recording};
use autoclick_application::settings_service::{get_config, save_config_batch};
use autoclick_application::state::{AppContext, RawBgraFrame};
use autoclick_domain::games::GameProfile;
use autoclick_platform_win::install;
use gpui_kit::{AnyWindowHandle, App, Entity, Global, RenderImage};
use image::{Frame, ImageBuffer, Rgba};
use serde_json::{Map, Value};
use smallvec::smallvec;
use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TabId {
    Gravar,
    Rotinas,
    Automatico,
    Botoes,
    Jogos,
    Historico,
    Config,
    Ajuda,
}

impl TabId {
    pub const TOP_TABS: [(Self, &'static str, &'static str); 6] = [
        (Self::Gravar, "Gravar", "icons/gravar.svg"),
        (Self::Rotinas, "Rotinas", "icons/rotinas.svg"),
        (Self::Automatico, "Automático", "icons/automatico.svg"),
        (Self::Botoes, "Botões", "icons/botoes.svg"),
        (Self::Jogos, "Jogos", "icons/jogos.svg"),
        (Self::Historico, "Histórico", "icons/historico.svg"),
    ];

    pub const BOTTOM_TABS: [(Self, &'static str, &'static str); 2] = [
        (Self::Config, "Configurações", "icons/config.svg"),
        (Self::Ajuda, "Ajuda", "icons/ajuda.svg"),
    ];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CoordPos {
    Topo,
    Rodape,
    Oculto,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoopMode {
    Uma,
    N,
    Loop,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LayoutMode {
    Simples,
    Completo,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfigLayout {
    Abas,
    Lista,
}

#[derive(Debug, Clone)]
pub struct LogEntry {
    pub hora: String,
    pub texto: String,
}

#[derive(Debug, Clone, Default)]
pub struct RunStatus {
    pub running: bool,
    pub paused: bool,
    pub mode: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct LiveStatus {
    pub segundos: f64,
    pub partida: i64,
    pub acoes: i64,
    pub ultimo: Option<String>,
    pub etapa: Option<String>,
    pub escala: Option<f64>,
    pub avisos: usize,
}

#[derive(Debug, Clone)]
pub struct UpdateInfo {
    pub can_revert: bool,
}

pub struct ConfirmDialogState {
    pub title: String,
    pub body: String,
    pub confirm_label: String,
    pub danger: bool,
    pub on_result: Box<dyn FnOnce(bool, &mut App) + Send>,
}

pub struct PromptDialogState {
    pub title: String,
    pub body: String,
    pub initial_value: String,
    pub placeholder: String,
    pub ok_label: String,
    pub on_result: Box<dyn FnOnce(Option<String>, &mut App) + Send>,
}

pub struct GlobalAppModel(pub Entity<AppModel>);
impl Global for GlobalAppModel {}

#[must_use]
pub fn format_countdown(seconds: f64) -> String {
    let t = seconds.max(0.0).ceil() as u64;
    let hh = t / 3600;
    let mm = (t % 3600) / 60;
    let ss = t % 60;
    if hh > 0 {
        format!("{hh:02}:{mm:02}:{ss:02}")
    } else if mm > 0 {
        format!("{mm:02}:{ss:02}")
    } else {
        format!("{ss:02}")
    }
}

#[must_use]
pub fn parse_wait_seconds(line: &str) -> Option<f64> {
    let trimmed = line.trim();
    let lower = trimmed.to_ascii_lowercase();
    let rest = lower.strip_prefix("esperando")?.trim_start();
    let num_str = rest.strip_suffix('s')?.trim();
    num_str
        .parse::<f64>()
        .ok()
        .filter(|v| v.is_finite() && *v > 0.0)
}

#[must_use]
pub fn raw_bgra_to_render_image(frame: &RawBgraFrame) -> Option<Arc<RenderImage>> {
    if frame.w == 0 || frame.h == 0 {
        return None;
    }
    let buf = ImageBuffer::<Rgba<u8>, _>::from_raw(frame.w, frame.h, frame.bgra.clone())?;
    let f = Frame::new(buf);
    Some(Arc::new(RenderImage::new(smallvec![f])))
}

#[must_use]
pub fn png_bytes_to_render_image(bytes: &[u8]) -> Option<Arc<RenderImage>> {
    let dyn_img = image::load_from_memory(bytes).ok()?;
    let rgba = dyn_img.to_rgba8();
    let (w, h) = rgba.dimensions();
    if w == 0 || h == 0 {
        return None;
    }
    let mut raw = rgba.into_raw();
    // GPUI RenderImage expects BGRA pixel order.
    for px in raw.as_chunks_mut::<4>().0 {
        px.swap(0, 2);
    }
    let buf = ImageBuffer::<Rgba<u8>, _>::from_raw(w, h, raw)?;
    let f = Frame::new(buf);
    Some(Arc::new(RenderImage::new(smallvec![f])))
}

pub struct AppModel {
    pub ctx: Arc<AppContext>,
    pub tray: Arc<TrayController>,
    pub window_visible: Arc<AtomicBool>,
    pub mouse_wake: Arc<(Mutex<bool>, Condvar)>,
    pub active_window: Option<AnyWindowHandle>,
    pub explicit_quit: bool,

    pub active_tab: TabId,
    pub config: Map<String, Value>,
    pub games: Vec<GameProfile>,
    pub run_status: RunStatus,
    pub live_status: LiveStatus,
    pub hotkey_conflicts: Vec<HotkeyConflict>,
    pub update_info: UpdateInfo,

    pub log_entries: VecDeque<LogEntry>,
    pub wait_until: Option<Instant>,
    pub console_open: bool,
    pub mouse_coord: Option<(i64, i64)>,

    pub selected_script: Option<String>,
    pub loop_mode: LoopMode,
    pub repeat_count: i64,

    pub auto_layout: LayoutMode,
    pub jogos_layout: LayoutMode,
    pub config_layout: ConfigLayout,

    pub last_finished_seq: u64,
    pub editor_step_signal: u64,
    pub game_changed_seq: u64,

    pub preview_image: Option<(u64, Arc<RenderImage>)>,
    pub button_thumbs: HashMap<(String, String), Option<Arc<RenderImage>>>,

    pub confirm: Option<ConfirmDialogState>,
    pub prompt: Option<PromptDialogState>,
    pub novidades: Option<Vec<String>>,
}

impl AppModel {
    #[must_use]
    pub fn new(
        ctx: Arc<AppContext>,
        tray: Arc<TrayController>,
        window_visible: Arc<AtomicBool>,
        mouse_wake: Arc<(Mutex<bool>, Condvar)>,
    ) -> Self {
        let config = get_config(&ctx);
        let games = autoclick_application::game_service::list_all_games(&ctx);
        let conflicts = ctx.hotkey_conflicts.lock().map_or_default(|g| g.clone());
        let can_revert = install::arquivo_antigo(&ctx.exe_path).exists();
        let novidades = read_novidades(&ctx);
        let update_info = UpdateInfo { can_revert };

        Self {
            ctx,
            tray,
            window_visible,
            mouse_wake,
            active_window: None,
            explicit_quit: false,
            active_tab: TabId::Gravar,
            config,
            games,
            run_status: RunStatus::default(),
            live_status: LiveStatus::default(),
            hotkey_conflicts: conflicts,
            update_info,
            log_entries: VecDeque::with_capacity(500),
            wait_until: None,
            console_open: false,
            mouse_coord: None,
            selected_script: None,
            loop_mode: LoopMode::Uma,
            repeat_count: 3,
            auto_layout: LayoutMode::Simples,
            jogos_layout: LayoutMode::Simples,
            config_layout: ConfigLayout::Abas,
            last_finished_seq: 0,
            editor_step_signal: 0,
            game_changed_seq: 0,
            preview_image: None,
            button_thumbs: HashMap::new(),
            confirm: None,
            prompt: None,
            novidades,
        }
    }

    #[must_use]
    pub fn active_game_slug(&self) -> String {
        self.config
            .get("jogo")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map_or_else(|| "geral".to_string(), str::to_string)
    }

    #[must_use]
    pub fn tema(&self) -> TemaId {
        TemaId::from_config(self.config.get("tema").and_then(Value::as_str))
    }

    #[must_use]
    pub fn coord_pos(&self) -> CoordPos {
        match self.config.get("coordenadas").and_then(Value::as_str) {
            Some("topo") => CoordPos::Topo,
            Some("oculto") => CoordPos::Oculto,
            _ => CoordPos::Rodape,
        }
    }

    #[must_use]
    pub fn stop_key_label(&self) -> String {
        self.config
            .get("atalho_parar")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .unwrap_or("F9")
            .to_string()
    }

    #[must_use]
    pub fn pause_key_label(&self) -> String {
        self.config
            .get("atalho_pausar")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .unwrap_or("F8")
            .to_string()
    }

    #[must_use]
    pub fn cfg_bool(&self, key: &str, default: bool) -> bool {
        self.config
            .get(key)
            .and_then(Value::as_bool)
            .unwrap_or(default)
    }

    #[must_use]
    pub fn cfg_f64(&self, key: &str, default: f64) -> f64 {
        self.config
            .get(key)
            .and_then(Value::as_f64)
            .unwrap_or(default)
    }

    #[must_use]
    pub fn cfg_i64(&self, key: &str, default: i64) -> i64 {
        self.config
            .get(key)
            .and_then(Value::as_i64)
            .unwrap_or(default)
    }

    #[must_use]
    pub fn cfg_str(&self, key: &str, default: &str) -> String {
        self.config
            .get(key)
            .and_then(Value::as_str)
            .map_or_else(|| default.to_string(), str::to_string)
    }

    pub fn set_tab(&mut self, tab: TabId) {
        self.active_tab = tab;
        self.update_live_preview_gate();
    }

    pub fn set_window_visible(&mut self, visible: bool) {
        self.window_visible.store(visible, Ordering::SeqCst);
        self.update_live_preview_gate();
        if let Ok(mut g) = self.mouse_wake.0.lock() {
            *g = visible;
            self.mouse_wake.1.notify_all();
        }
    }

    pub fn update_live_preview_gate(&self) {
        let wanted = self.window_visible.load(Ordering::Relaxed)
            && self.active_tab == TabId::Automatico
            && self.auto_layout == LayoutMode::Completo
            && self.run_status.running;
        self.ctx
            .live_preview_wanted
            .store(wanted, Ordering::Relaxed);
    }

    pub fn add_log(&mut self, line: &str) {
        let clean = line.trim();
        if clean.is_empty() {
            return;
        }
        if let Some(secs) = parse_wait_seconds(clean) {
            self.wait_until = Some(Instant::now() + Duration::from_secs_f64(secs));
        }
        let hora = chrono::Local::now().format("%H:%M:%S").to_string();
        push_log_capped(
            &mut self.log_entries,
            LogEntry {
                hora,
                texto: clean.to_string(),
            },
        );
    }

    pub fn clear_logs(&mut self) {
        self.log_entries.clear();
        self.wait_until = None;
    }

    #[must_use]
    pub fn formatted_logs(&self) -> String {
        if self.log_entries.is_empty() {
            return "Pronto.".into();
        }
        self.log_entries
            .iter()
            .map(|l| format!("[{}] {}", l.hora, l.texto))
            .collect::<Vec<_>>()
            .join("\n")
    }

    #[must_use]
    pub fn wait_remaining_sec(&self) -> Option<f64> {
        let target = self.wait_until?;
        let now = Instant::now();
        if now >= target {
            None
        } else {
            Some((target - now).as_secs_f64())
        }
    }

    pub fn refresh_core(&mut self, cx: &mut App) {
        self.config = get_config(&self.ctx);
        self.games = autoclick_application::game_service::list_all_games(&self.ctx);
        self.run_status = RunStatus {
            running: self.ctx.run.running.load(Ordering::SeqCst),
            paused: self.ctx.run.paused.load(Ordering::SeqCst),
            mode: self.ctx.run.active_mode.lock().ok().and_then(|g| g.clone()),
        };
        self.hotkey_conflicts = self
            .ctx
            .hotkey_conflicts
            .lock()
            .map_or_default(|g| g.clone());
        self.update_info.can_revert = install::arquivo_antigo(&self.ctx.exe_path).exists();
        apply_theme(cx, self.tema());
        self.tray.sync_config();
    }

    pub fn save_config_patch(
        &mut self,
        patch: Vec<(String, Value)>,
        cx: &mut App,
    ) -> Result<(), String> {
        let has_hotkey = patch.iter().any(|(k, _)| k.starts_with("atalho_"));
        let has_tema = patch.iter().any(|(k, _)| k == "tema");
        let res = save_config_batch(&self.ctx, patch.clone())?;
        for (k, v) in patch {
            self.config.insert(k, v);
        }
        if has_tema {
            apply_theme(cx, self.tema());
        }
        if !res.conflicts.is_empty() {
            let count = res.conflicts.len();
            self.hotkey_conflicts = res.conflicts;
            self.add_log(&format!("{count} atalho(s) em conflito."));
        } else if has_hotkey {
            self.hotkey_conflicts = self
                .ctx
                .hotkey_conflicts
                .lock()
                .map_or_default(|g| g.clone());
        }
        self.tray.sync_config();
        if let Ok(mut g) = self.mouse_wake.0.lock() {
            *g = self.window_visible.load(Ordering::Relaxed);
            self.mouse_wake.1.notify_all();
        }
        Ok(())
    }

    pub fn switch_game(&mut self, slug: &str, cx: &mut App) -> Result<(), String> {
        autoclick_application::game_service::switch_game(&self.ctx, slug)?;
        self.config = get_config(&self.ctx);
        apply_theme(cx, self.tema());
        self.game_changed_seq += 1;
        Ok(())
    }

    pub fn handle_app_event(&mut self, ev: AppEvent, cx: &mut App) {
        match ev {
            AppEvent::Mouse { x, y } => {
                self.mouse_coord = Some((x, y));
            }
            AppEvent::Log { line, .. } | AppEvent::LiveEvent { line } => {
                self.add_log(&line);
            }
            AppEvent::Status {
                modo,
                rodando,
                pausado,
                segundos,
                partida,
                acoes,
                ultimo,
                etapa,
                escala,
                avisos,
            } => {
                self.run_status = RunStatus {
                    running: rodando,
                    paused: pausado,
                    mode: Some(modo),
                };
                self.live_status = LiveStatus {
                    segundos,
                    partida,
                    acoes,
                    ultimo,
                    etapa,
                    escala,
                    avisos,
                };
                if !rodando {
                    self.wait_until = None;
                }
                self.update_live_preview_gate();
            }
            AppEvent::Finished { .. } => {
                self.run_status = RunStatus::default();
                self.wait_until = None;
                self.last_finished_seq += 1;
                self.update_live_preview_gate();
            }
            AppEvent::GameChanged { .. } => {
                self.config = get_config(&self.ctx);
                self.games = autoclick_application::game_service::list_all_games(&self.ctx);
                apply_theme(cx, self.tema());
                self.game_changed_seq += 1;
            }
            AppEvent::HotkeyConflicts { conflicts } => {
                self.hotkey_conflicts = conflicts;
            }
            AppEvent::HotkeyTriggered { action } => {
                self.handle_hotkey_action(&action);
            }
            AppEvent::PreviewUpdated { .. } => {
                self.refresh_preview_image();
            }
        }
    }

    pub fn refresh_preview_image(&mut self) {
        let frame_opt = self
            .ctx
            .last_preview_bgra
            .lock()
            .ok()
            .and_then(|g| g.clone());
        if let Some(frame) = frame_opt {
            if self
                .preview_image
                .as_ref()
                .is_some_and(|(seq, _)| *seq == frame.seq)
            {
                return;
            }
            if let Some(img) = raw_bgra_to_render_image(&frame) {
                self.preview_image = Some((frame.seq, img));
            }
        }
    }

    pub fn button_thumb(&mut self, slug: &str, name: &str) -> Option<Arc<RenderImage>> {
        let key = (slug.to_string(), name.to_string());
        if let Some(cached) = self.button_thumbs.get(&key) {
            return cached.clone();
        }
        let img = [
            self.ctx
                .game_dir(slug)
                .join("botoes")
                .join(format!("{name}.png")),
            self.ctx
                .game_dir("geral")
                .join("botoes")
                .join(format!("{name}.png")),
        ]
        .into_iter()
        .find(|p| p.is_file())
        .and_then(|p| std::fs::read(p).ok())
        .and_then(|bytes| png_bytes_to_render_image(&bytes));
        self.button_thumbs.insert(key, img.clone());
        img
    }

    pub fn clear_thumb_cache(&mut self) {
        self.button_thumbs.clear();
    }

    pub fn handle_hotkey_action(&mut self, action: &str) {
        match action {
            "gravar" => {
                if self.run_status.running && self.run_status.mode.as_deref() == Some("gravar") {
                    self.ctx.run.request_stop();
                } else if !self.run_status.running
                    && let Some(script) = self.selected_script.clone()
                {
                    let janela = self.cfg_str("janela", "");
                    if let Err(e) = start_recording(
                        &self.ctx,
                        RecordStartArgs {
                            script: Some(script),
                            duracao: None,
                            atraso: Some(self.cfg_f64("atraso", 3.0)),
                            janela: (!janela.is_empty()).then_some(janela),
                            teclado: Some(self.cfg_bool("teclado", true)),
                            roda: Some(self.cfg_bool("gravar_roda", true)),
                        },
                    ) {
                        self.add_log(&e);
                    }
                }
            }
            "reproduzir" => {
                if self.run_status.running && self.run_status.mode.as_deref() == Some("reproduzir")
                {
                    self.ctx.run.request_stop();
                } else if !self.run_status.running
                    && let Some(script) = self.selected_script.clone()
                {
                    let loop_count = match self.loop_mode {
                        LoopMode::Uma => 1,
                        LoopMode::N => self.repeat_count.max(1),
                        LoopMode::Loop => 0,
                    };
                    let janela = self.cfg_str("janela", "");
                    if let Err(e) = start_playback(
                        &self.ctx,
                        PlaybackStartArgs {
                            script: Some(script),
                            velocidade: Some(self.cfg_f64("velocidade", 1.0)),
                            atraso: Some(self.cfg_f64("atraso", 3.0)),
                            loop_count: Some(loop_count),
                            pausa_loop: Some(self.cfg_f64("pausa_loop", 1.0)),
                            janela: (!janela.is_empty()).then_some(janela),
                            checar_janela: Some(self.cfg_bool("checar_janela", true)),
                            teclas: Some(self.cfg_bool("teclado", true)),
                            auto_detect: Some(self.cfg_bool("detectar_jogo", true)),
                        },
                    ) {
                        self.add_log(&e);
                    }
                }
            }
            "passo" => {
                self.editor_step_signal += 1;
            }
            _ => {}
        }
    }

    pub fn ask_confirm(
        &mut self,
        title: impl Into<String>,
        body: impl Into<String>,
        confirm_label: impl Into<String>,
        danger: bool,
        on_result: impl FnOnce(bool, &mut App) + Send + 'static,
    ) {
        self.confirm = Some(ConfirmDialogState {
            title: title.into(),
            body: body.into(),
            confirm_label: confirm_label.into(),
            danger,
            on_result: Box::new(on_result),
        });
    }

    pub fn ask_prompt(
        &mut self,
        title: impl Into<String>,
        body: impl Into<String>,
        initial_value: impl Into<String>,
        placeholder: impl Into<String>,
        ok_label: impl Into<String>,
        on_result: impl FnOnce(Option<String>, &mut App) + Send + 'static,
    ) {
        self.prompt = Some(PromptDialogState {
            title: title.into(),
            body: body.into(),
            initial_value: initial_value.into(),
            placeholder: placeholder.into(),
            ok_label: ok_label.into(),
            on_result: Box::new(on_result),
        });
    }
}

pub(crate) fn push_log_capped(entries: &mut VecDeque<LogEntry>, entry: LogEntry) {
    if entries.len() >= 500 {
        entries.pop_front();
    }
    entries.push_back(entry);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn log_buffer_caps_at_500_entries() {
        let mut entries = VecDeque::new();
        for i in 0..550 {
            push_log_capped(
                &mut entries,
                LogEntry {
                    hora: "12:00:00".into(),
                    texto: format!("msg {i}"),
                },
            );
        }
        assert_eq!(entries.len(), 500);
        assert_eq!(entries.front().map(|e| e.texto.as_str()), Some("msg 50"));
        assert_eq!(entries.back().map(|e| e.texto.as_str()), Some("msg 549"));
    }

    #[test]
    fn parse_wait_seconds_handles_valid_and_invalid() {
        assert_eq!(parse_wait_seconds("Esperando 12.5 s"), Some(12.5));
        assert_eq!(parse_wait_seconds("esperando 30s"), Some(30.0));
        assert_eq!(parse_wait_seconds("Sem espera aqui"), None);
        assert_eq!(parse_wait_seconds("Esperando 0 s"), None);
    }

    #[test]
    fn format_countdown_formats_seconds_and_minutes() {
        assert_eq!(format_countdown(0.0), "00");
        assert_eq!(format_countdown(45.2), "46");
        assert_eq!(format_countdown(125.0), "02:05");
        assert_eq!(format_countdown(3661.0), "01:01:01");
    }
}
