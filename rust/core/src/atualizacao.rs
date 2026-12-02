//! Atualização pelo site de downloads: o `manifesto.json` estático e assinado (Ed25519), no mesmo
//! formato do Python (`autoclick/atualizacao.py`). Aqui só há a lógica pura (ler o manifesto, conferir
//! a assinatura, comparar versões, conferir o pacote baixado); baixar e trocar o `.exe` é com o `win`.

use crate::cripto::{ed25519_verificar_hex, hex, sha256};
use serde_json::Value;

pub const PREFIXO_ASSINATURA: &str = "autoclick-v1";
/// Tipo de pacote do app em Rust no manifesto (o do Python é "exe" / "fonte").
pub const ARTEFATO: &str = "rust-exe";
const HOSTS_LOCAIS: [&str; 4] = ["127.0.0.1", "localhost", "::1", "[::1]"];
const HOSTS_PACOTE: [&str; 3] = ["github.com", "objects.githubusercontent.com", "release-assets.githubusercontent.com"];

pub fn versao_tupla(v: &str) -> Vec<u64> {
    v.trim().trim_start_matches(['v', 'V']).split('.').map(|p| p.chars().filter(char::is_ascii_digit).collect::<String>().parse().unwrap_or(0)).collect()
}

/// `true` se `remota` é mais nova que `local` ("0.10.0" > "0.9.9"; "1.0" = "1.0.0").
pub fn mais_nova(remota: &str, local: &str) -> bool {
    let (mut a, mut b) = (versao_tupla(remota), versao_tupla(local));
    let n = a.len().max(b.len());
    a.resize(n, 0);
    b.resize(n, 0);
    a > b
}

/// Texto exato que é assinado na publicação e conferido aqui: versão, tipo, conteúdo (SHA-256) e tamanho.
pub fn mensagem_do_pacote(versao: &str, artefato: &str, sha256: &str, tamanho: u64) -> Vec<u8> {
    format!("{PREFIXO_ASSINATURA}|{versao}|{artefato}|{sha256}|{tamanho}").into_bytes()
}

/// (esquema, host em minúsculas) de uma URL, ou `None` se não for http(s) com host.
fn esquema_e_host(url: &str) -> Option<(String, String)> {
    let u = url.trim();
    let (esq, resto) = u.split_once("://")?;
    let autoridade = resto.split(['/', '?', '#']).next()?;
    let autoridade = autoridade.rsplit('@').next()?;
    let host = if let Some(fim) = autoridade.strip_prefix('[').and_then(|r| r.find(']').map(|i| &autoridade[..i + 2])) {
        fim.to_string()
    } else {
        autoridade.split(':').next()?.to_string()
    };
    if host.is_empty() {
        return None;
    }
    Some((esq.to_lowercase(), host.to_lowercase()))
}

/// Somente HTTPS (ou http para a própria máquina, usado em testes).
pub fn url_permitida(url: &str) -> bool {
    match esquema_e_host(url) {
        Some((e, _)) if e == "https" => true,
        Some((e, h)) => e == "http" && HOSTS_LOCAIS.contains(&h.as_str()),
        None => false,
    }
}

/// Onde um pacote pode ser baixado: Releases do GitHub e o próprio site. O link não é assinado, mas o
/// SHA-256 e o tamanho são: um link trocado só faz o download falhar, nunca instala algo não assinado.
pub fn url_pacote_permitida(url: &str, servidor: &str) -> bool {
    if !url_permitida(url) {
        return false;
    }
    let Some((esq, host)) = esquema_e_host(url) else { return false };
    HOSTS_PACOTE.contains(&host.as_str()) || esquema_e_host(servidor).is_some_and(|(_, h)| h == host) || (esq == "http" && HOSTS_LOCAIS.contains(&host.as_str()))
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Oferta {
    pub nova: bool,
    pub obrigatoria: bool,
    pub versao: String,
    pub versao_atual: String,
    pub canal: String,
    pub minima: String,
    pub notas: String,
    pub sha256: String,
    pub tamanho: u64,
    pub assinatura: String,
    pub url: String,
    /// Recado do administrador no manifesto (pode vir mesmo sem versão nova).
    pub mensagem: String,
}

fn texto(v: &Value, k: &str) -> Option<String> {
    match v.get(k)? {
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

/// Junta as respostas das fontes de atualização (na ordem de preferência: site, GitHub). A primeira que
/// traz versão nova vence; se nenhuma traz, vale a primeira resposta válida ("já está na mais recente");
/// se todas falharam, devolve as falhas. Antes, uma resposta válida do site SEM versão nova encerrava a
/// consulta e o GitHub nunca era perguntado.
pub fn escolher_oferta(respostas: Vec<Result<Oferta, String>>) -> Result<Oferta, Vec<String>> {
    let mut sem_novidade: Option<Oferta> = None;
    let mut falhas = Vec::new();
    for r in respostas {
        match r {
            Ok(o) if o.nova => return Ok(o),
            Ok(o) => {
                sem_novidade.get_or_insert(o);
            }
            Err(x) => falhas.push(x),
        }
    }
    match sem_novidade {
        // Uma fonte respondeu "nada novo" mas outra falhou: mostra a falha, para não esconder o motivo de uma versão não aparecer.
        Some(mut o) => {
            if !falhas.is_empty() {
                let aviso = format!("(Atenção: não consegui consultar tudo: {}.)", falhas.join("; "));
                o.mensagem = if o.mensagem.is_empty() { aviso } else { format!("{} {aviso}", o.mensagem) };
            }
            Ok(o)
        }
        None => Err(falhas),
    }
}

/// Lê o manifesto e diz se há versão nova. A assinatura é conferida AQUI; se não bater, é erro e nada
/// é oferecido. `chave_hex` vazia (programa sem a chave embutida) também é erro, mas só quando há versão nova.
pub fn avaliar(manifesto: &str, versao_atual: &str, chave_hex: &str, servidor: &str) -> Result<Oferta, String> {
    let d: Value = serde_json::from_str(manifesto).map_err(|_| "resposta inválida do servidor".to_string())?;
    if !d.is_object() {
        return Err("resposta inválida do servidor".into());
    }
    let mut o = Oferta { versao_atual: versao_atual.into(), mensagem: texto(&d, "mensagem").unwrap_or_default(), ..Oferta::default() };
    let Some(a) = d.get("atualizacoes").and_then(|x| x.get(ARTEFATO)).filter(|x| x.is_object()) else { return Ok(o) };
    let (Some(versao), Some(art), Some(sha), Some(assinatura), Some(url)) = (texto(a, "versao"), texto(a, "artefato"), texto(a, "sha256"), texto(a, "assinatura"), texto(a, "url")) else {
        return Err("manifesto incompleto".into());
    };
    let Some(tamanho) = a.get("tamanho").and_then(|t| t.as_u64().or_else(|| t.as_str().and_then(|s| s.trim().parse().ok()))) else {
        return Err("manifesto incompleto".into());
    };
    if !mais_nova(&versao, versao_atual) {
        return Ok(o);
    }
    if chave_hex.trim().is_empty() {
        return Err("este programa não tem a chave de confiança do administrador; baixe o programa completo mais recente".into());
    }
    if !ed25519_verificar_hex(chave_hex, &mensagem_do_pacote(&versao, &art, &sha, tamanho), &assinatura) {
        return Err("ASSINATURA INVÁLIDA: a atualização não foi feita pelo administrador. Nada foi instalado.".into());
    }
    if art != ARTEFATO {
        return Err("o servidor ofereceu um tipo de pacote inesperado".into());
    }
    if !url_pacote_permitida(&url, servidor) {
        return Err("o manifesto aponta para um endereço de download não permitido".into());
    }
    let minima = texto(a, "minima").unwrap_or_else(|| "0".into());
    o.obrigatoria = mais_nova(&minima, versao_atual);
    o.nova = true;
    o.canal = texto(a, "canal").unwrap_or_else(|| "estavel".into());
    o.notas = texto(a, "notas").unwrap_or_default();
    (o.versao, o.minima, o.sha256, o.tamanho, o.assinatura, o.url) = (versao, minima, sha.to_lowercase(), tamanho, assinatura, url);
    Ok(o)
}

/// Confere o pacote baixado com o que foi assinado: tamanho e SHA-256.
pub fn conferir_pacote(dados: &[u8], o: &Oferta) -> Result<(), String> {
    if dados.len() as u64 != o.tamanho {
        return Err("O download ficou incompleto. Tente de novo.".into());
    }
    if hex(&sha256(dados)) != o.sha256 {
        return Err("O arquivo baixado está corrompido ou foi alterado (SHA-256 diferente). Nada foi instalado; tente baixar de novo.".into());
    }
    Ok(())
}

/// (https?, host, porta, caminho com consulta) de uma URL http(s); `None` se não der para entender.
pub fn partes_da_url(url: &str) -> Option<(bool, String, u16, String)> {
    let u = url.trim();
    let (esq, resto) = u.split_once("://")?;
    let https = match esq.to_lowercase().as_str() {
        "https" => true,
        "http" => false,
        _ => return None,
    };
    let fim = resto.find(['/', '?', '#']).unwrap_or(resto.len());
    let (autoridade, mut caminho) = (&resto[..fim], resto[fim..].to_string());
    if let Some(i) = caminho.find('#') {
        caminho.truncate(i);
    }
    if !caminho.starts_with('/') {
        caminho.insert(0, '/');
    }
    let autoridade = autoridade.rsplit('@').next()?;
    let (host, porta) = match autoridade.rsplit_once(':') {
        Some((h, p)) if !h.ends_with(']') || h.starts_with('[') => match p.parse::<u16>() {
            Ok(n) => (h, n),
            Err(_) => return None,
        },
        _ => (autoridade, if https { 443 } else { 80 }),
    };
    let host = host.trim_matches(['[', ']']);
    (!host.is_empty()).then(|| (https, host.to_string(), porta, caminho))
}
