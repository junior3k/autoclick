//! Download pelo WinHTTP (o próprio Windows cuida de TLS, certificados e proxy: sem bibliotecas).

use autoclick_core::atualizacao::partes_da_url;
use std::ffi::c_void;
use std::ptr::{null, null_mut};
use windows_sys::Win32::Networking::WinHttp::{
    WinHttpCloseHandle, WinHttpConnect, WinHttpOpen, WinHttpOpenRequest, WinHttpQueryDataAvailable, WinHttpQueryHeaders, WinHttpReadData,
    WinHttpReceiveResponse, WinHttpSendRequest, WinHttpSetTimeouts, WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_FLAG_SECURE,
    WINHTTP_QUERY_CONTENT_LENGTH, WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_QUERY_STATUS_CODE,
};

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

/// Baixa `url` (http ou https; redirecionamentos são seguidos) para a memória.
/// `limite` é o maior tamanho aceito; `progresso(feito, total)` é chamado a cada bloco (total 0 = desconhecido);
/// `cancelar()` verdadeiro interrompe.
pub fn baixar(url: &str, limite: u64, progresso: &mut dyn FnMut(u64, u64), cancelar: &dyn Fn() -> bool) -> Result<Vec<u8>, String> {
    let (https, host, porta, caminho) = partes_da_url(url).ok_or("endereço inválido")?;
    let agente = largo("Autoclick");
    // SAFETY (todo o bloco): todos os ponteiros apontam para buffers locais que vivem até o fim da função;
    // cada alça é fechada pelo `Drop` de `Alca`, na ordem inversa da criação.
    unsafe {
        let sessao = Alca(WinHttpOpen(agente.as_ptr(), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, null(), null(), 0));
        if sessao.0.is_null() {
            return Err("não consegui iniciar a conexão".into());
        }
        WinHttpSetTimeouts(sessao.0, 15_000, 15_000, 30_000, 30_000);
        let servidor = largo(&host);
        let con = Alca(WinHttpConnect(sessao.0, servidor.as_ptr(), porta, 0));
        if con.0.is_null() {
            return Err("não consegui conectar ao servidor".into());
        }
        let (verbo, obj) = (largo("GET"), largo(&caminho));
        let req = Alca(WinHttpOpenRequest(con.0, verbo.as_ptr(), obj.as_ptr(), null(), null(), null(), if https { WINHTTP_FLAG_SECURE } else { 0 }));
        if req.0.is_null() {
            return Err("não consegui preparar o pedido".into());
        }
        if WinHttpSendRequest(req.0, null(), 0, null(), 0, 0, 0) == 0 || WinHttpReceiveResponse(req.0, null_mut()) == 0 {
            return Err("sem conexão com o servidor (verifique a internet)".into());
        }
        let status = numero_do_cabecalho(&req, WINHTTP_QUERY_STATUS_CODE).unwrap_or(0);
        if status != 200 {
            return Err(format!("o servidor respondeu {status}"));
        }
        let total = u64::from(numero_do_cabecalho(&req, WINHTTP_QUERY_CONTENT_LENGTH).unwrap_or(0));
        if total > limite {
            return Err("o arquivo é maior do que o permitido".into());
        }
        let mut dados: Vec<u8> = Vec::with_capacity(total.min(limite) as usize);
        let mut bloco = vec![0u8; 64 * 1024];
        loop {
            if cancelar() {
                return Err("Download cancelado.".into());
            }
            let mut disponivel = 0u32;
            if WinHttpQueryDataAvailable(req.0, &mut disponivel) == 0 {
                return Err("a conexão caiu durante o download".into());
            }
            if disponivel == 0 {
                break;
            }
            let pedir = disponivel.min(bloco.len() as u32);
            let mut lidos = 0u32;
            if WinHttpReadData(req.0, bloco.as_mut_ptr() as *mut c_void, pedir, &mut lidos) == 0 {
                return Err("a conexão caiu durante o download".into());
            }
            if lidos == 0 {
                break;
            }
            dados.extend_from_slice(&bloco[..lidos as usize]);
            if dados.len() as u64 > limite {
                return Err("o arquivo é maior do que o permitido".into());
            }
            progresso(dados.len() as u64, total);
        }
        Ok(dados)
    }
}

/// Envia `corpo` (JSON) por POST e devolve o código HTTP. Tempo curto: um aviso não pode travar nada.
pub fn enviar_json(url: &str, corpo: &str, limite_ms: i32) -> Result<u16, String> {
    let (https, host, porta, caminho) = partes_da_url(url).ok_or("endereço inválido")?;
    let agente = largo("Autoclick");
    let cabecalho = largo("Content-Type: application/json\r\n");
    let dados = corpo.as_bytes();
    // SAFETY (todo o bloco): igual a `baixar`; `dados` e `cabecalho` vivem até o fim da função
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
