//! Liga a rotina ao mundo real (porta de `rotina_exec.py`): valida, descobre a janela de cada
//! script, faz a contagem regressiva e entrega cada script ao reprodutor.

use crate::py::texto;
use crate::rotina::{self, Ambiente, Executor, Resultado, Rot};
use serde_json::Value;
use std::collections::HashMap;
use std::path::Path;

/// O que a rotina precisa do sistema, além do `Ambiente` do executor.
pub trait Palco: Ambiente {
    /// Janela guardada na gravação (já sem a janela do próprio AutoClick).
    fn titulo_do_script(&mut self, caminho: &Path) -> Option<String>;
    /// Traz a janela para a frente; `false` se não ficou ativa.
    fn garantir_janela(&mut self, titulo: &str, espera: f64) -> bool;
    /// Roda um script com a janela dada. `Err` = gravação sumiu / sem eventos.
    fn reproduzir(&mut self, caminho: &Path, janela: Option<&str>) -> Result<Resultado, String>;
    fn som(&mut self, evento: &str);
    fn nome_parar(&self) -> String;
}

pub struct Opcoes {
    pub atraso: f64,
    pub janela: Option<String>,
    pub checar_janela: bool,
    pub espera_janela: f64,
}

/// Adaptador: o executor chama `rodar` e isto vira `Palco::reproduzir`.
struct Ponte<'a> {
    palco: &'a mut dyn Palco,
    arquivo: &'a Path,
    titulos: HashMap<String, Option<String>>,
    janela: Option<String>,
    padrao: Option<String>,
}

impl Ponte<'_> {
    fn titulo_de(&self, nome: &str) -> Option<String> {
        self.janela.clone().or_else(|| self.titulos.get(nome).cloned().flatten()).or_else(|| self.padrao.clone())
    }
}

impl Ambiente for Ponte<'_> {
    fn rodar(&mut self, nome: &str) -> Resultado {
        let janela = self.titulo_de(nome);
        let caminho = rotina::caminho_do_script(self.arquivo, nome);
        match self.palco.reproduzir(&caminho, janela.as_deref()) {
            Ok(r) => r,
            Err(e) => {
                self.palco.log(&format!("  {e}"));
                Resultado::Falhou
            }
        }
    }
    fn esperar_botao(&mut self, b: &str, t: f64, ate: &str) -> Option<bool> {
        self.palco.esperar_botao(b, t, ate)
    }
    fn abortou(&mut self) -> bool {
        self.palco.abortou()
    }
    fn avisar(&mut self, m: &str, t: &str) {
        self.palco.avisar(m, t)
    }
    fn agora(&mut self) -> f64 {
        self.palco.agora()
    }
    fn dormir(&mut self, s: f64) {
        self.palco.dormir(s)
    }
    fn inicio_de_volta(&mut self, v: u32) {
        self.palco.inicio_de_volta(v)
    }
    fn fim_de_volta(&mut self, v: u32) {
        self.palco.fim_de_volta(v)
    }
    fn log(&mut self, t: &str) {
        self.palco.log(t)
    }
}

fn itens<'a>(rot: &'a Rot, chave: &str) -> &'a [Value] {
    rot.get(chave).and_then(Value::as_array).map_or(&[], Vec::as_slice)
}

pub fn executar_arquivo(arquivo: &Path, op: &Opcoes, palco: &mut dyn Palco) -> Result<Resultado, String> {
    let rot = rotina::ler(arquivo);
    let scripts = rotina::listar_scripts(arquivo);
    let nomes = scripts.iter().map(|(n, _)| n.clone()).collect();
    let problemas = rotina::validar(&rot, Some(&nomes));
    if !problemas.is_empty() {
        return Err(format!("A rotina não pode rodar:\n  - {}", problemas.join("\n  - ")));
    }
    let mut usados: Vec<String> = itens(&rot, "itens")
        .iter()
        .filter(|i| i.get("tipo").and_then(Value::as_str) == Some("script"))
        .map(|i| texto(i.get("script")))
        .collect();
    usados.extend(itens(&rot, "intervalos").iter().filter(|iv| iv.get("script").is_some_and(crate::py::verdadeiro)).map(|iv| texto(iv.get("script"))));
    let mut titulos = HashMap::new();
    let mut ordem = vec![];
    for n in usados {
        if let Some((_, caminho)) = scripts.iter().find(|(s, _)| *s == n) {
            if !titulos.contains_key(&n) {
                titulos.insert(n.clone(), palco.titulo_do_script(caminho));
                ordem.push(n);
            }
        }
    }
    let do_rot = rot.get("janela").map(|v| texto(Some(v)).trim().to_string()).filter(|s| !s.is_empty());
    let qualquer = ordem.iter().find_map(|n| titulos[n].clone());
    let padrao = op.janela.clone().or(do_rot).or(qualquer);
    if op.checar_janela && padrao.is_none() {
        return Err("Não sei qual é a janela do jogo: nenhum script da rotina guardou a janela e o campo \
'Janela do jogo' das Configurações está vazio.\n  Defina a janela em Configurações (ou regrave os scripts com ela definida); \
sem isso a rotina clicaria em qualquer janela que estiver na frente."
            .into());
    }
    let voltas = rot.get("voltas").map_or(0, |v| crate::py::como_i64(v).unwrap_or(0));
    palco.log(&format!(
        "▶ Rotina: {} item(ns), {} intervalo(s){}",
        itens(&rot, "itens").len(),
        itens(&rot, "intervalos").len(),
        if voltas != 0 { format!(", {voltas} volta(s).") } else { " em loop (F9 para parar).".into() }
    ));
    for i in (1..=op.atraso as i64).rev() {
        palco.log(&format!("Começando em {i}... ({} ou mouse no canto superior esquerdo para parar)", palco.nome_parar()));
        palco.som("tique");
        palco.dormir(1.0);
    }
    palco.som("repro_inicio");
    if let (Some(t), true) = (&padrao, op.checar_janela) {
        palco.log(&format!("Trazendo a janela '{t}' para a frente..."));
        if !palco.garantir_janela(t, op.espera_janela) {
            palco.log("Rotina interrompida: a janela do jogo não ficou ativa.");
            return Ok(Resultado::Interrompida);
        }
    }
    let mut ponte = Ponte { palco, arquivo, titulos, janela: op.janela.clone(), padrao };
    let res = Executor::novo(&rot, &mut ponte).executar();
    ponte.palco.som("repro_fim");
    ponte.palco.log(match res {
        Resultado::Ok => "Rotina concluída.",
        Resultado::Interrompida => "Rotina interrompida.",
        Resultado::Falhou => "Rotina parou por falha.",
    });
    Ok(res)
}
