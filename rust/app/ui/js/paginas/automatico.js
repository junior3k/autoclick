// Página Automático: o programa olha a janela do jogo e clica sozinho (por imagem ou por texto).
// Layout simples é o padrão; o botão do topo alterna para o completo (como nas Configurações).
import { api } from "../api.js";
import { aplicarConfig } from "../config.js";
import { aoAuto, estado, aoMudar } from "../estado.js";
import { h } from "../util.js";

const MODOS = [
  ["imagem", "Imagem", "Procura as imagens dos botões (página Botões). É o mais preciso."],
  ["texto", "Texto (OCR)", "Lê o texto da janela e procura as palavras que você digitar."],
  ["auto", "Automático (OCR)", "Procura as palavras dentro de cada linha de texto lida na janela."],
];
const PADRAO = { modo_auto: "imagem", intervalo: 1.5, cooldown: 10, confianca: 0.8, variacao: 0, escala: "auto", palavras: "ok aceitar continuar proximo", max_cliques: 0, duracao_auto: 0, janela_max: 120, inatividade: 0, tela_parada: 0, ao_travar: "avisar", log: "", relatorio: "", notificar_windows: true, webhook: "", janela: "" };

let cfg = {};
let layout = lembrar("layout") === "completo" ? "completo" : "simples";
let maisAberto = false;
let raiz;
let abortadaAtual = () => false; // a página já foi trocada: respostas atrasadas não podem redesenhar por cima da página nova
let desligar = () => {};
let ultimo = { status: null, previa: null, fim: null, vista: null };

function lembrar(k, v) {
  try {
    if (v === undefined) return localStorage.getItem("auto_" + k);
    localStorage.setItem("auto_" + k, v);
  } catch { /* sem armazenamento: só não lembra */ }
  return null;
}

const valor = (k) => cfg[k] ?? PADRAO[k];

async function gravar(chave, v, erroEl) {
  try {
    cfg = await api.configDefinir(chave, v);
    aplicarConfig(cfg);
    erroEl.textContent = "";
    return true;
  } catch (e) {
    erroEl.textContent = String(e?.message ?? e);
    return false;
  }
}

function linha(titulo, ajuda, controle, erro) {
  return h("div", { class: "cp" }, h("label", {}, titulo), h("div", { class: "cp-ctl" }, controle),
    (ajuda || erro) && h("div", { class: "dica" }, ajuda, erro));
}

function numero(titulo, ajuda, chave, { min, max, passo, unidade, inteiro } = {}) {
  const erro = h("div", { class: "erro-campo" });
  let atual = valor(chave);
  const campo = h("input", { class: "campo", type: "number", min, max, step: passo, value: atual, "aria-label": titulo,
    onchange: async (e) => {
      const v = inteiro ? Math.round(parseFloat(e.target.value)) : parseFloat(e.target.value);
      if (!Number.isFinite(v)) { e.target.value = atual; return; }
      if (await gravar(chave, v, erro)) atual = v; else e.target.value = atual;
    } });
  return linha(titulo, ajuda, h("div", { class: "unid" }, campo, unidade && h("span", { class: "mudo" }, unidade)), erro);
}

function texto(titulo, ajuda, chave, dica, largo = true) {
  const erro = h("div", { class: "erro-campo" });
  let atual = valor(chave);
  const campo = h("input", { class: largo ? "campo largo" : "campo", type: "text", value: atual, placeholder: dica, spellcheck: false, "aria-label": titulo,
    onchange: async (e) => { const v = e.target.value.trim(); if (await gravar(chave, v, erro)) atual = v; else e.target.value = atual; } });
  return linha(titulo, ajuda, campo, erro);
}

function opcoes(titulo, ajuda, chave, valores) {
  const erro = h("div", { class: "erro-campo" });
  const caixa = h("div", { class: "seg", role: "radiogroup", "aria-label": titulo });
  const pintar = () => caixa.replaceChildren(...valores.map(([v, t]) => h("button", { type: "button", class: v === valor(chave) ? "on" : "", role: "radio", "aria-checked": v === valor(chave),
    onclick: async () => { if (await gravar(chave, v, erro)) pintar(); } }, t)));
  pintar();
  return linha(titulo, ajuda, caixa, erro);
}

function interruptor(titulo, ajuda, chave) {
  const erro = h("div", { class: "erro-campo" });
  let atual = !!valor(chave);
  const caixa = h("input", { type: "checkbox", checked: atual, "aria-label": titulo,
    onchange: async (e) => { const v = e.target.checked; if (await gravar(chave, v, erro)) atual = v; else e.target.checked = atual; } });
  return linha(titulo, ajuda, h("label", { class: "chave" }, caixa, h("span", { class: "trilho" })), erro);
}

function testeDeAviso() {
  const saida = h("div", { class: "mudo", role: "status" });
  const botao = h("button", { class: "btn leve", type: "button", onclick: async () => {
    botao.disabled = true; saida.textContent = "Enviando…";
    try {
      const r = await api.autoTestarAviso();
      const parte = (nome, x) => x.usado ? `${nome}: ${x.ok ? "ok" : "falhou"} (${x.mensagem})` : null;
      saida.textContent = [parte("Windows", r.windows), parte("Webhook", r.webhook)].filter(Boolean).join(" · ");
    } catch (e) { saida.textContent = String(e?.message ?? e); }
    botao.disabled = false;
  } }, "Testar aviso");
  return linha("Testar aviso", "Manda uma mensagem de teste pelos avisos ligados acima.", h("div", { class: "unid" }, botao), saida);
}

function mm(seg) {
  seg = Math.max(0, Math.round(seg || 0));
  const p = (n) => String(n).padStart(2, "0");
  return `${p(Math.floor(seg / 3600))}:${p(Math.floor(seg / 60) % 60)}:${p(seg % 60)}`;
}

// ---------------------------------------------------------------- blocos
function seletorDeModo() {
  const erro = h("div", { class: "erro-campo" });
  const dica = h("div", { class: "dica" });
  const caixa = h("div", { class: "modos", role: "radiogroup", "aria-label": "Modo" });
  const pintar = () => {
    caixa.replaceChildren(...MODOS.map(([v, t, d]) => h("button", { type: "button", class: "modo" + (v === valor("modo_auto") ? " on" : ""), role: "radio", "aria-checked": v === valor("modo_auto"),
      onclick: async () => { if (await gravar("modo_auto", v, erro)) { pintar(); desenhar(); } } }, h("b", {}, t), h("span", {}, d))));
  };
  pintar();
  dica.textContent = "";
  return h("section", { class: "cx" }, h("h3", {}, "Como encontrar os botões"), caixa, erro);
}

function blocoVarredura() {
  const nota = valor("modo_auto") === "imagem" ? null : texto("Textos a procurar", "Separe por vírgula (ex.: Novo jogo, Continuar) ou por espaço (ok aceitar).", "palavras", "ok, continuar");
  return h("section", { class: "cx" }, h("h3", {}, "Varredura"),
    h("p", { class: "sub" }, "De quanto em quanto tempo olhar a tela e quanto esperar antes de clicar de novo no mesmo botão."),
    nota,
    numero("Olhar a tela a cada", "Menos tempo = mais rápido, mas usa mais o computador.", "intervalo", { min: 0.1, max: 60, passo: 0.1, unidade: "s" }),
    numero("Esperar entre cliques iguais", "Evita clicar duas vezes no mesmo botão.", "cooldown", { min: 0, max: 3600, passo: 1, unidade: "s" }));
}

function blocoMais() {
  const corpo = [
    valor("modo_auto") === "imagem" && numero("Confiança mínima", "0,8 é um bom começo. Abaixe se não acha o botão; suba se clica errado.", "confianca", { min: 0.3, max: 1, passo: 0.05 }),
    texto("Janela do jogo", "Parte do título. Vazio = a tela inteira.", "janela", "Roblox"),
    numero("Parar após", "Número de cliques. 0 = sem limite.", "max_cliques", { min: 0, max: 1000000, passo: 1, inteiro: true }),
  ];
  if (layout === "completo") {
    corpo.push(
      numero("Variação dos tempos", "0,2 = espalha as esperas em ±20% para parecer mais natural.", "variacao", { min: 0, max: 0.9, passo: 0.05 }),
      valor("modo_auto") === "imagem" && texto("Tamanho dos botões", "“auto” acha sozinho. Ou um número (1 = tamanho original, 0.6 = 60%).", "escala", "auto", false),
      numero("Parar depois de", "Tempo total ligado. 0 = sem limite.", "duracao_auto", { min: 0, max: 604800, passo: 60, unidade: "s" }));
  }
  return corpo;
}

function blocoSeguranca() {
  return h("section", { class: "cx" }, h("h3", {}, "Segurança e registro"),
    numero("Janela sumida por mais de", "Desiste se a janela do jogo não voltar. 0 = nunca.", "janela_max", { min: 0, max: 86400, passo: 10, unidade: "s" }),
    numero("Sem nenhum clique por", "Avisa (ou para) se nada for clicado por esse tempo. 0 = desligado.", "inatividade", { min: 0, max: 604800, passo: 30, unidade: "s" }),
    numero("Tela sem mudar por", "Avisa (ou para) se a imagem do jogo ficar parada por esse tempo: jogo travado. 0 = desligado.", "tela_parada", { min: 0, max: 86400, passo: 10, unidade: "s" }),
    opcoes("Ao travar", "O que fazer quando passar do tempo sem clicar ou com a tela parada.", "ao_travar", [["avisar", "Só avisar"], ["parar", "Parar"]]),
    texto("Arquivo de registro", "Opcional: grava cada clique numa planilha (.csv). Vazio = não grava.", "log", "C:\\Autoclick\\registro.csv"),
    texto("Relatório final", "Opcional: ao terminar, salva o resumo da sessão. Termine em .json para um arquivo de dados; senão sai texto legível. Vazio = não grava.", "relatorio", "C:\\Autoclick\\relatorio.txt"),
    interruptor("Avisar pelo Windows", "Mostra um balão quando o jogo travar, aparecer tela de erro, a janela sumir ou o Automático terminar.", "notificar_windows"),
    texto("Webhook (Discord, Telegram…)", "Opcional: manda o aviso para o celular. Cole a URL do webhook ou use telegram:TOKEN@CHAT_ID. Só texto; o endereço nunca aparece no registro.", "webhook", "https://discord.com/api/webhooks/…"),
    testeDeAviso());
}

// ---------------------------------------------------------------- painel
const partidas = h("div", { class: "auto-painel" });
const vivo = h("div", { class: "auto-vivo" });
const resultado = h("div", { class: "auto-resultado" });

function pintarPainel() {
  const rodando = estado.atual !== "parado";
  const s = ultimo.status;
  const fim = ultimo.fim;
  const linhas = [];
  if (rodando && s) {
    linhas.push(["Tempo ligado", mm(s.segundos)], ["Partida", `#${s.partida}`], ["Ações", s.acoes], ["Último", s.ultimo]);
    if (s.etapa) linhas.push(["Etapa", s.etapa]);
    if (s.escala) linhas.push(["Tamanho dos botões", `${Math.round(s.escala * 100)}%`]);
    if (s.avisos) linhas.push(["Avisos", s.avisos]);
  } else if (rodando) {
    linhas.push(["Estado", "Ligando…"]);
  } else if (fim) {
    linhas.push(["Terminou", fim.motivo], ["Partidas", fim.partidas], ["Ações", fim.acoes]);
    const soma = (o) => Object.entries(o || {}).map(([k, n]) => `${k} ×${n}`).join(", ");
    if (soma(fim.cliques)) linhas.push(["Cliques", soma(fim.cliques)]);
    if (soma(fim.arrastos)) linhas.push(["Arrastos", soma(fim.arrastos)]);
    if (soma(fim.falhas)) linhas.push(["Falhas", soma(fim.falhas)]);
    for (const a of (fim.avisos || []).slice(-5)) linhas.push(["Aviso", a]);
  } else {
    linhas.push(["", "Quando ligar, o andamento aparece aqui."]);
  }
  partidas.replaceChildren(h("h3", {}, "Partidas"),
    h("dl", { class: "auto-dl" }, linhas.flatMap(([k, v]) => [h("dt", {}, k), h("dd", {}, String(v))])));
  const p = ultimo.previa;
  vivo.replaceChildren();
  if (layout === "completo") {
    vivo.append(h("h3", {}, "Visão ao vivo"),
      rodando && p ? h("img", { class: "visao-img", src: p.imagem, alt: "O que o programa está vendo agora" }) : h("p", { class: "mudo" }, rodando ? "Esperando a primeira foto…" : "Aparece aqui enquanto o Automático estiver ligado."),
      rodando && p ? h("p", { class: "mudo" }, p.achados.length ? `Achou agora: ${[...new Set(p.achados)].join(", ")}` : "Não achou nenhum botão agora.") : false);
  }
}

function pintarResultado() {
  const r = ultimo.vista;
  resultado.replaceChildren();
  if (!r) return;
  if (r.erro) { resultado.append(h("p", { class: "aviso" }, r.erro)); return; }
  resultado.append(h("h3", {}, "Pré-visualização"),
    h("p", { class: "mudo" }, `Foto: ${r.origem}, ${r.largura}×${r.altura}. Levou ${r.ms} ms.${r.escala ? ` Tamanho dos botões: ${Math.round(r.escala * 100)}%.` : ""} Nada foi clicado.`),
    h("img", { class: "visao-img", src: r.imagem, alt: "Captura com o que seria clicado marcado em verde" }),
    r.achados.length
      ? h("ul", { class: "problemas" }, r.achados.map((a) => h("li", { class: "ok" }, `✔ ${a.nome} — ${a.acao}${a.confianca && a.confianca !== 1 ? `, confiança ${a.confianca}` : ""}, clique em (${a.x}, ${a.y})`)))
      : h("p", { class: "aviso" }, "Nenhum botão foi achado agora."));
}

// ---------------------------------------------------------------- página
async function previsualizar(botao) {
  botao.disabled = true;
  ultimo.vista = { erro: "Tirando uma foto e procurando…" };
  pintarResultado();
  try { ultimo.vista = await api.autoPrevisualizar(); } catch (e) { ultimo.vista = { erro: String(e?.message ?? e) }; }
  pintarResultado();
  botao.disabled = estado.atual !== "parado";
}

async function iniciar(erro) {
  erro.textContent = "";
  ultimo.fim = null; ultimo.status = null; ultimo.previa = null;
  try { await api.autoIniciar(); } catch (e) { erro.textContent = String(e?.message ?? e); }
  pintarPainel();
}

function desenhar() {
  if (abortadaAtual()) return;
  const erro = h("div", { class: "erro-campo", role: "alert" });
  const rodando = estado.atual !== "parado";
  const preVer = h("button", { class: "btn", type: "button", disabled: rodando, onclick: (e) => previsualizar(e.currentTarget) }, "Pré-visualizar");
  const ligar = h("button", { class: "btn principal", type: "button", disabled: rodando, onclick: () => iniciar(erro) }, rodando ? "Ligado" : "Iniciar");
  const alternar = h("button", { class: "btn leve", type: "button", onclick: () => { layout = layout === "simples" ? "completo" : "simples"; lembrar("layout", layout); desenhar(); } },
    layout === "simples" ? "Layout completo" : "Layout simples");
  const mais = h("details", { class: "cx auto-mais", open: layout === "completo" || maisAberto, ontoggle: (e) => { maisAberto = e.target.open; } },
    h("summary", {}, "Mais opções"), ...blocoMais());
  const coluna = h("div", { class: "auto-col" }, seletorDeModo(), blocoVarredura(), layout === "completo" ? blocoSeguranca() : false, mais);
  const lateral = h("div", { class: "auto-lat" }, h("section", { class: "cx" }, partidas), layout === "completo" ? h("section", { class: "cx" }, vivo) : false);
  raiz.replaceChildren(h("div", { class: "pg auto" },
    h("div", { class: "auto-topo" }, h("h1", {}, "Automático"), alternar),
    h("p", { class: "mudo" }, "Deixe o jogo aberto e ligue: o programa olha a janela e clica sozinho nos botões que você configurou."),
    h("div", { class: "auto-grade" }, coluna, lateral),
    h("div", { class: "auto-acoes" }, preVer, ligar), erro, resultado));
  pintarPainel();
  pintarResultado();
}

export async function montar(area, abortada = () => false) {
  desligar();
  raiz = area;
  abortadaAtual = abortada;
  cfg = await api.config();
  if (abortada()) return;
  desenhar();
  const sai1 = aoAuto((ev) => {
    if (ev.tipo === "auto_status") ultimo.status = ev;
    else if (ev.tipo === "auto_previa") ultimo.previa = ev;
    else if (ev.tipo === "auto_fim") { ultimo.fim = ev; ultimo.previa = null; }
    pintarPainel();
  });
  let antes = estado.atual;
  const sai2 = aoMudar(() => {
    if (!raiz.isConnected || !raiz.querySelector(".auto")) return;
    if ((antes === "parado") !== (estado.atual === "parado")) { antes = estado.atual; desenhar(); }
    else pintarPainel();
  });
  desligar = () => { sai1(); sai2(); };
  return desligar;
}
