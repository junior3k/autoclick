import { api } from "../api.js";
import { aplicarConfig, configAtual } from "../config.js";
import { h } from "../util.js";

let raiz;
let todas = {};

// Cada controle grava na hora (não há botão "Salvar"). Se o app recusar o valor, mostra o motivo e volta ao anterior.
async function gravar(chave, valor, erroEl) {
  try {
    todas = await api.configDefinir(chave, valor);
    aplicarConfig(todas);
    erroEl.textContent = "";
    return true;
  } catch (e) {
    erroEl.textContent = String(e?.message ?? e);
    return false;
  }
}

function linha(titulo, ajuda, controle, erroEl) {
  return h("div", { class: "cartao acao-config" },
    h("div", { class: "ajuda" }, h("b", {}, titulo), h("div", { class: "mudo" }, ajuda), erroEl),
    controle);
}

function opcao(titulo, ajuda, chave, valores, atual) {
  const erro = h("div", { class: "erro-campo" });
  return linha(titulo, ajuda,
    h("div", { class: "seg", role: "radiogroup", "aria-label": titulo },
      valores.map(([v, t]) => h("button", { class: v === atual ? "on" : "", role: "radio", "aria-checked": v === atual,
        onclick: async () => { if (await gravar(chave, v, erro)) desenhar(); } }, t))), erro);
}

function interruptor(titulo, ajuda, chave, atual) {
  const erro = h("div", { class: "erro-campo" });
  return linha(titulo, ajuda,
    h("label", { class: "chave" },
      h("input", { type: "checkbox", checked: atual, "aria-label": titulo,
        onchange: async (e) => { if (!(await gravar(chave, e.target.checked, erro))) e.target.checked = !e.target.checked; } }),
      h("span", { class: "trilho" })), erro);
}

function numero(titulo, ajuda, chave, atual, { min, max, passo, unidade, inteiro }) {
  const erro = h("div", { class: "erro-campo" });
  const campo = h("input", { class: "campo", type: "number", min, max, step: passo, value: atual, "aria-label": titulo,
    onchange: async (e) => {
      const v = inteiro ? Math.round(parseFloat(e.target.value)) : parseFloat(e.target.value);
      if (!Number.isFinite(v)) { e.target.value = atual; return; }
      if (!(await gravar(chave, v, erro))) e.target.value = atual; else atual = v;
    } });
  return linha(titulo, ajuda, h("div", { class: "unid" }, campo, unidade && h("span", { class: "mudo" }, unidade)), erro);
}

function texto(titulo, ajuda, chave, atual, dica) {
  const erro = h("div", { class: "erro-campo" });
  const campo = h("input", { class: "campo largo", type: "text", value: atual, placeholder: dica, "aria-label": titulo, spellcheck: false,
    onchange: async (e) => { if (!(await gravar(chave, e.target.value.trim(), erro))) e.target.value = atual; else atual = e.target.value.trim(); } });
  return linha(titulo, ajuda, campo, erro);
}

function desenhar() {
  const c = { ...todas, ...configAtual() };
  const nu = (k, p) => (typeof c[k] === "number" ? c[k] : p);
  const bo = (k, p) => (typeof c[k] === "boolean" ? c[k] : p);
  raiz.replaceChildren(h("div", { class: "pg" },
    h("h1", {}, "Configurações"),

    h("div", { class: "mudo titulo-lista" }, "Jogo"),
    texto("Janela do jogo", "Parte do título basta (ex.: Roblox). Gravar e reproduzir só mexem nessa janela.", "janela", typeof c.janela === "string" ? c.janela : "", "Roblox"),
    interruptor("Conferir a janela antes de clicar", "Traz a janela do jogo para a frente e só clica se ela estiver ativa. Recomendado.", "checar_janela", bo("checar_janela", true)),

    h("div", { class: "mudo titulo-lista" }, "Gravação"),
    numero("Contagem antes de gravar", "Tempo para você ir até o jogo. Na reprodução e nas rotinas também.", "atraso", nu("atraso", 3), { min: 0, max: 60, passo: 1, unidade: "s", inteiro: true }),
    interruptor("Gravar o teclado", "Registra também as teclas apertadas, não só o mouse.", "teclado", bo("teclado", true)),

    h("div", { class: "mudo titulo-lista" }, "Reprodução"),
    numero("Velocidade", "1 = igual à gravação; 2 = o dobro; 0,5 = metade.", "velocidade", nu("velocidade", 1), { min: 0.1, max: 5, passo: 0.1, unidade: "×" }),
    numero("Pausa entre voltas", "Espera entre uma volta e outra no modo repetir.", "pausa_loop", nu("pausa_loop", 1), { min: 0, max: 3600, passo: 0.5, unidade: "s" }),

    h("div", { class: "mudo titulo-lista" }, "Aparência"),
    opcao("Tema", "Cores da janela.", "tema", [["escuro", "Escuro"], ["claro", "Claro"]], c.tema === "claro" ? "claro" : "escuro"),
    opcao("Coordenadas do mouse", "Mostra a posição do mouse em tempo real, útil para conferir onde vai um clique.",
      "coordenadas", [["topo", "Topo"], ["rodape", "Rodapé"], ["oculto", "Não mostrar"]], ["rodape", "oculto"].includes(c.coordenadas) ? c.coordenadas : "topo")));
}

export async function montar(area) {
  raiz = area;
  todas = await api.config();
  aplicarConfig(todas);
  desenhar();
}
