"""Referência (golden) dos sons: para cada tipo x evento guarda o tamanho e amostras espaçadas do WAV
gerado pelo Python. O Rust precisa gerar o mesmo (tolerância de 1 no valor de 16 bits).

Uso: python tools/golden_som.py   (escreve rust/core/tests/golden/som.json)
"""
from __future__ import annotations

import json
import struct
import sys
from pathlib import Path

RAIZ = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(RAIZ))
from autoclick import som as S  # noqa: E402

PASSO = 37
casos = []
for tipo in S.TIPOS:
    for evento in S.EVENTOS:
        for vol in (0.22, 0.6):
            wav = S.gerar_wav(vol, tipo, evento)
            n = (len(wav) - 44) // 2
            amostras = struct.unpack("<%dh" % n, wav[44:])
            casos.append({"tipo": tipo, "evento": evento, "volume": vol, "n": n,
                          "cabecalho": wav[:44].hex(), "amostras": list(amostras[::PASSO])})
saida = RAIZ.parent / "rust" / "core" / "tests" / "golden" / "som.json"
saida.write_text(json.dumps({"passo": PASSO, "casos": casos}), encoding="utf-8")
print(f"{len(casos)} casos -> {saida}")
