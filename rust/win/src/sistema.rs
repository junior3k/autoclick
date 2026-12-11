//! Chamadas reais ao Windows. Tudo aqui é `unsafe` por baixo, mas a interface é segura.
//! Porta de `windows.py` (mesmos critérios de busca de janela, mesmo SendInput).

use crate::teclas::estendida;
use crate::trajeto::{absoluta, pontos_suaves};
use std::time::Duration;
use windows_sys::Win32::Foundation::{HWND, LPARAM, POINT, RECT};
use windows_sys::Win32::Graphics::Gdi::ClientToScreen;
use windows_sys::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_FILENAME, SND_MEMORY, SND_NODEFAULT};
use windows_sys::Win32::System::Console::GetConsoleWindow;
use windows_sys::Win32::Foundation::CloseHandle;
use windows_sys::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId, OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION};
use autoclick_core::alvo::{nome_do_programa, Alvo};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, MapVirtualKeyW, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBDINPUT,
    KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, KEYEVENTF_SCANCODE, MOUSEEVENTF_ABSOLUTE, MOUSEEVENTF_LEFTDOWN,
    MOUSEEVENTF_LEFTUP, MOUSEEVENTF_MOVE, MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP, MOUSEEVENTF_VIRTUALDESK, MOUSEEVENTF_WHEEL,
    MOUSEINPUT,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetAncestor, GetClientRect, GetCursorPos, GetForegroundWindow, GetSystemMetrics,
    GetWindowLongW, GetWindowTextW, GetWindowThreadProcessId, GWL_EXSTYLE, WS_EX_TOOLWINDOW, IsIconic, IsWindowVisible, SetForegroundWindow, ShowWindow,
    WindowFromPoint, GA_ROOT, SM_CXSCREEN, SM_CXVIRTUALSCREEN, SM_CYSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN,
    SM_YVIRTUALSCREEN, SW_RESTORE,
};

pub type Regiao = (i64, i64, i64, i64);
/// Identificador de janela (o número do HWND); evita expor ponteiros crus na interface pública.
pub type Janela = isize;

// --------------------------------------------------------------------------- //
// Cursor e tela
// --------------------------------------------------------------------------- //
pub fn posicao() -> (i64, i64) {
    let mut p = POINT { x: 0, y: 0 };
    unsafe { GetCursorPos(&mut p) };
    (p.x as i64, p.y as i64)
}

/// (x, y, largura, altura) da área virtual (todos os monitores).
pub fn limites_tela() -> (i64, i64, i64, i64) {
    unsafe {
        (
            GetSystemMetrics(SM_XVIRTUALSCREEN) as i64,
            GetSystemMetrics(SM_YVIRTUALSCREEN) as i64,
            GetSystemMetrics(SM_CXVIRTUALSCREEN) as i64,
            GetSystemMetrics(SM_CYVIRTUALSCREEN) as i64,
        )
    }
}

/// Largura e altura do monitor principal.
pub fn tamanho_tela() -> (i64, i64) {
    unsafe { (GetSystemMetrics(SM_CXSCREEN) as i64, GetSystemMetrics(SM_CYSCREEN) as i64) }
}

/// Mouse no canto superior esquerdo: pedido de parar.
pub fn no_canto() -> bool {
    let (x, y) = posicao();
    x <= 1 && y <= 1
}

// --------------------------------------------------------------------------- //
// Mouse e teclado de verdade
// --------------------------------------------------------------------------- //
fn enviar(entrada: INPUT) {
    unsafe { SendInput(1, &entrada, std::mem::size_of::<INPUT>() as i32) };
}

fn mouse_flags(dx: i32, dy: i32, flags: u32) {
    enviar(INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 { mi: MOUSEINPUT { dx, dy, mouseData: 0, dwFlags: flags, time: 0, dwExtraInfo: 0 } },
    });
}

/// Aperta ou solta o botão esquerdo/direito.
pub fn botao(direito: bool, baixo: bool) {
    let f = match (direito, baixo) {
        (false, true) => MOUSEEVENTF_LEFTDOWN,
        (false, false) => MOUSEEVENTF_LEFTUP,
        (true, true) => MOUSEEVENTF_RIGHTDOWN,
        (true, false) => MOUSEEVENTF_RIGHTUP,
    };
    mouse_flags(0, 0, f);
}

/// Gira a roda do mouse um passo (120 unidades): `lado` > 0 = para cima, < 0 = para baixo.
pub fn roda(lado: i64) {
    let delta: i32 = if lado >= 0 { 120 } else { -120 };
    enviar(INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 { mi: MOUSEINPUT { dx: 0, dy: 0, mouseData: delta as u32, dwFlags: MOUSEEVENTF_WHEEL, time: 0, dwExtraInfo: 0 } },
    });
}

/// Move o cursor com um evento de mouse real (o jogo vê o hover).
pub fn mover_real(px: i64, py: i64) {
    let (vx, vy, vw, vh) = limites_tela();
    mouse_flags(
        absoluta(px, vx, vw) as i32,
        absoluta(py, vy, vh) as i32,
        MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK,
    );
}

/// Como `mover_real`, mas confere onde o cursor parou e corrige a diferença (até 3 vezes). Serve para o
/// ponto final do clique: se o Windows arredondou para um pixel vizinho, ele é ajustado antes de clicar.
/// Se o cursor está preso (jogo com ClipCursor) a correção desiste sozinha.
pub fn mover_exato(px: i64, py: i64) {
    let (mut ax, mut ay) = (0i64, 0i64);
    for _ in 0..3 {
        mover_real(px + ax, py + ay);
        std::thread::sleep(Duration::from_millis(3));
        let (cx, cy) = posicao();
        if (cx, cy) == (px, py) {
            return;
        }
        ax += px - cx;
        ay += py - cy;
        if ax.abs() > 3 || ay.abs() > 3 {
            return; // não é arredondamento: o cursor está sendo segurado por outro programa
        }
    }
}

/// Trajetória curta com vários eventos reais. `parar` é consultado a cada passo.
pub fn mover_suave(px: i64, py: i64, duracao: f64, passos: i64, parar: &mut dyn FnMut() -> bool) {
    let de = posicao();
    let passos = passos.max(1);
    for (x, y) in pontos_suaves(de, (px, py), passos) {
        if parar() {
            return;
        }
        mover_real(x, y);
        std::thread::sleep(Duration::from_secs_f64((duracao / passos as f64).max(0.0)));
    }
    mover_exato(px, py);
}

/// Aperta ou solta uma tecla com código de varredura (o que os jogos costumam ler).
pub fn tecla(vk: i64, baixo: bool) {
    let scan = unsafe { MapVirtualKeyW(vk as u32, 0) };
    let mut flags = if baixo { 0 } else { KEYEVENTF_KEYUP };
    if estendida(vk) {
        flags |= KEYEVENTF_EXTENDEDKEY;
    }
    let mut wvk = vk as u16;
    if scan != 0 {
        flags |= KEYEVENTF_SCANCODE;
        wvk = 0;
    }
    enviar(INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: wvk, wScan: scan as u16, dwFlags: flags, time: 0, dwExtraInfo: 0 } },
    });
}

/// Estado físico da tecla agora (inclui botões do mouse: 0x01 e 0x02).
pub fn tecla_pressionada(vk: i64) -> bool {
    (unsafe { GetAsyncKeyState(vk as i32) } as u16) & 0x8000 != 0
}

// --------------------------------------------------------------------------- //
// Janelas
// --------------------------------------------------------------------------- //
fn titulo_de(h: HWND) -> String {
    let mut buf = [0u16; 512];
    let n = unsafe { GetWindowTextW(h, buf.as_mut_ptr(), buf.len() as i32) };
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

fn raiz(h: HWND) -> HWND {
    let r = unsafe { GetAncestor(h, GA_ROOT) };
    if r.is_null() { h } else { r }
}

/// A janela do próprio AutoClick nunca é a do jogo.
pub fn janela_propria(titulo: &str) -> bool {
    titulo.trim().to_lowercase().starts_with("autoclick inteligente")
}

pub fn titulo_sob_ponto(x: i64, y: i64) -> Option<String> {
    let h = unsafe { WindowFromPoint(POINT { x: x as i32, y: y as i32 }) };
    if h.is_null() {
        return None;
    }
    let t = titulo_de(raiz(h));
    if t.is_empty() || janela_propria(&t) { None } else { Some(t) }
}

pub fn titulo_ativo() -> Option<String> {
    let h = unsafe { GetForegroundWindow() };
    if h.is_null() {
        return None;
    }
    Some(titulo_de(raiz(h))).filter(|t| !t.is_empty())
}

/// Área CLIENTE (sem bordas) em coordenadas de tela; `None` se minimizada ou sem tamanho.
pub fn retangulo_janela(janela: Janela) -> Option<Regiao> {
    let h = janela as HWND;
    unsafe {
        if IsIconic(h) != 0 {
            return None;
        }
        let mut r = RECT { left: 0, top: 0, right: 0, bottom: 0 };
        if GetClientRect(h, &mut r) == 0 {
            return None;
        }
        let (w, alt) = ((r.right - r.left) as i64, (r.bottom - r.top) as i64);
        if w <= 0 || alt <= 0 {
            return None;
        }
        let mut p = POINT { x: 0, y: 0 };
        ClientToScreen(h, &mut p);
        Some((p.x as i64, p.y as i64, w, alt))
    }
}

struct Busca {
    alvo: String,
    programa: Option<String>,
    frente: HWND,
    console: HWND,
    achados: Vec<(i32, i64, isize)>,
}

/// Nome do programa (.exe, minúsculas) dono da janela; vazio se o Windows não deixa ler.
fn programa_de(h: HWND) -> String {
    unsafe {
        let mut pid = 0u32;
        GetWindowThreadProcessId(h, &mut pid);
        if pid == 0 {
            return String::new();
        }
        let proc = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if proc.is_null() {
            return String::new();
        }
        let mut buf = [0u16; 1024];
        let mut n = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(proc, 0, buf.as_mut_ptr(), &mut n);
        CloseHandle(proc);
        if ok == 0 {
            return String::new();
        }
        nome_do_programa(&String::from_utf16_lossy(&buf[..n as usize]))
    }
}

unsafe extern "system" fn ao_enumerar(h: HWND, lp: LPARAM) -> i32 {
    let b = &mut *(lp as *mut Busca);
    if IsWindowVisible(h) == 0 || h == b.console {
        return 1;
    }
    let titulo = titulo_de(h);
    let t = titulo.to_lowercase();
    if t.is_empty() {
        return 1;
    }
    let prio = match &b.programa {
        Some(p) => {
            // Pelo programa: o título não importa (ele muda); a janela da frente vence, depois a maior.
            if janela_propria(&titulo) || programa_de(h) != *p {
                return 1;
            }
            if h == b.frente { 0 } else { 1 }
        }
        None => {
            if !t.contains(&b.alvo) {
                return 1;
            }
            if t == b.alvo { 0 } else if t.starts_with(&b.alvo) { 1 } else { 2 }
        }
    };
    let area = retangulo_janela(h as Janela).map_or(0, |r| r.2 * r.3);
    b.achados.push((prio, -area, h as isize));
    1
}

/// Janela visível do alvo escolhido: um título (parte dele, sem diferenciar maiúsculas; prefere igual >
/// começa com > contém, e a maior) ou um programa (`exe:chrome.exe`; prefere a da frente, depois a maior).
/// Ignora o próprio console.
pub fn achar_janela(alvo: &str) -> Option<Janela> {
    if alvo.trim().is_empty() {
        return None;
    }
    let programa = match Alvo::de(alvo) {
        Alvo::Programa(p) => Some(nome_do_programa(p)),
        Alvo::Titulo(_) => None,
    };
    let frente = unsafe { GetForegroundWindow() };
    let mut b = Busca { alvo: alvo.trim().to_lowercase(), programa, frente: if frente.is_null() { frente } else { raiz(frente) }, console: unsafe { GetConsoleWindow() }, achados: vec![] };
    unsafe { EnumWindows(Some(ao_enumerar), &mut b as *mut Busca as LPARAM) };
    b.achados.into_iter().min().map(|(_, _, h)| h)
}

pub fn rect_da_janela(titulo: &str) -> Option<Regiao> {
    achar_janela(titulo).and_then(retangulo_janela)
}

pub fn janela_ativa(alvo: &str) -> bool {
    let h = unsafe { GetForegroundWindow() };
    if h.is_null() {
        return false;
    }
    let h = raiz(h);
    match Alvo::de(alvo) {
        Alvo::Programa(p) => !janela_propria(&titulo_de(h)) && programa_de(h) == nome_do_programa(p),
        Alvo::Titulo(t) => titulo_de(h).to_lowercase().contains(&t.to_lowercase()),
    }
}

/// Uma janela aberta, para a pessoa escolher em "Escolher janela".
pub struct JanelaAberta {
    pub titulo: String,
    pub programa: String,
    pub ativa: bool,
}

unsafe extern "system" fn ao_listar(h: HWND, lp: LPARAM) -> i32 {
    let v = &mut *(lp as *mut (Vec<JanelaAberta>, HWND));
    if IsWindowVisible(h) == 0 || GetWindowLongW(h, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW != 0 {
        return 1;
    }
    let titulo = titulo_de(h);
    if titulo.trim().is_empty() || janela_propria(&titulo) || titulo == "Program Manager" {
        return 1;
    }
    let programa = programa_de(h);
    if programa.is_empty() {
        return 1;
    }
    let ativa = h == v.1;
    v.0.push(JanelaAberta { titulo, programa, ativa });
    1
}

/// Janelas abertas agora (as que a pessoa enxerga na barra de tarefas), a ativa primeiro.
pub fn listar_janelas() -> Vec<JanelaAberta> {
    let frente = unsafe { GetForegroundWindow() };
    let mut dados: (Vec<JanelaAberta>, HWND) = (vec![], if frente.is_null() { frente } else { raiz(frente) });
    unsafe { EnumWindows(Some(ao_listar), &mut dados as *mut (Vec<JanelaAberta>, HWND) as LPARAM) };
    let mut v = dados.0;
    v.sort_by_key(|j| !j.ativa);
    v
}

/// Traz a janela para o primeiro plano; `true` se ficou em foco.
pub fn focar(janela: Janela) -> bool {
    let h = janela as HWND;
    unsafe {
        let atual = GetForegroundWindow();
        if atual == h {
            return true;
        }
        // O Windows só deixa trazer uma janela para frente se anexarmos a thread da atual.
        let tid_atual = if atual.is_null() { 0 } else { GetWindowThreadProcessId(atual, std::ptr::null_mut()) };
        let tid_nosso = GetCurrentThreadId();
        let anexado = tid_atual != 0 && tid_atual != tid_nosso && AttachThreadInput(tid_atual, tid_nosso, 1) != 0;
        if IsIconic(h) != 0 {
            ShowWindow(h, SW_RESTORE);
        }
        SetForegroundWindow(h);
        if anexado {
            AttachThreadInput(tid_atual, tid_nosso, 0);
        }
        std::thread::sleep(Duration::from_millis(200));
        GetForegroundWindow() == h
    }
}

/// Traz para frente a janela que está sob o ponto.
pub fn focar_sob_ponto(x: i64, y: i64) -> bool {
    let h = unsafe { WindowFromPoint(POINT { x: x as i32, y: y as i32 }) };
    !h.is_null() && focar(raiz(h) as Janela)
}

// --------------------------------------------------------------------------- //
// Sistema e hora
// --------------------------------------------------------------------------- //
/// DPI do sistema (96 se não souber).
pub fn dpi() -> i64 {
    let d = unsafe { windows_sys::Win32::UI::HiDpi::GetDpiForSystem() };
    if d == 0 { 96 } else { d as i64 }
}

/// Data e hora local em ISO, sem fração.
pub fn agora_iso() -> String {
    use windows_sys::Win32::System::SystemInformation::GetLocalTime;
    let mut t = unsafe { std::mem::zeroed() };
    unsafe { GetLocalTime(&mut t) };
    format!("{:04}-{:02}-{:02}T{:02}:{:02}:{:02}", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond)
}

// --------------------------------------------------------------------------- //
// Som
// --------------------------------------------------------------------------- //
static SOM_BUFFER: std::sync::Mutex<Option<Vec<u8>>> = std::sync::Mutex::new(None);

/// Toca um WAV em memória sem bloquear (um som novo interrompe o anterior antes de trocar o buffer).
pub fn tocar_wav_memoria(wav: Vec<u8>) {
    let mut guarda = match SOM_BUFFER.lock() {
        Ok(g) => g,
        Err(p) => p.into_inner(),
    };
    // SAFETY: interrompemos qualquer reprodução anterior antes de substituir `SOM_BUFFER` e mantemos o `Vec<u8>` vivo até a próxima chamada.
    unsafe {
        PlaySoundW(std::ptr::null(), std::ptr::null_mut(), 0);
        *guarda = Some(wav);
        if let Some(ref dados) = *guarda {
            PlaySoundW(dados.as_ptr() as *const u16, std::ptr::null_mut(), SND_MEMORY | SND_ASYNC | SND_NODEFAULT);
        }
    }
}

/// Toca um arquivo .wav sem travar (um som novo corta o anterior).
pub fn tocar_wav(arquivo: &std::path::Path) {
    use std::os::windows::ffi::OsStrExt;
    let mut caminho: Vec<u16> = arquivo.as_os_str().encode_wide().collect();
    caminho.push(0);
    // SAFETY: `caminho` termina em zero e vive até o fim da chamada; hmod pode ser nulo com SND_FILENAME.
    unsafe {
        PlaySoundW(caminho.as_ptr(), std::ptr::null_mut(), SND_FILENAME | SND_ASYNC | SND_NODEFAULT);
    }
}

/// Espera o usuário montar um atalho (até `segundos`): segura Ctrl/Alt/Shift e aperta a tecla final, ou
/// aperta só uma tecla. `ao_vivo` recebe o texto parcial ("Ctrl+Alt") a cada mudança. Devolve o atalho
/// pronto; `None` se apertou Esc ou o tempo acabou. Teclas já seguradas no início são ignoradas.
pub fn capturar_atalho(segundos: u64, ao_vivo: &mut dyn FnMut(&str)) -> Option<String> {
    use crate::teclas::{texto_do_atalho, vks_capturaveis};
    let vks = vks_capturaveis();
    let mut seguradas: Vec<i64> = vks.iter().copied().filter(|&v| tecla_pressionada(v)).collect();
    let fim = std::time::Instant::now() + std::time::Duration::from_secs(segundos);
    let mut mostrado = String::new();
    while std::time::Instant::now() < fim {
        if tecla_pressionada(0x1B) {
            return None;
        }
        let (c, a, sh) = (tecla_pressionada(0x11), tecla_pressionada(0x12), tecla_pressionada(0x10));
        seguradas.retain(|&v| tecla_pressionada(v));
        let final_ = vks.iter().find(|&&v| tecla_pressionada(v) && !seguradas.contains(&v)).copied().unwrap_or(0);
        let texto = texto_do_atalho(c, a, sh, final_);
        if final_ != 0 {
            return Some(texto);
        }
        if texto != mostrado {
            ao_vivo(&texto);
            mostrado = texto;
        }
        std::thread::sleep(std::time::Duration::from_millis(15));
    }
    None
}
