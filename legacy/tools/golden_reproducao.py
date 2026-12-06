"""Referência (golden) do reprodutor: roda o `reproduzir` do Python com um "mundo" falso
(relógio, mouse, teclado e janela simulados) e guarda tudo que ele fez, com a hora de cada ação.
O Rust (`rust/core/tests/reproducao.rs`) precisa fazer exatamente o mesmo.

Uso: python tools/golden_reproducao.py
"""
from __future__ import annotations

import contextlib
import io
import json
import sys
import tempfile
from pathlib import Path
from typing import Any

RAIZ = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(RAIZ))
import os  # noqa: E402

os.environ.setdefault("AUTOCLICK_CAPTURA_ERRO", "0")
from autoclick import reproducao as R  # noqa: E402
from autoclick import windows as W  # noqa: E402
from autoclick import captura as C  # noqa: E402
from autoclick import robustez as ROB  # noqa: E402

SAIDA = RAIZ.parent / "rust" / "core" / "tests" / "golden" / "reproducao.json"
T0 = 1000.0


class Relogio:
    t = T0

    @classmethod
    def time(cls) -> float:
        return cls.t

    @classmethod
    def sleep(cls, s: float) -> None:
        cls.t += max(0.0, s)

    @classmethod
    def strftime(cls, fmt: str) -> str:
        return "00:00:00"


class Nada:
    ultimo = ""

    def __getattr__(self, n: str):
        return lambda *a, **k: None


def ev_clique(t, x, y, botao=None, mouse="esquerdo", dur=0.1, **extra):
    d = {"t": t, "tipo": "clique", "mouse": mouse, "x": x, "y": y, "x2": x, "y2": y, "duracao": dur, "botao": botao}
    d.update(extra)
    return d


def ev_arrasto(t, x, y, x2, y2, dur=0.8, botao=None, **extra):
    d = {"t": t, "tipo": "arrasto", "mouse": "esquerdo", "x": x, "y": y, "x2": x2, "y2": y2, "duracao": dur, "botao": botao}
    d.update(extra)
    return d


def ev_tecla(t, vk, estado, nome="a"):
    return {"t": t, "tipo": "tecla", "tecla": nome, "vk": vk, "estado": estado}


def grav(eventos, cauda=0.0, titulo=None, **extra):
    d = {"versao": 2, "monitor": 1, "janela": {"titulo": titulo, "rect": None}, "duracao_total": 0, "cauda": cauda,
         "eventos": eventos}
    d.update(extra)
    return d


BASE = [ev_clique(1.0, 100, 200, "ok"), ev_tecla(1.5, 65, "baixo"), ev_tecla(1.7, 65, "cima"),
        ev_arrasto(2.5, 10, 20, 300, 400, 0.8, "carta"), ev_clique(3.0, 5, 6, mouse="direito", dur=0.5)]

CASOS = [
    {"nome": "simples", "grav": grav(BASE), "args": {"velocidade": 1.0, "atraso": 0, "loop": None}},
    {"nome": "velocidade_2x_sem_teclas", "grav": grav(BASE), "args": {"velocidade": 2.0, "atraso": 2, "teclas": False}},
    {"nome": "loop_3_com_cauda", "grav": grav(BASE, cauda=2.0), "args": {"velocidade": 1.0, "atraso": 0, "loop": 3, "pausa_loop": 1.5}},
    {"nome": "loop_infinito_aborta", "grav": grav(BASE, cauda=1.0), "args": {"atraso": 0, "loop": 0, "pausa_loop": 1.0}, "mundo": {"abortar_em": 14.2}},
    {"nome": "aborta_no_meio", "grav": grav(BASE), "args": {"atraso": 0}, "mundo": {"abortar_em": 2.0}},
    {"nome": "fracao_da_janela", "grav": grav([ev_clique(1.0, 100, 100, "x", fx=0.5, fy=0.25, fx2=0.5, fy2=0.25),
                                              ev_arrasto(2.0, 1, 1, 9, 9, 0.3, fx=0.1, fy=0.1, fx2=0.9, fy2=0.8)], titulo="Jogo"),
     "args": {"atraso": 0, "checar_janela": False}, "mundo": {"rect": [100, 50, 800, 600]}},
    {"nome": "janela_inativa_espera", "grav": grav(BASE[:2], titulo="Jogo"), "args": {"atraso": 0},
     "mundo": {"ativa_em": 4.0, "rect": [0, 0, 640, 480]}},
    {"nome": "janela_nunca_ativa", "grav": grav(BASE[:1], titulo="Jogo"), "args": {"atraso": 0, "espera_janela": 2.0},
     "mundo": {"ativa_em": 9999.0, "rect": [0, 0, 640, 480]}},
    {"nome": "janela_nao_achada_aborta", "grav": grav(BASE[:1], titulo="Jogo"), "args": {"atraso": 0},
     "mundo": {"ativa_em": 9999.0, "achar": False, "abortar_em": 1.0}},
    {"nome": "janela_pelo_parametro", "grav": grav(BASE[:1]), "args": {"atraso": 0, "janela": "Outro"}, "mundo": {"rect": [0, 0, 10, 10]}},
    {"nome": "sem_janela_aviso", "grav": grav(BASE[:1]), "args": {"atraso": 0}},
    {"nome": "marcador_ok", "grav": grav([ev_clique(1.0, 1, 1), {"t": 2.0, "tipo": "aguardar", "botao": "npc", "timeout": 20, "ate": "aparecer"},
                                          ev_clique(3.0, 2, 2)]),
     "args": {"atraso": 0}, "mundo": {"marcador": {"npc": [[True, 4.0]]}}},
    {"nome": "marcador_estoura_parar", "grav": grav([{"t": 1.0, "tipo": "aguardar", "botao": "npc", "timeout": 5, "ao_estourar": "parar"}, ev_clique(2.0, 2, 2)]),
     "args": {"atraso": 0}, "mundo": {"marcador": {"npc": [[False, 5.0]]}}},
    {"nome": "marcador_estoura_avisar", "grav": grav([{"t": 1.0, "tipo": "aguardar", "botao": "npc", "timeout": 5, "ate": "sumir"}, ev_clique(2.0, 2, 2)]),
     "args": {"atraso": 0}, "mundo": {"marcador": {"npc": [[False, 5.0]]}}},
    {"nome": "marcador_abortado", "grav": grav([{"t": 1.0, "tipo": "aguardar", "botao": "npc"}, ev_clique(2.0, 2, 2)]),
     "args": {"atraso": 0}, "mundo": {"marcador": {"npc": [[None, 1.0]]}}},
    {"nome": "ambiente_diferente", "grav": grav(BASE[:1], titulo="Jogo"), "args": {"atraso": 0, "checar_janela": False},
     "mundo": {"resolucao": ["tela 1280x720 (gravada: 1920x1080)"]}},
    {"nome": "vigia_espera_botao", "grav": grav(BASE[:3]), "args": {"atraso": 0}, "mundo": {"vigia": {"livre_em": [[1.0, 1.5]]}}},
    {"nome": "vigia_reinicio_loop", "grav": grav([ev_clique(1.0, 1, 1, "a"), ev_clique(3.0, 2, 2, "inicio"), ev_clique(5.0, 3, 3, "c")], cauda=1.0),
     "args": {"atraso": 0, "loop": 2, "pausa_loop": 0.5}, "mundo": {"vigia": {"reinicio": [[2.0, "inicio"]]}}},
    {"nome": "tecla_presa_ao_parar", "grav": grav([ev_tecla(1.0, 87, "baixo", "w"), ev_clique(2.0, 1, 1)]), "args": {"atraso": 0},
     "mundo": {"abortar_em": 1.5}},
    {"nome": "com_som", "grav": grav(BASE[:1], cauda=0.5), "args": {"atraso": 1, "loop": 2, "som": True}},
    {"nome": "sem_eventos", "grav": grav([]), "args": {"atraso": 0}, "erro": True},
    {"nome": "velocidade_minima", "grav": grav(BASE[:1]), "args": {"atraso": 0, "velocidade": 0.01}},
]


def rodar(caso: dict[str, Any]) -> dict[str, Any]:
    m = caso.get("mundo", {})
    traco: list[list[Any]] = []
    Relogio.t = T0
    agora = lambda: round(Relogio.t - T0, 3)  # noqa: E731

    def abortar() -> bool:
        a = m.get("abortar_em")
        return a is not None and Relogio.t - T0 >= a

    def janela_ativa(titulo: str) -> bool:
        return Relogio.t - T0 >= m.get("ativa_em", 0.0)

    def achar(titulo: str):
        traco.append([agora(), "achar", titulo])
        return 1 if m.get("achar", True) else None

    def focar(h):
        traco.append([agora(), "focar"])

    def mover(x, y, duracao=0.3, passos=18):
        traco.append([agora(), "mover", x, y, round(duracao, 3), passos])
        Relogio.t += duracao

    def mouse(dx, dy, flags):
        traco.append([agora(), "mouse", flags])

    def tecla(vk, baixo):
        traco.append([agora(), "tecla", vk, bool(baixo)])

    def rect(titulo):
        r = m.get("rect")
        return tuple(r) if r else None

    marcadores = {k: list(v) for k, v in m.get("marcador", {}).items()}

    def aguardar(ev, pasta, confianca, monitor, titulo, vigia):
        seq = marcadores.get(str(ev.get("botao", "")), [[True, 0.0]])
        ok, seg = seq.pop(0) if len(seq) > 1 else seq[0]
        traco.append([agora(), "marcador", str(ev.get("botao", "")), ok, seg])
        Relogio.t += seg
        return ok, seg

    class FakeVigia:
        def __init__(self, *a, **k):
            cfg = m.get("vigia", {})
            self.nomes = ["x"] if cfg else []
            self.cliques = 0
            self.livre = [list(x) for x in cfg.get("livre_em", [])]
            self.reinicio = [list(x) for x in cfg.get("reinicio", [])]

        def iniciar(self):
            traco.append([agora(), "vigia_iniciar"])

        def parar(self):
            traco.append([agora(), "vigia_parar"])

        def aguardar_livre(self):
            ini = Relogio.t
            for a in list(self.livre):
                if Relogio.t - T0 >= a[0]:
                    Relogio.t += a[1]
                    self.livre.remove(a)
                    traco.append([agora(), "livre", a[1]])
            return Relogio.t - ini

        def pegar_reinicio(self):
            for a in list(self.reinicio):
                if Relogio.t - T0 >= a[0]:
                    self.reinicio.remove(a)
                    traco.append([agora(), "reinicio", a[1]])
                    return a[1]
            return None

    Nada.ultimo = ""
    originais = {}

    def troca(obj, nome, novo):
        originais[(id(obj), nome)] = (obj, nome, getattr(obj, nome))
        setattr(obj, nome, novo)

    with tempfile.TemporaryDirectory() as d:
        arq = Path(d) / "g.json"
        arq.write_text(json.dumps(caso["grav"]), encoding="utf-8")
        pasta = Path(d) / "botoes"
        pasta.mkdir()
        troca(R, "time", Relogio)
        troca(R, "tel", lambda: Nada())
        troca(R, "VigiaBotoes", FakeVigia)
        troca(R.m_regras, "carregar_regras", lambda c: {})
        troca(R, "_aguardar_marcador", aguardar)
        troca(R.m_robustez, "conferir_resolucao", lambda dados, titulo: list(m.get("resolucao", [])))
        troca(R.m_robustez, "alerta", lambda *a, **k: traco.append([agora(), "alerta", a[0]]))
        troca(R.m_captura, "rect_seguro", rect)
        for nome, f in (("abortar", abortar), ("janela_ativa", janela_ativa), ("achar_janela", achar), ("focar_hwnd", focar),
                        ("mover_suave", mover), ("enviar_mouse", mouse), ("enviar_tecla", tecla)):
            troca(R.m_windows, nome, f)
        troca(R.m_som, "tocar_evento", lambda n, *a, **k: traco.append([agora(), "som", n]))
        troca(R.m_som, "tocar", lambda *a, **k: traco.append([agora(), "som", "volta"]))
        sys_platform = sys.platform
        sys.platform = "win32"
        args = dict(caso["args"])
        args.setdefault("velocidade", 1.0)
        args.setdefault("atraso", 0)
        args.setdefault("config", str(Path(d) / "botoes.json"))
        args["pasta"] = str(pasta)
        args["auto_detect"] = bool(m.get("vigia"))
        saida = io.StringIO()
        resultado, erro = None, None
        try:
            with contextlib.redirect_stdout(saida):
                resultado = R.reproduzir(str(arq), **args)
        except SystemExit as e:
            erro = str(e.code)
        finally:
            sys.platform = sys_platform
            for obj, nome, v in originais.values():
                setattr(obj, nome, v)
    return {"nome": caso["nome"], "grav": caso["grav"], "args": caso["args"], "mundo": m, "resultado": resultado,
            "erro": erro, "log": saida.getvalue().splitlines(), "traco": traco, "fim": round(Relogio.t - T0, 3)}


def main() -> None:
    out = [rodar(c) for c in CASOS]
    SAIDA.write_text(json.dumps(out, ensure_ascii=False, indent=1), encoding="utf-8")
    for o in out:
        print(f"{o['nome']:28} {str(o['resultado'] or o['erro']):14} {len(o['traco']):3} ações, fim={o['fim']}")


if __name__ == "__main__":
    main()
