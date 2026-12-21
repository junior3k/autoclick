//! Win32 mouse and keyboard input (`SendInput`, `GetAsyncKeyState`, `GetCursorPos`).

use crate::keys::{estendida, nome_tecla};
use crate::trajectory::{absoluta, pontos_suaves};
use std::time::Duration;
use windows_sys::Win32::Foundation::POINT;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBDINPUT,
    KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, KEYEVENTF_SCANCODE, MOUSEEVENTF_ABSOLUTE,
    MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, MOUSEEVENTF_MOVE, MOUSEEVENTF_RIGHTDOWN,
    MOUSEEVENTF_RIGHTUP, MOUSEEVENTF_VIRTUALDESK, MOUSEEVENTF_WHEEL, MOUSEINPUT, MapVirtualKeyW,
    SendInput,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetCursorPos, GetSystemMetrics, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN,
    SM_YVIRTUALSCREEN,
};

#[must_use]
pub fn cursor_pos() -> (i64, i64) {
    let mut p = POINT { x: 0, y: 0 };
    // SAFETY: `p` is a valid stack POINT.
    unsafe { GetCursorPos(&raw mut p) };
    (i64::from(p.x), i64::from(p.y))
}

#[must_use]
pub fn virtual_screen_bounds() -> (i64, i64, i64, i64) {
    // SAFETY: `GetSystemMetrics` is always safe to call.
    unsafe {
        (
            i64::from(GetSystemMetrics(SM_XVIRTUALSCREEN)),
            i64::from(GetSystemMetrics(SM_YVIRTUALSCREEN)),
            i64::from(GetSystemMetrics(SM_CXVIRTUALSCREEN)),
            i64::from(GetSystemMetrics(SM_CYVIRTUALSCREEN)),
        )
    }
}

fn send_input(entrada: INPUT) {
    // SAFETY: `entrada` is a valid `INPUT` struct of size `size_of::<INPUT>()`.
    unsafe {
        SendInput(1, &raw const entrada, std::mem::size_of::<INPUT>() as i32);
    }
}

fn mouse_flags(dx: i32, dy: i32, flags: u32) {
    send_input(INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dx,
                dy,
                mouseData: 0,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    });
}

pub fn mouse_button(right: bool, down: bool) {
    let f = match (right, down) {
        (false, true) => MOUSEEVENTF_LEFTDOWN,
        (false, false) => MOUSEEVENTF_LEFTUP,
        (true, true) => MOUSEEVENTF_RIGHTDOWN,
        (true, false) => MOUSEEVENTF_RIGHTUP,
    };
    mouse_flags(0, 0, f);
}

pub fn mouse_wheel(steps: i64) {
    let delta: i32 = if steps >= 0 { 120 } else { -120 };
    send_input(INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dx: 0,
                dy: 0,
                mouseData: delta as u32,
                dwFlags: MOUSEEVENTF_WHEEL,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    });
}

fn move_real_in_bounds(px: i64, py: i64, bounds: (i64, i64, i64, i64)) {
    let (vx, vy, vw, vh) = bounds;
    mouse_flags(
        absoluta(px, vx, vw) as i32,
        absoluta(py, vy, vh) as i32,
        MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK,
    );
}

pub fn move_real(px: i64, py: i64) {
    move_real_in_bounds(px, py, virtual_screen_bounds());
}

pub fn move_exact(px: i64, py: i64) {
    if cursor_pos() == (px, py) {
        return;
    }
    let bounds = virtual_screen_bounds();
    let (mut ax, mut ay) = (0i64, 0i64);
    for _ in 0..3 {
        move_real_in_bounds(px + ax, py + ay, bounds);
        std::thread::sleep(Duration::from_millis(3));
        let (cx, cy) = cursor_pos();
        if (cx, cy) == (px, py) {
            return;
        }
        ax += px - cx;
        ay += py - cy;
        if ax.abs() > 3 || ay.abs() > 3 {
            return;
        }
    }
}

pub fn move_smooth(px: i64, py: i64, duration_sec: f64, steps: i64) {
    let from = cursor_pos();
    if from == (px, py) {
        return;
    }
    let bounds = virtual_screen_bounds();
    let steps = steps.max(1);
    let step_dur = (duration_sec / steps as f64).max(0.0);
    let start = std::time::Instant::now();
    for (idx, (x, y)) in pontos_suaves(from, (px, py), steps).into_iter().enumerate() {
        move_real_in_bounds(x, y, bounds);
        if step_dur > 0.0 {
            let deadline = start + Duration::from_secs_f64(step_dur * (idx + 1) as f64);
            let now = std::time::Instant::now();
            if deadline > now {
                std::thread::sleep(deadline - now);
            }
        }
    }
    move_exact(px, py);
}

pub fn send_key(vk: i64, down: bool) {
    // SAFETY: `MapVirtualKeyW` accepts any `u32` VK code.
    let scan = unsafe { MapVirtualKeyW(vk as u32, 0) };
    let mut flags = if down { 0 } else { KEYEVENTF_KEYUP };
    if estendida(vk) {
        flags |= KEYEVENTF_EXTENDEDKEY;
    }
    let mut wvk = vk as u16;
    if scan != 0 {
        flags |= KEYEVENTF_SCANCODE;
        wvk = 0;
    }
    send_input(INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: wvk,
                wScan: scan as u16,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    });
}

#[must_use]
pub fn key_down(vk: i64) -> bool {
    // SAFETY: `GetAsyncKeyState` is safe for any VK code.
    (unsafe { GetAsyncKeyState(vk as i32) } as u16) & 0x8000 != 0
}

#[must_use]
pub fn pressed_keys() -> Vec<i64> {
    crate::keys::vks_teclado_slice()
        .iter()
        .copied()
        .filter(|&vk| key_down(vk))
        .collect()
}

#[must_use]
pub fn key_label(vk: i64) -> String {
    nome_tecla(vk)
}
