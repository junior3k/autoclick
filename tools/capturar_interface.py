# pyright: basic
"""Tira a foto da interface DESTA versão para a página principal do site (site/capturas/gravar.png).

  python tools/capturar_interface.py            # precisa de uma tela (no Linux: xvfb-run -a python ...) e do Pillow

O workflow de publicação roda isto antes de montar o site, então a imagem é sempre a da versão publicada.
Grava também site/capturas/capturas.json com a versão; o montar_release avisa se a imagem for de outra versão."""
from __future__ import annotations

import json
import os
import shutil
import sys
import tempfile
import time
from pathlib import Path

RAIZ = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(RAIZ))
LARGURA, ALTURA = 1220, 820


def capturar(saida: Path) -> list[Path]:
    if sys.platform == "win32":  # sem isto o Windows "encolhe" as coordenadas e a foto sai cortada
        try:
            import ctypes
            ctypes.windll.shcore.SetProcessDpiAwareness(2)  # type: ignore[attr-defined]
        except Exception:
            pass
    from PIL import ImageGrab

    from autoclick import __version__
    from autoclick.interface.app import App
    from autoclick.interface.dados import Geral

    tmp = Path(tempfile.mkdtemp())
    try:  # projeto de exemplo isolado: nada do seu botoes.json/gravacao.json aparece na foto
        shutil.copytree(RAIZ / "tests" / "gui" / "proj", tmp / "p")
        os.chdir(tmp / "p")
        for arq in Path(".").glob("*.json"):  # a foto não cita marcas: troca o nome do jogo de exemplo
            arq.write_text(arq.read_text(encoding="utf-8").replace("Roblox", "Meu jogo"), encoding="utf-8")
        os.environ["AUTOCLICK_SEM_OCR"] = "1"
        app = App(Geral(), os.getcwd())
        r = app.raiz
        r.geometry(f"{LARGURA}x{ALTURA}+0+0")
        r.attributes("-topmost", True)
        feitos: list[Path] = []
        saida.mkdir(parents=True, exist_ok=True)

        def esperar(s: float) -> None:
            t0 = time.time()
            while time.time() - t0 < s:
                r.update()
                time.sleep(0.02)
        esperar(1.0)
        app.ir("gravar")
        app.mb_jogo.configure(text="Jogo: Meu jogo ▾")
        esperar(1.0)
        x, y = r.winfo_rootx(), r.winfo_rooty()
        img = ImageGrab.grab(bbox=(x, y, x + r.winfo_width(), y + r.winfo_height()))
        destino = saida / "gravar.png"
        img.save(destino, optimize=True)
        feitos.append(destino)
        (saida / "capturas.json").write_text(json.dumps({"versao": __version__}), encoding="utf-8")
        r.destroy()
        return feitos
    finally:
        os.chdir(RAIZ)
        shutil.rmtree(tmp, ignore_errors=True)


if __name__ == "__main__":
    arquivos = capturar(RAIZ.parent / "site" / "capturas")
    print("capturas:", ", ".join(str(a) for a in arquivos))
