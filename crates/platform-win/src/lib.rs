//! Windows platform adapter crate implementing `autoclick-application` ports.

#![cfg_attr(not(windows), allow(dead_code))]

pub mod install;
pub mod keys;
pub mod osd;
pub mod trajectory;

#[cfg(windows)]
pub mod capture;
#[cfg(windows)]
pub mod hotkeys;
#[cfg(windows)]
pub mod input;
#[cfg(windows)]
pub mod network;
#[cfg(windows)]
pub mod notify;
#[cfg(windows)]
pub mod ocr;
#[cfg(windows)]
pub mod sound;
#[cfg(windows)]
pub mod sysinfo;
#[cfg(windows)]
pub mod wheel_hook;
#[cfg(windows)]
pub mod window;

#[cfg(windows)]
mod adapters {
    use crate::{
        capture, hotkeys, input, install, network, notify, ocr, sound, sysinfo, wheel_hook, window,
    };
    use autoclick_application::ports::{
        HotkeyConflict, HotkeyPort, HttpPort, HttpResponse, InputPort, NotifierPort, OcrPort,
        PlatformPorts, ScreenCapturePort, SoundPort, SystemDiagnostics, SystemInfoPort, WindowInfo,
        WindowPort,
    };
    use autoclick_domain::hotkey::Combo;
    use autoclick_domain::text::OcrWord;
    use autoclick_domain::update::UpdateOffer;
    use autoclick_domain::vision_types::{CaptureMode, Region};
    use autoclick_vision::image_io::BgrImage;
    use std::path::Path;
    use std::sync::Arc;

    struct WinCapture;
    impl ScreenCapturePort for WinCapture {
        fn capture(
            &self,
            region: Option<Region>,
            mode: CaptureMode,
        ) -> Result<(BgrImage, (i64, i64)), String> {
            capture::capture_region(region, mode)
        }

        fn virtual_screen_rect(&self) -> Region {
            input::virtual_screen_bounds()
        }
    }

    struct WinInput;
    impl InputPort for WinInput {
        fn cursor_pos(&self) -> (i64, i64) {
            input::cursor_pos()
        }
        fn mouse_button_down(&self, right: bool) -> bool {
            input::key_down(if right { 0x02 } else { 0x01 })
        }
        fn key_down(&self, vk: i64) -> bool {
            input::key_down(vk)
        }
        fn start_key_hook(&self) -> bool {
            wheel_hook::start_key_hook()
        }
        fn stop_key_hook(&self) {
            wheel_hook::stop_key_hook();
        }
        fn poll_key_states(&self, vks: &[i64], out: &mut [bool]) {
            wheel_hook::poll_key_states(vks, out);
        }
        fn pressed_keys(&self) -> Vec<i64> {
            input::pressed_keys()
        }
        fn key_name(&self, vk: i64) -> String {
            input::key_label(vk)
        }
        fn move_smooth(&self, x: i64, y: i64, duration_sec: f64, steps: i64) {
            input::move_smooth(x, y, duration_sec, steps);
        }
        fn mouse(&self, right: bool, down: bool) {
            input::mouse_button(right, down);
        }
        fn key(&self, vk: i64, down: bool) {
            input::send_key(vk, down);
        }
        fn wheel(&self, steps: i64) {
            input::mouse_wheel(steps);
        }
        fn start_mouse_hook(&self) -> bool {
            wheel_hook::start()
        }
        fn stop_mouse_hook(&self) {
            wheel_hook::stop();
        }
        fn take_exact_click(&self, right: bool, down: bool) -> Option<(i64, i64)> {
            wheel_hook::take_exact_click(right, down)
        }
        fn drain_wheel(&self) -> Vec<(i64, i64, i64)> {
            wheel_hook::drain_wheel()
        }
    }

    struct WinWindow;
    impl WindowPort for WinWindow {
        fn list_windows(&self) -> Vec<WindowInfo> {
            window::list_windows()
        }
        fn active_window_title(&self) -> Option<String> {
            window::active_window_title()
        }
        fn window_title_at(&self, x: i64, y: i64) -> Option<String> {
            window::window_title_at(x, y)
        }
        fn is_window_active(&self, target: &str) -> bool {
            window::is_window_active(target)
        }
        fn find_window(&self, target: &str) -> bool {
            window::find_window_handle(target).is_some()
        }
        fn focus_window(&self, target: &str) -> bool {
            window::find_window_handle(target).is_some_and(window::focus_window_handle)
        }
        fn window_rect(&self, target: Option<&str>) -> Option<Region> {
            target
                .and_then(window::find_window_handle)
                .and_then(window::window_client_rect)
        }
    }

    struct WinOcr;
    impl OcrPort for WinOcr {
        fn read_lines(&self, img: &BgrImage) -> Result<Vec<Vec<OcrWord>>, String> {
            ocr::read_lines(img)
        }
        fn read_lines_pass(
            &self,
            img: &BgrImage,
            inverted: bool,
        ) -> Result<Vec<Vec<OcrWord>>, String> {
            ocr::read_lines_pass(img, inverted)
        }
    }

    struct WinHttp;
    impl HttpPort for WinHttp {
        fn get(&self, url: &str) -> Result<HttpResponse, String> {
            network::http_get(url)
        }
        fn post_json(&self, url: &str, body: &str) -> Result<HttpResponse, String> {
            network::http_post_json(url, body)
        }
    }

    struct WinSound;
    impl SoundPort for WinSound {
        fn play_wav(&self, wav_bytes: &[u8]) {
            sound::play_wav_bytes(wav_bytes);
        }
    }

    struct WinHotkeys(hotkeys::HotkeyManager);
    impl HotkeyPort for WinHotkeys {
        fn register_hotkeys(&self, bindings: Vec<(String, Combo)>) -> Vec<HotkeyConflict> {
            self.0.register_all(bindings)
        }
        fn unregister_all(&self) {
            self.0.unregister_all();
        }
    }

    struct WinNotifier(&'static [u8]);
    impl NotifierPort for WinNotifier {
        fn notify(&self, title: &str, body: &str) {
            notify::notify(self.0, title, body);
        }
    }

    struct WinSysInfo;
    impl SystemInfoPort for WinSysInfo {
        fn diagnostics(&self) -> SystemDiagnostics {
            sysinfo::diagnostics()
        }
        fn install_update(
            &self,
            exe_path: &Path,
            new_bytes: &[u8],
            _offer: &UpdateOffer,
        ) -> Result<(), String> {
            let novo = install::arquivo_novo(exe_path);
            let antigo = install::arquivo_antigo(exe_path);
            install::gravar_com_retry(&novo, new_bytes)?;
            install::trocar(exe_path, &novo, &antigo)
        }
    }

    #[must_use]
    pub fn build_platform_ports(
        icon_png: &'static [u8],
        on_hotkey: Arc<dyn Fn(String) + Send + Sync>,
    ) -> PlatformPorts {
        PlatformPorts {
            capture: Arc::new(WinCapture),
            input: Arc::new(WinInput),
            window: Arc::new(WinWindow),
            ocr: Arc::new(WinOcr),
            http: Arc::new(WinHttp),
            sound: Arc::new(WinSound),
            hotkeys: Arc::new(WinHotkeys(hotkeys::HotkeyManager::new(on_hotkey))),
            notifier: Arc::new(WinNotifier(icon_png)),
            sysinfo: Arc::new(WinSysInfo),
        }
    }
}

#[cfg(windows)]
pub use adapters::build_platform_ports;

/// Lowers the current thread's scheduling priority so background vision work
/// never starves a foreground game.
#[cfg(windows)]
pub fn lower_current_thread_priority() {
    use windows_sys::Win32::System::Threading::{
        GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL,
    };
    // SAFETY: `GetCurrentThread` returns a pseudo-handle valid for the calling thread.
    unsafe {
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL);
    }
}
