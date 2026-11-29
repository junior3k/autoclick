import { api } from "../api.js";
import { aplicarConfig, configAtual } from "../config.js";
import { h } from "../util.js";

// Opção = grupo de botões lado a lado; escolher grava na hora (não há botão "Salvar").
function opcao(titulo, ajuda, chave, valores, atual) {
  return h("section", { class: "cartao acao-config" },
    h("div", { class: "ajuda" }, h("b", {}, titulo), h("div", { class: "mudo" }, ajuda)),
    h("div", { class: "seg", role: "radiogroup", "aria-label": titulo },
      valores.map(([v, t]) => h("button", { class: v === atual ? "on" : "", role: "radio", "aria-checked": v === atual,
        onclick: async () => { aplicarConfig(await api.configDefinir(chave, v)); desenhar(); } }, t))));
}

let raiz;
function desenhar() {
  const c = configAtual();
  raiz.replaceChildren(h("div", { class: "pg" },
    h("h1", {}, "Configurações"),
    h("div", { class: "mudo titulo-lista" }, "Aparência"),
    opcao("Tema", "Cores da janela.", "tema", [["escuro", "Escuro"], ["claro", "Claro"]], c.tema === "claro" ? "claro" : "escuro"),
    opcao("Coordenadas do mouse", "Mostra a posição do mouse em tempo real, útil para conferir onde vai um clique.",
      "coordenadas", [["topo", "Topo"], ["rodape", "Rodapé"], ["oculto", "Não mostrar"]], ["rodape", "oculto"].includes(c.coordenadas) ? c.coordenadas : "topo")));
}

export async function montar(area) {
  raiz = area;
  aplicarConfig(await api.config());
  desenhar();
}
