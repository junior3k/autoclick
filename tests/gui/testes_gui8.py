"""GUI 0.15: página Gravar enxuta (gravar/reproduzir à vista, lista de scripts, mais opções recolhidas)."""
import sys as _s0
for _f in (_s0.stdout, _s0.stderr):
    try: _f.reconfigure(encoding="utf-8", errors="replace")
    except Exception: pass
import sys, os, time, json, shutil, tempfile
RAIZ = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
sys.path.insert(0, RAIZ)
ROOT = os.path.dirname(os.path.abspath(__file__))
tmp = tempfile.mkdtemp(); shutil.copytree(f"{ROOT}/proj", f"{tmp}/p"); os.chdir(f"{tmp}/p")
os.environ["AUTOCLICK_SEM_OCR"] = "1"
import tkinter.messagebox as MB
from tkinter import filedialog
from autoclick import rotina
from autoclick.interface import pag_gravacao as PG
from autoclick.interface.app import App
from autoclick.interface.dados import Geral
ok = 0
def check(n, c, extra=""):
    global ok
    print(("  OK   " if c else "  FALHOU ") + n + (f"  {extra}" if extra and not c else ""))
    if not c: sys.exit(1)
    ok += 1

print("1) rotina: usa_script e renomear_em")
rj = os.path.join(tmp, "r.json")
rotina.salvar(rj, {"itens": [{"tipo": "script", "script": "coleta", "vezes": 1},
                             {"tipo": "esperar", "segundos": 5, "durante": ["loja"]}],
                   "intervalos": [{"script": "loja", "a_cada": 900, "ativo": True}], "voltas": 0})
check("usa_script acha na sequência, em durante e em intervalo", rotina.usa_script(rj, "coleta") and rotina.usa_script(rj, "loja") and not rotina.usa_script(rj, "x"))
check("renomear_em troca nos três lugares", rotina.renomear_em(rj, "loja", "mercado"))
r = rotina.ler(rj)
check("…e grava", r["itens"][1]["durante"] == ["mercado"] and r["intervalos"][0]["script"] == "mercado" and r["itens"][0]["script"] == "coleta")
check("nome que não existe: nada muda", not rotina.renomear_em(rj, "zzz", "yyy"))

print("2) Página")
app = App(Geral(), os.getcwd()); r_ = app.raiz
def bombear(s=0.3):
    t0 = time.time()
    while time.time() - t0 < s: r_.update(); time.sleep(0.02)
bombear(); app.ir("gravar"); bombear(0.2)
pg = app.paginas["gravar"]
check("Gravar e Reproduzir à vista", pg.btn_gravar.winfo_ismapped() and pg.btn_repro.winfo_ismapped())
pg.v_rep.set("n"); bombear(0.1)
check("repetir N vezes mostra o campo de voltas", pg.sp_voltas.winfo_ismapped() and pg.v_rep_txt.get() == "Repetir N vezes")
pg.cb_rep.set("Em loop"); pg._escolheu_rep(); bombear(0.1)
check("escolher no menu muda a repetição e esconde as voltas", pg.v_rep.get() == "loop" and not pg.sp_voltas.winfo_ismapped())
check("só o essencial na página: o painel ao vivo está escondido", not pg.rod.winfo_ismapped())
check("as opções raras estão na aba Gravação de Configurações", hasattr(pg, "esc_vel") and pg.esc_vel.winfo_toplevel() is app.raiz
      and app.paginas["config"].ABAS[1][0] == "gravacao")
check("o menu do cartão lista os scripts e “+ Novo script…”", list(pg.cb_script.cget("values")) == ["principal", "+ Novo script…"] and pg.v_script.get() == "principal")
check("o botão Reproduzir é azul (Accent) e o Gravar vermelho", str(pg.btn_repro.cget("style")) == "Big.Accent.TButton" and str(pg.btn_gravar.cget("style")) == "Big.Danger.TButton")
check("meta dos scripts no formato do canvas (N eventos · tempo)", "3 eventos · 6 s" == pg._meta(app.g.gravacao))
check("sem aviso de ambiente, a faixa de aviso não ocupa espaço", not pg._amb.winfo_ismapped())
check("lista mostra o script principal como o de gravar", list(pg._linhas) == ["principal"] and pg.nome_atual() == "principal")
check("o cartão diz onde vai gravar", pg.lbl_alvo.cget("text") == "Gravando em: principal" and "3 eventos" in pg.info.cget("text"))

print("3) Scripts")
MB.askyesno = lambda *a, **k: True; MB.showinfo = lambda *a, **k: None
base = os.path.dirname(os.path.abspath(app.g.gravacao))
PG.pedir_texto = lambda *a, **k: "coleta"
pg.v_script.set("+ Novo script…"); PG.pedir_texto = lambda *a, **k: "coleta"; pg._escolheu_script()
check("novo script (pelo menu do cartão): vira o alvo, aparece na lista (ainda sem gravação)", pg.nome_atual() == "coleta"
      and "coleta" in pg._linhas and app.g.gravacao.replace("\\", "/").endswith("gravacoes/coleta.json"))
check("…e a linha diz que ainda não tem gravação", pg.info.cget("text") == "ainda sem gravação")
shutil.copyfile(os.path.join(base, "gravacao.json"), app.g.gravacao)
pg.recarregar_lista()
pg._escolher("principal"); bombear(0.1)
check("clicar num script o escolhe para gravar/reproduzir", pg.nome_atual() == "principal" and app.g.gravacao.endswith("gravacao.json"))
pg._escolher("coleta"); bombear(0.1); pg.duplicar()
check("duplicar cria coleta_copia", "coleta_copia" in pg.scripts() and os.path.isfile(pg.scripts()["coleta_copia"]))
PG.pedir_texto = lambda *a, **k: "loja"
pg._escolher("coleta_copia"); bombear(0.1); pg.renomear()
check("renomear move o arquivo", "loja" in pg.scripts() and "coleta_copia" not in pg.scripts())
rotina.salvar(os.path.join(base, "rotina.json"), {"itens": [{"tipo": "script", "script": "loja", "vezes": 1}], "intervalos": [], "voltas": 0})
PG.pedir_texto = lambda *a, **k: "mercado"
pg._escolher("loja"); bombear(0.1); pg.renomear()
check("renomear atualiza a rotina que usa o script", rotina.ler(os.path.join(base, "rotina.json"))["itens"][0]["script"] == "mercado")
PG.pedir_texto = lambda *a, **k: "x"
pg._escolher("principal"); bombear(0.1); pg.renomear()
check("o script “principal” não se renomeia", "principal" in pg.scripts() and "x" not in pg.scripts())
pg._escolher("mercado"); bombear(0.1); caminho = pg.scripts()["mercado"]; pg.apagar()
check("apagar remove, mas deixa .bak.json", not os.path.exists(caminho) and os.path.exists(caminho.replace(".json", ".bak.json")) and "mercado" not in pg.scripts())
check("o .bak.json não aparece na lista", not any(n.endswith(".bak") for n in pg.scripts()))
fora = os.path.join(tmp, "fora.json"); shutil.copyfile(os.path.join(base, "gravacao.json"), fora)
vazio = os.path.join(tmp, "vazio.json"); json.dump({"eventos": []}, open(vazio, "w"))
avisos = []; MB.showwarning = lambda *a, **k: avisos.append(a)
filedialog.askopenfilenames = lambda *a, **k: (fora, vazio)
pg.importar()
check("importar copia para a lista, escolhe o novo e recusa o vazio", "fora" in pg.scripts() and pg.nome_atual() == "fora" and len(avisos) == 1 and "vazio.json" in avisos[0][1])

print("4) Durante a execução")
pg.ao_estado(True); bombear(0.1)
check("botões travam e o painel ao vivo abre sozinho", "disabled" in pg.btn_gravar.state() and "disabled" in pg.btn_editar.state() and pg.rod.winfo_ismapped())
pg.ao_estado(False); bombear(0.1)
check("ao terminar, destrava", "disabled" not in pg.btn_gravar.state())
print(f"\n{ok} verificações passaram (GUI 0.15).")
