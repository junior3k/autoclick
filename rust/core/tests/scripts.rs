use autoclick_core::scripts::*;
use std::fs;
use std::path::PathBuf;

fn pasta(n: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("ac_sc_{}_{n}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(d.join("gravacoes")).unwrap();
    d
}
const GRAV: &str = r#"{"eventos":[{"t":1.5,"tipo":"clique"},{"t":10.2,"tipo":"clique"}],"cauda":2.0}"#;

#[test]
fn ciclo_completo() {
    let d = pasta("ciclo");
    let rot = d.join("rotina.json");
    fs::write(d.join("gravacoes/coleta.json"), GRAV).unwrap();
    fs::write(d.join("gravacoes/vazio.json"), r#"{"eventos":[]}"#).unwrap();
    fs::write(&rot, r#"{"itens":[{"tipo":"script","script":"coleta","vezes":1}]}"#).unwrap();

    let l = listar(&rot);
    assert_eq!(l[0], Info { nome: "coleta".into(), eventos: 2, segundos: 12 });
    assert_eq!(l[1].nome, "vazio");

    assert_eq!(duplicar(&rot, "coleta").unwrap().as_deref(), Some("coleta_copia"));
    assert_eq!(duplicar(&rot, "coleta").unwrap().as_deref(), Some("coleta_copia2"));
    assert_eq!(duplicar(&rot, "nao_existe").unwrap(), None);

    assert_eq!(renomear(&rot, "coleta", "colheita!").unwrap(), "colheita");
    assert!(fs::read_to_string(&rot).unwrap().contains("colheita"));
    assert!(renomear(&rot, "colheita", "vazio").unwrap_err().contains("Já existe"));
    assert!(renomear(&rot, "principal", "x").is_err());
    assert_eq!(renomear(&rot, "colheita", "colheita").unwrap(), "colheita");

    apagar(&rot, "colheita").unwrap();
    assert!(!d.join("gravacoes/colheita.json").exists());
    assert!(d.join("gravacoes/colheita.bak.json").exists());
    assert!(listar(&rot).iter().all(|i| i.nome != "colheita" && !i.nome.ends_with(".bak")));

    let (n, caminho) = criar(&rot, "Meu Script").unwrap();
    assert_eq!(n, "Meu_Script");
    assert!(caminho.ends_with("Meu_Script.json"));
    assert!(criar(&rot, "vazio").is_err() && criar(&rot, "***").is_err());
    let _ = fs::remove_dir_all(&d);
}

#[test]
fn importar_recusa_vazios_e_evita_nomes_repetidos() {
    let d = pasta("imp");
    let rot = d.join("rotina.json");
    let fora = d.join("fora");
    fs::create_dir_all(&fora).unwrap();
    fs::write(fora.join("loja.json"), GRAV).unwrap();
    fs::write(fora.join("ruim.json"), "{}").unwrap();
    let a = vec![fora.join("loja.json"), fora.join("ruim.json")];
    let (ok, ruim) = importar(&rot, &a);
    assert_eq!((ok, ruim), (vec!["loja".to_string()], vec!["ruim.json".to_string()]));
    let (ok, _) = importar(&rot, &a[..1]);
    assert_eq!(ok, vec!["loja_2".to_string()]);
    let _ = fs::remove_dir_all(&d);
}
