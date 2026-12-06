"""Referência do formulário de regras (Botões): o Rust precisa gerar a mesma regra, os mesmos campos e os mesmos erros.

Uso: python tools/golden_botoes.py   (escreve rust/core/tests/golden/botoes.json)
"""
from __future__ import annotations

import json
import sys
from pathlib import Path

RAIZ = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(RAIZ))
from autoclick.interface.regras_form import (campos_para_etapa, campos_para_regra, etapa_para_campos,  # noqa: E402
                                             regra_para_campos)

regras = [
    {},
    {"acao": "clicar", "auto_detect": True},
    {"acao": "clicar", "auto_detect": False, "intervalo": 2, "reiniciar_loop": True, "vezes": 3},
    {"acao": "arrastar", "vezes": 1, "destino": {"ancora": "mapa_ref", "offset": [320, -140]}},
    {"acao": "arrastar", "destino": [10, 20], "confirmar_cinza": False, "queda_saturacao": 0.4, "tentativas": 5, "espera_confirmacao": 1.5, "extra": "fica"},
    {"acao": "arrastar", "destino": {"janela": [0.5, 0.25]}},
    {"acao": "erro", "ao_ver": "reconectar", "reconectar_com": "ok"},
    {"acao": "marcador", "requer": ["a", "b"], "ignorar_se": "c", "etapa": "fase1", "escolha": "aleatorio", "grupo": "g", "offset": [3, -4]},
    {"acao": "inicio", "intervalo": 0.25, "_nota": 1},
]
casos_regra = [{"original": r, "campos": regra_para_campos(r)} for r in regras]
for c in casos_regra:
    r, erros = campos_para_regra(c["original"], c["campos"])
    c["regra"], c["erros"] = r, erros

# campos editados à mão (com erros e valores de borda)
base = regra_para_campos({})
editados = [
    {**base, "acao": "clicar", "auto_detect": "sim", "intervalo": "1,5", "off_x": "10", "off_y": "-2", "requer": "a; b, c"},
    {**base, "vezes": "abc"},
    {**base, "vezes": "-1"},
    {**base, "intervalo": "-3"},
    {**base, "acao": "arrastar", "dest_tipo": "nenhum"},
    {**base, "acao": "arrastar", "dest_tipo": "fixo", "dest_x": "100", "dest_y": "200", "confirmar_cinza": "1", "queda": "0.5", "tentativas": "3", "espera_conf": "0.7"},
    {**base, "acao": "arrastar", "dest_tipo": "fixo", "dest_x": "", "dest_y": "x", "queda": "2", "tentativas": "0"},
    {**base, "acao": "arrastar", "dest_tipo": "janela", "dest_fx": "1.5", "dest_fy": "0.5", "queda": "0.3"},
    {**base, "acao": "arrastar", "dest_tipo": "ancora", "dest_ancora": " ", "dest_dx": "1", "dest_dy": "z"},
    {**base, "acao": "arrastar", "dest_tipo": "ancora", "dest_ancora": " mapa ", "dest_dx": "5", "dest_dy": "6", "espera_conf": "2"},
    {**base, "acao": "clicar", "confirmar_cinza": "1", "escolha": "primeiro", "grupo": " g1 ", "etapa": " e "},
    {**base, "acao": "erro", "ao_ver": "parar"},
    {**base, "acao": "erro", "ao_ver": "reconectar", "reconectar_com": " x "},
]
casos_campos = []
for c in editados:
    r, erros = campos_para_regra({"extra": 1, "acao": "clicar", "vezes": 9}, c)
    casos_campos.append({"campos": c, "regra": r, "erros": erros})

etapas = [{"etapa": "fase1", "quando": ["a", "b"], "timeout": 30, "ao_estourar": "parar"}, {"etapa": "x", "quando": "a"}, {"etapa": "y", "quando": ["z"], "timeout": 0}]
casos_etapa = [{"etapa": e, "campos": etapa_para_campos(e)} for e in etapas]
edit_et = [{"etapa": "n", "quando": "a, b", "timeout": "12,5", "ao_estourar": "reiniciar"}, {"etapa": "", "quando": "", "timeout": "-1", "ao_estourar": "avisar"}, {"etapa": "k", "quando": "a", "timeout": "0", "ao_estourar": "avisar"}, {"etapa": "k", "quando": "a", "timeout": "abc"}]
casos_etapa_edit = []
for c in edit_et:
    e, erros = campos_para_etapa(c)
    casos_etapa_edit.append({"campos": c, "etapa": e, "erros": erros})

saida = {"regras": casos_regra, "campos": casos_campos, "etapas": casos_etapa, "etapas_edit": casos_etapa_edit}
(RAIZ.parent / "rust" / "core" / "tests" / "golden" / "botoes.json").write_text(json.dumps(saida, ensure_ascii=False, indent=1), encoding="utf-8")
print("ok", len(casos_regra) + len(casos_campos) + len(casos_etapa) + len(casos_etapa_edit), "casos")
