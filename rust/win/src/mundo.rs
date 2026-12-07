//! O "mundo real" que o reprodutor, o gravador e a rotina do core usam no Windows.
//! Visão (achar botões na tela) NÃO está nesta versão: marcadores e esperas de botão são
//! ignorados com um aviso, e os cliques gravados saem sem nome de botão.

use crate::controle::Controle;
use crate::sistema as s;
use crate::teclas::{nome_tecla, vks_teclado_sem, VK_DIREITO, VK_ESQUERDO};
use autoclick_core::gravacao::Entrada;
use autoclick_core::py::{gravar_json, ler_json};
use autoclick_core::regras::{Ancora, Regiao};
use autoclick_core::reproducao::{reproduzir, Mundo, Opcoes};
use autoclick_core::rotina::{Ambiente, Resultado};
use autoclick_core::rotina_exec::Palco;
use serde_json::{json, Map, Value};
use std::collections::{BTreeSet, HashSet};
use std::path::Path;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

fn inicio() -> &'static Instant {
    static I: OnceLock<Instant> = OnceLock::new();
    I.get_or_init(Instant::now)
}

/// Ajustes de uma execução.
#[derive(Clone)]
pub struct Config {
    pub velocidade: f64,
    pub checar_janela: bool,
    pub espera_janela: f64,
    pub teclas: bool,
    /// Grava a roda do mouse (scroll).
    pub roda: bool,
    pub pasta: String,
    pub janela: Option<String>,
    pub nome_parar: String,
    pub som: autoclick_core::som::Som,
}

impl Default for Config {
    fn default() -> Self {
        Config { velocidade: 1.0, checar_janela: false, espera_janela: 60.0, teclas: true, roda: true, pasta: "botoes".into(), janela: None, nome_parar: "F9".into(), som: Default::default() }
    }
}

/// Toca o som do evento (se o grupo dele está ligado, ou sempre com `forcar`). Nunca dá erro:
/// som é só um aviso, então falhar em silêncio é melhor do que atrapalhar o clique.
pub fn tocar_evento(som: &autoclick_core::som::Som, evento: &str, forcar: bool) {
    let Some(wav) = som.wav(evento, forcar) else { return };
    crate::sistema::tocar_wav_memoria(wav);
}

pub struct Sistema {
    ctl: Arc<Controle>,
    saida: Box<dyn FnMut(&str) + Send>,
    pub cfg: Config,
    premidas: HashSet<i64>,
    vks: Vec<i64>,
    roda: Option<crate::roda::Roda>,
}

impl Sistema {
    pub fn novo(ctl: Arc<Controle>, cfg: Config, saida: Box<dyn FnMut(&str) + Send>) -> Self {
        inicio();
        let vks = vks_teclado_sem(&ctl.atalhos().map(crate::teclas::vk_de));
        Sistema { ctl, saida, cfg, premidas: HashSet::new(), vks, roda: None }
    }

    fn t(&self) -> f64 {
        inicio().elapsed().as_secs_f64()
    }
    fn dorme(&self, seg: f64) {
        std::thread::sleep(Duration::from_secs_f64(seg.max(0.0)));
    }
    fn parar(&self) -> bool {
        self.ctl.parar_pedido() || s::no_canto()
    }
    fn escreve(&mut self, texto: &str) {
        (self.saida)(texto);
    }
    fn espera_pausa(&mut self) -> Option<f64> {
        let t0 = self.t();
        while self.ctl.pausado() {
            if self.parar() {
                return None;
            }
            self.dorme(0.05);
        }
        Some(self.t() - t0)
    }
    fn janela_do_jogo(titulo: Option<&str>) -> Option<Regiao> {
        titulo.filter(|t| !t.is_empty()).and_then(s::rect_da_janela)
    }
}

// --------------------------------------------------------------------------- //
// Reprodução
// --------------------------------------------------------------------------- //
impl Mundo for Sistema {
    fn agora(&mut self) -> f64 {
        self.t()
    }
    fn dormir(&mut self, segundos: f64) {
        self.dorme(segundos)
    }
    fn abortar(&mut self) -> bool {
        self.parar()
    }
    fn pausado(&mut self) -> bool {
        self.ctl.pausado()
    }
    fn esperar_pausa(&mut self) -> Option<f64> {
        self.espera_pausa()
    }
    fn janela_ativa(&mut self, titulo: &str) -> bool {
        s::janela_ativa(titulo)
    }
    fn achar_janela(&mut self, titulo: &str) -> bool {
        s::achar_janela(titulo).is_some()
    }
    fn focar_janela(&mut self, titulo: &str) {
        if let Some(h) = s::achar_janela(titulo) {
            s::focar(h);
        }
    }
    fn rect_janela(&mut self, titulo: Option<&str>) -> Option<Regiao> {
        Self::janela_do_jogo(titulo)
    }
    fn mover_suave(&mut self, x: i64, y: i64, duracao: f64, passos: i64) {
        let ctl = self.ctl.clone();
        s::mover_suave(x, y, duracao, passos, &mut || ctl.parar_pedido() || s::no_canto());
    }
    fn mouse(&mut self, direito: bool, baixo: bool) {
        if baixo {
            self.ctl.contar_acao(); // cada clique ou início de arrasto conta como uma ação no histórico
        }
        s::botao(direito, baixo)
    }
    fn tecla(&mut self, vk: i64, baixo: bool) {
        s::tecla(vk, baixo)
    }
    fn roda(&mut self, lado: i64) {
        s::roda(lado)
    }
    fn aguardar_marcador(&mut self, ev: &Value, _titulo: Option<&str>) -> (Option<bool>, f64) {
        let b = ev.get("botao").and_then(Value::as_str).unwrap_or("?");
        self.escreve(&format!("  ⚠ Esta versão ainda não enxerga botões na tela: marcador [{b}] ignorado."));
        (Some(true), 0.0)
    }
    fn alerta(&mut self, titulo: &str, detalhe: &str) {
        self.escreve(&format!("⚠ {titulo}: {detalhe}"));
    }
    fn conferir_resolucao(&mut self, dados: &Map<String, Value>, _titulo: Option<&str>) -> Vec<String> {
        let (l, a) = s::tamanho_tela();
        let Some(t) = dados.get("tela") else { return vec![] };
        let (gl, ga) = (t.get("largura").and_then(Value::as_i64), t.get("altura").and_then(Value::as_i64));
        match (gl, ga) {
            (Some(gl), Some(ga)) if (gl, ga) != (l, a) => {
                vec![format!("A gravação foi feita em {gl}x{ga} e a tela agora é {l}x{a}; os cliques fixos podem errar.")]
            }
            _ => vec![],
        }
    }
    fn som(&mut self, evento: &str) {
        tocar_evento(&self.cfg.som, evento, false)
    }
    fn log(&mut self, texto: &str) {
        self.escreve(texto)
    }
}

// --------------------------------------------------------------------------- //
// Gravação
// --------------------------------------------------------------------------- //
impl Entrada for Sistema {
    fn agora(&mut self) -> f64 {
        self.t()
    }
    fn dormir(&mut self, segundos: f64) {
        self.dorme(segundos)
    }
    fn pedido_de_parar(&mut self) -> bool {
        self.parar()
    }
    fn botao_premido(&mut self, direito: bool) -> bool {
        s::tecla_pressionada(if direito { VK_DIREITO } else { VK_ESQUERDO })
    }
    fn posicao(&mut self) -> (i64, i64) {
        s::posicao()
    }
    fn titulo_sob_ponto(&mut self, x: i64, y: i64) -> Option<String> {
        s::titulo_sob_ponto(x, y)
    }
    fn titulo_ativo(&mut self) -> Option<String> {
        s::titulo_ativo()
    }
    fn rect_janela(&mut self, titulo: Option<&str>) -> Option<Regiao> {
        Self::janela_do_jogo(titulo)
    }
    fn varrer_teclas(&mut self, _agora: f64) -> Vec<(bool, i64)> {
        let mut mud = vec![];
        for &vk in &self.vks {
            let p = s::tecla_pressionada(vk);
            let tinha = self.premidas.contains(&vk);
            if p && !tinha {
                self.premidas.insert(vk);
                mud.push((true, vk));
            } else if !p && tinha {
                self.premidas.remove(&vk);
                mud.push((false, vk));
            }
        }
        mud
    }
    fn mouse_ligar(&mut self) -> bool {
        self.roda = crate::roda::Roda::ligar();
        self.roda.is_some()
    }
    fn clique_exato(&mut self, direito: bool, baixo: bool) -> Option<(i64, i64)> {
        self.roda.as_ref().and_then(|r| r.clique(direito, baixo))
    }
    fn varrer_roda(&mut self) -> Vec<(i64, i64, i64)> {
        self.roda.as_ref().map(|r| r.varrer()).unwrap_or_default()
    }
    fn mouse_desligar(&mut self) {
        self.roda = None;
    }
    fn teclas_premidas(&mut self) -> Vec<i64> {
        let mut v: Vec<i64> = self.premidas.iter().copied().collect();
        v.sort_unstable();
        v
    }
    fn nome_tecla(&mut self, vk: i64) -> String {
        nome_tecla(vk)
    }
    fn identificar(&mut self, _x: i64, _y: i64) -> Option<String> {
        None // sem visão nesta versão
    }
    fn ancora(&mut self, _nome: &str) -> Option<Ancora> {
        None
    }
    fn modificadores_de_parar(&mut self) -> BTreeSet<i64> {
        crate::teclas::modificadores_dos_atalhos(&self.ctl.atalhos())
    }
    fn tela(&mut self) -> Value {
        let (l, a) = s::tamanho_tela();
        json!({"largura": l, "altura": a, "dpi": s::dpi()})
    }
    fn criado(&mut self) -> String {
        s::agora_iso()
    }
    fn log(&mut self, texto: &str) {
        self.escreve(texto)
    }
    fn som(&mut self, evento: &str) {
        tocar_evento(&self.cfg.som, evento, false)
    }
}

// --------------------------------------------------------------------------- //
// Rotina
// --------------------------------------------------------------------------- //
impl Ambiente for Sistema {
    fn rodar(&mut self, _nome: &str) -> Resultado {
        Resultado::Falhou // a ponte da rotina chama `Palco::reproduzir`
    }
    fn esperar_botao(&mut self, botao: &str, _timeout: f64, _ate: &str) -> Option<bool> {
        self.escreve(&format!("  ⚠ Esta versão ainda não enxerga botões na tela: espera por [{botao}] ignorada."));
        Some(true)
    }
    fn abortou(&mut self) -> bool {
        self.parar()
    }
    fn avisar(&mut self, mensagem: &str, texto: &str) {
        self.escreve(&format!("⚠ {mensagem}: {texto}"));
    }
    fn agora(&mut self) -> f64 {
        self.t()
    }
    fn dormir(&mut self, segundos: f64) {
        self.dorme(segundos)
    }
    fn log(&mut self, texto: &str) {
        self.escreve(texto)
    }
}

impl Palco for Sistema {
    fn titulo_do_script(&mut self, caminho: &Path) -> Option<String> {
        let d = ler_json(caminho)?;
        let t = d.get("janela")?.get("titulo")?.as_str()?.to_string();
        (!t.is_empty() && !s::janela_propria(&t)).then_some(t)
    }
    fn garantir_janela(&mut self, titulo: &str, espera: f64) -> bool {
        let fim = self.t() + espera;
        loop {
            if s::janela_ativa(titulo) {
                return true;
            }
            if let Some(h) = s::achar_janela(titulo) {
                if s::focar(h) {
                    return true;
                }
            }
            if self.parar() || self.t() >= fim {
                return false;
            }
            self.dorme(0.5);
        }
    }
    fn reproduzir(&mut self, caminho: &Path, janela: Option<&str>) -> Result<Resultado, String> {
        let Some(Value::Object(dados)) = ler_json(caminho) else {
            return Err(format!("Não consegui ler a gravação '{}'.", caminho.display()));
        };
        let op = Opcoes {
            velocidade: self.cfg.velocidade,
            atraso: 0.0,
            loop_: None,
            pausa_loop: 0.0,
            janela: janela.map(String::from),
            checar_janela: self.cfg.checar_janela,
            espera_janela: self.cfg.espera_janela,
            teclas: self.cfg.teclas,
            pasta: self.cfg.pasta.clone(),
            auto_detect: false,
            som: false,
            nome_parar: self.cfg.nome_parar.clone(),
            manter_teclas: false,
        };
        reproduzir(&dados, &op, self)
    }
    fn som(&mut self, evento: &str) {
        tocar_evento(&self.cfg.som, evento, false)
    }
    fn nome_parar(&self) -> String {
        self.cfg.nome_parar.clone()
    }
}

/// Grava o arquivo da gravação (mesmo formato do Python).
pub fn salvar_gravacao(arquivo: &Path, dados: Map<String, Value>) -> std::io::Result<()> {
    gravar_json(arquivo, &Value::Object(dados))
}
