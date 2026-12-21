//! Hexagonal architecture port traits implemented by `platform-win` (or test fakes).

use autoclick_domain::hotkey::Combo;
use autoclick_domain::update::UpdateOffer;
use autoclick_domain::vision_types::{CaptureMode, Region};
use autoclick_vision::image_io::BgrImage;
use serde::{Deserialize, Serialize};
use specta::Type;
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct WindowInfo {
    pub title: String,
    pub exe: String,
    pub rect: (i64, i64, i64, i64),
    pub ativa: bool,
    pub valor_programa: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct HotkeyConflict {
    pub action: String,
    pub hotkey: String,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct HttpResponse {
    pub status: u16,
    pub body: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct SystemDiagnostics {
    pub windows_version: String,
    pub build_number: u32,
    pub wgc_supported: bool,
    pub webview2_version: Option<String>,
}

pub trait ScreenCapturePort: Send + Sync {
    fn capture(
        &self,
        region: Option<Region>,
        mode: CaptureMode,
    ) -> Result<(BgrImage, (i64, i64)), String>;

    fn virtual_screen_rect(&self) -> Region;
}

pub trait InputPort: Send + Sync {
    fn cursor_pos(&self) -> (i64, i64);
    fn mouse_button_down(&self, right: bool) -> bool;
    fn key_down(&self, vk: i64) -> bool;
    fn start_key_hook(&self) -> bool {
        false
    }
    fn stop_key_hook(&self) {}
    fn poll_key_states(&self, vks: &[i64], out: &mut [bool]) {
        for (dst, &vk) in out.iter_mut().zip(vks) {
            *dst = self.key_down(vk);
        }
    }
    fn pressed_keys(&self) -> Vec<i64>;
    fn key_name(&self, vk: i64) -> String;
    fn move_smooth(&self, x: i64, y: i64, duration_sec: f64, steps: i64);
    fn mouse(&self, right: bool, down: bool);
    fn key(&self, vk: i64, down: bool);
    fn wheel(&self, steps: i64);
    fn start_mouse_hook(&self) -> bool;
    fn stop_mouse_hook(&self);
    fn take_exact_click(&self, right: bool, down: bool) -> Option<(i64, i64)>;
    fn drain_wheel(&self) -> Vec<(i64, i64, i64)>;
}

pub trait WindowPort: Send + Sync {
    fn list_windows(&self) -> Vec<WindowInfo>;
    fn active_window_title(&self) -> Option<String>;
    fn window_title_at(&self, x: i64, y: i64) -> Option<String>;
    fn is_window_active(&self, target: &str) -> bool;
    fn find_window(&self, target: &str) -> bool;
    fn focus_window(&self, target: &str) -> bool;
    fn window_rect(&self, target: Option<&str>) -> Option<Region>;
}

pub trait OcrPort: Send + Sync {
    fn read_lines(
        &self,
        img: &BgrImage,
    ) -> Result<Vec<Vec<autoclick_domain::text::OcrWord>>, String>;

    fn read_lines_pass(
        &self,
        img: &BgrImage,
        inverted: bool,
    ) -> Result<Vec<Vec<autoclick_domain::text::OcrWord>>, String> {
        if inverted {
            Ok(Vec::new())
        } else {
            self.read_lines(img)
        }
    }
}

pub trait HttpPort: Send + Sync {
    fn get(&self, url: &str) -> Result<HttpResponse, String>;
    fn post_json(&self, url: &str, body: &str) -> Result<HttpResponse, String>;
}

pub trait SoundPort: Send + Sync {
    fn play_wav(&self, wav_bytes: &[u8]);
}

pub trait HotkeyPort: Send + Sync {
    fn register_hotkeys(&self, bindings: Vec<(String, Combo)>) -> Vec<HotkeyConflict>;
    fn unregister_all(&self);
}

pub trait NotifierPort: Send + Sync {
    fn notify(&self, title: &str, body: &str);
}

pub trait SystemInfoPort: Send + Sync {
    fn diagnostics(&self) -> SystemDiagnostics;
    fn install_update(
        &self,
        exe_path: &Path,
        new_bytes: &[u8],
        offer: &UpdateOffer,
    ) -> Result<(), String>;
}

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum AppEvent {
    Log {
        source: String,
        line: String,
    },
    Mouse {
        x: i64,
        y: i64,
    },
    LiveEvent {
        line: String,
    },
    Status {
        modo: String,
        rodando: bool,
        pausado: bool,
        segundos: f64,
        partida: i64,
        acoes: i64,
        ultimo: Option<String>,
        etapa: Option<String>,
        escala: Option<f64>,
        avisos: usize,
    },
    PreviewUpdated {
        url: String,
    },
    Finished {
        modo: String,
        motivo: String,
    },
    HotkeyTriggered {
        action: String,
    },
    HotkeyConflicts {
        conflicts: Vec<HotkeyConflict>,
    },
    GameChanged {
        slug: String,
        nome: String,
    },
    DetectionVisual {
        label: String,
        score: f64,
        rect: Option<(i64, i64, i64, i64)>,
        click_point: (i64, i64),
    },
}

pub trait EventSink: Send + Sync {
    fn emit(&self, event: AppEvent);
}

pub struct PlatformPorts {
    pub capture: std::sync::Arc<dyn ScreenCapturePort>,
    pub input: std::sync::Arc<dyn InputPort>,
    pub window: std::sync::Arc<dyn WindowPort>,
    pub ocr: std::sync::Arc<dyn OcrPort>,
    pub http: std::sync::Arc<dyn HttpPort>,
    pub sound: std::sync::Arc<dyn SoundPort>,
    pub hotkeys: std::sync::Arc<dyn HotkeyPort>,
    pub notifier: std::sync::Arc<dyn NotifierPort>,
    pub sysinfo: std::sync::Arc<dyn SystemInfoPort>,
}
