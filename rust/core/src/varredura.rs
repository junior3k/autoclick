//! Laço principal do modo Automático: olha a tela, acha os botões e age conforme as regras.
//! Mesmo comportamento do `varredura.py` do Autoclick em Python. Lógica pura: tudo o que toca
//! o sistema (captura, detecção, mouse, relógio) vem do `Cenario`, então dá para testar sem Windows.

use crate::condicoes::{permite, Fluxo, Visibilidade};
use crate::png::Img;
use crate::py::arredondar;
use crate::robustez::VigiaTela;
use crate::regras::{resolver_destino, Ancora, Escolhedor, Estado, Hit, Regiao, Regra, Regras, Registro, NAO_CLICAVEIS};
use std::collections::{BTreeMap, HashMap, VecDeque};

/// Tempo "morto" (segundos) para medir intervalos que ainda não aconteceram.
const NUNCA: f64 = -1e9;

// --------------------------------------------------------------------------- //
// Sorteio e variação dos tempos
// --------------------------------------------------------------------------- //
/// Gerador simples (xorshift): basta para espalhar tempos e variar o ponto do clique.
pub struct Sorteio(u64);

impl Sorteio {
    pub fn novo(semente: u64) -> Self {
        Sorteio(semente | 1)
    }

    /// Semente tirada do relógio.
    pub fn do_relogio() -> Self {
        let n = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(88_172_645_463_325_252, |d| d.as_nanos() as u64);
        Sorteio::novo(n)
    }

    /// Número em [0, 1).
    pub fn proximo(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }

    pub fn entre(&mut self, a: f64, b: f64) -> f64 {
        a + (b - a) * self.proximo()
    }
}

// --------------------------------------------------------------------------- //
// Opções, telemetria e vigilância
// --------------------------------------------------------------------------- //
#[derive(Clone, Debug)]
pub struct Opcoes {
    /// Título (parte) da janela do jogo; vazio = tela inteira.
    pub titulo_janela: Option<String>,
    pub intervalo: f64,
    pub cooldown: f64,
    /// 0 = sem limite.
    pub max_cliques: i64,
    /// Segundos; 0 = sem limite.
    pub duracao: f64,
    pub espera_hover: f64,
    pub hold: f64,
    pub deslocamento: (i64, i64),
    pub jitter: f64,
    pub foco: bool,
    pub estacionar: bool,
    pub destino_estacionar: Option<(i64, i64)>,
    /// Fração (0 a 0,9) de variação dos tempos de espera.
    pub variacao: f64,
    /// Segundos com a janela sumida antes de desistir; 0 = nunca.
    pub janela_max: f64,
    /// Segundos sem nenhuma ação antes de avisar/parar; 0 = desligado.
    pub inatividade: f64,
    /// `avisar` ou `parar`.
    pub ao_travar: String,
    /// Segundos com a tela sem mudar antes de avisar/parar (segue `ao_travar`); 0 = desligado.
    pub tela_parada: f64,
    /// Mostra no registro por que cada botão está esperando.
    pub depurar: bool,
    /// Modo imagem: anuncia a escala e confere o botão antes de clicar.
    pub imagem: bool,
}

impl Default for Opcoes {
    fn default() -> Self {
        Opcoes {
            titulo_janela: None,
            intervalo: 1.5,
            cooldown: 10.0,
            max_cliques: 0,
            duracao: 0.0,
            espera_hover: 0.25,
            hold: 0.08,
            deslocamento: (0, 0),
            jitter: 0.0,
            foco: true,
            estacionar: true,
            destino_estacionar: None,
            variacao: 0.0,
            janela_max: 120.0,
            inatividade: 0.0,
            ao_travar: "avisar".into(),
            tela_parada: 0.0,
            depurar: false,
            imagem: true,
        }
    }
}

/// Contadores da sessão (para o painel e o resumo final).
#[derive(Clone, Debug, Default)]
pub struct Telemetria {
    pub cliques: BTreeMap<String, i64>,
    pub arrastos: BTreeMap<String, i64>,
    pub falhas: BTreeMap<String, i64>,
    pub partidas: i64,
    pub avisos: Vec<String>,
    pub ultimo: String,
    pub escala: Option<f64>,
}

impl Telemetria {
    pub fn nova() -> Self {
        Telemetria { partidas: 1, ultimo: "-".into(), ..Default::default() }
    }
    pub fn clique(&mut self, botao: &str, arrasto: bool) {
        let d = if arrasto { &mut self.arrastos } else { &mut self.cliques };
        *d.entry(botao.to_string()).or_insert(0) += 1;
        self.ultimo = format!("{} em {botao}", if arrasto { "arrasto" } else { "clique" });
    }
    pub fn falha(&mut self, botao: &str) {
        *self.falhas.entry(botao.to_string()).or_insert(0) += 1;
    }
    pub fn aviso(&mut self, msg: &str) {
        self.avisos.push(format!("{} {msg}", hora()));
        if self.avisos.len() > 50 {
            self.avisos.remove(0);
        }
    }
    pub fn nova_partida(&mut self) {
        self.partidas += 1;
    }
    pub fn total_cliques(&self) -> i64 {
        self.cliques.values().sum::<i64>() + self.arrastos.values().sum::<i64>()
    }
}

/// O que a tela de acompanhamento mostra (enviado ~1 vez por segundo).
#[derive(Clone, Debug, PartialEq)]
pub struct Status {
    pub segundos: f64,
    pub partida: i64,
    pub acoes: i64,
    pub ultimo: String,
    pub etapa: Option<String>,
    pub escala: Option<f64>,
    pub avisos: usize,
}

/// Hora local "HH:MM:SS" para as mensagens.
pub fn hora() -> String {
    chrono::Local::now().format("%H:%M:%S").to_string()
}

/// Avisa quando a detecção parece estar piorando.
pub struct Saude {
    sem_deteccao: f64,
    queda_score: f64,
    salto_escala: f64,
    scores: HashMap<String, VecDeque<f64>>,
    referencia: HashMap<String, f64>,
    ultima_deteccao: f64,
    escala_ref: Option<f64>,
    ultimo_aviso: HashMap<String, f64>,
}

impl Saude {
    pub fn nova(agora: f64) -> Self {
        Saude {
            sem_deteccao: 60.0,
            queda_score: 0.07,
            salto_escala: 0.15,
            scores: HashMap::new(),
            referencia: HashMap::new(),
            ultima_deteccao: agora,
            escala_ref: None,
            ultimo_aviso: HashMap::new(),
        }
    }

    fn emitir(&mut self, saida: &mut Vec<String>, chave: &str, msg: String, cada: f64, agora: f64) {
        if agora - self.ultimo_aviso.get(chave).copied().unwrap_or(NUNCA) >= cada {
            self.ultimo_aviso.insert(chave.to_string(), agora);
            saida.push(msg);
        }
    }

    /// Devolve os avisos novos (cada um no máximo de tempos em tempos).
    pub fn observar(&mut self, scores: &[(&str, f64)], escala: Option<f64>, agora: f64) -> Vec<String> {
        let mut saida = Vec::new();
        if !scores.is_empty() {
            self.ultima_deteccao = agora;
        } else if agora - self.ultima_deteccao > self.sem_deteccao {
            let m = format!("nenhum botão reconhecido há {}s (jogo em outra tela? janela errada? imagens desatualizadas?)", (agora - self.ultima_deteccao) as i64);
            self.emitir(&mut saida, "nada", m, 120.0, agora);
        }
        for (nome, sc) in scores {
            let q = self.scores.entry((*nome).to_string()).or_default();
            q.push_back(*sc);
            if q.len() > 20 {
                q.pop_front();
            }
            let media = q.iter().sum::<f64>() / q.len() as f64;
            let n = q.len();
            match self.referencia.get(*nome).copied() {
                None if n >= 5 => {
                    self.referencia.insert((*nome).to_string(), media);
                }
                Some(r) if n >= 5 && r - media > self.queda_score => {
                    let m = format!("a certeza de '{nome}' caiu de {r:.2} para {media:.2}: o visual do botão pode ter mudado (refaça a imagem do botão)");
                    self.emitir(&mut saida, &format!("score:{nome}"), m, 120.0, agora);
                }
                _ => {}
            }
        }
        if let Some(e) = escala {
            match self.escala_ref {
                None => self.escala_ref = Some(e),
                Some(r) if (e - r).abs() / r > self.salto_escala => {
                    let m = format!("a escala mudou de {r:.2} para {e:.2} (janela redimensionada? zoom do jogo?)");
                    self.emitir(&mut saida, "escala", m, 30.0, agora);
                    self.escala_ref = Some(e);
                }
                _ => {}
            }
        }
        saida
    }
}

/// Decide quando desistir: janela sumida por muito tempo, erros seguidos ou inatividade.
pub struct Vigilante {
    janela_max: f64,
    erros_max: i64,
    inatividade: f64,
    janela_sumiu: Option<f64>,
    erros: i64,
    ultima_acao: f64,
}

impl Vigilante {
    pub fn novo(janela_max: f64, erros_max: i64, inatividade: f64, agora: f64) -> Self {
        Vigilante { janela_max, erros_max, inatividade, janela_sumiu: None, erros: 0, ultima_acao: agora }
    }
    pub fn janela(&mut self, presente: bool, agora: f64) -> Option<String> {
        if presente {
            self.janela_sumiu = None;
            return None;
        }
        let desde = *self.janela_sumiu.get_or_insert(agora);
        if self.janela_max > 0.0 && agora - desde > self.janela_max {
            return Some(format!("a janela do jogo sumiu há mais de {}s (jogo fechado?)", crate::py::fmt_g(self.janela_max)));
        }
        None
    }
    pub fn erro(&mut self, msg: &str) -> Option<String> {
        self.erros += 1;
        (self.erros >= self.erros_max).then(|| format!("{} erros seguidos ao capturar/detectar (último: {msg})", self.erros))
    }
    pub fn ok(&mut self) {
        self.erros = 0;
    }
    pub fn acao(&mut self, agora: f64) {
        self.ultima_acao = agora;
    }
    /// O tempo em pausa não conta como inatividade.
    pub fn acao_adiada(&mut self, segundos: f64) {
        self.ultima_acao += segundos;
    }
    pub fn parado(&self, agora: f64) -> Option<String> {
        (self.inatividade > 0.0 && agora - self.ultima_acao > self.inatividade).then(|| format!("nenhuma ação há mais de {}s (jogo travado?)", crate::py::fmt_g(self.inatividade)))
    }
}

/// No máximo `maximo` reconexões em `janela` segundos; passou disso, desiste.
pub struct LimiteReconexao {
    pub maximo: usize,
    pub janela: f64,
    marcas: Vec<f64>,
}

impl LimiteReconexao {
    pub fn novo(maximo: usize, janela: f64) -> Self {
        LimiteReconexao { maximo, janela, marcas: vec![] }
    }
    /// `true` = pode tentar de novo; `false` = já passou do limite.
    pub fn registrar(&mut self, agora: f64) -> bool {
        let j = self.janela;
        self.marcas.retain(|t| agora - t <= j);
        self.marcas.push(agora);
        self.marcas.len() <= self.maximo
    }
}

// --------------------------------------------------------------------------- //
// Ações sobre a imagem
// --------------------------------------------------------------------------- //
/// Ponto exato do clique (pixels da imagem capturada): centro do botão + ajuste, que acompanha a escala do botão.
pub fn ponto_de_clique(h: &Hit, dx: i64, dy: i64) -> (i64, i64) {
    let (cx, cy) = h.centro();
    (cx + arredondar(dx as f64 * h.escala), cy + arredondar(dy as f64 * h.escala))
}

/// Saturação média (0-255) da região do botão. Botão cinza => perto de 0.
pub fn saturacao_media(img: &Img, h: &Hit) -> f64 {
    let (iw, ih) = (img.w as i64, img.h as i64);
    let (x0, y0) = (h.x.max(0), h.y.max(0));
    let (x1, y1) = ((h.x + h.w).min(iw), (h.y + h.h).min(ih));
    if x1 <= x0 || y1 <= y0 {
        return 0.0;
    }
    let (mut soma, mut n) = (0.0f64, 0u64);
    for y in y0..y1 {
        for x in x0..x1 {
            let [b, g, r] = img.pixel(x as usize, y as usize);
            let mx = b.max(g).max(r);
            let mn = b.min(g).min(r);
            if mx > 0 {
                soma += (255.0 * f64::from(mx - mn) / f64::from(mx)).round();
            }
            n += 1;
        }
    }
    soma / n as f64
}

/// `Some(true/false)` se a saturação caiu o bastante; `None` se não dá para decidir
/// (botão já pouco colorido antes: a comparação não prova nada).
pub fn ficou_cinza(antes: f64, depois: f64, queda: f64) -> Option<bool> {
    (antes >= 15.0).then_some(depois <= antes * queda)
}

// --------------------------------------------------------------------------- //
// O que o sistema precisa oferecer
// --------------------------------------------------------------------------- //
/// Um clique (ou arrasto) a executar.
#[derive(Clone, Debug)]
pub struct PedidoClique {
    pub hit: Hit,
    /// Ponto de tela onde clicar.
    pub alvo: (i64, i64),
    /// X de tela, ao lado do botão, de onde o mouse se aproxima (sem hover).
    pub lado_x: i64,
    pub espera_hover: f64,
    pub hold: f64,
    pub arrastar_para: Option<(i64, i64)>,
    pub foco: bool,
    pub estacionar: bool,
    pub destino_estacionar: Option<(i64, i64)>,
    /// Região de tela capturada neste ciclo e sua origem (para conferir o botão antes de clicar).
    pub regiao: Option<Regiao>,
    pub origem: (i64, i64),
    pub conferir: bool,
}

pub trait Cenario {
    /// Segundos (relógio qualquer, só cresce).
    fn agora(&mut self) -> f64;
    fn dormir(&mut self, segundos: f64);
    /// Pediram para parar (botão, tecla ou canto da tela).
    fn parar_pedido(&mut self) -> bool;
    /// Bloqueia enquanto pausado; devolve os segundos esperados, ou `None` se abortaram durante a pausa.
    fn esperar_pausa(&mut self) -> Option<f64>;
    fn rect_janela(&mut self, titulo: &str) -> Option<Regiao>;
    /// Copia a região (ou a tela toda) e devolve a imagem com a origem dela na tela.
    fn capturar(&mut self, regiao: Option<Regiao>) -> Result<(Img, (i64, i64)), String>;
    fn detectar(&mut self, img: &Img, agora: f64) -> Result<Vec<Hit>, String>;
    fn escala_atual(&mut self) -> Option<f64> {
        None
    }
    /// A janela do jogo mudou de largura por este fator.
    fn janela_redimensionada(&mut self, _fator: f64) {}
    /// `Ok(true)` clicou; `Ok(false)` o botão mudou de lugar e o clique foi cancelado.
    fn clicar(&mut self, pedido: &PedidoClique) -> Result<bool, String>;
    fn dentro_da_tela(&mut self, _ponto: (i64, i64)) -> bool {
        true
    }
    fn escrever(&mut self, texto: &str);
    /// Algo merece atenção (captura de tela, aviso externo…).
    fn alerta(&mut self, _motivo: &str, _texto: &str, _regiao: Option<Regiao>) {}
    fn status(&mut self, _s: &Status) {}
    fn previa(&mut self, _img: &Img, _hits: &[Hit]) {}
}

/// O que foi capturado neste ciclo.
pub struct Cena {
    pub img: Img,
    pub origem: (i64, i64),
    pub regiao: Option<Regiao>,
    pub rect_jogo: Option<Regiao>,
    pub hits: Vec<Hit>,
}

/// Resumo de uma varredura que terminou.
#[derive(Clone, Debug)]
pub struct Resultado {
    pub acoes: i64,
    pub motivo: String,
    pub telemetria: Telemetria,
    /// Segundos de trabalho (sem contar pausas) e de pausa.
    pub duracao: f64,
    pub pausado: f64,
}

pub struct Varredura {
    pub op: Opcoes,
    pub regras: Regras,
    pub registro: Registro,
    pub tel: Telemetria,
    pub estado: Estado,
    pub fluxo: Option<Fluxo>,
    pub acoes: i64,
    padrao: Regra,
    recentes: HashMap<String, f64>,
    avisos: HashMap<String, f64>,
    escolhedor: Escolhedor,
    ancoras: HashMap<String, Ancora>,
    vis: Visibilidade,
    saude: Saude,
    vig: Vigilante,
    limite_recon: LimiteReconexao,
    inicio: f64,
    inicio_real: f64,
    pausado: f64,
    vigia_tela: VigiaTela,
    ultimo_status: f64,
    rect_anterior: Option<Regiao>,
    escala_anunciada: Option<f64>,
    janela_sumida: bool,
    encerrar: bool,
    motivo: String,
    sorteio: Sorteio,
}

impl Varredura {
    pub fn nova(op: Opcoes, regras: Regras, registro: Registro, fluxo: Option<Fluxo>, agora: f64) -> Self {
        let vig = Vigilante::novo(op.janela_max, 5, op.inatividade, agora);
        let op_tela = op.tela_parada;
        Varredura {
            op,
            regras,
            registro,
            tel: Telemetria::nova(),
            estado: Estado::default(),
            fluxo,
            acoes: 0,
            padrao: Regra::default(),
            recentes: HashMap::new(),
            avisos: HashMap::new(),
            escolhedor: Escolhedor::novo(2.0, 8.0),
            ancoras: HashMap::new(),
            vis: Visibilidade::default(),
            saude: Saude::nova(agora),
            vig,
            limite_recon: LimiteReconexao::novo(5, 600.0),
            inicio: agora,
            inicio_real: agora,
            pausado: 0.0,
            vigia_tela: VigiaTela::nova(op_tela),
            ultimo_status: NUNCA,
            rect_anterior: None,
            escala_anunciada: None,
            janela_sumida: false,
            encerrar: false,
            motivo: "concluído".into(),
            sorteio: Sorteio::do_relogio(),
        }
    }

    /// Troca o sorteio (para testes).
    pub fn com_sorteio(mut self, s: Sorteio) -> Self {
        self.sorteio = s;
        self
    }

    /// Espalha um tempo de espera: valor × (1 ± variação). Variação 0 = tempos exatos.
    fn v(&mut self, valor: f64) -> f64 {
        let f = self.op.variacao.clamp(0.0, 0.9);
        if f <= 0.0 || valor <= 0.0 {
            valor
        } else {
            valor * (1.0 + self.sorteio.entre(-f, f))
        }
    }

    fn regra(&self, rotulo: &str) -> &Regra {
        self.regras.get(rotulo).unwrap_or(&self.padrao)
    }

    fn dizer(&mut self, c: &mut dyn Cenario, texto: &str) {
        c.escrever(&format!("[{}] {texto}", hora()));
    }

    fn aviso_saude(&mut self, c: &mut dyn Cenario, msg: &str) {
        c.escrever(&format!("[{}] ⚠ {msg}", hora()));
        self.tel.aviso(msg);
    }

    /// Alerta no máximo uma vez a cada `cada` segundos.
    #[allow(clippy::too_many_arguments)]
    fn alertar(&mut self, c: &mut dyn Cenario, chave: &str, motivo: &str, texto: &str, cada: f64, regiao: Option<Regiao>, agora: f64) {
        let k = format!("alerta:{chave}");
        if agora - self.avisos.get(&k).copied().unwrap_or(NUNCA) >= cada {
            self.avisos.insert(k, agora);
            c.escrever(&format!("[ALERTA] {motivo}: {texto}"));
            self.tel.aviso(&format!("{motivo}: {texto}"));
            c.alerta(motivo, texto, regiao);
        }
    }

    /// Mensagem no registro, no máximo uma vez a cada `cada` segundos.
    fn avisar(&mut self, c: &mut dyn Cenario, chave: &str, msg: &str, cada: f64, agora: f64) {
        if agora - self.avisos.get(chave).copied().unwrap_or(NUNCA) >= cada {
            self.avisos.insert(chave.to_string(), agora);
            self.dizer(c, msg);
        }
    }

    // ---------------- ciclo ---------------- //
    /// Roda até alguém pedir para parar ou um limite ser atingido.
    pub fn rodar(&mut self, c: &mut dyn Cenario) -> Resultado {
        while !self.encerrar {
            self.ciclo(c);
        }
        self.registro.fechar();
        c.escrever(&format!("Fim. Total de ações: {}", self.acoes));
        self.enviar_status(c, true);
        let fim = c.agora();
        Resultado { acoes: self.acoes, motivo: self.motivo.clone(), telemetria: self.tel.clone(), duracao: (fim - self.inicio_real - self.pausado).max(0.0), pausado: self.pausado }
    }

    fn fim(&mut self, motivo: &str) {
        self.encerrar = true;
        self.motivo = motivo.to_string();
    }

    fn enviar_status(&mut self, c: &mut dyn Cenario, forcar: bool) {
        let agora = c.agora();
        if !forcar && agora - self.ultimo_status < 1.0 {
            return;
        }
        self.ultimo_status = agora;
        let s = Status {
            segundos: (agora - self.inicio).max(0.0),
            partida: self.estado.partida,
            acoes: self.acoes,
            ultimo: self.tel.ultimo.clone(),
            etapa: self.fluxo.as_ref().and_then(|f| f.atual.clone()),
            escala: self.tel.escala,
            avisos: self.tel.avisos.len(),
        };
        c.status(&s);
    }

    pub fn ciclo(&mut self, c: &mut dyn Cenario) {
        if !self.pode_seguir(c) {
            self.encerrar = true;
            return;
        }
        let Some(cena) = self.capturar(c) else { return };
        let agora = c.agora();
        if !self.observar(c, &cena, agora) {
            self.encerrar = true;
            return;
        }
        self.marcar_inicio(c, &cena.hits);
        let hits = self.escolhedor.filtrar(&cena.hits, &self.regras, agora);
        for h in hits {
            if !self.agir(c, &h, &cena, agora) {
                self.encerrar = true;
                return;
            }
        }
        self.enviar_status(c, false);
        let espera = self.v(self.op.intervalo);
        c.dormir(espera);
    }

    fn pode_seguir(&mut self, c: &mut dyn Cenario) -> bool {
        if c.parar_pedido() {
            c.escrever("Parado pelo botão da janela.");
            self.fim("parado");
            return false;
        }
        let Some(esperou) = c.esperar_pausa() else {
            c.escrever("Interrompido durante a pausa.");
            self.fim("parado");
            return false;
        };
        self.inicio += esperou; // tempo pausado não conta na duração
        if esperou > 0.0 {
            self.pausado += esperou;
            self.vigia_tela.recomecar();
        }
        self.vig.acao_adiada(esperou);
        let agora = c.agora();
        if self.op.duracao > 0.0 && agora - self.inicio > self.op.duracao {
            self.fim("concluído");
            return false;
        }
        if let Some(parado) = self.vig.parado(agora) {
            self.tel.aviso(&parado);
            if self.op.ao_travar == "parar" {
                self.dizer(c, &format!("{parado}; encerrando (ao travar: parar)."));
                self.fim("travado");
                return false;
            }
            self.avisar(c, "inatividade", &parado, 60.0, agora);
            self.alertar(c, "inatividade", "possível travamento", &parado, 600.0, None, agora);
        }
        true
    }

    /// `Ok((região a capturar, retângulo do jogo))`; `Err(())` = pular este ciclo.
    fn janela(&mut self, c: &mut dyn Cenario) -> Result<(Option<Regiao>, Option<Regiao>), ()> {
        let Some(titulo) = self.op.titulo_janela.clone().filter(|t| !t.is_empty()) else {
            return Ok((None, None));
        };
        let agora = c.agora();
        let Some(rect) = c.rect_janela(&titulo).filter(|r| r.2 > 0 && r.3 > 0) else {
            if let Some(fim) = self.vig.janela(false, agora) {
                self.dizer(c, &format!("{fim}; encerrando."));
                self.tel.aviso(&fim);
                c.alerta("janela sumiu", &fim, None);
                self.fim("janela sumiu");
                return Err(());
            }
            if !self.janela_sumida {
                self.dizer(c, &format!("janela '{titulo}' não encontrada (ou minimizada); aguardando..."));
            }
            self.janela_sumida = true;
            c.dormir(1.0);
            return Err(());
        };
        self.vig.janela(true, agora);
        if self.janela_sumida {
            self.dizer(c, "janela encontrada de novo.");
            self.janela_sumida = false;
        }
        if let Some(ant) = self.rect_anterior {
            if ant.2 != rect.2 && ant.2 > 0 {
                c.janela_redimensionada(rect.2 as f64 / ant.2 as f64);
                self.dizer(c, &format!("janela redimensionada ({}x{} -> {}x{}); reajustando a escala", ant.2, ant.3, rect.2, rect.3));
            }
        }
        self.rect_anterior = Some(rect);
        Ok((Some(rect), Some(rect)))
    }

    fn capturar(&mut self, c: &mut dyn Cenario) -> Option<Cena> {
        let (regiao, rect_jogo) = self.janela(c).ok()?;
        let agora = c.agora();
        let lido = c.capturar(regiao).and_then(|(img, origem)| c.detectar(&img, agora).map(|hits| (img, origem, hits)));
        let (img, origem, hits) = match lido {
            Ok(t) => t,
            Err(e) => {
                if let Some(fim) = self.vig.erro(&e) {
                    self.dizer(c, &format!("{fim}; encerrando."));
                    self.tel.aviso(&fim);
                    self.fim("erros seguidos");
                    return None;
                }
                self.avisar(c, "erro_cap", &format!("erro ao capturar/detectar ({e}); tentando de novo"), 5.0, agora);
                c.dormir(2.0);
                return None;
            }
        };
        self.vig.ok();
        c.previa(&img, &hits);
        if self.vigia_tela.olhar(&img, agora) {
            let msg = format!("a tela não muda há mais de {}s (jogo travado?)", crate::py::fmt_g(self.op.tela_parada));
            if self.op.ao_travar == "parar" {
                self.tel.aviso(&format!("tela parada: {msg}"));
                self.dizer(c, &format!("{msg}; encerrando (ao travar: parar)."));
                c.alerta("tela parada", &msg, regiao);
                self.fim("tela parada");
                return None;
            }
            self.alertar(c, "tela_parada", "tela parada", &msg, 600.0, regiao, agora);
        }
        Some(Cena { img, origem, regiao, rect_jogo, hits })
    }

    /// Visibilidade, saúde, fluxo, telas de erro e âncoras. `false` = encerrar.
    fn observar(&mut self, c: &mut dyn Cenario, cena: &Cena, agora: f64) -> bool {
        let esc = if self.op.imagem { c.escala_atual() } else { None };
        if let Some(e) = esc {
            if self.escala_anunciada.is_none_or(|a| (e - a).abs() > 0.01) {
                self.escala_anunciada = Some(e);
                self.dizer(c, &format!("escala dos botões: {e:.2}"));
            }
        }
        self.vis.atualizar(cena.hits.iter().map(|h| h.rotulo.as_str()), agora);
        let scores: Vec<(&str, f64)> = cena.hits.iter().map(|h| (h.rotulo.as_str(), h.score)).collect();
        for m in self.saude.observar(&scores, esc, agora) {
            self.aviso_saude(c, &m);
        }
        self.tel.escala = esc;
        if self.fluxo.is_some() {
            let visiveis = self.vis.agora_visiveis(agora);
            let (nova, est) = {
                let f = self.fluxo.as_mut().expect("fluxo presente");
                (f.observar(&visiveis, agora), f.estourou(agora))
            };
            if let Some(nova) = nova {
                self.dizer(c, &format!("etapa: {nova}"));
                self.registro.log("etapa", &nova, None, None, None, None, "");
            }
            if let Some((et, seg)) = est {
                let msg = format!("a etapa '{}' passou de {}s (ficou {seg:.0}s)", et.nome, crate::py::fmt_g(et.timeout));
                self.dizer(c, &format!("⚠ {msg} (ao_estourar: {})", et.ao_estourar));
                self.tel.aviso(&msg);
                self.alertar(c, &format!("etapa:{}", et.nome), "etapa demorou", &msg, 300.0, cena.regiao, agora);
                self.registro.log("timeout_etapa", &et.nome, None, None, None, None, &msg);
                if et.ao_estourar == "parar" {
                    self.fim("etapa estourou");
                    return false;
                }
                if et.ao_estourar == "reiniciar" {
                    self.estado.zerar();
                    self.tel.nova_partida();
                    if let Some(f) = self.fluxo.as_mut() {
                        f.recomecar(agora);
                    }
                }
            }
        }
        let mut parar = false;
        for h in &cena.hits {
            let r = self.regra(&h.rotulo).clone();
            if r.acao == "erro" {
                self.avisar(c, &format!("erro:{}", h.rotulo), &format!("tela de erro detectada: '{}' (ao_ver: {})", h.rotulo, r.ao_ver), 30.0, agora);
                self.tel.aviso(&format!("tela de erro: {}", h.rotulo));
                self.registro.log("erro_tela", &h.rotulo, None, None, None, None, &r.ao_ver);
                self.alertar(c, &format!("erro:{}", h.rotulo), "tela de erro", &format!("'{}' (ao_ver: {})", h.rotulo, r.ao_ver), 60.0, cena.regiao, agora);
                parar = parar || r.ao_ver == "parar";
                if r.ao_ver == "reconectar" && !self.reconectar(c, &h.rotulo, r.reconectar_com.as_deref(), agora) {
                    parar = true;
                }
            } else if r.acao == "ancora" {
                let (ax, ay) = (cena.origem.0 + h.centro().0, cena.origem.1 + h.centro().1);
                self.ancoras.insert(h.rotulo.clone(), (ax as f64, ay as f64, h.escala, h.escala, agora));
            }
        }
        if parar {
            c.escrever("Encerrando por causa da tela de erro.");
            self.fim("tela de erro");
            return false;
        }
        true
    }

    /// Tela de erro com `ao_ver: reconectar`: recomeça a partida (o botão de reconexão, se houver,
    /// é clicado pelo fluxo normal quando estiver à vista). `false` = desistir.
    fn reconectar(&mut self, c: &mut dyn Cenario, tela_erro: &str, botao: Option<&str>, agora: f64) -> bool {
        let chave = format!("reconectar:{tela_erro}");
        if agora - self.avisos.get(&chave).copied().unwrap_or(NUNCA) < 30.0 {
            return true; // a mesma tela já foi contada há pouco
        }
        self.avisos.insert(chave, agora);
        if !self.limite_recon.registrar(agora) {
            let texto = format!("mais de {} tentativas em {} min; encerrando", self.limite_recon.maximo, crate::py::fmt_g(self.limite_recon.janela / 60.0));
            c.escrever(&format!("[ALERTA] reconexão falhou: {texto}"));
            c.alerta("reconexão falhou", &texto, None);
            return false;
        }
        self.dizer(c, &format!("reconectando: recomeçando a partida{}.", botao.map(|b| format!(" (botão '{b}')")).unwrap_or_default()));
        self.estado.zerar();
        self.tel.nova_partida();
        if let Some(f) = self.fluxo.as_mut() {
            f.recomecar(agora);
        }
        true
    }

    /// Zera os contadores quando o marcador de início APARECE (não enquanto continua).
    fn marcar_inicio(&mut self, c: &mut dyn Cenario, hits: &[Hit]) {
        let visivel = hits.iter().any(|h| self.regra(&h.rotulo).acao == "inicio");
        if visivel && !self.estado.inicio_visivel {
            self.estado.zerar();
            let n = self.estado.partida;
            self.dizer(c, &format!("nova partida detectada (#{n}); contadores zerados"));
            self.registro.log("inicio_partida", "", None, None, None, None, &format!("partida {n}"));
            self.tel.nova_partida();
        }
        self.estado.inicio_visivel = visivel;
    }

    // ---------------- ação sobre um botão ---------------- //
    /// Devolve a chave de limite de tempo se o botão pode agir agora; `None` se não.
    fn liberado(&mut self, c: &mut dyn Cenario, h: &Hit, regra: &Regra, agora: f64) -> Option<String> {
        if NAO_CLICAVEIS.contains(&regra.acao.as_str()) || regra.auto_detect == Some(false) || self.estado.desistiu.contains(&h.rotulo) {
            return None;
        }
        if let Err(motivo) = permite(regra, &self.vis, self.fluxo.as_ref(), agora) {
            if self.op.depurar {
                self.avisar(c, &format!("cond:{}", h.rotulo), &format!("[depurar] {} esperando: {motivo}", h.rotulo), 5.0, agora);
            }
            return None;
        }
        if regra.vezes > 0 && self.estado.feitos.get(&h.rotulo).copied().unwrap_or(0) >= regra.vezes {
            return None;
        }
        let (cx, cy) = h.centro();
        let chave = if regra.intervalo.is_some() || regra.vezes > 0 { h.rotulo.clone() } else { format!("{}@{},{}", h.rotulo, cx.div_euclid(20), cy.div_euclid(20)) };
        let base = regra.intervalo.unwrap_or(self.op.cooldown);
        let mut espera = self.v(base);
        if regra.reiniciar_loop {
            espera = espera.max(5.0); // um clique por aparição
        }
        if agora - self.recentes.get(&chave).copied().unwrap_or(NUNCA) < espera {
            return None;
        }
        Some(chave)
    }

    /// Executa a regra do botão. `false` = encerrar (limite atingido).
    fn agir(&mut self, c: &mut dyn Cenario, h: &Hit, cena: &Cena, agora: f64) -> bool {
        let regra = self.regra(&h.rotulo).clone();
        let Some(chave) = self.liberado(c, h, &regra, agora) else { return true };
        let (dxr, dyr) = (self.op.deslocamento.0 + regra.offset.0, self.op.deslocamento.1 + regra.offset.1);
        let (cx, cy) = ponto_de_clique(h, dxr, dyr);
        let (sx, sy) = (cena.origem.0 + cx, cena.origem.1 + cy);
        let arrastando = regra.acao == "arrastar";
        let mut alvo: Option<(i64, i64)> = None;
        if arrastando {
            match resolver_destino(&regra, cena.rect_jogo, &self.ancoras, agora, 5.0) {
                Err(motivo) => {
                    self.avisar(c, &format!("dest:{}", h.rotulo), &format!("{}: destino indisponível ({motivo}); aguardando", h.rotulo), 10.0, agora);
                    return true;
                }
                Ok(a) => {
                    if !c.dentro_da_tela(a) {
                        self.avisar(c, &format!("dest:{}", h.rotulo), &format!("{}: destino {a:?} fora da tela; ação adiada", h.rotulo), 10.0, agora);
                        return true;
                    }
                    alvo = Some(a);
                }
            }
        }
        let checar_cinza = arrastando && regra.confirmar_cinza;
        let antes = if checar_cinza { saturacao_media(&cena.img, h) } else { 0.0 };
        let (mut px, mut py) = (sx, sy);
        if self.op.jitter > 0.0 {
            // Variação opcional (fração do tamanho do botão). Padrão: 0 = clique exato.
            px = cena.origem.0 + cx + arredondar(self.sorteio.entre(-self.op.jitter, self.op.jitter) * h.w as f64);
            py = cena.origem.1 + cy + arredondar(self.sorteio.entre(-self.op.jitter, self.op.jitter) * h.h as f64);
        }
        let espera_hover = self.v(self.op.espera_hover);
        let pedido = PedidoClique {
            hit: h.clone(),
            alvo: (px, py),
            lado_x: (cena.origem.0 + h.x - 40).max(20),
            espera_hover,
            hold: if arrastando { self.op.hold.max(0.15) } else { self.op.hold },
            arrastar_para: alvo,
            foco: self.op.foco,
            estacionar: self.op.estacionar,
            destino_estacionar: self.op.destino_estacionar,
            regiao: cena.regiao,
            origem: cena.origem,
            conferir: self.op.imagem,
        };
        let executou = match c.clicar(&pedido) {
            Ok(b) => b,
            Err(e) => {
                self.dizer(c, &format!("{}: não consegui clicar ({e})", h.rotulo));
                self.tel.falha(&h.rotulo);
                return true;
            }
        };
        let (x2, y2) = alvo.map_or((None, None), |a| (Some(a.0), Some(a.1)));
        if !executou {
            self.dizer(c, &format!("{}: botão mudou de lugar; ação cancelada", h.rotulo));
            self.registro.log("cancelado", &h.rotulo, Some(sx), Some(sy), None, None, "botão mudou de lugar");
            self.tel.falha(&h.rotulo);
            return true;
        }
        self.recentes.insert(chave, agora);
        self.vig.acao(agora);
        self.tel.clique(&h.rotulo, arrastando);
        if regra.escolha.is_some() {
            self.escolhedor.travar(h, &self.regras, agora);
        }
        let mut detalhe = String::new();
        if checar_cinza {
            let (ok, d) = self.confirmar_cinza(c, h, &regra, antes, cena, (sx, sy), alvo);
            detalhe = d;
            if !ok {
                return true;
            }
        }
        *self.estado.feitos.entry(h.rotulo.clone()).or_insert(0) += 1;
        self.acoes += 1;
        let tipo = if arrastando { "arrasto" } else { "clique" };
        let trajeto = alvo.map_or(String::new(), |a| format!(" -> ({}, {})", a.0, a.1));
        let extra = if detalhe.is_empty() { String::new() } else { format!("  [{detalhe}]") };
        self.dizer(c, &format!("{tipo} #{}: {} em ({sx}, {sy}){trajeto}{extra}", self.acoes, h.rotulo));
        self.registro.log(tipo, &h.rotulo, Some(sx), Some(sy), x2, y2, &detalhe);
        if regra.reiniciar_loop {
            self.estado.zerar();
            let n = self.estado.partida;
            self.dizer(c, &format!("'{}' clicado: ciclo reiniciado (partida #{n}); contadores zerados", h.rotulo));
            self.registro.log("inicio_partida", &h.rotulo, None, None, None, None, "reiniciar_loop");
            self.tel.nova_partida();
        }
        if self.op.max_cliques > 0 && self.acoes >= self.op.max_cliques {
            c.escrever("Limite de ações atingido.");
            self.fim("concluído");
            return false;
        }
        let pausa = self.sorteio.entre(0.3, 0.7);
        let pausa = self.v(pausa);
        c.dormir(pausa);
        true
    }

    /// `(seguir, detalhe)`. `seguir = false`: não ficou cinza, nada foi contado como feito.
    #[allow(clippy::too_many_arguments)]
    fn confirmar_cinza(&mut self, c: &mut dyn Cenario, h: &Hit, regra: &Regra, antes: f64, cena: &Cena, ponto: (i64, i64), alvo: Option<(i64, i64)>) -> (bool, String) {
        c.dormir(regra.espera_confirmacao);
        let depois = match c.capturar(cena.regiao) {
            Ok((img2, _)) => saturacao_media(&img2, h),
            Err(_) => antes,
        };
        let resultado = ficou_cinza(antes, depois, regra.queda_saturacao);
        let detalhe = format!("saturação {antes:.0}->{depois:.0}");
        let hora_txt = hora();
        let (x2, y2) = alvo.map_or((None, None), |a| (Some(a.0), Some(a.1)));
        match resultado {
            Some(false) => {
                self.tel.falha(&h.rotulo);
                let tent = self.estado.tentativas.get(&h.rotulo).copied().unwrap_or(0) + 1;
                self.estado.tentativas.insert(h.rotulo.clone(), tent);
                let msg = if tent >= regra.tentativas {
                    self.estado.desistiu.insert(h.rotulo.clone());
                    format!("não ficou cinza; desisti após {tent} tentativa(s)")
                } else {
                    format!("não ficou cinza; nova tentativa ({tent}/{})", regra.tentativas)
                };
                c.escrever(&format!("[{hora_txt}] {}: {msg} ({detalhe})", h.rotulo));
                self.registro.log("arrasto_nao_confirmado", &h.rotulo, Some(ponto.0), Some(ponto.1), x2, y2, &format!("{detalhe}; {msg}"));
                (false, detalhe)
            }
            None => {
                c.escrever(&format!("[{hora_txt}] {}: o botão já era pouco colorido, não dá para confirmar por cor; considerando feito", h.rotulo));
                (true, format!("{detalhe}; sem como confirmar por cor"))
            }
            Some(true) => (true, format!("{detalhe}; confirmado (ficou cinza)")),
        }
    }
}

// --------------------------------------------------------------------------- //
// Pré-visualização (uma captura só, sem clicar)
// --------------------------------------------------------------------------- //
/// Uma captura e a detecção dela, sem clicar em nada.
pub struct Detectado {
    pub img: Img,
    pub origem: (i64, i64),
    pub hits: Vec<Hit>,
    pub rect_jogo: Option<Regiao>,
}

pub fn detectar_uma(c: &mut dyn Cenario, titulo: Option<&str>) -> Result<Detectado, String> {
    let rect = match titulo.filter(|t| !t.is_empty()) {
        Some(t) => Some(c.rect_janela(t).filter(|r| r.2 > 0 && r.3 > 0).ok_or_else(|| format!("Não achei a janela “{t}” (aberta e sem minimizar)."))?),
        None => None,
    };
    let (img, origem) = c.capturar(rect)?;
    let agora = c.agora();
    let hits = c.detectar(&img, agora)?;
    Ok(Detectado { img, origem, hits, rect_jogo: rect })
}
