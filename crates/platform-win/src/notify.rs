//! WinRT toast notifications with injected icon PNG bytes.

use std::path::PathBuf;
use std::sync::OnceLock;
use windows::Data::Xml::Dom::XmlDocument;
use windows::UI::Notifications::{ToastNotification, ToastNotificationManager};
use windows::Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize};
use windows::core::HSTRING;
use windows_sys::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_WRITE, REG_OPTION_NON_VOLATILE, REG_SZ, RegCloseKey,
    RegCreateKeyExW, RegSetValueExW,
};

const AUMID: &str = "Autoclick.Inteligente";
const APP_NAME: &str = "Autoclick inteligente";

fn win_err(e: &windows::core::Error) -> String {
    format!("{} (0x{:08X})", e.message().trim(), e.code().0 as u32)
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn escape_xml(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

fn set_reg_sz(key: HKEY, name: &str, value: &str) -> Result<(), String> {
    let n = wide(name);
    let v = wide(value);
    // SAFETY: `n` and `v` are null-terminated UTF-16 buffers valid for the call.
    let rc = unsafe {
        RegSetValueExW(
            key,
            n.as_ptr(),
            0,
            REG_SZ,
            v.as_ptr().cast::<u8>(),
            (v.len() * 2) as u32,
        )
    };
    if rc == 0 {
        Ok(())
    } else {
        Err(format!("RegSetValueExW({name}) falhou ({rc})"))
    }
}

fn register_aumid(icon_png: &[u8]) -> Result<(), String> {
    let base = std::env::var("LOCALAPPDATA")
        .ok()
        .filter(|s| !s.is_empty())
        .ok_or("sem LOCALAPPDATA")?;
    let dir = PathBuf::from(base).join("Autoclick");
    std::fs::create_dir_all(&dir).map_err(|e| format!("criar pasta ícone: {e}"))?;
    let icon_path = dir.join("icone-aviso.png");
    if !icon_png.is_empty() {
        let same =
            matches!(std::fs::metadata(&icon_path), Ok(m) if m.len() == icon_png.len() as u64);
        if !same {
            std::fs::write(&icon_path, icon_png).map_err(|e| format!("gravar ícone: {e}"))?;
        }
    }

    let subkey = wide(&format!("Software\\Classes\\AppUserModelId\\{AUMID}"));
    let mut key: HKEY = std::ptr::null_mut();
    // SAFETY: `key` is closed right below.
    let rc = unsafe {
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            subkey.as_ptr(),
            0,
            std::ptr::null(),
            REG_OPTION_NON_VOLATILE,
            KEY_WRITE,
            std::ptr::null(),
            &raw mut key,
            std::ptr::null_mut(),
        )
    };
    if rc != 0 {
        return Err(format!("RegCreateKeyExW falhou ({rc})"));
    }
    let res = set_reg_sz(key, "DisplayName", APP_NAME)
        .and_then(|()| set_reg_sz(key, "IconUri", &icon_path.display().to_string()));
    // SAFETY: `key` was opened above.
    unsafe { RegCloseKey(key) };
    res
}

fn show_toast(icon_png: &[u8], title: &str, body: &str) -> Result<(), String> {
    static REG: OnceLock<Result<(), String>> = OnceLock::new();
    REG.get_or_init(|| register_aumid(icon_png)).clone()?;

    // SAFETY: Initialize WinRT multithreaded apartment on this worker thread.
    unsafe {
        let _ = RoInitialize(RO_INIT_MULTITHREADED);
    }
    let xml = format!(
        "<toast><visual><binding template=\"ToastGeneric\"><text>{}</text><text>{}</text></binding></visual></toast>",
        escape_xml(title),
        escape_xml(body)
    );
    let doc = XmlDocument::new().map_err(|e| win_err(&e))?;
    doc.LoadXml(&HSTRING::from(xml.as_str()))
        .map_err(|e| win_err(&e))?;
    let toast = ToastNotification::CreateToastNotification(&doc).map_err(|e| win_err(&e))?;
    let notifier = ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(AUMID))
        .map_err(|e| win_err(&e))?;
    notifier.Show(&toast).map_err(|e| win_err(&e))
}

pub fn notify(icon_png: &'static [u8], title: &str, body: &str) {
    let t = title.to_string();
    let b = body.to_string();
    let _ = std::thread::Builder::new()
        .name("autoclick-toast".into())
        .spawn(move || {
            let _ = show_toast(icon_png, &t, &b);
        });
}
