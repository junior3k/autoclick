//! Shared application context, run-state flags, and per-game paths.

use crate::ports::{AppEvent, EventSink, HotkeyConflict, PlatformPorts};
use autoclick_domain::config::{get_free_text, get_text};
use autoclick_domain::games::{GENERAL_SLUG, GameProfile};
use autoclick_domain::sound::SoundSettings;
use autoclick_domain::vision_types::{CaptureMode, CpuProfile};
use autoclick_storage::buttons_store::PerGameUndoStack;
use autoclick_storage::config_store::load_config;
use autoclick_storage::games_store::{game_files, games_root_dir, read_game};
use autoclick_storage::paths::{config_json_path, general_game_dir};
use autoclick_vision::cache::TemplateCache;
use autoclick_vision::pool::VisionPool;
use serde_json::{Map, Value};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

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
    pub last_preview_png: Mutex<Option<Vec<u8>>>,
    pub last_preview_bgra: Mutex<Option<RawBgraFrame>>,
    pub preview_seq: AtomicU64,
    pub live_preview_wanted: AtomicBool,
    pub hotkey_conflicts: Mutex<Vec<HotkeyConflict>>,
    pub mouse_coord_enabled: AtomicBool,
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
            last_preview_png: Mutex::new(None),
            last_preview_bgra: Mutex::new(None),
            preview_seq: AtomicU64::new(0),
            live_preview_wanted: AtomicBool::new(false),
            hotkey_conflicts: Mutex::new(Vec::new()),
            mouse_coord_enabled: AtomicBool::new(mouse_on),
        }
    }

    /// Converts a `BgrImage` directly into a `RawBgraFrame` (`[b, g, r, 255]`) without PNG encoding.
    pub fn store_preview_bgr(&self, img: &autoclick_vision::image_io::BgrImage) -> u64 {
        let mut bgra = Vec::with_capacity(img.w * img.h * 4);
        for px in img.bgr.as_chunks::<3>().0 {
            bgra.extend_from_slice(&[px[0], px[1], px[2], 255]);
        }
        let seq = self.preview_seq.fetch_add(1, Ordering::SeqCst) + 1;
        if let Ok(mut g) = self.last_preview_bgra.lock() {
            *g = Some(RawBgraFrame {
                w: img.w as u32,
                h: img.h as u32,
                bgra,
                seq,
            });
        }
        seq
    }

    #[must_use]
    pub fn config_path(&self) -> PathBuf {
        config_json_path(&self.base_dir)
    }

    #[must_use]
    pub fn load_config(&self) -> Map<String, Value> {
        load_config(&self.config_path())
    }

    #[must_use]
    pub fn active_game_slug(&self) -> String {
        let cfg = self.load_config();
        let slug = get_free_text(&cfg, "jogo").to_string();
        if slug.is_empty() {
            GENERAL_SLUG.to_string()
        } else {
            slug
        }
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
        let cfg = self.load_config();
        CaptureMode::parse(get_text(&cfg, "captura_modo", "auto"))
    }

    #[must_use]
    pub fn cpu_profile(&self) -> CpuProfile {
        let cfg = self.load_config();
        CpuProfile::parse(get_text(&cfg, "perfil_cpu", "normal"))
    }

    pub fn play_cue(&self, event: &str, force: bool) {
        let cfg = self.load_config();
        let settings = SoundSettings::from_json(&cfg);
        let custom = if settings.kind == "arquivo" && !settings.custom_file.is_empty() {
            std::fs::read(&settings.custom_file).ok()
        } else {
            None
        };
        if let Some(wav) = settings.wav_bytes(event, force, custom.as_deref()) {
            self.ports.sound.play_wav(&wav);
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
        let paused = self.run.toggle_pause();
        let mode = self
            .run
            .active_mode
            .lock()
            .ok()
            .and_then(|g| g.clone())
            .unwrap_or_else(|| "reproduzir".into());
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
