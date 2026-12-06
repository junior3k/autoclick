//! Download pelo WinHTTP (o próprio Windows cuida de TLS, certificados e proxy: sem bibliotecas).
//!
//! Para funcionar em PCs de cliente (Windows 10 antigo, proxy da empresa, antivírus): força TLS 1.2/1.3,
//! tenta o proxy detectado, depois o proxy configurado à mão no Windows e por fim a conexão direta,
//! responde ao pedido de login do proxy (407) com as credenciais do usuário e guarda o motivo REAL de cada
//! falha (código do WinHTTP) num registro que o app mostra no "diagnóstico".

use autoclick_core::atualizacao::partes_da_url;
use std::ffi::c_void;
use std::ptr::{null, null_mut};
use std::sync::{Mutex, OnceLock};
use std::time::Instant;
use windows_sys::Win32::Foundation::GetLastError;
use windows_sys::Win32::Networking::WinHttp::{
    WinHttpCloseHandle, WinHttpConnect, WinHttpGetIEProxyConfigForCurrentUser, WinHttpOpen, WinHttpOpenRequest, WinHttpQueryDataAvailable,
    WinHttpQueryHeaders, WinHttpReadData, WinHttpReceiveResponse, WinHttpSendRequest, WinHttpSetCredentials, WinHttpSetOption, WinHttpSetTimeouts,
    WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_CURRENT_USER_IE_PROXY_CONFIG, WINHTTP_FLAG_SECURE, WINHTTP_QUERY_CONTENT_LENGTH,
    WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_QUERY_STATUS_CODE,
};

const ACESSO_SEM_PROXY: u32 = 1;
const ACESSO_PROXY_NOMEADO: u32 = 3;
const OPCAO_PROTOCOLOS_SEGUROS: u32 = 84;
const TLS_1_2: u32 = 0x0800;
const TLS_1_3: u32 = 0x2000;
const ALVO_PROXY: u32 = 1;
const ESQUEMA_NEGOCIAR: u32 = 0x10;

// --------------------------------------------------------------------------- //
// Registro (o app mostra e grava; nunca guarda endereços com senha)
// --------------------------------------------------------------------------- //
static REGISTRO: Mutex<Vec<String>> = Mutex::new(Vec::new());

fn inicio() -> &'static Instant {
    static I: OnceLock<Instant> = OnceLock::new();
    I.get_or_init(Instant::now)
}

/// Anota uma linha no registro de rede (guarda as últimas 200).
pub fn registrar(texto: &str) {
    let linha = format!("[{:>7.1}s] {texto}", inicio().elapsed().as_secs_f64());
    if let Ok(mut r) = REGISTRO.lock() {
        r.push(linha);
        let excesso = r.len().saturating_sub(200);
        r.drain(..excesso);
    }
}

/// Linhas do registro, da mais antiga para a mais nova.
pub fn registro() -> Vec<String> {
    REGISTRO.lock().map(|r| r.clone()).unwrap_or_default()
}

fn descrever(codigo: u32) -> &'static str {
    match codigo {
        12002 => "tempo esgotado (a internet está lenta ou algo bloqueia a conexão)",
        12007 => "não achei o endereço do servidor (DNS ou sem internet)",
        12029 => "conexão recusada ou bloqueada (firewall, antivírus ou proxy)",
        12030 | 12152 => "a conexão foi encerrada no meio",
        12037 => "certificado do servidor vencido (confira a data e a hora do Windows)",
        12038 => "o certificado do servidor não é do endereço pedido (proxy ou antivírus interceptando?)",
        12044 => "o servidor pediu um certificado de cliente",
        12045 => "certificado do servidor não confiável (raízes do Windows desatualizadas ou antivírus interceptando)",
        12057 => "não consegui conferir se o certificado foi revogado",
        12157 | 12175 => "falha de segurança TLS/SSL (Windows sem TLS 1.2, antivírus ou proxy interceptando)",
        12167 | 12178 | 12180 => "falha ao detectar o proxy automático",
        _ => "erro de rede",
    }
}

/// Texto + código do último erro do WinHTTP, também guardado no registro.
fn falha(contexto: &str) -> String {
    // SAFETY: só lê o código de erro da thread atual.
    let c = unsafe { GetLastError() };
    let t = format!("{contexto}: {} (código {c})", descrever(c));
    registrar(&t);
    t
}

fn erro_http(status: u32, url: &str) -> String {
    let github = url.contains("api.github.com");
    match status {
        403 | 429 if github => "o GitHub recusou a consulta (limite de consultas por hora desta internet; tente mais tarde ou em outra rede)".into(),
        403 => "o servidor negou o acesso (403)".into(),
        404 => "arquivo não encontrado no servidor (404)".into(),
        407 => "o proxy da rede exige login e não aceitou o usuário do Windows (407)".into(),
        500..=599 => format!("o servidor está com problema ({status}); tente mais tarde"),
        _ => format!("o servidor respondeu {status}"),
    }
}

// --------------------------------------------------------------------------- //
// WinHTTP
// --------------------------------------------------------------------------- //
struct Alca(*mut c_void);

impl Drop for Alca {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: a alça foi criada pelo WinHTTP e só é fechada aqui, uma vez.
            unsafe { WinHttpCloseHandle(self.0) };
        }
    }
}

fn largo(t: &str) -> Vec<u16> {
    t.encode_utf16().chain(std::iter::once(0)).collect()
}

fn numero_do_cabecalho(req: &Alca, qual: u32) -> Option<u32> {
    let (mut v, mut len) = (0u32, 4u32);
    // SAFETY: `v` e `len` vivem durante a chamada e `len` informa o tamanho certo (4 bytes).
    let ok = unsafe { WinHttpQueryHeaders(req.0, qual | WINHTTP_QUERY_FLAG_NUMBER, null(), &mut v as *mut u32 as *mut c_void, &mut len, null_mut()) };
    (ok != 0).then_some(v)
}

/// Lê (e joga fora) o corpo da resposta, para poder reenviar o pedido na mesma conexão.
fn drenar(req: &Alca) {
    let mut bloco = [0u8; 4096];
    for _ in 0..64 {
        let mut disponivel = 0u32;
        // SAFETY: `disponivel`, `bloco` e `lidos` vivem durante as chamadas; os tamanhos informados são os reais.
        unsafe {
            if WinHttpQueryDataAvailable(req.0, &mut disponivel) == 0 || disponivel == 0 {
                return;
            }
            let mut lidos = 0u32;
            if WinHttpReadData(req.0, bloco.as_mut_ptr() as *mut c_void, disponivel.min(bloco.len() as u32), &mut lidos) == 0 || lidos == 0 {
                return;
            }
        }
    }
}

/// Texto de um PWSTR terminado em zero (vazio se for nulo).
///
/// # Safety
/// `p` é nulo ou aponta para uma sequência UTF-16 terminada em zero.
unsafe fn texto_de(p: *const u16) -> String {
    if p.is_null() {
        return String::new();
    }
    let mut n = 0;
    while *p.add(n) != 0 {
        n += 1;
    }
    String::from_utf16_lossy(std::slice::from_raw_parts(p, n))
}

fn config_proxy_do_usuario() -> Option<WINHTTP_CURRENT_USER_IE_PROXY_CONFIG> {
    // SAFETY: a estrutura é preenchida pelo Windows; as strings dela não são liberadas aqui (vazam alguns bytes por
    // chamada, só quando a rede falha: irrelevante perto de complicar com GlobalFree).
    unsafe {
        let mut c: WINHTTP_CURRENT_USER_IE_PROXY_CONFIG = std::mem::zeroed();
        (WinHttpGetIEProxyConfigForCurrentUser(&mut c) != 0).then_some(c)
    }
}

/// Proxy digitado à mão nas Configurações do Windows (que o modo automático do WinHTTP não lê).
fn proxy_do_usuario() -> Option<Vec<u16>> {
    let c = config_proxy_do_usuario()?;
    // SAFETY: o Windows devolve nulo ou um texto UTF-16 terminado em zero.
    let t = unsafe { texto_de(c.lpszProxy) };
    (!t.trim().is_empty()).then(|| largo(t.trim()))
}

/// Resumo do proxy do Windows, para o diagnóstico.
pub fn descrever_proxy() -> String {
    let Some(c) = config_proxy_do_usuario() else { return "não consegui ler".into() };
    // SAFETY: igual a `proxy_do_usuario`.
    unsafe {
        let (pac, proxy) = (texto_de(c.lpszAutoConfigUrl), texto_de(c.lpszProxy));
        format!(
            "detectar automaticamente: {}; script (PAC): {}; proxy manual: {}",
            if c.fAutoDetect != 0 { "sim" } else { "não" },
            if pac.is_empty() { "nenhum" } else { pac.as_str() },
            if proxy.is_empty() { "nenhum" } else { proxy.as_str() }
        )
    }
}

enum Acesso {
    Automatico,
    Proxy(Vec<u16>),
    Direto,
}

impl Acesso {
    fn nome(&self) -> &'static str {
        match self {
            Acesso::Automatico => "proxy automático do Windows",
            Acesso::Proxy(_) => "proxy configurado no Windows",
            Acesso::Direto => "conexão direta",
        }
    }
}

struct Falha {
    texto: String,
    /// Falhou antes de haver resposta (vale tentar por outro caminho).
    rede: bool,
}

fn falha_de_rede(contexto: &str) -> Falha {
    Falha { texto: falha(contexto), rede: true }
}

fn tentar(url: &str, limite: u64, progresso: &mut dyn FnMut(u64, u64), cancelar: &dyn Fn() -> bool, acesso: &Acesso) -> Result<Vec<u8>, Falha> {
    let (https, host, porta, caminho) = partes_da_url(url).ok_or_else(|| Falha { texto: "endereço inválido".into(), rede: false })?;
    let agente = largo("Autoclick");
    // SAFETY (todo o bloco): todos os ponteiros apontam para buffers locais que vivem até o fim da função;
    // cada alça é fechada pelo `Drop` de `Alca`, na ordem inversa da criação.
    unsafe {
        let sessao = Alca(match acesso {
            Acesso::Automatico => WinHttpOpen(agente.as_ptr(), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, null(), null(), 0),
            Acesso::Proxy(p) => WinHttpOpen(agente.as_ptr(), ACESSO_PROXY_NOMEADO, p.as_ptr(), null(), 0),
            Acesso::Direto => WinHttpOpen(agente.as_ptr(), ACESSO_SEM_PROXY, null(), null(), 0),
        });
        if sessao.0.is_null() {
            return Err(falha_de_rede("não consegui iniciar a conexão"));
        }
        WinHttpSetTimeouts(sessao.0, 15_000, 15_000, 30_000, 30_000);
        if https {
            // TLS 1.2 e 1.3; em Windows sem TLS 1.3 o pedido é recusado e ficamos só com o 1.2.
            let mut protocolos: u32 = TLS_1_2 | TLS_1_3;
            if WinHttpSetOption(sessao.0, OPCAO_PROTOCOLOS_SEGUROS, &protocolos as *const u32 as *const c_void, 4) == 0 {
                protocolos = TLS_1_2;
                WinHttpSetOption(sessao.0, OPCAO_PROTOCOLOS_SEGUROS, &protocolos as *const u32 as *const c_void, 4);
            }
        }
        let servidor = largo(&host);
        let con = Alca(WinHttpConnect(sessao.0, servidor.as_ptr(), porta, 0));
        if con.0.is_null() {
            return Err(falha_de_rede("não consegui conectar ao servidor"));
        }
        let (verbo, obj) = (largo("GET"), largo(&caminho));
        let req = Alca(WinHttpOpenRequest(con.0, verbo.as_ptr(), obj.as_ptr(), null(), null(), null(), if https { WINHTTP_FLAG_SECURE } else { 0 }));
        if req.0.is_null() {
            return Err(falha_de_rede("não consegui preparar o pedido"));
        }
        let mut logins = 0;
        let status = loop {
            if WinHttpSendRequest(req.0, null(), 0, null(), 0, 0, 0) == 0 || WinHttpReceiveResponse(req.0, null_mut()) == 0 {
                return Err(falha_de_rede("sem resposta do servidor"));
            }
            let st = numero_do_cabecalho(&req, WINHTTP_QUERY_STATUS_CODE).unwrap_or(0);
            if st == 407 && logins < 2 {
                // Proxy da empresa pedindo login: responde com o usuário logado no Windows (Kerberos/NTLM).
                logins += 1;
                registrar("o proxy pediu login (407); respondendo com o usuário do Windows");
                drenar(&req);
                if WinHttpSetCredentials(req.0, ALVO_PROXY, ESQUEMA_NEGOCIAR, null(), null(), null_mut()) != 0 {
                    continue;
                }
            }
            break st;
        };
        if status != 200 {
            let t = erro_http(status, url);
            registrar(&format!("{t} [{}]", acesso.nome()));
            return Err(Falha { texto: t, rede: false });
        }
        let total = u64::from(numero_do_cabecalho(&req, WINHTTP_QUERY_CONTENT_LENGTH).unwrap_or(0));
        if total > limite {
            return Err(Falha { texto: "o arquivo é maior do que o permitido".into(), rede: false });
        }
        let mut dados: Vec<u8> = Vec::with_capacity(total.min(limite) as usize);
        let mut bloco = vec![0u8; 64 * 1024];
        loop {
            if cancelar() {
                return Err(Falha { texto: "Download cancelado.".into(), rede: false });
            }
            let mut disponivel = 0u32;
            if WinHttpQueryDataAvailable(req.0, &mut disponivel) == 0 {
                return Err(Falha { texto: falha("a conexão caiu durante o download"), rede: false });
            }
            if disponivel == 0 {
                break;
            }
            let pedir = disponivel.min(bloco.len() as u32);
            let mut lidos = 0u32;
            if WinHttpReadData(req.0, bloco.as_mut_ptr() as *mut c_void, pedir, &mut lidos) == 0 {
                return Err(Falha { texto: falha("a conexão caiu durante o download"), rede: false });
            }
            if lidos == 0 {
                break;
            }
            dados.extend_from_slice(&bloco[..lidos as usize]);
            if dados.len() as u64 > limite {
                return Err(Falha { texto: "o arquivo é maior do que o permitido".into(), rede: false });
            }
            progresso(dados.len() as u64, total);
        }
        Ok(dados)
    }
}

/// Baixa `url` (http ou https; redirecionamentos são seguidos) para a memória.
/// `limite` é o maior tamanho aceito; `progresso(feito, total)` é chamado a cada bloco (total 0 = desconhecido);
/// `cancelar()` verdadeiro interrompe. Se não houver resposta, tenta os outros caminhos de rede.
pub fn baixar(url: &str, limite: u64, progresso: &mut dyn FnMut(u64, u64), cancelar: &dyn Fn() -> bool) -> Result<Vec<u8>, String> {
    registrar(&format!("GET {}", url.split('?').next().unwrap_or(url)));
    let mut caminhos = vec![Acesso::Automatico];
    if let Some(p) = proxy_do_usuario() {
        caminhos.push(Acesso::Proxy(p));
    }
    caminhos.push(Acesso::Direto);
    let mut falhas: Vec<String> = Vec::new();
    for acesso in &caminhos {
        match tentar(url, limite, &mut *progresso, cancelar, acesso) {
            Ok(d) => {
                registrar(&format!("  ok: {} bytes [{}]", d.len(), acesso.nome()));
                return Ok(d);
            }
            Err(f) if !f.rede => return Err(f.texto),
            Err(f) => {
                registrar(&format!("  falhou [{}]", acesso.nome()));
                if !falhas.contains(&f.texto) {
                    falhas.push(f.texto);
                }
            }
        }
    }
    Err(falhas.join(" | "))
}

/// Envia `corpo` (JSON) por POST e devolve o código HTTP. Tempo curto: um aviso não pode travar nada.
pub fn enviar_json(url: &str, corpo: &str, limite_ms: i32) -> Result<u16, String> {
    let (https, host, porta, caminho) = partes_da_url(url).ok_or("endereço inválido")?;
    let agente = largo("Autoclick");
    let cabecalho = largo("Content-Type: application/json\r\n");
    let dados = corpo.as_bytes();
    // SAFETY (todo o bloco): igual a `tentar`; `dados` e `cabecalho` vivem até o fim da função
    // e os tamanhos informados são os reais.
    unsafe {
        let sessao = Alca(WinHttpOpen(agente.as_ptr(), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, null(), null(), 0));
        if sessao.0.is_null() {
            return Err("não consegui iniciar a conexão".into());
        }
        WinHttpSetTimeouts(sessao.0, limite_ms, limite_ms, limite_ms, limite_ms);
        let servidor = largo(&host);
        let con = Alca(WinHttpConnect(sessao.0, servidor.as_ptr(), porta, 0));
        if con.0.is_null() {
            return Err("não consegui conectar ao servidor".into());
        }
        let (verbo, obj) = (largo("POST"), largo(&caminho));
        let req = Alca(WinHttpOpenRequest(con.0, verbo.as_ptr(), obj.as_ptr(), null(), null(), null(), if https { WINHTTP_FLAG_SECURE } else { 0 }));
        if req.0.is_null() {
            return Err("não consegui preparar o pedido".into());
        }
        let enviado = WinHttpSendRequest(req.0, cabecalho.as_ptr(), u32::MAX, dados.as_ptr() as *const c_void, dados.len() as u32, dados.len() as u32, 0);
        if enviado == 0 || WinHttpReceiveResponse(req.0, null_mut()) == 0 {
            return Err("sem conexão com o servidor".into());
        }
        let status = numero_do_cabecalho(&req, WINHTTP_QUERY_STATUS_CODE).unwrap_or(0);
        Ok(status as u16)
    }
}
