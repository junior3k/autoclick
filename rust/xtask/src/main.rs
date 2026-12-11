//! Ferramentas de quem publica o Autoclick. Não vai dentro do programa.
//!
//!   cargo run -p xtask -- gerar-chave [--escrever] [--url https://ac.cabro.me]
//!   cargo run -p xtask -- conferir-tag --tag v0.33.0
//!   cargo run -p xtask -- montar-release --tag v0.33.0 --exe rust/target/release/autoclick-app.exe --saida _release_rust [--repo USUARIO/REPO]
//!
//! A chave privada vem da variável de ambiente AC_CHAVE_PRIVADA (64 caracteres hexadecimais).

use autoclick_core::atualizacao::ARTEFATO;
use autoclick_core::cripto::{ed25519_chave_publica, hex};
use autoclick_core::lancamento as l;
use autoclick_core::site;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

type Res<T> = Result<T, String>;

fn raiz() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..")
}

fn ler(p: &Path) -> Res<String> {
    std::fs::read_to_string(p).map_err(|e| format!("não consegui ler {}: {e}", p.display()))
}

fn gravar(p: &Path, dados: &[u8]) -> Res<()> {
    std::fs::write(p, dados).map_err(|e| format!("não consegui gravar {}: {e}", p.display()))
}

/// Valor de `--nome valor` nos argumentos.
fn opcao(args: &[String], nome: &str) -> Option<String> {
    args.iter().position(|a| a == nome).and_then(|i| args.get(i + 1)).cloned()
}

fn versao_do_codigo() -> Res<String> {
    let t = ler(&raiz().join("rust").join("app").join("Cargo.toml"))?;
    l::versao_do_cargo(&t).ok_or_else(|| "não achei a versão em rust/app/Cargo.toml".to_string())
}

fn conferir_tag(args: &[String]) -> Res<String> {
    let tag = opcao(args, "--tag").ok_or("informe --tag")?;
    l::conferir_tag(&tag, &versao_do_codigo()?)
}

fn bytes_aleatorios(n: usize) -> Res<Vec<u8>> {
    let mut b = vec![0u8; n];
    #[cfg(windows)]
    {
        #[link(name = "advapi32")]
        extern "system" {
            #[link_name = "SystemFunction036"]
            fn rtl_gen_random(buffer: *mut u8, tamanho: u32) -> u8;
        }
        // SAFETY: `b` tem exatamente `n` bytes graváveis.
        if unsafe { rtl_gen_random(b.as_mut_ptr(), n as u32) } == 0 {
            return Err("o Windows não deu bytes aleatórios".into());
        }
    }
    #[cfg(not(windows))]
    {
        use std::io::Read;
        std::fs::File::open("/dev/urandom").and_then(|mut f| f.read_exact(&mut b)).map_err(|e| format!("sem bytes aleatórios: {e}"))?;
    }
    Ok(b)
}

/// Troca `NOME = "..."` pelo novo valor, numa linha de um arquivo Python.
fn gerar_chave(args: &[String]) -> Res<String> {
    let semente = bytes_aleatorios(32)?;
    let publica = hex(&ed25519_chave_publica(&semente).ok_or("semente inválida")?);
    let mut saida = format!("CHAVE PRIVADA (segredo AC_CHAVE_PRIVADA; guarde uma cópia; NUNCA commite):\n  {}\nCHAVE PÚBLICA (vai dentro do programa; não é segredo):\n  {publica}\n", hex(&semente));
    if args.iter().any(|a| a == "--escrever") {
        let arq = raiz().join("rust").join("app").join("publicacao.json");
        let mut v: serde_json::Value = ler(&arq).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_else(|| serde_json::json!({}));
        v["chave_publica"] = serde_json::json!(publica);
        if let Some(url) = opcao(args, "--url") {
            v["servidor_url"] = serde_json::json!(url.trim_end_matches('/'));
        } else if v.get("servidor_url").is_none() {
            v["servidor_url"] = serde_json::json!("");
        }
        gravar(&arq, &json_bonito(&v)?)?;
        saida += "\nGravado em rust/app/publicacao.json. Faça o commit desse arquivo.\n";
    }
    Ok(saida)
}

fn json_bonito(v: &serde_json::Value) -> Res<Vec<u8>> {
    let mut t = serde_json::to_string_pretty(v).map_err(|e| e.to_string())?;
    t.push('\n');
    Ok(t.into_bytes())
}

fn montar_release(args: &[String]) -> Res<String> {
    let tag = opcao(args, "--tag").ok_or("informe --tag")?;
    let exe = PathBuf::from(opcao(args, "--exe").ok_or("informe --exe")?);
    let saida = PathBuf::from(opcao(args, "--saida").unwrap_or_else(|| "_release_rust".into()));
    let repo = opcao(args, "--repo").or_else(|| std::env::var("GITHUB_REPOSITORY").ok()).unwrap_or_default();
    let semente = std::env::var("AC_CHAVE_PRIVADA").unwrap_or_default();

    let versao = l::conferir_tag(&tag, &versao_do_codigo()?)?;
    let dados = std::fs::read(&exe).map_err(|_| format!("não achei o executável: {}", exe.display()))?;
    let notas = l::notas_do_changelog(&ler(&raiz().join("CHANGELOG.md")).unwrap_or_default(), &versao);
    if notas.is_empty() {
        return Err(format!("falta a seção '## {versao}' no CHANGELOG.md (ela vira as notas da Release)"));
    }
    std::fs::create_dir_all(&saida).map_err(|e| e.to_string())?;

    let nome_zip = format!("Autoclick-{versao}-windows.zip");
    let zip = l::zip_de_um_arquivo("Autoclick.exe", &dados);
    gravar(&saida.join(&nome_zip), &zip)?;
    let info_zip = l::assinar_pacote(&semente, &versao, "rust-zip", &zip)?;
    gravar(&saida.join(format!("{nome_zip}.assinatura.json")), &json_bonito(&info_zip)?)?;

    // O atualizador do programa baixa o .exe puro (sem zip) e confere esta assinatura.
    let nome_exe = format!("Autoclick-{versao}-windows.exe");
    gravar(&saida.join(&nome_exe), &dados)?;
    let info_exe = l::assinar_pacote(&semente, &versao, ARTEFATO, &dados)?;
    gravar(&saida.join(format!("{nome_exe}.assinatura.json")), &json_bonito(&info_exe)?)?;

    let sums = format!("{}  {nome_zip}\n{}  {nome_exe}\n", info_zip["sha256"].as_str().unwrap_or(""), info_exe["sha256"].as_str().unwrap_or(""));
    gravar(&saida.join("SHA256SUMS.txt"), sums.as_bytes())?;
    if !repo.is_empty() {
        // Plano B do atualizador quando o site não responde: o mesmo manifesto, dentro da Release.
        let m = l::manifesto(&info_exe, &l::url_da_release(&repo, &tag, &nome_exe), &notas);
        gravar(&saida.join("manifesto-rust.json"), &json_bonito(&m)?)?;
    }
    gravar(&saida.join("notas.md"), format!("{notas}\n").as_bytes())?;
    if let Ok(arq) = std::env::var("GITHUB_OUTPUT") {
        use std::io::Write;
        let mut f = std::fs::OpenOptions::new().append(true).create(true).open(arq).map_err(|e| e.to_string())?;
        writeln!(f, "versao={versao}").map_err(|e| e.to_string())?;
    }
    Ok(format!("ok: {nome_zip}\n"))
}

/// Monta o site (páginas, manifesto assinado, CNAME) a partir dos arquivos que o `montar-release` gerou.
///   xtask montar-site --tag vX.Y.Z --repo USUARIO/REPO --arquivos _release_rust --saida _site [--dominio ac.cabro.me] [--atual manifesto_no_ar.json]
/// Imprime `deploy=true|false` e `versao=` em GITHUB_OUTPUT (false = o site já tem uma versão mais nova).
fn montar_site(args: &[String]) -> Res<String> {
    let tag = opcao(args, "--tag").ok_or("informe --tag")?;
    let repo = opcao(args, "--repo").or_else(|| std::env::var("GITHUB_REPOSITORY").ok()).ok_or("informe --repo USUARIO/REPO")?;
    let arquivos = PathBuf::from(opcao(args, "--arquivos").ok_or("informe --arquivos")?);
    let saida = PathBuf::from(opcao(args, "--saida").unwrap_or_else(|| "_site".into()));
    let dominio = opcao(args, "--dominio").unwrap_or_default();
    let versao = l::conferir_tag(&tag, &versao_do_codigo()?)?;

    let nome_zip = format!("Autoclick-{versao}-windows.zip");
    let nome_exe = format!("Autoclick-{versao}-windows.exe");
    let zip = std::fs::read(arquivos.join(&nome_zip)).map_err(|_| format!("falta {} (rode o montar-release antes)", arquivos.join(&nome_zip).display()))?;
    let info: serde_json::Value = serde_json::from_str(&ler(&arquivos.join(format!("{nome_exe}.assinatura.json")))?).map_err(|e| format!("assinatura do .exe ilegível: {e}"))?;
    if info["versao"].as_str() != Some(versao.as_str()) || info["artefato"].as_str() != Some(ARTEFATO) {
        return Err("a assinatura do .exe não é desta versão".into());
    }
    let notas = l::notas_do_changelog(&ler(&raiz().join("CHANGELOG.md")).unwrap_or_default(), &versao);
    if notas.is_empty() {
        return Err(format!("falta a seção '## {versao}' no CHANGELOG.md"));
    }
    let config: serde_json::Value = ler(&raiz().join("site").join("config.json")).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_else(|| serde_json::json!({}));
    let atual: serde_json::Value = opcao(args, "--atual").and_then(|a| std::fs::read_to_string(a).ok()).and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_else(|| serde_json::json!({}));
    let deploy = site::deve_publicar(&atual, &versao);

    if saida.exists() {
        std::fs::remove_dir_all(&saida).map_err(|e| e.to_string())?;
    }
    std::fs::create_dir_all(saida.join("download")).map_err(|e| e.to_string())?;
    let fonte = raiz().join("site");
    for nome in ["pagina.css", "icone.png"] {
        std::fs::copy(fonte.join(nome), saida.join(nome)).map_err(|e| format!("falta site/{nome}: {e}"))?;
    }
    let mut tem_captura = false;
    if let Ok(rd) = std::fs::read_dir(fonte.join("capturas")) {
        for f in rd.flatten().filter(|f| f.path().extension().is_some_and(|x| x == "png")) {
            std::fs::create_dir_all(saida.join("img")).map_err(|e| e.to_string())?;
            tem_captura |= f.file_name() == "gravar.png";
            std::fs::copy(f.path(), saida.join("img").join(f.file_name())).map_err(|e| e.to_string())?;
        }
    }
    let url_exe = l::url_da_release(&repo, &tag, &nome_exe);
    let manifesto = site::manifesto_do_site(&atual, &info, &url_exe, &notas, &config);
    gravar(&saida.join("manifesto.json"), &json_bonito(&manifesto)?)?;
    let sha_zip = hex(&autoclick_core::cripto::sha256(&zip));
    let mensagem = config.get("mensagem").and_then(|m| m.as_str()).unwrap_or("");
    gravar(&saida.join("index.html"), site::pagina_principal(&versao, zip.len() as u64, tem_captura).as_bytes())?;
    gravar(&saida.join("download").join("index.html"), site::pagina_download(&versao, zip.len() as u64, &sha_zip, &notas, &l::url_da_release(&repo, &tag, &nome_zip), mensagem).as_bytes())?;
    gravar(&saida.join("robots.txt"), site::robots_txt().as_bytes())?;
    gravar(&saida.join(".nojekyll"), b"")?;
    if !dominio.is_empty() {
        gravar(&saida.join("CNAME"), format!("{}\n", dominio.trim()).as_bytes())?;
    }
    if let Ok(arq) = std::env::var("GITHUB_OUTPUT") {
        use std::io::Write;
        let mut f = std::fs::OpenOptions::new().append(true).create(true).open(arq).map_err(|e| e.to_string())?;
        writeln!(f, "deploy={deploy}\nversao={versao}").map_err(|e| e.to_string())?;
    }
    Ok(format!("site da {versao} montado em {}; publicar: {}\n", saida.display(), if deploy { "sim" } else { "NÃO (o site já tem uma versão mais nova)" }))
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let r = match args.first().map(String::as_str) {
        Some("gerar-chave") => gerar_chave(&args),
        Some("conferir-tag") => conferir_tag(&args).map(|v| format!("{v}\n")),
        Some("montar-release") => montar_release(&args),
        Some("montar-site") => montar_site(&args),
        _ => Err("uso: xtask gerar-chave | conferir-tag --tag vX.Y.Z | montar-release --tag vX.Y.Z --exe CAMINHO [--saida PASTA] [--repo USUARIO/REPO] | montar-site --tag vX.Y.Z --repo USUARIO/REPO --arquivos PASTA [--saida PASTA] [--dominio D] [--atual manifesto.json]".to_string()),
    };
    match r {
        Ok(t) => {
            print!("{t}");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("ERRO: {e}");
            ExitCode::FAILURE
        }
    }
}
