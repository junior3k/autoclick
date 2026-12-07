//! Comandos chamados pela interface (contrato em `ui/LEIAME.md`).
//! Biblioteca de scripts e rotinas já funcionam; gravar/reproduzir entram na parte do motor.

use autoclick_core::gravacao::{gravar, Params};
use autoclick_core::reproducao::{reproduzir as reproduzir_dados, Opcoes};
use autoclick_core::rotina_exec::{executar_arquivo, Opcoes as OpcoesRotina};
use autoclick_core::som::Som;
use autoclick_core::{config_gui, historico, jogos, pastas, py, rotina, scripts};
use autoclick_win::controle::{Controle, Fase};
use autoclick_win::mundo::{salvar_gravacao, Config, Sistema};
use serde::Serialize;
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_dialog::DialogExt;

/// Para onde e como gravar a sessão no histórico quando a função terminar.
pub struct Registro {
    arq: PathBuf,
    modo: &'static str,
    jogo: String,
}

pub struct Estado {
    /// Pasta onde ficam `jogos/`, `rotina.json` e `gravacoes/` do jogo "geral".
    pub base: PathBuf,
    slug: Mutex<String>,
    /// Scripts criados na tela que ainda não têm gravação (aparecem na lista com 0 eventos).
    pendentes: Mutex<Vec<String>>,
    pub ctl: Arc<Controle>,
    /// A interface quer receber a posição do mouse (configuração "coordenadas" diferente de "oculto").
    pub coord: Arc<AtomicBool>,
    /// O que a página Gravar tem marcado (script, modo e voltas): é nisso que F10/F11 agem.
    selecao: Mutex<(String, String, i64)>,
    /// Desfazer/refazer do `botoes.json` do jogo escolhido.
    pub botoes_hist: Mutex<autoclick_core::botoes::Desfazer>,
}

impl Estado {
    pub fn novo() -> Self {
        let base = std::env::current_exe().ok().and_then(|p| p.parent().map(PathBuf::from)).unwrap_or_default();
        pastas::migrar(&base); // arquivos soltos da raiz → config/ e jogos/geral/
        // O jogo em uso fica guardado no `autoclick_gui.json` (campo "jogo"); sem ele vale o ambiente (ou o geral).
        let salvo = config_gui::ler(&pastas::config_json(&base)).get("jogo").and_then(Value::as_str).map(|s| s.trim().to_string()).unwrap_or_default();
        let slug = if !salvo.is_empty() && jogos::pasta_do(&salvo, &base.join(jogos::RAIZ)).join(jogos::ARQ_JOGO).is_file() { salvo } else { jogos::slug_ativo() };
        Estado { base, slug: Mutex::new(slug), pendentes: Mutex::new(vec![]), ctl: Arc::new(Controle::default()), coord: Arc::new(AtomicBool::new(false)), selecao: Mutex::new((String::new(), "uma".into(), 1)), botoes_hist: Mutex::new(Default::default()) }
    }

    /// Jogo em uso (`geral` ou o nome da pasta em `jogos/`).
    pub(crate) fn slug_atual(&self) -> String {
        let s = self.slug.lock().map(|s| s.clone()).unwrap_or_default();
        if s.is_empty() { jogos::GERAL.to_string() } else { s }
    }

    pub(crate) fn trocar_slug(&self, novo: &str) {
        if let Ok(mut s) = self.slug.lock() {
            *s = novo.to_string();
        }
    }

    pub fn config_json(&self) -> PathBuf {
        pastas::config_json(&self.base)
    }

    pub fn atualizar_coord(&self) {
        let cfg = config_gui::ler(&self.config_json());
        self.coord.store(config_gui::texto(&cfg, "coordenadas", "rodape") != "oculto", Ordering::Relaxed);
    }

    /// Passa as teclas de atalho escolhidas (ou F8/F9) para o vigia e para o gravador.
    pub fn atualizar_atalhos(&self) {
        use autoclick_win::teclas::empacotar_texto;
        let cfg = config_gui::ler(&self.config_json());
        self.ctl.definir_atalhos(config_gui::ATALHOS.map(|(q, _, padrao, _)| empacotar_texto(config_gui::atalho(&cfg, q)).or_else(|| empacotar_texto(padrao)).unwrap_or(0)));
    }

    pub(crate) fn registro(&self, modo: &'static str) -> Registro {
        let jogo = self.slug.lock().map(|s| s.clone()).unwrap_or_default();
        Registro { arq: historico::arquivo(&self.base), modo, jogo: if jogo.is_empty() { jogos::GERAL.into() } else { jogo } }
    }

    /// Pasta do jogo escolhido (`jogos/<jogo>/`); sem jogo, a do "geral".
    pub fn pasta_do_jogo(&self) -> PathBuf {
        let slug = self.slug.lock().map(|s| s.clone()).unwrap_or_default();
        jogos::pasta_do(if slug.is_empty() { jogos::GERAL } else { &slug }, &self.raiz())
    }

    pub(crate) fn raiz(&self) -> PathBuf {
        self.base.join(jogos::RAIZ)
    }

    pub(crate) fn rotina_json(&self) -> PathBuf {
        let slug = self.slug.lock().map(|s| s.clone()).unwrap_or_default();
        if slug.is_empty() || slug == jogos::GERAL {
            pastas::rotina_geral(&self.base)
        } else {
            jogos::pasta_do(&slug, &self.raiz()).join("rotina.json")
        }
    }
}

#[derive(Serialize)]
pub struct ScriptInfo {
    nome: String,
    eventos: i64,
    segundos: i64,
}

pub fn avisar(app: &AppHandle, texto: &str) {
    let hora = chrono::Local::now().format("%H:%M:%S").to_string();
    let _ = app.emit("motor", json!({"tipo": "log", "hora": hora, "texto": texto}));
}

#[tauri::command]
pub fn scripts_listar(e: State<Estado>) -> Vec<ScriptInfo> {
    let rot = e.rotina_json();
    let mut l: Vec<ScriptInfo> =
        scripts::listar(&rot).into_iter().map(|i| ScriptInfo { nome: i.nome, eventos: i.eventos, segundos: i.segundos }).collect();
    if let Ok(mut p) = e.pendentes.lock() {
        p.retain(|n| !l.iter().any(|i| &i.nome == n)); // já gravou: deixa de ser pendente
        l.extend(p.iter().map(|n| ScriptInfo { nome: n.clone(), eventos: 0, segundos: 0 }));
    }
    l
}

#[tauri::command]
pub fn jogo_atual(e: State<Estado>) -> Value {
    let slug = e.slug.lock().map(|s| s.clone()).unwrap_or_default();
    json!({"nome": jogos::nome_de(&slug, &e.raiz())})
}

#[tauri::command]
pub fn versao() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

#[tauri::command]
pub fn atalhos(e: State<Estado>) -> Value {
    let cfg = config_gui::ler(&e.config_json());
    Value::Object(config_gui::ATALHOS.iter().map(|(q, _, _, _)| (q.to_string(), json!(config_gui::atalho(&cfg, q)))).collect())
}

#[tauri::command]
pub fn script_criar(e: State<Estado>, nome: String) -> Result<String, String> {
    let (n, _) = scripts::criar(&e.rotina_json(), &nome)?;
    if let Ok(mut p) = e.pendentes.lock() {
        p.push(n.clone());
    }
    Ok(n)
}

#[tauri::command]
pub fn script_duplicar(e: State<Estado>, nome: String) -> Result<Option<String>, String> {
    scripts::duplicar(&e.rotina_json(), &nome)
}

#[tauri::command]
pub fn script_renomear(e: State<Estado>, de: String, para: String) -> Result<String, String> {
    let novo = scripts::renomear(&e.rotina_json(), &de, &para)?;
    if let Ok(mut p) = e.pendentes.lock() {
        for n in p.iter_mut().filter(|n| **n == de) {
            *n = novo.clone();
        }
    }
    Ok(novo)
}

#[tauri::command]
pub fn script_apagar(e: State<Estado>, nome: String) -> Result<(), String> {
    if let Ok(mut p) = e.pendentes.lock() {
        p.retain(|n| *n != nome);
    }
    scripts::apagar(&e.rotina_json(), &nome)
}

#[tauri::command]
pub async fn script_importar(app: AppHandle, e: State<'_, Estado>) -> Result<Option<String>, String> {
    let Some(escolhidos) = app.dialog().file().add_filter("Gravação (.json)", &["json"]).blocking_pick_files() else {
        return Ok(None);
    };
    let arquivos: Vec<PathBuf> = escolhidos.into_iter().filter_map(|f| f.into_path().ok()).collect();
    let (trazidos, recusados) = scripts::importar(&e.rotina_json(), &arquivos);
    if !trazidos.is_empty() {
        avisar(&app, &format!("✔ Importado: {}.", trazidos.join(", ")));
    }
    if !recusados.is_empty() {
        avisar(&app, &format!("⚠ Não parecem gravações (sem eventos) e foram ignorados: {}", recusados.join(", ")));
    }
    Ok(trazidos.into_iter().next())
}

#[tauri::command]
pub fn rotina_obter(e: State<Estado>) -> Value {
    Value::Object(rotina::ler(&e.rotina_json()))
}

#[tauri::command]
pub fn rotina_salvar(e: State<Estado>, rot: Map<String, Value>) -> Result<Vec<String>, String> {
    let arq = e.rotina_json();
    if let Some(pai) = arq.parent() {
        std::fs::create_dir_all(pai).map_err(|x| x.to_string())?;
    }
    rotina::salvar(&arq, &rot).map_err(|x| x.to_string())?;
    let nomes: HashSet<String> = rotina::listar_scripts(&arq).into_iter().map(|(n, _)| n).collect();
    Ok(rotina::validar(&rot, Some(&nomes)))
}

#[tauri::command]
pub fn rotina_simular(e: State<Estado>, rot: Map<String, Value>) -> Vec<(f64, String)> {
    let dur: BTreeMap<String, f64> = scripts::listar(&e.rotina_json()).into_iter().map(|i| (i.nome, i.segundos as f64)).collect();
    rotina::simular(&rot, &dur, 3600.0, 70)
}

// --- Motor: gravar e reproduzir ----------------------------------------------------------------
pub fn emitir_estado(app: &AppHandle, ctl: &Controle) {
    let estado = ctl.fase_visivel().como_texto();
    let _ = app.emit("motor", json!({"tipo": "estado", "estado": estado}));
    crate::bandeja::estado(app, estado);
}

pub(crate) fn sistema(app: &AppHandle, ctl: &Arc<Controle>, cfg: Config) -> Sistema {
    let a = app.clone();
    Sistema::novo(ctl.clone(), cfg, Box::new(move |t| avisar(&a, t)))
}

/// Ajustes lidos do `autoclick_gui.json` na hora de iniciar (valem a partir da próxima função iniciada).
pub(crate) struct Ajustes {
    pub(crate) cfg: Config,
    pub(crate) atraso: f64,
    pub(crate) pausa_loop: f64,
}

pub(crate) fn ajustes(e: &Estado) -> Ajustes {
    let c = config_gui::ler(&e.config_json());
    let janela = config_gui::livre(&c, "janela").trim().to_string();
    Ajustes {
        cfg: Config {
            velocidade: config_gui::numero(&c, "velocidade", 1.0),
            checar_janela: config_gui::booleano(&c, "checar_janela", true),
            teclas: config_gui::booleano(&c, "teclado", true),
            roda: config_gui::booleano(&c, "gravar_roda", true),
            janela: (!janela.is_empty()).then_some(janela),
            pasta: e.base.join("botoes").display().to_string(),
            som: Som::do_json(&c),
            ..Config::default()
        },
        atraso: config_gui::numero(&c, "atraso", 3.0),
        pausa_loop: config_gui::numero(&c, "pausa_loop", 1.0),
    }
}

/// Roda `tarefa` numa thread, avisando a tela quando começa e quando termina.
/// Roda a função em outra thread e, ao terminar, registra a sessão no histórico. A tarefa devolve
/// `Ok(Some(n))` com o nº de ações (gravação), `Ok(None)` para usar os cliques contados, ou `Err(motivo)`.
pub(crate) fn em_segundo_plano(app: &AppHandle, ctl: &Arc<Controle>, fase: Fase, reg: Registro, tarefa: impl FnOnce() -> Result<Option<i64>, String> + Send + 'static) -> Result<(), String> {
    if !ctl.comecar(fase) {
        return Err("Já há uma gravação ou reprodução em andamento.".into());
    }
    emitir_estado(app, ctl);
    let (app, ctl) = (app.clone(), ctl.clone());
    std::thread::spawn(move || {
        let t0 = std::time::Instant::now();
        let r = tarefa();
        let motivo = match &r {
            Err(x) => format!("erro: {x}"),
            Ok(_) if ctl.parar_pedido() => "parado".to_string(),
            Ok(_) => "concluído".to_string(),
        };
        let acoes = match r {
            Ok(Some(n)) => n,
            _ => ctl.acoes(),
        };
        let s = historico::Sessao { modo: reg.modo, motivo: &motivo, jogo: &reg.jogo, segundos: t0.elapsed().as_secs_f64(), acoes };
        if let Err(x) = historico::registrar(&reg.arq, &s) {
            avisar(&app, &format!("⚠ Não consegui gravar o histórico: {x}"));
        }
        ctl.terminar();
        emitir_estado(&app, &ctl);
    });
    Ok(())
}

#[tauri::command]
pub fn gravar_iniciar(app: AppHandle, e: State<Estado>, nome: String) -> Result<(), String> {
    let rot = e.rotina_json();
    let destino = rotina::caminho_do_script(&rot, &nome);
    if let Some(pai) = destino.parent() {
        std::fs::create_dir_all(pai).map_err(|x| x.to_string())?;
    }
    let Ajustes { cfg, atraso, .. } = ajustes(&e);
    let n_pngs = std::fs::read_dir(&cfg.pasta).map_or(0, |d| d.flatten().filter(|f| f.path().extension().is_some_and(|x| x == "png")).count());
    let ctl = e.ctl.clone();
    let app2 = app.clone();
    let reg = e.registro("gravar");
    em_segundo_plano(&app, &ctl.clone(), Fase::Gravando, reg, move || {
        scripts::copia_de_seguranca(&destino);
        let p = Params { arquivo: destino.display().to_string(), pasta: cfg.pasta.clone(), n_pngs, atraso, janela: cfg.janela.clone(), teclado: cfg.teclas, roda: cfg.roda, ..Params::default() };
        let mut sis = sistema(&app2, &ctl, cfg);
        let dados = gravar(&p, &mut sis);
        let n = dados.get("eventos").and_then(Value::as_array).map_or(0, |v| v.iter().filter(|ev| ev.get("tipo").and_then(Value::as_str) != Some("tecla")).count() as i64);
        match salvar_gravacao(&destino, dados) {
            Ok(()) => Ok(Some(n)),
            Err(x) => {
                avisar(&app2, &format!("✖ Não consegui salvar a gravação: {x}"));
                Err(format!("não salvou: {x}"))
            }
        }
    })
}

/// Botão "Ouvir" das Configurações: toca o som do evento mesmo com o grupo desligado.
#[tauri::command]
pub fn som_ouvir(e: State<Estado>, evento: String) -> Result<(), String> {
    if !autoclick_core::som::EVENTOS.contains(&evento.as_str()) {
        return Err(format!("Som desconhecido: {evento}"));
    }
    let som = Som::do_json(&config_gui::ler(&e.config_json()));
    std::thread::spawn(move || autoclick_win::mundo::tocar_evento(&som, &evento, true));
    Ok(())
}

/// Escolhe o arquivo .wav do "Meu arquivo" (devolve o caminho, ou nada se cancelou).
#[tauri::command]
pub async fn som_escolher_arquivo(app: AppHandle) -> Result<Option<String>, String> {
    let Some(f) = app.dialog().file().add_filter("Som (.wav)", &["wav"]).blocking_pick_file() else { return Ok(None) };
    Ok(f.into_path().ok().map(|p| p.display().to_string()))
}

/// Botão "Mudar" de um atalho: espera a combinação (ou tecla) e devolve o texto dela, como "Ctrl+Shift+G"
/// (nada se apertou Esc ou demorou). Enquanto espera, os atalhos globais ficam parados.
#[tauri::command]
pub async fn atalho_capturar(app: AppHandle, e: State<'_, Estado>) -> Result<Option<String>, String> {
    let ctl = e.ctl.clone();
    ctl.capturando.store(true, Ordering::Relaxed);
    // Enquanto você segura Ctrl/Alt/Shift, a tela mostra as teclas acesas (evento `atalho`).
    let r = tauri::async_runtime::spawn_blocking(move || autoclick_win::sistema::capturar_atalho(10, &mut |t| { let _ = app.emit("motor", json!({"tipo": "atalho", "texto": t})); }))
        .await
        .map_err(|x| x.to_string());
    // Folga: a tecla escolhida ainda está apertada e não pode disparar o atalho recém-criado.
    let _ = tauri::async_runtime::spawn_blocking(|| std::thread::sleep(std::time::Duration::from_millis(250))).await;
    ctl.capturando.store(false, Ordering::Relaxed);
    r
}

/// A página Gravar avisa o que está marcado, para F10 (gravar) e F11 (reproduzir) agirem nisso.
#[tauri::command]
pub fn selecao_definir(e: State<Estado>, nome: Option<String>, modo: String, voltas: i64) {
    if let Ok(mut s) = e.selecao.lock() {
        *s = (nome.unwrap_or_default(), modo, voltas);
    }
}

#[tauri::command]
pub fn gravar_parar(e: State<Estado>) {
    e.ctl.pedir_parar();
}

#[tauri::command]
pub fn reproduzir(app: AppHandle, e: State<Estado>, nome: String, modo: String, voltas: i64) -> Result<(), String> {
    let caminho = rotina::caminho_do_script(&e.rotina_json(), &nome);
    let Some(Value::Object(dados)) = py::ler_json(&caminho) else {
        return Err(format!("Não encontrei a gravação “{nome}”. Grave primeiro."));
    };
    let loop_ = match modo.as_str() {
        "loop" => Some(0),
        "n" => Some(voltas.max(1)),
        _ => None,
    };
    let Ajustes { cfg, atraso, pausa_loop } = ajustes(&e);
    let ctl = e.ctl.clone();
    let app2 = app.clone();
    let reg = e.registro("reproduzir");
    em_segundo_plano(&app, &ctl.clone(), Fase::Reproduzindo, reg, move || {
        let op = Opcoes {
            velocidade: cfg.velocidade,
            atraso,
            loop_,
            pausa_loop,
            janela: cfg.janela.clone(),
            checar_janela: cfg.checar_janela,
            espera_janela: cfg.espera_janela,
            teclas: cfg.teclas,
            pasta: cfg.pasta.clone(),
            auto_detect: false,
            som: true,
            nome_parar: cfg.nome_parar.clone(),
            manter_teclas: false,
        };
        let mut sis = sistema(&app2, &ctl, cfg);
        match reproduzir_dados(&dados, &op, &mut sis) {
            Ok(rotina::Resultado::Falhou) => Err("falhou".into()),
            Ok(_) => Ok(None),
            Err(x) => {
                avisar(&app2, &format!("✖ {x}"));
                Err(x)
            }
        }
    })
}

#[tauri::command]
pub fn pausar(app: AppHandle, e: State<Estado>) {
    if e.ctl.fase() == Fase::Reproduzindo {
        let pausado = e.ctl.alternar_pausa();
        avisar(&app, if pausado { "⏸ Pausado." } else { "▶ Continuando." });
        emitir_estado(&app, &e.ctl);
    }
}

#[tauri::command]
pub fn parar(e: State<Estado>) {
    e.ctl.pedir_parar();
}

#[tauri::command]
pub fn rotina_iniciar(app: AppHandle, e: State<Estado>) -> Result<(), String> {
    let arq = e.rotina_json();
    let Ajustes { cfg, atraso, .. } = ajustes(&e);
    let ctl = e.ctl.clone();
    let app2 = app.clone();
    let reg = e.registro("rotina");
    em_segundo_plano(&app, &ctl.clone(), Fase::Reproduzindo, reg, move || {
        let op = OpcoesRotina { atraso, janela: cfg.janela.clone(), checar_janela: cfg.checar_janela, espera_janela: cfg.espera_janela };
        let mut sis = sistema(&app2, &ctl, cfg);
        match executar_arquivo(&arq, &op, &mut sis) {
            Ok(rotina::Resultado::Falhou) => Err("falhou".into()),
            Ok(_) => Ok(None),
            Err(x) => {
                avisar(&app2, &format!("✖ {x}"));
                Err(x)
            }
        }
    })
}

/// Página Histórico: sessões (as mais novas primeiro) e os totais dos últimos 7 dias.
#[tauri::command]
pub fn historico_obter(e: State<Estado>) -> Value {
    let todas = historico::ler(&historico::arquivo(&e.base));
    let a = historico::agregar(&todas, 7, None);
    let recentes: Vec<Value> = todas.iter().rev().take(200).map(|s| Value::Object(s.clone())).collect();
    json!({
        "totais": {"sessoes": a.sessoes, "acoes": a.acoes, "partidas": a.partidas, "falhas": a.falhas, "segundos": a.segundos},
        "por_dia": a.por_dia,
        "sessoes": recentes,
    })
}

/// Exporta todas as sessões em CSV (devolve o caminho, ou nada se cancelou).
#[tauri::command]
pub async fn historico_exportar(app: AppHandle, e: State<'_, Estado>) -> Result<Option<String>, String> {
    let Some(f) = app.dialog().file().add_filter("Planilha (.csv)", &["csv"]).set_file_name("historico.csv").blocking_save_file() else { return Ok(None) };
    let caminho = f.into_path().map_err(|x| x.to_string())?;
    let texto = historico::csv(&historico::ler(&historico::arquivo(&e.base)));
    // BOM para o Excel reconhecer os acentos.
    std::fs::write(&caminho, format!("\u{feff}{texto}")).map_err(|x| x.to_string())?;
    Ok(Some(caminho.display().to_string()))
}

#[tauri::command]
pub fn historico_limpar(e: State<Estado>) -> Result<(), String> {
    historico::limpar(&historico::arquivo(&e.base)).map_err(|x| x.to_string())
}

/// Gravar ou reproduzir o script marcado na página Gravar; a mesma ação, se já está rodando, termina.
/// Usada pelos atalhos globais e pelo menu da bandeja.
pub fn alternar_gravar_ou_reproduzir(app: &AppHandle, ctl: &Arc<Controle>, gravar: bool) {
    let e = app.state::<Estado>();
    let (nome, modo, voltas) = e.selecao.lock().map(|s| s.clone()).unwrap_or_default();
    let (gravando, repro) = (ctl.fase() == Fase::Gravando, matches!(ctl.fase(), Fase::Reproduzindo | Fase::Pausado));
    let r = if (gravar && gravando) || (!gravar && repro) {
        ctl.pedir_parar();
        Ok(())
    } else if nome.is_empty() {
        Err("Escolha um script na página Gravar antes de usar o atalho.".to_string())
    } else if gravar {
        gravar_iniciar(app.clone(), e, nome)
    } else {
        reproduzir(app.clone(), e, nome, modo, voltas)
    };
    if let Err(x) = r {
        avisar(app, &format!("⚠ {x}"));
    }
}

/// Pausa ou continua a reprodução em andamento.
pub fn alternar_pausa(app: &AppHandle, ctl: &Arc<Controle>) {
    if ctl.fase() == Fase::Reproduzindo {
        let pausado = ctl.alternar_pausa();
        avisar(app, if pausado { "⏸ Pausado." } else { "▶ Continuando." });
        emitir_estado(app, ctl);
    }
}

/// Teclas globais em qualquer janela (consulta o estado das teclas): parar, pausar/continuar e,
/// com nada rodando, gravar e reproduzir o que a página Gravar tem marcado.
pub fn vigiar_atalhos(app: AppHandle, ctl: Arc<Controle>) {
    use autoclick_win::sistema::tecla_pressionada;
    use autoclick_win::teclas::atalho_apertado;
    std::thread::spawn(move || {
        let mut antes = [false; 5];
        loop {
            let vks = ctl.atalhos();
            if ctl.capturando.load(Ordering::Relaxed) {
                std::thread::sleep(std::time::Duration::from_millis(50));
                continue;
            }
            let agora: [bool; 5] = std::array::from_fn(|i| atalho_apertado(vks[i], &tecla_pressionada));
            let novo = |i: usize| agora[i] && !antes[i];
            if novo(1) {
                ctl.pedir_parar();
            }
            if novo(0) {
                alternar_pausa(&app, &ctl);
            }
            if novo(2) || novo(3) {
                alternar_gravar_ou_reproduzir(&app, &ctl, novo(2));
            }
            if novo(4) {
                // o editor de gravação (se estiver aberto) executa o próximo evento
                let _ = app.emit("editor_passo", ());
            }
            antes = agora;
            std::thread::sleep(std::time::Duration::from_millis(25));
        }
    });
}

#[tauri::command]
pub fn config_obter(e: State<Estado>) -> Value {
    e.atualizar_coord();
    Value::Object(config_gui::ler(&e.config_json()))
}

#[tauri::command]
pub fn config_definir(app: AppHandle, e: State<Estado>, chave: String, valor: Value) -> Result<Value, String> {
    let cfg = config_gui::definir(&e.config_json(), &chave, valor)?;
    e.atualizar_coord();
    e.atualizar_atalhos();
    crate::bandeja::sincronizar(&app, &cfg);
    Ok(Value::Object(cfg))
}

/// Manda a posição do mouse para a interface (~15 vezes por segundo, só quando muda e só se estiver ligado).
pub fn vigiar_mouse(app: AppHandle, ligado: Arc<AtomicBool>) {
    std::thread::spawn(move || {
        let mut ultimo = (i64::MIN, i64::MIN);
        loop {
            if ligado.load(Ordering::Relaxed) {
                let p = autoclick_win::sistema::posicao();
                if p != ultimo {
                    ultimo = p;
                    let _ = app.emit("motor", json!({"tipo": "mouse", "x": p.0, "y": p.1}));
                }
                std::thread::sleep(std::time::Duration::from_millis(66));
            } else {
                std::thread::sleep(std::time::Duration::from_millis(250));
            }
        }
    });
}
