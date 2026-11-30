// Janela "O que mudou": aparece uma vez, na primeira abertura depois de uma atualização.
import { h } from "./util.js";

export function linhasDeNotas(notas) {
  return String(notas || "").split("\n").map((l) => l.replace(/^\s*[-*•]\s*/, "").trim()).filter(Boolean);
}

export function mostrarNovidades(info) {
  const itens = linhasDeNotas(info.notas);
  const fechar = () => fundo.remove();
  const fundo = h("div", { class: "modal-fundo", role: "dialog", "aria-modal": "true", onclick: (e) => { if (e.target === fundo) fechar(); } },
    h("div", { class: "modal" },
      h("h2", {}, `O que mudou na versão ${info.versao}`),
      itens.length ? h("ul", {}, itens.map((t) => h("li", {}, t))) : h("p", { class: "mudo" }, "Sem notas para esta versão."),
      h("div", { class: "modal-fim" }, h("button", { class: "btn", onclick: fechar }, "Entendi"))));
  document.body.append(fundo);
  fundo.querySelector("button").focus();
  addEventListener("keydown", function esc(e) { if (e.key === "Escape") { fechar(); removeEventListener("keydown", esc); } });
}
