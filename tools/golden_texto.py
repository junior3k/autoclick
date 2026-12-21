"""Casos de texto (normalização, parecido, procura em linhas) calculados pelo Python, para o teste do Rust."""
import json
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
from autoclick.deteccao import _norm, _parecido, detectar_texto  # noqa: E402
import autoclick.deteccao as d  # noqa: E402
from autoclick.tipos import Hit  # noqa: E402

SAIDA = Path(__file__).resolve().parent.parent.parent / "rust" / "core" / "tests" / "golden" / "texto.json"

normas = ["Jogar", "  Ação!  ", "(Começar)", "NÃO", "Vitória.", "Über", "a-b", "|Sair|", "Çá", "...", "OK?", "Reiniciar Partida"]
pares = [("jogar", "jogsr"), ("comecar", "comecer"), ("sair", "saic"), ("sair", "sair"), ("ok", "oc"), ("reiniciar", "reinicar"),
         ("jogar", "jogando"), ("vitoria", "vitorla"), ("proximo", "proxima"), ("continuar", "contnuar"), ("abc", "abd"), ("jogar", "gogar"),
         ("iniciar", "iniclar"), ("menu", "menu"), ("", "jogar")]
linhas = [
    [("Jogar", 10, 10, 40, 12), ("Novo", 60, 10, 30, 12), ("jogo", 95, 11, 30, 12)],
    [("Comecar", 10, 50, 60, 14), ("Sair", 80, 50, 25, 14), ("Reiniciar", 10, 90, 55, 14), ("Partida", 70, 91, 50, 14)],
    [("Jogsr", 200, 10, 40, 12)],
]
alvos = ["jogar", "novo jogo", "sair", "reiniciar partida", "começar", "menu", "partida"]

# a rotina do Python faz o OCR; aqui simulamos trocando a leitura por `linhas`
def falso_ocr(gray, lang, escala=2.0, conf_min=30.0):
    return [[(_norm(t), x, y, w, h) for t, x, y, w, h in lin if _norm(t)] for lin in linhas]

d._ocr_linhas = falso_ocr
import numpy as np  # noqa: E402
hits = d.detectar_texto(np.zeros((10, 10, 3), np.uint8), alvos, "por")
# o Python roda duas passadas (normal e invertida); o resultado já vem sem repetição

out = {
    "normas": [[s, _norm(s)] for s in normas],
    "pares": [[a, b, bool(_parecido(a, b))] for a, b in pares],
    "linhas": [[list(p) for p in lin] for lin in linhas],
    "alvos": alvos,
    "hits": [[h.x, h.y, h.w, h.h, h.rotulo] for h in hits],
}
SAIDA.write_text(json.dumps(out, ensure_ascii=False, indent=1))
print(json.dumps(out["hits"], ensure_ascii=False), out["normas"][:3])
