# pyright: basic
"""Monta tudo de uma versão para publicar no GitHub: pacotes, manifesto assinado e o site de download.

Usado pelo workflow .github/workflows/publicar.yml (e dá para rodar à mão para testar):

  python tools/montar_release.py --tag v0.13.0 --repo USUARIO/REPO --dominio ac.cabro.me \\
         --dist dist/Autoclick --saida _release

A chave privada vem da variável de ambiente AC_CHAVE_PRIVADA (64 caracteres hexadecimais).
Saída em --saida:  arquivos/ (vão para a Release)   site/ (vai para o GitHub Pages)   notas.md
"""
from __future__ import annotations

import argparse
import hashlib
import html
import json
import os
import re
import shutil
import sys
import zipfile
from pathlib import Path
from typing import Any, Optional

RAIZ = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(RAIZ))

from autoclick import ed25519  # noqa: E402
from autoclick.atualizacao import mais_nova, mensagem_do_pacote  # noqa: E402

LEIA_ME = """AUTOCLICK INTELIGENTE - como usar

1. Extraia ESTE .zip inteiro numa pasta (ex.: C:\\Autoclick). Nao rode de dentro do zip.
2. De dois cliques em Autoclick.exe.
   (Se o Windows avisar "protegeu seu computador": clique em "Mais informacoes" e depois
   "Executar assim mesmo".)
3. Para atualizar no futuro: Configuracoes > Atualizacoes > Verificar atualizacao.
   Seus botoes, perfis e gravacoes nunca sao apagados nas atualizacoes.
"""
VERSAO_OK = re.compile(r"^\d+\.\d+\.\d+$")


class ErroRelease(Exception):
    pass


def versao_do_codigo(raiz: Path = RAIZ) -> str:
    m = re.search(r'__version__\s*=\s*"([^"]+)"', (raiz / "autoclick" / "__init__.py").read_text(encoding="utf-8"))
    if not m:
        raise ErroRelease("não achei __version__ em autoclick/__init__.py")
    return m.group(1)


def versao_da_tag(tag: str) -> str:
    v = tag[1:] if tag[:1] in ("v", "V") else tag
    if not VERSAO_OK.match(v):
        raise ErroRelease(f"a tag '{tag}' não é do tipo v0.13.0")
    return v


def conferir_tag(tag: str, raiz: Path = RAIZ) -> str:
    """A tag precisa ser igual à versão do código (v0.13.0 <-> 0.13.0). Devolve a versão."""
    v, codigo = versao_da_tag(tag), versao_do_codigo(raiz)
    if v != codigo:
        raise ErroRelease(f"a tag {tag} não bate com a versão do código ({codigo}). "
                          "Ajuste autoclick/__init__.py e pyproject.toml, ou crie a tag certa.")
    return v


def notas_do_changelog(versao: str, raiz: Path = RAIZ) -> str:
    p = raiz / "CHANGELOG.md"
    if not p.is_file():
        return ""
    m = re.search(rf"(?ms)^##\s*\[?v?{re.escape(versao)}\]?[^\n]*\n(.*?)(?=^##\s|\Z)", p.read_text(encoding="utf-8"))
    return m.group(1).strip() if m else ""


def zip_atualizacao(origem: Path, destino: Path) -> Path:
    """Conteúdo de dist/Autoclick na raiz do zip (é o que o programa aplica ao se atualizar)."""
    if not (origem / "Autoclick.exe").is_file():
        raise ErroRelease(f"{origem}/Autoclick.exe não existe: construa o .exe antes")
    with zipfile.ZipFile(destino, "w", zipfile.ZIP_DEFLATED) as z:
        for f in sorted(origem.rglob("*")):
            if f.is_file():
                z.write(f, f.relative_to(origem).as_posix())
    return destino


def zip_download(origem: Path, destino: Path) -> Path:
    """Pasta Autoclick/ completa + LEIA-ME (é o que o amigo baixa na página)."""
    with zipfile.ZipFile(destino, "w", zipfile.ZIP_DEFLATED) as z:
        for f in sorted(origem.rglob("*")):
            if f.is_file():
                z.write(f, "Autoclick/" + f.relative_to(origem).as_posix())
        z.writestr("Autoclick/LEIA-ME.txt", LEIA_ME)
    return destino


def sha256_de(p: Path) -> str:
    h = hashlib.sha256()
    with open(p, "rb") as f:
        for bloco in iter(lambda: f.read(1 << 20), b""):
            h.update(bloco)
    return h.hexdigest()


def assinar_pacote(semente_hex: str, versao: str, artefato: str, zip_path: Path) -> dict[str, Any]:
    try:
        semente = bytes.fromhex(semente_hex.strip())
    except ValueError:
        semente = b""
    if len(semente) != 32:
        raise ErroRelease("a chave privada (AC_CHAVE_PRIVADA) não tem 64 caracteres hexadecimais")
    sha, tam = sha256_de(zip_path), zip_path.stat().st_size
    assin = ed25519.assinar(semente, mensagem_do_pacote(versao, artefato, sha, tam)).hex()
    return {"versao": versao, "artefato": artefato, "sha256": sha, "tamanho": tam, "assinatura": assin}


def url_da_release(repo: str, tag: str, nome: str) -> str:
    return f"https://github.com/{repo}/releases/download/{tag}/{nome}"


def montar_manifesto(info: dict[str, Any], url: str, notas: str, config: dict[str, Any]) -> dict[str, Any]:
    return {"mensagem": str(config.get("mensagem", "")),
            "atualizacoes": {info["artefato"]: {**info, "url": url, "canal": "estavel", "notas": notas,
                                                "minima": str(config.get("minima", "0") or "0")}}}


# Aparecer no Google? Hoje NÃO. Quando quiser, troque para True e publique uma nova tag:
# a tag <meta robots> some da página e o robots.txt deixa de bloquear o endereço.
INDEXAR = {"principal": False, "download": False}

# Textos nos dois idiomas: (pt-BR, en-US). O idioma é escolhido no navegador (veja _SCRIPT_IDIOMA).
_TXT = {
    "titulo": ("Autoclick Inteligente", "Autoclick Inteligente"),
    "sub": ("Automação de cliques que reconhece botões na tela", "Click automation that recognizes buttons on screen"),
    "lema": ("Grave uma vez.<br>Deixe o computador repetir.", "Record once.<br>Let your computer repeat it."),
    "intro": ("O Autoclick Inteligente grava o que você faz na tela e reproduz sozinho, reconhecendo os botões pelo "
              "desenho, mesmo quando a janela muda de lugar.",
              "Autoclick Inteligente records what you do on screen and plays it back by itself, recognizing "
              "buttons by how they look, even when the window moves."),
    "baixar": ("⬇ Baixar para Windows", "⬇ Download for Windows"),
    "baixar_curto": ("Baixar", "Download"),
    "inicio": ("← Início", "← Home"),
    "f1t": ("Gravar e reproduzir", "Record and replay"),
    "f1": ("Cliques, arrastos e teclas com o tempo certo. Repita uma vez, várias vezes ou em loop.",
           "Clicks, drags and keys with the right timing. Replay once, many times or in a loop."),
    "f2t": ("Rotinas", "Routines"),
    "f2": ("Junte várias gravações em ordem, com esperas e repetições a cada tantos minutos.",
           "Chain several recordings in order, with waits and repeats every few minutes."),
    "f3t": ("Automático", "Automatic"),
    "f3": ("Fica de olho na tela e clica sozinho nos botões que reconhece, na hora em que aparecem.",
           "Watches the screen and clicks the buttons it recognizes the moment they show up."),
    "comecar": ("Como começar", "Getting started"),
    "p1t": ("Baixe e extraia", "Download and extract"),
    "p1": ("O arquivo .zip inteiro, numa pasta.", "The whole .zip, into a folder."),
    "p2t": ("Abra o Autoclick.exe", "Open Autoclick.exe"),
    "p2": ("Escolha a janela do seu jogo.", "Pick your game window."),
    "p3t": ("Grave e reproduza", "Record and play"),
    "p3": ("Aperte Gravar, faça uma vez e aperte F9.", "Press Record, do it once, press F9."),
    "cta": ("Pronto para testar?", "Ready to try it?"),
    "cta_p": ("Baixe em segundos. Suas gravações e botões ficam no seu computador.",
              "Download in seconds. Your recordings and buttons stay on your computer."),
    "rodape": ("Atualizações assinadas digitalmente.", "Digitally signed updates."),
    "o1": ("Extraia o <b>.zip</b> inteiro numa pasta (não rode de dentro do zip).",
           "Extract the whole <b>.zip</b> into a folder (don’t run it from inside the zip)."),
    "o2": ("Dê dois cliques em <b>Autoclick.exe</b>.", "Double-click <b>Autoclick.exe</b>."),
    "o3": ("Para atualizar depois: Configurações → Manutenção → Verificar.",
           "To update later: Settings → Maintenance → Check."),
    "aviso_win": ("Se o Windows avisar “protegeu seu computador”: clique em <b>Mais informações</b> e depois em "
                  "<b>Executar assim mesmo</b>.",
                  "If Windows says it “protected your PC”: click <b>More info</b>, then <b>Run anyway</b>."),
    "novidades": ("Novidades", "What’s new"),
    "conferir": ("Conferir o arquivo", "Check the file"),
    "versao": ("Versão", "Version"),
}


def _t(chave: str) -> str:
    """O texto nos dois idiomas; o CSS mostra só o do idioma escolhido (sem JavaScript, fica em português)."""
    pt, en = _TXT[chave]
    return f'<span class="pt">{pt}</span><span class="en">{en}</span>'


# Escolhe o idioma ANTES de desenhar a página (sem piscar): ?lang=en, a última escolha, ou o idioma do navegador.
_SCRIPT_IDIOMA = (
    "(function(){var d=document.documentElement,l=null;"
    "try{l=new URLSearchParams(location.search).get('lang')||localStorage.getItem('ac_lang')}catch(e){}"
    "if(l!=='pt'&&l!=='en'){l=((navigator.language||'en').toLowerCase().indexOf('pt')===0)?'pt':'en'}"
    "d.setAttribute('data-l',l);d.lang=l==='pt'?'pt-BR':'en-US';"
    "window.addEventListener('DOMContentLoaded',function(){"
    "var b=document.querySelectorAll('[data-set]');for(var i=0;i<b.length;i++){b[i].addEventListener('click',function(){"
    "var n=this.getAttribute('data-set');d.setAttribute('data-l',n);d.lang=n==='pt'?'pt-BR':'en-US';"
    "try{localStorage.setItem('ac_lang',n)}catch(e){}})}})})();")


def _cabeca(prefixo: str, indexar: bool) -> str:
    robots = "" if indexar else '<meta name="robots" content="noindex">'
    return ('<meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">' + robots +
            '<title>Autoclick Inteligente</title>'
            f'<link rel="icon" href="{prefixo}icone.png"><link rel="stylesheet" href="{prefixo}pagina.css">'
            f'<script>{_SCRIPT_IDIOMA}</script>')


def _seletor_idioma() -> str:
    return ('<span class="idioma"><button type="button" data-set="pt">PT</button>'
            '<button type="button" data-set="en">EN</button></span>')


def pagina_principal(versao: str, tamanho: int, tem_captura: bool = True) -> str:
    """A página de apresentação (ac.cabro.me/): o que é, três recursos, como começar e o link para /download."""
    cartoes = "".join(f'<div class="cartao"><i>{ic}</i><h3>{_t(f"f{n}t")}</h3><p>{_t(f"f{n}")}</p></div>'
                      for n, ic in ((1, "●"), (2, "⛓"), (3, "⚡")))
    passos = "".join(f'<div><span class="num">{n}</span><p><b>{_t(f"p{n}t")}</b><span>{_t(f"p{n}")}</span></p></div>'
                     for n in (1, 2, 3))
    captura = ('<div class="captura"><img src="img/gravar.png" alt=""></div>' if tem_captura else "")
    info = f"{_t('versao')} {html.escape(versao)} · {tamanho / 1048576:.0f} MB"
    return ('<!doctype html><html lang="pt-BR"><head>' + _cabeca("", INDEXAR["principal"]) + '</head><body class="home">'
            '<header class="topo"><img src="icone.png" alt=""><b>Autoclick</b><nav>'
            f'<a href="download/">{_t("baixar_curto")}</a>{_seletor_idioma()}</nav></header>'
            f'<section class="heroi"><h1>{_t("lema")}</h1><p>{_t("intro")}</p>'
            f'<a class="botao" href="download/">{_t("baixar")}</a><p class="dica2">{info}</p></section>'
            + captura + f'<section class="cartoes">{cartoes}</section>'
            f'<section class="passos"><h2>{_t("comecar")}</h2><div class="passos-grade">{passos}</div></section>'
            f'<section class="chamada"><h2>{_t("cta")}</h2><p>{_t("cta_p")}</p>'
            f'<a class="botao" href="download/">{_t("baixar")}</a></section>'
            f'<footer class="rodape">{_t("rodape")}</footer></body></html>')


def pagina_download(versao: str, tamanho: int, sha: str, notas: str, url_download: str, mensagem: str = "") -> str:
    """A página de download (ac.cabro.me/download): botão, versão, passos, aviso do Windows, novidades e SHA-256."""
    e = html.escape
    aviso = f'<p class="aviso">{e(mensagem)}</p>' if mensagem else ""
    notas_html = (f'<details><summary>{_t("novidades")}</summary><p>{e(notas).replace(chr(10), "<br>")}</p></details>'
                  if notas else "")
    return ('<!doctype html><html lang="pt-BR"><head>' + _cabeca("../", INDEXAR["download"]) + '</head><body><main>'
            f'<p class="volta"><a href="../">{_t("inicio")}</a>{_seletor_idioma()}</p>'
            f'<img src="../icone.png" alt=""><h1>{_t("titulo")}</h1><p class="sub">{_t("sub")}</p>' + aviso +
            f'<a class="botao" href="{e(url_download)}">{_t("baixar")}</a>'
            f'<p class="dica">{_t("versao")} {e(versao)} · {tamanho / 1048576:.0f} MB</p>'
            f'<ol><li>{_t("o1")}</li><li>{_t("o2")}</li><li>{_t("o3")}</li></ol>'
            f'<p class="dica">{_t("aviso_win")}</p>' + notas_html +
            f'<details><summary>{_t("conferir")} (SHA-256)</summary><code>{e(sha)}</code></details>'
            '</main></body></html>')


def robots_txt() -> str:
    """Bloqueia no robots.txt só o que não é para indexar (o <meta robots> das páginas segue o mesmo INDEXAR)."""
    bloqueados = [c for c, ok in (("/", INDEXAR["principal"]), ("/download", INDEXAR["download"])) if not ok]
    if not bloqueados:
        return "User-agent: *\nAllow: /\n"
    if "/" in bloqueados:
        return "User-agent: *\nDisallow: /\n"
    return "User-agent: *\n" + "".join(f"Disallow: {c}\n" for c in bloqueados)


def capturas_da_versao(pasta: Path, versao: str) -> tuple[list[Path], str]:
    """PNGs de site/capturas e a versão em que foram tiradas ('' se não houver o registro)."""
    pngs = sorted(pasta.glob("*.png")) if pasta.is_dir() else []
    try:
        feita = str(json.loads((pasta / "capturas.json").read_text(encoding="utf-8")).get("versao", ""))
    except (OSError, ValueError, AttributeError):
        feita = ""
    return pngs, feita


def versao_do_manifesto(caminho: Optional[Path]) -> str:
    """Versão do manifesto que já está no ar ('' se não há ou está ilegível)."""
    if caminho is None or not caminho.is_file():
        return ""
    try:
        d = json.loads(caminho.read_text(encoding="utf-8"))
        return str(d["atualizacoes"]["exe"]["versao"])
    except (OSError, ValueError, KeyError, TypeError):
        return ""


def montar(tag: str, repo: str, saida: Path, semente_hex: str, dist: Optional[Path] = None,
           dominio: str = "", raiz: Path = RAIZ, atual: Optional[Path] = None) -> dict[str, Any]:
    """Gera arquivos/, site/ e notas.md. `dist` None = reaproveita os zips já existentes em arquivos/.
    Devolve {"versao", "deploy"}; deploy=False se o site já está numa versão mais nova (não regride)."""
    versao = conferir_tag(tag, raiz)
    arq = saida / "arquivos"
    site = saida / "site"
    arq.mkdir(parents=True, exist_ok=True)
    nome_up, nome_dl = f"autoclick_{versao}_exe.zip", "Autoclick.zip"
    if dist is not None:
        zip_atualizacao(dist, arq / nome_up)
        zip_download(dist, arq / nome_dl)
    for n in (nome_up, nome_dl):
        if not (arq / n).is_file():
            raise ErroRelease(f"falta {arq / n}")
    notas = notas_do_changelog(versao, raiz)
    (saida / "notas.md").write_text(notas or f"Autoclick Inteligente {versao}", encoding="utf-8")
    config: dict[str, Any] = {}
    cfg = raiz / "site" / "config.json"
    if cfg.is_file():
        config = json.loads(cfg.read_text(encoding="utf-8"))
    info = assinar_pacote(semente_hex, versao, "exe", arq / nome_up)
    manifesto = montar_manifesto(info, url_da_release(repo, tag, nome_up), notas, config)
    no_ar = versao_do_manifesto(atual)
    deploy = not (no_ar and mais_nova(no_ar, versao))
    if site.exists():
        shutil.rmtree(site)
    site.mkdir(parents=True)
    for nome in ("pagina.css", "icone.png"):
        shutil.copy2(raiz / "site" / nome, site / nome)
    pngs, feita = capturas_da_versao(raiz / "site" / "capturas", versao)
    if pngs:
        (site / "img").mkdir()
        for png in pngs:
            shutil.copy2(png, site / "img" / png.name)
    if feita != versao:
        print(f"AVISO: as capturas de tela do site são da versão {feita or '?'}, não da {versao}. "
              "Rode: python tools/capturar_interface.py", file=sys.stderr)
    (site / "manifesto.json").write_text(json.dumps(manifesto, ensure_ascii=False, indent=2), encoding="utf-8")
    tam = (arq / nome_dl).stat().st_size
    (site / "index.html").write_text(pagina_principal(versao, tam, (site / "img" / "gravar.png").is_file()),
                                     encoding="utf-8")
    (site / "download").mkdir()
    (site / "download" / "index.html").write_text(pagina_download(
        versao, tam, sha256_de(arq / nome_dl), notas, url_da_release(repo, tag, nome_dl),
        str(config.get("mensagem", ""))), encoding="utf-8")
    (site / "robots.txt").write_text(robots_txt(), encoding="utf-8")
    (site / ".nojekyll").write_text("", encoding="utf-8")
    if dominio:
        (site / "CNAME").write_text(dominio.strip() + "\n", encoding="utf-8")
    return {"versao": versao, "deploy": deploy, "no_ar": no_ar, "capturas": feita}


def main(argv: Optional[list[str]] = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--tag", required=True)
    ap.add_argument("--repo", help="USUARIO/REPO (para o link da Release)")
    ap.add_argument("--dist", help="pasta dist/Autoclick já construída (omita para reaproveitar arquivos/)")
    ap.add_argument("--saida", default="_release")
    ap.add_argument("--dominio", default="")
    ap.add_argument("--atual", help="manifesto.json que está no ar hoje (impede publicar versão mais velha)")
    ap.add_argument("--so-conferir-tag", action="store_true", help="só confere se a tag bate com a versão do código")
    a = ap.parse_args(argv)
    try:
        if a.so_conferir_tag:
            print(conferir_tag(a.tag))
            return 0
        if not a.repo:
            raise ErroRelease("informe --repo USUARIO/REPO")
        chave = os.environ.get("AC_CHAVE_PRIVADA", "")
        r = montar(a.tag, a.repo, Path(a.saida), chave, Path(a.dist) if a.dist else None, a.dominio,
                   atual=Path(a.atual) if a.atual else None)
    except ErroRelease as e:
        print(f"ERRO: {e}", file=sys.stderr)
        return 1
    print(f"versão {r['versao']} montada em {a.saida}; publicar o site: {'sim' if r['deploy'] else 'NÃO'}"
          + ("" if r["deploy"] else f" (o site já está na {r['no_ar']}, mais nova)"))
    saida_gh = os.environ.get("GITHUB_OUTPUT")
    if saida_gh:
        with open(saida_gh, "a", encoding="utf-8") as f:
            f.write(f"deploy={'true' if r['deploy'] else 'false'}\nversao={r['versao']}\n")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
