//! O "mundo real" do modo Automático no Windows: captura da tela, detecção (imagem ou OCR),
//! mouse real e relógio. A lógica do laço está em `autoclick_core::varredura`.

use crate::controle::Controle;
use crate::sistema as s;
use crate::{captura, ocr};
use autoclick_core::png::Img;
use autoclick_core::regras::{Hit, Regiao};
use autoclick_core::texto;
use autoclick_core::varredura::{Cenario, PedidoClique, Status};
use autoclick_core::visao::{detectar_imagens, ConfigEscala};
use std::sync::Arc;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Modo {
    Imagem,
    Texto,
    Auto,
}

impl Modo {
    pub fn de_texto(t: &str) -> Modo {
        match t {
            "texto" => Modo::Texto,
            "auto" => Modo::Auto,
            _ => Modo::Imagem,
        }
    }
}

/// O que a detecção precisa saber.
pub struct Deteccao {
    pub modo: Modo,
    pub confianca: f64,
    pub escala: ConfigEscala,
    /// Imagens dos botões (nome, imagem), para o modo imagem.
    pub modelos: Vec<(String, Img)>,
    /// Textos a procurar, para os modos texto e auto.
    pub palavras: Vec<String>,
}

/// Quem recebe o que o laço mostra: linhas do registro, andamento e foto ao vivo.
pub type AoTexto = Box<dyn FnMut(&str) + Send>;
pub type AoStatus = Box<dyn FnMut(&Status) + Send>;
pub type AoPrevia = Box<dyn FnMut(&Img, &[Hit]) + Send>;
/// Chamado com (motivo, texto) quando algo merece atenção.
pub type AoAlerta = Box<dyn FnMut(&str, &str) + Send>;

pub struct CenarioWin {
    ctl: Arc<Controle>,
    det: Deteccao,
    t0: Instant,
    saida: AoTexto,
    ao_status: AoStatus,
    ao_previa: AoPrevia,
    ao_alerta: Option<AoAlerta>,
}

impl CenarioWin {
    pub fn novo(ctl: Arc<Controle>, det: Deteccao, saida: AoTexto, ao_status: AoStatus, ao_previa: AoPrevia) -> Self {
        CenarioWin { ctl, det, t0: Instant::now(), saida, ao_status, ao_previa, ao_alerta: None }
    }

    /// Liga os avisos (balão do Windows, webhook...): quem chama decide o que fazer com cada alerta.
    pub fn com_alerta(mut self, f: AoAlerta) -> Self {
        self.ao_alerta = Some(f);
        self
    }

    fn parar(&self) -> bool {
        self.ctl.parar_pedido() || s::no_canto()
    }

    fn dorme(&self, segundos: f64) {
        // Em fatias curtas, para o Parar valer na hora.
        let fim = Instant::now() + Duration::from_secs_f64(segundos.max(0.0));
        while Instant::now() < fim {
            if self.parar() {
                return;
            }
            std::thread::sleep(Duration::from_millis(20).min(fim.saturating_duration_since(Instant::now())));
        }
    }

    fn mover(&self, x: i64, y: i64, duracao: f64, passos: i64) {
        let ctl = self.ctl.clone();
        s::mover_suave(x, y, duracao, passos, &mut || ctl.parar_pedido() || s::no_canto());
    }

    /// Afasta o cursor do botão para o hover não atrapalhar a próxima detecção.
    fn estacionar(&self, px: i64, py: i64, destino: Option<(i64, i64)>) {
        let (largura, altura) = s::tamanho_tela();
        let (mut ax, mut ay) = destino.unwrap_or((if px + 350 < largura - 20 { px + 350 } else { px - 350 }, py));
        // Evita os cantos da tela (o canto superior esquerdo pede para parar).
        ax = ax.clamp(20, (largura - 20).max(20));
        ay = ay.clamp(20, (altura - 20).max(20));
        self.dorme(0.1);
        self.mover(ax, ay, 0.25, 10);
    }

    /// Confere, com o mouse ao lado, que o botão continua onde foi detectado.
    fn ainda_no_lugar(&mut self, p: &PedidoClique) -> bool {
        let regiao = p.regiao.unwrap_or_else(s::limites_tela);
        let Some(img) = captura::capturar(regiao) else { return true };
        let (cx, cy) = p.hit.centro();
        let confianca = (self.det.confianca - 0.05).max(0.6);
        let agora = self.t0.elapsed().as_secs_f64();
        detectar_imagens(img, &self.det.modelos, confianca, &mut self.det.escala, agora)
            .iter()
            .any(|n| n.rotulo == p.hit.rotulo && (n.centro().0 - cx).abs() <= 8 && (n.centro().1 - cy).abs() <= 8)
    }
}

impl Cenario for CenarioWin {
    fn agora(&mut self) -> f64 {
        self.t0.elapsed().as_secs_f64()
    }

    fn dormir(&mut self, segundos: f64) {
        self.dorme(segundos)
    }

    fn parar_pedido(&mut self) -> bool {
        self.parar()
    }

    fn esperar_pausa(&mut self) -> Option<f64> {
        let t0 = Instant::now();
        while self.ctl.pausado() {
            if self.parar() {
                return None;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        Some(t0.elapsed().as_secs_f64())
    }

    fn rect_janela(&mut self, titulo: &str) -> Option<Regiao> {
        s::rect_da_janela(titulo)
    }

    fn capturar(&mut self, regiao: Option<Regiao>) -> Result<(Img, (i64, i64)), String> {
        match regiao {
            Some(r) => captura::capturar(r).map(|i| (i, (r.0, r.1))).ok_or_else(|| "não consegui capturar a janela".to_string()),
            None => captura::capturar_tudo().map(|(i, r)| (i, (r.0, r.1))).ok_or_else(|| "não consegui capturar a tela".to_string()),
        }
    }

    fn detectar(&mut self, img: &Img, agora: f64) -> Result<Vec<Hit>, String> {
        match self.det.modo {
            Modo::Imagem => Ok(detectar_imagens(img.clone(), &self.det.modelos, self.det.confianca, &mut self.det.escala, agora)),
            Modo::Texto => Ok(texto::procurar(&ocr::ler_linhas(img)?, &self.det.palavras)),
            Modo::Auto => Ok(texto::procurar_na_linha(&ocr::ler_linhas(img)?, &self.det.palavras)),
        }
    }

    fn escala_atual(&mut self) -> Option<f64> {
        self.det.escala.escala_atual()
    }

    fn janela_redimensionada(&mut self, fator: f64) {
        self.det.escala.janela_mudou(fator);
    }

    fn clicar(&mut self, p: &PedidoClique) -> Result<bool, String> {
        if self.parar() {
            return Ok(false);
        }
        let (px, py) = p.alvo;
        // 1) Garante que a janela do botão está em foco (senão o 1º clique só foca).
        if p.foco {
            s::focar_sob_ponto(px, py);
        }
        // 2) Aproxima por AO LADO do botão (sem hover) e reconfirma que ele ainda está ali.
        self.mover(p.lado_x, py, 0.25, 15);
        if p.conferir {
            self.dorme(0.05);
            if !self.ainda_no_lugar(p) {
                if p.estacionar {
                    self.estacionar(p.lado_x, py, p.destino_estacionar);
                }
                return Ok(false);
            }
        }
        // 3) Entra no botão com movimentos reais, para o jogo ativar o hover.
        self.mover(px, py, 0.2, 12);
        s::mover_real(px + 2, py);
        self.dorme(0.04);
        s::mover_real(px - 1, py);
        self.dorme(0.04);
        s::mover_real(px, py);
        self.dorme(p.espera_hover);
        let (rx, ry) = s::posicao();
        if (rx - px).abs() > 3 || (ry - py).abs() > 3 {
            s::mover_real(px, py);
            self.dorme(0.05);
        }
        // 4) Aperta, segura e solta. No arrasto, leva o cursor devagar até o destino antes de soltar.
        self.ctl.contar_acao();
        s::botao(false, true);
        self.dorme(p.hold);
        if let Some((dx, dy)) = p.arrastar_para {
            self.mover(dx, dy, 0.7, 35);
            self.dorme(0.2); // deixa o jogo registrar a posição de soltura
        }
        s::botao(false, false); // nunca deixa o botão preso
        if p.estacionar {
            self.estacionar(px, py, p.destino_estacionar);
        }
        Ok(true)
    }

    fn dentro_da_tela(&mut self, ponto: (i64, i64)) -> bool {
        let (vx, vy, vw, vh) = s::limites_tela();
        vx <= ponto.0 && ponto.0 < vx + vw && vy <= ponto.1 && ponto.1 < vy + vh
    }

    fn escrever(&mut self, texto: &str) {
        (self.saida)(texto);
    }

    fn alerta(&mut self, motivo: &str, texto: &str, _regiao: Option<Regiao>) {
        if let Some(f) = self.ao_alerta.as_mut() {
            f(motivo, texto);
        }
    }

    fn status(&mut self, st: &Status) {
        (self.ao_status)(st);
    }

    fn previa(&mut self, img: &Img, hits: &[Hit]) {
        (self.ao_previa)(img, hits);
    }
}
