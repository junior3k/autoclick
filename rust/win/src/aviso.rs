//! Avisos para o usuário fora da janela do programa: balão do Windows e webhook.
//! Tudo roda em segundo plano e nunca derruba o programa.

use crate::rede;
use autoclick_core::robustez::{pedido_webhook, sem_segredo};
use std::path::PathBuf;
use std::sync::OnceLock;
use windows::core::HSTRING;
use windows::Data::Xml::Dom::XmlDocument;
use windows::UI::Notifications::{ToastNotification, ToastNotificationManager};
use windows::Win32::System::WinRT::{RoInitialize, RO_INIT_MULTITHREADED};
use windows_sys::Win32::System::Registry::{RegCloseKey, RegCreateKeyExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER, KEY_WRITE, REG_OPTION_NON_VOLATILE, REG_SZ};

/// Identidade do programa para o Windows: o aviso sai com este nome e este ícone (e não como "Windows PowerShell").
const AUMID: &str = "Autoclick.Inteligente";
const NOME_NO_AVISO: &str = "Autoclick inteligente";
static ICONE_PNG: &[u8] = include_bytes!("../../app/icons/icon.png");

fn erro(e: &windows::core::Error) -> String {
    format!("{} (0x{:08X})", e.message().trim(), e.code().0 as u32)
}

fn larga(t: &str) -> Vec<u16> {
    t.encode_utf16().chain(std::iter::once(0)).collect()
}

fn escapar_xml(t: &str) -> String {
    t.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&apos;")
}

fn definir_texto(chave: HKEY, nome: &str, valor: &str) -> Result<(), String> {
    let n = larga(nome);
    let v = larga(valor);
    // SAFETY: ponteiros válidos durante a chamada; o tamanho é o do buffer UTF-16 (com o terminador) em bytes.
    let r = unsafe { RegSetValueExW(chave, n.as_ptr(), 0, REG_SZ, v.as_ptr().cast::<u8>(), (v.len() * 2) as u32) };
    if r == 0 {
        Ok(())
    } else {
        Err(format!("não consegui gravar {nome} no registro (código {r})"))
    }
}

/// Grava o ícone numa pasta do usuário e registra o nome e o ícone do programa (só na chave do usuário, sem administrador).
fn registrar_identidade() -> Result<(), String> {
    let base = std::env::var("LOCALAPPDATA").ok().filter(|s| !s.is_empty()).ok_or("sem LOCALAPPDATA")?;
    let pasta = PathBuf::from(base).join("Autoclick");
    std::fs::create_dir_all(&pasta).map_err(|e| format!("não consegui criar a pasta do ícone ({e})"))?;
    let icone = pasta.join("icone-aviso.png");
    let ja_esta = matches!(std::fs::metadata(&icone), Ok(m) if m.len() == ICONE_PNG.len() as u64);
    if !ja_esta {
        std::fs::write(&icone, ICONE_PNG).map_err(|e| format!("não consegui gravar o ícone ({e})"))?;
    }
    let caminho = larga(&format!("Software\\Classes\\AppUserModelId\\{AUMID}"));
    let mut chave: HKEY = std::ptr::null_mut();
    // SAFETY: ponteiros válidos; a chave aberta é fechada logo abaixo.
    let r = unsafe { RegCreateKeyExW(HKEY_CURRENT_USER, caminho.as_ptr(), 0, std::ptr::null(), REG_OPTION_NON_VOLATILE, KEY_WRITE, std::ptr::null(), &mut chave, std::ptr::null_mut()) };
    if r != 0 {
        return Err(format!("não consegui registrar o programa para os avisos (código {r})"));
    }
    let res = definir_texto(chave, "DisplayName", NOME_NO_AVISO).and_then(|()| definir_texto(chave, "IconUri", &icone.display().to_string()));
    // SAFETY: `chave` foi aberta acima.
    unsafe { RegCloseKey(chave) };
    res
}

fn mostrar(titulo: &str, texto: &str) -> Result<(), String> {
    static REGISTRO: OnceLock<Result<(), String>> = OnceLock::new();
    REGISTRO.get_or_init(registrar_identidade).clone()?;
    // SAFETY: inicializa o WinRT nesta thread; se já estiver inicializado, o erro é ignorado.
    unsafe {
        let _ = RoInitialize(RO_INIT_MULTITHREADED);
    }
    let xml = format!(
        "<toast><visual><binding template=\"ToastGeneric\"><text>{}</text><text>{}</text></binding></visual></toast>",
        escapar_xml(titulo),
        escapar_xml(texto)
    );
    let doc = XmlDocument::new().map_err(|e| erro(&e))?;
    doc.LoadXml(&HSTRING::from(xml.as_str())).map_err(|e| erro(&e))?;
    let aviso = ToastNotification::CreateToastNotification(&doc).map_err(|e| erro(&e))?;
    let emissor = ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(AUMID)).map_err(|e| erro(&e))?;
    emissor.Show(&aviso).map_err(|e| erro(&e))
}

/// Aviso do Windows (notificação nativa, com o nome e o ícone do programa; sem PowerShell).
pub fn notificar(titulo: &str, texto: &str) -> Result<(), String> {
    let (t, x) = (titulo.to_string(), texto.to_string());
    match std::thread::spawn(move || mostrar(&t, &x)).join() {
        Ok(r) => r,
        Err(_) => Err("o aviso do Windows falhou".into()),
    }
}

/// Envia o aviso para o webhook (Discord/URL ou Telegram). Bloqueia até 8 s; chame de uma thread.
/// A mensagem de erro nunca traz a URL nem o token.
pub fn webhook(destino: &str, titulo: &str, texto: &str) -> Result<String, String> {
    let p = pedido_webhook(destino, titulo, texto)?;
    match rede::enviar_json(&p.url, &p.corpo, 8000) {
        Ok(c) if (200..300).contains(&c) => Ok(format!("HTTP {c}")),
        Ok(c) => Err(format!("HTTP {c}")),
        Err(e) => Err(sem_segredo(&e, destino)),
    }
}
