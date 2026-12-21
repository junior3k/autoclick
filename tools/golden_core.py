"""Gera os arquivos de referência (golden) do núcleo: o Python atual é a verdade, o Rust precisa dar o mesmo.

Uso: python tools/golden_core.py   (escreve rust/core/tests/golden/core.json)
Só depende da biblioteca padrão e dos módulos puros do autoclick.
"""
from __future__ import annotations

import dataclasses
import json
import os
import sys
import tempfile
from pathlib import Path

RAIZ = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(RAIZ))
from autoclick import jogos, regras, rotina  # noqa: E402
from autoclick.tipos import Hit  # noqa: E402

SAIDA = RAIZ.parent / "rust" / "core" / "tests" / "golden" / "core.json"

ROTINAS = {
    "vazia": {"itens": []},
    "simples": {"itens": [{"tipo": "script", "script": "a", "vezes": 2}, {"tipo": "esperar", "segundos": 3}],
                "voltas": 2, "pausa_entre_scripts": 0.5, "pausa_volta": 1.0},
    "intervalo": {"itens": [{"tipo": "script", "script": "a"}, {"tipo": "esperar", "segundos": 20, "durante": ["b"]}],
                  "intervalos": [{"script": "loja", "a_cada": 10, "ativo": True}], "voltas": 3},
    "botao": {"itens": [{"tipo": "esperar_botao", "botao": "npc", "timeout": 30.5, "ao_estourar": "seguir"},
                        {"tipo": "script", "script": "a", "antes_botao": "npc", "antes_timeout": 12}], "voltas": 1},
    "ruim": {"itens": [{"tipo": "script", "script": "", "vezes": 0}, {"tipo": "esperar", "segundos": 0, "durante": ["x"]},
                       {"tipo": "esperar_botao"}, {"tipo": "foo"}],
             "intervalos": [{"script": "z", "a_cada": 0}, {"script": "nao", "a_cada": 5, "ativo": True}]},
    "infinita": {"itens": [{"tipo": "script", "script": "a"}], "voltas": 0, "pausa_volta": 2,
                 "intervalos": [{"script": "b", "a_cada": 7}, {"script": "c", "a_cada": 5, "ativo": False}]},
}
DURACOES = {"a": 4.0, "b": 2.5, "loja": 6.0, "plantar": 38.0}


def tuplas(o):
    if isinstance(o, tuple):
        return [tuplas(x) for x in o]
    if isinstance(o, dict):
        return {k: tuplas(v) for k, v in o.items()}
    if isinstance(o, list):
        return [tuplas(x) for x in o]
    return o


def caso_rotina() -> dict:
    out: dict = {}
    out["nome_valido"] = [[n, rotina.nome_valido(n)] for n in
                          ["  Plantar Café ", "a/b\\c", "ação_1-2", "x" * 60, "", "!!!", "Olá  mundo"]]
    so_validar = {"formato": {"itens": [5, "x", None]}, "itens_nao_lista": {"itens": 3}}
    out["validar"] = [{"rot": r, "scripts": s, "saida": rotina.validar(r, set(s) if s is not None else None)}
                      for r in [*ROTINAS.values(), *so_validar.values()] for s in (None, ["a", "b", "loja"])]
    out["descrever"] = [{"item": it, "saida": rotina.descrever(it)} for it in (
        {"tipo": "script", "script": "a", "vezes": 3, "antes_botao": "npc"},
        {"tipo": "script", "script": "b"},
        {"tipo": "esperar", "segundos": 20, "durante": ["x", "y"]},
        {"tipo": "esperar", "segundos": 2.5},
        {"tipo": "esperar_botao", "botao": "n", "ate": "sumir", "timeout": 12.5, "ao_estourar": "seguir"},
        {"tipo": "esperar_botao", "botao": "n"}, {"tipo": "?"})]
    out["simular"] = []
    for nome, r in ROTINAS.items():
        for lim, mx in ((1800.0, 60), (60.0, 60), (1800.0, 8)):
            out["simular"].append({"nome": nome, "rot": r, "duracoes": DURACOES, "limite": lim, "max_linhas": mx,
                                   "saida": [[t, s] for t, s in rotina.simular(r, DURACOES, lim, mx)]})
    # executor com relógio falso
    exe = []
    cenarios = [
        ("simples", {}), ("intervalo", {}), ("botao", {"botoes": {"npc": [True, True]}}),
        ("botao", {"botoes": {"npc": [False]}}),
        ("botao", {"botoes": {"npc": [None]}}),
        ("simples", {"resultado": {"a": "falhou"}}), ("simples", {"resultado": {"a": "interrompida"}}),
        ("intervalo", {"abortar_em": 25.0}), ("infinita", {"abortar_em": 40.0}),
    ]
    for nome, extra in cenarios:
        esp = {"rot": ROTINAS[nome], "duracoes": DURACOES, "resultado": extra.get("resultado", {}),
               "botoes": extra.get("botoes", {}), "abortar_em": extra.get("abortar_em")}
        t = {"v": 1000.0}
        chamadas_botao: dict[str, int] = {}
        reg: dict = {"log": [], "avisos": [], "voltas_ini": [], "voltas_fim": []}

        def rodar(n, t=t, esp=esp):
            t["v"] += esp["duracoes"].get(n, 1.0)
            return esp["resultado"].get(n, "ok")

        def botao(b, to, ate, t=t, esp=esp, cb=chamadas_botao):
            seq = esp["botoes"].get(b, [True])
            i = cb.get(b, 0)
            cb[b] = i + 1
            r = seq[min(i, len(seq) - 1)]
            t["v"] += 0.5 if r else float(to)
            return r

        def abort(t=t, esp=esp):
            return esp["abortar_em"] is not None and t["v"] - 1000.0 >= esp["abortar_em"]

        def dormir(s, t=t):
            t["v"] += s

        r = rotina.Rotina(ROTINAS[nome], rodar, botao, abort, lambda m, x, reg=reg: reg["avisos"].append([m, x]),
                          lambda t=t: t["v"], dormir, lambda n, reg=reg: reg["voltas_fim"].append(n),
                          lambda n, reg=reg: reg["voltas_ini"].append(n), lambda m, reg=reg: reg["log"].append(m))
        if nome == "intervalo" or nome == "infinita":
            pass
        res = r.executar()
        exe.append({"cenario": esp, "resultado": res, "execucoes": r.execucoes, "log": reg["log"],
                    "avisos": reg["avisos"], "voltas_ini": reg["voltas_ini"], "voltas_fim": reg["voltas_fim"],
                    "fim": t["v"] - 1000.0})
    out["executor"] = exe
    # arquivos: ler/salvar/listar/renomear
    with tempfile.TemporaryDirectory() as d:
        base = Path(d)
        rot_json = {"itens": [{"tipo": "script", "script": "plantar", "vezes": 1, "extra": {"a": [1, 2]}},
                              {"tipo": "esperar", "segundos": 20, "durante": ["plantar"]}],
                    "intervalos": [{"script": "plantar", "a_cada": 300, "ativo": True}], "voltas": 0,
                    "campo_novo": "ação"}
        arq = base / "rotina.json"
        rotina.salvar(str(arq), rot_json)
        (base / "gravacao.json").write_text("[]", encoding="utf-8")
        (base / "gravacoes").mkdir()
        for n in ("plantar", "colher", "x.bak"):
            (base / "gravacoes" / f"{n}.json").write_text("[]", encoding="utf-8")
        out["arquivos"] = {
            "texto_salvo": arq.read_text(encoding="utf-8"),
            "rot": rot_json,
            "listar": sorted(rotina.listar_scripts(str(arq)).keys()),
            "usa_plantar": rotina.usa_script(str(arq), "plantar"),
            "usa_colher": rotina.usa_script(str(arq), "colher"),
            "renomear_mudou": rotina.renomear_em(str(arq), "plantar", "plantio"),
            "depois_renomear": arq.read_text(encoding="utf-8"),
            "ler_inexistente": rotina.ler(str(base / "nao.json")),
        }
        (base / "ruim.json").write_text("{nao é json", encoding="utf-8")
        out["arquivos"]["ler_ruim"] = rotina.ler(str(base / "ruim.json"))
    return out


REGRAS_OK = {
    "completo": {"_comentario": "ignorado", "btn": {"acao": "arrastar", "destino": [10, 20], "offset": [1, -2],
                                                    "intervalo": 3, "vezes": 2, "auto_detect": False,
                                                    "requer": "a", "ignorar_se": ["b", "c"], "etapa": "e1"},
                 "j": {"destino": {"janela": [0.5, 0.25]}, "acao": "arrastar"},
                 "an": {"destino": {"ancora": "ref", "offset": [3, 4]}, "acao": "arrastar"},
                 "esc": {"grupo": "g"}, "esc2": {"escolha": "ultimo"},
                 "rec": {"acao": "erro", "ao_ver": "reconectar", "reconectar_com": "ok", "reiniciar_loop": True},
                 "simples": {}},
}
REGRAS_ERRO = {
    "json_ruim": "{nao",
    "nao_objeto": "[1]",
    "regra_nao_objeto": {"a": 1},
    "acao_invalida": {"a": {"acao": "pular"}},
    "destino_ruim": {"a": {"destino": 5}},
    "destino_sem_formato": {"a": {"destino": {"x": 1}}},
    "janela_ruim": {"a": {"destino": {"janela": [1]}}},
    "janela_fora": {"a": {"destino": {"janela": [2, 0.5]}}},
    "ancora_offset": {"a": {"destino": {"ancora": "r", "offset": 3}}},
    "arrastar_sem": {"a": {"acao": "arrastar"}},
    "offset_ruim": {"a": {"offset": [1]}},
    "auto_ruim": {"a": {"auto_detect": "sim"}},
    "escolha_ruim": {"a": {"escolha": "meio"}},
    "reiniciar_ruim": {"a": {"reiniciar_loop": 1}},
    "requer_ruim": {"a": {"requer": 5}},
    "ao_ver_ruim": {"a": {"ao_ver": "x"}},
}


def caso_regras() -> dict:
    out: dict = {"ok": {}, "erro": {}}
    with tempfile.TemporaryDirectory() as d:
        arq = Path(d) / "botoes.json"
        for nome, conteudo in REGRAS_OK.items():
            arq.write_text(json.dumps(conteudo), encoding="utf-8")
            rs = regras._regras_do_arquivo(str(arq))
            out["ok"][nome] = {"entrada": conteudo, "saida": {k: tuplas(dataclasses.asdict(v)) for k, v in rs.items()}}
        for nome, conteudo in REGRAS_ERRO.items():
            arq.write_text(conteudo if isinstance(conteudo, str) else json.dumps(conteudo), encoding="utf-8")
            try:
                regras._regras_do_arquivo(str(arq))
                msg = None
            except SystemExit as e:
                msg = str(e.code).replace(str(arq), "<arq>")
            out["erro"][nome] = {"entrada": conteudo, "mensagem": msg}
        # janela
        for nome, c in (("com", {"_janela": "  Roblox  "}), ("sem", {}), ("vazio", {"_janela": " "})):
            arq.write_text(json.dumps(c), encoding="utf-8")
            out.setdefault("janela", []).append({"entrada": c, "saida": regras.carregar_janela_config(str(arq))})
    # resolver_destino
    R = regras.Regra
    casos = [
        (R(destino=(5, 6)), None, {}, 0.0), (R(destino_janela=(0.5, 0.5)), (100, 200, 400, 300), {}, 0.0),
        (R(destino_janela=(0.5, 0.5)), None, {}, 0.0),
        (R(destino_ancora=("r", 10, 20)), None, {"r": (100.0, 50.0, 2.0, 2.0, 9.0)}, 10.0),
        (R(destino_ancora=("r", 10, 20)), None, {"r": (100.0, 50.0, 2.0, 2.0, 1.0)}, 10.0),
        (R(destino_ancora=("r", 10, 20)), None, {}, 10.0), (R(), None, {}, 0.0)]
    out["destino"] = []
    for r, j, anc, ag in casos:
        pt, motivo = regras.resolver_destino(r, j, {k: tuple(v) for k, v in anc.items()}, ag)
        out["destino"].append({"regra": tuplas(dataclasses.asdict(r)), "janela": j, "ancoras": anc, "agora": ag,
                               "saida": [list(pt) if pt else None, motivo]})
    # escolhedor determinístico
    rg = {"c1": R(escolha="primeiro", grupo="g"), "c2": R(escolha="primeiro", grupo="g"),
          "u": R(escolha="ultimo"), "livre": R()}
    esc = regras.Escolhedor(rearme=2.0, retentar_apos=8.0)
    seq = [
        (0.0, [("c1", 50, 5), ("c2", 10, 5), ("livre", 0, 0)], None), (1.0, [("c1", 50, 5), ("c2", 10, 5)], "travar:c2"),
        (2.0, [("c1", 50, 5), ("c2", 10, 5)], None), (3.0, [], None), (6.0, [("c1", 50, 5), ("c2", 10, 5)], None),
        (7.0, [("u", 1, 1), ("u", 9, 9)], None), (20.0, [("c1", 50, 5), ("c2", 10, 5)], "travar:c1"),
        (29.0, [("c1", 50, 5), ("c2", 10, 5)], None)]
    out["escolhedor"] = []
    for ag, hs, acao in seq:
        hits = [Hit(x, y, 10, 10, r) for r, x, y in hs]
        res = esc.filtrar(hits, rg, ag)
        if acao and acao.startswith("travar:"):
            alvo = next(h for h in hits if h.rotulo == acao[7:])
            esc.travar(alvo, rg, ag)
        out["escolhedor"].append({"agora": ag, "hits": [list(h) for h in hs], "travar": acao,
                                  "saida": [h.rotulo for h in res]})
    out["escolhedor_regras"] = {k: tuplas(dataclasses.asdict(v)) for k, v in rg.items()}
    return out


SESSOES = [
    {"jogo": "caramel", "duracao_seg": 3600, "pausado_seg": 600, "partidas": 15, "total_acoes": 100, "cliques": {"a": 3, "b": 4}},
    {"jogo": "caramel", "duracao_seg": 1800, "partidas": 5, "total_acoes": 10, "cliques": {"a": 1}},
    {"jogo": "outro", "duracao_seg": 100, "partidas": 0, "total_acoes": 1},
    {"duracao_seg": 50, "partidas": 1},
]
LOGS = ["x PlaceId: 12345 y\nuniverse_id=987654 /games/55555\nplace 77777",
        "nada aqui", "joining game place 4444 e placeId=\"88888\""]


def caso_jogos() -> dict:
    out: dict = {}
    out["slugificar"] = [[n, jogos.slugificar(n)] for n in
                         ["Caramel Tycoon!", "  Ação & Reação  ", "!!!", "x" * 70, "Jogo 2", "Ünïcode ÇÃO"]]
    out["ids_no_texto"] = [[t, jogos.ids_no_texto(t)] for t in LOGS]
    out["estatisticas"] = jogos.estatisticas(json.loads(json.dumps(SESSOES)))
    out["csv"] = jogos.csv_estatisticas(json.loads(json.dumps(SESSOES)), {"caramel": "Caramel"})
    with tempfile.TemporaryDirectory() as d:
        raiz = os.path.join(d, "jogos")
        j = jogos.criar("Caramel Tycoon", raiz, ["111", "222"])
        j.opcoes = {"intervalo": 2.5, "modo_auto": "varredura"}
        jogos.salvar(j, raiz)
        j2 = jogos.criar("Caramel Tycoon", raiz)
        jogos.criar("Ábaco", raiz)
        geral_arq = Path(raiz) / "geral" / "jogo.json"
        out["criar"] = {"slug1": j.slug, "slug2": j2.slug,
                        "texto": (Path(raiz) / j.slug / "jogo.json").read_text(encoding="utf-8"),
                        "listar": [[x.slug, x.nome] for x in jogos.listar(raiz)],
                        "geral_existe": geral_arq.exists(),
                        "arquivos_geral": jogos.arquivos_do("geral", raiz),
                        "arquivos_jogo": {k: v.replace(raiz, "<raiz>").replace("\\", "/")
                                          for k, v in jogos.arquivos_do(j.slug, raiz).items()},
                        "nome_de": [jogos.nome_de(j.slug, raiz), jogos.nome_de("", raiz), jogos.nome_de("zzz", raiz)],
                        "apagar": [jogos.apagar(j2.slug, raiz), jogos.apagar("geral", raiz), jogos.apagar("zzz", raiz)]}
        logs = Path(d) / "logs"
        logs.mkdir()
        (logs / "a.log").write_text(LOGS[0], encoding="utf-8")
        lista = jogos.listar(raiz)
        out["detectar"] = {"com_id": list(jogos.detectar_por_logs(lista, logs)),
                           "ids_recentes": jogos.ids_recentes(logs)}
    return out


def main() -> None:
    dados = {"rotina": caso_rotina(), "regras": caso_regras(), "jogos": caso_jogos()}
    SAIDA.parent.mkdir(parents=True, exist_ok=True)
    SAIDA.write_text(json.dumps(dados, ensure_ascii=False, indent=1), encoding="utf-8")
    print(f"ok: {SAIDA} ({SAIDA.stat().st_size} bytes)")


if __name__ == "__main__":
    main()
