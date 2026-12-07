//! Gravador: grava cliques, arrastos e teclas (`gravacao.json`) e gera regras (`botoes.json`).
//!
//! Como o reprodutor, o gravador fala com o mundo pelo trait [`Entrada`]; o backend real
//! (estado do mouse e do teclado no Windows, janelas) fica em outro crate.

use crate::py::{arredondar, arredondar_n, como_f64, gravar_json, texto};
use crate::regras::{Ancora, Regiao};
use serde_json::{json, Map, Value};
use std::collections::BTreeSet;
use std::path::Path;

pub trait Entrada {
    fn agora(&mut self) -> f64;
    fn dormir(&mut self, segundos: f64);
    /// Atalho de parar apertado ou botão Parar da janela.
    fn pedido_de_parar(&mut self) -> bool;
    fn botao_premido(&mut self, direito: bool) -> bool;
    fn posicao(&mut self) -> (i64, i64);
    fn titulo_sob_ponto(&mut self, x: i64, y: i64) -> Option<String>;
    fn titulo_ativo(&mut self) -> Option<String>;
    fn rect_janela(&mut self, titulo: Option<&str>) -> Option<Regiao>;
    /// Teclas que mudaram desde a última chamada: `(baixo, vk)`.
    fn varrer_teclas(&mut self, agora: f64) -> Vec<(bool, i64)>;
    /// Teclas ainda apertadas.
    fn teclas_premidas(&mut self) -> Vec<i64>;
    fn nome_tecla(&mut self, vk: i64) -> String;
    /// Nome do botão (PNG) sob o ponto, visto há pouco.
    fn identificar(&mut self, x: i64, y: i64) -> Option<String>;
    fn ancora(&mut self, nome: &str) -> Option<Ancora>;
    /// Ctrl/Alt/Shift usados nos atalhos de parar/gravar (não são ação do jogo).
    fn modificadores_de_parar(&mut self) -> BTreeSet<i64>;
    fn tela(&mut self) -> Value;
    /// Data e hora local em ISO, sem fração.
    fn criado(&mut self) -> String;
    fn log(&mut self, texto: &str);
    /// Linha para o painel ao vivo.
    fn evento_vivo(&mut self, _linha: &str) {}
    fn gravacao_iniciada(&mut self, _t0: f64) {}
    fn som(&mut self, evento: &str);
    /// Liga a escuta do mouse durante a gravação (roda e posição exata dos cliques).
    /// `false` = não deu para ouvir (a gravação segue, lendo a posição por varredura).
    fn mouse_ligar(&mut self) -> bool {
        true
    }
    /// Posição exata do cursor no último apertar (`baixo`) ou soltar do botão, vista pelo sistema no
    /// instante do clique (a varredura de 5 ms pode pegar o cursor já alguns pixels adiante).
    /// Devolve cada posição uma só vez.
    fn clique_exato(&mut self, _direito: bool, _baixo: bool) -> Option<(i64, i64)> {
        None
    }
    /// Giros da roda desde a última chamada: `(passos, x, y)`; passos > 0 = para cima (longe de você).
    fn varrer_roda(&mut self) -> Vec<(i64, i64, i64)> {
        vec![]
    }
    fn mouse_desligar(&mut self) {}
}

#[derive(Clone, Debug)]
pub struct Params {
    /// Só para as mensagens (quem grava o arquivo é quem chama).
    pub arquivo: String,
    pub pasta: String,
    /// Quantos PNGs há na pasta de botões.
    pub n_pngs: usize,
    pub ancora: Option<String>,
    pub ancora_existe: bool,
    pub monitor: i64,
    /// 0 = até parar.
    pub duracao: f64,
    pub atraso: f64,
    pub limiar_arrasto: i64,
    pub janela: Option<String>,
    pub teclado: bool,
    /// Grava também a roda do mouse (evento `roda`).
    pub roda: bool,
    pub nome_parar: String,
}

impl Default for Params {
    fn default() -> Self {
        Params {
            arquivo: "gravacao.json".into(),
            pasta: "botoes".into(),
            n_pngs: 0,
            ancora: None,
            ancora_existe: false,
            monitor: 1,
            duracao: 0.0,
            atraso: 0.0,
            limiar_arrasto: 12,
            janela: None,
            teclado: true,
            roda: true,
            nome_parar: "F9".into(),
        }
    }
}

/// `mm:ss.mmm`
pub fn hora(t: f64) -> String {
    format!("{:02}:{:06.3}", (t / 60.0).floor() as i64, t % 60.0)
}

fn frac(x: i64, y: i64, rect: Option<Regiao>) -> Option<(f64, f64)> {
    let r = rect?;
    Some((arredondar_n((x - r.0) as f64 / r.2 as f64, 5), arredondar_n((y - r.1) as f64 / r.3 as f64, 5)))
}

struct Aberto {
    t: f64,
    x: i64,
    y: i64,
    botao: Option<String>,
    rect: Option<Regiao>,
}

/// Giros em sequência para o mesmo lado, com no máximo esta pausa entre eles, viram um evento só.
const JUNTAR_RODA: f64 = 0.35;

fn eh_roda(ev: &Value) -> bool {
    ev["tipo"] == "roda"
}

/// Cliques e arrastos (o que a contagem "clique(s)/arrasto(s)" mostra).
fn eh_ponteiro(ev: &Value) -> bool {
    ev["tipo"] != "tecla" && !eh_roda(ev)
}

fn f(v: &Value, k: &str) -> f64 {
    v.get(k).and_then(como_f64).unwrap_or(0.0)
}

/// Grava até o pedido de parar (ou até `duracao`). Devolve o conteúdo do arquivo de gravação.
pub fn gravar(p: &Params, e: &mut dyn Entrada) -> Map<String, Value> {
    if p.n_pngs > 0 {
        e.log(&format!("Identificando os botões da pasta '{}' ({} imagem(ns)) para dar nome aos cliques.", p.pasta, p.n_pngs));
    } else {
        e.log(&format!("Aviso: sem imagens em '{}'; os cliques serão gravados sem nome de botão.", p.pasta));
    }
    if let Some(a) = &p.ancora {
        if !p.ancora_existe {
            e.log(&format!("Aviso: não há '{a}.png' em '{}'; os arrastos não terão âncora.", p.pasta));
        }
    }
    let mut cancelado = false;
    for i in (1..=(p.atraso as i64)).rev() {
        if e.pedido_de_parar() {
            cancelado = true;
            break;
        }
        e.log(&format!("Começando em {i}..."));
        e.som("tique");
        e.dormir(1.0);
    }
    let mut titulo = p.janela.clone();
    let mut rect_ultimo = e.rect_janela(titulo.as_deref());
    let mut eventos: Vec<Value> = vec![];
    let mut abertos: [Option<Aberto>; 2] = [None, None];
    // (índice em `eventos`, instante do último giro, lado) da rolagem que ainda pode crescer
    let mut roda_aberta: Option<(usize, f64, i64)> = None;
    let t0;
    let t_fim_total;
    if cancelado || e.pedido_de_parar() {
        t0 = e.agora();
        t_fim_total = 0.0;
    } else {
        e.log(&format!(
            "● GRAVANDO. Jogue normalmente. Aperte {} para parar.{}",
            p.nome_parar,
            if p.teclado { " (teclas também são gravadas)" } else { "" }
        ));
        e.som("gravar_inicio");
        t0 = e.agora();
        e.gravacao_iniciada(t0);
        if !e.mouse_ligar() && p.roda {
            e.log("Aviso: não consegui ouvir a roda do mouse; o scroll não será gravado.");
        }

    let marca = |e: &mut dyn Entrada, t: f64, txt: &str| {
        e.log(&format!("[{}] {txt}", hora(t)));
        e.evento_vivo(&format!("{}  {txt}", hora(t)));
    };

    loop {
        let agora = e.agora();
        if e.pedido_de_parar() || (p.duracao != 0.0 && agora - t0 > p.duracao) {
            break;
        }
        for (idx, nome) in [(0usize, "esquerdo"), (1, "direito")] {
            let premido = e.botao_premido(idx == 1);
            if premido && abertos[idx].is_none() {
                let (x, y) = match e.clique_exato(idx == 1, true) {
                    Some(pt) => pt,
                    None => e.posicao(),
                };
                if titulo.is_none() {
                    titulo = e.titulo_sob_ponto(x, y).filter(|t| !t.is_empty());
                    if let Some(t) = &titulo {
                        e.log(&format!("Janela detectada: '{t}' (para outra, use --janela)."));
                    }
                }
                let rect = e.rect_janela(titulo.as_deref());
                abertos[idx] = Some(Aberto { t: agora - t0, x, y, botao: e.identificar(x, y), rect });
            } else if !premido {
                if let Some(a) = abertos[idx].take() {
                    let (x2, y2) = match e.clique_exato(idx == 1, false) {
                        Some(pt) => pt,
                        None => e.posicao(),
                    };
                    let rect_fim = e.rect_janela(titulo.as_deref());
                    rect_ultimo = rect_fim.or(a.rect).or(rect_ultimo);
                    let dur = (agora - t0) - a.t;
                    let arrasto = (((x2 - a.x) as f64).hypot((y2 - a.y) as f64)) >= p.limiar_arrasto as f64;
                    let tipo = if arrasto { "arrasto" } else { "clique" };
                    let mut ev = Map::new();
                    ev.insert("t".into(), json!(arredondar_n(a.t, 3)));
                    ev.insert("tipo".into(), json!(tipo));
                    ev.insert("mouse".into(), json!(nome));
                    ev.insert("x".into(), json!(a.x));
                    ev.insert("y".into(), json!(a.y));
                    ev.insert("x2".into(), json!(x2));
                    ev.insert("y2".into(), json!(y2));
                    ev.insert("duracao".into(), json!(arredondar_n(dur, 3)));
                    ev.insert("botao".into(), json!(a.botao));
                    if let Some((fx, fy)) = frac(a.x, a.y, a.rect) {
                        ev.insert("fx".into(), json!(fx));
                        ev.insert("fy".into(), json!(fy));
                    }
                    if let Some((fx, fy)) = frac(x2, y2, rect_fim) {
                        ev.insert("fx2".into(), json!(fx));
                        ev.insert("fy2".into(), json!(fy));
                    }
                    if let (Some(anc), true) = (&p.ancora, arrasto) {
                        match e.ancora(anc) {
                            Some(c) if agora - c.4 <= 20.0 && c.2 > 0.0 && c.3 > 0.0 => {
                                ev.insert(
                                    "ancora".into(),
                                    json!({"nome": anc, "dx": arredondar((x2 as f64 - c.0) / c.2), "dy": arredondar((y2 as f64 - c.1) / c.3)}),
                                );
                            }
                            _ => e.log(&format!("  Aviso: a âncora '{anc}' não estava visível; este arrasto fica sem âncora.")),
                        }
                    }
                    eventos.push(Value::Object(ev));
                    let suf = a.botao.as_ref().filter(|b| !b.is_empty()).map_or(String::new(), |b| format!("  [{b}]"));
                    if arrasto {
                        marca(e, a.t, &format!("arrasto {nome} ({},{}) -> ({x2},{y2}) em {dur:.2}s{suf}", a.x, a.y));
                    } else {
                        marca(e, a.t, &format!("clique {nome} em ({},{}){suf}", a.x, a.y));
                    }
                }
            }
        }
        if p.roda {
            for (passos, x, y) in e.varrer_roda() {
                if passos == 0 {
                    continue;
                }
                if titulo.is_none() {
                    titulo = e.titulo_sob_ponto(x, y).filter(|t| !t.is_empty());
                }
                let t_ev = agora - t0;
                let lado = passos.signum();
                let seta = if lado > 0 { "↑" } else { "↓" };
                match roda_aberta {
                    Some((i, ultimo, l)) if l == lado && t_ev - ultimo <= JUNTAR_RODA => {
                        let novo = eventos[i]["passos"].as_i64().unwrap_or(0) + passos;
                        let ini = f(&eventos[i], "t");
                        eventos[i]["passos"] = json!(novo);
                        eventos[i]["duracao"] = json!(arredondar_n(t_ev - ini, 3));
                        roda_aberta = Some((i, t_ev, l));
                    }
                    _ => {
                        let rect = e.rect_janela(titulo.as_deref());
                        rect_ultimo = rect.or(rect_ultimo);
                        let mut ev = Map::new();
                        ev.insert("t".into(), json!(arredondar_n(t_ev, 3)));
                        ev.insert("tipo".into(), json!("roda"));
                        ev.insert("passos".into(), json!(passos));
                        ev.insert("x".into(), json!(x));
                        ev.insert("y".into(), json!(y));
                        ev.insert("duracao".into(), json!(0.0));
                        if let Some((fx, fy)) = frac(x, y, rect) {
                            ev.insert("fx".into(), json!(fx));
                            ev.insert("fy".into(), json!(fy));
                        }
                        eventos.push(Value::Object(ev));
                        roda_aberta = Some((eventos.len() - 1, t_ev, lado));
                    }
                }
                marca(e, t_ev, &format!("roda {seta} ×{} em ({x},{y})", passos.abs()));
            }
        }
        if p.teclado {
            for (baixo, vk) in e.varrer_teclas(agora) {
                if titulo.is_none() {
                    titulo = e.titulo_ativo().filter(|t| !t.is_empty());
                }
                let t_ev = agora - t0;
                let nome = e.nome_tecla(vk);
                eventos.push(json!({"t": arredondar_n(t_ev, 3), "tipo": "tecla", "tecla": nome, "vk": vk,
                                    "estado": if baixo { "baixo" } else { "cima" }}));
                marca(e, t_ev, &format!("tecla {nome} {}", if baixo { "↓" } else { "↑" }));
            }
        }
        e.dormir(0.005);
    }
    t_fim_total = e.agora() - t0;
    e.mouse_desligar();
    e.som("gravar_fim");
    }

    if p.teclado {
        let t_fim = arredondar_n(e.agora() - t0, 3);
        for vk in e.teclas_premidas() {
            let nome = e.nome_tecla(vk);
            eventos.push(json!({"t": t_fim, "tipo": "tecla", "tecla": nome, "vk": vk, "estado": "cima"}));
        }
    }
    let mods = e.modificadores_de_parar();
    if !mods.is_empty() {
        eventos.retain(|ev| {
            let tecla = ev["tipo"] == "tecla";
            let vk = ev["vk"].as_i64().unwrap_or(-1);
            !(tecla && mods.contains(&vk) && f(ev, "t") >= t_fim_total - 1.5)
        });
    }
    eventos.sort_by(|a, b| f(a, "t").partial_cmp(&f(b, "t")).unwrap_or(std::cmp::Ordering::Equal));
    let ultimo_t = eventos.last().map_or(0.0, |ev| f(ev, "t"));
    let cauda = arredondar_n((t_fim_total - ultimo_t).max(0.0), 3);

    let mut dados = Map::new();
    dados.insert("versao".into(), json!(2));
    dados.insert("criado".into(), json!(e.criado()));
    dados.insert("monitor".into(), json!(p.monitor));
    dados.insert("janela".into(), json!({"titulo": titulo, "rect": rect_ultimo.map(|r| vec![r.0, r.1, r.2, r.3])}));
    dados.insert("tela".into(), e.tela());
    dados.insert("duracao_total".into(), json!(arredondar_n(t_fim_total.max(ultimo_t), 3)));
    dados.insert("cauda".into(), json!(cauda));
    dados.insert("eventos".into(), Value::Array(eventos.clone()));

    let n_mouse = eventos.iter().filter(|ev| eh_ponteiro(ev)).count();
    let n_roda = eventos.iter().filter(|ev| eh_roda(ev)).count();
    let teclas = eventos.len() - n_mouse - n_roda;
    let sem_nome = eventos.iter().filter(|ev| eh_ponteiro(ev) && ev["botao"].as_str().is_none_or(str::is_empty)).count();
    let janela = match &titulo {
        Some(t) => format!(" Janela: '{t}'."),
        None => " Sem janela identificada.".to_string(),
    };
    e.log(&format!(
        "\nGravação salva em '{}': {n_mouse} clique(s)/arrasto(s) ({sem_nome} sem nome de botão){} e {teclas} evento(s) de tecla.{janela}",
        p.arquivo,
        if n_roda > 0 { format!(", {n_roda} rolagem(ns) da roda") } else { String::new() }
    ));
    for l in resumo_teclas(&eventos, t_fim_total) {
        e.log(&l);
    }
    dados
}

/// Conferência pós-gravação: cada tecla com quantas vezes e em que tempos.
pub fn resumo_teclas(eventos: &[Value], total: f64) -> Vec<String> {
    let mut por: Vec<(String, Vec<f64>)> = vec![];
    for ev in eventos {
        if ev["tipo"] == "tecla" && ev["estado"] == "baixo" {
            let nome = texto(ev.get("tecla"));
            match por.iter_mut().find(|(n, _)| *n == nome) {
                Some((_, v)) => v.push(f(ev, "t")),
                None => por.push((nome, vec![f(ev, "t")])),
            }
        }
    }
    let n_mouse = eventos.iter().filter(|ev| eh_ponteiro(ev)).count();
    let n_teclas: usize = por.iter().map(|(_, v)| v.len()).sum();
    let mut linhas = vec![format!("\nConferência: gravação de {} | {n_mouse} clique(s)/arrasto(s) | {n_teclas} tecla(s) apertada(s)", hora(total))];
    por.sort_by(|a, b| a.1[0].partial_cmp(&b.1[0]).unwrap_or(std::cmp::Ordering::Equal));
    for (nome, ts) in &por {
        let mut mostra: String = ts.iter().take(6).map(|t| hora(*t)).collect::<Vec<_>>().join(", ");
        if ts.len() > 6 {
            mostra += &format!(" … (+{})", ts.len() - 6);
        }
        linhas.push(format!("  {nome}: {}× em {mostra}", ts.len()));
    }
    linhas
}

/// Transforma a gravação em regras no `botoes.json` (sem apagar as existentes).
/// Devolve as linhas de resumo para mostrar; `Err` se o arquivo atual está inválido.
pub fn gerar_regras(eventos: &[Value], config: &Path, sobrescrever: bool, janela: Option<&str>) -> Result<Vec<String>, String> {
    let c = config.display().to_string();
    let mut atual = Map::new();
    if config.is_file() {
        let txt = std::fs::read_to_string(config).map_err(|e| format!("{c}: {e}"))?;
        match serde_json::from_str::<Value>(&txt) {
            Err(e) => return Err(format!("{c}: JSON inválido ({e}); corrija antes de gerar regras.")),
            Ok(Value::Object(o)) => atual = o,
            Ok(_) => {}
        }
    }
    let mut novas: Vec<(String, Value)> = vec![];
    let (mut sem_nome, mut tem_janela, mut tem_fixo) = (0, false, false);
    let pos = |n: &[(String, Value)], k: &str| n.iter().position(|(a, _)| a == k);
    for ev in eventos {
        if ev["tipo"] == "tecla" || eh_roda(ev) {
            continue;
        }
        let Some(rot) = ev["botao"].as_str().filter(|s| !s.is_empty()) else {
            sem_nome += 1;
            continue;
        };
        if ev["tipo"] == "arrasto" {
            let destino = if let Some(a) = ev.get("ancora").filter(|a| a.is_object()) {
                let nome = texto(a.get("nome"));
                if pos(&novas, &nome).is_none() {
                    novas.push((nome.clone(), json!({"acao": "ancora"})));
                }
                json!({"ancora": a["nome"], "offset": [a["dx"], a["dy"]]})
            } else if ev.get("fx2").is_some() && ev.get("fy2").is_some() {
                tem_janela = true;
                json!({"janela": [ev["fx2"], ev["fy2"]]})
            } else {
                tem_fixo = true;
                json!([ev["x2"], ev["y2"]])
            };
            let regra = json!({"acao": "arrastar", "destino": destino, "vezes": 1});
            match pos(&novas, rot) {
                Some(i) => novas[i].1 = regra,
                None => novas.push((rot.to_string(), regra)),
            }
        } else if pos(&novas, rot).is_none() {
            novas.push((rot.to_string(), json!({"acao": "clicar"})));
        }
    }
    let (mut escritas, mut mantidas) = (vec![], vec![]);
    for (rot, regra) in novas {
        if atual.contains_key(&rot) && !sobrescrever {
            mantidas.push(rot);
            continue;
        }
        atual.insert(rot.clone(), regra);
        escritas.push(rot);
    }
    if let (Some(j), true) = (janela.filter(|j| !j.is_empty()), tem_janela) {
        if !atual.contains_key("_janela") {
            atual.insert("_janela".into(), json!(j));
        }
    }
    gravar_json(config, &Value::Object(atual)).map_err(|e| format!("{c}: {e}"))?;
    let mut l = vec![format!(
        "Regras em '{c}': {} gravada(s){}.",
        escritas.len(),
        if escritas.is_empty() { String::new() } else { format!(" ({})", escritas.join(", ")) }
    )];
    if !mantidas.is_empty() {
        l.push(format!("  Já existiam e foram mantidas: {} (use --sobrescrever para trocar).", mantidas.join(", ")));
    }
    if sem_nome > 0 {
        l.push(format!("  {sem_nome} evento(s) sem nome de botão não geraram regra (o clique não foi sobre nenhum PNG da pasta)."));
    }
    if tem_fixo {
        l.push("  Aviso: há destino(s) em coordenada FIXA de tela (a janela não foi identificada); grave de novo com --janela para o destino acompanhar a janela.".into());
    }
    if tem_janela {
        let j = janela.filter(|j| !j.is_empty()).map_or("\"Título\"".to_string(), |j| format!("\"{j}\""));
        l.push(format!("  Destino(s) relativos à janela: rode o programa com --janela {j} (ou use \"_janela\" no json)."));
    }
    Ok(l)
}
