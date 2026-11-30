use autoclick_core::pastas::*;
use std::fs;

#[test]
fn migra_arquivos_soltos_sem_sobrescrever() {
    let base = std::env::temp_dir().join(format!("ac_pastas_{}", std::process::id()));
    let _ = fs::remove_dir_all(&base);
    fs::create_dir_all(base.join("gravacoes")).unwrap();
    fs::write(base.join("autoclick_gui.json"), "{\"tema\":\"claro\"}").unwrap();
    fs::write(base.join("rotina.json"), "{}").unwrap();
    fs::write(base.join("gravacoes").join("coleta.json"), "{}").unwrap();

    let movidos = migrar(&base);
    assert_eq!(movidos.len(), 3);
    assert_eq!(fs::read_to_string(config_json(&base)).unwrap(), "{\"tema\":\"claro\"}");
    assert!(rotina_geral(&base).exists());
    assert!(pasta_geral(&base).join("gravacoes").join("coleta.json").exists());
    assert!(!base.join("autoclick_gui.json").exists() && !base.join("rotina.json").exists() && !base.join("gravacoes").exists());
    assert!(migrar(&base).is_empty(), "segunda vez não faz nada");

    // destino já existe: o antigo fica quieto
    fs::write(base.join("autoclick_gui.json"), "{\"tema\":\"escuro\"}").unwrap();
    assert!(migrar(&base).is_empty());
    assert!(base.join("autoclick_gui.json").exists());
    assert_eq!(fs::read_to_string(config_json(&base)).unwrap(), "{\"tema\":\"claro\"}");
}
