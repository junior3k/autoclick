//! Shared application context, run-state flags, and per-game paths.

use crate::ports::{AppEvent, EventSink, HotkeyConflict, PlatformPorts};
use autoclick_domain::config::{get_free_text, get_text};
use autoclick_domain::games::{GENERAL_SLUG, GameProfile};
use autoclick_domain::osd::OsdSettings;
use autoclick_domain::sound::SoundSettings;
use autoclick_domain::vision_types::{CaptureMode, CpuProfile};
use autoclick_storage::buttons_store::PerGameUndoStack;
use autoclick_storage::config_store::load_config;
use autoclick_storage::games_store::{game_files, games_root_dir, read_game};
use autoclick_storage::paths::{config_json_path, general_game_dir};
use autoclick_vision::cache::TemplateCache;
use autoclick_vision::pool::VisionPool;
use serde_json::{Map, Value};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant, SystemTime};

/// Raw BGRA frame buffer ready for zero-decode GPU upload (e.g., GPUI `RenderImage`).
#[derive(Debug, Clone)]
pub struct RawBgraFrame {
    pub w: u32,
    pub h: u32,
    pub bgra: Vec<u8>,
    pub seq: u64,
}

/// Returns the platform-appropriate custom-protocol URL for WebView preview assets.
#[must_use]
pub fn preview_url(path: &str) -> String {
    let clean = path.trim_start_matches('/');
    if cfg!(windows) {
        format!("http://preview.localhost/{clean}")
    } else {
        format!("preview://localhost/{clean}")
    }
}

pub struct RunControl {
    pub running: AtomicBool,
    pub stop_requested: AtomicBool,
    pub paused: AtomicBool,
    pub active_mode: Mutex<Option<String>>,
}

impl Default for RunControl {
    fn default() -> Self {
        Self {
            running: AtomicBool::new(false),
            stop_requested: AtomicBool::new(false),
            paused: AtomicBool::new(false),
            active_mode: Mutex::new(None),
        }
    }
}

impl RunControl {
    pub fn try_start(&self, mode: &str) -> Result<(), String> {
        if self
            .running
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_err()
        {
            let cur = self
                .active_mode
                .lock()
                .ok()
                .and_then(|g| g.clone())
                .unwrap_or_else(|| "outra tarefa".into());
            return Err(format!("Já existe uma execução ativa ({cur})."));
        }
        self.stop_requested.store(false, Ordering::SeqCst);
        self.paused.store(false, Ordering::SeqCst);
        if let Ok(mut g) = self.active_mode.lock() {
            *g = Some(mode.to_string());
        }
        Ok(())
    }

    pub fn finish(&self) {
        self.running.store(false, Ordering::SeqCst);
        self.stop_requested.store(false, Ordering::SeqCst);
        self.paused.store(false, Ordering::SeqCst);
        if let Ok(mut g) = self.active_mode.lock() {
            *g = None;
        }
    }

    pub fn request_stop(&self) {
        self.stop_requested.store(true, Ordering::SeqCst);
        self.paused.store(false, Ordering::SeqCst);
    }

    pub fn toggle_pause(&self) -> bool {
        if !self.running.load(Ordering::SeqCst) {
            return false;
        }
        let prev = self.paused.fetch_xor(true, Ordering::SeqCst);
        !prev
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScriptSelection {
    pub script: Option<String>,
    pub loop_mode: String,
    pub repeat_count: i64,
}

impl Default for ScriptSelection {
    fn default() -> Self {
        Self {
            script: None,
            loop_mode: "uma".into(),
            repeat_count: 3,
        }
    }
}

const CONFIG_CACHE_TTL: Duration = Duration::from_millis(250);

struct CachedConfig {
    cfg: Arc<Map<String, Value>>,
    meta: Option<(SystemTime, u64)>,
    checked_at: Instant,
    active_slug: String,
    capture_mode: CaptureMode,
}

type SoundCache = HashMap<(String, String, String), Arc<[u8]>>;

pub struct AppContext {
    pub base_dir: PathBuf,
    pub exe_path: PathBuf,
    pub app_version: String,
    pub update_public_key: String,
    pub update_server_url: String,
    pub ports: PlatformPorts,
    pub events: Arc<dyn EventSink>,
    pub vision_pool: Arc<VisionPool>,
    pub template_cache: Arc<TemplateCache>,
    pub undo_stack: Mutex<PerGameUndoStack>,
    pub run: Arc<RunControl>,
    pub selection: Mutex<ScriptSelection>,
    pub last_preview_png: Mutex<Option<Vec<u8>>>,
    pub last_preview_bgra: Mutex<Option<Arc<RawBgraFrame>>>,
    pub preview_seq: AtomicU64,
    pub live_preview_wanted: AtomicBool,
    pub hotkey_conflicts: Mutex<Vec<HotkeyConflict>>,
    pub mouse_coord_enabled: AtomicBool,
    pub osd_coords_enabled: AtomicBool,
    pub osd_visual_enabled: AtomicBool,
    config_cache: RwLock<Option<CachedConfig>>,
    sound_cache: Mutex<SoundCache>,
}

impl AppContext {
    #[must_use]
    pub fn new(
        base_dir: PathBuf,
        exe_path: PathBuf,
        app_version: String,
        update_public_key: String,
        update_server_url: String,
        ports: PlatformPorts,
        events: Arc<dyn EventSink>,
    ) -> Self {
        let cfg = load_config(&config_json_path(&base_dir));
        let cpu = CpuProfile::parse(get_text(&cfg, "perfil_cpu", "normal"));
        let mouse_on = get_text(&cfg, "coordenadas", "rodape") != "oculto";
        let osd_cfg = OsdSettings::from_config(&cfg);
        Self {
            base_dir,
            exe_path,
            app_version,
            update_public_key,
            update_server_url,
            ports,
            events,
            vision_pool: Arc::new(VisionPool::new(cpu)),
            template_cache: Arc::new(TemplateCache::new()),
            undo_stack: Mutex::new(PerGameUndoStack::new(25)),
            run: Arc::new(RunControl::default()),
            selection: Mutex::new(ScriptSelection::default()),
            last_preview_png: Mutex::new(None),
            last_preview_bgra: Mutex::new(None),
            preview_seq: AtomicU64::new(0),
            live_preview_wanted: AtomicBool::new(false),
            hotkey_conflicts: Mutex::new(Vec::new()),
            mouse_coord_enabled: AtomicBool::new(mouse_on),
            osd_coords_enabled: AtomicBool::new(osd_cfg.needs_mouse_coords()),
            osd_visual_enabled: AtomicBool::new(osd_cfg.wants_detection_overlay()),
            config_cache: RwLock::new(None),
            sound_cache: Mutex::new(HashMap::new()),
        }
    }

    pub fn sync_osd_flags(&self) {
        let cfg = self.load_config();
        let osd = OsdSettings::from_config(&cfg);
        self.osd_coords_enabled
            .store(osd.needs_mouse_coords(), Ordering::Relaxed);
        self.osd_visual_enabled
            .store(osd.wants_detection_overlay(), Ordering::Relaxed);
    }

    pub fn invalidate_config_cache(&self) {
        if let Ok(mut g) = self.config_cache.write() {
            *g = None;
        }
        if let Ok(mut g) = self.sound_cache.lock() {
            g.clear();
        }
    }

    fn resolve_active_slug(&self, cfg: &Map<String, Value>) -> String {
        let mut slug = get_free_text(cfg, "jogo").trim().to_string();
        if slug.is_empty()
            && let Ok(env_slug) = std::env::var("AUTOCLICK_JOGO")
        {
            slug = env_slug.trim().to_string();
        }
        if slug.is_empty() || slug == GENERAL_SLUG {
            return GENERAL_SLUG.to_string();
        }
        if self.game_dir(&slug).join("jogo.json").is_file() {
            slug
        } else {
            GENERAL_SLUG.to_string()
        }
    }

    fn load_cached_config(&self) -> (Arc<Map<String, Value>>, String, CaptureMode) {
        if let Ok(g) = self.config_cache.read()
            && let Some(ref c) = *g
            && c.checked_at.elapsed() < CONFIG_CACHE_TTL
        {
            return (Arc::clone(&c.cfg), c.active_slug.clone(), c.capture_mode);
        }
        let path = self.config_path();
        let meta = std::fs::metadata(&path)
            .ok()
            .map(|m| (m.modified().unwrap_or(SystemTime::UNIX_EPOCH), m.len()));
        if let Ok(mut g) = self.config_cache.write()
            && let Some(ref mut c) = *g
            && c.meta == meta
        {
            c.checked_at = Instant::now();
            return (Arc::clone(&c.cfg), c.active_slug.clone(), c.capture_mode);
        }
        let raw = load_config(&path);
        let active_slug = self.resolve_active_slug(&raw);
        let capture_mode = CaptureMode::parse(get_text(&raw, "captura_modo", "auto"));
        let cfg = Arc::new(raw);
        if let Ok(mut g) = self.config_cache.write() {
            *g = Some(CachedConfig {
                cfg: Arc::clone(&cfg),
                meta,
                checked_at: Instant::now(),
                active_slug: active_slug.clone(),
                capture_mode,
            });
        }
        (cfg, active_slug, capture_mode)
    }

    /// Converts a `BgrImage` directly into a `RawBgraFrame` (`[b, g, r, 255]`) without PNG encoding.
    pub fn store_preview_bgr(&self, img: &autoclick_vision::image_io::BgrImage) -> u64 {
        let mut bgra = Vec::with_capacity(img.w * img.h * 4);
        for px in img.bgr.as_chunks::<3>().0 {
            bgra.extend_from_slice(&[px[0], px[1], px[2], 255]);
        }
        let seq = self.preview_seq.fetch_add(1, Ordering::SeqCst) + 1;
        if let Ok(mut g) = self.last_preview_bgra.lock() {
            *g = Some(Arc::new(RawBgraFrame {
                w: img.w as u32,
                h: img.h as u32,
                bgra,
                seq,
            }));
        }
        seq
    }

    #[must_use]
    pub fn config_path(&self) -> PathBuf {
        config_json_path(&self.base_dir)
    }

    #[must_use]
    pub fn load_config(&self) -> Map<String, Value> {
        (*self.load_cached_config().0).clone()
    }

    #[must_use]
    pub fn load_config_shared(&self) -> Arc<Map<String, Value>> {
        self.load_cached_config().0
    }

    #[must_use]
    pub fn active_game_slug(&self) -> String {
        self.load_cached_config().1
    }

    pub fn set_selection(&self, script: Option<String>, loop_mode: &str, repeat_count: i64) {
        if let Ok(mut g) = self.selection.lock() {
            *g = ScriptSelection {
                script,
                loop_mode: loop_mode.to_string(),
                repeat_count: repeat_count.max(1),
            };
        }
    }

    #[must_use]
    pub fn get_selection(&self) -> ScriptSelection {
        self.selection.lock().map_or_default(|g| g.clone())
    }

    #[must_use]
    pub fn active_mode(&self) -> Option<String> {
        self.run.active_mode.lock().ok().and_then(|g| g.clone())
    }

    #[must_use]
    pub fn active_game(&self) -> GameProfile {
        let slug = self.active_game_slug();
        read_game(&slug, &games_root_dir(&self.base_dir))
            .unwrap_or_else(|| GameProfile::new(GENERAL_SLUG, "Geral"))
    }

    #[must_use]
    pub fn game_dir(&self, slug: &str) -> PathBuf {
        if slug.is_empty() || slug == GENERAL_SLUG {
            general_game_dir(&self.base_dir)
        } else {
            games_root_dir(&self.base_dir).join(slug)
        }
    }

    #[must_use]
    pub fn buttons_dirs(&self, slug: &str) -> Vec<PathBuf> {
        let gen_dir = general_game_dir(&self.base_dir).join("botoes");
        if slug.is_empty() || slug == GENERAL_SLUG {
            vec![gen_dir]
        } else {
            vec![self.game_dir(slug).join("botoes"), gen_dir]
        }
    }

    #[must_use]
    pub fn buttons_config_paths(&self, slug: &str) -> (PathBuf, Option<PathBuf>) {
        let gen_cfg = general_game_dir(&self.base_dir).join("botoes.json");
        if slug.is_empty() || slug == GENERAL_SLUG {
            (gen_cfg, None)
        } else {
            (self.game_dir(slug).join("botoes.json"), Some(gen_cfg))
        }
    }

    #[must_use]
    pub fn routine_path(&self, slug: &str) -> PathBuf {
        if slug.is_empty() || slug == GENERAL_SLUG {
            general_game_dir(&self.base_dir).join("rotina.json")
        } else {
            let files = game_files(slug, &games_root_dir(&self.base_dir));
            files
                .get("rotina")
                .cloned()
                .unwrap_or_else(|| self.game_dir(slug).join("rotina.json"))
        }
    }

    #[must_use]
    pub fn capture_mode(&self) -> CaptureMode {
        self.load_cached_config().2
    }

    #[must_use]
    pub fn cpu_profile(&self) -> CpuProfile {
        let cfg = self.load_config_shared();
        CpuProfile::parse(get_text(&cfg, "perfil_cpu", "normal"))
    }

    pub fn play_cue(&self, event: &str, force: bool) {
        let cfg = self.load_config_shared();
        let settings = SoundSettings::from_json(&cfg);
        if !force && !settings.group_enabled(event) {
            return;
        }
        let key = (
            event.to_string(),
            settings.kind.clone(),
            settings.custom_file.clone(),
        );
        if let Ok(g) = self.sound_cache.lock()
            && let Some(cached) = g.get(&key)
        {
            self.ports.sound.play_wav(cached);
            return;
        }
        let custom =
            if event != "tique" && settings.kind == "arquivo" && !settings.custom_file.is_empty() {
                std::fs::read(&settings.custom_file).ok()
            } else {
                None
            };
        if let Some(wav) = settings.wav_bytes(event, force, custom.as_deref()) {
            let arc: Arc<[u8]> = Arc::from(wav.into_boxed_slice());
            if let Ok(mut g) = self.sound_cache.lock() {
                if g.len() > 32 {
                    g.clear();
                }
                g.insert(key, Arc::clone(&arc));
            }
            self.ports.sound.play_wav(&arc);
        }
    }

    pub fn emit_log(&self, source: &str, line: impl Into<String>) {
        self.events.emit(AppEvent::Log {
            source: source.to_string(),
            line: line.into(),
        });
    }

    pub fn emit_run_state(&self, modo: &str, rodando: bool, pausado: bool) {
        self.events.emit(AppEvent::Status {
            modo: modo.to_string(),
            rodando,
            pausado,
            segundos: 0.0,
            partida: 0,
            acoes: 0,
            ultimo: None,
            etapa: None,
            escala: None,
            avisos: 0,
        });
    }

    pub fn toggle_pause_and_notify(&self) -> bool {
        if !self.run.running.load(Ordering::SeqCst) {
            return false;
        }
        let mode = self.active_mode().unwrap_or_else(|| "reproduzir".into());
        if mode == "gravar" {
            return false;
        }
        let paused = self.run.toggle_pause();
        self.emit_run_state(&mode, true, paused);
        self.emit_log(
            "motor",
            if paused {
                "⏸ Pausado."
            } else {
                "▶ Continuando."
            },
        );
        paused
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ports::{
        HttpPort, HttpResponse, InputPort, NotifierPort, OcrPort, ScreenCapturePort, SoundPort,
        SystemDiagnostics, SystemInfoPort, WindowInfo, WindowPort,
    };
    use autoclick_domain::hotkey::Combo;
    use autoclick_domain::text::OcrWord;
    use autoclick_domain::update::UpdateOffer;
    use autoclick_domain::vision_types::{CaptureMode, Region};
    use autoclick_vision::image_io::BgrImage;

    struct NoopCapture;
    impl ScreenCapturePort for NoopCapture {
        fn capture(
            &self,
            _: Option<Region>,
            _: CaptureMode,
        ) -> Result<(BgrImage, (i64, i64)), String> {
            Err("noop".into())
        }
        fn virtual_screen_rect(&self) -> Region {
            (0, 0, 1920, 1080)
        }
    }
    struct NoopInput;
    impl InputPort for NoopInput {
        fn cursor_pos(&self) -> (i64, i64) {
            (0, 0)
        }
        fn mouse_button_down(&self, _: bool) -> bool {
            false
        }
        fn key_down(&self, _: i64) -> bool {
            false
        }
        fn pressed_keys(&self) -> Vec<i64> {
            Vec::new()
        }
        fn key_name(&self, _: i64) -> String {
            String::new()
        }
        fn move_smooth(&self, _: i64, _: i64, _: f64, _: i64) {}
        fn mouse(&self, _: bool, _: bool) {}
        fn key(&self, _: i64, _: bool) {}
        fn wheel(&self, _: i64) {}
        fn start_mouse_hook(&self) -> bool {
            false
        }
        fn stop_mouse_hook(&self) {}
        fn take_exact_click(&self, _: bool, _: bool) -> Option<(i64, i64)> {
            None
        }
        fn drain_wheel(&self) -> Vec<(i64, i64, i64)> {
            Vec::new()
        }
    }
    struct NoopWindow;
    impl WindowPort for NoopWindow {
        fn list_windows(&self) -> Vec<WindowInfo> {
            Vec::new()
        }
        fn active_window_title(&self) -> Option<String> {
            None
        }
        fn window_title_at(&self, _: i64, _: i64) -> Option<String> {
            None
        }
        fn is_window_active(&self, _: &str) -> bool {
            false
        }
        fn find_window(&self, _: &str) -> bool {
            false
        }
        fn focus_window(&self, _: &str) -> bool {
            false
        }
        fn window_rect(&self, _: Option<&str>) -> Option<Region> {
            None
        }
    }
    struct NoopOcr;
    impl OcrPort for NoopOcr {
        fn read_lines(&self, _: &BgrImage) -> Result<Vec<Vec<OcrWord>>, String> {
            Ok(Vec::new())
        }
    }
    struct NoopHttp;
    impl HttpPort for NoopHttp {
        fn get(&self, _: &str) -> Result<HttpResponse, String> {
            Err("noop".into())
        }
        fn post_json(&self, _: &str, _: &str) -> Result<HttpResponse, String> {
            Err("noop".into())
        }
    }
    struct NoopSound;
    impl SoundPort for NoopSound {
        fn play_wav(&self, _: &[u8]) {}
    }
    struct NoopHotkeys;
    impl crate::ports::HotkeyPort for NoopHotkeys {
        fn register_hotkeys(&self, _: Vec<(String, Combo)>) -> Vec<HotkeyConflict> {
            Vec::new()
        }
        fn unregister_all(&self) {}
    }
    struct NoopNotifier;
    impl NotifierPort for NoopNotifier {
        fn notify(&self, _: &str, _: &str) {}
    }
    struct NoopSysInfo;
    impl SystemInfoPort for NoopSysInfo {
        fn diagnostics(&self) -> SystemDiagnostics {
            SystemDiagnostics {
                windows_version: "11".into(),
                build_number: 22631,
                wgc_supported: true,
                webview2_version: None,
            }
        }
        fn install_update(
            &self,
            _: &std::path::Path,
            _: &[u8],
            _: &UpdateOffer,
        ) -> Result<(), String> {
            Ok(())
        }
    }
    struct NoopSink;
    impl EventSink for NoopSink {
        fn emit(&self, _: AppEvent) {}
    }

    fn test_ctx() -> AppContext {
        let ports = PlatformPorts {
            capture: Arc::new(NoopCapture),
            input: Arc::new(NoopInput),
            window: Arc::new(NoopWindow),
            ocr: Arc::new(NoopOcr),
            http: Arc::new(NoopHttp),
            sound: Arc::new(NoopSound),
            hotkeys: Arc::new(NoopHotkeys),
            notifier: Arc::new(NoopNotifier),
            sysinfo: Arc::new(NoopSysInfo),
        };
        AppContext::new(
            PathBuf::from("."),
            PathBuf::from("autoclick.exe"),
            "0.43.1".into(),
            String::new(),
            String::new(),
            ports,
            Arc::new(NoopSink),
        )
    }

    #[test]
    fn selection_round_trips() {
        let ctx = test_ctx();
        assert_eq!(ctx.get_selection(), ScriptSelection::default());
        ctx.set_selection(Some("farm".into()), "n", 7);
        assert_eq!(
            ctx.get_selection(),
            ScriptSelection {
                script: Some("farm".into()),
                loop_mode: "n".into(),
                repeat_count: 7,
            }
        );
    }

    #[test]
    fn toggle_pause_blocked_during_recording_and_allowed_otherwise() {
        let ctx = test_ctx();
        ctx.run.try_start("gravar").unwrap();
        assert!(!ctx.toggle_pause_and_notify());
        assert!(!ctx.run.paused.load(Ordering::SeqCst));
        ctx.run.finish();

        for mode in ["reproduzir", "rotina", "automatico"] {
            ctx.run.try_start(mode).unwrap();
            assert!(ctx.toggle_pause_and_notify());
            assert!(ctx.run.paused.load(Ordering::SeqCst));
            assert!(!ctx.toggle_pause_and_notify());
            assert!(!ctx.run.paused.load(Ordering::SeqCst));
            ctx.run.finish();
        }
    }

    #[test]
    fn osd_flags_sync_with_save_config_batch() {
        let dir = std::env::temp_dir().join(format!(
            "autoclick-osd-flags-test-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let _ = std::fs::create_dir_all(&dir);
        let ports = PlatformPorts {
            capture: Arc::new(NoopCapture),
            input: Arc::new(NoopInput),
            window: Arc::new(NoopWindow),
            ocr: Arc::new(NoopOcr),
            http: Arc::new(NoopHttp),
            sound: Arc::new(NoopSound),
            hotkeys: Arc::new(NoopHotkeys),
            notifier: Arc::new(NoopNotifier),
            sysinfo: Arc::new(NoopSysInfo),
        };
        let ctx = AppContext::new(
            dir.clone(),
            dir.join("autoclick.exe"),
            "0.43.9".into(),
            String::new(),
            String::new(),
            ports,
            Arc::new(NoopSink),
        );

        assert!(!ctx.osd_coords_enabled.load(Ordering::Relaxed));
        assert!(!ctx.osd_visual_enabled.load(Ordering::Relaxed));

        crate::settings_service::save_config_batch(
            &ctx,
            vec![("osd_coordenadas".into(), serde_json::json!(true))],
        )
        .unwrap();
        assert!(ctx.osd_coords_enabled.load(Ordering::Relaxed));
        assert!(!ctx.osd_visual_enabled.load(Ordering::Relaxed));

        crate::settings_service::save_config_batch(
            &ctx,
            vec![("osd_modo".into(), serde_json::json!("completo"))],
        )
        .unwrap();
        assert!(ctx.osd_coords_enabled.load(Ordering::Relaxed));
        assert!(ctx.osd_visual_enabled.load(Ordering::Relaxed));

        crate::settings_service::save_config_batch(
            &ctx,
            vec![("osd_ativo".into(), serde_json::json!(false))],
        )
        .unwrap();
        assert!(!ctx.osd_coords_enabled.load(Ordering::Relaxed));
        assert!(!ctx.osd_visual_enabled.load(Ordering::Relaxed));

        let _ = std::fs::remove_dir_all(&dir);
    }
}
