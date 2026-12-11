import { linhasDeNotas } from "../novidades.js";
import { api } from "../api.js";
import { aplicarConfig, configAtual } from "../config.js";
import { h } from "../util.js";
import { estado } from "../estado.js";
import { montarFerramentas } from "./ferramentas.js";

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
let abortadaAtual = () => false; // a página já foi trocada: respostas atrasadas não podem redesenhar por cima da página nova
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

// "Janela do programa ou jogo": texto livre (parte do título, ou exe:programa.exe) + botão que lista as janelas abertas.
function campoJanela(atual) {
  const erro = h("div", { class: "erro-campo" });
  const eh_exe = (v) => /^\s*exe:/i.test(v);
  const dica = h("div", { class: "mudo" });
  const mostrar = (v) => { dica.textContent = eh_exe(v) ? `Reconhecendo pelo programa ${v.replace(/^\s*exe:/i, "").trim()} (o título pode mudar).` : v ? "Reconhecendo pelo título." : "Vazio: ao gravar, o app usa a janela do seu primeiro clique."; };
  const campo = h("input", { class: "campo largo", type: "text", value: atual, placeholder: "Bloco de Notas, Chrome, o nome do jogo…", "aria-label": "Janela do programa ou jogo", spellcheck: false,
    onchange: async (e) => { if (!(await gravar("janela", e.target.value.trim(), erro))) e.target.value = atual; else { atual = e.target.value.trim(); mostrar(atual); } } });
  mostrar(atual);
  const escolher = h("button", { class: "btn pri", type: "button", onclick: async () => {
    const v = await escolherJanela(atual);
    if (v === null) return;
    if (await gravar("janela", v, erro)) { atual = v; campo.value = v; mostrar(v); }
  } }, "Escolher janela…");
  return linha("Janela do programa ou jogo", "Parte do título basta (ex.: Bloco de Notas, Chrome, o nome do jogo). Gravar e reproduzir só mexem nessa janela.",
    h("div", { class: "janela-campo" }, campo, escolher), h("div", {}, dica, erro));
}

/** Janela com as janelas abertas agora. Devolve o texto para guardar em `janela`, ou null se cancelou. */
function escolherJanela(atual) {
  return new Promise((resolver) => {
    const d = h("dialog", { class: "esc-janela", "aria-label": "Escolher a janela" });
    let lista = [], sel = -1, modo = "programa";
    const corpo = h("div", {});
    const fim = (v) => { d.close(); d.remove(); resolver(v); };
    const desenharLista = () => {
      const j = lista[sel];
      corpo.replaceChildren(
        lista.length ? h("div", { class: "esc-lista", role: "listbox" }, lista.map((x, i) => h("button", { type: "button", role: "option", "aria-selected": i === sel, class: "esc-item" + (i === sel ? " on" : ""),
          onclick: () => { sel = i; desenharLista(); }, ondblclick: () => { sel = i; confirmar(); } },
          h("b", {}, x.programa), h("span", {}, x.titulo), x.ativa ? h("em", {}, "ativa") : null))) : h("p", { class: "mudo" }, "Nenhuma janela encontrada. Abra o programa e tente de novo."),
        h("div", { class: "ajuda" }, h("b", {}, "Como reconhecer a janela")),
        h("div", { class: "seg", role: "radiogroup" },
          h("button", { type: "button", class: modo === "programa" ? "on" : "", role: "radio", "aria-checked": modo === "programa", disabled: !j, onclick: () => { modo = "programa"; desenharLista(); } }, j ? `Pelo programa (${j.programa})` : "Pelo programa"),
          h("button", { type: "button", class: modo === "titulo" ? "on" : "", role: "radio", "aria-checked": modo === "titulo", disabled: !j, onclick: () => { modo = "titulo"; desenharLista(); } }, "Pelo título")),
        h("p", { class: "mudo esc-dica" }, modo === "programa" ? "Acha a janela mesmo se o título mudar (navegador, documento, aba). Se houver várias do mesmo programa, vale a que está na frente." : "Usa o título que aparece agora; se ele mudar, a janela deixa de ser achada."),
        h("div", { class: "fim" }, h("button", { class: "btn", type: "button", onclick: () => fim(null) }, "Cancelar"),
          h("button", { class: "btn pri", type: "button", disabled: !j, onclick: confirmar }, "Usar esta janela")));
    };
    const confirmar = () => { const j = lista[sel]; if (j) fim(modo === "programa" ? j.valor_programa : j.titulo); };
    d.append(h("h2", {}, "Escolher a janela"), h("p", {}, "Mostra as janelas abertas agora. Clique na do programa ou jogo e confirme."), corpo);
    d.addEventListener("cancel", (e) => { e.preventDefault(); fim(null); });
    document.body.appendChild(d);
    d.showModal();
    corpo.replaceChildren(h("p", { class: "mudo" }, "Procurando janelas…"));
    api.janelasListar().then((l) => { lista = l; sel = Math.max(0, l.findIndex((x) => atual && (x.valor_programa === atual.trim().toLowerCase() || x.titulo === atual))); if (!l.length) sel = -1; desenharLista(); })
      .catch((e) => corpo.replaceChildren(h("p", { class: "mudo" }, String(e?.message ?? e)), h("div", { class: "fim" }, h("button", { class: "btn", type: "button", onclick: () => fim(null) }, "Fechar"))));
  });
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

// Atalho: as teclas aparecem como teclas de teclado ("Ctrl + Shift + G"). "Mudar" espera você segurar
// Ctrl/Alt/Shift e apertar a tecla final (ou só uma tecla); Esc cancela. "Padrão" volta ao original.
function teclas(texto, ao_vivo = false) {
  const partes = String(texto || "").split(/\+(?=.)/).filter(Boolean);
  const caps = h("span", { class: "caps" });
  partes.forEach((p, i) => {
    if (i) caps.append(h("span", { class: "mais" }, "+"));
    caps.append(h("kbd", { class: ao_vivo ? "k seg" : "k" }, p));
  });
  if (ao_vivo) {
    if (partes.length) caps.append(h("span", { class: "mais" }, "+"));
    caps.append(h("kbd", { class: "k vaz" }, "?"));
  }
  return caps;
}

function atalho(titulo, ajuda, chave, atual, padrao) {
  const erro = h("div", { class: "erro-campo" });
  const caps = h("span", {}, teclas(atual));
  const aviso = h("div", { class: "aguarda", hidden: true }, h("i"), "Segure Ctrl, Alt ou Shift e aperte a tecla final. Uma tecla sozinha também vale. Esc cancela.");
  const mudar = h("button", { class: "btn" }, "Mudar");
  const volta = h("button", { class: "btn leve" }, "Padrão");
  const mostrar = (t, vivo) => caps.replaceChildren(teclas(t, vivo));
  const aplicar = async (nome) => {
    erro.textContent = "";
    if (await gravar(chave, nome, erro)) atual = nome;
    mostrar(atual, false);
  };
  mudar.onclick = async () => {
    erro.textContent = ""; mostrar("", true); aviso.hidden = false; mudar.disabled = volta.disabled = true;
    const solta = await api.aoEvento((e) => { if (e.tipo === "atalho") mostrar(e.texto, true); });
    try {
      const nome = await api.atalhoCapturar();
      if (nome) await aplicar(nome); else mostrar(atual, false);
    } catch (e) { erro.textContent = String(e?.message ?? e); mostrar(atual, false); }
    if (typeof solta === "function") solta();
    aviso.hidden = true; mudar.disabled = volta.disabled = false;
  };
  volta.onclick = () => aplicar(padrao);
  return linha(titulo, ajuda, h("div", {}, h("div", { class: "unid" }, caps, mudar, volta), aviso), erro);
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

// Cartão "Atualização": versão atual, procurar, instalar (com barra de progresso) e voltar à anterior.
function cartaoAtualizacao() {
  const res = h("div", { class: "res" });
  const notas = h("ul", { class: "notas" });
  const prog = h("div", { class: "barra-prog", hidden: true }, h("i"));
  const ver = h("div", { class: "ver" }, "Versão …");
  const bVer = h("button", { class: "btn" }, "Procurar atualização");
  const bIns = h("button", { class: "btn", hidden: true }, "Instalar");
  const bVol = h("button", { class: "btn leve", hidden: true }, "Voltar à versão anterior");
  const bDiag = h("button", { class: "btn leve", type: "button" }, "Copiar diagnóstico");
  const diag = h("textarea", { class: "campo largo", rows: 8, readonly: true, hidden: true, "aria-label": "Diagnóstico", style: "width:100%;font:12px ui-monospace,Consolas,monospace" });
  const msg = (t, tipo = "") => { res.textContent = t; res.className = `res ${tipo}`; };
  const ocupado = (sim) => { bVer.disabled = bIns.disabled = bVol.disabled = sim; };
  const oferta = (o) => {
    notas.replaceChildren(...linhasDeNotas(o.notas).map((t) => h("li", {}, t)));
    bIns.hidden = !o.nova;
    bIns.textContent = `Instalar a versão ${o.versao}`;
    const falhas = o.falhas ?? [];
    const recado = o.mensagem ? ` ${o.mensagem}` : "";
    if (o.nova) msg(`Há uma versão nova: ${o.versao}${o.obrigatoria ? " (obrigatória)" : ""}.${recado}`);
    else if (falhas.length) {
      // Uma fonte falhou: "sem versão nova" não prova que está atualizado, então não dizemos isso.
      msg(`⚠ Não consegui confirmar se há versão nova: ${falhas.join(" · ")}${recado} Clique em “Copiar diagnóstico” e envie ao suporte.`, "erro");
    } else msg(`Você já está na versão mais recente.${recado}`, "ok");
  };
  const carregar = async () => {
    try {
      const i = await api.atualizacaoInfo();
      ver.textContent = `Versão instalada: ${i.versao}`;
      bVol.hidden = !i.reverter;
      if (!i.servidor || !i.chave) { bVer.disabled = true; msg("Esta cópia foi compilada sem o endereço do site ou sem a chave do administrador: atualização desativada.", "erro"); }
      else if (i.oferta) oferta(i.oferta);
    } catch (e) { msg(String(e), "erro"); }
  };
  api.aoEvento((e) => {
    if (e.tipo !== "atualizacao" || !prog.isConnected) return;
    prog.hidden = false;
    prog.firstChild.style.width = `${e.total ? Math.min(100, Math.round((e.feito / e.total) * 100)) : 0}%`;
  });
  bVer.onclick = async () => {
    ocupado(true); msg("Procurando…");
    try { oferta(await api.atualizacaoVerificar()); } catch (e) { msg(String(e), "erro"); }
    ocupado(false);
  };
  const executar = (fazer, texto) => async () => {
    ocupado(true); msg(texto);
    try { await fazer(); msg("Reiniciando…", "ok"); } catch (e) { msg(String(e), "erro"); prog.hidden = true; }
    ocupado(false);
  };
  bDiag.onclick = async () => {
    try {
      const t = await api.atualizacaoDiagnostico();
      diag.value = t;
      try { await navigator.clipboard.writeText(t); diag.hidden = true; msg("Diagnóstico copiado. Cole numa mensagem para o suporte.", "ok"); }
      catch { diag.hidden = false; diag.select(); msg("Não consegui copiar sozinho: selecione o texto abaixo (Ctrl+C) e envie ao suporte."); }
    } catch (e) { msg(String(e), "erro"); }
  };
  bIns.onclick = executar(() => api.atualizacaoInstalar(), "Baixando e conferindo…");
  bVol.onclick = executar(() => api.atualizacaoReverter(), "Voltando à versão anterior…");
  carregar();
  return h("div", { class: "atu" }, ver, h("div", { class: "linha-atu" }, bVer, bIns, bVol, bDiag), prog, res, diag, notas);
}

function conteudo(c) {
  const nu = (k, p) => (typeof c[k] === "number" ? c[k] : p);
  const bo = (k, p) => (typeof c[k] === "boolean" ? c[k] : p);
  const tx = (k, p) => (typeof c[k] === "string" && c[k] ? c[k] : p);
  const A = {
    geral: [
      grupo("Jogo", "", 
        campoJanela(typeof c.janela === "string" ? c.janela : ""),
        interruptor("Conferir a janela antes de clicar", "Traz a janela do jogo para a frente e só clica se ela estiver ativa. Recomendado.", "checar_janela", bo("checar_janela", true))),
      grupo("Janela", "",
        interruptor("Ícone na bandeja", "Mostra um ícone perto do relógio (cinza parado, verde reproduzindo, amarelo pausado, vermelho gravando) com menu rápido. Com ele ligado, fechar a janela (X) só a esconde; use Sair no menu do ícone para encerrar.", "icone_bandeja", bo("icone_bandeja", true))),
      grupo("Aparência", "",
        opcao("Tema", "Cores da janela.", "tema", [["escuro", "Escuro"], ["claro", "Claro"]], c.tema === "claro" ? "claro" : "escuro"),
        opcao("Coordenadas do mouse", "Mostra a posição do mouse em tempo real, útil para conferir onde vai um clique.",
          "coordenadas", [["topo", "Topo"], ["rodape", "Rodapé"], ["oculto", "Não mostrar"]], ["topo", "oculto"].includes(c.coordenadas) ? c.coordenadas : "rodape")),
    ],
    gravacao: [
      grupo("Gravação", "",
        numero("Contagem antes de gravar", "Tempo para você ir até o jogo. Na reprodução e nas rotinas também.", "atraso", nu("atraso", 3), { min: 0, max: 60, passo: 1, unidade: "s", inteiro: true }),
        interruptor("Gravar o teclado", "Registra também as teclas apertadas, não só o mouse.", "teclado", bo("teclado", true)),
        interruptor("Gravar a roda do mouse", "Registra também o scroll (rolar para cima ou para baixo) e o repete na reprodução. Desligado, a roda é ignorada.", "gravar_roda", bo("gravar_roda", true))),
      grupo("Reprodução", "",
        numero("Velocidade", "1 = igual à gravação; 2 = o dobro; 0,5 = metade.", "velocidade", nu("velocidade", 1), { min: 0.1, max: 5, passo: 0.1, unidade: "×" }),
        numero("Pausa entre voltas", "Espera entre uma volta e outra no modo repetir.", "pausa_loop", nu("pausa_loop", 1), { min: 0, max: 3600, passo: 0.5, unidade: "s" })),
    ],
    atalhos: [
      grupo("Atalhos de teclado", "Funcionam mesmo com o jogo em primeiro plano. Clique em Mudar e aperte a tecla (ou Ctrl/Alt/Shift + tecla) que quiser.",
        atalho("Pausar / continuar", "Pausa a reprodução e continua de onde parou.", "atalho_pausar", tx("atalho_pausar", "F8"), "F8"),
        atalho("Parar", "Para a gravação ou a reprodução.", "atalho_parar", tx("atalho_parar", "F9"), "F9"),
        atalho("Iniciar / parar gravação", "Age no script marcado na página Gravar; apertar de novo termina.", "atalho_gravar", tx("atalho_gravar", "F10"), "F10"),
        atalho("Iniciar / parar reprodução", "Reproduz o script marcado, do jeito escolhido na página Gravar; apertar de novo para.", "atalho_reproduzir", tx("atalho_reproduzir", "F11"), "F11"),
        atalho("Próximo passo (editor de script)", "Com o editor aberto e o jogo à frente, executa o próximo evento do script e avança a seleção.", "atalho_passo", tx("atalho_passo", "F6"), "F6"),
        texto("Teclas opostas (botão Voltar do editor)", "Pares que o Voltar usa para desfazer o movimento: segura a oposta pelo mesmo tempo. Separe por vírgula; use ↔ entre as duas.", "teclas_opostas", tx("teclas_opostas", "W↔S, A↔D, Cima↔Baixo, Esquerda↔Direita"), "W↔S, A↔D")),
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
    jogos: [grupo("Ferramentas", "Recortar botões, mapa das regras, calibrar e diagnóstico do jogo em uso.", montarFerramentas(estado.atual === "parado"))],
    manutencao: [grupo("Atualização", "O programa confere a assinatura do administrador antes de instalar.",
      interruptor("Procurar atualização ao abrir", "Só avisa; nunca instala sozinho.", "atualizar_ao_abrir", bo("atualizar_ao_abrir", true)),
      cartaoAtualizacao())],
  };
  return A;
}

function seletorLayout() {
  const b = (id, titulo) => h("button", { class: layout === id ? "on" : "", title: titulo, "aria-label": titulo, "aria-pressed": layout === id,
    onclick: () => { layout = id; lembrar("layout", id); desenhar(); } }, svg(ICONES[id]));
  return h("div", { class: "vis" }, h("div", { class: "seg" }, b("abas", "Layout em abas"), b("lista", "Layout em lista")));
}

function desenhar() {
  if (abortadaAtual()) return;
  const c = { ...todas, ...configAtual() };
  const A = conteudo(c);
  const topo = h("div", { class: "cfg-topo" }, h("h1", {}, "Configurações"), seletorLayout());
  if (layout === "lista") {
    // tudo numa coluna só, na ordem das abas
    raiz.replaceChildren(h("div", { class: "pg" }, topo, ...ABAS.flatMap(([k]) => A[k]).flat()));
    return;
  }
  raiz.replaceChildren(h("div", { class: "pg" }, topo,
    h("div", { class: "abas", role: "tablist" }, ABAS.map(([k, t]) =>
      h("button", { class: k === aba ? "on" : "", role: "tab", "aria-selected": k === aba, onclick: () => { aba = k; lembrar("aba", k); desenhar(); } }, t))),
    h("div", { class: "aba-corpo" }, ...A[aba].flat())));
}

export async function montar(area, abortada = () => false) {
  raiz = area;
  abortadaAtual = abortada;
  todas = await api.config();
  if (abortada()) return;
  aplicarConfig(todas);
  desenhar();
}
