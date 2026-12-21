//! Win32 window enumeration, matching, client rect lookup, and focus helpers.

use autoclick_application::ports::WindowInfo;
use autoclick_domain::target::{WindowTarget, format_program_target, program_filename};
use autoclick_domain::vision_types::Region;
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::{CloseHandle, HWND, LPARAM, POINT, RECT};
use windows_sys::Win32::Graphics::Gdi::ClientToScreen;
use windows_sys::Win32::System::Console::GetConsoleWindow;
use windows_sys::Win32::System::Threading::{
    AttachThreadInput, GetCurrentThreadId, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
    QueryFullProcessImageNameW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GA_ROOT, GWL_EXSTYLE, GetAncestor, GetClientRect, GetForegroundWindow,
    GetWindowLongW, GetWindowTextW, GetWindowThreadProcessId, IsIconic, IsWindow, IsWindowVisible,
    SW_RESTORE, SetForegroundWindow, ShowWindow, WS_EX_TOOLWINDOW, WindowFromPoint,
};

static HWND_CACHE: LazyLock<Mutex<HashMap<String, (isize, Instant)>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));
static EXE_CACHE: LazyLock<Mutex<HashMap<u32, (String, Instant)>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

pub type Janela = isize;

fn title_of(h: HWND) -> String {
    let mut buf = [0u16; 512];
    // SAFETY: `buf` is a valid stack array of 512 `u16`s.
    let n = unsafe { GetWindowTextW(h, buf.as_mut_ptr(), buf.len() as i32) };
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

fn root_of(h: HWND) -> HWND {
    // SAFETY: `h` is a window handle (or null).
    let r = unsafe { GetAncestor(h, GA_ROOT) };
    if r.is_null() { h } else { r }
}

#[must_use]
pub fn is_own_window(title: &str) -> bool {
    let low = title.trim().to_lowercase();
    low.starts_with("autoclick inteligente") || low == "autoclick"
}

#[must_use]
pub fn window_title_at(x: i64, y: i64) -> Option<String> {
    // SAFETY: `WindowFromPoint` accepts any screen coordinate.
    let h = unsafe {
        WindowFromPoint(POINT {
            x: x as i32,
            y: y as i32,
        })
    };
    if h.is_null() {
        return None;
    }
    let t = title_of(root_of(h));
    if t.is_empty() || is_own_window(&t) {
        None
    } else {
        Some(t)
    }
}

#[must_use]
pub fn active_window_title() -> Option<String> {
    // SAFETY: `GetForegroundWindow` is safe to call.
    let h = unsafe { GetForegroundWindow() };
    if h.is_null() {
        return None;
    }
    Some(title_of(root_of(h))).filter(|t| !t.is_empty())
}

#[must_use]
pub fn window_client_rect(janela: Janela) -> Option<Region> {
    let h = janela as HWND;
    // SAFETY: `h` is an HWND obtained from Win32 APIs.
    unsafe {
        if IsIconic(h) != 0 {
            return None;
        }
        let mut r = RECT {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        if GetClientRect(h, &raw mut r) == 0 {
            return None;
        }
        let (w, alt) = (i64::from(r.right - r.left), i64::from(r.bottom - r.top));
        if w <= 0 || alt <= 0 {
            return None;
        }
        let mut p = POINT { x: 0, y: 0 };
        ClientToScreen(h, &raw mut p);
        Some((i64::from(p.x), i64::from(p.y), w, alt))
    }
}

fn exe_of(h: HWND) -> String {
    // SAFETY: `GetWindowThreadProcessId` / `OpenProcess` / `QueryFullProcessImageNameW` / `CloseHandle`.
    unsafe {
        let mut pid = 0u32;
        GetWindowThreadProcessId(h, &raw mut pid);
        if pid == 0 {
            return String::new();
        }
        if let Ok(g) = EXE_CACHE.lock()
            && let Some((cached, at)) = g.get(&pid)
            && at.elapsed() < Duration::from_secs(5)
        {
            return cached.clone();
        }
        let proc = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if proc.is_null() {
            return String::new();
        }
        let mut buf = [0u16; 1024];
        let mut n = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(proc, 0, buf.as_mut_ptr(), &raw mut n);
        CloseHandle(proc);
        if ok == 0 {
            return String::new();
        }
        let name = program_filename(&String::from_utf16_lossy(&buf[..n as usize]));
        if let Ok(mut g) = EXE_CACHE.lock() {
            if g.len() >= 256 {
                g.clear();
            }
            g.insert(pid, (name.clone(), Instant::now()));
        }
        name
    }
}

struct SearchState {
    target: String,
    program: Option<String>,
    foreground: HWND,
    console: HWND,
    found: Vec<(i32, i64, isize)>,
}

unsafe extern "system" fn enum_find_proc(h: HWND, lp: LPARAM) -> i32 {
    // SAFETY: `lp` points to `SearchState` on the `find_window_handle` stack.
    let b = unsafe { &mut *(lp as *mut SearchState) };
    if unsafe { IsWindowVisible(h) } == 0 || h == b.console {
        return 1;
    }
    let title = title_of(h);
    if title.is_empty() {
        return 1;
    }
    let prio = if let Some(p) = &b.program {
        if is_own_window(&title) || exe_of(h) != *p {
            return 1;
        }
        i32::from(h != b.foreground)
    } else {
        let t = title.to_lowercase();
        if !t.contains(&b.target) {
            return 1;
        }
        if t == b.target {
            0
        } else if t.starts_with(&b.target) {
            1
        } else {
            2
        }
    };
    let area = window_client_rect(h as Janela).map_or(0, |r| r.2 * r.3);
    b.found.push((prio, -area, h as isize));
    1
}

#[must_use]
pub fn find_window_handle(target: &str) -> Option<Janela> {
    let trimmed = target.trim();
    if trimmed.is_empty() {
        return None;
    }
    let cache_key = trimmed.to_lowercase();
    if let Ok(g) = HWND_CACHE.lock()
        && let Some(&(h_raw, at)) = g.get(&cache_key)
        && at.elapsed() < Duration::from_millis(1500)
    {
        let h = h_raw as HWND;
        // SAFETY: Validating cached HWND before returning.
        if unsafe { IsWindow(h) != 0 && IsWindowVisible(h) != 0 } {
            return Some(h_raw);
        }
    }
    let program = match WindowTarget::parse(target) {
        WindowTarget::Program(p) => Some(program_filename(p)),
        WindowTarget::Title(_) => None,
    };
    // SAFETY: `GetForegroundWindow` and `GetConsoleWindow` are safe; `b` outlives `EnumWindows`.
    unsafe {
        let fg = GetForegroundWindow();
        let fg_root = if fg.is_null() { fg } else { root_of(fg) };
        let mut b = SearchState {
            target: cache_key.clone(),
            program,
            foreground: fg_root,
            console: GetConsoleWindow(),
            found: vec![],
        };
        EnumWindows(Some(enum_find_proc), (&raw mut b) as LPARAM);
        let found = b.found.into_iter().min().map(|(_, _, h)| h);
        if let (Some(h), Ok(mut g)) = (found, HWND_CACHE.lock()) {
            if g.len() >= 64 {
                g.clear();
            }
            g.insert(cache_key, (h, Instant::now()));
        }
        found
    }
}

#[must_use]
pub fn is_window_active(target: &str) -> bool {
    // SAFETY: `GetForegroundWindow` is safe.
    let h = unsafe { GetForegroundWindow() };
    if h.is_null() {
        return false;
    }
    let h = root_of(h);
    match WindowTarget::parse(target) {
        WindowTarget::Program(p) => {
            !is_own_window(&title_of(h)) && exe_of(h) == program_filename(p)
        }
        WindowTarget::Title(t) => title_of(h).to_lowercase().contains(&t.to_lowercase()),
    }
}

unsafe extern "system" fn enum_list_proc(h: HWND, lp: LPARAM) -> i32 {
    // SAFETY: `lp` points to `(Vec<(bool, WindowInfo)>, HWND)` on the `list_windows` stack.
    let v = unsafe { &mut *(lp as *mut (Vec<(bool, WindowInfo)>, HWND)) };
    if unsafe { IsWindowVisible(h) } == 0
        || (unsafe { GetWindowLongW(h, GWL_EXSTYLE) } as u32 & WS_EX_TOOLWINDOW) != 0
    {
        return 1;
    }
    let title = title_of(h);
    if title.trim().is_empty() || is_own_window(&title) || title == "Program Manager" {
        return 1;
    }
    let exe = exe_of(h);
    if exe.is_empty() {
        return 1;
    }
    let rect = window_client_rect(h as Janela).unwrap_or((0, 0, 0, 0));
    let active = h == v.1;
    let valor_programa = format_program_target(&exe);
    v.0.push((
        active,
        WindowInfo {
            title,
            exe,
            rect,
            ativa: active,
            valor_programa,
        },
    ));
    1
}

#[must_use]
pub fn list_windows() -> Vec<WindowInfo> {
    // SAFETY: `EnumWindows` completes synchronously while `dados` is on the stack.
    unsafe {
        let fg = GetForegroundWindow();
        let mut dados: (Vec<(bool, WindowInfo)>, HWND) =
            (vec![], if fg.is_null() { fg } else { root_of(fg) });
        EnumWindows(Some(enum_list_proc), (&raw mut dados) as LPARAM);
        dados.0.sort_by_key(|(active, _)| !*active);
        dados.0.into_iter().map(|(_, info)| info).collect()
    }
}

#[must_use]
pub fn focus_window_handle(janela: Janela) -> bool {
    let h = janela as HWND;
    // SAFETY: `h` is a valid HWND; thread attachment is balanced before returning.
    unsafe {
        let current = GetForegroundWindow();
        if current == h {
            return true;
        }
        let tid_cur = if current.is_null() {
            0
        } else {
            GetWindowThreadProcessId(current, std::ptr::null_mut())
        };
        let tid_our = GetCurrentThreadId();
        let attached =
            tid_cur != 0 && tid_cur != tid_our && AttachThreadInput(tid_cur, tid_our, 1) != 0;
        if IsIconic(h) != 0 {
            ShowWindow(h, SW_RESTORE);
        }
        SetForegroundWindow(h);
        if attached {
            AttachThreadInput(tid_cur, tid_our, 0);
        }
        for _ in 0..20 {
            if GetForegroundWindow() == h {
                return true;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        GetForegroundWindow() == h
    }
}
