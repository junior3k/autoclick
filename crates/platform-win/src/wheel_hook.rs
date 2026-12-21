//! Lock-free `WH_MOUSE_LL` mouse-wheel & exact-click capture hook.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU32, AtomicUsize, Ordering};
use std::time::Duration;
use windows_sys::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::Threading::GetCurrentThreadId;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, DispatchMessageW, GetMessageW, HHOOK, KBDLLHOOKSTRUCT, MSLLHOOKSTRUCT,
    PostThreadMessageW, SetWindowsHookExW, TranslateMessage, UnhookWindowsHookEx, WH_KEYBOARD_LL,
    WH_MOUSE_LL, WM_KEYDOWN, WM_KEYUP, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEWHEEL, WM_QUIT,
    WM_RBUTTONDOWN, WM_RBUTTONUP, WM_SYSKEYDOWN, WM_SYSKEYUP,
};

const WHEEL_CAP: usize = 256;
const EMPTY_COORD: i64 = i64::MIN;

struct LockFreeRing {
    head: AtomicUsize,
    tail: AtomicUsize,
    x: [AtomicI64; WHEEL_CAP],
    y: [AtomicI64; WHEEL_CAP],
    steps: [AtomicI64; WHEEL_CAP],
}

impl LockFreeRing {
    const fn new() -> Self {
        Self {
            head: AtomicUsize::new(0),
            tail: AtomicUsize::new(0),
            x: [const { AtomicI64::new(0) }; WHEEL_CAP],
            y: [const { AtomicI64::new(0) }; WHEEL_CAP],
            steps: [const { AtomicI64::new(0) }; WHEEL_CAP],
        }
    }

    fn push(&self, px: i64, py: i64, st: i64) {
        let h = self.head.load(Ordering::Relaxed);
        let next = (h + 1) % WHEEL_CAP;
        if next == self.tail.load(Ordering::Acquire) {
            return; // full: drop oldest-free without blocking hook proc
        }
        self.x[h].store(px, Ordering::Relaxed);
        self.y[h].store(py, Ordering::Relaxed);
        self.steps[h].store(st, Ordering::Relaxed);
        self.head.store(next, Ordering::Release);
    }

    fn drain(&self) -> Vec<(i64, i64, i64)> {
        let mut out = Vec::new();
        loop {
            let t = self.tail.load(Ordering::Relaxed);
            if t == self.head.load(Ordering::Acquire) {
                break;
            }
            out.push((
                self.x[t].load(Ordering::Relaxed),
                self.y[t].load(Ordering::Relaxed),
                self.steps[t].load(Ordering::Relaxed),
            ));
            self.tail.store((t + 1) % WHEEL_CAP, Ordering::Release);
        }
        out
    }

    fn clear(&self) {
        let h = self.head.load(Ordering::Acquire);
        self.tail.store(h, Ordering::Release);
    }
}

struct HookState {
    tid: AtomicU32,
    running: AtomicBool,
    wheel_rem: AtomicI64,
    ring: LockFreeRing,
    click_x: [AtomicI64; 4],
    click_y: [AtomicI64; 4],
}

fn state() -> &'static HookState {
    static STATE: OnceLock<HookState> = OnceLock::new();
    STATE.get_or_init(|| HookState {
        tid: AtomicU32::new(0),
        running: AtomicBool::new(false),
        wheel_rem: AtomicI64::new(0),
        ring: LockFreeRing::new(),
        click_x: [const { AtomicI64::new(EMPTY_COORD) }; 4],
        click_y: [const { AtomicI64::new(EMPTY_COORD) }; 4],
    })
}

static JOIN_HANDLE: std::sync::Mutex<Option<std::thread::JoinHandle<()>>> =
    std::sync::Mutex::new(None);

unsafe extern "system" fn mouse_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code >= 0 && lparam != 0 {
        // SAFETY: `lparam` is a valid `*const MSLLHOOKSTRUCT` when `code >= 0`.
        let info = unsafe { &*(lparam as *const MSLLHOOKSTRUCT) };
        let s = state();
        match wparam as u32 {
            WM_MOUSEWHEEL => {
                let delta = i64::from(((info.mouseData >> 16) as u16) as i16);
                let prev = s.wheel_rem.fetch_add(delta, Ordering::Relaxed) + delta;
                let steps = prev / 120;
                if steps != 0 {
                    s.wheel_rem.fetch_sub(steps * 120, Ordering::Relaxed);
                    s.ring
                        .push(i64::from(info.pt.x), i64::from(info.pt.y), steps);
                }
            }
            WM_LBUTTONDOWN | WM_LBUTTONUP | WM_RBUTTONDOWN | WM_RBUTTONUP => {
                let idx = match wparam as u32 {
                    WM_LBUTTONDOWN => 0,
                    WM_LBUTTONUP => 1,
                    WM_RBUTTONDOWN => 2,
                    _ => 3,
                };
                s.click_x[idx].store(i64::from(info.pt.x), Ordering::Relaxed);
                s.click_y[idx].store(i64::from(info.pt.y), Ordering::Release);
            }
            _ => {}
        }
    }
    // SAFETY: Forwarding to the next hook in the chain.
    unsafe { CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam) }
}

pub fn start() -> bool {
    stop();
    let s = state();
    s.ring.clear();
    s.wheel_rem.store(0, Ordering::Relaxed);
    for idx in 0..4 {
        s.click_x[idx].store(EMPTY_COORD, Ordering::Relaxed);
        s.click_y[idx].store(EMPTY_COORD, Ordering::Relaxed);
    }

    let (tx, rx) = std::sync::mpsc::channel::<bool>();
    let Ok(handle) = std::thread::Builder::new()
        .name("autoclick-mouse-hook".into())
        .spawn(move || {
            let s = state();
            // SAFETY: Installing `WH_MOUSE_LL` on this thread with a live message loop.
            let hook: HHOOK = unsafe {
                SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_proc), std::ptr::null_mut(), 0)
            };
            if hook.is_null() {
                let _ = tx.send(false);
                return;
            }
            let mut msg = unsafe { std::mem::zeroed() };
            // Ensure thread message queue exists before signaling readiness.
            unsafe {
                windows_sys::Win32::UI::WindowsAndMessaging::PeekMessageW(
                    &raw mut msg,
                    std::ptr::null_mut(),
                    0,
                    0,
                    windows_sys::Win32::UI::WindowsAndMessaging::PM_NOREMOVE,
                );
            }
            let tid = unsafe { GetCurrentThreadId() };
            s.tid.store(tid, Ordering::SeqCst);
            s.running.store(true, Ordering::SeqCst);
            let _ = tx.send(true);

            // SAFETY: Standard Win32 message pump until `WM_QUIT`.
            while unsafe { GetMessageW(&raw mut msg, std::ptr::null_mut(), 0, 0) } > 0 {
                unsafe {
                    TranslateMessage(&raw const msg);
                    DispatchMessageW(&raw const msg);
                }
            }
            unsafe { UnhookWindowsHookEx(hook) };
            s.running.store(false, Ordering::SeqCst);
            s.tid.store(0, Ordering::SeqCst);
        })
    else {
        return false;
    };

    let ok = rx.recv_timeout(Duration::from_secs(2)).unwrap_or(false);

    if ok {
        if let Ok(mut g) = JOIN_HANDLE.lock() {
            *g = Some(handle);
        }
        true
    } else {
        let tid = s.tid.load(Ordering::SeqCst);
        if tid != 0 {
            unsafe { PostThreadMessageW(tid, WM_QUIT, 0, 0) };
        }
        let _ = handle.join();
        false
    }
}

pub fn stop() {
    let s = state();
    let tid = s.tid.load(Ordering::SeqCst);
    if tid != 0 {
        // SAFETY: `tid` is a live Win32 thread ID running `GetMessageW`.
        unsafe { PostThreadMessageW(tid, WM_QUIT, 0, 0) };
    }
    if let Ok(mut g) = JOIN_HANDLE.lock()
        && let Some(h) = g.take()
    {
        let _ = h.join();
    }
}

#[must_use]
pub fn take_exact_click(right: bool, down: bool) -> Option<(i64, i64)> {
    let idx = usize::from(right) * 2 + usize::from(!down);
    let s = state();
    let y = s.click_y[idx].swap(EMPTY_COORD, Ordering::Acquire);
    if y == EMPTY_COORD {
        return None;
    }
    let x = s.click_x[idx].swap(EMPTY_COORD, Ordering::Relaxed);
    if x == EMPTY_COORD { None } else { Some((x, y)) }
}

#[must_use]
pub fn drain_wheel() -> Vec<(i64, i64, i64)> {
    state().ring.drain()
}

// ------------------------------------------------------------------ //
// Lock-free WH_KEYBOARD_LL hook (eliminates 50k/s GetAsyncKeyState)
// ------------------------------------------------------------------ //

struct KeyHookState {
    tid: AtomicU32,
    running: AtomicBool,
    down: [AtomicBool; 256],
}

fn key_state() -> &'static KeyHookState {
    static STATE: OnceLock<KeyHookState> = OnceLock::new();
    STATE.get_or_init(|| KeyHookState {
        tid: AtomicU32::new(0),
        running: AtomicBool::new(false),
        down: [const { AtomicBool::new(false) }; 256],
    })
}

static KEY_JOIN_HANDLE: std::sync::Mutex<Option<std::thread::JoinHandle<()>>> =
    std::sync::Mutex::new(None);

unsafe extern "system" fn key_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code >= 0 && lparam != 0 {
        // SAFETY: `lparam` is a valid `*const KBDLLHOOKSTRUCT` when `code >= 0`.
        let info = unsafe { &*(lparam as *const KBDLLHOOKSTRUCT) };
        let vk = info.vkCode as usize;
        if vk < 256 {
            match wparam as u32 {
                WM_KEYDOWN | WM_SYSKEYDOWN => {
                    key_state().down[vk].store(true, Ordering::Relaxed);
                }
                WM_KEYUP | WM_SYSKEYUP => {
                    key_state().down[vk].store(false, Ordering::Relaxed);
                }
                _ => {}
            }
        }
    }
    // SAFETY: Forwarding to the next hook in the chain.
    unsafe { CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam) }
}

pub fn start_key_hook() -> bool {
    stop_key_hook();
    let s = key_state();
    for slot in &s.down {
        slot.store(false, Ordering::Relaxed);
    }
    let (tx, rx) = std::sync::mpsc::channel::<bool>();
    let Ok(handle) = std::thread::Builder::new()
        .name("autoclick-key-hook".into())
        .spawn(move || {
            let s = key_state();
            // SAFETY: Installing `WH_KEYBOARD_LL` on this thread with a live message loop.
            let hook: HHOOK = unsafe {
                SetWindowsHookExW(WH_KEYBOARD_LL, Some(key_proc), std::ptr::null_mut(), 0)
            };
            if hook.is_null() {
                let _ = tx.send(false);
                return;
            }
            let mut msg = unsafe { std::mem::zeroed() };
            unsafe {
                windows_sys::Win32::UI::WindowsAndMessaging::PeekMessageW(
                    &raw mut msg,
                    std::ptr::null_mut(),
                    0,
                    0,
                    windows_sys::Win32::UI::WindowsAndMessaging::PM_NOREMOVE,
                );
            }
            let tid = unsafe { GetCurrentThreadId() };
            s.tid.store(tid, Ordering::SeqCst);
            s.running.store(true, Ordering::SeqCst);
            let _ = tx.send(true);
            while unsafe { GetMessageW(&raw mut msg, std::ptr::null_mut(), 0, 0) } > 0 {
                unsafe {
                    TranslateMessage(&raw const msg);
                    DispatchMessageW(&raw const msg);
                }
            }
            unsafe { UnhookWindowsHookEx(hook) };
            s.running.store(false, Ordering::SeqCst);
            s.tid.store(0, Ordering::SeqCst);
        })
    else {
        return false;
    };

    let ok = rx.recv_timeout(Duration::from_secs(2)).unwrap_or(false);
    if ok {
        if let Ok(mut g) = KEY_JOIN_HANDLE.lock() {
            *g = Some(handle);
        }
        true
    } else {
        let tid = s.tid.load(Ordering::SeqCst);
        if tid != 0 {
            unsafe { PostThreadMessageW(tid, WM_QUIT, 0, 0) };
        }
        let _ = handle.join();
        false
    }
}

pub fn stop_key_hook() {
    let s = key_state();
    let tid = s.tid.load(Ordering::SeqCst);
    if tid != 0 {
        unsafe { PostThreadMessageW(tid, WM_QUIT, 0, 0) };
    }
    if let Ok(mut g) = KEY_JOIN_HANDLE.lock()
        && let Some(h) = g.take()
    {
        let _ = h.join();
    }
}

pub fn poll_key_states(vks: &[i64], out: &mut [bool]) {
    let s = key_state();
    if s.running.load(Ordering::Relaxed) {
        for (dst, &vk) in out.iter_mut().zip(vks) {
            *dst = (0..256).contains(&vk) && s.down[vk as usize].load(Ordering::Relaxed);
        }
    } else {
        for (dst, &vk) in out.iter_mut().zip(vks) {
            *dst = crate::input::key_down(vk);
        }
    }
}
