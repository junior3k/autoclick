//! Testes do laço do modo Automático com um cenário falso (sem tela, sem mouse, sem relógio).

use autoclick_core::condicoes::{Etapa, Fluxo};
use autoclick_core::png::Img;
use autoclick_core::regras::{Hit, Regiao, Regra, Regras, Registro};
use autoclick_core::varredura::{detectar_uma, ficou_cinza, saturacao_media, Cenario, Opcoes, PedidoClique, Sorteio, Varredura};
use std::collections::VecDeque;

type Clique = (String, (i64, i64), Option<(i64, i64)>);

/// Cenário de mentira: cada captura entrega o próximo quadro; quando acabam, pede para parar.
struct Falso {
    t: f64,
    quadros: VecDeque<Vec<Hit>>,
    total: usize,
    capturas: usize,
    img: Img,
    img_apos_clique: Option<Img>,
    cliques: Vec<Clique>,
    textos: Vec<String>,
    janela: Option<Regiao>,
    janela_some: bool,
}

impl Falso {
    fn novo(quadros: Vec<Vec<Hit>>) -> Falso {
        let total = quadros.len();
        Falso { t: 1000.0, quadros: quadros.into(), total, capturas: 0, img: Img::nova(200, 200), img_apos_clique: None, cliques: vec![], textos: vec![], janela: None, janela_some: false }
    }
    fn rotulos(&self) -> Vec<&str> {
        self.cliques.iter().map(|c| c.0.as_str()).collect()
    }
}

impl Cenario for Falso {
    fn agora(&mut self) -> f64 {
        self.t
    }
    fn dormir(&mut self, s: f64) {
        self.t += s;
    }
    fn parar_pedido(&mut self) -> bool {
        self.capturas >= self.total
    }
    fn esperar_pausa(&mut self) -> Option<f64> {
        Some(0.0)
    }
    fn rect_janela(&mut self, _titulo: &str) -> Option<Regiao> {
        if self.janela_some {
            None
        } else {
            self.janela
        }
    }
    fn capturar(&mut self, _regiao: Option<Regiao>) -> Result<(Img, (i64, i64)), String> {
        Ok((self.img.clone(), (0, 0)))
    }
    fn detectar(&mut self, _img: &Img, _agora: f64) -> Result<Vec<Hit>, String> {
        self.capturas += 1;
        Ok(self.quadros.pop_front().unwrap_or_default())
    }
    fn clicar(&mut self, p: &PedidoClique) -> Result<bool, String> {
        self.cliques.push((p.hit.rotulo.clone(), p.alvo, p.arrastar_para));
        if let Some(i) = self.img_apos_clique.take() {
            self.img = i;
        }
        Ok(true)
    }
    fn escrever(&mut self, texto: &str) {
        self.textos.push(texto.to_string());
    }
}

fn hit(nome: &str, x: i64, y: i64) -> Hit {
    Hit::novo(x, y, 20, 10, nome)
}

fn opcoes() -> Opcoes {
    Opcoes { intervalo: 1.0, cooldown: 10.0, ..Opcoes::default() }
}

fn regras(lista: &[(&str, Regra)]) -> Regras {
    lista.iter().map(|(n, r)| (n.to_string(), r.clone())).collect()
}

fn regra(acao: &str) -> Regra {
    Regra { acao: acao.into(), ..Regra::default() }
}

fn varredura(op: Opcoes, r: Regras, fluxo: Option<Fluxo>) -> Varredura {
    let registro = Registro::novo(None, String::new).unwrap();
    Varredura::nova(op, r, registro, fluxo, 1000.0).com_sorteio(Sorteio::novo(7))
}

#[test]
fn clica_uma_vez_e_respeita_o_cooldown() {
    // O botão fica 5 ciclos à vista (1 s cada); o cooldown é de 10 s: só o primeiro clique vale.
    let quadros = (0..5).map(|_| vec![hit("ok", 10, 10)]).collect();
    let mut c = Falso::novo(quadros);
    let mut v = varredura(opcoes(), Regras::new(), None);
    let r = v.rodar(&mut c);
    assert_eq!(c.rotulos(), ["ok"]);
    assert_eq!(r.acoes, 1);
    assert_eq!(r.telemetria.cliques["ok"], 1);
    // O ponto de clique é o centro do botão.
    assert_eq!(c.cliques[0].1, (20, 15));
}

#[test]
fn cooldown_passa_e_clica_de_novo() {
    let quadros = (0..30).map(|_| vec![hit("ok", 10, 10)]).collect();
    let mut c = Falso::novo(quadros);
    let mut v = varredura(Opcoes { cooldown: 5.0, ..opcoes() }, Regras::new(), None);
    v.rodar(&mut c);
    assert!(c.cliques.len() >= 3, "{} cliques", c.cliques.len());
}

#[test]
fn limite_de_vezes_por_partida_e_marcador_de_inicio() {
    let r = regras(&[("coleta", Regra { vezes: 2, intervalo: Some(0.5), ..regra("clicar") }), ("inicio", regra("inicio"))]);
    // Coleta aparece sempre; a cada 3 ciclos o marcador "inicio" aparece e zera os contadores.
    let mut quadros = vec![];
    for i in 0..12 {
        let mut q = vec![hit("coleta", 10, 10)];
        if i == 6 {
            q.push(hit("inicio", 100, 100));
        }
        quadros.push(q);
    }
    let mut c = Falso::novo(quadros);
    let mut v = varredura(opcoes(), r, None);
    let res = v.rodar(&mut c);
    // 2 antes do marcador, mais 2 depois (e nunca o marcador em si).
    assert_eq!(c.rotulos(), ["coleta", "coleta", "coleta", "coleta"]);
    assert_eq!(res.telemetria.partidas, 2);
}

#[test]
fn requer_e_ignorar_se() {
    let r = regras(&[
        ("a", Regra { requer: vec!["b".into()], intervalo: Some(0.1), ..regra("clicar") }),
        ("c", Regra { ignorar_se: vec!["d".into()], intervalo: Some(0.1), ..regra("clicar") }),
        ("b", regra("marcador")),
        ("d", regra("marcador")),
    ]);
    let mut c = Falso::novo(vec![
        vec![hit("a", 0, 0), hit("c", 50, 0), hit("d", 90, 0)], // a sem b, c com d à vista: nada
        vec![hit("a", 0, 0), hit("b", 50, 0)],                  // a com b: clica em a
    ]);
    let mut v = varredura(Opcoes { cooldown: 0.0, ..opcoes() }, r, None);
    v.rodar(&mut c);
    assert_eq!(c.rotulos(), ["a"]);
}

#[test]
fn so_age_na_etapa_certa() {
    let r = regras(&[("coletar", Regra { etapa: Some("jogando".into()), intervalo: Some(0.1), ..regra("clicar") }), ("em_jogo", regra("marcador"))]);
    let fluxo = Fluxo::novo(vec![Etapa { nome: "jogando".into(), quando: vec!["em_jogo".into()], timeout: 0.0, ao_estourar: "avisar".into() }], 1000.0);
    let mut c = Falso::novo(vec![vec![hit("coletar", 0, 0)], vec![hit("coletar", 0, 0), hit("em_jogo", 60, 0)]]);
    let mut v = varredura(opcoes(), r, Some(fluxo));
    v.rodar(&mut c);
    assert_eq!(c.rotulos(), ["coletar"], "só depois de entrar na etapa");
    assert!(c.textos.iter().any(|t| t.contains("etapa: jogando")));
}

#[test]
fn para_no_limite_de_acoes() {
    let r = regras(&[("ok", Regra { intervalo: Some(0.1), ..regra("clicar") })]);
    let quadros = (0..20).map(|_| vec![hit("ok", 10, 10)]).collect();
    let mut c = Falso::novo(quadros);
    let mut v = varredura(Opcoes { max_cliques: 3, ..opcoes() }, r, None);
    let res = v.rodar(&mut c);
    assert_eq!(res.acoes, 3);
    assert!(c.textos.iter().any(|t| t.contains("Limite de ações")));
}

#[test]
fn arrasta_so_com_destino_conhecido_e_confirma_o_cinza() {
    // Botão colorido (vermelho) que fica cinza depois do arrasto: confirmado.
    let mut colorida = Img::nova(200, 200);
    for y in 0..200 {
        for x in 0..200 {
            colorida.definir(x, y, [0, 0, 255]);
        }
    }
    let mut cinza = Img::nova(200, 200);
    for y in 0..200 {
        for x in 0..200 {
            cinza.definir(x, y, [128, 128, 128]);
        }
    }
    let r = regras(&[("carta", Regra { destino: Some((150, 150)), intervalo: Some(0.1), confirmar_cinza: true, ..regra("arrastar") })]);
    let mut c = Falso::novo(vec![vec![hit("carta", 10, 10)]]);
    c.img = colorida;
    c.img_apos_clique = Some(cinza);
    let mut v = varredura(opcoes(), r, None);
    let res = v.rodar(&mut c);
    assert_eq!(c.cliques, vec![("carta".to_string(), (20, 15), Some((150, 150)))]);
    assert_eq!(res.telemetria.arrastos["carta"], 1);
    assert!(c.textos.iter().any(|t| t.contains("confirmado (ficou cinza)")), "{:?}", c.textos);
}

#[test]
fn desiste_depois_de_tentativas_sem_ficar_cinza() {
    let mut colorida = Img::nova(200, 200);
    for y in 0..200 {
        for x in 0..200 {
            colorida.definir(x, y, [0, 0, 255]);
        }
    }
    let r = regras(&[("carta", Regra { destino: Some((150, 150)), intervalo: Some(0.1), tentativas: 2, confirmar_cinza: true, ..regra("arrastar") })]);
    let quadros = (0..10).map(|_| vec![hit("carta", 10, 10)]).collect();
    let mut c = Falso::novo(quadros);
    c.img = colorida; // nunca fica cinza
    let mut v = varredura(opcoes(), r, None);
    let res = v.rodar(&mut c);
    assert_eq!(c.cliques.len(), 2, "tenta 2 vezes e desiste");
    assert_eq!(res.acoes, 0, "nada foi contado como feito");
    assert!(c.textos.iter().any(|t| t.contains("desisti após 2")));
}

#[test]
fn arrasto_espera_a_ancora_aparecer() {
    use autoclick_core::regras::Regra as R;
    let r = regras(&[
        ("carta", R { destino_ancora: Some(("mesa".into(), 5, 5)), intervalo: Some(0.1), confirmar_cinza: false, ..regra("arrastar") }),
        ("mesa", regra("ancora")),
    ]);
    let mut c = Falso::novo(vec![vec![hit("carta", 10, 10)], vec![hit("carta", 10, 10), hit("mesa", 100, 100)]]);
    let mut v = varredura(opcoes(), r, None);
    v.rodar(&mut c);
    assert_eq!(c.cliques.len(), 1, "só arrasta depois de ver a âncora");
    // âncora no centro (110, 105) + deslocamento (5, 5)
    assert_eq!(c.cliques[0].2, Some((115, 110)));
    assert!(c.textos.iter().any(|t| t.contains("destino indisponível")));
}

#[test]
fn escolha_um_clica_so_um_do_grupo() {
    let r = regras(&[
        ("c1", Regra { escolha: Some("primeiro".into()), grupo: Some("cartas".into()), ..regra("clicar") }),
        ("c2", Regra { escolha: Some("primeiro".into()), grupo: Some("cartas".into()), ..regra("clicar") }),
    ]);
    let mut c = Falso::novo(vec![vec![hit("c2", 80, 0), hit("c1", 10, 0)]]);
    let mut v = varredura(opcoes(), r, None);
    v.rodar(&mut c);
    assert_eq!(c.rotulos(), ["c1"], "o da esquerda");
}

#[test]
fn tela_de_erro_com_ao_ver_parar_encerra() {
    let r = regras(&[("erro_rede", Regra { ao_ver: "parar".into(), ..regra("erro") }), ("ok", Regra { intervalo: Some(0.1), ..regra("clicar") })]);
    let mut c = Falso::novo(vec![vec![hit("erro_rede", 0, 0), hit("ok", 50, 0)], vec![hit("ok", 50, 0)]]);
    let mut v = varredura(opcoes(), r, None);
    let res = v.rodar(&mut c);
    assert!(c.cliques.is_empty(), "para antes de agir");
    assert_eq!(res.motivo, "tela de erro");
}

#[test]
fn reconectar_recomeca_a_partida_e_desiste_de_tanto_tentar() {
    let r = regras(&[("caiu", Regra { ao_ver: "reconectar".into(), ..regra("erro") })]);
    // A tela de erro volta a cada 40 s (mais que os 30 s de "mesma tela"), 7 vezes: passa de 5 em 10 min.
    let mut quadros = vec![];
    for _ in 0..7 {
        quadros.push(vec![hit("caiu", 0, 0)]);
        for _ in 0..39 {
            quadros.push(vec![]);
        }
    }
    let mut c = Falso::novo(quadros);
    let mut v = varredura(Opcoes { janela_max: 0.0, ..opcoes() }, r, None);
    let res = v.rodar(&mut c);
    assert_eq!(res.motivo, "tela de erro");
    assert_eq!(res.telemetria.partidas, 6, "5 reconexões recomeçaram a partida");
    assert!(c.textos.iter().any(|t| t.contains("reconexão falhou")));
}

#[test]
fn janela_sumida_por_muito_tempo_encerra() {
    let mut c = Falso::novo(vec![vec![]; 3]);
    c.janela_some = true;
    // `capturar` nunca é chamado sem janela, então o cenário não pede parar sozinho: o limite é que encerra.
    c.total = usize::MAX;
    let op = Opcoes { titulo_janela: Some("Jogo".into()), janela_max: 3.0, ..opcoes() };
    let mut v = varredura(op, Regras::new(), None);
    let res = v.rodar(&mut c);
    assert_eq!(res.motivo, "janela sumiu");
    assert!(c.textos.iter().any(|t| t.contains("não encontrada")));
}

#[test]
fn inatividade_com_ao_travar_parar() {
    let quadros = (0..100).map(|_| vec![]).collect();
    let mut c = Falso::novo(quadros);
    let mut v = varredura(Opcoes { inatividade: 5.0, ao_travar: "parar".into(), ..opcoes() }, Regras::new(), None);
    let res = v.rodar(&mut c);
    assert_eq!(res.motivo, "travado");
    assert!(c.capturas < 100);
}

#[test]
fn tela_parada_com_ao_travar_parar() {
    // A imagem do cenário nunca muda: depois de 10 s o vigia dispara e encerra.
    let quadros = (0..200).map(|_| vec![]).collect();
    let mut c = Falso::novo(quadros);
    let mut v = varredura(Opcoes { tela_parada: 10.0, ao_travar: "parar".into(), ..opcoes() }, Regras::new(), None);
    let res = v.rodar(&mut c);
    assert_eq!(res.motivo, "tela parada");
    assert!(c.capturas < 20, "{}", c.capturas);
    assert!(res.telemetria.avisos.iter().any(|a| a.contains("tela parada")));
}

#[test]
fn tela_parada_so_avisa_uma_vez() {
    let quadros = (0..60).map(|_| vec![]).collect();
    let mut c = Falso::novo(quadros);
    let mut v = varredura(Opcoes { tela_parada: 10.0, ..opcoes() }, Regras::new(), None);
    let res = v.rodar(&mut c);
    assert_eq!(res.motivo, "parado");
    assert_eq!(c.textos.iter().filter(|t| t.contains("[ALERTA] tela parada")).count(), 1);
}

#[test]
fn tela_parada_desligada_por_padrao() {
    let quadros = (0..60).map(|_| vec![]).collect();
    let mut c = Falso::novo(quadros);
    let mut v = varredura(opcoes(), Regras::new(), None);
    v.rodar(&mut c);
    assert!(c.textos.iter().all(|t| !t.contains("tela parada")));
}

#[test]
fn resultado_traz_a_duracao() {
    let quadros = (0..10).map(|_| vec![]).collect();
    let mut c = Falso::novo(quadros);
    let mut v = varredura(opcoes(), Regras::new(), None);
    let res = v.rodar(&mut c);
    assert!(res.duracao >= 9.0 && res.duracao <= 12.0, "{}", res.duracao);
    assert_eq!(res.pausado, 0.0);
}

#[test]
fn duracao_maxima() {
    let quadros = (0..100).map(|_| vec![]).collect();
    let mut c = Falso::novo(quadros);
    let mut v = varredura(Opcoes { duracao: 10.0, ..opcoes() }, Regras::new(), None);
    v.rodar(&mut c);
    assert!(c.capturas >= 10 && c.capturas <= 12, "{}", c.capturas);
}

#[test]
fn detectar_uma_nao_clica() {
    let mut c = Falso::novo(vec![vec![hit("ok", 1, 2), hit("sair", 40, 2)]]);
    let d = detectar_uma(&mut c, None).unwrap();
    assert_eq!(d.hits.len(), 2);
    assert!(c.cliques.is_empty());
    c.janela_some = true;
    let e = detectar_uma(&mut c, Some("Jogo")).err().unwrap();
    assert!(e.contains("Não achei a janela"));
}

#[test]
fn saturacao_e_cinza() {
    let mut img = Img::nova(10, 10);
    for y in 0..10 {
        for x in 0..10 {
            img.definir(x, y, [0, 0, 255]);
        }
    }
    let h = Hit::novo(0, 0, 10, 10, "x");
    assert!((saturacao_media(&img, &h) - 255.0).abs() < 1e-9);
    assert_eq!(saturacao_media(&img, &Hit::novo(50, 50, 5, 5, "fora")), 0.0);
    assert_eq!(ficou_cinza(200.0, 50.0, 0.5), Some(true));
    assert_eq!(ficou_cinza(200.0, 150.0, 0.5), Some(false));
    assert_eq!(ficou_cinza(10.0, 0.0, 0.5), None, "já era pouco colorido");
}
