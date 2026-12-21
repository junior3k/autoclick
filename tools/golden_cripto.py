"""Referência (golden) de SHA-256/512 e Ed25519: o Rust precisa dar os mesmos resultados do Python.

Uso: python tools/golden_cripto.py   (escreve rust/core/tests/golden/cripto.json)
"""
from __future__ import annotations

import hashlib
import json
import random
import sys
from pathlib import Path

RAIZ = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(RAIZ))
from autoclick import ed25519  # noqa: E402

rnd = random.Random(2026)
hashes = []
for n in (0, 1, 3, 55, 56, 57, 63, 64, 65, 111, 112, 113, 127, 128, 129, 1000, 5000):
    d = bytes(rnd.randrange(256) for _ in range(n))
    hashes.append({"dado": d.hex(), "sha256": hashlib.sha256(d).hexdigest(), "sha512": hashlib.sha512(d).hexdigest()})

assin = []
for i in range(6):
    semente = bytes(rnd.randrange(256) for _ in range(32))
    pub = ed25519.chave_publica(semente)
    msg = f"autoclick-v1|0.{i}.0|rust-exe|{'ab' * 32}|{1000 + i}".encode()
    sig = ed25519.assinar(semente, msg)
    assin.append({"pub": pub.hex(), "msg": msg.hex(), "sig": sig.hex(), "ok": True})
    # adulterações: mensagem, assinatura (R e S), chave errada
    assin.append({"pub": pub.hex(), "msg": (msg + b"x").hex(), "sig": sig.hex(), "ok": False})
    ruim = bytearray(sig); ruim[3] ^= 1
    assin.append({"pub": pub.hex(), "msg": msg.hex(), "sig": bytes(ruim).hex(), "ok": False})
    ruim = bytearray(sig); ruim[40] ^= 1
    assin.append({"pub": pub.hex(), "msg": msg.hex(), "sig": bytes(ruim).hex(), "ok": False})
    outra = ed25519.chave_publica(bytes(rnd.randrange(256) for _ in range(32)))
    assin.append({"pub": outra.hex(), "msg": msg.hex(), "sig": sig.hex(), "ok": False})
    # s >= Q (maleabilidade): S + Q deve ser recusado
    s = int.from_bytes(sig[32:], "little") + ed25519._Q
    if s < 2**256:
        assin.append({"pub": pub.hex(), "msg": msg.hex(), "sig": (sig[:32] + s.to_bytes(32, "little")).hex(), "ok": False})
# o Python confirma o "ok" de cada caso
for c in assin:
    assert ed25519.verificar(bytes.fromhex(c["pub"]), bytes.fromhex(c["msg"]), bytes.fromhex(c["sig"])) == c["ok"]
# manifesto completo e assinado, como o site serve (o teste do Rust faz variações em cima dele)
from autoclick.atualizacao import mensagem_do_pacote  # noqa: E402

semente = bytes(rnd.randrange(256) for _ in range(32))
pub = ed25519.chave_publica(semente)
sha, tam, versao = hashlib.sha256(b"exe novo").hexdigest(), 5_123_456, "0.22.0"
sig = ed25519.assinar(semente, mensagem_do_pacote(versao, "rust-exe", sha, tam)).hex()
manifesto = {"mensagem": "Olá do servidor", "atualizacoes": {"rust-exe": {
    "versao": versao, "artefato": "rust-exe", "sha256": sha, "tamanho": tam, "assinatura": sig,
    "url": "https://github.com/junior3k/autoclick/releases/download/v0.22.0/autoclick-0.22.0.exe",
    "canal": "estavel", "notas": "- Atualizador\n- Bandeja", "minima": "0.21.0"}}}
manifesto_info = {"pub": pub.hex(), "texto": json.dumps(manifesto, ensure_ascii=False), "servidor": "https://ac.cabro.me", "sha_do_exe": sha}
saida = RAIZ.parent / "rust" / "core" / "tests" / "golden" / "cripto.json"
saida.write_text(json.dumps({"hashes": hashes, "assinaturas": assin, "manifesto": manifesto_info}), encoding="utf-8")
print(f"{len(hashes)} hashes, {len(assin)} assinaturas -> {saida}")
