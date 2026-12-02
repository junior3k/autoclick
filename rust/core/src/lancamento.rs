//! Montagem de uma versão para publicar (o que o `xtask` faz): conferir a tag, pegar as notas do
//! CHANGELOG, assinar o pacote e montar o manifesto. Mesmos formatos dos scripts Python
//! (`tools/montar_release*.py`), para o atualizador do programa aceitar sem mudança.

use crate::atualizacao::mensagem_do_pacote;
use crate::cripto::{de_hex, ed25519_assinar, hex, sha256};
use serde_json::{json, Map, Value};

/// Primeira linha `version = "x.y.z"` de um Cargo.toml.
pub fn versao_do_cargo(texto: &str) -> Option<String> {
    texto.lines().find_map(|l| {
        let r = l.strip_prefix("version")?.trim_start().strip_prefix('=')?.trim();
        let v = r.strip_prefix('"')?.split('"').next()?;
        (!v.is_empty()).then(|| v.to_string())
    })
}

/// A tag precisa ser `v` + a versão do código. Devolve a versão.
pub fn conferir_tag(tag: &str, versao_codigo: &str) -> Result<String, String> {
    if tag == format!("v{versao_codigo}") {
        Ok(versao_codigo.to_string())
    } else {
        Err(format!("a tag {tag} não é igual à versão do código (v{versao_codigo} em rust/app/Cargo.toml)"))
    }
}

fn eh_titulo_da_versao(linha: &str, versao: &str) -> bool {
    let Some(r) = linha.strip_prefix("##") else { return false };
    if !r.starts_with(char::is_whitespace) {
        return false;
    }
    let r = r.trim_start();
    let r = r.strip_prefix('[').unwrap_or(r);
    let r = r.strip_prefix(['v', 'V']).unwrap_or(r);
    match r.strip_prefix(versao) {
        Some(resto) => !resto.starts_with(|c: char| c.is_ascii_digit() || c == '.'),
        None => false,
    }
}

/// Texto da seção `## <versão>` do CHANGELOG (sem o título), ou vazio.
pub fn notas_do_changelog(changelog: &str, versao: &str) -> String {
    let mut dentro = false;
    let mut linhas: Vec<&str> = vec![];
    for l in changelog.lines() {
        let titulo = l.starts_with("##") && l[2..].starts_with(char::is_whitespace);
        if dentro {
            if titulo {
                break;
            }
            linhas.push(l);
        } else if eh_titulo_da_versao(l, versao) {
            dentro = true;
        }
    }
    linhas.join("\n").trim().to_string()
}

pub fn semente_de_hex(t: &str) -> Result<Vec<u8>, String> {
    match de_hex(t.trim()) {
        Some(s) if s.len() == 32 => Ok(s),
        _ => Err("a chave privada (AC_CHAVE_PRIVADA) não tem 64 caracteres hexadecimais".to_string()),
    }
}

/// `{versao, artefato, sha256, tamanho, assinatura}` do arquivo, assinado com a chave privada.
pub fn assinar_pacote(semente_hex: &str, versao: &str, artefato: &str, dados: &[u8]) -> Result<Value, String> {
    let semente = semente_de_hex(semente_hex)?;
    let sha = hex(&sha256(dados));
    let tamanho = dados.len() as u64;
    let assin = ed25519_assinar(&semente, &mensagem_do_pacote(versao, artefato, &sha, tamanho)).ok_or("falha ao assinar")?;
    Ok(json!({"versao": versao, "artefato": artefato, "sha256": sha, "tamanho": tamanho, "assinatura": hex(&assin)}))
}

pub fn url_da_release(repo: &str, tag: &str, nome: &str) -> String {
    format!("https://github.com/{repo}/releases/download/{tag}/{nome}")
}

/// Manifesto no mesmo formato do site: `{mensagem, atualizacoes: {artefato: {...}}}`.
pub fn manifesto(info: &Value, url: &str, notas: &str) -> Value {
    let artefato = info["artefato"].as_str().unwrap_or("").to_string();
    let mut item: Map<String, Value> = info.as_object().cloned().unwrap_or_default();
    item.insert("url".into(), json!(url));
    item.insert("canal".into(), json!("estavel"));
    item.insert("notas".into(), json!(notas));
    item.insert("minima".into(), json!("0"));
    let mut atual = Map::new();
    atual.insert(artefato, Value::Object(item));
    json!({"mensagem": "", "atualizacoes": Value::Object(atual)})
}

/// Zip com um único arquivo, sem compressão (o .exe já é pequeno e isso dispensa bibliotecas).
pub fn zip_de_um_arquivo(nome: &str, dados: &[u8]) -> Vec<u8> {
    let crc = crate::png::crc32(dados);
    let n = nome.as_bytes();
    let tam = dados.len() as u32;
    let mut z: Vec<u8> = vec![];
    let cabeca = |z: &mut Vec<u8>, central: bool| {
        z.extend(if central { [0x50, 0x4b, 1, 2] } else { [0x50, 0x4b, 3, 4] });
        if central {
            z.extend(20u16.to_le_bytes()); // criado por
        }
        z.extend(20u16.to_le_bytes()); // versão necessária
        z.extend(0x0800u16.to_le_bytes()); // nome em UTF-8
        z.extend(0u16.to_le_bytes()); // sem compressão
        z.extend(0u16.to_le_bytes()); // hora
        z.extend(0x0021u16.to_le_bytes()); // data (1980-01-01)
        z.extend(crc.to_le_bytes());
        z.extend(tam.to_le_bytes());
        z.extend(tam.to_le_bytes());
        z.extend((n.len() as u16).to_le_bytes());
        z.extend(0u16.to_le_bytes()); // extra
        if central {
            z.extend([0u8; 6]); // comentário, disco, atributos internos
            z.extend(0u32.to_le_bytes()); // atributos externos
            z.extend(0u32.to_le_bytes()); // posição do cabeçalho local
        }
        z.extend(n);
    };
    cabeca(&mut z, false);
    z.extend(dados);
    let inicio_central = z.len() as u32;
    cabeca(&mut z, true);
    let tam_central = z.len() as u32 - inicio_central;
    z.extend([0x50, 0x4b, 5, 6, 0, 0, 0, 0, 1, 0, 1, 0]);
    z.extend(tam_central.to_le_bytes());
    z.extend(inicio_central.to_le_bytes());
    z.extend(0u16.to_le_bytes());
    z
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::atualizacao::ARTEFATO;
    use crate::cripto::{ed25519_chave_publica, ed25519_verificar_hex};

    #[test]
    fn versao_e_tag() {
        assert_eq!(versao_do_cargo("[package]\nname = \"x\"\nversion = \"0.32.0\"\n").as_deref(), Some("0.32.0"));
        assert_eq!(versao_do_cargo("[package]\nname = \"x\"\n"), None);
        assert_eq!(conferir_tag("v0.32.0", "0.32.0").unwrap(), "0.32.0");
        assert!(conferir_tag("v0.32.1", "0.32.0").is_err());
        assert!(conferir_tag("0.32.0", "0.32.0").is_err());
    }

    #[test]
    fn notas() {
        let c = "# Histórico\n\n## 0.10.0\n- dez\n\n## 0.1.0\n- um\n- dois\n\n## [v0.0.9] - antigo\n- nove\n";
        assert_eq!(notas_do_changelog(c, "0.1.0"), "- um\n- dois");
        assert_eq!(notas_do_changelog(c, "0.10.0"), "- dez");
        assert_eq!(notas_do_changelog(c, "0.0.9"), "- nove");
        assert_eq!(notas_do_changelog(c, "0.2.0"), "");
        assert_eq!(notas_do_changelog(c, "0.1"), "", "0.1 não é 0.1.0 nem 0.10.0");
    }

    #[test]
    fn pacote_assinado_e_aceito_pelo_verificador() {
        let semente = "9d61b19deffd5a60ba844af492ec2cc44449c5697b326919703bac031cae7f60";
        let publica = hex(&ed25519_chave_publica(&de_hex(semente).unwrap()).unwrap());
        let info = assinar_pacote(semente, "0.32.0", ARTEFATO, b"conteudo do exe").unwrap();
        assert_eq!(info["tamanho"], 15);
        let msg = mensagem_do_pacote("0.32.0", ARTEFATO, info["sha256"].as_str().unwrap(), 15);
        assert!(ed25519_verificar_hex(&publica, &msg, info["assinatura"].as_str().unwrap()));
        assert!(!ed25519_verificar_hex(&publica, b"outra coisa", info["assinatura"].as_str().unwrap()));
        assert!(assinar_pacote("123", "0.32.0", ARTEFATO, b"x").is_err());
    }

    #[test]
    fn manifesto_que_o_atualizador_le() {
        let semente = "4ccd089b28ff96da9db6c346ec114e0f5b8a319f35aba624da8cf6ed4fb8a6fb";
        let publica = hex(&ed25519_chave_publica(&de_hex(semente).unwrap()).unwrap());
        let info = assinar_pacote(semente, "0.99.0", ARTEFATO, b"abc").unwrap();
        let url = url_da_release("a/b", "v0.99.0", "Autoclick-0.99.0-windows.exe");
        assert_eq!(url, "https://github.com/a/b/releases/download/v0.99.0/Autoclick-0.99.0-windows.exe");
        let m = manifesto(&info, &url, "- novidade");
        let item = &m["atualizacoes"][ARTEFATO];
        assert_eq!(item["canal"], "estavel");
        assert_eq!(item["notas"], "- novidade");
        assert_eq!(item["minima"], "0");
        assert_eq!(item["url"], url);
        let msg = mensagem_do_pacote(item["versao"].as_str().unwrap(), ARTEFATO, item["sha256"].as_str().unwrap(), item["tamanho"].as_u64().unwrap());
        assert!(ed25519_verificar_hex(&publica, &msg, item["assinatura"].as_str().unwrap()));
    }

    #[test]
    fn zip_simples_tem_estrutura_valida() {
        let z = zip_de_um_arquivo("Autoclick.exe", b"MZ0123456789");
        assert_eq!(&z[..4], b"PK\x03\x04");
        assert_eq!(&z[z.len() - 22..z.len() - 18], b"PK\x05\x06");
        std::fs::write(std::env::temp_dir().join("ac_teste_lancamento.zip"), &z).unwrap();
    }
}
