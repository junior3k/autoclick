import { api } from "../api.js";
import { aplicarConfig, configAtual } from "../config.js";
import { h } from "../util.js";

// Dois jeitos de mostrar as mesmas opções: "abas" (como no canvas, o padrão) e "lista" (uma coluna só).
const ICONES = {
  abas: [["rect", { x: 3, y: 4, width: 18, height: 16, rx: 2 }], ["path", { d: "M3 9h18M9 9v11" }]],
  lista: [["path", { d: "M4 7h16M4 12h16M4 17h16" }]],
};

// Ícone de traço simples (só linhas), que herda a cor do botão.
function svg(partes) {
  const ns = "http://www.w3.org/2000/svg";
  const el = document.createElementNS(ns, "svg");
  el.setAttribute("viewBox", "0 0 24 24");
  el.setAttribute("aria-hidden", "true");
  for (const [tag, attrs] of partes) {
    const n = document.createElementNS(ns, tag);
    for (const [k, v] of Object.entries(attrs)) n.setAttribute(k, v);
    el.append(n);
  }
  return el;
}
const ABAS = [["geral", "Geral"], ["gravacao", "Gravação"], ["atalhos", "Atalhos"], ["sons", "Avisos e sons"], ["jogos", "Jogos"], ["manutencao", "Manutenção"]];

let raiz;
let todas = {};
let layout = lembrar("layout") === "lista" ? "lista" : "abas";
let aba = ABAS.some(([k]) => k === lembrar("aba")) ? lembrar("aba") : "geral";

function lembrar(k, v) {
  try {
    if (v === undefined) return localStorage.getItem("cfg_" + k);
    localStorage.setItem("cfg_" + k, v);
  } catch { /* sem armazenamento: só não lembra */ }
  return null;
}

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

// Uma opção: no layout em lista é um cartão; nas abas, uma linha "rótulo | controle" com a dica embaixo.
function linha(titulo, ajuda, controle, erroEl) {
  if (layout === "lista") {
    return h("div", { class: "cartao acao-config" },
      h("div", { class: "ajuda" }, h("b", {}, titulo), h("div", { class: "mudo" }, ajuda), erroEl), controle);
  }
  return h("div", { class: "cp" },
    h("label", {}, titulo), h("div", { class: "cp-ctl" }, controle),
    h("div", { class: "dica" }, ajuda, erroEl));
}

function opcao(titulo, ajuda, chave, valores, atual) {
  const erro = h("div", { class: "erro-campo" });
  return linha(titulo, ajuda,
    h("div", { class: "seg", role: "radiogroup", "aria-label": titulo },
      valores.map(([v, t]) => h("button", { class: v === atual ? "on" : "", role: "radio", "aria-checked": v === atual,
        onclick: async () => { if (await gravar(chave, v, erro)) desenhar(); } }, t))), erro);
}

function chaveLiga(titulo, atual, aoMudar) {
  return h("label", { class: "chave" },
    h("input", { type: "checkbox", checked: atual, "aria-label": titulo, onchange: aoMudar }), h("span", { class: "trilho" }));
}

function interruptor(titulo, ajuda, chave, atual) {
  const erro = h("div", { class: "erro-campo" });
  return linha(titulo, ajuda,
    chaveLiga(titulo, atual, async (e) => { if (!(await gravar(chave, e.target.checked, erro))) e.target.checked = !e.target.checked; }), erro);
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

// Atalho: a tecla aparece num quadrinho; "Mudar" espera você apertar a nova (Esc cancela) e "Padrão" volta ao original.
function atalho(titulo, ajuda, chave, atual, padrao) {
  const erro = h("div", { class: "erro-campo" });
  const tecla = h("span", { class: "tecla" }, atual);
  const mudar = h("button", { class: "btn" }, "Mudar");
  const volta = h("button", { class: "btn leve" }, "Padrão");
  const aplicar = async (nome) => {
    if (await gravar(chave, nome, erro)) { atual = nome; }
    tecla.textContent = atual;
  };
  mudar.onclick = async () => {
    tecla.textContent = "Aperte a tecla… (Esc cancela)"; tecla.classList.add("esperando"); mudar.disabled = volta.disabled = true;
    try {
      const nome = await api.atalhoCapturar();
      if (nome) await aplicar(nome); else tecla.textContent = atual;
    } catch (e) { erro.textContent = String(e?.message ?? e); tecla.textContent = atual; }
    tecla.classList.remove("esperando"); mudar.disabled = volta.disabled = false;
  };
  volta.onclick = () => aplicar(padrao);
  return linha(titulo, ajuda, h("div", { class: "unid" }, tecla, mudar, volta), erro);
}

// Interruptor de um grupo de som, com botões "Ouvir".
function somGrupo(titulo, ajuda, chave, atual, ouvir) {
  const erro = h("div", { class: "erro-campo" });
  return linha(titulo, ajuda,
    h("div", { class: "unid" },
      ouvir.map(([ev, rot]) => h("button", { class: "btn", onclick: () => api.somOuvir(ev) }, rot)),
      chaveLiga(titulo, atual, async (e) => { if (!(await gravar(chave, e.target.checked, erro))) e.target.checked = !e.target.checked; })), erro);
}

function somArquivo(atual) {
  const erro = h("div", { class: "erro-campo" });
  const campo = h("input", { class: "campo largo", type: "text", value: atual, placeholder: "C:\\Sons\\aviso.wav", spellcheck: false, "aria-label": "Meu arquivo .wav",
    onchange: async (e) => { if (!(await gravar("som_arquivo", e.target.value.trim(), erro))) e.target.value = atual; else atual = e.target.value.trim(); } });
  const escolher = h("button", { class: "btn", onclick: async () => {
    const p = await api.somArquivo();
    if (p && await gravar("som_arquivo", p, erro)) { atual = p; campo.value = p; }
  } }, "Escolher…");
  return linha("Meu arquivo .wav", "Opcional: escolha “Meu arquivo” no estilo para usar. Se sumir, toca o som padrão.",
    h("div", { class: "unid" }, campo, escolher), erro);
}

// Um grupo de opções com título: cartão nas abas, só um subtítulo na lista.
function grupo(titulo, sub, ...itens) {
  if (layout === "lista") return [h("div", { class: "mudo titulo-lista" }, titulo), ...itens];
  return h("section", { class: "cx" }, h("h3", {}, titulo), sub && h("p", { class: "sub" }, sub), ...itens);
}

function conteudo(c) {
  const nu = (k, p) => (typeof c[k] === "number" ? c[k] : p);
  const bo = (k, p) => (typeof c[k] === "boolean" ? c[k] : p);
  const tx = (k, p) => (typeof c[k] === "string" && c[k] ? c[k] : p);
  const A = {
    geral: [
      grupo("Jogo", "", 
        texto("Janela do jogo", "Parte do título basta (ex.: Roblox). Gravar e reproduzir só mexem nessa janela.", "janela", typeof c.janela === "string" ? c.janela : "", "Roblox"),
        interruptor("Conferir a janela antes de clicar", "Traz a janela do jogo para a frente e só clica se ela estiver ativa. Recomendado.", "checar_janela", bo("checar_janela", true))),
      grupo("Aparência", "",
        opcao("Tema", "Cores da janela.", "tema", [["escuro", "Escuro"], ["claro", "Claro"]], c.tema === "claro" ? "claro" : "escuro"),
        opcao("Coordenadas do mouse", "Mostra a posição do mouse em tempo real, útil para conferir onde vai um clique.",
          "coordenadas", [["topo", "Topo"], ["rodape", "Rodapé"], ["oculto", "Não mostrar"]], ["topo", "oculto"].includes(c.coordenadas) ? c.coordenadas : "rodape")),
    ],
    gravacao: [
      grupo("Gravação", "",
        numero("Contagem antes de gravar", "Tempo para você ir até o jogo. Na reprodução e nas rotinas também.", "atraso", nu("atraso", 3), { min: 0, max: 60, passo: 1, unidade: "s", inteiro: true }),
        interruptor("Gravar o teclado", "Registra também as teclas apertadas, não só o mouse.", "teclado", bo("teclado", true))),
      grupo("Reprodução", "",
        numero("Velocidade", "1 = igual à gravação; 2 = o dobro; 0,5 = metade.", "velocidade", nu("velocidade", 1), { min: 0.1, max: 5, passo: 0.1, unidade: "×" }),
        numero("Pausa entre voltas", "Espera entre uma volta e outra no modo repetir.", "pausa_loop", nu("pausa_loop", 1), { min: 0, max: 3600, passo: 0.5, unidade: "s" })),
    ],
    atalhos: [
      grupo("Atalhos de teclado", "Funcionam mesmo com o jogo em primeiro plano. Clique em Mudar e aperte a tecla que quiser.",
        atalho("Pausar / continuar", "Pausa a reprodução e continua de onde parou.", "atalho_pausar", tx("atalho_pausar", "F8"), "F8"),
        atalho("Parar", "Para a gravação ou a reprodução.", "atalho_parar", tx("atalho_parar", "F9"), "F9"),
        atalho("Iniciar / parar gravação", "Age no script marcado na página Gravar; apertar de novo termina.", "atalho_gravar", tx("atalho_gravar", "F10"), "F10"),
        atalho("Iniciar / parar reprodução", "Reproduz o script marcado, do jeito escolhido na página Gravar; apertar de novo para.", "atalho_reproduzir", tx("atalho_reproduzir", "F11"), "F11")),
    ],
    sons: [
      grupo("Sons", "Avisos suaves; nunca atrapalham o jogo.",
        somGrupo("Fim de cada volta", "Um aviso suave quando uma volta do modo repetir termina.", "som_volta", bo("som_volta", false), [["volta", "Ouvir"]]),
        somGrupo("Gravação", "Um toque ao iniciar e outro ao parar a gravação.", "som_gravacao", bo("som_gravacao", true), [["gravar_inicio", "Ouvir início"], ["gravar_fim", "Ouvir fim"]]),
        somGrupo("Reprodução e rotinas", "Um toque ao iniciar e outro ao terminar.", "som_reproducao", bo("som_reproducao", true), [["repro_inicio", "Ouvir início"], ["repro_fim", "Ouvir fim"]]),
        somGrupo("Contagem inicial", "Um tique a cada segundo antes de começar.", "som_contagem", bo("som_contagem", false), [["tique", "Ouvir"]]),
        opcao("Estilo do som", "O timbre dos avisos.", "som_tipo",
          [["sino", "Sino"], ["gota", "Gota"], ["marimba", "Marimba"], ["discreto", "Discreto"], ["arquivo", "Meu arquivo"]],
          ["sino", "gota", "marimba", "discreto", "arquivo"].includes(c.som_tipo) ? c.som_tipo : "sino"),
        numero("Volume", "Os sons são sempre suaves; 0 = mudo.", "som_volume", nu("som_volume", 37), { min: 0, max: 100, passo: 5, unidade: "%" }),
        somArquivo(typeof c.som_arquivo === "string" ? c.som_arquivo : "")),
    ],
    jogos: [grupo("Jogos", "Perfis por jogo e detecção automática.", h("p", { class: "mudo" }, "Chega numa próxima versão."))],
    manutencao: [grupo("Manutenção", "Atualização, diagnóstico e pastas.", h("p", { class: "mudo" }, "Chega numa próxima versão."))],
  };
  return A;
}

function seletorLayout() {
  const b = (id, titulo) => h("button", { class: layout === id ? "on" : "", title: titulo, "aria-label": titulo, "aria-pressed": layout === id,
    onclick: () => { layout = id; lembrar("layout", id); desenhar(); } }, svg(ICONES[id]));
  return h("div", { class: "vis" }, h("div", { class: "seg" }, b("abas", "Layout em abas"), b("lista", "Layout em lista")));
}

function desenhar() {
  const c = { ...todas, ...configAtual() };
  const A = conteudo(c);
  const topo = h("div", { class: "cfg-topo" }, h("h1", {}, "Configurações"), seletorLayout());
  if (layout === "lista") {
    // tudo numa coluna só, na ordem das abas
    raiz.replaceChildren(h("div", { class: "pg" }, topo, ...ABAS.filter(([k]) => k !== "jogos" && k !== "manutencao").flatMap(([k]) => A[k]).flat()));
    return;
  }
  raiz.replaceChildren(h("div", { class: "pg" }, topo,
    h("div", { class: "abas", role: "tablist" }, ABAS.map(([k, t]) =>
      h("button", { class: k === aba ? "on" : "", role: "tab", "aria-selected": k === aba, onclick: () => { aba = k; lembrar("aba", k); desenhar(); } }, t))),
    h("div", { class: "aba-corpo" }, ...A[aba].flat())));
}

export async function montar(area) {
  raiz = area;
  todas = await api.config();
  aplicarConfig(todas);
  desenhar();
}
