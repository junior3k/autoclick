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

const TECLAS_F = Array.from({ length: 12 }, (_, i) => `F${i + 1}`);

function teclaF(titulo, ajuda, chave, atual) {
  const erro = h("div", { class: "erro-campo" });
  const sel = h("select", { class: "campo", "aria-label": titulo,
    onchange: async (e) => { if (await gravar(chave, e.target.value, erro)) { atual = e.target.value; } else e.target.value = atual; } },
    TECLAS_F.map((t) => h("option", { value: t, selected: t === atual }, t)));
  return linha(titulo, ajuda, sel, erro);
}

// Interruptor de um grupo de som, com botões "Ouvir".
function somGrupo(titulo, ajuda, chave, atual, ouvir) {
  const erro = h("div", { class: "erro-campo" });
  const caixa = h("input", { type: "checkbox", checked: atual, "aria-label": titulo,
    onchange: async (e) => { if (!(await gravar(chave, e.target.checked, erro))) e.target.checked = !e.target.checked; } });
  return linha(titulo, ajuda,
    h("div", { class: "unid" },
      ouvir.map(([ev, rot]) => h("button", { class: "btn", onclick: () => api.somOuvir(ev) }, rot)),
      h("label", { class: "chave" }, caixa, h("span", { class: "trilho" }))), erro);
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

    h("div", { class: "mudo titulo-lista" }, "Atalhos"),
    teclaF("Parar", "Para a gravação ou a reprodução, mesmo com o jogo em primeiro plano.", "atalho_parar", typeof c.atalho_parar === "string" ? c.atalho_parar : "F9"),
    teclaF("Gravar", "Começa a gravar o script marcado na página Gravar; apertar de novo termina.", "atalho_gravar", typeof c.atalho_gravar === "string" ? c.atalho_gravar : "F10"),
    teclaF("Reproduzir", "Reproduz o script marcado na página Gravar, do jeito escolhido lá; apertar de novo para.", "atalho_reproduzir", typeof c.atalho_reproduzir === "string" ? c.atalho_reproduzir : "F11"),
    teclaF("Pausar / continuar", "Pausa a reprodução e continua de onde parou.", "atalho_pausar", typeof c.atalho_pausar === "string" ? c.atalho_pausar : "F8"),

    h("div", { class: "mudo titulo-lista" }, "Sons"),
    somGrupo("Fim de cada volta", "Um aviso suave quando uma volta do modo repetir termina.", "som_volta", bo("som_volta", false), [["volta", "Ouvir"]]),
    somGrupo("Gravação", "Um toque ao iniciar e outro ao parar a gravação.", "som_gravacao", bo("som_gravacao", true), [["gravar_inicio", "Ouvir início"], ["gravar_fim", "Ouvir fim"]]),
    somGrupo("Reprodução e rotinas", "Um toque ao iniciar e outro ao terminar.", "som_reproducao", bo("som_reproducao", true), [["repro_inicio", "Ouvir início"], ["repro_fim", "Ouvir fim"]]),
    somGrupo("Contagem inicial", "Um tique a cada segundo antes de começar.", "som_contagem", bo("som_contagem", false), [["tique", "Ouvir"]]),
    opcao("Estilo do som", "O timbre dos avisos.", "som_tipo",
      [["sino", "Sino"], ["gota", "Gota"], ["marimba", "Marimba"], ["discreto", "Discreto"], ["arquivo", "Meu arquivo"]],
      ["sino", "gota", "marimba", "discreto", "arquivo"].includes(c.som_tipo) ? c.som_tipo : "sino"),
    numero("Volume", "Os sons são sempre suaves; 0 = mudo.", "som_volume", nu("som_volume", 37), { min: 0, max: 100, passo: 5, unidade: "%" }),
    somArquivo(typeof c.som_arquivo === "string" ? c.som_arquivo : ""),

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
