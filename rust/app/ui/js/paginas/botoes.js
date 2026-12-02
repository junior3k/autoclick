// Página Botões: as imagens da pasta do jogo e as regras do botoes.json. Dois jeitos de mostrar:
// "simples" (padrão, como no canvas: uma linha por botão com Editar) e "completo" (lista + formulário lado a lado).
import { api } from "../api.js";
import { estado } from "../estado.js";
import { h } from "../util.js";
import { calibrarCinza, escolherDestino, mostrarMapa, recortarNovo } from "./ferramentas.js";

const ICONES = {
  simples: [["path", { d: "M4 7h16M4 12h16M4 17h16" }]],
  completo: [["rect", { x: 3, y: 4, width: 18, height: 16, rx: 2 }], ["path", { d: "M10 4v16" }]],
};
const ACOES = [["clicar", "clicar"], ["arrastar", "arrastar"], ["inicio", "início"], ["ancora", "âncora"], ["marcador", "marcador"], ["erro", "erro"]];
const DESCRICAO = {
  clicar: "Clica no botão quando ele aparece.",
  arrastar: "Segura o botão e solta no destino (ex.: colocar uma torre).",
  inicio: "Marca o começo de uma partida: zera os contadores. Nunca é clicado.",
  ancora: "Imagem de referência do mapa (acompanha a câmera). Nunca é clicada.",
  marcador: "Só serve para as condições “só se à vista”, “ignorar se” e “etapa”. Nunca é clicado.",
  erro: "Tela de erro ou desconexão: avisa, para o programa ou tenta reconectar.",
};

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

function lembrar(k, v) {
  try { if (v === undefined) return localStorage.getItem(`bot_${k}`); localStorage.setItem(`bot_${k}`, v); } catch { /* sem armazenamento */ }
  return null;
}

let raiz, dados, modo = lembrar("layout") === "completo" ? "completo" : "simples";
let editando = null; // nome do botão em edição (layout simples: tela de edição; completo: o selecionado)
const miniaturas = new Map();
let menuAberto = null;
document.addEventListener("click", (e) => { const m = menuAberto; if (m && m.menu.isConnected && !m.menu.contains(e.target) && e.target !== m.abrir) m.menu.hidden = true; });

async function miniatura(nome) {
  if (!miniaturas.has(nome)) {
    miniaturas.set(nome, api.botoesObter(nome).then((o) => o.imagem?.miniatura ?? null).catch(() => null));
  }
  return miniaturas.get(nome);
}

function thumb(nome, grande = false) {
  const el = h("span", { class: grande ? "bth grande" : "bth" }, "img");
  miniatura(nome).then((src) => { if (src) { el.textContent = ""; el.append(h("img", { src, alt: "" })); } });
  return el;
}

// ------------------------------------------------------------------ editor
function seg(valores, atual, aoMudar, rotulo) {
  const el = h("div", { class: "seg", role: "radiogroup", "aria-label": rotulo });
  const desenhar = (v) => el.replaceChildren(...valores.map(([k, t]) => h("button", { type: "button", class: k === v ? "on" : "", role: "radio", "aria-checked": k === v, onclick: () => { desenhar(k); aoMudar(k); } }, t)));
  desenhar(atual);
  return el;
}

function linha(titulo, ajuda, controle) {
  return h("div", { class: "cp" }, h("label", {}, titulo), h("div", { class: "cp-ctl" }, controle), ajuda && h("div", { class: "dica" }, ajuda));
}

async function editor(nome, aoSalvar, aoVoltar) {
  const o = await api.botoesObter(nome);
  const f = { ...o.campos }; // campos de texto, como o Python
  const lista = h("datalist", { id: "bot-outros" }, o.outros.map((n) => h("option", { value: n })));
  const secoes = {};
  const erro = h("div", { class: "erro-campo", role: "alert" });
  const mostrar = () => {
    const a = f.acao;
    secoes.quando.hidden = false;
    secoes.arrastar.hidden = a !== "arrastar";
    secoes.erro.hidden = a !== "erro";
    secoes.fj.hidden = f.dest_tipo !== "janela"; secoes.ff.hidden = f.dest_tipo !== "fixo"; secoes.fa.hidden = f.dest_tipo !== "ancora";
    secoes.recon.hidden = f.ao_ver !== "reconectar";
    secoes.desc.textContent = DESCRICAO[a] ?? "";
  };
  const texto = (k, { largo = false, dica = "", lista: l } = {}) => h("input", { class: largo ? "campo largo" : "campo", type: "text", value: f[k], placeholder: dica, spellcheck: false, list: l, "aria-label": k, oninput: (e) => { f[k] = e.target.value; } });
  const num = (k, passo = 1, min, max) => h("input", { class: "campo", type: "number", value: f[k], step: passo, min, max, "aria-label": k, oninput: (e) => { f[k] = e.target.value; } });
  const liga = (k, titulo) => h("label", { class: "chave" }, h("input", { type: "checkbox", checked: f[k] === "1", "aria-label": titulo, onchange: (e) => { f[k] = e.target.checked ? "1" : "0"; } }), h("span", { class: "trilho" }));
  const escolha = (k, valores, rotulo) => {
    const s = h("select", { class: "campo largo", "aria-label": rotulo, onchange: (e) => { f[k] = e.target.value; } }, valores.map(([v, t]) => h("option", { value: v, selected: v === f[k] }, t)));
    return s;
  };
  secoes.desc = h("div", { class: "dica" });
  secoes.ff = h("div", { class: "unid" }, num("dest_x"), h("span", { class: "mudo" }, ","), num("dest_y"));
  secoes.fj = h("div", { class: "unid" }, texto("dest_fx"), h("span", { class: "mudo" }, ","), texto("dest_fy"), h("span", { class: "mudo" }, "(0 a 1: 0.5 = meio)"));
  secoes.fa = h("div", { class: "unid" }, texto("dest_ancora", { lista: "bot-outros" }), h("span", { class: "mudo" }, "desloca"), num("dest_dx"), h("span", { class: "mudo" }, ","), num("dest_dy"));
  secoes.recon = linha("Reconectar com o botão", "Opcional: o botão (regra “clicar”) que reconecta ou fecha o aviso.", texto("reconectar_com", { lista: "bot-outros" }));
  secoes.quando = h("section", { class: "cx" }, h("h3", {}, "Quando e quanto"),
    linha("Clicar sozinho", "“sim” = clica assim que aparece, até durante a reprodução.", seg([["padrão", "padrão"], ["sim", "sim"], ["não", "não"]], f.auto_detect, (v) => { f.auto_detect = v; }, "Clicar sozinho")),
    linha("Vezes por partida", "0 = quantas vezes aparecer.", num("vezes", 1, 0)),
    linha("Intervalo mínimo", "Vazio = usa o padrão. Ex.: 2 para clicar no máximo a cada 2 s.", h("div", { class: "unid" }, texto("intervalo"), h("span", { class: "mudo" }, "s"))),
    linha("Deslocar o clique", "Mexe o ponto do clique em relação ao centro do botão (px).", h("div", { class: "unid" }, num("off_x"), h("span", { class: "mudo" }, "×"), num("off_y"))),
    linha("Reinicia o ciclo", "Ex.: o botão “Jogar novamente”.", liga("reiniciar_loop", "Reinicia o ciclo")),
    linha("Escolher UM entre vários", "Para 3 cartas parecidas: clica em uma só por aparição.", escolha("escolha", [["", "—"], ["primeiro", "primeiro"], ["ultimo", "último"], ["aleatorio", "aleatório"]], "Escolher um")),
    linha("Grupo da escolha", "Botões diferentes com o mesmo grupo disputam a mesma escolha.", texto("grupo")));
  secoes.cond = h("section", { class: "cx" }, h("h3", {}, "Condições"),
    linha("Só se estiver à vista", "Nomes de outros botões, separados por vírgula.", texto("requer", { largo: true, lista: "bot-outros" })),
    linha("Ignorar se estiver à vista", "", texto("ignorar_se", { largo: true, lista: "bot-outros" })),
    linha("Só nesta etapa do jogo", "Etapas definidas em “Etapas do jogo”.", texto("etapa", { lista: "bot-etapas" })));
  const parado = () => estado.atual === "parado";
  const recarregarAqui = async () => { dados = await api.botoesListar(); miniaturas.delete(nome); desenhar_pagina(); };
  const comRegra = async (fn) => { // como no Python: grava a regra antes, para a ferramenta enxergar os campos atuais
    erro.textContent = "";
    try { await api.botoesSalvar(nome, f); await fn(); } catch (e) { erro.textContent = String(e?.message ?? e); }
  };
  const bDest = h("button", { class: "btn principal", type: "button", disabled: !parado() || !o.imagem, title: "Esconde o programa, tira a foto e você clica onde o botão deve ser solto.",
    onclick: () => comRegra(() => escolherDestino(nome, f.dest_tipo === "ancora" ? (f.dest_ancora ?? "").trim() : "", recarregarAqui)) }, "Definir destino clicando na tela");
  const bCal = h("button", { class: "btn", type: "button", disabled: !parado() || !o.imagem, title: "Mede o botão normal e cinza para achar a queda de saturação.",
    onclick: () => comRegra(() => calibrarCinza(nome, recarregarAqui)) }, "Calibrar cinza");
  secoes.arrastar = h("section", { class: "cx" }, h("h3", {}, "Arrastar e soltar"), h("p", { class: "sub" }, "Para onde levar o botão (ex.: colocar uma torre)."),
    linha("Tipo de destino", "fração da janela = acompanha a janela; âncora = acompanha a câmera; fixo = ponto da tela.",
      seg([["nenhum", "nenhum"], ["fixo", "fixo"], ["janela", "fração da janela"], ["ancora", "âncora"]], f.dest_tipo, (v) => { f.dest_tipo = v; mostrar(); }, "Tipo de destino")),
    linha("Destino", "", h("div", {}, secoes.ff, secoes.fj, secoes.fa)),
    linha("Confirmar que ficou cinza", "Depois de arrastar, confere se o botão escureceu.", liga("confirmar_cinza", "Confirmar cinza")),
    linha("Queda de saturação", "Cinza = cor caiu para esta fração (0.5 = metade).", texto("queda")),
    linha("Tentativas", "", num("tentativas", 1, 1, 20)),
    linha("Esperar antes de conferir", "Em segundos.", texto("espera_conf")),
    h("div", { class: "grupo-btn" }, bDest, bCal));
  secoes.erro = h("section", { class: "cx" }, h("h3", {}, "Tela de erro"),
    linha("Ao ver esta tela", "parar = encerra · reconectar = recomeça a partida (até 5 vezes em 10 min).", seg([["avisar", "avisar"], ["parar", "parar"], ["reconectar", "reconectar"]], f.ao_ver, (v) => { f.ao_ver = v; mostrar(); }, "Ao ver")),
    secoes.recon);
  const salvar = h("button", { class: "btn principal", type: "button", onclick: async () => {
    erro.textContent = "";
    try { await api.botoesSalvar(nome, f); await aoSalvar(); } catch (e) { erro.textContent = String(e?.message ?? e); }
  } }, "Salvar regra");
  const remover = h("button", { class: "btn leve", type: "button", hidden: !o.tem_regra, onclick: async () => {
    if (!confirm(`Remover a regra de “${nome}”? A imagem continua na pasta.`)) return;
    try { await api.botoesRemover(nome); await aoSalvar(true); } catch (e) { erro.textContent = String(e?.message ?? e); }
  } }, "Remover regra");
  const img = o.imagem;
  const cab = h("div", { class: "bcab" }, thumb(nome, true),
    h("div", {}, h("div", { class: "bnome" }, nome),
      h("div", { class: "mudo" }, img ? `${img.arquivo}${img.largura ? ` · ${img.largura} × ${img.altura} px` : ""}` : "⚠ Não há imagem com esse nome na pasta de botões."),
      !o.tem_regra && h("div", { class: "mudo" }, "Este botão ainda não tem regra: configure e salve.")));
  const corpo = h("div", { class: "beditor" }, aoVoltar && h("button", { class: "btn leve voltar", type: "button", onclick: aoVoltar }, "← Botões"), cab,
    h("section", { class: "cx" }, h("h3", {}, "O que fazer"), linha("Ação", null, seg(ACOES, f.acao, (v) => { f.acao = v; mostrar(); }, "Ação")), secoes.desc),
    secoes.quando, secoes.cond, secoes.arrastar, secoes.erro,
    h("datalist", { id: "bot-etapas" }, o.etapas.map((n) => h("option", { value: n }))), lista,
    erro, h("div", { class: "bbarra" }, salvar, remover));
  mostrar();
  return corpo;
}

// ------------------------------------------------------------------ etapas
function dialogoEtapas() {
  const itens = dados.etapas.map((e) => ({ ...e }));
  const erro = h("div", { class: "erro-campo", role: "alert" });
  const corpo = h("div", { class: "etapas" });
  const fechar = () => fundo.remove();
  const desenhar = () => {
    corpo.replaceChildren(...itens.map((e, i) => h("div", { class: "etapa" },
      ...[["etapa", "Nome"], ["quando", "Aparece quando (botões)"], ["timeout", "Limite (s)"]].map(([k, t]) => h("label", {}, h("span", { class: "mudo" }, t), h("input", { class: "campo", type: "text", value: e[k] ?? "", oninput: (ev) => { e[k] = ev.target.value; } }))),
      h("label", {}, h("span", { class: "mudo" }, "Se estourar"), h("select", { class: "campo", onchange: (ev) => { e.ao_estourar = ev.target.value; } },
        ["avisar", "parar", "reiniciar"].map((v) => h("option", { value: v, selected: v === (e.ao_estourar ?? "avisar") }, v)))),
      h("button", { class: "btn leve", type: "button", onclick: () => { itens.splice(i, 1); desenhar(); } }, "Remover"))));
    if (!itens.length) corpo.append(h("p", { class: "mudo" }, "Nenhuma etapa. A etapa atual é a última cujo botão apareceu."));
  };
  desenhar();
  const fundo = h("div", { class: "modal-fundo", role: "dialog", "aria-modal": "true" }, h("div", { class: "modal largo" },
    h("h2", {}, "Etapas do jogo"),
    h("p", { class: "mudo" }, "A etapa atual é a última cujo botão apareceu. Use para só clicar certos botões em certas fases e para avisar/parar se uma fase demorar demais."),
    corpo, erro,
    h("div", { class: "modal-fim" },
      h("button", { class: "btn leve", type: "button", onclick: () => { itens.push({ etapa: "", quando: "", timeout: "", ao_estourar: "avisar" }); desenhar(); } }, "+ Etapa"),
      h("button", { class: "btn leve", type: "button", onclick: fechar }, "Cancelar"),
      h("button", { class: "btn principal", type: "button", onclick: async () => {
        try { dados = await api.botoesFluxoSalvar(itens); fechar(); desenhar_pagina(); } catch (e) { erro.textContent = String(e?.message ?? e); }
      } }, "Salvar"))));
  document.body.append(fundo);
}

function dialogoValidar(problemas) {
  const fechar = () => fundo.remove();
  const fundo = h("div", { class: "modal-fundo", role: "dialog", "aria-modal": "true", onclick: (e) => { if (e.target === fundo) fechar(); } }, h("div", { class: "modal largo" },
    h("h2", {}, "Validar botoes.json"),
    problemas.length ? h("ul", { class: "problemas" }, problemas.map((p) => h("li", { class: p.nivel }, `${p.nivel === "erro" ? "✖" : "⚠"} ${p.msg}`)))
      : h("p", { class: "ok" }, "✔ Nada de errado encontrado."),
    h("div", { class: "modal-fim" }, h("button", { class: "btn principal", type: "button", onclick: fechar }, "Fechar"))));
  document.body.append(fundo);
}

async function dialogoVisao() {
  const fechar = () => { document.removeEventListener("keydown", esc); fundo.remove(); };
  const esc = (e) => { if (e.key === "Escape") fechar(); };
  document.addEventListener("keydown", esc);
  const corpo = h("div", { class: "visao-corpo" }, h("p", { class: "mudo" }, "Tirando uma foto da janela e procurando os botões…"));
  const fundo = h("div", { class: "modal-fundo", role: "dialog", "aria-modal": "true", onclick: (e) => { if (e.target === fundo) fechar(); } }, h("div", { class: "modal largo visao" },
    h("h2", {}, "Testar visão"), corpo,
    h("div", { class: "modal-fim" }, h("button", { class: "btn principal", type: "button", onclick: fechar }, "Fechar"))));
  document.body.append(fundo);
  try {
    const r = await api.visaoTestar();
    corpo.replaceChildren(
      h("p", { class: "mudo" }, `Foto: ${r.origem}, ${r.largura}×${r.altura}. Levou ${r.ms} ms.${r.escala ? ` Escala dos botões: ${Math.round(r.escala * 100)}%.` : ""} Confiança mínima: ${r.confianca}.`),
      h("img", { class: "visao-img", src: r.imagem, alt: "Captura com os botões achados marcados em verde" }),
      r.achados.length ? h("ul", { class: "problemas" }, r.achados.map((a) => h("li", { class: "ok" }, `✔ ${a.nome} — confiança ${a.confianca} em (${a.x}, ${a.y})`))) : h("p", { class: "aviso" }, "Nenhum botão foi achado."),
      r.nao_achados.length ? h("p", { class: "mudo" }, `Não achados: ${r.nao_achados.join(", ")}`) : false,
      r.ignorados.length ? h("p", { class: "aviso" }, `Imagens que não consegui ler (salve como PNG): ${r.ignorados.join("; ")}`) : false);
  } catch (e) {
    corpo.replaceChildren(h("p", { class: "aviso" }, String(e?.message ?? e)));
  }
}

function dialogoTexto() {
  const fechar = () => { document.removeEventListener("keydown", esc); fundo.remove(); };
  const esc = (e) => { if (e.key === "Escape") fechar(); };
  document.addEventListener("keydown", esc);
  const campo = h("input", { type: "text", class: "campo", placeholder: "Ex.: Jogar, Novo jogo", "aria-label": "Texto a procurar", value: lembrar("texto") ?? "" });
  const corpo = h("div", { class: "visao-corpo" }, h("p", { class: "mudo" }, "Digite o texto que aparece num botão (vários separados por vírgula) e clique em Procurar. A leitura usa o OCR do próprio Windows."));
  const procurar = h("button", { class: "btn principal", type: "button" }, "Procurar");
  const rodar = async () => {
    lembrar("texto", campo.value);
    procurar.disabled = true;
    corpo.replaceChildren(h("p", { class: "mudo" }, "Lendo o texto da janela…"));
    try {
      const r = await api.visaoTexto(campo.value);
      corpo.replaceChildren(
        h("p", { class: "mudo" }, `Foto: ${r.origem}, ${r.largura}×${r.altura}. Levou ${r.ms} ms.`),
        h("img", { class: "visao-img", src: r.imagem, alt: "Captura com os textos achados marcados em verde" }),
        r.achados.length ? h("ul", { class: "problemas" }, r.achados.map((a) => h("li", { class: "ok" }, `✔ “${a.nome}” em (${a.x}, ${a.y})`))) : h("p", { class: "aviso" }, "Nenhum texto foi achado."),
        r.nao_achados.length ? h("p", { class: "mudo" }, `Não achados: ${r.nao_achados.join(", ")}`) : false,
        h("details", {}, h("summary", {}, `Palavras que o OCR leu (${r.lidas.length})`), h("p", { class: "mudo" }, r.lidas.join(", ") || "(nenhuma)")));
    } catch (e) {
      corpo.replaceChildren(h("p", { class: "aviso" }, String(e?.message ?? e)));
    }
    procurar.disabled = false;
  };
  procurar.addEventListener("click", rodar);
  campo.addEventListener("keydown", (e) => { if (e.key === "Enter") rodar(); });
  const fundo = h("div", { class: "modal-fundo", role: "dialog", "aria-modal": "true", onclick: (e) => { if (e.target === fundo) fechar(); } }, h("div", { class: "modal largo visao" },
    h("h2", {}, "Testar texto (OCR)"), campo, corpo,
    h("div", { class: "modal-fim" }, procurar, h("button", { class: "btn leve", type: "button", onclick: fechar }, "Fechar"))));
  document.body.append(fundo);
  campo.focus();
}

// ------------------------------------------------------------------ página
function seletor() {
  const b = (id, titulo) => h("button", { class: modo === id ? "on" : "", title: titulo, "aria-label": titulo, "aria-pressed": modo === id,
    onclick: () => { modo = id; lembrar("layout", id); editando = modo === "completo" ? (editando ?? dados.itens[0]?.nome ?? null) : null; desenhar_pagina(); } }, svg(ICONES[id]));
  return h("div", { class: "vis" }, h("div", { class: "seg" }, b("simples", "Layout simples"), b("completo", "Layout completo")));
}

function menuMais() {
  const item = (t, fn, off) => h("button", { type: "button", role: "menuitem", disabled: off, onclick: () => { menu.hidden = true; fn(); } }, t);
  const menu = h("div", { class: "menu", role: "menu", hidden: true },
    item("Validar", async () => dialogoValidar(await api.botoesValidar())),
    item("Testar visão…", dialogoVisao),
    item("Testar texto (OCR)…", dialogoTexto),
    item("Etapas do jogo…", dialogoEtapas),
    item("Abrir pasta das imagens", () => api.botoesAbrirPasta().catch((e) => alert(String(e?.message ?? e)))),
    item("Desfazer", async () => { dados = await api.botoesDesfazer(false); desenhar_pagina(); }, !dados.desfazer),
    item("Refazer", async () => { dados = await api.botoesDesfazer(true); desenhar_pagina(); }, !dados.refazer));
  const abrir = h("button", { class: "btn", type: "button", "aria-haspopup": "menu", onclick: () => { menu.hidden = !menu.hidden; } }, "Mais ▾");
  menuAberto = { menu, abrir };
  return h("div", { class: "mais" }, abrir, menu);
}

function linhaDoBotao(it, selecionado) {
  const sem = !it.regra;
  const acoes = h("button", { class: "btn", type: "button", onclick: () => { editando = it.nome; desenhar_pagina(); } }, "Editar");
  if (modo === "completo") {
    return h("button", { class: `bitem${selecionado ? " on" : ""}${sem ? " sem" : ""}`, type: "button", onclick: () => { editando = it.nome; desenhar_pagina(); } },
      thumb(it.nome), h("b", {}, it.nome), h("span", { class: `tag${sem || !it.imagem ? " av" : ""}` }, sem ? "sem regra" : it.acao));
  }
  return h("div", { class: `row${sem ? " sem" : ""}` }, thumb(it.nome), h("b", {}, it.nome),
    h("span", { class: "mudo" }, it.resumo, !it.imagem && it.regra ? " · ⚠ falta a imagem" : ""), h("span", { class: "grp" }, acoes));
}

function botoesDeFerramenta() {
  const agir = async (b, fn) => {
    b.disabled = true;
    try { await fn(); } catch (e) { alert(String(e?.message ?? e)); }
    b.disabled = estado.atual !== "parado";
  };
  const bMapa = h("button", { class: "btn", type: "button", disabled: estado.atual !== "parado", title: "Foto do jogo com a caixa de cada botão reconhecido e os destinos dos arrastos.", onclick: () => agir(bMapa, mostrarMapa) }, "Mapa");
  const bRec = h("button", { class: "btn principal", type: "button", disabled: estado.atual !== "parado", title: "Recorta da tela a imagem de um botão novo.",
    onclick: () => agir(bRec, () => recortarNovo(async (nome) => { dados = await api.botoesListar(); miniaturas.delete(nome); editando = nome; desenhar_pagina(); })) }, "+ Recortar novo botão");
  return h("div", { class: "grp" }, bMapa, bRec);
}

async function desenhar_pagina() {
  const topo = h("div", { class: "cfg-topo" }, h("h1", {}, "Botões"), h("div", { class: "bdir" }, botoesDeFerramenta(), seletor(), menuMais()));
  const sub = h("div", { class: "mudo" }, dados.erro ? `⚠ ${dados.erro}` : `Jogo: ${dados.jogo} · ${dados.itens.length} ${dados.itens.length === 1 ? "botão" : "botões"} · pasta ${dados.pasta}`);
  const vazio = h("div", { class: "mudo" }, "Nenhum botão ainda. Clique em “+ Recortar novo botão” para criar o primeiro a partir da tela do jogo (ou coloque PNGs em “Abrir pasta das imagens”, no menu Mais).");
  const depois = async (removido) => { dados = await api.botoesListar(); if (removido) editando = modo === "completo" ? (dados.itens[0]?.nome ?? null) : null; else if (modo === "simples") editando = null; miniaturas.delete(editando); desenhar_pagina(); };
  if (modo === "simples") {
    if (editando) {
      raiz.replaceChildren(h("div", { class: "pg" }, topo, await editor(editando, depois, () => { editando = null; desenhar_pagina(); })));
      return;
    }
    raiz.replaceChildren(h("div", { class: "pg" }, topo, sub, ...(dados.itens.length ? dados.itens.map((it) => linhaDoBotao(it, false)) : [vazio])));
    return;
  }
  if (!editando && dados.itens.length) editando = dados.itens[0].nome;
  const direita = editando ? await editor(editando, depois, null) : h("div", { class: "mudo" }, "Selecione um botão.");
  raiz.replaceChildren(h("div", { class: "pg" }, topo, sub,
    h("div", { class: "bgrade" }, h("div", { class: "blista" }, ...(dados.itens.length ? dados.itens.map((it) => linhaDoBotao(it, it.nome === editando)) : [vazio])), direita)));
}

export async function montar(area) {
  raiz = area;
  editando = null;
  dados = await api.botoesListar();
  desenhar_pagina();
}
