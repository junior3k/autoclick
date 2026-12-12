//! Static download site (`ac.cabro.me`) HTML & manifest builder.

use autoclick_domain::update::{ARTIFACT_KIND, is_newer_version};
use serde_json::{Map, Value, json};
use std::fmt::Write as _;

pub const INDEX_HOME: bool = false;
pub const INDEX_DOWNLOAD: bool = false;

const TXT: &[(&str, &str, &str)] = &[
    ("titulo", "Autoclick Inteligente", "Autoclick Inteligente"),
    (
        "sub",
        "Automação de cliques que reconhece botões na tela",
        "Click automation that recognizes buttons on screen",
    ),
    (
        "lema",
        "Grave uma vez.<br>Deixe o computador repetir.",
        "Record once.<br>Let your computer repeat it.",
    ),
    (
        "intro",
        "O Autoclick Inteligente grava o que você faz na tela e reproduz sozinho, reconhecendo os botões pelo desenho, mesmo quando a janela muda de lugar.",
        "Autoclick Inteligente records what you do on screen and plays it back by itself, recognizing buttons by how they look, even when the window moves.",
    ),
    ("baixar", "⬇ Baixar para Windows", "⬇ Download for Windows"),
    ("baixar_curto", "Baixar", "Download"),
    ("inicio", "← Início", "← Home"),
    ("f1t", "Gravar e reproduzir", "Record and replay"),
    (
        "f1",
        "Cliques, arrastos e teclas com o tempo certo. Repita uma vez, várias vezes ou em loop.",
        "Clicks, drags and keys with the right timing. Replay once, many times or in a loop.",
    ),
    ("f2t", "Rotinas", "Routines"),
    (
        "f2",
        "Junte várias gravações em ordem, com esperas e repetições a cada tantos minutos.",
        "Chain several recordings in order, with waits and repeats every few minutes.",
    ),
    ("f3t", "Automático", "Automatic"),
    (
        "f3",
        "Fica de olho na tela e clica sozinho nos botões que reconhece, na hora em que aparecem.",
        "Watches the screen and clicks the buttons it recognizes the moment they show up.",
    ),
    ("comecar", "Como começar", "Getting started"),
    ("p1t", "Baixe e extraia", "Download and extract"),
    (
        "p1",
        "O arquivo .zip inteiro, numa pasta.",
        "The whole .zip, into a folder.",
    ),
    ("p2t", "Abra o Autoclick.exe", "Open Autoclick.exe"),
    (
        "p2",
        "Escolha a janela do seu jogo.",
        "Pick your game window.",
    ),
    ("p3t", "Grave e reproduza", "Record and play"),
    (
        "p3",
        "Aperte Gravar, faça uma vez e aperte F9.",
        "Press Record, do it once, press F9.",
    ),
    ("cta", "Pronto para testar?", "Ready to try it?"),
    (
        "cta_p",
        "Baixe em segundos. Suas gravações e botões ficam no seu computador.",
        "Download in seconds. Your recordings and buttons stay on your computer.",
    ),
    (
        "rodape",
        "Atualizações assinadas digitalmente.",
        "Digitally signed updates.",
    ),
    (
        "o1",
        "Extraia o <b>.zip</b> inteiro numa pasta (não rode de dentro do zip).",
        "Extract the whole <b>.zip</b> into a folder (don’t run it from inside the zip).",
    ),
    (
        "o2",
        "Dê dois cliques em <b>Autoclick.exe</b>.",
        "Double-click <b>Autoclick.exe</b>.",
    ),
    (
        "o3",
        "Para atualizar depois: Configurações → Manutenção → Verificar.",
        "To update later: Settings → Maintenance → Check.",
    ),
    (
        "aviso_win",
        "Se o Windows avisar “protegeu seu computador”: clique em <b>Mais informações</b> e depois em <b>Executar assim mesmo</b>.",
        "If Windows says it “protected your PC”: click <b>More info</b>, then <b>Run anyway</b>.",
    ),
    ("novidades", "Novidades", "What’s new"),
    ("conferir", "Conferir o arquivo", "Check the file"),
    ("versao", "Versão", "Version"),
];

fn t(key: &str) -> String {
    let (pt, en) = TXT
        .iter()
        .find(|(k, _, _)| *k == key)
        .map_or(("", ""), |(_, p, e)| (*p, *e));
    format!("<span class=\"pt\">{pt}</span><span class=\"en\">{en}</span>")
}

const LANG_SCRIPT: &str = "(function(){var d=document.documentElement,l=null;try{l=new URLSearchParams(location.search).get('lang')||localStorage.getItem('ac_lang')}catch(e){}if(l!=='pt'&&l!=='en'){l=((navigator.language||'en').toLowerCase().indexOf('pt')===0)?'pt':'en'}d.setAttribute('data-l',l);d.lang=l==='pt'?'pt-BR':'en-US';window.addEventListener('DOMContentLoaded',function(){var b=document.querySelectorAll('[data-set]');for(var i=0;i<b.length;i++){b[i].addEventListener('click',function(){var n=this.getAttribute('data-set');d.setAttribute('data-l',n);d.lang=n==='pt'?'pt-BR':'en-US';try{localStorage.setItem('ac_lang',n)}catch(e){}})}})})();";

#[must_use]
pub fn escape_html(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#x27;")
}

fn head(prefix: &str, index: bool) -> String {
    let robots = if index {
        ""
    } else {
        "<meta name=\"robots\" content=\"noindex\">"
    };
    format!(
        "<meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\">{robots}<title>Autoclick Inteligente</title><link rel=\"icon\" href=\"{prefix}icone.png\"><link rel=\"stylesheet\" href=\"{prefix}pagina.css\"><script>{LANG_SCRIPT}</script>"
    )
}

fn lang_switcher() -> &'static str {
    "<span class=\"idioma\"><button type=\"button\" data-set=\"pt\">PT</button><button type=\"button\" data-set=\"en\">EN</button></span>"
}

fn mb(size: u64) -> String {
    format!("{:.0} MB", size as f64 / 1_048_576.0)
}

#[must_use]
pub fn home_page(version: &str, size: u64, has_screenshot: bool) -> String {
    let icons = ["●", "⛓", "⚡"];
    let mut cards = String::new();
    for n in 1..=3 {
        let _ = write!(
            cards,
            "<div class=\"cartao\"><i>{}</i><h3>{}</h3><p>{}</p></div>",
            icons[n - 1],
            t(&format!("f{n}t")),
            t(&format!("f{n}"))
        );
    }
    let mut steps = String::new();
    for n in 1..=3 {
        let _ = write!(
            steps,
            "<div><span class=\"num\">{n}</span><p><b>{}</b><span>{}</span></p></div>",
            t(&format!("p{n}t")),
            t(&format!("p{n}"))
        );
    }
    let shot = if has_screenshot {
        "<div class=\"captura\"><img src=\"img/gravar.png\" alt=\"\"></div>"
    } else {
        ""
    };
    let info = format!("{} {} · {}", t("versao"), escape_html(version), mb(size));
    format!(
        "<!doctype html><html lang=\"pt-BR\"><head>{}</head><body class=\"home\"><header class=\"topo\"><img src=\"icone.png\" alt=\"\"><b>Autoclick</b><nav><a href=\"download/\">{}</a>{}</nav></header><section class=\"heroi\"><h1>{}</h1><p>{}</p><a class=\"botao\" href=\"download/\">{}</a><p class=\"dica2\">{info}</p></section>{shot}<section class=\"cartoes\">{cards}</section><section class=\"passos\"><h2>{}</h2><div class=\"passos-grade\">{steps}</div></section><section class=\"chamada\"><h2>{}</h2><p>{}</p><a class=\"botao\" href=\"download/\">{}</a></section><footer class=\"rodape\">{}</footer></body></html>",
        head("", INDEX_HOME),
        t("baixar_curto"),
        lang_switcher(),
        t("lema"),
        t("intro"),
        t("baixar"),
        t("comecar"),
        t("cta"),
        t("cta_p"),
        t("baixar"),
        t("rodape")
    )
}

#[must_use]
pub fn download_page(
    version: &str,
    size: u64,
    sha: &str,
    notes: &str,
    download_url: &str,
    message: &str,
) -> String {
    let notice = if message.is_empty() {
        String::new()
    } else {
        format!("<p class=\"aviso\">{}</p>", escape_html(message))
    };
    let notes_html = if notes.is_empty() {
        String::new()
    } else {
        format!(
            "<details><summary>{}</summary><p>{}</p></details>",
            t("novidades"),
            escape_html(notes).replace('\n', "<br>")
        )
    };
    format!(
        "<!doctype html><html lang=\"pt-BR\"><head>{}</head><body><main><p class=\"volta\"><a href=\"../\">{}</a>{}</p><img src=\"../icone.png\" alt=\"\"><h1>{}</h1><p class=\"sub\">{}</p>{notice}<a class=\"botao\" href=\"{}\">{}</a><p class=\"dica\">{} {} · {}</p><ol><li>{}</li><li>{}</li><li>{}</li></ol><p class=\"dica\">{}</p>{notes_html}<details><summary>{} (SHA-256)</summary><code>{}</code></details></main></body></html>",
        head("../", INDEX_DOWNLOAD),
        t("inicio"),
        lang_switcher(),
        t("titulo"),
        t("sub"),
        escape_html(download_url),
        t("baixar"),
        t("versao"),
        escape_html(version),
        mb(size),
        t("o1"),
        t("o2"),
        t("o3"),
        t("aviso_win"),
        t("conferir"),
        escape_html(sha)
    )
}

#[must_use]
pub fn robots_txt() -> String {
    match (INDEX_HOME, INDEX_DOWNLOAD) {
        (true, true) => "User-agent: *\nAllow: /\n".to_string(),
        (false, _) => "User-agent: *\nDisallow: /\n".to_string(),
        (true, false) => "User-agent: *\nDisallow: /download\n".to_string(),
    }
}

#[must_use]
pub fn live_version(manifest: &Value) -> String {
    manifest
        .pointer(&format!("/atualizacoes/{ARTIFACT_KIND}/versao"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string()
}

#[must_use]
pub fn site_manifest(
    current: &Value,
    info: &Value,
    url: &str,
    notes: &str,
    config: &Value,
) -> Value {
    let message = config.get("mensagem").and_then(Value::as_str).unwrap_or("");
    let minimum = config
        .get("minima")
        .and_then(Value::as_str)
        .filter(|m| !m.is_empty())
        .unwrap_or("0");
    let mut item: Map<String, Value> = info.as_object().cloned().unwrap_or_default();
    item.insert("url".into(), json!(url));
    item.insert("canal".into(), json!("estavel"));
    item.insert("notas".into(), json!(notes));
    item.insert("minima".into(), json!(minimum));
    let mut updates: Map<String, Value> = current
        .get("atualizacoes")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    updates.insert(ARTIFACT_KIND.into(), Value::Object(item));
    json!({"mensagem": message, "atualizacoes": Value::Object(updates)})
}

#[must_use]
pub fn should_publish(current: &Value, version: &str) -> bool {
    let live = live_version(current);
    live.is_empty() || !is_newer_version(&live, version)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manifesto_mantem_o_exe_do_python_e_troca_o_do_rust() {
        let atual = json!({
            "mensagem": "velha",
            "atualizacoes": {"exe": {"versao": "0.15.2"}, "rust-exe": {"versao": "0.39.0"}}
        });
        let info = json!({
            "versao": "0.40.1", "artefato": "rust-exe", "sha256": "aa", "tamanho": 5, "assinatura": "bb"
        });
        let m = site_manifest(
            &atual,
            &info,
            "https://x/y.exe",
            "notas",
            &json!({"mensagem": "oi", "minima": "0.30.0"}),
        );
        assert_eq!(m["mensagem"], "oi");
        assert_eq!(m["atualizacoes"]["exe"]["versao"], "0.15.2");
        assert_eq!(m["atualizacoes"]["rust-exe"]["versao"], "0.40.1");
        assert_eq!(m["atualizacoes"]["rust-exe"]["minima"], "0.30.0");
        assert_eq!(m["atualizacoes"]["rust-exe"]["url"], "https://x/y.exe");
        let sem = site_manifest(&json!({}), &info, "u", "", &json!({}));
        assert_eq!(sem["atualizacoes"]["rust-exe"]["minima"], "0");
    }

    #[test]
    fn site_nunca_regride() {
        let no_ar = json!({"atualizacoes": {"rust-exe": {"versao": "0.41.0"}}});
        assert!(!should_publish(&no_ar, "0.40.1"));
        assert!(should_publish(&no_ar, "0.41.0") && should_publish(&no_ar, "0.42.0"));
        assert!(should_publish(
            &json!({"atualizacoes": {"exe": {"versao": "0.15.2"}}}),
            "0.1.0"
        ));
    }

    #[test]
    fn paginas_escapam_o_texto_e_apontam_para_a_release() {
        let p = download_page(
            "0.40.1",
            3 * 1_048_576,
            "abc",
            "linha <b>1</b>\nlinha 2",
            "https://g/h.zip",
            "aviso & cia",
        );
        assert!(p.contains("linha &lt;b&gt;1&lt;/b&gt;<br>linha 2"));
        assert!(p.contains("aviso &amp; cia"));
        assert!(p.contains("href=\"https://g/h.zip\"") && p.contains("3 MB"));
        let h = home_page("0.40.1", 1_048_576, true);
        assert!(h.contains("img/gravar.png") && h.contains("download/"));
        assert!(!home_page("1", 1, false).contains("img/gravar.png"));
        assert_eq!(robots_txt(), "User-agent: *\nDisallow: /\n");
    }
}
