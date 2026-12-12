//! WinHTTP client with TLS 1.2/1.3, proxy fallback, and `GlobalFree` cleanup.

use autoclick_application::ports::HttpResponse;
use std::ffi::c_void;
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{GetLastError, GlobalFree};
use windows_sys::Win32::Networking::WinHttp::{
    WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_CURRENT_USER_IE_PROXY_CONFIG, WINHTTP_FLAG_SECURE,
    WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_QUERY_STATUS_CODE, WinHttpCloseHandle, WinHttpConnect,
    WinHttpGetIEProxyConfigForCurrentUser, WinHttpOpen, WinHttpOpenRequest,
    WinHttpQueryDataAvailable, WinHttpQueryHeaders, WinHttpReadData, WinHttpReceiveResponse,
    WinHttpSendRequest, WinHttpSetCredentials, WinHttpSetOption, WinHttpSetTimeouts,
};

const ACCESS_DIRECT: u32 = 1;
const ACCESS_NAMED_PROXY: u32 = 3;
const OPT_SECURE_PROTOCOLS: u32 = 84;
const TLS_1_2: u32 = 0x0800;
const TLS_1_3: u32 = 0x2000;
const TARGET_PROXY: u32 = 1;
const SCHEME_NEGOTIATE: u32 = 0x0010;

pub fn parse_url(url: &str) -> Option<(bool, String, u16, String)> {
    let (https, rest) = if let Some(r) = url.strip_prefix("https://") {
        (true, r)
    } else {
        let r = url.strip_prefix("http://")?;
        (false, r)
    };
    let (auth, path) = match rest.find('/') {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, "/"),
    };
    if auth.is_empty() {
        return None;
    }
    let (host, port) = if auth.starts_with('[') {
        let end = auth.find(']')?;
        let h = &auth[1..end];
        let p = auth[end + 1..]
            .strip_prefix(':')
            .and_then(|s| s.parse().ok())
            .unwrap_or(if https { 443 } else { 80 });
        (h.to_string(), p)
    } else if let Some((h, ps)) = auth.rsplit_once(':') {
        (h.to_string(), ps.parse().ok()?)
    } else {
        (auth.to_string(), if https { 443 } else { 80 })
    };
    Some((https, host, port, path.to_string()))
}

struct Handle(*mut c_void);
impl Drop for Handle {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: Valid WinHTTP handle closed once on drop.
            unsafe { WinHttpCloseHandle(self.0) };
        }
    }
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

unsafe fn str_from_pwstr(p: *mut u16) -> String {
    if p.is_null() {
        return String::new();
    }
    let mut n = 0usize;
    // SAFETY: Caller guarantees `p` is a null-terminated UTF-16 buffer.
    unsafe {
        while *p.add(n) != 0 {
            n += 1;
        }
        String::from_utf16_lossy(std::slice::from_raw_parts(p, n))
    }
}

struct IeProxyGuard(WINHTTP_CURRENT_USER_IE_PROXY_CONFIG);

impl Drop for IeProxyGuard {
    fn drop(&mut self) {
        // SAFETY: `WinHttpGetIEProxyConfigForCurrentUser` allocates strings with `GlobalAlloc`.
        unsafe {
            if !self.0.lpszAutoConfigUrl.is_null() {
                GlobalFree(self.0.lpszAutoConfigUrl.cast());
            }
            if !self.0.lpszProxy.is_null() {
                GlobalFree(self.0.lpszProxy.cast());
            }
            if !self.0.lpszProxyBypass.is_null() {
                GlobalFree(self.0.lpszProxyBypass.cast());
            }
        }
    }
}

fn user_proxy() -> Option<Vec<u16>> {
    // SAFETY: Stack struct filled by WinHTTP and freed via `IeProxyGuard::drop`.
    unsafe {
        let mut cfg: WINHTTP_CURRENT_USER_IE_PROXY_CONFIG = std::mem::zeroed();
        if WinHttpGetIEProxyConfigForCurrentUser(&raw mut cfg) == 0 {
            return None;
        }
        let guard = IeProxyGuard(cfg);
        let text = str_from_pwstr(guard.0.lpszProxy);
        (!text.trim().is_empty()).then(|| wide(text.trim()))
    }
}

fn header_u32(req: &Handle, query: u32) -> Option<u32> {
    let (mut val, mut len) = (0u32, 4u32);
    // SAFETY: `val` and `len` are valid 4-byte stack variables.
    let ok = unsafe {
        WinHttpQueryHeaders(
            req.0,
            query | WINHTTP_QUERY_FLAG_NUMBER,
            null(),
            (&raw mut val).cast(),
            &raw mut len,
            null_mut(),
        )
    };
    (ok != 0).then_some(val)
}

fn drain_body(req: &Handle) {
    let mut buf = [0u8; 4096];
    for _ in 0..64 {
        let mut avail = 0u32;
        // SAFETY: Valid WinHTTP request handle and stack buffers.
        unsafe {
            if WinHttpQueryDataAvailable(req.0, &raw mut avail) == 0 || avail == 0 {
                return;
            }
            let mut read = 0u32;
            if WinHttpReadData(
                req.0,
                buf.as_mut_ptr().cast(),
                avail.min(buf.len() as u32),
                &raw mut read,
            ) == 0
                || read == 0
            {
                return;
            }
        }
    }
}

enum Access {
    Auto,
    Proxy(Vec<u16>),
    Direct,
}

fn try_get(url: &str, access: &Access) -> Result<(HttpResponse, bool), (String, bool)> {
    let (https, host, port, path) =
        parse_url(url).ok_or_else(|| ("endereço inválido".to_string(), false))?;
    let agent = wide("Autoclick");
    // SAFETY: All pointers are valid for the duration of the calls; handles close via `Drop`.
    unsafe {
        let sess = Handle(match access {
            Access::Auto => WinHttpOpen(
                agent.as_ptr(),
                WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
                null(),
                null(),
                0,
            ),
            Access::Proxy(p) => {
                WinHttpOpen(agent.as_ptr(), ACCESS_NAMED_PROXY, p.as_ptr(), null(), 0)
            }
            Access::Direct => WinHttpOpen(agent.as_ptr(), ACCESS_DIRECT, null(), null(), 0),
        });
        if sess.0.is_null() {
            let err = GetLastError();
            return Err((format!("WinHttpOpen falhou (erro {err})"), true));
        }
        WinHttpSetTimeouts(sess.0, 15_000, 15_000, 30_000, 30_000);
        if https {
            let mut protos: u32 = TLS_1_2 | TLS_1_3;
            if WinHttpSetOption(sess.0, OPT_SECURE_PROTOCOLS, (&raw const protos).cast(), 4) == 0 {
                protos = TLS_1_2;
                WinHttpSetOption(sess.0, OPT_SECURE_PROTOCOLS, (&raw const protos).cast(), 4);
            }
        }
        let srv = wide(&host);
        let conn = Handle(WinHttpConnect(sess.0, srv.as_ptr(), port, 0));
        if conn.0.is_null() {
            return Err(("não consegui conectar ao servidor".into(), true));
        }
        let (verb, obj) = (wide("GET"), wide(&path));
        let req = Handle(WinHttpOpenRequest(
            conn.0,
            verb.as_ptr(),
            obj.as_ptr(),
            null(),
            null(),
            null(),
            if https { WINHTTP_FLAG_SECURE } else { 0 },
        ));
        if req.0.is_null() {
            return Err(("não consegui preparar o pedido".into(), true));
        }
        let mut logins = 0;
        let status = loop {
            if WinHttpSendRequest(req.0, null(), 0, null(), 0, 0, 0) == 0
                || WinHttpReceiveResponse(req.0, null_mut()) == 0
            {
                let err = GetLastError();
                return Err((format!("sem resposta do servidor (erro {err})"), true));
            }
            let st = header_u32(&req, WINHTTP_QUERY_STATUS_CODE).unwrap_or(0);
            if st == 407 && logins < 2 {
                logins += 1;
                drain_body(&req);
                if WinHttpSetCredentials(
                    req.0,
                    TARGET_PROXY,
                    SCHEME_NEGOTIATE,
                    null(),
                    null(),
                    null_mut(),
                ) != 0
                {
                    continue;
                }
            }
            break st;
        };

        let mut body = Vec::new();
        let mut chunk = vec![0u8; 64 * 1024];
        loop {
            let mut avail = 0u32;
            if WinHttpQueryDataAvailable(req.0, &raw mut avail) == 0 {
                return Err(("a conexão caiu durante a leitura".into(), false));
            }
            if avail == 0 {
                break;
            }
            let mut read = 0u32;
            if WinHttpReadData(
                req.0,
                chunk.as_mut_ptr().cast(),
                avail.min(chunk.len() as u32),
                &raw mut read,
            ) == 0
            {
                return Err(("a conexão caiu durante a leitura".into(), false));
            }
            if read == 0 {
                break;
            }
            body.extend_from_slice(&chunk[..read as usize]);
        }

        Ok((
            HttpResponse {
                status: status as u16,
                body,
            },
            false,
        ))
    }
}

pub fn http_get(url: &str) -> Result<HttpResponse, String> {
    let mut paths = vec![Access::Auto];
    if let Some(p) = user_proxy() {
        paths.push(Access::Proxy(p));
    }
    paths.push(Access::Direct);
    let mut errs = Vec::new();
    for access in &paths {
        match try_get(url, access) {
            Ok((resp, _)) => return Ok(resp),
            Err((msg, false)) => return Err(msg),
            Err((msg, true)) => {
                if !errs.contains(&msg) {
                    errs.push(msg);
                }
            }
        }
    }
    Err(errs.join(" | "))
}

pub fn http_post_json(url: &str, body_json: &str) -> Result<HttpResponse, String> {
    let (https, host, port, path) = parse_url(url).ok_or("endereço inválido")?;
    let agent = wide("Autoclick");
    let header = wide("Content-Type: application/json\r\n");
    let data = body_json.as_bytes();
    // SAFETY: Buffers live across the WinHTTP calls and handles are dropped cleanly.
    unsafe {
        let sess = Handle(WinHttpOpen(
            agent.as_ptr(),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            null(),
            null(),
            0,
        ));
        if sess.0.is_null() {
            return Err("não consegui iniciar a conexão".into());
        }
        WinHttpSetTimeouts(sess.0, 8_000, 8_000, 8_000, 8_000);
        let srv = wide(&host);
        let conn = Handle(WinHttpConnect(sess.0, srv.as_ptr(), port, 0));
        if conn.0.is_null() {
            return Err("não consegui conectar ao servidor".into());
        }
        let (verb, obj) = (wide("POST"), wide(&path));
        let req = Handle(WinHttpOpenRequest(
            conn.0,
            verb.as_ptr(),
            obj.as_ptr(),
            null(),
            null(),
            null(),
            if https { WINHTTP_FLAG_SECURE } else { 0 },
        ));
        if req.0.is_null() {
            return Err("não consegui preparar o pedido".into());
        }
        if WinHttpSendRequest(
            req.0,
            header.as_ptr(),
            u32::MAX,
            data.as_ptr().cast(),
            data.len() as u32,
            data.len() as u32,
            0,
        ) == 0
            || WinHttpReceiveResponse(req.0, null_mut()) == 0
        {
            return Err("sem conexão com o servidor".into());
        }
        let status = header_u32(&req, WINHTTP_QUERY_STATUS_CODE).unwrap_or(0) as u16;
        Ok(HttpResponse {
            status,
            body: vec![],
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_url_cases() {
        assert_eq!(
            parse_url("https://ac.cabro.me/manifesto.json"),
            Some((true, "ac.cabro.me".into(), 443, "/manifesto.json".into()))
        );
        assert_eq!(
            parse_url("http://127.0.0.1:8080/test"),
            Some((false, "127.0.0.1".into(), 8080, "/test".into()))
        );
        assert_eq!(parse_url("ftp://example.com"), None);
    }
}
