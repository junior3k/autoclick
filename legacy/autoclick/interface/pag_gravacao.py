# pyright: basic
"""Página inicial: gravar o que você faz e reproduzir (em loop, com auto_detect)."""
from __future__ import annotations

import os
import shutil
import tkinter as tk
from tkinter import filedialog, messagebox, ttk
from typing import Any

from .. import jogos, rotina
from . import comandos
from .dialogos import pedir_texto
from .dados import (ARQ_PREVIA, duracao_gravacao, atualizar_referencia, comparar_ambiente, copia_de_seguranca, eventos_da_gravacao, listar_pngs, referencia_gravacao,
                    resumo_gravacao, tamanho_da_janela, tamanho_da_tela)
from .pagina import Pagina
from .widgets import (Cartao, ListaRica, PainelStatus, Rolavel, botao, entrada, escolha, linha_inline, marcar, numero, responsivo,
                      opcao, rotulo, PreviaViva)


class PaginaGravacao(Pagina):
    chave = "gravar"
    titulo = "Gravar & Reproduzir"
    subtitulo = ""

    def construir(self) -> None:
        a, c, t = self.app, self.t.c, self.t
        rol = Rolavel(self.frame, t)
        rol.pack(fill="both", expand=True)
        f = rol.corpo
        self.v_arq = a.var("gravacao")

        # ---------------- título, repetição e Reproduzir ---------------- #
        hd = tk.Frame(f, bg=c["bg"])
        hd.pack(fill="x", pady=(2, 16))
        tk.Label(hd, text="Gravar", bg=c["bg"], fg=c["text"], font=t.f_grande).pack(side="left")
        self.btn_repro = botao(hd, "▶  Reproduzir", self.reproduzir, "Big.Accent")
        self.btn_repro.pack(side="right")
        self.v_rep = a.var("repeticao")
        self._nomes_rep = {"uma": "Uma vez", "n": "Repetir N vezes", "loop": "Em loop"}
        self.v_rep_txt = tk.StringVar(value=self._nomes_rep.get(self.v_rep.get(), "Uma vez"))
        self.cb_rep = escolha(hd, self.v_rep_txt, list(self._nomes_rep.values()), largura=16)
        self.cb_rep.pack(side="right", padx=(0, 10))
        self.cb_rep.bind("<<ComboboxSelected>>", lambda _e: self._escolheu_rep())
        self.sp_voltas = numero(hd, a.var("voltas"), 1, 9999, 1, 5)  # só aparece em “Repetir N vezes”
        self.v_rep.trace_add("write", lambda *_a: self._mudou_rep())

        # ---------------- gravar ---------------- #
        topo = Cartao(f, t, "", "")
        topo.pack_slaves()[0].pack_forget()  # sem título: tira a faixa vazia de cima
        topo.pack(fill="x", pady=(0, 16))
        l1 = tk.Frame(topo.corpo, bg=c["card"])
        topo.linha_cheia(l1)
        self.btn_gravar = botao(l1, "●  Gravar", self.gravar, "Big.Danger")
        self.btn_gravar.pack(side="left")
        txt = tk.Frame(l1, bg=c["card"])
        txt.pack(side="left", padx=16)
        self.lbl_alvo = tk.Label(txt, text="", bg=c["card"], fg=c["text"], font=t.f_negrito, anchor="w")
        self.lbl_alvo.pack(anchor="w")
        tk.Label(txt, text=f"Aperte {self.g.tecla_parar} para terminar. Já tem gravação neste nome? "
                 "Pedimos confirmação antes de substituir.", bg=c["card"], fg=c["muted"], font=t.f_pequena,
                 anchor="w", justify="left", wraplength=430).pack(anchor="w")
        self.v_script = tk.StringVar()
        self.cb_script = escolha(l1, self.v_script, [], largura=16)
        self.cb_script.pack(side="right")
        self.cb_script.bind("<<ComboboxSelected>>", lambda _e: self._escolheu_script())
        topo.corpo.pack_configure(pady=(16, 16))
        self.info = tk.Label(topo.corpo, text="", bg=c["card"])  # resumo da gravação atual (não aparece; os testes e o log o usam)
        amb = tk.Frame(topo.corpo, bg=c["card"])
        topo.linha_cheia(amb, (8, 0))
        self._amb = amb
        amb.grid_remove()  # só aparece quando há aviso de ambiente diferente
        self.lbl_amb = tk.Label(amb, text="", bg=c["card"], fg=c["warn"], font=t.f_pequena, anchor="w",
                                justify="left", wraplength=560)
        self.lbl_amb.pack(side="left")
        self.btn_amb = botao(amb, "Usar tamanho atual", self.usar_tamanho_atual, "Ghost", True)

        # ---------------- seus scripts ---------------- #
        tk.Label(f, text="Seus scripts", bg=c["bg"], fg=c["muted"], font=t.f_pequena).pack(anchor="w", pady=(4, 6))
        self.lista = tk.Frame(f, bg=c["bg"])
        self.lista.pack(fill="x")
        self._linhas: dict[str, tk.Frame] = {}
        self._btns_lista: list[Any] = []
        self.btn_editar = botao(tk.Frame(f), "Editar", self.editar, "Ghost", True)  # alvo do atalho/testes; o visível fica em cada linha

        # ---------------- ao vivo: só aparece quando algo começa ---------------- #
        rod = tk.Frame(f, bg=c["bg"])
        self.rod = rod
        rod.columnconfigure(0, weight=1)
        pv = Cartao(rod, t, "Visão ao vivo", "")
        self.previa = PreviaViva(pv.corpo, t, ARQ_PREVIA)
        self.previa.grid(row=0, column=0, columnspan=2, sticky="ew")
        pv.grid(row=0, column=0, sticky="ew", pady=(0, 10))
        a.registrar_previa(self.previa)
        cr = Cartao(rod, t, "Cronômetro da gravação", "")
        self.lbl_cron = tk.Label(cr.corpo, text="00:00.0", bg=c["bg"], fg=c["text"],
                                 font=("Consolas", 26, "bold"), anchor="w")
        self.lbl_cron.grid(row=0, column=0, sticky="w")
        self.lista_cron = tk.Text(cr.corpo, height=8, width=60, bg=c["bg"], fg=c["text"],
                                  font=("Consolas", 10), relief="flat", state="disabled")
        self.lista_cron.grid(row=1, column=0, sticky="ew", pady=(4, 0))
        cr.corpo.columnconfigure(0, weight=1)
        cr.grid(row=1, column=0, sticky="ew", pady=(0, 10))
        self._t0_cron: float | None = None
        self._tick_cron: str | None = None
        self._linhas_cron: list[str] = []
        self.painel = PainelStatus(rod, t, "Voltas")
        self.painel.grid(row=2, column=0, sticky="ew")
        self._vivo_aberto = False
        self._mudou_rep()
        self.recarregar_lista()
        self.atualizar_info()

    def montar_opcoes(self, pai: tk.Misc) -> Cartao:
        """As opções raras de gravar/reproduzir, para a aba “Gravação” de Configurações (a página fica só com o essencial)."""
        a, t = self.app, self.t
        g = Cartao(pai, t, "Gravar e reproduzir", "")
        self.cb_ancora = escolha(g.corpo, a.var("ancora"), [""] + listar_pngs(self.g.pasta), editavel=True)
        g.campo("Âncora do mapa", self.cb_ancora)
        g.campo("Contagem inicial (s)", numero(g.corpo, a.var("atraso"), 0, 30))
        g.campo("Duração máxima (s)", numero(g.corpo, a.var("duracao"), 0, 7200, 10), "0 = até apertar F9")
        self.v_vel = a.var("velocidade")
        vel = linha_inline(g.corpo, t)
        vel.columnconfigure(0, weight=1)
        self.esc_vel = ttk.Scale(vel, from_=0.25, to=4.0, orient="horizontal", style="Card.Horizontal.TScale",
                                 command=self._mudou_vel)
        self.esc_vel.grid(row=0, column=0, sticky="ew")
        self.lbl_vel = rotulo(vel, t, "1.0×", width=6)
        self.lbl_vel.grid(row=0, column=1, padx=(8, 0))
        try:
            self.esc_vel.set(float(self.g.velocidade))
        except ValueError:
            self.esc_vel.set(1.0)
        g.campo("Velocidade", vel)
        g.campo("Pausa entre voltas (s)", numero(g.corpo, a.var("pausa_loop"), 0, 600, 0.5))
        g.linha_cheia(marcar(g.corpo, "Gravar também as teclas", a.var("teclado")), (8, 0))
        g.linha_cheia(marcar(g.corpo, "Criar/atualizar regras no botoes.json ao terminar", a.var("gerar_regras")))
        g.linha_cheia(marcar(g.corpo, "Substituir regras que já existem", a.var("sobrescrever")))
        g.linha_cheia(marcar(g.corpo, "Clicar sozinho nos botões “auto_detect”", a.var("auto_detect")))
        g.linha_cheia(marcar(g.corpo, "Só agir com a janela do jogo ativa", a.var("checar_janela")))
        return g

    # ---------------------------- scripts ---------------------------- #
    def _caminho_rotina(self) -> str:
        return jogos.arquivos_do(self.app.jogos.atual()).get("rotina", "rotina.json")

    def scripts(self) -> dict[str, str]:
        return rotina.listar_scripts(self._caminho_rotina())

    def nome_atual(self) -> str:
        """Nome do script que Gravar/Reproduzir usam agora (o nome do arquivo se for um fora da lista)."""
        atual = os.path.abspath(self.g.gravacao)
        if atual == os.path.abspath(rotina.caminho_do_script(self._caminho_rotina(), "principal")):
            return "principal"
        for n, p in self.scripts().items():
            if os.path.abspath(p) == atual:
                return n
        pasta = os.path.abspath(str(rotina.pasta_scripts(self._caminho_rotina())))
        if os.path.dirname(atual) == pasta:
            return os.path.splitext(os.path.basename(atual))[0]
        return os.path.basename(atual)

    @staticmethod
    def _tempo(seg: float) -> str:
        seg = int(round(seg))
        return f"{seg} s" if seg < 60 else (f"{seg // 60} min" + (f" {seg % 60} s" if seg % 60 else ""))

    def _meta(self, caminho: str) -> str:
        n = eventos_da_gravacao(caminho)
        return f"{n} eventos · {self._tempo(duracao_gravacao(caminho))}" if n else "ainda sem gravação"

    def recarregar_lista(self) -> None:
        c, t = self.t.c, self.t
        for w in self.lista.winfo_children():
            w.destroy()
        self._linhas.clear()
        self._btns_lista = []
        atual = self.nome_atual()
        itens = dict(self.scripts())
        if atual not in itens:  # script novo ou arquivo fora da lista: aparece para ver onde vai gravar
            itens = {atual: self.g.gravacao, **itens}
        for n, p in itens.items():
            self._linha_script(n, p)
        self.lbl_alvo.configure(text=f"Gravando em: {atual}")
        self.cb_script.configure(values=[*itens, "+ Novo script…"])
        self.v_script.set(atual)
        self._importar_tracejado()

    def _importar_tracejado(self) -> None:
        """A caixa “+ Importar arquivo .json” com borda tracejada (o Tk não tem borda tracejada: desenha num Canvas)."""
        c = self.t.c
        cv = tk.Canvas(self.lista, height=42, bg=c["bg"], highlightthickness=0, cursor="hand2")
        cv.pack(fill="x", pady=(0, 6))
        self.btn_importar = cv

        def desenhar(_e: Any = None) -> None:
            cv.delete("all")
            cv.create_rectangle(1, 1, max(cv.winfo_width() - 2, 10), 40, outline=c["border"], dash=(4, 3))
            cv.create_text(15, 21, text="+ Importar arquivo .json", anchor="w", fill=c["muted"], font=self.t.f_normal)
        cv.bind("<Configure>", desenhar)
        cv.bind("<Button-1>", lambda _e: self.importar())
        desenhar()

    def _linha_script(self, nome: str, caminho: str) -> None:
        c, t = self.t.c, self.t
        fr = tk.Frame(self.lista, bg=c["card"], highlightthickness=1, highlightbackground=c["border"])
        fr.pack(fill="x", pady=(0, 6))
        n_ = tk.Label(fr, text=nome, bg=c["card"], fg=c["text"], font=t.f_negrito, anchor="w")
        n_.pack(side="left", padx=(14, 12), pady=11)
        m_ = tk.Label(fr, text=self._meta(caminho), bg=c["card"], fg=c["muted"], font=t.f_pequena, anchor="w")
        m_.pack(side="left")
        dir_ = tk.Frame(fr, bg=c["card"])
        dir_.pack(side="right", padx=10)
        b_ed = botao(dir_, "Editar", lambda n=nome: self._editar_de(n), "Ghost", True)
        b_ed.pack(side="left")
        mb = ttk.Menubutton(dir_, text="⋯", style="Small.Ghost.TButton", cursor="hand2", width=3)
        mn = tk.Menu(mb, tearoff=0)
        for rot, cmd in (("Usar para gravar", None), ("Duplicar", self.duplicar), ("Renomear", self.renomear),
                         ("Apagar", self.apagar)):
            mn.add_command(label=rot, command=(lambda n=nome: self._escolher(n)) if cmd is None
                           else (lambda cmd=cmd, n=nome: self._acao_de(n, cmd)))
        mb.configure(menu=mn)
        mb.pack(side="left", padx=(6, 0))
        self._btns_lista += [b_ed, mb]
        for w in (fr, n_, m_):
            w.bind("<Double-1>", lambda _e, n=nome: self._editar_de(n))
        self._linhas[nome] = fr

    def _escolheu_script(self) -> None:
        v = self.v_script.get()
        if v == "+ Novo script…":
            self.v_script.set(self.nome_atual())
            self.novo_script()
        else:
            self._escolher(v)

    def _escolher(self, nome: str) -> None:
        if self.app.exec.rodando:
            return
        p = self.scripts().get(nome)
        if p and os.path.abspath(p) != os.path.abspath(self.g.gravacao):
            self.v_arq.set(p)
            self.recarregar_lista()
            self.atualizar_info()

    def _acao_de(self, nome: str, cmd: Any) -> None:
        self._escolher(nome)
        cmd()

    def _editar_de(self, nome: str) -> None:
        self._escolher(nome)
        self.editar()

    def _nome_selecionado(self) -> str:
        return self.nome_atual()

    def _caminho_de(self, nome: str) -> str:
        return self.scripts().get(nome) or rotina.caminho_do_script(self._caminho_rotina(), nome)

    def novo_script(self) -> None:
        n = rotina.nome_valido(pedir_texto(self.app.raiz, self.t, "Novo script", "Nome do script (ex.: coletar, loja):") or "")
        if not n:
            return
        if n in self.scripts():
            messagebox.showinfo("Novo script", f"Já existe um script “{n}”.", parent=self.app.raiz)
            return
        destino = rotina.caminho_do_script(self._caminho_rotina(), n)
        os.makedirs(os.path.dirname(destino), exist_ok=True)
        self.v_arq.set(destino)
        self.recarregar_lista()
        self.atualizar_info()
        self.app.log_texto(f"ℹ Script “{n}” escolhido. Aperte Gravar (F9 termina).\n", "aviso")

    def duplicar(self) -> None:
        n = self._nome_selecionado()
        origem = self._caminho_de(n)
        if not os.path.isfile(origem):
            return
        base, k = f"{n}_copia", 2
        novo = base
        while novo in self.scripts():
            novo, k = f"{base}{k}", k + 1
        destino = rotina.caminho_do_script(self._caminho_rotina(), novo)
        os.makedirs(os.path.dirname(destino), exist_ok=True)
        shutil.copyfile(origem, destino)
        self.recarregar_lista()
        self.app.log_texto(f"✔ Copiado para “{novo}”.\n", "ok")

    def renomear(self) -> None:
        n = self._nome_selecionado()
        if n == "principal":
            messagebox.showinfo("Renomear", "O script “principal” é o arquivo gravacao.json do jogo; "
                                "duplique-o para ter outro nome.", parent=self.app.raiz)
            return
        novo = rotina.nome_valido(pedir_texto(self.app.raiz, self.t, "Renomear script", "Novo nome:", n) or "")
        if not novo or novo == n:
            return
        if novo in self.scripts():
            messagebox.showinfo("Renomear", f"Já existe um script “{novo}”.", parent=self.app.raiz)
            return
        origem = self._caminho_de(n)
        destino = rotina.caminho_do_script(self._caminho_rotina(), novo)
        if os.path.isfile(origem):
            os.replace(origem, destino)
        rotina.renomear_em(self._caminho_rotina(), n, novo)  # a rotina continua apontando para o script
        if os.path.abspath(self.g.gravacao) == os.path.abspath(origem):
            self.v_arq.set(destino)
        pr = self.app.paginas.get("rotinas")
        if pr is not None:
            pr.rot = rotina.ler(self._caminho_rotina())  # type: ignore[attr-defined]
            pr.recarregar()  # type: ignore[attr-defined]
        self.recarregar_lista()
        self.atualizar_info()

    def apagar(self) -> None:
        n = self._nome_selecionado()
        p = self._caminho_de(n)
        if not os.path.isfile(p):
            return
        usado = rotina.usa_script(self._caminho_rotina(), n)
        if not messagebox.askyesno("Apagar script", f"Apagar o script “{n}”?" + (
                "\nEle está na rotina; a rotina ficará com um item inválido." if usado else "")
                + "\nUma cópia fica em .bak.json.", parent=self.app.raiz):
            return
        copia_de_seguranca(p)
        try:
            os.remove(p)
        except OSError as e:
            self.app.log_texto(f"✖ Não consegui apagar: {e}\n", "erro")
        self.recarregar_lista()
        self.atualizar_info()

    def importar(self) -> None:
        """Traz gravações .json já feitas (de outra pasta ou jogo) para a lista deste jogo."""
        arqs = filedialog.askopenfilenames(
            parent=self.app.raiz, title="Importar gravação(ões)", filetypes=[("Gravação (.json)", "*.json")],
            initialdir=os.path.dirname(os.path.abspath(self.g.gravacao)) if self.g.gravacao else None)
        trazidos: list[str] = []
        recusados: list[str] = []
        for arq in arqs:
            if not eventos_da_gravacao(arq):
                recusados.append(os.path.basename(arq))
                continue
            base = rotina.nome_valido(os.path.splitext(os.path.basename(arq))[0]) or "script"
            nome, k = base, 2
            while nome in self.scripts():
                nome, k = f"{base}_{k}", k + 1
            destino = rotina.caminho_do_script(self._caminho_rotina(), nome)
            os.makedirs(os.path.dirname(destino), exist_ok=True)
            shutil.copyfile(arq, destino)
            trazidos.append(nome)
        if trazidos:
            self.v_arq.set(rotina.caminho_do_script(self._caminho_rotina(), trazidos[0]))
            self.app.log_texto("✔ Importado: " + ", ".join(trazidos) + ".\n", "ok")
        self.recarregar_lista()
        self.atualizar_info()
        if recusados:
            messagebox.showwarning("Importar gravação", "Não parecem gravações (sem eventos) e foram ignorados:\n\n"
                                   + "\n".join(recusados), parent=self.app.raiz)

    def _mostrar_vivo(self) -> None:
        if not self._vivo_aberto:
            self._vivo_aberto = True
            self.rod.pack(fill="x", pady=(10, 0))

    # ------------------------------------------------------------------ #
    def _mudou_vel(self, v: str) -> None:
        x = round(float(v) * 4) / 4
        self.lbl_vel.configure(text=f"{x:g}×")
        self.app.g.velocidade = x

    def _escolheu_rep(self) -> None:
        inv = {v: k for k, v in self._nomes_rep.items()}
        self.v_rep.set(inv.get(self.v_rep_txt.get(), "uma"))

    def _mudou_rep(self) -> None:
        n = self.v_rep.get() == "n"
        self.v_rep_txt.set(self._nomes_rep.get(self.v_rep.get(), "Uma vez"))
        self.sp_voltas.state(["!disabled"] if n else ["disabled"])
        if n:
            self.sp_voltas.pack(side="right", padx=(0, 8), before=self.cb_rep)
        else:
            self.sp_voltas.pack_forget()

    def atualizar_info(self) -> None:
        self.info.configure(text=resumo_gravacao(self.g.gravacao))
        self.verificar_ambiente()

    def verificar_ambiente(self) -> None:
        """Avisa se a tela/janela de hoje é diferente da da gravação."""
        ref = referencia_gravacao(self.g.gravacao)
        j = self.g.janela.strip()
        avisos = comparar_ambiente(ref, j, tamanho_da_tela(), tamanho_da_janela(j) if j else None)
        if avisos:
            self.lbl_amb.configure(text="⚠ Ambiente diferente da gravação: " + "; ".join(avisos)
                                   + ". Cliques por fração da janela se ajustam; regrave se algo ficar torto.")
            self.btn_amb.pack(side="left", padx=8)
            self._amb.grid()
        else:
            self.lbl_amb.configure(text="")
            self.btn_amb.pack_forget()
            self._amb.grid_remove()

    def usar_tamanho_atual(self) -> None:
        j = self.g.janela.strip()
        if atualizar_referencia(self.g.gravacao, tamanho_da_tela(), tamanho_da_janela(j) if j else None):
            self.app.log_texto("✔ A gravação agora usa o tamanho atual da tela/janela como referência.\n", "ok")
        self.verificar_ambiente()

    def editar(self) -> None:
        from .editor_gravacao import EditorGravacao
        import os
        if not os.path.isfile(self.g.gravacao):
            self.app.log_texto("⚠ Ainda não há gravação para editar. Grave primeiro.\n", "aviso")
            return
        EditorGravacao(self.app, self.g.gravacao, ao_salvar=self.atualizar_info)

    def ao_mostrar(self) -> None:
        self.cb_ancora.configure(values=[""] + listar_pngs(self.g.pasta))
        self.recarregar_lista()
        self.atualizar_info()

    # ------------------------------------------------------------------ #
    def gravar(self, perguntar: bool = True) -> None:
        """`perguntar=False` (atalho de teclado, com o jogo na frente): não abre janela, só guarda a cópia."""
        n = eventos_da_gravacao(self.g.gravacao)
        if n and not perguntar:
            copia_de_seguranca(self.g.gravacao)
        elif n:  # já tem gravação neste arquivo: confirma e guarda uma cópia antes de regravar por cima
            nome = self.g.gravacao.replace("\\", "/").rsplit("/", 1)[-1]
            if not messagebox.askyesno("Substituir gravação?", f"“{nome}” já tem {n} eventos.\n\n"
                                       "Gravar de novo substitui o conteúdo. Uma cópia fica em "
                                       f"{nome[:-5] if nome.endswith('.json') else nome}.bak.json.",
                                       parent=self.app.raiz):
                return
            copia_de_seguranca(self.g.gravacao)
        if not self.g.janela.strip():
            self.app.log_texto("⚠ Dica: defina a janela do jogo em Configurações para a gravação "
                               "acompanhar a janela quando ela mexer.\n", "aviso")
        self.app.rodar("gravar", comandos.gravar(self.g), minimizar=True,
                       ao_fim=lambda _c: (self.recarregar_lista(), self.atualizar_info()))

    def reproduzir(self) -> None:
        self.app.rodar("reproduzir", comandos.reproduzir(self.g), minimizar=True)

    def ao_estado(self, rodando: bool) -> None:
        for b in (self.btn_gravar, self.btn_repro, self.btn_editar, *self._btns_lista):
            b.state(["disabled"] if rodando else ["!disabled"])
        if rodando:
            self._mostrar_vivo()  # mostra o cronômetro e a visão ao vivo sozinho

    def ao_status(self, d: dict[str, Any]) -> None:
        if not d:
            self.painel.zerar()
            self._parar_cron()
            return
        self.painel.atualizar(d)
        g = d.get("gravando")
        if isinstance(g, dict):
            self._t0_cron = float(g.get("t0", 0)) or None
            linhas = [str(x) for x in g.get("recentes", [])]
            if linhas != self._linhas_cron:
                self._linhas_cron = linhas
                self.lista_cron.configure(state="normal")
                self.lista_cron.delete("1.0", "end")
                self.lista_cron.insert("end", "\n".join(linhas))
                self.lista_cron.see("end")
                self.lista_cron.configure(state="disabled")
            if self._tick_cron is None:
                self._tick()

    def _tick(self) -> None:
        import time
        if self._t0_cron is not None:
            t = max(0.0, time.time() - self._t0_cron)
            self.lbl_cron.configure(text=f"{int(t // 60):02d}:{t % 60:04.1f}")
        self._tick_cron = self.app.raiz.after(100, self._tick)

    def _parar_cron(self) -> None:
        if self._tick_cron is not None:
            try:
                self.app.raiz.after_cancel(self._tick_cron)
            except Exception:
                pass
            self._tick_cron = None
        self._t0_cron = None  # o último valor e a lista ficam na tela para conferir
