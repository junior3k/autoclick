use autoclick_core::jogos::*;
use std::fs;

fn jogo(slug: &str, ass: &[&str]) -> Jogo {
    let mut j = Jogo::novo(slug, slug);
    j.assinatura = ass.iter().map(|s| s.to_string()).collect();
    j
}

#[test]
fn listas_de_ids() {
    assert_eq!(lista_de_texto(" 12, 34;56 ,, 12 "), ["12", "34", "56"]);
    assert!(lista_de_texto("  ").is_empty());
}

#[test]
fn lixeira_move_e_nao_sobrescreve() {
    let raiz = std::env::temp_dir().join(format!("ac_jogos_{}", std::process::id()));
    let _ = fs::remove_dir_all(&raiz);
    let j = criar("Blox Fruits", &raiz, &[]).unwrap();
    assert!(pasta_do(&j.slug, &raiz).join("jogo.json").exists());
    let d = mover_para_lixeira(&j.slug, &raiz).unwrap();
    assert!(d.join("jogo.json").exists() && !pasta_do(&j.slug, &raiz).exists());
    assert!(listar(&raiz).iter().all(|x| x.slug == GERAL), "a lixeira não aparece na lista");
    // apagar de novo um jogo com o mesmo nome não perde o anterior
    let j2 = criar("Blox Fruits", &raiz, &[]).unwrap();
    let d2 = mover_para_lixeira(&j2.slug, &raiz).unwrap();
    assert_ne!(d, d2);
    assert!(d.exists() && d2.exists());
    assert!(mover_para_lixeira(GERAL, &raiz).is_err());
    assert!(mover_para_lixeira("../x", &raiz).is_err());
    assert!(mover_para_lixeira("_apagados", &raiz).is_err());
    let _ = fs::remove_dir_all(&raiz);
}

#[test]
fn respostas_da_api() {
    assert_eq!(universo_da_resposta(r#"{"universeId": 987654}"#).as_deref(), Some("987654"));
    assert_eq!(universo_da_resposta(r#"{"universeId": null}"#), None);
    assert_eq!(universo_da_resposta("lixo"), None);
    assert_eq!(nome_da_resposta(r#"{"data":[{"id":1,"name":"  Meu jogo "}]}"#).as_deref(), Some("Meu jogo"));
    assert_eq!(nome_da_resposta(r#"{"data":[]}"#), None);
    assert!(url_jogos("5").ends_with("universeIds=5") && url_universo("7").contains("/places/7/"));
}

#[test]
fn reconhece_pela_assinatura() {
    let lista = vec![Jogo::novo(GERAL, NOME_GERAL), jogo("a", &["logo_a", "menu_a"]), jogo("b", &["logo_b"]), jogo("sem", &[])];
    // Só o B aparece.
    let r = reconhecer_pela_tela(&lista, |j| if j.slug == "b" { vec![("logo_b".into(), 0.9)] } else { vec![] });
    assert_eq!(r, Some(("b".into(), "b".into(), 1)));
    // Mais sinais vence mesmo com confiança menor.
    let r = reconhecer_pela_tela(&lista, |j| match j.slug.as_str() {
        "a" => vec![("logo_a".into(), 0.8), ("menu_a".into(), 0.8)],
        "b" => vec![("logo_b".into(), 0.99)],
        _ => vec![],
    });
    assert_eq!(r.unwrap().0, "a");
    // Empate de sinais: vence a confiança. Rótulos que não são da assinatura não contam.
    let r = reconhecer_pela_tela(&lista, |j| match j.slug.as_str() {
        "a" => vec![("logo_a".into(), 0.7), ("outro".into(), 1.0)],
        "b" => vec![("logo_b".into(), 0.95)],
        _ => vec![],
    });
    assert_eq!(r.unwrap().0, "b");
    assert_eq!(reconhecer_pela_tela(&lista, |_| vec![]), None);
}
