use autoclick_core::rotina::{Ambiente, Resultado};
use autoclick_core::rotina_exec::{executar_arquivo, Opcoes, Palco};
use std::fs;
use std::path::Path;

#[derive(Default)]
struct F {
    t: f64,
    log: Vec<String>,
    rodou: Vec<(String, Option<String>)>,
    janela_ok: bool,
}
impl Ambiente for F {
    fn rodar(&mut self, _: &str) -> Resultado { Resultado::Ok }
    fn esperar_botao(&mut self, _: &str, _: f64, _: &str) -> Option<bool> { Some(true) }
    fn abortou(&mut self) -> bool { false }
    fn avisar(&mut self, _: &str, _: &str) {}
    fn agora(&mut self) -> f64 { self.t }
    fn dormir(&mut self, s: f64) { self.t += s }
    fn log(&mut self, t: &str) { self.log.push(t.into()) }
}
impl Palco for F {
    fn titulo_do_script(&mut self, c: &Path) -> Option<String> {
        if c.ends_with("a.json") { Some("Jogo A".into()) } else { None }
    }
    fn garantir_janela(&mut self, _: &str, _: f64) -> bool { self.janela_ok }
    fn reproduzir(&mut self, c: &Path, j: Option<&str>) -> Result<Resultado, String> {
        self.rodou.push((c.file_stem().unwrap().to_string_lossy().into(), j.map(String::from)));
        Ok(Resultado::Ok)
    }
    fn som(&mut self, _: &str) {}
    fn nome_parar(&self) -> String { "F9".into() }
}

fn montar(nome: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("ac_re_{}_{nome}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(d.join("gravacoes")).unwrap();
    fs::write(d.join("gravacoes/a.json"), "{}").unwrap();
    fs::write(d.join("gravacoes/b.json"), "{}").unwrap();
    fs::write(d.join("rotina.json"), r#"{"voltas":1,"pausa_entre_scripts":0,"itens":[{"tipo":"script","script":"a"},{"tipo":"script","script":"b"}]}"#).unwrap();
    d
}

#[test]
fn roda_scripts_com_a_janela_certa() {
    let d = montar("ok");
    let mut f = F { janela_ok: true, ..F::default() };
    let op = Opcoes { atraso: 2.0, janela: None, checar_janela: true, espera_janela: 5.0 };
    let r = executar_arquivo(&d.join("rotina.json"), &op, &mut f).unwrap();
    assert_eq!(r, Resultado::Ok);
    // b não tem janela própria: usa a primeira que algum script guardou
    assert_eq!(f.rodou, vec![("a".into(), Some("Jogo A".into())), ("b".into(), Some("Jogo A".into()))]);
    assert_eq!(f.log[0], "▶ Rotina: 2 item(ns), 0 intervalo(s), 1 volta(s).");
    assert_eq!(f.log[1], "Começando em 2... (F9 ou mouse no canto superior esquerdo para parar)");
    assert_eq!(f.log.last().unwrap(), "Rotina concluída.");
    let _ = fs::remove_dir_all(&d);
}

#[test]
fn janela_inativa_interrompe_e_sem_janela_erra() {
    let d = montar("jan");
    let mut f = F::default();
    let op = Opcoes { atraso: 0.0, janela: None, checar_janela: true, espera_janela: 5.0 };
    assert_eq!(executar_arquivo(&d.join("rotina.json"), &op, &mut f).unwrap(), Resultado::Interrompida);
    assert!(f.rodou.is_empty());
    fs::write(d.join("gravacoes/a.json"), "{}").unwrap();
    // sem checar janela e sem título: segue
    let op = Opcoes { checar_janela: false, ..op };
    let mut f = F::default();
    assert_eq!(executar_arquivo(&d.join("rotina.json"), &op, &mut f).unwrap(), Resultado::Ok);
    // rotina inválida
    fs::write(d.join("rotina.json"), r#"{"itens":[{"tipo":"script","script":"zz"}]}"#).unwrap();
    let e = executar_arquivo(&d.join("rotina.json"), &op, &mut F::default()).unwrap_err();
    assert!(e.starts_with("A rotina não pode rodar:\n  - "));
    let _ = fs::remove_dir_all(&d);
}
