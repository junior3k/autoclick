use autoclick_win::instalar::*;
use std::fs;

fn pasta(n: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("ac_inst_{n}_{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn troca_e_volta_atras() {
    let d = pasta("a");
    let exe = d.join("autoclick-app.exe");
    fs::write(&exe, "v1").unwrap();
    fs::write(arquivo_novo(&exe), "v2").unwrap();
    trocar(&exe, &arquivo_novo(&exe), &arquivo_antigo(&exe)).unwrap();
    assert_eq!(fs::read_to_string(&exe).unwrap(), "v2");
    assert_eq!(fs::read_to_string(arquivo_antigo(&exe)).unwrap(), "v1");
    assert!(!arquivo_novo(&exe).exists());
    // a versão nova não abriu: volta a v1
    desfazer(&exe, &arquivo_antigo(&exe)).unwrap();
    assert_eq!(fs::read_to_string(&exe).unwrap(), "v1");
    assert!(!arquivo_antigo(&exe).exists());
    assert_eq!(fs::read_dir(&d).unwrap().count(), 1, "sem sobras");
}

#[test]
fn nova_versao_ausente_nao_mexe_em_nada() {
    let d = pasta("b");
    let exe = d.join("autoclick-app.exe");
    fs::write(&exe, "v1").unwrap();
    assert!(trocar(&exe, &arquivo_novo(&exe), &arquivo_antigo(&exe)).is_err());
    assert_eq!(fs::read_to_string(&exe).unwrap(), "v1");
}

#[test]
fn substitui_guarda_antiga() {
    let d = pasta("c");
    let exe = d.join("autoclick-app.exe");
    fs::write(&exe, "v2").unwrap();
    fs::write(arquivo_antigo(&exe), "v0 velha").unwrap();
    fs::write(arquivo_novo(&exe), "v3").unwrap();
    trocar(&exe, &arquivo_novo(&exe), &arquivo_antigo(&exe)).unwrap();
    assert_eq!(fs::read_to_string(arquivo_antigo(&exe)).unwrap(), "v2");
}
