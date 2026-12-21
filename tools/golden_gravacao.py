"""Referência (golden) do gravador: roda o `gravar` do Python com mouse, teclado, janela e relógio
simulados e guarda a gravação gerada (arquivo + mensagens). O Rust precisa gerar o mesmo.

Uso: python tools/golden_gravacao.py   (escreve rust/core/tests/golden/gravacao.json)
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
from autoclick import gravacao as G  # noqa: E402

SAIDA = RAIZ.parent / "rust" / "core" / "tests" / "golden" / "gravacao.json"
T0 = 5000.0


class Relogio:
    t = T0

    @classmethod
    def time(cls) -> float:
        return cls.t

    @classmethod
    def sleep(cls, s: float) -> None:
        cls.t += max(0.0, s)


class Dt:
    @staticmethod
    def now() -> Any:
        class X:
            @staticmethod
            def isoformat(timespec: str = "") -> str:
                return "2026-01-02T03:04:05"
        return X()


class Nada:
    def __getattr__(self, n: str):
        return lambda *a, **k: None


def m(t0, t1, p0, p1, botao="esquerdo"):
    return {"t0": t0, "t1": t1, "p0": p0, "p1": p1, "botao": botao}


CASOS = [
    {"nome": "clique_e_arrasto", "args": {"duracao": 0, "atraso": 0},
     "mouse": [m(1.0, 1.1, [100, 200], [100, 200]), m(2.0, 2.8, [10, 20], [300, 400]), m(3.0, 3.5, [5, 6], [5, 6], "direito")],
     "teclas": [[1.5, "baixo", 65], [1.7, "cima", 65]], "parar_em": 4.0, "sob_ponto": None, "ativo": None, "rect": None,
     "identificar": {"100,200": "ok", "10,20": "carta"}, "mods": [], "tela": {"largura": 1920, "altura": 1080, "dpi": 96}},
    {"nome": "janela_detectada_no_clique", "args": {"duracao": 0, "atraso": 0, "teclado": True},
     "mouse": [m(1.0, 1.1, [300, 300], [300, 300]), m(2.0, 2.5, [200, 100], [500, 400])], "teclas": [], "parar_em": 3.0,
     "sob_ponto": "Jogo X", "ativo": None, "rect": [100, 50, 800, 600], "identificar": {}, "mods": [],
     "tela": {"largura": 1280, "altura": 720, "dpi": 120}},
    {"nome": "sem_teclado_com_duracao", "args": {"duracao": 2.5, "atraso": 0, "teclado": False},
     "mouse": [m(1.0, 1.05, [1, 2], [1, 2])], "teclas": [[1.2, "baixo", 70]], "parar_em": 99.0, "sob_ponto": None,
     "ativo": None, "rect": None, "identificar": {}, "mods": [], "tela": {}},
    {"nome": "tecla_define_janela_e_ficou_presa", "args": {"duracao": 0, "atraso": 0, "janela": None},
     "mouse": [], "teclas": [[0.5, "baixo", 87], [0.9, "baixo", 83]], "parar_em": 1.5, "sob_ponto": None,
     "ativo": "Roblox", "rect": [0, 0, 1000, 500], "identificar": {}, "mods": [], "tela": {"largura": 1000},
     "premidas_no_fim": [83]},
    {"nome": "modificador_do_atalho_filtrado", "args": {"duracao": 0, "atraso": 0},
     "mouse": [], "teclas": [[0.5, "baixo", 65], [0.6, "cima", 65], [1.9, "baixo", 17], [1.95, "baixo", 120]],
     "parar_em": 2.0, "sob_ponto": None, "ativo": None, "rect": None, "identificar": {}, "mods": [17], "tela": {},
     "premidas_no_fim": [17, 120]},
    {"nome": "ancora_ausente_e_contagem", "args": {"duracao": 0, "atraso": 2, "ancora": "mapa"},
     "mouse": [m(3.0, 3.9, [10, 10], [200, 200])], "teclas": [], "parar_em": 5.0, "sob_ponto": "Jogo", "ativo": None,
     "rect": [0, 0, 400, 400], "identificar": {}, "mods": [], "tela": {}},
    {"nome": "vazio", "args": {"duracao": 0, "atraso": 0}, "mouse": [], "teclas": [], "parar_em": 1.0, "sob_ponto": None,
     "ativo": None, "rect": None, "identificar": {}, "mods": [], "tela": {}},
    {"nome": "janela_pelo_parametro", "args": {"duracao": 0, "atraso": 0, "janela": "Fixa"},
     "mouse": [m(0.5, 0.6, [50, 50], [50, 52])], "teclas": [], "parar_em": 1.0, "sob_ponto": "Outra", "ativo": None,
     "rect": [10, 10, 100, 200], "identificar": {"50,50": "b"}, "mods": [], "tela": {}},
]


def rodar(caso: dict[str, Any]) -> dict[str, Any]:
    Relogio.t = T0
    agora = lambda: Relogio.t - T0  # noqa: E731
    pos = [(0.0, 0, 0)]
    for it in caso["mouse"]:
        pos += [(it["t0"], *it["p0"]), (it["t1"], *it["p1"])]
    pos.sort(key=lambda p: p[0])

    def posicao():
        p = (0, 0)
        for t, x, y in pos:
            if agora() >= t:
                p = (x, y)
        return p

    def botao_premido(vk):
        nome = "esquerdo" if vk == 0x01 else "direito"
        return any(it["botao"] == nome and it["t0"] <= agora() < it["t1"] for it in caso["mouse"])

    class Mon:
        def __init__(self):
            self.premidas = {}
            self.pend = [list(x) for x in caso["teclas"]]

        def varrer(self, ag):
            out = []
            for e in list(self.pend):
                if agora() >= e[0]:
                    self.pend.remove(e)
                    if e[1] == "baixo":
                        self.premidas[e[2]] = ag
                    else:
                        self.premidas.pop(e[2], None)
                    out.append((e[1], e[2]))
            return out

    def ident(x, y, trava, conhecidos, janela=20.0):
        return caso["identificar"].get(f"{x},{y}")

    def parar():
        return agora() >= caso["parar_em"]

    def rect(titulo):
        return tuple(caso["rect"]) if (titulo and caso["rect"]) else None

    originais = []

    def troca(obj, nome, novo):
        originais.append((obj, nome, getattr(obj, nome)))
        setattr(obj, nome, novo)

    W = G.m_windows
    with tempfile.TemporaryDirectory() as d:
        pasta = Path(d) / "botoes"
        pasta.mkdir()
        arq = Path(d) / "g.json"
        troca(G, "time", Relogio)
        troca(G, "datetime", Dt)
        troca(G, "MonitorTeclado", Mon)
        troca(G, "_identificar", ident)
        troca(G.m_operacao, "tel", lambda: Nada())
        troca(G.m_som, "tocar_evento", lambda *a, **k: None)
        troca(G.m_captura, "rect_seguro", rect)
        troca(G.m_robustez, "descrever_tela", lambda: dict(caso["tela"]))
        troca(W, "pressionada", lambda q: parar())
        troca(W, "tecla_pressionada", botao_premido)
        troca(W, "posicao", posicao)
        troca(W, "titulo_sob_ponto", lambda x, y: caso["sob_ponto"])
        troca(W, "titulo_ativo", lambda: caso["ativo"])
        troca(W, "vks_dos_modificadores", lambda t: tuple(caso["mods"]))
        W.PARADA.clear()
        sys_platform = sys.platform
        sys.platform = "win32"
        args = {"confianca": 0.85, "monitor": 1, "regiao": None, "duracao": 0, "atraso": 0, **caso["args"]}
        saida = io.StringIO()
        ocupado = []
        try:
            # premidas ao final: o Mon falso mantém `premidas`; a lista extra simula teclas que seguiram apertadas
            if caso.get("premidas_no_fim"):
                original_mon = G.MonitorTeclado

                class Mon2(original_mon):
                    def __init__(self):
                        super().__init__()
                        self.premidas = {}

                    def varrer(self, agora):
                        r = super().varrer(agora)
                        if parar():
                            for vk in caso["premidas_no_fim"]:
                                self.premidas.setdefault(vk, agora)
                        return r
                G.MonitorTeclado = Mon2
            with contextlib.redirect_stdout(saida):
                G.gravar(str(arq), str(pasta), args.pop("confianca"), args.pop("monitor"), args.pop("regiao"),
                         args.pop("duracao"), args.pop("atraso"), **args)
            dados = json.loads(arq.read_text(encoding="utf-8"))
            texto = arq.read_text(encoding="utf-8")
        finally:
            sys.platform = sys_platform
            for obj, nome, v in reversed(originais):
                setattr(obj, nome, v)
    log = [ln.replace(d, "<tmp>") for ln in saida.getvalue().splitlines()]
    return {"nome": caso["nome"], "caso": caso, "log": log, "dados": dados, "texto": texto,
            "fim": round(Relogio.t - T0, 3)}


REGRAS_CASOS = [
    {"nome": "basico", "janela": "Jogo", "sobrescrever": False, "atual": None, "eventos": [
        {"t": 1, "tipo": "clique", "botao": "ok", "x": 1, "y": 2},
        {"t": 2, "tipo": "clique", "botao": "ok", "x": 1, "y": 2},
        {"t": 3, "tipo": "arrasto", "botao": "carta", "x": 1, "y": 2, "x2": 9, "y2": 9, "fx2": 0.5, "fy2": 0.25},
        {"t": 4, "tipo": "tecla", "tecla": "a", "vk": 65, "estado": "baixo"},
        {"t": 5, "tipo": "clique", "botao": None, "x": 1, "y": 2}]},
    {"nome": "fixo_e_ancora", "janela": None, "sobrescrever": False, "atual": {"ok": {"acao": "inicio"}, "_x": 1}, "eventos": [
        {"t": 1, "tipo": "clique", "botao": "ok", "x": 1, "y": 2},
        {"t": 2, "tipo": "arrasto", "botao": "a", "x": 1, "y": 2, "x2": 7, "y2": 8},
        {"t": 3, "tipo": "arrasto", "botao": "b", "x": 1, "y": 2, "x2": 7, "y2": 8, "ancora": {"nome": "mapa", "dx": 3, "dy": -4}}]},
    {"nome": "sobrescrever", "janela": "J", "sobrescrever": True, "atual": {"ok": {"acao": "inicio"}}, "eventos": [
        {"t": 1, "tipo": "clique", "botao": "ok", "x": 1, "y": 2},
        {"t": 2, "tipo": "arrasto", "botao": "a", "x": 1, "y": 2, "x2": 7, "y2": 8, "fx2": 0.1, "fy2": 0.2}]},
]


def regras_golden() -> list[dict[str, Any]]:
    out = []
    for c in REGRAS_CASOS:
        with tempfile.TemporaryDirectory() as d:
            arq = Path(d) / "botoes.json"
            if c["atual"] is not None:
                arq.write_text(json.dumps(c["atual"]), encoding="utf-8")
            buf = io.StringIO()
            with contextlib.redirect_stdout(buf):
                G.gerar_regras(c["eventos"], str(arq), c["sobrescrever"], c["janela"])
            out.append({**c, "texto": arq.read_text(encoding="utf-8"),
                        "log": [ln.replace(d, "<tmp>") for ln in buf.getvalue().splitlines()]})
    return out


def main() -> None:
    out = {"gravacoes": [rodar(c) for c in CASOS], "regras": regras_golden()}
    SAIDA.write_text(json.dumps(out, ensure_ascii=False, indent=1), encoding="utf-8")
    out = out["gravacoes"]
    for o in out:
        print(f"{o['nome']:36} eventos={len(o['dados']['eventos']):2} cauda={o['dados']['cauda']} fim={o['fim']}")


if __name__ == "__main__":
    main()
