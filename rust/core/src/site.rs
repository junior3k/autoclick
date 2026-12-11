//! Páginas do site de download (ac.cabro.me) e o manifesto que o atualizador lê. Portado de
//! `legacy/tools/montar_release.py`: mesmos textos, mesmas classes de CSS, mesmo formato de manifesto.

use crate::atualizacao::{mais_nova, ARTEFATO};
use serde_json::{json, Map, Value};

/// Aparecer no Google? Hoje NÃO. Troque para `true` e publique uma tag nova para liberar.
pub const INDEXAR_PRINCIPAL: bool = false;
pub const INDEXAR_DOWNLOAD: bool = false;

/// (pt-BR, en-US)
const TXT: &[(&str, &str, &str)] = &[
    ("titulo", "Autoclick Inteligente", "Autoclick Inteligente"),
    ("sub", "Automação de cliques que reconhece botões na tela", "Click automation that recognizes buttons on screen"),
    ("lema", "Grave uma vez.<br>Deixe o computador repetir.", "Record once.<br>Let your computer repeat it."),
    ("intro", "O Autoclick Inteligente grava o que você faz na tela e reproduz sozinho, reconhecendo os botões pelo desenho, mesmo quando a janela muda de lugar.", "Autoclick Inteligente records what you do on screen and plays it back by itself, recognizing buttons by how they look, even when the window moves."),
    ("baixar", "⬇ Baixar para Windows", "⬇ Download for Windows"),
    ("baixar_curto", "Baixar", "Download"),
    ("inicio", "← Início", "← Home"),
    ("f1t", "Gravar e reproduzir", "Record and replay"),
    ("f1", "Cliques, arrastos e teclas com o tempo certo. Repita uma vez, várias vezes ou em loop.", "Clicks, drags and keys with the right timing. Replay once, many times or in a loop."),
    ("f2t", "Rotinas", "Routines"),
    ("f2", "Junte várias gravações em ordem, com esperas e repetições a cada tantos minutos.", "Chain several recordings in order, with waits and repeats every few minutes."),
    ("f3t", "Automático", "Automatic"),
    ("f3", "Fica de olho na tela e clica sozinho nos botões que reconhece, na hora em que aparecem.", "Watches the screen and clicks the buttons it recognizes the moment they show up."),
    ("comecar", "Como começar", "Getting started"),
    ("p1t", "Baixe e extraia", "Download and extract"),
    ("p1", "O arquivo .zip inteiro, numa pasta.", "The whole .zip, into a folder."),
    ("p2t", "Abra o Autoclick.exe", "Open Autoclick.exe"),
    ("p2", "Escolha a janela do seu jogo.", "Pick your game window."),
    ("p3t", "Grave e reproduza", "Record and play"),
    ("p3", "Aperte Gravar, faça uma vez e aperte F9.", "Press Record, do it once, press F9."),
    ("cta", "Pronto para testar?", "Ready to try it?"),
    ("cta_p", "Baixe em segundos. Suas gravações e botões ficam no seu computador.", "Download in seconds. Your recordings and buttons stay on your computer."),
    ("rodape", "Atualizações assinadas digitalmente.", "Digitally signed updates."),
    ("o1", "Extraia o <b>.zip</b> inteiro numa pasta (não rode de dentro do zip).", "Extract the whole <b>.zip</b> into a folder (don’t run it from inside the zip)."),
    ("o2", "Dê dois cliques em <b>Autoclick.exe</b>.", "Double-click <b>Autoclick.exe</b>."),
    ("o3", "Para atualizar depois: Configurações → Manutenção → Verificar.", "To update later: Settings → Maintenance → Check."),
    ("aviso_win", "Se o Windows avisar “protegeu seu computador”: clique em <b>Mais informações</b> e depois em <b>Executar assim mesmo</b>.", "If Windows says it “protected your PC”: click <b>More info</b>, then <b>Run anyway</b>."),
    ("novidades", "Novidades", "What’s new"),
    ("conferir", "Conferir o arquivo", "Check the file"),
    ("versao", "Versão", "Version"),
];

/// O texto nos dois idiomas; o CSS mostra só o do idioma escolhido (sem JavaScript, fica em português).
fn t(chave: &str) -> String {
    let (pt, en) = TXT.iter().find(|(k, _, _)| *k == chave).map_or(("", ""), |(_, p, e)| (p, e));
    format!("<span class=\"pt\">{pt}</span><span class=\"en\">{en}</span>")
}

/// Escolhe o idioma ANTES de desenhar a página: ?lang=en, a última escolha, ou o idioma do navegador.
const SCRIPT_IDIOMA: &str = "(function(){var d=document.documentElement,l=null;try{l=new URLSearchParams(location.search).get('lang')||localStorage.getItem('ac_lang')}catch(e){}if(l!=='pt'&&l!=='en'){l=((navigator.language||'en').toLowerCase().indexOf('pt')===0)?'pt':'en'}d.setAttribute('data-l',l);d.lang=l==='pt'?'pt-BR':'en-US';window.addEventListener('DOMContentLoaded',function(){var b=document.querySelectorAll('[data-set]');for(var i=0;i<b.length;i++){b[i].addEventListener('click',function(){var n=this.getAttribute('data-set');d.setAttribute('data-l',n);d.lang=n==='pt'?'pt-BR':'en-US';try{localStorage.setItem('ac_lang',n)}catch(e){}})}})})();";

pub fn escapar(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&#x27;")
}

fn cabeca(prefixo: &str, indexar: bool) -> String {
    let robots = if indexar { "" } else { "<meta name=\"robots\" content=\"noindex\">" };
    format!("<meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\">{robots}<title>Autoclick Inteligente</title><link rel=\"icon\" href=\"{prefixo}icone.png\"><link rel=\"stylesheet\" href=\"{prefixo}pagina.css\"><script>{SCRIPT_IDIOMA}</script>")
}

fn seletor_idioma() -> &'static str {
    "<span class=\"idioma\"><button type=\"button\" data-set=\"pt\">PT</button><button type=\"button\" data-set=\"en\">EN</button></span>"
}

fn mb(tamanho: u64) -> String {
    format!("{:.0} MB", tamanho as f64 / 1_048_576.0)
}

/// A página de apresentação (`/`).
pub fn pagina_principal(versao: &str, tamanho: u64, tem_captura: bool) -> String {
    let icones = ["●", "⛓", "⚡"];
    let cartoes: String = (1..=3).map(|n| format!("<div class=\"cartao\"><i>{}</i><h3>{}</h3><p>{}</p></div>", icones[n - 1], t(&format!("f{n}t")), t(&format!("f{n}")))).collect();
    let passos: String = (1..=3).map(|n| format!("<div><span class=\"num\">{n}</span><p><b>{}</b><span>{}</span></p></div>", t(&format!("p{n}t")), t(&format!("p{n}")))).collect();
    let captura = if tem_captura { "<div class=\"captura\"><img src=\"img/gravar.png\" alt=\"\"></div>" } else { "" };
    let info = format!("{} {} · {}", t("versao"), escapar(versao), mb(tamanho));
    format!(
        "<!doctype html><html lang=\"pt-BR\"><head>{}</head><body class=\"home\"><header class=\"topo\"><img src=\"icone.png\" alt=\"\"><b>Autoclick</b><nav><a href=\"download/\">{}</a>{}</nav></header><section class=\"heroi\"><h1>{}</h1><p>{}</p><a class=\"botao\" href=\"download/\">{}</a><p class=\"dica2\">{info}</p></section>{captura}<section class=\"cartoes\">{cartoes}</section><section class=\"passos\"><h2>{}</h2><div class=\"passos-grade\">{passos}</div></section><section class=\"chamada\"><h2>{}</h2><p>{}</p><a class=\"botao\" href=\"download/\">{}</a></section><footer class=\"rodape\">{}</footer></body></html>",
        cabeca("", INDEXAR_PRINCIPAL), t("baixar_curto"), seletor_idioma(), t("lema"), t("intro"), t("baixar"), t("comecar"), t("cta"), t("cta_p"), t("baixar"), t("rodape")
    )
}

/// A página de download (`/download/`): botão, versão, passos, aviso do Windows, novidades e SHA-256.
pub fn pagina_download(versao: &str, tamanho: u64, sha: &str, notas: &str, url_download: &str, mensagem: &str) -> String {
    let aviso = if mensagem.is_empty() { String::new() } else { format!("<p class=\"aviso\">{}</p>", escapar(mensagem)) };
    let notas_html = if notas.is_empty() { String::new() } else { format!("<details><summary>{}</summary><p>{}</p></details>", t("novidades"), escapar(notas).replace('\n', "<br>")) };
    format!(
        "<!doctype html><html lang=\"pt-BR\"><head>{}</head><body><main><p class=\"volta\"><a href=\"../\">{}</a>{}</p><img src=\"../icone.png\" alt=\"\"><h1>{}</h1><p class=\"sub\">{}</p>{aviso}<a class=\"botao\" href=\"{}\">{}</a><p class=\"dica\">{} {} · {}</p><ol><li>{}</li><li>{}</li><li>{}</li></ol><p class=\"dica\">{}</p>{notas_html}<details><summary>{} (SHA-256)</summary><code>{}</code></details></main></body></html>",
        cabeca("../", INDEXAR_DOWNLOAD), t("inicio"), seletor_idioma(), t("titulo"), t("sub"), escapar(url_download), t("baixar"), t("versao"), escapar(versao), mb(tamanho), t("o1"), t("o2"), t("o3"), t("aviso_win"), t("conferir"), escapar(sha)
    )
}

/// Bloqueia no robots.txt só o que não é para indexar (o `<meta robots>` das páginas segue o mesmo critério).
pub fn robots_txt() -> String {
    match (INDEXAR_PRINCIPAL, INDEXAR_DOWNLOAD) {
        (true, true) => "User-agent: *\nAllow: /\n".to_string(),
        (false, _) => "User-agent: *\nDisallow: /\n".to_string(),
        (true, false) => "User-agent: *\nDisallow: /download\n".to_string(),
    }
}

/// Versão do programa em Rust que o manifesto no ar oferece (`""` se não há ou está ilegível).
pub fn versao_no_ar(manifesto: &Value) -> String {
    manifesto.pointer(&format!("/atualizacoes/{ARTEFATO}/versao")).and_then(Value::as_str).unwrap_or("").to_string()
}

/// O manifesto do site: guarda o que já estava no ar (ex.: o `exe` do Python, para quem ainda o usa),
/// troca a entrada do Rust e aplica o aviso e a versão mínima de `site/config.json`.
/// `info` = `{versao, artefato, sha256, tamanho, assinatura}` do .exe assinado.
pub fn manifesto_do_site(atual: &Value, info: &Value, url: &str, notas: &str, config: &Value) -> Value {
    let mensagem = config.get("mensagem").and_then(Value::as_str).unwrap_or("");
    let minima = config.get("minima").and_then(Value::as_str).filter(|m| !m.is_empty()).unwrap_or("0");
    let mut item: Map<String, Value> = info.as_object().cloned().unwrap_or_default();
    item.insert("url".into(), json!(url));
    item.insert("canal".into(), json!("estavel"));
    item.insert("notas".into(), json!(notas));
    item.insert("minima".into(), json!(minima));
    let mut atualizacoes: Map<String, Value> = atual.get("atualizacoes").and_then(Value::as_object).cloned().unwrap_or_default();
    atualizacoes.insert(ARTEFATO.into(), Value::Object(item));
    json!({"mensagem": mensagem, "atualizacoes": Value::Object(atualizacoes)})
}

/// `false` se o site já oferece uma versão do Rust mais nova (o site nunca regride sozinho).
pub fn deve_publicar(atual: &Value, versao: &str) -> bool {
    let no_ar = versao_no_ar(atual);
    no_ar.is_empty() || !mais_nova(&no_ar, versao)
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn manifesto_mantem_o_exe_do_python_e_troca_o_do_rust() {
        let atual = json!({"mensagem": "velha", "atualizacoes": {"exe": {"versao": "0.15.2"}, "rust-exe": {"versao": "0.39.0"}}});
        let info = json!({"versao": "0.40.1", "artefato": "rust-exe", "sha256": "aa", "tamanho": 5, "assinatura": "bb"});
        let m = manifesto_do_site(&atual, &info, "https://x/y.exe", "notas", &json!({"mensagem": "oi", "minima": "0.30.0"}));
        assert_eq!(m["mensagem"], "oi");
        assert_eq!(m["atualizacoes"]["exe"]["versao"], "0.15.2");
        assert_eq!(m["atualizacoes"]["rust-exe"]["versao"], "0.40.1");
        assert_eq!(m["atualizacoes"]["rust-exe"]["minima"], "0.30.0");
        assert_eq!(m["atualizacoes"]["rust-exe"]["url"], "https://x/y.exe");
        let sem = manifesto_do_site(&json!({}), &info, "u", "", &json!({}));
        assert_eq!(sem["atualizacoes"]["rust-exe"]["minima"], "0");
    }

    #[test]
    fn site_nunca_regride() {
        let no_ar = json!({"atualizacoes": {"rust-exe": {"versao": "0.41.0"}}});
        assert!(!deve_publicar(&no_ar, "0.40.1"));
        assert!(deve_publicar(&no_ar, "0.41.0") && deve_publicar(&no_ar, "0.42.0"));
        assert!(deve_publicar(&json!({"atualizacoes": {"exe": {"versao": "0.15.2"}}}), "0.1.0"));
    }

    #[test]
    fn paginas_escapam_o_texto_e_apontam_para_a_release() {
        let p = pagina_download("0.40.1", 3 * 1_048_576, "abc", "linha <b>1</b>\nlinha 2", "https://g/h.zip", "aviso & cia");
        assert!(p.contains("linha &lt;b&gt;1&lt;/b&gt;<br>linha 2") && p.contains("aviso &amp; cia"));
        assert!(p.contains("href=\"https://g/h.zip\"") && p.contains("3 MB") && p.contains("noindex"));
        let h = pagina_principal("0.40.1", 1_048_576, true);
        assert!(h.contains("img/gravar.png") && h.contains("download/") && !pagina_principal("1", 1, false).contains("img/gravar.png"));
        assert_eq!(robots_txt(), "User-agent: *\nDisallow: /\n");
    }
}
