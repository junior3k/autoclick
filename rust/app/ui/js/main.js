import { mostrarNovidades } from "./novidades.js";
import { api } from "./api.js";
import { estado, aoMudar, aplicar, formatarContagem } from "./estado.js";
import { aplicarConfig, ligarMouse } from "./config.js";
import { h } from "./util.js";

const PAGINAS = {
  gravar: { titulo: "Gravar", modulo: () => import("./paginas/gravar.js") },
  rotinas: { titulo: "Rotinas", modulo: () => import("./paginas/rotinas.js") },
  automatico: { titulo: "Automático", modulo: () => import("./paginas/automatico.js") },
  jogos: { titulo: "Jogos", modulo: () => import("./paginas/jogos.js") },
  botoes: { titulo: "Botões", modulo: () => import("./paginas/botoes.js") },
  historico: { titulo: "Histórico", modulo: () => import("./paginas/historico.js") },
  config: { titulo: "Configurações", modulo: () => import("./paginas/config.js") },
  ajuda: { titulo: "Ajuda", modulo: () => import("./paginas/ajuda.js") },
};
const NOMES_ESTADO = { parado: "Parado", gravando: "Gravando", reproduzindo: "Reproduzindo", pausado: "Pausado" };

const q = (s) => document.querySelector(s);

let atalhosTopo = { pausar: "F8", parar: "F9" };

// O seletor do topo lista os jogos e troca o jogo em uso (só com o programa parado).
async function pintarJogo() {
  try {
    const d = await api.jogosListar();
    q("#jogo").replaceChildren(...d.jogos.map((j) => h("option", { value: j.slug, selected: j.slug === d.atual }, `Jogo: ${j.nome}`)));
    q("#jogo").value = d.atual;
  } catch { /* fica como estava */ }
}

function topo(atalhos) {
  atalhosTopo = atalhos;
  pintarJogo();
  q("#jogo").onchange = async (e) => {
    try { await api.jogosUsar(e.target.value); } catch (x) { logLocal(`⚠ ${String(x?.message ?? x)}`); }
    pintarJogo();
  };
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

function pintarResumo() {
  const ultima = estado.log[estado.log.length - 1];
  const barra = q("#console-resumo");
  const falta = estado.espera === null ? 0 : (estado.espera - Date.now()) / 1000;
  if (estado.espera !== null && falta <= 0) estado.espera = null;
  barra.replaceChildren(
    ...(estado.espera !== null ? [h("b", {}, "Esperando "), h("span", { class: "contagem" }, formatarContagem(falta))]
      : ultima ? [h("b", {}, `[${ultima.hora}]`), ` ${ultima.texto}`] : ["Pronto."]));
}

function pintarConsole() {
  pintarResumo();
  q("#console-log").textContent = estado.log.map((l) => `[${l.hora}] ${l.texto}`).join("\n") || "Pronto.";
  q("#console-log").scrollTop = 1e9;
}

// A página ativa só muda por clique explícito no menu lateral (nunca por troca de jogo, evento do motor ou recarga de dados).
let paginaAtual = null;
let navSeq = 0;
let desmontarAtual = null;
function lembrarPagina(id) { try { sessionStorage.setItem("pagina", id); } catch { /* sem armazenamento */ } }
function paginaSalva() { try { return sessionStorage.getItem("pagina"); } catch { return null; } }

async function ir(id) {
  if (!PAGINAS[id]) id = "gravar";
  const seq = ++navSeq;
  if (typeof desmontarAtual === "function") {
    try { desmontarAtual(); } catch { /* ignora */ }
    desmontarAtual = null;
  }
  paginaAtual = id;
  lembrarPagina(id);
  const p = PAGINAS[id];
  document.querySelectorAll(".nav").forEach((b) => {
    const ativo = b.dataset.p === id;
    b.classList.toggle("ativo", ativo);
    if (ativo) b.setAttribute("aria-current", "page"); else b.removeAttribute("aria-current");
  });
  const area = q("#pagina");
  if (p.modulo) {
    const mod = await p.modulo();
    if (seq !== navSeq) return;
    const desmontar = await mod.montar(area, () => seq !== navSeq);
    if (seq !== navSeq) {
      if (typeof desmontar === "function") try { desmontar(); } catch { /* ignora */ }
      return;
    }
    if (typeof desmontar === "function") desmontarAtual = desmontar;
  } else area.replaceChildren(h("div", { class: "pg", style: "padding:28px 32px" },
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
  await api.aoEvento((ev) => {
    aplicar(ev);
    if (ev.tipo === "jogo") { pintarJogo(); // só atualiza o seletor e avisa quem escuta; a página ativa não muda
      window.dispatchEvent(new CustomEvent("jogo")); }
  });
  document.addEventListener("ac:log", (e) => logLocal(e.detail));
  // Menu lateral: clique de mouse dentro do botão vale (mesmo que o WebView não entregue o "apertar" logo depois do seletor
  // de jogo); só é ignorado o clique que chega colado na troca do jogo ou fora do botão (sobra do seletor).
  let seletorTocado = 0;
  for (const ev of ["change", "input"]) q("#jogo").addEventListener(ev, () => { seletorTocado = Date.now(); }, true);
  document.querySelectorAll(".nav").forEach((b) => {
    b.addEventListener("click", (ev) => {
      const r = b.getBoundingClientRect();
      const dentro = ev.detail === 0 || (ev.clientX >= r.left && ev.clientX <= r.right && ev.clientY >= r.top && ev.clientY <= r.bottom);
      if (!dentro || Date.now() - seletorTocado < 400) { logLocal(`ℹ Ignorei um clique perdido no menu (${b.dataset.p}); a página não mudou.`); return; }
      history.replaceState(null, "", `#${b.dataset.p}`); ir(b.dataset.p);
    });
  });
  q("#console-barra").onclick = () => {
    const c = q("#console");
    c.classList.toggle("aberto");
    q("#console-barra").setAttribute("aria-expanded", c.classList.contains("aberto"));
  };
  q("#console-limpar").onclick = () => { estado.log.length = 0; aplicar({ tipo: "nada" }); };
  q("#console-copiar").onclick = () => navigator.clipboard?.writeText(q("#console-log").textContent);
  pintarEstado(); pintarConsole();
  setInterval(() => { if (estado.espera !== null) pintarResumo(); }, 250); // contagem regressiva da espera
  await ir(location.hash.slice(1) || paginaSalva() || "gravar");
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
