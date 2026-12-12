//! Native Windows version (`RtlGetVersion`), WebView2 registry lookup, and WGC capability check.
//! Zero subprocesses (`cmd /C ver` / `reg query`).

use crate::capture::is_wgc_supported;
use autoclick_application::ports::SystemDiagnostics;
use windows_sys::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, REG_SZ, RegCloseKey, RegOpenKeyExW,
    RegQueryValueExW,
};
use windows_sys::Win32::System::SystemInformation::OSVERSIONINFOW;

#[link(name = "ntdll")]
unsafe extern "system" {
    fn RtlGetVersion(lpVersionInformation: *mut OSVERSIONINFOW) -> i32;
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

#[must_use]
pub fn windows_version_and_build() -> (String, u32) {
    // SAFETY: `OSVERSIONINFOW` has `dwOSVersionInfoSize` initialized to its exact size.
    unsafe {
        let mut info: OSVERSIONINFOW = std::mem::zeroed();
        info.dwOSVersionInfoSize = std::mem::size_of::<OSVERSIONINFOW>() as u32;
        if RtlGetVersion(&raw mut info) == 0 {
            let name = if info.dwMajorVersion >= 10 && info.dwBuildNumber >= 22_000 {
                "Windows 11"
            } else if info.dwMajorVersion >= 10 {
                "Windows 10"
            } else {
                "Windows"
            };
            (
                format!(
                    "{name} ({}.{}.{})",
                    info.dwMajorVersion, info.dwMinorVersion, info.dwBuildNumber
                ),
                info.dwBuildNumber,
            )
        } else {
            ("Windows".into(), 0)
        }
    }
}

fn read_reg_sz(root: HKEY, subkey: &str, value_name: &str) -> Option<String> {
    let sk = wide(subkey);
    let vn = wide(value_name);
    let mut key: HKEY = std::ptr::null_mut();
    // SAFETY: Opening registry key read-only and closing it before returning.
    unsafe {
        if RegOpenKeyExW(root, sk.as_ptr(), 0, KEY_READ, &raw mut key) != 0 {
            return None;
        }
        let mut kind = 0u32;
        let mut bytes = 0u32;
        let rc = RegQueryValueExW(
            key,
            vn.as_ptr(),
            std::ptr::null_mut(),
            &raw mut kind,
            std::ptr::null_mut(),
            &raw mut bytes,
        );
        if rc != 0 || kind != REG_SZ || bytes < 2 {
            RegCloseKey(key);
            return None;
        }
        let mut buf = vec![0u16; (bytes as usize) / 2 + 1];
        let rc2 = RegQueryValueExW(
            key,
            vn.as_ptr(),
            std::ptr::null_mut(),
            &raw mut kind,
            buf.as_mut_ptr().cast::<u8>(),
            &raw mut bytes,
        );
        RegCloseKey(key);
        if rc2 != 0 {
            return None;
        }
        let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        let s = String::from_utf16_lossy(&buf[..len]);
        (!s.is_empty()).then_some(s)
    }
}

#[must_use]
pub fn webview2_version() -> Option<String> {
    let subkeys = [
        r"SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}",
        r"SOFTWARE\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}",
        r"Software\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}",
    ];
    for (root, sk) in [
        (HKEY_LOCAL_MACHINE, subkeys[0]),
        (HKEY_LOCAL_MACHINE, subkeys[1]),
        (HKEY_CURRENT_USER, subkeys[2]),
    ] {
        if let Some(v) = read_reg_sz(root, sk, "pv") {
            return Some(v);
        }
    }
    None
}

#[must_use]
pub fn diagnostics() -> SystemDiagnostics {
    let (windows_version, build_number) = windows_version_and_build();
    SystemDiagnostics {
        windows_version,
        build_number,
        wgc_supported: is_wgc_supported(),
        webview2_version: webview2_version(),
    }
}
