#![forbid(unsafe_code)]

mod release;
mod site;

use autoclick_domain::crypto::{hex_encode, sha256_hex};
use autoclick_domain::update::ARTIFACT_KIND;
use clap::{Parser, Subcommand};
use ed25519_dalek::SigningKey;
use serde_json::{Value, json};
use std::fs::{self, OpenOptions};
use std::io::Write as _;
use std::path::{Path, PathBuf};

#[derive(Parser)]
#[command(
    name = "autoclick-release-tools",
    about = "Release packaging, Ed25519 signing, and static site CLI"
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Verify git tag matches Cargo.toml, tauri.conf.json, ui/package.json, and CHANGELOG.md
    #[command(alias = "check-tag")]
    ConferirTag {
        #[arg(long)]
        tag: String,
        #[arg(long, default_value = "Cargo.toml")]
        cargo_toml: PathBuf,
        #[arg(long, default_value = "crates/desktop/tauri.conf.json")]
        tauri_conf: PathBuf,
        #[arg(long, default_value = "ui/package.json")]
        package_json: PathBuf,
        #[arg(long, default_value = "CHANGELOG.md")]
        changelog: PathBuf,
    },
    /// Generate a new Ed25519 keypair for signed auto-updates
    GerarChave {
        #[arg(long)]
        escrever: bool,
        #[arg(long, default_value = "https://ac.cabro.me")]
        url: String,
        #[arg(long, default_value = "crates/desktop/publicacao.json")]
        destino: PathBuf,
    },
    /// Package, sign, and generate manifest for a release binary
    #[command(alias = "package")]
    MontarRelease {
        #[arg(long)]
        tag: String,
        #[arg(long)]
        exe: PathBuf,
        #[arg(long)]
        saida: PathBuf,
        #[arg(long)]
        repo: Option<String>,
        #[arg(long, default_value = "Cargo.toml")]
        cargo_toml: PathBuf,
        #[arg(long, default_value = "CHANGELOG.md")]
        changelog: PathBuf,
        #[arg(long)]
        chave_privada: Option<String>,
    },
    /// Build static download site (`ac.cabro.me`)
    #[command(alias = "site")]
    MontarSite {
        #[arg(long)]
        tag: String,
        #[arg(long)]
        repo: String,
        #[arg(long)]
        arquivos: PathBuf,
        #[arg(long)]
        saida: PathBuf,
        #[arg(long)]
        dominio: String,
        #[arg(long)]
        atual: Option<PathBuf>,
        #[arg(long, default_value = "site")]
        site_dir: PathBuf,
    },
}

fn write_github_output(key: &str, value: &str) {
    if let Ok(path) = std::env::var("GITHUB_OUTPUT")
        && !path.trim().is_empty()
        && let Ok(mut f) = OpenOptions::new().create(true).append(true).open(path)
    {
        let _ = writeln!(f, "{key}={value}");
    }
}

fn read_json_version(path: &Path) -> Result<String, String> {
    let raw = fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let val: Value = serde_json::from_str(&raw).map_err(|e| format!("{}: {e}", path.display()))?;
    val.get("version")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .ok_or_else(|| format!("{}: campo 'version' ausente", path.display()))
}

fn copy_if_exists(src: &Path, dst: &Path) -> Result<bool, String> {
    if !src.is_file() {
        return Ok(false);
    }
    if let Some(parent) = dst.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    fs::copy(src, dst).map_err(|e| format!("{} -> {}: {e}", src.display(), dst.display()))?;
    Ok(true)
}

fn main() -> Result<(), String> {
    let cli = Cli::parse();
    match cli.command {
        Commands::ConferirTag {
            tag,
            cargo_toml,
            tauri_conf,
            package_json,
            changelog,
        } => {
            let text = fs::read_to_string(&cargo_toml)
                .map_err(|e| format!("{}: {e}", cargo_toml.display()))?;
            let ver = release::cargo_version(&text)
                .ok_or_else(|| "versão não encontrada no Cargo.toml".to_string())?;
            release::check_tag(&tag, &ver)?;

            if tauri_conf.is_file() {
                let tv = read_json_version(&tauri_conf)?;
                if tv != ver {
                    return Err(format!(
                        "{} tem version {tv}, esperado {ver}",
                        tauri_conf.display()
                    ));
                }
            }
            if package_json.is_file() {
                let pv = read_json_version(&package_json)?;
                if pv != ver {
                    return Err(format!(
                        "{} tem version {pv}, esperado {ver}",
                        package_json.display()
                    ));
                }
            }
            if changelog.is_file() {
                let cl = fs::read_to_string(&changelog)
                    .map_err(|e| format!("{}: {e}", changelog.display()))?;
                if release::changelog_notes(&cl, &ver).is_empty() {
                    return Err(format!(
                        "{} não tem seção ## {ver} com notas",
                        changelog.display()
                    ));
                }
            }
            println!("Tag {tag} ok (Cargo.toml, tauri.conf.json, package.json, CHANGELOG.md).");
        }
        Commands::GerarChave {
            escrever,
            url,
            destino,
        } => {
            let mut seed = [0u8; 32];
            getrandom::getrandom(&mut seed).map_err(|e| format!("falha ao gerar entropia: {e}"))?;
            let sk = SigningKey::from_bytes(&seed);
            let priv_hex = hex_encode(&seed);
            let pub_hex = hex_encode(sk.verifying_key().as_bytes());
            println!("Chave pública: {pub_hex}");
            println!("Chave privada (guarde no segredo AC_CHAVE_PRIVADA): {priv_hex}");
            if escrever {
                if let Some(parent) = destino.parent() {
                    fs::create_dir_all(parent).map_err(|e| e.to_string())?;
                }
                let body = serde_json::to_string_pretty(&json!({
                    "chave_publica": pub_hex,
                    "servidor_url": url.trim_end_matches('/'),
                }))
                .unwrap_or_default();
                fs::write(&destino, format!("{body}\n"))
                    .map_err(|e| format!("{}: {e}", destino.display()))?;
                println!("Gravado em {}", destino.display());
            }
        }
        Commands::MontarRelease {
            tag,
            exe,
            saida,
            repo,
            cargo_toml,
            changelog,
            chave_privada,
        } => {
            let text = fs::read_to_string(&cargo_toml)
                .map_err(|e| format!("{}: {e}", cargo_toml.display()))?;
            let ver = release::cargo_version(&text)
                .ok_or_else(|| "versão não encontrada no Cargo.toml".to_string())?;
            release::check_tag(&tag, &ver)?;

            let repo_name = repo
                .filter(|r| !r.trim().is_empty())
                .or_else(|| std::env::var("GITHUB_REPOSITORY").ok())
                .unwrap_or_default();
            let key = match chave_privada {
                Some(k) if !k.trim().is_empty() => k,
                _ => std::env::var("AC_CHAVE_PRIVADA")
                    .map_err(|_| "defina --chave-privada ou AC_CHAVE_PRIVADA".to_string())?,
            };

            let exe_bytes = fs::read(&exe).map_err(|e| format!("{}: {e}", exe.display()))?;
            let info = release::sign_package(&key, &ver, ARTIFACT_KIND, &exe_bytes)?;
            let notes = fs::read_to_string(&changelog)
                .map(|c| release::changelog_notes(&c, &ver))
                .unwrap_or_default();
            let exe_name = format!("Autoclick-{ver}-windows.exe");
            let zip_name = format!("Autoclick-{ver}-windows.zip");
            let url = release::release_download_url(&repo_name, &tag, &exe_name);
            let man = release::build_manifest(&info, &url, &notes);
            let zip_bytes = release::zip_single_file("Autoclick.exe", &exe_bytes)?;

            fs::create_dir_all(&saida).map_err(|e| e.to_string())?;
            fs::write(saida.join(&exe_name), &exe_bytes).map_err(|e| e.to_string())?;
            fs::write(saida.join(&zip_name), &zip_bytes).map_err(|e| e.to_string())?;
            fs::write(
                saida.join("manifesto-rust.json"),
                serde_json::to_string_pretty(&man).unwrap_or_default(),
            )
            .map_err(|e| e.to_string())?;
            fs::write(
                saida.join(format!("{exe_name}.assinatura.json")),
                serde_json::to_string_pretty(&info).unwrap_or_default(),
            )
            .map_err(|e| e.to_string())?;
            fs::write(saida.join("notas.md"), &notes).map_err(|e| e.to_string())?;

            let sha_exe = info["sha256"].as_str().unwrap_or("");
            let sha_zip = sha256_hex(&zip_bytes);
            fs::write(
                saida.join("SHA256SUMS.txt"),
                format!("{sha_exe}  {exe_name}\n{sha_zip}  {zip_name}\n"),
            )
            .map_err(|e| e.to_string())?;

            write_github_output("versao", &ver);
            println!("Release {ver} montada em {}", saida.display());
        }
        Commands::MontarSite {
            tag,
            repo,
            arquivos,
            saida,
            dominio,
            atual,
            site_dir,
        } => {
            let ver = tag.trim().trim_start_matches(['v', 'V']).to_string();
            let current: Value = atual
                .as_ref()
                .and_then(|p| fs::read_to_string(p).ok())
                .and_then(|s| serde_json::from_str(&s).ok())
                .unwrap_or_else(|| json!({}));
            if !site::should_publish(&current, &ver) {
                write_github_output("deploy", "false");
                println!("Site já possui versão mais nova; mantendo.");
                return Ok(());
            }

            let sig_path = arquivos.join(format!("Autoclick-{ver}-windows.exe.assinatura.json"));
            let info_val: Value = if sig_path.is_file() {
                let raw = fs::read_to_string(&sig_path)
                    .map_err(|e| format!("{}: {e}", sig_path.display()))?;
                serde_json::from_str(&raw).map_err(|e| e.to_string())?
            } else {
                let man_path = arquivos.join("manifesto-rust.json");
                let raw = fs::read_to_string(&man_path)
                    .map_err(|e| format!("{}: {e}", man_path.display()))?;
                let man: Value = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
                man.get("atualizacoes")
                    .and_then(|a| a.get(ARTIFACT_KIND))
                    .cloned()
                    .ok_or_else(|| "assinatura ausente em manifesto-rust.json".to_string())?
            };

            let notes = fs::read_to_string(arquivos.join("notas.md")).unwrap_or_default();
            let cfg: Value = fs::read_to_string(site_dir.join("config.json"))
                .ok()
                .and_then(|s| serde_json::from_str(&s).ok())
                .unwrap_or_else(|| json!({}));

            let exe_name = format!("Autoclick-{ver}-windows.exe");
            let zip_name = format!("Autoclick-{ver}-windows.zip");
            let dl_url = release::release_download_url(&repo, &tag, &zip_name);
            let exe_url = release::release_download_url(&repo, &tag, &exe_name);
            let man = site::site_manifest(&current, &info_val, &exe_url, &notes, &cfg);
            let size = info_val["tamanho"].as_u64().unwrap_or(0);
            let sha = info_val["sha256"].as_str().unwrap_or("");
            let msg = cfg.get("mensagem").and_then(Value::as_str).unwrap_or("");

            fs::create_dir_all(saida.join("download")).map_err(|e| e.to_string())?;
            let _ = copy_if_exists(&site_dir.join("pagina.css"), &saida.join("pagina.css"))?;
            let _ = copy_if_exists(&site_dir.join("icone.png"), &saida.join("icone.png"))?;
            let has_shot = copy_if_exists(
                &site_dir.join("capturas/gravar.png"),
                &saida.join("img/gravar.png"),
            )?;

            fs::write(saida.join("CNAME"), format!("{}\n", dominio.trim()))
                .map_err(|e| e.to_string())?;
            fs::write(
                saida.join("manifesto.json"),
                serde_json::to_string_pretty(&man).unwrap_or_default(),
            )
            .map_err(|e| e.to_string())?;
            fs::write(
                saida.join("index.html"),
                site::home_page(&ver, size, has_shot),
            )
            .map_err(|e| e.to_string())?;
            fs::write(
                saida.join("download/index.html"),
                site::download_page(&ver, size, sha, &notes, &dl_url, msg),
            )
            .map_err(|e| e.to_string())?;
            fs::write(saida.join("robots.txt"), site::robots_txt()).map_err(|e| e.to_string())?;

            write_github_output("deploy", "true");
            println!("Site {ver} montado em {}", saida.display());
        }
    }
    Ok(())
}
