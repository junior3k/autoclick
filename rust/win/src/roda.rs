//! Escuta a roda do mouse (scroll) durante a gravação, com um gancho de mouse de baixo nível.
//!
//! O gancho só existe enquanto a gravação roda e só LÊ: devolve o evento ao Windows sem mexer nele,
//! então o jogo continua recebendo o scroll normalmente. Ele vive numa thread própria com a fila de
//! mensagens que o Windows exige; a gravação consulta os giros acumulados com [`Roda::varrer`].

use std::sync::{mpsc, Mutex};
use windows_sys::Win32::Foundation::{LPARAM, WPARAM};
use windows_sys::Win32::System::Threading::GetCurrentThreadId;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, GetMessageW, PostThreadMessageW, SetWindowsHookExW, UnhookWindowsHookEx, MSG, MSLLHOOKSTRUCT,
    WH_MOUSE_LL, WM_MOUSEWHEEL, WM_QUIT,
};

/// Giros ainda não lidos: `(passos, x, y)`. Um passo = um "clique" da roda (120 unidades).
static PENDENTES: Mutex<Vec<(i64, i64, i64)>> = Mutex::new(Vec::new());

/// Pedaços de giro menores que um passo (roda de precisão) vão somando até fechar um passo.
static RESTO: Mutex<i64> = Mutex::new(0);

fn registrar(delta: i64, x: i64, y: i64) {
    let Ok(mut resto) = RESTO.lock() else { return };
    *resto += delta;
    let passos = *resto / 120;
    *resto -= passos * 120;
    if passos != 0 {
        if let Ok(mut v) = PENDENTES.lock() {
            if v.len() < 10_000 {
                v.push((passos, x, y));
            }
        }
    }
}

unsafe extern "system" fn ao_mouse(codigo: i32, wparam: WPARAM, lparam: LPARAM) -> isize {
    if codigo >= 0 && wparam as u32 == WM_MOUSEWHEEL && lparam != 0 {
        let info = &*(lparam as *const MSLLHOOKSTRUCT);
        let delta = (info.mouseData >> 16) as u16 as i16 as i64;
        registrar(delta, info.pt.x as i64, info.pt.y as i64);
    }
    CallNextHookEx(std::ptr::null_mut(), codigo, wparam, lparam)
}

/// Gancho ativo. Soltar (ou chamar `parar`) remove o gancho e encerra a thread.
pub struct Roda {
    thread_id: u32,
    fio: Option<std::thread::JoinHandle<()>>,
}

impl Roda {
    /// Liga a escuta. `None` se o Windows não deixou instalar o gancho.
    pub fn ligar() -> Option<Roda> {
        if let Ok(mut v) = PENDENTES.lock() {
            v.clear();
        }
        if let Ok(mut r) = RESTO.lock() {
            *r = 0;
        }
        let (tx, rx) = mpsc::channel::<Option<u32>>();
        let fio = std::thread::spawn(move || unsafe {
            let gancho = SetWindowsHookExW(WH_MOUSE_LL, Some(ao_mouse), std::ptr::null_mut(), 0);
            if gancho.is_null() {
                let _ = tx.send(None);
                return;
            }
            let _ = tx.send(Some(GetCurrentThreadId()));
            let mut msg: MSG = std::mem::zeroed();
            while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {}
            UnhookWindowsHookEx(gancho);
        });
        match rx.recv_timeout(std::time::Duration::from_secs(2)) {
            Ok(Some(thread_id)) => Some(Roda { thread_id, fio: Some(fio) }),
            _ => None,
        }
    }

    /// Giros desde a última chamada: `(passos, x, y)`, passos > 0 = para cima.
    pub fn varrer(&self) -> Vec<(i64, i64, i64)> {
        PENDENTES.lock().map(|mut v| std::mem::take(&mut *v)).unwrap_or_default()
    }
}

impl Drop for Roda {
    fn drop(&mut self) {
        unsafe { PostThreadMessageW(self.thread_id, WM_QUIT, 0, 0) };
        if let Some(f) = self.fio.take() {
            let _ = f.join();
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn junta_giros_pequenos_ate_fechar_um_passo() {
        if let Ok(mut r) = RESTO.lock() {
            *r = 0;
        }
        PENDENTES.lock().unwrap().clear();
        registrar(60, 1, 2);
        assert!(PENDENTES.lock().unwrap().is_empty());
        registrar(60, 1, 2);
        registrar(-240, 3, 4);
        let v = PENDENTES.lock().unwrap().clone();
        assert_eq!(v, vec![(1, 1, 2), (-2, 3, 4)]);
    }
}
