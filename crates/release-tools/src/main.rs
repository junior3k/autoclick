#![forbid(unsafe_code)]

mod release;
mod site;

use autoclick_domain::update::ARTIFACT_KIND;
use clap::{Parser, Subcommand};
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Parser)]
#[command(
    name = "autoclick-release-tools",
    about = "Release packaging and signing CLI"
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Verify git tag matches Cargo.toml version
    CheckTag {
        #[arg(long)]
        tag: String,
        #[arg(long, default_value = "Cargo.toml")]
        cargo_toml: PathBuf,
    },
    /// Package, sign, and generate manifest for a release binary
    Package {
        #[arg(long)]
        exe: PathBuf,
        #[arg(long)]
        out_dir: PathBuf,
        #[arg(long)]
        version: String,
        #[arg(long)]
        repo: String,
        #[arg(long, default_value = "CHANGELOG.md")]
        changelog: PathBuf,
        #[arg(long)]
        private_key: Option<String>,
    },
    /// Build static download site (`ac.cabro.me`)
    Site {
        #[arg(long)]
        manifest_in: PathBuf,
        #[arg(long)]
        info: PathBuf,
        #[arg(long)]
        site_dir: PathBuf,
        #[arg(long)]
        out_dir: PathBuf,
        #[arg(long)]
        repo: String,
        #[arg(long)]
        version: String,
    },
}

fn main() -> Result<(), String> {
    let cli = Cli::parse();
    match cli.command {
        Commands::CheckTag { tag, cargo_toml } => {
            let text = fs::read_to_string(&cargo_toml)
                .map_err(|e| format!("{}: {e}", cargo_toml.display()))?;
            let ver = release::cargo_version(&text)
                .ok_or_else(|| "versão não encontrada no Cargo.toml".to_string())?;
            release::check_tag(&tag, &ver)?;
            println!("Tag {tag} ok.");
        }
        Commands::Package {
            exe,
            out_dir,
            version,
            repo,
            changelog,
            private_key,
        } => {
            let key = match private_key {
                Some(k) if !k.trim().is_empty() => k,
                _ => std::env::var("AC_CHAVE_PRIVADA")
                    .map_err(|_| "defina --private-key ou AC_CHAVE_PRIVADA".to_string())?,
            };
            let exe_bytes = fs::read(&exe).map_err(|e| format!("{}: {e}", exe.display()))?;
            let info = release::sign_package(&key, &version, ARTIFACT_KIND, &exe_bytes)?;
            let notes = fs::read_to_string(&changelog)
                .map(|c| release::changelog_notes(&c, &version))
                .unwrap_or_default();
            let tag = format!("v{version}");
            let exe_name = format!("Autoclick-{version}-windows.exe");
            let zip_name = format!("Autoclick-{version}-windows.zip");
            let url = release::release_download_url(&repo, &tag, &exe_name);
            let man = release::build_manifest(&info, &url, &notes);
            let zip_bytes = release::zip_single_file("Autoclick.exe", &exe_bytes)?;

            fs::create_dir_all(&out_dir).map_err(|e| e.to_string())?;
            fs::write(out_dir.join(&exe_name), &exe_bytes).map_err(|e| e.to_string())?;
            fs::write(out_dir.join(&zip_name), &zip_bytes).map_err(|e| e.to_string())?;
            fs::write(
                out_dir.join("manifesto-rust.json"),
                serde_json::to_string_pretty(&man).unwrap_or_default(),
            )
            .map_err(|e| e.to_string())?;
            fs::write(
                out_dir.join(format!("{exe_name}.assinatura.json")),
                serde_json::to_string_pretty(&info).unwrap_or_default(),
            )
            .map_err(|e| e.to_string())?;
            let sha_exe = info["sha256"].as_str().unwrap_or("");
            let sha_zip = autoclick_domain::crypto::sha256_hex(&zip_bytes);
            fs::write(
                out_dir.join("SHA256SUMS.txt"),
                format!("{sha_exe}  {exe_name}\n{sha_zip}  {zip_name}\n"),
            )
            .map_err(|e| e.to_string())?;
        }
        Commands::Site {
            manifest_in,
            info,
            site_dir,
            out_dir,
            repo,
            version,
        } => {
            let current: Value = fs::read_to_string(&manifest_in)
                .ok()
                .and_then(|s| serde_json::from_str(&s).ok())
                .unwrap_or_else(|| serde_json::json!({}));
            if !site::should_publish(&current, &version) {
                println!("Site já possui versão mais nova; mantendo.");
                return Ok(());
            }
            let info_val: Value = serde_json::from_str(
                &fs::read_to_string(&info).map_err(|e| format!("{}: {e}", info.display()))?,
            )
            .map_err(|e| e.to_string())?;
            let cfg: Value = fs::read_to_string(site_dir.join("config.json"))
                .ok()
                .and_then(|s| serde_json::from_str(&s).ok())
                .unwrap_or_else(|| serde_json::json!({}));

            let tag = format!("v{version}");
            let exe_name = format!("Autoclick-{version}-windows.exe");
            let zip_name = format!("Autoclick-{version}-windows.zip");
            let dl_url = release::release_download_url(&repo, &tag, &zip_name);
            let exe_url = release::release_download_url(&repo, &tag, &exe_name);
            let man = site::site_manifest(&current, &info_val, &exe_url, "", &cfg);
            let size = info_val["tamanho"].as_u64().unwrap_or(0);
            let sha = info_val["sha256"].as_str().unwrap_or("");
            let msg = cfg.get("mensagem").and_then(Value::as_str).unwrap_or("");
            let has_shot = Path::new("site/img/gravar.png").is_file();

            fs::create_dir_all(out_dir.join("download")).map_err(|e| e.to_string())?;
            fs::write(
                out_dir.join("manifesto.json"),
                serde_json::to_string_pretty(&man).unwrap_or_default(),
            )
            .map_err(|e| e.to_string())?;
            fs::write(
                out_dir.join("index.html"),
                site::home_page(&version, size, has_shot),
            )
            .map_err(|e| e.to_string())?;
            fs::write(
                out_dir.join("download/index.html"),
                site::download_page(&version, size, sha, "", &dl_url, msg),
            )
            .map_err(|e| e.to_string())?;
            fs::write(out_dir.join("robots.txt"), site::robots_txt()).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}
