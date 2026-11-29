//! Comandos chamados pela interface (contrato em `ui/LEIAME.md`).
//! Biblioteca de scripts e rotinas já funcionam; gravar/reproduzir entram na parte do motor.

use autoclick_core::gravacao::{gravar, Params};
use autoclick_core::reproducao::{reproduzir as reproduzir_dados, Opcoes};
use autoclick_core::rotina_exec::{executar_arquivo, Opcoes as OpcoesRotina};
use autoclick_core::{config_gui, jogos, py, rotina, scripts};
use autoclick_win::controle::{Controle, Fase};
use autoclick_win::mundo::{salvar_gravacao, Config, Sistema};
use serde::Serialize;
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter, State};
use tauri_plugin_dialog::DialogExt;

pub struct Estado {
    /// Pasta onde ficam `jogos/`, `rotina.json` e `gravacoes/` do jogo "geral".
    base: PathBuf,
    slug: Mutex<String>,
    /// Scripts criados na tela que ainda não têm gravação (aparecem na lista com 0 eventos).
    pendentes: Mutex<Vec<String>>,
    pub ctl: Arc<Controle>,
    /// A interface quer receber a posição do mouse (configuração "coordenadas" diferente de "oculto").
    pub coord: Arc<AtomicBool>,
}

impl Estado {
    pub fn novo() -> Self {
        let base = std::env::current_exe().ok().and_then(|p| p.parent().map(PathBuf::from)).unwrap_or_default();
        Estado { base, slug: Mutex::new(jogos::slug_ativo()), pendentes: Mutex::new(vec![]), ctl: Arc::new(Controle::default()), coord: Arc::new(AtomicBool::new(false)) }
    }

    fn config_json(&self) -> PathBuf {
        self.base.join("autoclick_gui.json")
    }

    pub fn atualizar_coord(&self) {
        let cfg = config_gui::ler(&self.config_json());
        self.coord.store(config_gui::texto(&cfg, "coordenadas", "topo") != "oculto", Ordering::Relaxed);
    }

    fn raiz(&self) -> PathBuf {
        self.base.join(jogos::RAIZ)
    }

    fn rotina_json(&self) -> PathBuf {
        let slug = self.slug.lock().map(|s| s.clone()).unwrap_or_default();
        if slug.is_empty() || slug == jogos::GERAL {
            self.base.join("rotina.json")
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
pub fn atalhos() -> Value {
    json!({"pausar": "F8", "parar": "F9", "gravar": "F10", "reproduzir": "F11"})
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
    let _ = app.emit("motor", json!({"tipo": "estado", "estado": ctl.fase_visivel().como_texto()}));
}

fn sistema(app: &AppHandle, ctl: &Arc<Controle>, cfg: Config) -> Sistema {
    let a = app.clone();
    Sistema::novo(ctl.clone(), cfg, Box::new(move |t| avisar(&a, t)))
}

/// Ajustes lidos do `autoclick_gui.json` na hora de iniciar (valem a partir da próxima função iniciada).
struct Ajustes {
    cfg: Config,
    atraso: f64,
    pausa_loop: f64,
}

fn ajustes(e: &Estado) -> Ajustes {
    let c = config_gui::ler(&e.config_json());
    let janela = config_gui::livre(&c, "janela").trim().to_string();
    Ajustes {
        cfg: Config {
            velocidade: config_gui::numero(&c, "velocidade", 1.0),
            checar_janela: config_gui::booleano(&c, "checar_janela", true),
            teclas: config_gui::booleano(&c, "teclado", true),
            janela: (!janela.is_empty()).then_some(janela),
            pasta: e.base.join("botoes").display().to_string(),
            ..Config::default()
        },
        atraso: config_gui::numero(&c, "atraso", 3.0),
        pausa_loop: config_gui::numero(&c, "pausa_loop", 1.0),
    }
}

/// Roda `tarefa` numa thread, avisando a tela quando começa e quando termina.
fn em_segundo_plano(app: &AppHandle, ctl: &Arc<Controle>, fase: Fase, tarefa: impl FnOnce() + Send + 'static) -> Result<(), String> {
    if !ctl.comecar(fase) {
        return Err("Já há uma gravação ou reprodução em andamento.".into());
    }
    emitir_estado(app, ctl);
    let (app, ctl) = (app.clone(), ctl.clone());
    std::thread::spawn(move || {
        tarefa();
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
    em_segundo_plano(&app, &ctl.clone(), Fase::Gravando, move || {
        scripts::copia_de_seguranca(&destino);
        let p = Params { arquivo: destino.display().to_string(), pasta: cfg.pasta.clone(), n_pngs, atraso, janela: cfg.janela.clone(), teclado: cfg.teclas, ..Params::default() };
        let mut sis = sistema(&app2, &ctl, cfg);
        let dados = gravar(&p, &mut sis);
        match salvar_gravacao(&destino, dados) {
            Ok(()) => {}
            Err(x) => avisar(&app2, &format!("✖ Não consegui salvar a gravação: {x}")),
        }
    })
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
    em_segundo_plano(&app, &ctl.clone(), Fase::Reproduzindo, move || {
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
            som: false,
            nome_parar: cfg.nome_parar.clone(),
        };
        let mut sis = sistema(&app2, &ctl, cfg);
        if let Err(x) = reproduzir_dados(&dados, &op, &mut sis) {
            avisar(&app2, &format!("✖ {x}"));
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
    em_segundo_plano(&app, &ctl.clone(), Fase::Reproduzindo, move || {
        let op = OpcoesRotina { atraso, janela: cfg.janela.clone(), checar_janela: cfg.checar_janela, espera_janela: cfg.espera_janela };
        let mut sis = sistema(&app2, &ctl, cfg);
        if let Err(x) = executar_arquivo(&arq, &op, &mut sis) {
            avisar(&app2, &format!("✖ {x}"));
        }
    })
}

/// F9 para tudo e F8 pausa/continua, em qualquer janela (consulta o estado das teclas).
pub fn vigiar_atalhos(app: AppHandle, ctl: Arc<Controle>) {
    use autoclick_win::{sistema::tecla_pressionada, teclas::{VK_F8, VK_F9}};
    std::thread::spawn(move || {
        let (mut f8, mut f9) = (false, false);
        loop {
            let (a8, a9) = (tecla_pressionada(VK_F8), tecla_pressionada(VK_F9));
            if a9 && !f9 {
                ctl.pedir_parar();
            }
            if a8 && !f8 && ctl.fase() == Fase::Reproduzindo {
                let pausado = ctl.alternar_pausa();
                avisar(&app, if pausado { "⏸ Pausado." } else { "▶ Continuando." });
                emitir_estado(&app, &ctl);
            }
            (f8, f9) = (a8, a9);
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
pub fn config_definir(e: State<Estado>, chave: String, valor: Value) -> Result<Value, String> {
    let cfg = config_gui::definir(&e.config_json(), &chave, valor)?;
    e.atualizar_coord();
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
