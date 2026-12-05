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

#[test]
fn acha_os_logs_da_versao_normal_e_da_store_e_escolhe_o_mais_novo() {
    let d = std::env::temp_dir().join(format!("ac_logs_{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    let normal = d.join("Roblox").join("logs");
    let loja = d.join("Packages").join("ROBLOXCORPORATION.ROBLOX_abc").join("LocalCache").join("Local").join("Roblox").join("logs");
    fs::create_dir_all(&normal).unwrap();
    assert_eq!(pastas_candidatas(&d).len(), 1);
    fs::create_dir_all(&loja).unwrap();
    let c = pastas_candidatas(&d);
    assert_eq!(c.len(), 2);
    assert!(c.contains(&normal) && c.contains(&loja));
    // Só a normal tem log: ela vence. Depois a da Store ganha um log mais novo: ela vence.
    fs::write(normal.join("a.log"), "x").unwrap();
    assert_eq!(escolher_pasta(&c), Some(normal.clone()));
    std::thread::sleep(std::time::Duration::from_millis(60));
    fs::write(loja.join("b.log"), "place 123456 ").unwrap();
    assert_eq!(escolher_pasta(&c), Some(loja.clone()));
    // O motivo da falha fala da pasta/arquivo certo.
    assert!(motivo_sem_ids(Some(&loja)).contains("ainda não mostra"));
    assert!(motivo_sem_ids(Some(&d.join("nao_existe"))).contains("não há log"));
    assert_eq!(escolher_pasta(&[d.join("nada")]), None);
    let _ = fs::remove_dir_all(&d);
}

#[test]
fn so_vale_o_jogo_atual_e_nao_os_que_passaram_antes() {
    // Trecho real de um log do Roblox: o jogador passou por vários jogos; o último é o 110546355710189.
    let log = "[FLog::Output] ! Joining game 'a' place 86645176701943 at 10.0.0.1\n\\
[FLog::GameJoinLoadTime] Report game_join_loadtime: placeid:86645176701943, join_time:0, universeid:9553887523, referral_page:\n\\
[FLog::Output] ! Joining game 'b' place 17481176031 at 10.0.0.2\n\\
[FLog::GameJoinLoadTime] Report game_join_loadtime: placeid:17481176031, join_time:0.7, universeid:5203828273, referral_page:\n\\
[FLog::WindowsNativeAdsProtocol] AdPlayer cust_params universe_id=5203828273&request_uuid=1\n\\
[FLog::Output] ! Joining game 'c' place 110546355710189 at 10.0.0.3\n\\
[FLog::GameJoinLoadTime] Report game_join_loadtime: placeid:110546355710189, join_time:0.5, universeid:10772095908, referral_page:\n";
    assert_eq!(ids_do_jogo_atual(log), ["110546355710189", "10772095908"]);
    // Um jogo cadastrado com um id de ANTES não é mais reconhecido (era o defeito: caía no Caramel).
    let d = std::env::temp_dir().join(format!("ac_atual_{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    fs::write(d.join("a.log"), log).unwrap();
    let mut caramel = Jogo::novo("caramel", "Caramel");
    caramel.ids = vec!["86645176701943".into(), "9553887523".into()];
    let lista = vec![Jogo::novo(GERAL, NOME_GERAL), caramel.clone()];
    assert_eq!(detectar_por_logs(&lista, Some(&d)), (None, "110546355710189".to_string()));
    assert_eq!(ids_atuais(Some(&d)), ["110546355710189", "10772095908"]);
    // Entrando de fato no jogo do Caramel (outro lugar do MESMO universo): reconhece pelo universo.
    fs::write(d.join("a.log"), format!("{log}[FLog::Output] ! Joining game 'd' place 120919334665902 at 1\n[FLog::GameJoinLoadTime] Report game_join_loadtime: placeid:120919334665902, join_time:0, universeid:9553887523, x\n")).unwrap();
    assert_eq!(detectar_por_logs(&lista, Some(&d)), (Some("caramel".into()), "9553887523".to_string()));
    assert_eq!(ids_atuais(Some(&d)), ["120919334665902", "9553887523"]);
    // Acabou de entrar: ainda sem a linha do universo, não herda o universo do jogo anterior.
    fs::write(d.join("a.log"), format!("{log}[FLog::Output] ! Joining game 'e' place 777777 at 1\n")).unwrap();
    assert_eq!(ids_atuais(Some(&d)), ["777777"]);
    let _ = fs::remove_dir_all(&d);
}
