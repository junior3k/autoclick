//! Avisos para o usuário fora da janela do programa: balão do Windows e webhook.
//! Tudo roda em segundo plano e nunca derruba o programa.

use crate::rede;
use autoclick_core::botoes::base64;
use autoclick_core::robustez::{pedido_webhook, sem_segredo};
use std::os::windows::process::CommandExt;
use std::process::{Command, Stdio};

const SEM_JANELA: u32 = 0x0800_0000;

fn aspas(t: &str) -> String {
    t.replace('\'', "''").replace(['\r', '\n'], " ")
}

/// Balão de notificação do Windows (PowerShell escondido, sem janela de console).
pub fn notificar(titulo: &str, texto: &str) -> Result<(), String> {
    let script = format!(
        "Add-Type -AssemblyName System.Windows.Forms; Add-Type -AssemblyName System.Drawing; \
         $n = New-Object System.Windows.Forms.NotifyIcon; $n.Icon = [System.Drawing.SystemIcons]::Information; \
         $n.Visible = $true; $n.BalloonTipTitle = '{}'; $n.BalloonTipText = '{}'; $n.ShowBalloonTip(8000); \
         Start-Sleep -Seconds 9; $n.Dispose()",
        aspas(titulo),
        aspas(texto)
    );
    let utf16: Vec<u8> = script.encode_utf16().flat_map(u16::to_le_bytes).collect();
    let codificado = base64(&utf16);
    let mut filho = Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-WindowStyle", "Hidden", "-EncodedCommand", codificado.as_str()])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(SEM_JANELA)
        .spawn()
        .map_err(|e| format!("não consegui abrir o aviso do Windows ({e})"))?;
    std::thread::spawn(move || {
        let _ = filho.wait();
    });
    Ok(())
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
