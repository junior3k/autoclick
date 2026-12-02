use autoclick_core::atualizacao::*;
use serde_json::Value;

fn g() -> Value {
    let t: Value = serde_json::from_str(&std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/golden/cripto.json")).unwrap()).unwrap();
    t["manifesto"].clone()
}

#[test]
fn versoes() {
    assert!(mais_nova("0.10.0", "0.9.9") && mais_nova("v1.0.1", "1.0") && !mais_nova("1.0", "1.0.0") && !mais_nova("0.21.0", "0.21.0"));
    assert!(mais_nova("0.22.0-beta", "0.21.5"));
    assert_eq!(versao_tupla("v0.16.0"), vec![0, 16, 0]);
}

#[test]
fn urls() {
    assert!(url_permitida("https://ac.cabro.me/manifesto.json") && !url_permitida("http://ac.cabro.me/x") && !url_permitida("ftp://x/y"));
    assert!(url_permitida("http://127.0.0.1:8000/x") && url_permitida("http://localhost/x") && !url_permitida("https:///x"));
    let srv = "https://ac.cabro.me";
    assert!(url_pacote_permitida("https://github.com/o/r/releases/download/v1/a.exe", srv));
    assert!(url_pacote_permitida("https://objects.githubusercontent.com/x", srv));
    assert!(url_pacote_permitida("https://ac.cabro.me/baixar/a.exe", srv));
    assert!(!url_pacote_permitida("https://evil.example/a.exe", srv));
    assert!(!url_pacote_permitida("https://github.com.evil.example/a.exe", srv));
    assert!(!url_pacote_permitida("https://user@evil.example/github.com", srv));
}

#[test]
fn manifesto_assinado_pelo_python() {
    let m = g();
    let (pubk, texto, srv) = (m["pub"].as_str().unwrap(), m["texto"].as_str().unwrap(), m["servidor"].as_str().unwrap());
    let o = avaliar(texto, "0.21.0", pubk, srv).unwrap();
    assert!(o.nova && !o.obrigatoria && o.versao == "0.22.0" && o.canal == "estavel" && o.mensagem == "Olá do servidor");
    assert_eq!(o.tamanho, 5_123_456);
    assert!(o.notas.contains("Atualizador"));
    // versão mínima acima da instalada: obrigatória
    assert!(avaliar(texto, "0.20.0", pubk, srv).unwrap().obrigatoria);
    // já está na versão nova ou mais nova: nada a oferecer (mas o recado vem)
    for v in ["0.22.0", "0.30.0"] {
        let o = avaliar(texto, v, pubk, srv).unwrap();
        assert!(!o.nova && o.mensagem == "Olá do servidor");
    }
    // chave errada ou manifesto adulterado: recusa
    let outra = "00".repeat(32);
    assert!(avaliar(texto, "0.21.0", &outra, srv).unwrap_err().contains("ASSINATURA INVÁLIDA"));
    assert!(avaliar(&texto.replace("5123456", "5123457"), "0.21.0", pubk, srv).unwrap_err().contains("ASSINATURA INVÁLIDA"));
    assert!(avaliar(&texto.replace("\"sha256\": \"", "\"sha256\": \"0"), "0.21.0", pubk, srv).is_err());
    // sem chave embutida: só reclama se houver versão nova
    assert!(avaliar(texto, "0.21.0", "", srv).unwrap_err().contains("chave de confiança"));
    assert!(!avaliar(texto, "0.22.0", "", srv).unwrap().nova);
    // link fora da lista
    let ruim = texto.replace("github.com/junior3k", "evil.example/junior3k");
    assert!(avaliar(&ruim, "0.21.0", pubk, srv).unwrap_err().contains("não permitido"));
    // lixo e outros tipos de pacote
    assert!(avaliar("não é json", "0.21.0", pubk, srv).is_err() && avaliar("[]", "0.21.0", pubk, srv).is_err());
    assert!(!avaliar("{\"atualizacoes\": {\"exe\": {}}}", "0.21.0", pubk, srv).unwrap().nova);
    assert!(avaliar("{\"atualizacoes\": {\"rust-exe\": {\"versao\": \"9\"}}}", "0.21.0", pubk, srv).unwrap_err().contains("incompleto"));
}

#[test]
fn confere_o_pacote_baixado() {
    let m = g();
    let o = avaliar(m["texto"].as_str().unwrap(), "0.21.0", m["pub"].as_str().unwrap(), m["servidor"].as_str().unwrap()).unwrap();
    // o golden assina o SHA de b"exe novo" com um tamanho fictício: aqui só testamos os dois ramos de erro
    assert!(conferir_pacote(b"exe novo", &o).unwrap_err().contains("incompleto"));
    let ok = Oferta { tamanho: 8, sha256: m["sha_do_exe"].as_str().unwrap().into(), ..o.clone() };
    assert!(conferir_pacote(b"exe novo", &ok).is_ok());
    assert!(conferir_pacote(b"exe NOVO", &ok).unwrap_err().contains("SHA-256"));
}

#[test]
fn partes_de_urls() {
    assert_eq!(partes_da_url("https://ac.cabro.me/manifesto.json"), Some((true, "ac.cabro.me".into(), 443, "/manifesto.json".into())));
    assert_eq!(partes_da_url("http://127.0.0.1:8000"), Some((false, "127.0.0.1".into(), 8000, "/".into())));
    assert_eq!(partes_da_url("https://github.com/o/r/releases/download/v1/a.exe?x=1#f"), Some((true, "github.com".into(), 443, "/o/r/releases/download/v1/a.exe?x=1".into())));
    assert_eq!(partes_da_url("https://u:p@h.com:8443/a"), Some((true, "h.com".into(), 8443, "/a".into())));
    assert_eq!(partes_da_url("ftp://x/y"), None);
    assert_eq!(partes_da_url("https:///x"), None);
    assert_eq!(partes_da_url("https://h.com:abc/"), None);
}

#[test]
fn site_sem_novidade_nao_esconde_a_release_do_github() {
    let sem = Oferta { versao_atual: "0.27.0".into(), mensagem: "do site".into(), ..Oferta::default() };
    let nova = Oferta { nova: true, versao: "0.28.0".into(), versao_atual: "0.27.0".into(), ..Oferta::default() };
    // Site responde "nada novo", GitHub tem a 0.28.0: vale o GitHub.
    let r = escolher_oferta(vec![Ok(sem.clone()), Ok(nova.clone())]).unwrap();
    assert!(r.nova && r.versao == "0.28.0");
    // Site novo vence, mesmo com o GitHub falhando.
    assert_eq!(escolher_oferta(vec![Ok(nova.clone()), Err("GitHub: fora do ar".into())]).unwrap().versao, "0.28.0");
    // Nada novo em lugar nenhum: fica a primeira resposta (com o recado do site); uma falha não vira erro.
    let r = escolher_oferta(vec![Ok(sem), Err("GitHub: sem Release".into())]).unwrap();
    assert!(!r.nova && r.mensagem.starts_with("do site") && r.mensagem.contains("GitHub: sem Release"));
    // Tudo falhou: devolve os motivos.
    assert_eq!(escolher_oferta(vec![Err("a".into()), Err("b".into())]).unwrap_err(), ["a", "b"]);
}
