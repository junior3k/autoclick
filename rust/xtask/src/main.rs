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
fn trocar_valor(texto: &str, nome: &str, valor: &str) -> String {
    let mut feito = false;
    let linhas: Vec<String> = texto
        .lines()
        .map(|l| {
            if !feito && l.trim_start().starts_with(nome) && l.contains('=') {
                feito = true;
                format!("{nome} = \"{valor}\"")
            } else {
                l.to_string()
            }
        })
        .collect();
    linhas.join("\n") + "\n"
}

fn gerar_chave(args: &[String]) -> Res<String> {
    let semente = bytes_aleatorios(32)?;
    let publica = hex(&ed25519_chave_publica(&semente).ok_or("semente inválida")?);
    let mut saida = format!("CHAVE PRIVADA (segredo AC_CHAVE_PRIVADA; guarde uma cópia; NUNCA commite):\n  {}\nCHAVE PÚBLICA (vai dentro do programa; não é segredo):\n  {publica}\n", hex(&semente));
    if args.iter().any(|a| a == "--escrever") {
        let pasta = raiz().join("legacy").join("autoclick");
        let arq = pasta.join("chave_publica.py");
        let atual = ler(&arq).unwrap_or_else(|_| "CHAVE_PUBLICA_HEX = \"\"\n".to_string());
        gravar(&arq, trocar_valor(&atual, "CHAVE_PUBLICA_HEX", &publica).as_bytes())?;
        saida += "\nGravado em legacy/autoclick/chave_publica.py";
        if let Some(url) = opcao(args, "--url") {
            let arq = pasta.join("servidor_padrao.py");
            let atual = ler(&arq).unwrap_or_else(|_| "URL_PADRAO = \"\"\n".to_string());
            gravar(&arq, trocar_valor(&atual, "URL_PADRAO", url.trim_end_matches('/')).as_bytes())?;
            saida += " e legacy/autoclick/servidor_padrao.py";
        }
        saida += ". Faça o commit desses arquivos.\n";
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

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let r = match args.first().map(String::as_str) {
        Some("gerar-chave") => gerar_chave(&args),
        Some("conferir-tag") => conferir_tag(&args).map(|v| format!("{v}\n")),
        Some("montar-release") => montar_release(&args),
        _ => Err("uso: xtask gerar-chave | conferir-tag --tag vX.Y.Z | montar-release --tag vX.Y.Z --exe CAMINHO [--saida PASTA] [--repo USUARIO/REPO]".to_string()),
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
