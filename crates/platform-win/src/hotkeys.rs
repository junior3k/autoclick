//! Global hotkeys via Win32 `RegisterHotKey` / `UnregisterHotKey` message loop (0% idle CPU).

use crate::keys::vk_de_nome;
use autoclick_application::ports::HotkeyConflict;
use autoclick_domain::hotkey::Combo;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::thread::JoinHandle;
use windows_sys::Win32::System::Threading::GetCurrentThreadId;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, RegisterHotKey, UnregisterHotKey,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetMessageW, MSG, PostThreadMessageW, WM_HOTKEY, WM_QUIT,
};

pub struct HotkeyManager {
    state: Mutex<Option<RunningHotkeys>>,
    on_trigger: Arc<dyn Fn(String) + Send + Sync>,
}

struct RunningHotkeys {
    tid: Arc<AtomicU32>,
    handle: JoinHandle<()>,
}

fn combo_label(c: &Combo) -> String {
    let mut parts = Vec::new();
    if c.ctrl {
        parts.push("Ctrl");
    }
    if c.alt {
        parts.push("Alt");
    }
    if c.shift {
        parts.push("Shift");
    }
    parts.push(&c.tecla);
    parts.join("+")
}

impl HotkeyManager {
    #[must_use]
    pub fn new(on_trigger: Arc<dyn Fn(String) + Send + Sync>) -> Self {
        Self {
            state: Mutex::new(None),
            on_trigger,
        }
    }

    pub fn register_all(&self, bindings: Vec<(String, Combo)>) -> Vec<HotkeyConflict> {
        self.unregister_all();
        if bindings.is_empty() {
            return vec![];
        }

        let (tx, rx) = mpsc::channel::<Vec<HotkeyConflict>>();
        let tid = Arc::new(AtomicU32::new(0));
        let tid_bg = tid.clone();
        let cb = self.on_trigger.clone();

        let Ok(handle) = std::thread::Builder::new()
            .name("autoclick-hotkeys".into())
            .spawn(move || {
                // SAFETY: `GetCurrentThreadId` returns the current thread's Win32 ID.
                tid_bg.store(unsafe { GetCurrentThreadId() }, Ordering::SeqCst);
                let mut conflicts = Vec::new();
                let mut id_to_action: HashMap<i32, String> = HashMap::new();

                for (idx, (action, combo)) in bindings.into_iter().enumerate() {
                    let Some(vk) = vk_de_nome(&combo.tecla) else {
                        conflicts.push(HotkeyConflict {
                            action,
                            hotkey: combo_label(&combo),
                            reason: "tecla inválida para atalho".into(),
                        });
                        continue;
                    };
                    let mut mods = MOD_NOREPEAT;
                    if combo.ctrl {
                        mods |= MOD_CONTROL;
                    }
                    if combo.alt {
                        mods |= MOD_ALT;
                    }
                    if combo.shift {
                        mods |= MOD_SHIFT;
                    }
                    let id = (idx + 1) as i32;
                    // SAFETY: Registering a hotkey on this thread's message queue.
                    let ok = unsafe { RegisterHotKey(std::ptr::null_mut(), id, mods, vk as u32) };
                    if ok == 0 {
                        conflicts.push(HotkeyConflict {
                            action,
                            hotkey: combo_label(&combo),
                            reason: "já está em uso por outro programa".into(),
                        });
                    } else {
                        id_to_action.insert(id, action);
                    }
                }

                let _ = tx.send(conflicts);
                if id_to_action.is_empty() {
                    return;
                }

                let mut msg: MSG = unsafe { std::mem::zeroed() };
                // SAFETY: Message loop terminates cleanly on `WM_QUIT`.
                while unsafe { GetMessageW(&raw mut msg, std::ptr::null_mut(), 0, 0) } > 0 {
                    if msg.message == WM_HOTKEY
                        && let Some(action) = id_to_action.get(&(msg.wParam as i32))
                    {
                        cb(action.clone());
                    }
                }

                for id in id_to_action.keys() {
                    // SAFETY: Unregistering previously registered hotkey `id` on this thread.
                    unsafe { UnregisterHotKey(std::ptr::null_mut(), *id) };
                }
            })
        else {
            return vec![];
        };

        let conflicts = rx.recv().unwrap_or_default();
        if let Ok(mut g) = self.state.lock() {
            *g = Some(RunningHotkeys { tid, handle });
        }
        conflicts
    }

    pub fn unregister_all(&self) {
        let prev = self.state.lock().ok().and_then(|mut g| g.take());
        if let Some(running) = prev {
            let tid = running.tid.load(Ordering::SeqCst);
            if tid != 0 {
                // SAFETY: `tid` is the message-loop thread ID.
                unsafe { PostThreadMessageW(tid, WM_QUIT, 0, 0) };
            }
            let _ = running.handle.join();
        }
    }
}

impl Drop for HotkeyManager {
    fn drop(&mut self) {
        self.unregister_all();
    }
}
