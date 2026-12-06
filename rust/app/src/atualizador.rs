//! Atualização do próprio programa: consulta o manifesto assinado do site, baixa, confere (assinatura,
//! tamanho e SHA-256), troca o `.exe` e só encerra a versão antiga depois que a nova confirma que abriu.
//! Se a nova não confirmar a tempo, volta tudo como estava.

use crate::comandos::{avisar, Estado};
use autoclick_core::atualizacao::{avaliar, conferir_pacote, escolher_oferta, Oferta};
use autoclick_win::controle::Fase;
use autoclick_win::{instalar, rede};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use tauri::{AppHandle, Emitter, State};

/// Chave pública e endereço do site, embutidos na compilação (veja build.rs). Vazios = atualizador desativado.
const CHAVE: &str = env!("AC_CHAVE_PUBLICA");
const SERVIDOR: &str = env!("AC_SERVIDOR_URL");
/// "usuario/repo" do GitHub, para o plano B (vazio = sem plano B).
const REPO: &str = env!("AC_GITHUB_REPO");
const VERSAO: &str = env!("CARGO_PKG_VERSION");
/// Maior pacote aceito (o executável tem poucos MB; isto só barra respostas absurdas).
const LIMITE: u64 = 200 * 1024 * 1024;
const ESPERA_CONFIRMACAO: u32 = 150; // × 200 ms = 30 s

static OFERTA: Mutex<Option<Oferta>> = Mutex::new(None);
static OCUPADO: AtomicBool = AtomicBool::new(false);
/// Arquivo que esta instância deve criar quando terminar de abrir (passado por quem atualizou: `--confirmar CAMINHO`).
static CONFIRMAR: OnceLock<Option<PathBuf>> = OnceLock::new();

fn confirmar_pedido() -> Option<&'static PathBuf> {
    CONFIRMAR
        .get_or_init(|| {
            let mut a = std::env::args().skip(1);
            while let Some(x) = a.next() {
                if x == "--confirmar" {
                    return a.next().map(PathBuf::from);
                }
            }
            None
        })
        .as_ref()
}

fn exe_atual() -> Result<PathBuf, String> {
    std::env::current_exe().map_err(|e| format!("não achei o programa: {e}"))
}

fn oferta_json(o: &Oferta) -> Value {
    json!({"nova": o.nova, "obrigatoria": o.obrigatoria, "versao": o.versao, "versao_atual": o.versao_atual, "canal": o.canal,
           "notas": o.notas, "tamanho": o.tamanho, "mensagem": o.mensagem, "falhas": o.falhas})
}

/// Grava o registro de rede em `atualizacao.log` (ao lado da configuração), para o suporte ler depois.
fn gravar_log(e: &Estado) {
    let pasta = pasta_config(e);
    let _ = std::fs::create_dir_all(&pasta);
    let texto = format!("Autoclick {VERSAO} · {}\n{}\n", chrono::Local::now().format("%Y-%m-%d %H:%M:%S"), rede::registro().join("\n"));
    let _ = std::fs::write(pasta.join("atualizacao.log"), texto);
}

#[cfg(windows)]
fn saida_de(programa: &str, args: &[&str]) -> String {
    use std::os::windows::process::CommandExt;
    match Command::new(programa).args(args).creation_flags(0x0800_0000).output() {
        Ok(o) => String::from_utf8_lossy(&o.stdout).trim().to_string(),
        Err(x) => format!("(não consegui rodar {programa}: {x})"),
    }
}

#[cfg(not(windows))]
fn saida_de(_programa: &str, _args: &[&str]) -> String {
    String::new()
}

/// Texto para colar numa mensagem de suporte: versão, Windows, WebView2, pasta, proxy e o registro da rede.
#[tauri::command]
pub fn atualizacao_diagnostico() -> String {
    let exe = exe_atual();
    let pasta = exe.as_ref().ok().and_then(|x| x.parent().map(Path::to_path_buf));
    let gravavel = pasta.as_ref().is_some_and(|p| {
        let t = p.join(".autoclick_teste_escrita");
        let ok = std::fs::write(&t, b"x").is_ok();
        let _ = std::fs::remove_file(&t);
        ok
    });
    let webview = ["HKLM\\SOFTWARE\\WOW6432Node\\Microsoft\\EdgeUpdate\\Clients\\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}", "HKCU\\SOFTWARE\\Microsoft\\EdgeUpdate\\Clients\\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}"]
        .iter()
        .map(|k| saida_de("reg", &["query", *k, "/v", "pv"]))
        .find(|t| t.contains("pv"))
        .map(|t| t.lines().filter(|l| l.contains("pv")).collect::<Vec<_>>().join(" "))
        .unwrap_or_else(|| "não encontrei no registro".into());
    let mut t = vec![
        format!("Autoclick {VERSAO}"),
        format!("Windows: {}", saida_de("cmd", &["/C", "ver"])),
        format!("WebView2: {}", webview.trim()),
        format!("Programa: {}", exe.as_ref().map(|x| x.display().to_string()).unwrap_or_else(|x| x.clone())),
        format!("Pasta do programa permite gravar: {}", if gravavel { "sim" } else { "NÃO (a troca do arquivo vai falhar)" }),
        format!("Site: {} · GitHub: {} · chave: {}", if SERVIDOR.is_empty() { "(nenhum)" } else { SERVIDOR }, if REPO.is_empty() { "(nenhum)" } else { REPO }, if CHAVE.is_empty() { "NÃO" } else { "sim" }),
        format!("Proxy do Windows: {}", rede::descrever_proxy()),
        String::new(),
        "Registro da rede (últimas consultas):".into(),
    ];
    let reg = rede::registro();
    t.extend(if reg.is_empty() { vec!["(ainda sem consultas: clique em Procurar atualização e copie de novo)".to_string()] } else { reg });
    t.join("\n")
}

fn pasta_config(e: &Estado) -> PathBuf {
    e.config_json().parent().map(Path::to_path_buf).unwrap_or_default()
}

fn arq_novidades(e: &Estado) -> PathBuf {
    pasta_config(e).join("novidades.json")
}

fn arq_confirmacao(e: &Estado) -> PathBuf {
    pasta_config(e).join("atualizacao_ok")
}

#[tauri::command]
pub fn atualizacao_info() -> Value {
    let reverter = exe_atual().map(|x| instalar::arquivo_antigo(&x).exists()).unwrap_or(false);
    let oferta = OFERTA.lock().ok().and_then(|o| o.clone()).filter(|o| o.nova && o.versao_atual == VERSAO);
    json!({"versao": VERSAO, "servidor": !SERVIDOR.is_empty() || !REPO.is_empty(), "chave": !CHAVE.is_empty(), "reverter": reverter,
           "oferta": oferta.as_ref().map(oferta_json)})
}

/// Consulta o site; se ele falhar (fora do ar, sem a atualização, resposta inválida), tenta a Release no GitHub.
/// Nos dois casos o manifesto é conferido pela mesma assinatura do administrador.
#[tauri::command]
pub async fn atualizacao_verificar(e: State<'_, Estado>) -> Result<Value, String> {
    if CHAVE.is_empty() || (SERVIDOR.is_empty() && REPO.is_empty()) {
        return Err("Este programa foi compilado sem o endereço do site (ou do GitHub) ou sem a chave do administrador; a atualização automática está desativada.".into());
    }
    let r = tauri::async_runtime::spawn_blocking(consultar).await.map_err(|x| x.to_string())?;
    gravar_log(&e);
    let r = r?;
    if let Ok(mut o) = OFERTA.lock() {
        *o = Some(r.clone());
    }
    Ok(oferta_json(&r))
}

fn consultar() -> Result<Oferta, String> {
    // Pergunta ao site E ao GitHub: o site pode responder (certo) que não há versão nova para este programa
    // enquanto a Release do GitHub já tem.
    let mut respostas = Vec::new();
    if !SERVIDOR.is_empty() {
        let r = pelo_site().map_err(|x| format!("site: {x}"));
        rede::registrar(&format!("fonte site: {}", match &r { Ok(o) => format!("ok (nova: {})", o.nova), Err(x) => x.clone() }));
        respostas.push(r);
    }
    if !REPO.is_empty() {
        let r = pelo_github().map_err(|x| format!("GitHub: {x}"));
        rede::registrar(&format!("fonte GitHub: {}", match &r { Ok(o) => format!("ok (nova: {})", o.nova), Err(x) => x.clone() }));
        respostas.push(r);
    }
    escolher_oferta(respostas).map_err(|falhas| format!("Não consegui consultar atualizações ({}).", falhas.join("; ")))
}

fn texto_de(url: &str, limite: u64) -> Result<String, String> {
    let bytes = rede::baixar(url, limite, &mut |_, _| {}, &|| false)?;
    String::from_utf8(bytes).map_err(|_| "resposta inválida".to_string())
}

fn pelo_site() -> Result<Oferta, String> {
    avaliar(&texto_de(&format!("{SERVIDOR}/manifesto.json"), 1_000_000)?, VERSAO, CHAVE, SERVIDOR)
}

/// Procura, entre as Releases (inclusive pré-lançamentos), a mais nova que traz `manifesto-rust.json`.
/// A API do GitHub sem login tem limite de 60 consultas por hora por internet; se ela falhar, usa a lista
/// pública de Releases (`releases.atom`) e baixa o manifesto direto da Release.
fn pelo_github() -> Result<Oferta, String> {
    match pelo_github_api() {
        Ok(o) => Ok(o),
        Err(erro_api) => {
            rede::registrar(&format!("API do GitHub falhou ({erro_api}); tentando a lista pública de Releases"));
            pelo_github_lista().map_err(|x| format!("{erro_api}; alternativa: {x}"))
        }
    }
}

fn pelo_github_lista() -> Result<Oferta, String> {
    let feed = texto_de(&format!("https://github.com/{REPO}/releases.atom"), 2_000_000)?;
    let mut tags: Vec<String> = Vec::new();
    for parte in feed.split("/releases/tag/").skip(1) {
        let tag: String = parte.chars().take_while(|c| !matches!(c, '"' | '\'' | '<' | '&' | ' ')).collect();
        if !tag.is_empty() && !tags.contains(&tag) {
            tags.push(tag);
        }
    }
    if tags.is_empty() {
        return Err("a lista de Releases veio vazia".into());
    }
    tags.sort_by(|a, b| {
        let (x, y) = (a.trim_start_matches('v'), b.trim_start_matches('v'));
        if autoclick_core::atualizacao::mais_nova(x, y) { std::cmp::Ordering::Less } else if autoclick_core::atualizacao::mais_nova(y, x) { std::cmp::Ordering::Greater } else { std::cmp::Ordering::Equal }
    });
    let mut ultimo = String::from("nenhuma Release com atualização do programa");
    for tag in tags.iter().take(5) {
        let url = format!("https://github.com/{REPO}/releases/download/{tag}/manifesto-rust.json");
        match texto_de(&url, 1_000_000).and_then(|t| avaliar(&t, VERSAO, CHAVE, "https://github.com")) {
            Ok(o) => return Ok(o),
            Err(x) => ultimo = format!("{tag}: {x}"),
        }
    }
    Err(ultimo)
}

fn pelo_github_api() -> Result<Oferta, String> {
    let lista: Value = serde_json::from_str(&texto_de(&format!("https://api.github.com/repos/{REPO}/releases?per_page=30"), 4_000_000)?)
        .map_err(|_| "lista de Releases inválida".to_string())?;
    let mut melhor: Option<(String, String)> = None; // (tag, url do manifesto)
    for r in lista.as_array().ok_or("lista de Releases inválida")? {
        if r.get("draft").and_then(Value::as_bool).unwrap_or(false) {
            continue;
        }
        let Some(tag) = r.get("tag_name").and_then(Value::as_str) else { continue };
        let url = r.get("assets").and_then(Value::as_array).into_iter().flatten().find(|a| a.get("name").and_then(Value::as_str) == Some("manifesto-rust.json")).and_then(|a| a.get("browser_download_url")).and_then(Value::as_str);
        let Some(url) = url else { continue };
        let nova = melhor.as_ref().is_none_or(|(t, _)| autoclick_core::atualizacao::mais_nova(tag.trim_start_matches('v'), t.trim_start_matches('v')));
        if nova {
            melhor = Some((tag.to_string(), url.to_string()));
        }
    }
    let (_, url) = melhor.ok_or("nenhuma Release com atualização do programa")?;
    if !autoclick_core::atualizacao::url_pacote_permitida(&url, SERVIDOR) {
        return Err("endereço da Release não permitido".into());
    }
    avaliar(&texto_de(&url, 1_000_000)?, VERSAO, CHAVE, "https://github.com")
}

struct Ocupado;
impl Ocupado {
    fn pegar() -> Option<Ocupado> {
        (!OCUPADO.swap(true, Ordering::SeqCst)).then_some(Ocupado)
    }
}
impl Drop for Ocupado {
    fn drop(&mut self) {
        OCUPADO.store(false, Ordering::SeqCst);
    }
}

/// Abre `exe` pedindo a confirmação e espera ela (até 30 s). `true` se a versão nova abriu.
fn abrir_e_esperar(exe: &Path, confirmacao: &Path) -> bool {
    let _ = std::fs::remove_file(confirmacao);
    let Ok(mut filho) = Command::new(exe).arg("--confirmar").arg(confirmacao).current_dir(exe.parent().unwrap_or(Path::new("."))).spawn() else { return false };
    for _ in 0..ESPERA_CONFIRMACAO {
        if confirmacao.exists() {
            let _ = std::fs::remove_file(confirmacao);
            return true;
        }
        if matches!(filho.try_wait(), Ok(Some(_))) {
            return false; // fechou sozinha: não abriu
        }
        std::thread::sleep(std::time::Duration::from_millis(200));
    }
    let _ = filho.kill();
    false
}

/// Baixa a versão oferecida, confere tudo e troca o programa. Só com nada rodando.
#[tauri::command]
pub async fn atualizacao_instalar(app: AppHandle, e: State<'_, Estado>) -> Result<(), String> {
    let Some(_ocupado) = Ocupado::pegar() else { return Err("Já há uma atualização em andamento.".into()) };
    if e.ctl.fase() != Fase::Parado {
        return Err("Pare a gravação ou a reprodução antes de atualizar.".into());
    }
    let oferta = OFERTA.lock().ok().and_then(|o| o.clone()).filter(|o| o.nova).ok_or("Verifique se há atualização primeiro.")?;
    if oferta.tamanho > LIMITE {
        return Err("O arquivo da atualização é grande demais; ignorei.".into());
    }
    let (a2, o2) = (app.clone(), oferta.clone());
    let dados = tauri::async_runtime::spawn_blocking(move || {
        rede::baixar(&o2.url, (o2.tamanho.max(1) + 1024).min(LIMITE), &mut |feito, total| { let _ = a2.emit("motor", json!({"tipo": "atualizacao", "feito": feito, "total": if total > 0 { total } else { o2.tamanho }})); }, &|| false)
    })
    .await
    .map_err(|x| x.to_string())??;
    conferir_pacote(&dados, &oferta)?;
    let exe = exe_atual()?;
    let novo = instalar::arquivo_novo(&exe);
    instalar::gravar_com_retry(&novo, &dados).inspect_err(|x| rede::registrar(x))?;
    let _ = std::fs::create_dir_all(pasta_config(&e));
    // "O que mudou" é mostrado pela versão nova, uma vez, quando ela abrir.
    let _ = std::fs::write(arq_novidades(&e), serde_json::to_string(&json!({"versao": oferta.versao, "notas": oferta.notas})).unwrap_or_default());
    avisar(&app, &format!("⬆ Instalando a versão {}…", oferta.versao));
    let (app2, versao, guarda) = (app.clone(), oferta.versao.clone(), instalar::arquivo_antigo(&exe));
    // `Estado` é só leitura aqui e vive o programa todo: a thread bloqueante recebe uma cópia dos caminhos.
    let (cfg, ok) = (pasta_config(&e), arq_confirmacao(&e));
    let r = tauri::async_runtime::spawn_blocking(move || {
        let _ = std::fs::create_dir_all(&cfg);
        trocar_com_confirmacao(&app2, &exe, &novo, &guarda, &ok, &versao, &cfg.join("novidades.json"))
    })
    .await
    .map_err(|x| x.to_string())?;
    if r.is_err() {
        let _ = std::fs::remove_file(arq_novidades(&e));
        if let Err(x) = &r {
            rede::registrar(&format!("instalação falhou: {x}"));
        }
        gravar_log(&e);
    }
    r
}

fn trocar_com_confirmacao(app: &AppHandle, exe: &Path, origem: &Path, guarda: &Path, confirmacao: &Path, versao: &str, novidades: &Path) -> Result<(), String> {
    instalar::trocar(exe, origem, guarda)?;
    if abrir_e_esperar(exe, confirmacao) {
        app.exit(0);
        return Ok(());
    }
    let _ = std::fs::remove_file(novidades);
    match instalar::desfazer(exe, guarda) {
        Ok(()) => Err(format!("A versão {versao} não abriu; mantive a versão anterior.")),
        Err(x) => Err(format!("A versão {versao} não abriu e não consegui voltar sozinho ({x}). Os arquivos da versão anterior estão ao lado do programa, com final .antigo.")),
    }
}

/// Volta para a versão que estava antes da última atualização.
#[tauri::command]
pub async fn atualizacao_reverter(app: AppHandle, e: State<'_, Estado>) -> Result<(), String> {
    let Some(_ocupado) = Ocupado::pegar() else { return Err("Já há uma atualização em andamento.".into()) };
    if e.ctl.fase() != Fase::Parado {
        return Err("Pare a gravação ou a reprodução antes de voltar de versão.".into());
    }
    let exe = exe_atual()?;
    let antigo = instalar::arquivo_antigo(&exe);
    if !antigo.exists() {
        return Err("Não há versão anterior guardada.".into());
    }
    let guarda = instalar::arquivo_novo(&exe); // a atual vai para cá; só serve para desfazer se a antiga não abrir
    let (cfg, ok) = (pasta_config(&e), arq_confirmacao(&e));
    tauri::async_runtime::spawn_blocking(move || {
        let sem_novidades = cfg.join("novidades.json");
        let _ = std::fs::remove_file(&sem_novidades);
        trocar_com_confirmacao(&app, &exe, &antigo, &guarda, &ok, "anterior", &sem_novidades)
    })
    .await
    .map_err(|x| x.to_string())?
}

/// A interface chama quando terminou de carregar: se esta instância foi aberta por uma atualização,
/// avisa a antiga (criando o arquivo de confirmação) de que pode fechar.
#[tauri::command]
pub fn app_pronto() {
    if let Some(arq) = confirmar_pedido() {
        let _ = std::fs::write(arq, "ok");
    }
}

/// "O que mudou": devolve as notas da versão recém-instalada uma única vez.
#[tauri::command]
pub fn novidades_obter(e: State<Estado>) -> Option<Value> {
    let arq = arq_novidades(&e);
    let texto = std::fs::read_to_string(&arq).ok()?;
    let _ = std::fs::remove_file(&arq);
    let v: Value = serde_json::from_str(&texto).ok()?;
    (v.get("versao").and_then(Value::as_str) == Some(VERSAO)).then_some(v)
}
