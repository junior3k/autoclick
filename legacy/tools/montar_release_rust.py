"""Monta os arquivos da Release de uma versão do Autoclick em Rust: zip com o .exe, assinatura e notas.

    python tools/montar_release_rust.py --tag v0.16.0 --exe rust/target/release/autoclick-app.exe --saida _release_rust

A assinatura (Ed25519, mesma chave AC_CHAVE_PRIVADA do Python) fica em `<zip>.assinatura.json`, no mesmo formato
dos pacotes do Python. Não mexe no site nem no manifesto de atualização.
"""
from __future__ import annotations

import argparse
import os
import re
import shutil
import sys
import zipfile
from pathlib import Path
from typing import Optional

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
sys.path.insert(0, str(Path(__file__).resolve().parent))

import json  # noqa: E402

from montar_release import ErroRelease, assinar_pacote, montar_manifesto, notas_do_changelog, sha256_de, url_da_release  # noqa: E402

RAIZ = Path(__file__).resolve().parents[1]


def versao_do_rust(raiz: Path = RAIZ) -> str:
    texto = (raiz / "rust" / "app" / "Cargo.toml").read_text(encoding="utf-8")
    m = re.search(r'(?m)^version\s*=\s*"([^"]+)"', texto)
    if not m:
        raise ErroRelease("não achei a versão em rust/app/Cargo.toml")
    return m.group(1)


def conferir_tag(tag: str, raiz: Path = RAIZ) -> str:
    versao = versao_do_rust(raiz)
    if tag != f"v{versao}":
        raise ErroRelease(f"a tag {tag} não é igual à versão do código (v{versao} em rust/app/Cargo.toml)")
    return versao


def montar(tag: str, exe: Path, saida: Path, semente_hex: str, raiz: Path = RAIZ, repo: str = "") -> dict[str, str]:
    versao = conferir_tag(tag, raiz)
    if not exe.is_file():
        raise ErroRelease(f"não achei o executável: {exe}")
    notas = notas_do_changelog(versao, raiz)
    if not notas:
        raise ErroRelease(f"falta a seção '## {versao}' no CHANGELOG.md (ela vira as notas da Release)")
    saida.mkdir(parents=True, exist_ok=True)
    nome_zip = f"Autoclick-{versao}-windows.zip"
    zip_path = saida / nome_zip
    with zipfile.ZipFile(zip_path, "w", zipfile.ZIP_DEFLATED) as z:
        z.write(exe, "Autoclick.exe")
    info = assinar_pacote(semente_hex, versao, "rust-zip", zip_path)
    (saida / f"{nome_zip}.assinatura.json").write_text(json.dumps(info, indent=2) + "\n", encoding="utf-8")
    # O atualizador do programa baixa o .exe puro (sem zip) e confere esta assinatura.
    nome_exe = f"Autoclick-{versao}-windows.exe"
    exe_saida = saida / nome_exe
    shutil.copyfile(exe, exe_saida)
    info_exe = assinar_pacote(semente_hex, versao, "rust-exe", exe_saida)
    (saida / f"{nome_exe}.assinatura.json").write_text(json.dumps(info_exe, indent=2) + "\n", encoding="utf-8")
    (saida / "SHA256SUMS.txt").write_text(f"{info['sha256']}  {nome_zip}\n{info_exe['sha256']}  {nome_exe}\n", encoding="utf-8")
    if repo:
        # Fallback do atualizador quando o site não responde: mesmo formato do manifesto do site, dentro da Release.
        man = montar_manifesto(info_exe, url_da_release(repo, tag, nome_exe), notas, {})
        (saida / "manifesto-rust.json").write_text(json.dumps(man, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
    (saida / "notas.md").write_text(notas + "\n", encoding="utf-8")
    return {"versao": versao, "zip": nome_zip, "exe": nome_exe}


def main(argv: Optional[list[str]] = None) -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--tag", required=True)
    ap.add_argument("--exe", type=Path)
    ap.add_argument("--saida", type=Path, default=Path("_release_rust"))
    ap.add_argument("--repo", default=os.environ.get("GITHUB_REPOSITORY", ""), help="USUARIO/REPO (padrão: GITHUB_REPOSITORY)")
    ap.add_argument("--so-conferir-tag", action="store_true")
    a = ap.parse_args(argv)
    try:
        if a.so_conferir_tag:
            print(conferir_tag(a.tag))
            return 0
        if a.exe is None:
            raise ErroRelease("informe --exe")
        r = montar(a.tag, a.exe, a.saida, os.environ.get("AC_CHAVE_PRIVADA", ""), repo=a.repo)
    except ErroRelease as e:
        print(f"ERRO: {e}", file=sys.stderr)
        return 1
    saida_gh = os.environ.get("GITHUB_OUTPUT")
    if saida_gh:
        with open(saida_gh, "a", encoding="utf-8") as f:
            f.write(f"versao={r['versao']}\n")
    print(f"ok: {r['zip']}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
