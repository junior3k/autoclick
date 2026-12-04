// Editor de gravação (janela por cima da página Gravar): tabela de eventos + operações da barra.
// A lista inteira vai e volta para o Rust a cada operação (edit_operar); o desfazer/refazer guarda cópias aqui.
import { api } from "./api.js";
import { h } from "./util.js";
import { confirmar, pedirNome } from "./dialogos.js";

const erroTexto = (e) => String(e?.message ?? e);
const numero = (t) => Number(String(t).trim().replace(",", "."));

function dialogoMarcador(botoes) {
  return new Promise((resolver) => {
    const d = h("dialog", { class: "ed-marcador", "aria-label": "Marcador de verificação" });
    const dados = { botao: botoes[0] ?? "", ate: "aparecer", timeout: "30", ao_estourar: "avisar" };
    const campo = (rotulo, el) => h("label", { class: "ed-campo" }, h("span", {}, rotulo), el);
    const sel = (k, valores) => h("select", { class: "campo", onchange: (e) => { dados[k] = e.target.value; } }, valores.map((v) => h("option", { value: v, selected: v === dados[k] }, v)));
    const fim = (v) => { d.close(); d.remove(); resolver(v); };
    d.append(h("h2", {}, "Marcador de verificação"),
      h("p", {}, "A reprodução espera aqui até a condição acontecer (o tempo gasto não atrapalha o ritmo do resto)."),
      h("datalist", { id: "ed-botoes" }, botoes.map((b) => h("option", { value: b }))),
      campo("Botão", h("input", { class: "campo", type: "text", list: "ed-botoes", value: dados.botao, spellcheck: false, oninput: (e) => { dados.botao = e.target.value; } })),
      campo("Esperar até", sel("ate", ["aparecer", "sumir"])),
      campo("Tempo máximo (s)", h("input", { class: "campo", type: "number", min: 1, max: 3600, value: dados.timeout, oninput: (e) => { dados.timeout = e.target.value; } })),
      campo("Se estourar", sel("ao_estourar", ["avisar", "parar", "pular"])),
      h("p", { class: "mudo" }, "avisar = alerta e segue · parar = encerra · pular = só segue"),
      h("div", { class: "fim" }, h("button", { class: "btn", type: "button", "data-cancelar": "", onclick: () => fim(null) }, "Cancelar"),
        h("button", { class: "btn pri", type: "button", onclick: () => fim({ botao: dados.botao.trim(), timeout: numero(dados.timeout), ate: dados.ate, ao_estourar: dados.ao_estourar }) }, "Inserir")));
    d.addEventListener("cancel", (e) => { e.preventDefault(); fim(null); });
    document.body.appendChild(d);
    d.showModal();
  });
}

function perguntarAoFechar() {
  return new Promise((resolver) => {
    const d = h("dialog", { "aria-label": "Editar gravação" });
    const fim = (v) => { d.close(); d.remove(); resolver(v); };
    d.append(h("h2", {}, "Editar gravação"), h("p", {}, "Salvar as alterações antes de fechar?"),
      h("div", { class: "fim" }, h("button", { class: "btn", type: "button", onclick: () => fim("cancelar") }, "Continuar editando"),
        h("button", { class: "btn perigo", type: "button", onclick: () => fim("descartar") }, "Descartar"),
        h("button", { class: "btn pri", type: "button", onclick: () => fim("salvar") }, "Salvar")));
    d.addEventListener("cancel", (e) => { e.preventDefault(); fim("cancelar"); });
    document.body.appendChild(d);
    d.showModal();
  });
}

/** Abre o editor do script `nome`. `aoSalvar()` roda depois de cada salvamento (para a lista atualizar). */
export async function abrirEditor(nome, aoSalvar) {
  const inicial = await api.editCarregar(nome);
  let eventos = inicial.eventos, vista = inicial, cauda = inicial.cauda;
  let salvo = JSON.stringify(eventos), caudaSalva = cauda;
  const passado = [], futuro = [];
  let sel = new Set(), ancora = null;

  const d = h("dialog", { class: "ed", "aria-label": `Editar ${nome}` });
  const aviso = h("div", { class: "ed-aviso", role: "status" });
  const tabela = h("div", { class: "ed-tabela", tabindex: 0, "aria-label": "Eventos da gravação" });
  const rodape = h("div", { class: "mudo ed-rodape" });
  const barra = h("div", { class: "ed-barra" });
  const bSalvar = h("button", { class: "btn pri", type: "button", onclick: () => salvar() }, "Salvar");
  const bFechar = h("button", { class: "btn", type: "button", onclick: () => fechar() }, "Fechar");
  const sujo = () => JSON.stringify(eventos) !== salvo || cauda !== caudaSalva;

  const botao = (texto, fn, { perigo = false, desligado = false } = {}) =>
    h("button", { class: `btn${perigo ? " risco" : ""}`, type: "button", disabled: desligado, onclick: () => fn().catch((e) => { aviso.textContent = erroTexto(e); }) }, texto);

  function desenhar() {
    barra.replaceChildren(
      botao("Desfazer", desfazer, { desligado: passado.length === 0 }), botao("Refazer", refazer, { desligado: futuro.length === 0 }),
      h("span", { class: "ed-sep" }),
      botao("Apagar", () => operar("apagar"), { perigo: true }), botao("Duplicar", () => operar("duplicar")),
      botao("Inserir espera…", espera), botao("Ajustar tempo…", ajustar), botao("Inserir marcador…", marcador),
      botao("Cortar antes", () => cortar("cortar_antes")), botao("Cortar depois", () => cortar("cortar_depois")), botao("Espera final…", esperaFinal));
    tabela.replaceChildren(h("table", {},
      h("thead", {}, h("tr", {}, h("th", { class: "num" }, "Tempo (s)"), h("th", {}, "Tipo"), h("th", {}, "Detalhes"))),
      h("tbody", {}, vista.linhas.map((l, i) => h("tr", { class: `${sel.has(i) ? "sel-linha " : ""}${l.classe}`, "aria-selected": sel.has(i), "data-i": i,
        onclick: (e) => escolher(i, e) }, h("td", { class: "num" }, l.t), h("td", {}, l.tipo), h("td", {}, l.det))))));
    tabela.querySelector(".sel-linha")?.scrollIntoView({ block: "nearest" });
    const avisos = vista.problemas;
    rodape.replaceChildren(
      `${eventos.length} evento(s) · duração ${vista.duracao.toFixed(1).replace(".", ",")} s` + (cauda ? `, mais espera final ${String(cauda).replace(".", ",")} s` : " (sem espera final)") + (sujo() ? "  ·  ● alterações não salvas" : ""),
      ...avisos.map((a) => h("div", { class: "ed-problema" }, `⚠ ${a}`)));
    bSalvar.disabled = !sujo();
  }

  function escolher(i, e) {
    if (e.shiftKey && ancora !== null) { const [a, b] = [Math.min(ancora, i), Math.max(ancora, i)]; sel = new Set(Array.from({ length: b - a + 1 }, (_, k) => a + k)); }
    else if (e.ctrlKey || e.metaKey) { sel.has(i) ? sel.delete(i) : sel.add(i); ancora = i; }
    else { sel = new Set([i]); ancora = i; }
    desenhar();
  }

  async function operar(op, params = {}, { historico = true } = {}) {
    aviso.textContent = "";
    const r = await api.editOperar(op, eventos, [...sel].sort((a, b) => a - b), params);
    if (historico) { passado.push(eventos); futuro.length = 0; if (passado.length > 100) passado.shift(); }
    eventos = r.eventos; vista = r; sel = new Set(r.selecao);
    if (r.aviso) aviso.textContent = `⚠ ${r.aviso}`;
    desenhar();
  }
  async function trocar(de, para) {
    if (!de.length) return;
    para.push(eventos); eventos = de.pop();
    sel = new Set(); vista = await api.editOperar("ver", eventos, [], {});
    desenhar();
  }
  const desfazer = () => trocar(passado, futuro);
  const refazer = () => trocar(futuro, passado);

  async function pedirNumero(titulo, texto, valor) {
    const t = await pedirNome(titulo, texto, String(valor), { ok: "OK" });
    if (t === null) return null;
    const n = numero(t);
    if (!Number.isFinite(n)) throw new Error("Digite um número (ex.: 2,5).");
    return n;
  }
  const primeiro = () => Math.min(...sel);
  async function espera() {
    if (sel.size === 0) throw new Error("Selecione o evento ANTES do qual a espera entra.");
    const v = await pedirNumero("Inserir espera", "Segundos de espera a inserir antes do evento selecionado (negativo encurta a pausa):", 2);
    if (v !== null) await operar("espera", { valor: v });
  }
  async function ajustar() {
    if (sel.size === 0) throw new Error("Selecione o evento a ajustar.");
    const i = primeiro();
    const v = await pedirNumero("Ajustar tempo", `Novo instante do evento ${i + 1} (segundos desde o início):`, String(vista.linhas[i].t).replace(/\.?0+$/, "") || "0");
    if (v !== null) await operar("ajustar", { valor: v });
  }
  async function marcador() {
    const r = await dialogoMarcador(inicial.botoes);
    if (r) await operar("marcador", r);
  }
  async function esperaFinal() {
    const v = await pedirNumero("Espera final", "Segundos que a reprodução espera DEPOIS da última ação antes de recomeçar o loop (ex.: se o jogo só termina 3 min depois do último clique):", cauda);
    if (v !== null) { cauda = Math.round(Math.max(0, v) * 1000) / 1000; desenhar(); }
  }
  async function cortar(op) {
    if (sel.size === 0) throw new Error("Selecione um evento.");
    const antes = op === "cortar_antes";
    const n = antes ? primeiro() : eventos.length - 1 - Math.max(...sel);
    if (n <= 0) throw new Error(antes ? "Selecione um evento que não seja o primeiro." : "Selecione um evento que não seja o último.");
    if (await confirmar("Cortar", `Apagar os ${n} evento(s) ${antes ? "antes" : "depois"} do selecionado?`, { ok: "Apagar", perigo: true })) await operar(op);
  }

  async function salvar() {
    if (!sujo()) return true;
    try {
      const r = await api.editSalvar(nome, eventos, cauda);
      salvo = JSON.stringify(eventos); caudaSalva = cauda;
      document.dispatchEvent(new CustomEvent("ac:log", { detail: `Gravação salva em ${r.caminho}${r.bak ? ` (original guardado em ${r.bak})` : ""}` }));
      aviso.textContent = "";
      desenhar();
      aoSalvar?.();
      return true;
    } catch (e) { aviso.textContent = `Não consegui salvar: ${erroTexto(e)}`; return false; }
  }
  async function fechar() {
    if (sujo()) {
      const r = await perguntarAoFechar();
      if (r === "cancelar" || (r === "salvar" && !(await salvar()))) return;
    }
    d.close();
  }

  d.addEventListener("cancel", (e) => { e.preventDefault(); fechar(); });
  const teclas = (e) => {
    if (document.querySelectorAll("dialog[open]").length !== 1) return; // há outra janela (nome, marcador…) por cima
    const emCampo = e.target instanceof HTMLInputElement || e.target instanceof HTMLSelectElement;
    if ((e.ctrlKey || e.metaKey) && e.key === "z") { e.preventDefault(); desfazer(); }
    else if ((e.ctrlKey || e.metaKey) && e.key === "y") { e.preventDefault(); refazer(); }
    else if ((e.ctrlKey || e.metaKey) && e.key === "s") { e.preventDefault(); salvar(); }
    else if (e.key === "Delete" && !emCampo && sel.size) { e.preventDefault(); operar("apagar").catch((x) => { aviso.textContent = erroTexto(x); }); }
  };
  // no document: depois de redesenhar a barra o foco volta para o <body>, que não é filho da janela
  document.addEventListener("keydown", teclas);
  d.addEventListener("close", () => { document.removeEventListener("keydown", teclas); d.remove(); });
  d.append(h("h2", {}, `Editar “${nome}”`), h("div", { class: "mudo" }, "Ctrl+Z desfaz · Ctrl+Y refaz · Ctrl+S salva · Shift/Ctrl marcam vários · Delete apaga"),
    barra, tabela, aviso, h("div", { class: "ed-fim" }, rodape, bFechar, bSalvar));
  document.body.appendChild(d);
  desenhar();
  d.showModal();
}
