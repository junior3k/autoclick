"""Referência do agregado do histórico: o Rust precisa dar os mesmos totais e a mesma série por dia.

Uso: python tools/golden_historico.py   (escreve rust/core/tests/golden/historico.json)
"""
from __future__ import annotations

import json
import sys
from pathlib import Path

RAIZ = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(RAIZ))
from autoclick.interface.dados import agregar_historico  # noqa: E402

sessoes = [
    {"fim": "2026-11-30T01:42:10", "duracao_seg": 252.4, "total_acoes": 95, "partidas": 3, "falhas": {"janela": 1, "botao": 2}},
    {"fim": "2026-11-29T22:10:00", "duracao_seg": 3900, "total_acoes": 430, "partidas": 0, "falhas": {}},
    {"fim": "2026-11-29T19:03:00", "duracao_seg": 760.0, "total_acoes": "180", "partidas": 0},
    {"inicio": "2026-11-28T21:20:00", "duracao_seg": 38, "total_acoes": 47, "partidas": 0, "falhas": {}},
    {"fim": "2026-11-20T10:00:00", "duracao_seg": 10, "total_acoes": 5, "partidas": 1, "falhas": {}},  # fora da janela
    {"fim": "2026-12-01T00:00:00", "duracao_seg": 1, "total_acoes": 2},  # depois de "hoje"
    {"total_acoes": None, "duracao_seg": None},
]
saida = {"sessoes": sessoes, "hoje": "2026-11-30", "dias": 7, "esperado": agregar_historico(sessoes, 7, "2026-11-30")}
(RAIZ.parent / "rust" / "core" / "tests" / "golden" / "historico.json").write_text(json.dumps(saida, ensure_ascii=False), encoding="utf-8")
print(saida["esperado"])
