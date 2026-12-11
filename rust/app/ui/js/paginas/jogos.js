// Página Jogos: escolher/criar/apagar jogo, reconhecer o jogo e estatísticas. (As ferramentas ficam em Configurações › Jogos.)
// Layout simples é o padrão; o botão do topo alterna para o completo (acrescenta "Reconhecer o jogo").
import { api } from "../api.js";
import { aoMudar, aoTerminar, estado } from "../estado.js";
import { h } from "../util.js";
import { confirmar, pedirNome } from "../dialogos.js";

let raiz;
let abortadaAtual = () => false; // a página já foi trocada: respostas atrasadas não podem redesenhar por cima da página nova
let dados = { atual: "geral", nome_atual: "", jogos: [], detectar_jogo: false };
let sel = "geral";
let stats = { linhas: [], top: [] };
let layout = lembrar("layout") === "completo" ? "completo" : "simples";
let msg = { texto: "", erro: false };
let ocupado = false;
let desligar = () => {};

function lembrar(k, v) {
  try {
    if (v === undefined) return localStorage.getItem("jogos_" + k);
    localStorage.setItem("jogos_" + k, v);
  } catch { /* sem armazenamento: só não lembra */ }
  return null;
}

const parado = () => estado.atual === "parado";
const erroTexto = (e) => String(e?.message ?? e);
const hms = (s) => {
  s = Math.max(0, Math.round(s || 0));
  return s >= 3600 ? `${Math.floor(s / 3600)} h ${String(Math.floor(s / 60) % 60).padStart(2, "0")} min` : s >= 60 ? `${Math.floor(s / 60)} min` : `${s} s`;
};

function dizer(texto, erro = false) { msg = { texto, erro }; pintarMsg(); }
const caixaMsg = h("div", { class: "jg-msg", role: "status" });
function pintarMsg() { caixaMsg.textContent = msg.texto; caixaMsg.classList.toggle("erro", msg.erro); }

async function fazer(promessa, ok) {
  if (ocupado) return;
  ocupado = true;
  try {
    const r = await promessa();
    if (ok) ok(r);
  } catch (e) { dizer(erroTexto(e), true); }
  ocupado = false;
}

async function carregar() {
  dados = await api.jogosListar();
  if (!dados.jogos.some((j) => j.slug === sel)) sel = dados.atual;
  stats = await api.jogosEstatisticas();
}

const escolhido = () => dados.jogos.find((j) => j.slug === sel) ?? dados.jogos[0];

// ---------------------------------------------------------------- aba Jogos
function cartaoLista() {
  const comIds = dados.jogos.some((x) => x.ids.length); // a coluna de ids (Roblox) só aparece para quem usa
  const linhas = dados.jogos.map((j) => h("tr", { class: j.slug === sel ? "on" : "", tabindex: 0, "aria-selected": j.slug === sel,
    onclick: () => { sel = j.slug; desenhar(); },
    onkeydown: (e) => { if (e.key === "Enter" || e.key === " ") { e.preventDefault(); sel = j.slug; desenhar(); } } },
    h("td", {}, j.slug === dados.atual ? "▶ " : "", j.nome),
    comIds && h("td", { class: "mudo" }, j.ids.length ? j.ids.join(", ") : "—"),
    h("td", { class: "n" }, j.botoes == null ? "—" : j.botoes)));
  const bloq = !parado();
  const j = escolhido();
  return h("section", { class: "cx" },
    h("h3", {}, "Seus jogos"),
    h("p", { class: "mudo" }, `Em uso: ${dados.nome_atual}. “Geral” vale para qualquer programa ou jogo; crie um jogo só quando quiser botões e scripts separados. As páginas Gravar, Botões e Automático usam os arquivos do jogo escolhido (pasta jogos/NOME).`),
    h("div", { class: "jg-tabela" }, h("table", { class: "sessoes" },
      h("thead", {}, h("tr", {}, h("th", {}, "Jogo"), comIds && h("th", {}, "Ids (Roblox)"), h("th", { class: "n" }, "Botões"))),
      h("tbody", {}, linhas))),
    h("div", { class: "rod" },
      h("button", { class: "btn pri", type: "button", disabled: bloq || !j || j.slug === dados.atual, onclick: () => fazer(() => api.jogosUsar(j.slug), (r) => { dados = r; dizer(`Jogo em uso: ${r.nome_atual}.`); desenhar(); }) }, "Usar este jogo"),
      h("button", { class: "btn leve", type: "button", disabled: bloq, onclick: novo }, "Novo jogo…"),
      layout === "completo" && h("button", { class: "btn leve", type: "button", disabled: !parado(), title: "Guarda no jogo em uso o intervalo, a variação, o rigor, o som…", onclick: () => fazer(() => api.jogosOpcoesSalvar(), () => dizer("Opções guardadas no jogo em uso.")) }, "Salvar minhas opções neste jogo"),
      h("span", { class: "grow" }),
      h("button", { class: "btn perigo", type: "button", disabled: bloq || !j || j.geral, onclick: apagar }, "Apagar…")),
    bloq && h("p", { class: "mudo" }, "Pare a função atual para trocar, criar ou apagar jogos."));
}

async function novo() {
  const nome = await pedirNome("Novo jogo", "Nome do programa ou jogo (ex.: Planilha, Blox Fruits):");
  if (!nome) return;
  fazer(() => api.jogosNovo(nome, null), (r) => { dados = r; sel = r.atual; dizer(`Jogo criado e em uso: ${r.nome_atual}.`); recarregarStats(); });
}

async function apagar() {
  const j = escolhido();
  if (!j || j.geral) return;
  const ok = await confirmar(`Apagar “${j.nome}”?`, "Os botões, regras e gravações dele vão para a pasta jogos/_apagados; dá para recuperar à mão.", { ok: "Apagar", perigo: true });
  if (!ok) return;
  fazer(() => api.jogosApagar(j.slug), (r) => { dados = r; sel = r.atual; dizer(`“${j.nome}” apagado.`); desenhar(); });
}

function cartaoReconhecer() {
  const j = escolhido();
  const geral = !j || j.geral;
  const ass = h("input", { class: "campo largo", type: "text", value: geral ? "" : j.assinatura.join(", "), disabled: geral, placeholder: "logo_do_jogo, menu_inicial", spellcheck: false, "aria-label": "Assinatura visual" });
  const info = h("div", { class: "mudo", role: "status" });
  return h("section", { class: "cx" },
    h("h3", {}, "Reconhecer o jogo"),
    h("p", { class: "mudo" }, geral ? "O jogo Geral não tem assinatura. Escolha ou crie um jogo para cadastrar." : "Assinatura: nomes de PNGs (pasta de botões do jogo) que só existem nesse jogo. Com ela o app percebe qual jogo está na tela."),
    h("div", { class: "cp" }, h("label", {}, "Assinatura visual (nomes de PNG)"), h("div", { class: "cp-ctl" }, ass)),
    h("div", { class: "rod" },
      botaoAcao("Salvar assinatura", info, async (i) => { dados = await api.jogosIdsSalvar(j.slug, j.ids.join(", "), ass.value); i.textContent = "Salvo."; desenhar(); }, geral),
      botaoAcao("Detectar pela tela", info, async (i) => { const r = await api.jogosDetectarTela(); dados = r.lista; i.textContent = r.mensagem; recarregarStats(); })),
    info);
}

function botaoAcao(texto, info, acao, desligado = false, dica) {
  return h("button", { class: "btn leve", type: "button", title: dica, disabled: desligado, onclick: async (ev) => {
    const b = ev.currentTarget; b.disabled = true; info.textContent = "…";
    try { await acao(info); } catch (e) { info.textContent = erroTexto(e); }
    b.disabled = desligado;
  } }, texto);
}

// Tudo que só serve para quem joga Roblox fica aqui, fechado por padrão (e a troca por logs vem desligada).
function cartaoRoblox() {
  const j = escolhido();
  const geral = !j || j.geral;
  const ids = h("input", { class: "campo largo", type: "text", value: geral ? "" : j.ids.join(", "), disabled: geral, placeholder: "123456, 789012", spellcheck: false, "aria-label": "Ids do Roblox" });
  const info = h("div", { class: "mudo", role: "status" });
  const liga = h("input", { type: "checkbox", checked: !!dados.detectar_jogo, "aria-label": "Trocar de jogo sozinho",
    onchange: async (e) => { try { await api.configDefinir("detectar_jogo", e.target.checked); dados.detectar_jogo = e.target.checked; } catch (x) { e.target.checked = !e.target.checked; info.textContent = erroTexto(x); } } });
  return h("details", { class: "cx jg-roblox", open: !!dados.detectar_jogo || (!geral && j.ids.length > 0) },
    h("summary", {}, h("b", {}, "Roblox (opcional)")),
    h("p", { class: "mudo" }, "Só para quem joga Roblox. Se você não usa Roblox, ignore esta parte. Ids: o número que aparece no link do jogo (roblox.com/games/NÚMERO/nome)."),
    h("label", { class: "jg-liga" }, liga, h("span", {}, "Trocar de jogo sozinho pelos logs do Roblox (experimental)")),
    h("div", { class: "cp" }, h("label", {}, "Ids (separados por vírgula)"), h("div", { class: "cp-ctl" }, ids)),
    h("div", { class: "rod" },
      botaoAcao("Salvar ids", info, async (i) => { dados = await api.jogosIdsSalvar(j.slug, ids.value, j.assinatura.join(", ")); i.textContent = "Salvo."; desenhar(); }, geral),
      botaoAcao("Detectar pelos logs", info, async (i) => { const r = await api.jogosDetectarLogs(); dados = r.lista; i.textContent = r.mensagem; recarregarStats(); })),
    h("div", { class: "rod" },
      botaoAcao("Cadastrar o jogo detectado…", info, async (i) => {
        i.textContent = "Perguntando o nome ao Roblox…";
        const s = await api.jogosNomeSugerido();
        i.textContent = s.nome ? "" : "Não consegui o nome pela internet; digite à mão.";
        const nome = await pedirNome("Cadastrar jogo", `Nome do jogo (ids ${s.ids.join(", ")}):`, s.nome ?? "");
        if (!nome) return;
        dados = await api.jogosNovo(nome, s.ids); sel = dados.atual; i.textContent = `Jogo cadastrado: ${dados.nome_atual}.`; recarregarStats();
      }),
      botaoAcao("Coletar pistas dos logs", info, async (i) => { const r = await api.jogosPistas(); i.textContent = `Salvei ${r.arquivo} (só as linhas úteis; pode mandar esse arquivo). ${r.resumo}`; }, false, "Só as linhas úteis dos logs do Roblox, sem dados de login")),
    info);
}

async function recarregarStats() {
  try { stats = await api.jogosEstatisticas(); } catch (e) { dizer(erroTexto(e), true); }
  desenhar();
}

function cartaoStats() {
  const corpo = stats.linhas.length
    ? h("div", { class: "jg-tabela" }, h("table", { class: "sessoes" },
      h("thead", {}, h("tr", {}, h("th", {}, "Jogo"), h("th", { class: "n" }, "Sessões"), h("th", { class: "n" }, "Tempo ativo"), h("th", { class: "n" }, "Voltas"), h("th", { class: "n" }, "Voltas/h"), h("th", { class: "n" }, "s por volta"))),
      h("tbody", {}, stats.linhas.map((r) => h("tr", {}, h("td", {}, r.nome), h("td", { class: "n" }, r.sessoes), h("td", { class: "n" }, hms(r.segundos)), h("td", { class: "n" }, r.voltas), h("td", { class: "n" }, r.voltas_hora || "—"), h("td", { class: "n" }, r.seg_por_volta || "—"))))))
    : h("p", { class: "mudo" }, "Ainda não há sessões no Histórico.");
  return h("section", { class: "cx" },
    h("h3", {}, "Estatísticas por jogo"),
    h("p", { class: "mudo" }, "Calculadas do Histórico (voltas por hora, tempo médio de volta)."),
    corpo,
    h("div", { class: "rod" },
      h("button", { class: "btn leve", type: "button", onclick: recarregarStats }, "Atualizar"),
      h("button", { class: "btn leve", type: "button", onclick: () => fazer(() => api.jogosExportar(), (r) => { if (r) dizer(`Estatísticas salvas em ${r}`); }) }, "Exportar CSV…")),
    stats.top.length > 0 && h("p", { class: "mudo" }, "Cliques por botão (jogo em uso): " + stats.top.map(([k, v]) => `${k} ${v}`).join(", ")));
}

// ---------------------------------------------------------------- página
function desenhar() {
  if (abortadaAtual()) return;
  const alternar = h("button", { class: "btn leve", type: "button", onclick: () => { layout = layout === "simples" ? "completo" : "simples"; lembrar("layout", layout); desenhar(); } },
    layout === "simples" ? "Layout completo" : "Layout simples");
  raiz.replaceChildren(h("div", { class: "pg jogos" },
    h("div", { class: "auto-topo" }, h("h1", {}, "Jogos"), alternar),
    h("div", { class: "jg-col" }, cartaoLista(), layout === "completo" ? cartaoReconhecer() : false, layout === "completo" ? cartaoRoblox() : false, cartaoStats()),
    caixaMsg));
  pintarMsg();
}

export async function montar(area, abortada = () => false) {
  desligar();
  raiz = area;
  abortadaAtual = abortada;
  msg = { texto: "", erro: false };
  try { await carregar(); } catch (e) { dizer(erroTexto(e), true); }
  if (abortada()) return;
  sel = dados.atual;
  desenhar();
  const ao = async () => { if (!raiz.isConnected || !raiz.querySelector(".jogos")) return; try { await carregar(); } catch { /* segue com o que tinha */ } if (raiz.isConnected && raiz.querySelector(".jogos")) desenhar(); };
  window.addEventListener("jogo", ao);
  let antes = estado.atual;
  const sai = aoMudar(() => {
    if (!raiz.isConnected || !raiz.querySelector(".jogos")) return;
    if ((antes === "parado") !== (estado.atual === "parado")) { antes = estado.atual; desenhar(); }
  });
  const saiTerminou = aoTerminar(() => { if (raiz.isConnected && raiz.querySelector(".jogos")) recarregarStats(); }); // sessão nova = estatística nova
  desligar = () => { window.removeEventListener("jogo", ao); sai(); saiTerminou(); };
  return desligar;
}
