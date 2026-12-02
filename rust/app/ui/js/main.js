import { mostrarNovidades } from "./novidades.js";
import { api } from "./api.js";
import { estado, aoMudar, aplicar } from "./estado.js";
import { aplicarConfig, ligarMouse } from "./config.js";
import { h } from "./util.js";

const PAGINAS = {
  gravar: { titulo: "Gravar", modulo: () => import("./paginas/gravar.js") },
  rotinas: { titulo: "Rotinas", modulo: () => import("./paginas/rotinas.js") },
  automatico: { titulo: "Automático", modulo: () => import("./paginas/automatico.js") },
  botoes: { titulo: "Botões", modulo: () => import("./paginas/botoes.js") },
  historico: { titulo: "Histórico", modulo: () => import("./paginas/historico.js") },
  config: { titulo: "Configurações", modulo: () => import("./paginas/config.js") },
  ajuda: { titulo: "Ajuda", modulo: () => import("./paginas/ajuda.js") },
};
const NOMES_ESTADO = { parado: "Parado", gravando: "Gravando", reproduzindo: "Reproduzindo", pausado: "Pausado" };

const q = (s) => document.querySelector(s);

let atalhosTopo = { pausar: "F8", parar: "F9" };

function topo(atalhos) {
  atalhosTopo = atalhos;
  const jogo = q("#jogo");
  api.jogo().then((j) => { jogo.replaceChildren(h("option", {}, `Jogo: ${j.nome}`)); });
  q("#pausar").textContent = `Pausar · ${atalhos.pausar}`;
  q("#parar").textContent = `Parar · ${atalhos.parar}`;
  q("#pausar").onclick = () => api.pausar();
  q("#parar").onclick = () => api.parar();
}

function pintarEstado() {
  const e = q("#estado");
  e.dataset.e = estado.atual;
  q("#estado-texto").textContent = NOMES_ESTADO[estado.atual] ?? estado.atual;
  const pausado = estado.atual === "pausado";
  q("#pausar").hidden = estado.atual !== "reproduzindo" && !pausado;
  q("#parar").hidden = estado.atual === "parado";
  q("#pausar").textContent = `${pausado ? "Continuar" : "Pausar"} · ${atalhosTopo.pausar}`;
}

function pintarConsole() {
  const ultima = estado.log[estado.log.length - 1];
  const barra = q("#console-resumo");
  barra.replaceChildren(
    ...(ultima ? [h("b", {}, `[${ultima.hora}]`), ` ${ultima.texto}`] : ["Pronto."]));
  q("#console-log").textContent = estado.log.map((l) => `[${l.hora}] ${l.texto}`).join("\n") || "Pronto.";
  q("#console-log").scrollTop = 1e9;
}

async function ir(id) {
  const p = PAGINAS[id] ?? PAGINAS.gravar;
  document.querySelectorAll(".nav").forEach((b) => {
    const ativo = b.dataset.p === id;
    b.classList.toggle("ativo", ativo);
    if (ativo) b.setAttribute("aria-current", "page"); else b.removeAttribute("aria-current");
  });
  const area = q("#pagina");
  if (p.modulo) await (await p.modulo()).montar(area);
  else area.replaceChildren(h("div", { class: "pg", style: "padding:28px 32px" },
    h("h1", { style: "margin:0 0 8px;font-size:22px;font-weight:600" }, p.titulo),
    h("div", { class: "mudo" }, "Esta página chega numa próxima parte da migração.")));
}

function logLocal(texto) {
  const d = new Date();
  aplicar({ tipo: "log", hora: d.toTimeString().slice(0, 8), texto });
}

async function iniciar() {
  const atalhos = await api.atalhos();
  topo(atalhos);
  ligarMouse();
  api.versao().then((v) => { q("#versao").textContent = `v${v}`; });
  aplicarConfig(await api.config());
  // Trocou o atalho em Configurações: a barra de cima passa a mostrar a tecla nova.
  window.addEventListener("config", async () => { atalhosTopo = await api.atalhos(); q("#parar").textContent = `Parar · ${atalhosTopo.parar}`; pintarEstado(); });
  aoMudar(() => { pintarEstado(); pintarConsole(); });
  await api.aoEvento(aplicar);
  document.addEventListener("ac:log", (e) => logLocal(e.detail));
  document.querySelectorAll(".nav").forEach((b) => b.addEventListener("click", () => { location.hash = b.dataset.p; }));
  addEventListener("hashchange", () => ir(location.hash.slice(1)));
  q("#console-barra").onclick = () => {
    const c = q("#console");
    c.classList.toggle("aberto");
    q("#console-barra").setAttribute("aria-expanded", c.classList.contains("aberto"));
  };
  q("#console-limpar").onclick = () => { estado.log.length = 0; aplicar({ tipo: "nada" }); };
  q("#console-copiar").onclick = () => navigator.clipboard?.writeText(q("#console-log").textContent);
  pintarEstado(); pintarConsole();
  await ir(location.hash.slice(1) || "gravar");
  document.documentElement.dataset.pronto = "1";
  // Avisa a versão antiga (se foi ela que nos abriu) e mostra "O que mudou" uma única vez.
  api.pronto().catch(() => {});
  api.novidades().then((n) => { if (n) mostrarNovidades(n); }).catch(() => {});
  // Procura atualização em segundo plano; só avisa no console, nunca instala sozinho.
  if ((await api.config()).atualizar_ao_abrir !== false) {
    api.atualizacaoVerificar().then((o) => { if (o.nova) logLocal(`⬆ Versão ${o.versao} disponível (Configurações › Manutenção).`); }).catch(() => {});
  }
}
iniciar();

// É um aplicativo, não uma página: sem o menu do navegador (Voltar, Atualizar, Imprimir…) nem seus atalhos.
// Campos de texto mantêm o menu para copiar e colar.
document.addEventListener("contextmenu", (e) => {
  if (!e.target.closest("input, textarea, [contenteditable]")) e.preventDefault();
});
document.addEventListener("keydown", (e) => {
  const ctrl = e.ctrlKey || e.metaKey;
  if (e.key === "F5" || (ctrl && ["r", "p", "s", "u", "f", "g"].includes(e.key.toLowerCase())) || (e.altKey && (e.key === "ArrowLeft" || e.key === "ArrowRight"))) {
    e.preventDefault();
  }
});
