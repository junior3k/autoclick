// Aba Ferramentas: recortar um botão, definir o destino de um arrasto e calibrar o cinza.
// A foto é tirada pelo programa (que se esconde durante a espera); aqui se escolhe o retângulo ou o ponto.
import { api } from "../api.js";
import { h } from "../util.js";
import { confirmar, pedirNome } from "../dialogos.js";

const erroTexto = (e) => String(e?.message ?? e);

/** Os três passos da calibração do cinza (normal, cinza, hover), usados na aba Ferramentas e na página Botões. */
function painelCalibrar({ nome, atraso, parado, aviso, ocupado, aoGravar }) {
  const med = { normal: null, cinza: null, hover: null };
  const saida = h("div", { class: "ferr-res", role: "status" });
  const gravar = h("button", { class: "btn pri", type: "button", disabled: true }, "Gravar na regra");
  const linhas = {};
  const passos = [["normal", "1. Normal", "Deixe o botão colorido (normal) e à vista."], ["cinza", "2. Cinza", "Deixe o botão cinza (como fica quando não dá para usar)."], ["hover", "3. Hover (opcional)", "Ponha o mouse em cima do botão normal depois de clicar: você tem a espera para isso."]];
  async function recalcular() {
    gravar.disabled = true;
    if (med.normal == null || med.cinza == null) { saida.replaceChildren(); return; }
    const r = await api.ferrQueda(nome(), med.normal, med.cinza, med.hover, false);
    saida.replaceChildren(r.valor == null ? false : h("div", { class: "ferr-bom" }, `Recomendado: queda_saturacao = ${String(r.valor).replace(".", ",")}`), ...r.avisos.map((a) => h("div", { class: "ferr-aviso" }, "⚠ ", a)));
    gravar.disabled = r.valor == null || !parado;
  }
  const botoesPasso = passos.map(([id, titulo, dica]) => {
    const valor = h("span", { class: "mudo" }, "—");
    linhas[id] = valor;
    const b = h("button", { class: "btn leve", type: "button", disabled: !parado, title: dica, onclick: () => ocupado(b, async () => {
      if (!nome()) throw new Error("Escolha o botão.");
      if (id !== "normal" && med.normal == null) throw new Error("Meça primeiro o passo 1 (normal).");
      const r = await api.ferrMedir(nome(), id, atraso());
      med[id] = r.saturacao; valor.textContent = `saturação ${String(r.saturacao).replace(".", ",")}`;
      if (id === "normal") { med.cinza = null; med.hover = null; linhas.cinza.textContent = "—"; linhas.hover.textContent = "—"; }
      await recalcular();
    }) }, "Medir");
    return h("div", { class: "ferr-passo" }, h("div", {}, h("strong", {}, titulo), h("div", { class: "mudo" }, dica)), valor, b);
  });
  gravar.onclick = async () => {
    try {
      const r = await api.ferrQueda(nome(), med.normal, med.cinza, med.hover, true);
      aviso.textContent = r.gravado ? `Gravado em “${nome()}”.` : "Nada para gravar.";
      if (r.gravado) aoGravar?.();
    } catch (e) { aviso.textContent = erroTexto(e); }
  };
  const zerar = () => { med.normal = med.cinza = med.hover = null; Object.values(linhas).forEach((l) => { l.textContent = "—"; }); saida.replaceChildren(); gravar.disabled = true; };
  return { passos: botoesPasso, saida, gravar, zerar };
}

// ---- Usadas também pela página Botões (cada uma abre a sua janela e avisa quando algo mudou no botoes.json)

/** Pede o nome, tira a foto e deixa recortar. `aoCriar(nome)` roda ao fechar a janela depois de salvar. */
export async function recortarNovo(aoCriar) {
  const nome = (await pedirNome("Novo botão", "Nome da imagem do botão (ex.: maximo). Ela será salva na pasta do jogo.")) ?? "";
  if (!nome) return;
  const info = await api.ferrInfo();
  const foto = await api.ferrCapturar(info.atraso);
  janelaDaFoto({ foto, titulo: `Recortar “${nome}”`, modo: "retangulo", rotuloOk: `Salvar ${nome}.png`, aoFeito: () => aoCriar?.(nome), aoOk: async (s) => {
    let r = await api.ferrRecortar(nome, s.x, s.y, s.w, s.h, false);
    if (r.existe) {
      if (!(await confirmar(`Substituir “${nome}.png”?`, "Já existe uma imagem com esse nome neste jogo.", { ok: "Substituir", perigo: true }))) return "cancelar";
      r = await api.ferrRecortar(nome, s.x, s.y, s.w, s.h, true);
    }
    const casou = r.ocorrencias === 1 ? `casou 1× na tela (certeza ${String(r.certeza).replace(".", ",")})` : `casou ${r.ocorrencias}× na tela`;
    return { texto: `Salvo: ${nome}.png (${r.largura}×${r.altura} px), ${casou}.`, avisos: r.avisos, bom: r.avisos.length ? "" : "recorte bom (único, com textura e tamanho razoável)." };
  } });
}

export async function mostrarMapa() {
  const info = await api.ferrInfo();
  janelaDoMapa(await api.ferrMapa(info.atraso));
}

/** Tira a foto e deixa clicar no destino do arrasto de `nome`. `aoFim()` roda ao fechar a janela depois de gravar. */
export async function escolherDestino(nome, ancora, aoFim) {
  const info = await api.ferrInfo();
  const foto = await api.ferrCapturar(info.atraso);
  janelaDaFoto({ foto, titulo: `Destino do arrasto de “${nome}”`, modo: "ponto", rotuloOk: "Gravar destino", aoFeito: aoFim, aoOk: async (s) => {
    const r = await api.ferrDestino(nome, s.x, s.y, ancora || null);
    return { texto: `Destino gravado ${r.como}: ${JSON.stringify(r.destino)}`, bom: "pronto." };
  } });
}

/** Janela dos três passos da calibração do cinza para `nome`. `aoFim()` roda ao fechar se algo foi gravado. */
export async function calibrarCinza(nome, aoFim) {
  const info = await api.ferrInfo();
  const d = h("dialog", { class: "ferr-modal", "aria-label": "Calibrar o cinza" });
  const aviso = h("div", { class: "mudo", role: "status" });
  let gravou = false;
  const ocupado = async (botao, fn) => {
    botao.disabled = true; aviso.textContent = "Esperando para tirar a foto…";
    try { await fn(); aviso.textContent = ""; } catch (e) { aviso.textContent = erroTexto(e); }
    botao.disabled = false;
  };
  const cal = painelCalibrar({ nome: () => nome, atraso: () => info.atraso, parado: true, aviso, ocupado, aoGravar: () => { gravou = true; } });
  d.append(h("h2", {}, `Calibrar o cinza de “${nome}”`),
    h("p", { class: "mudo" }, `Mede o botão normal e cinza para achar o valor de queda_saturacao. Ao clicar em Medir, o programa se esconde e espera ${info.atraso} s (deixe o jogo como o passo pede).`),
    ...cal.passos, cal.saida, aviso, h("div", { class: "fim" }, h("button", { class: "btn", type: "button", onclick: () => d.close() }, "Fechar"), cal.gravar));
  d.addEventListener("close", () => { d.remove(); if (gravou) aoFim?.(); });
  document.body.appendChild(d);
  d.showModal();
}

/** Janela com a foto: arraste um retângulo ("retangulo") ou clique num ponto ("ponto"). `aoOk(sel)` devolve { texto, avisos? } ou lança erro. */
function janelaDaFoto({ foto, titulo, modo, rotuloOk, aoOk, aoFeito }) {
  const d = h("dialog", { class: "ferr-modal", "aria-label": titulo });
  const img = h("img", { class: "ferr-foto", src: foto.imagem, alt: "Foto da tela", draggable: false });
  const caixa = h("div", { class: "ferr-sel", hidden: true });
  const cruz = h("div", { class: "ferr-cruz", hidden: true });
  const palco = h("div", { class: "ferr-palco" }, img, caixa, cruz);
  const info = h("div", { class: "mudo", role: "status" }, modo === "retangulo" ? "Arraste um retângulo sobre o botão." : "Clique no lugar do destino.");
  const resultado = h("div", { class: "ferr-res" });
  const ok = h("button", { class: "btn pri", type: "button", disabled: true }, rotuloOk);
  const fechar = h("button", { class: "btn", type: "button", onclick: () => d.close() }, "Cancelar");
  let sel = null;
  let travado = false;
  let feito = false;

  const real = (ev) => {
    const r = img.getBoundingClientRect();
    const px = Math.min(Math.max(ev.clientX - r.left, 0), r.width);
    const py = Math.min(Math.max(ev.clientY - r.top, 0), r.height);
    return { x: Math.round(px * foto.largura / r.width), y: Math.round(py * foto.altura / r.height), vx: px, vy: py };
  };
  let ini = null;
  palco.addEventListener("pointerdown", (ev) => {
    if (travado) return;
    palco.setPointerCapture(ev.pointerId);
    ini = real(ev);
    if (modo === "ponto") marcarPonto(ini);
  });
  palco.addEventListener("pointermove", (ev) => {
    if (travado || !ini || modo !== "retangulo") return;
    const p = real(ev);
    const [x0, x1] = [Math.min(ini.x, p.x), Math.max(ini.x, p.x)];
    const [y0, y1] = [Math.min(ini.y, p.y), Math.max(ini.y, p.y)];
    sel = { x: x0, y: y0, w: x1 - x0, h: y1 - y0 };
    Object.assign(caixa.style, { left: Math.min(ini.vx, p.vx) + "px", top: Math.min(ini.vy, p.vy) + "px", width: Math.abs(p.vx - ini.vx) + "px", height: Math.abs(p.vy - ini.vy) + "px" });
    caixa.hidden = false;
    info.textContent = `Seleção: ${sel.w}×${sel.h} px`;
    ok.disabled = sel.w < 2 || sel.h < 2;
  });
  palco.addEventListener("pointerup", () => { ini = null; });
  function marcarPonto(p) {
    sel = { x: p.x, y: p.y };
    Object.assign(cruz.style, { left: p.vx + "px", top: p.vy + "px" });
    cruz.hidden = false;
    info.textContent = `Destino: x ${p.x}, y ${p.y} (na foto)`;
    ok.disabled = false;
  }
  ok.onclick = async () => {
    if (!sel || travado) return;
    ok.disabled = true; info.textContent = "Trabalhando…";
    try {
      const r = await aoOk(sel);
      if (r === "cancelar") { ok.disabled = false; info.textContent = "Escolha de novo."; return; }
      travado = true; feito = true;
      info.textContent = r.texto;
      resultado.replaceChildren(...(r.avisos ?? []).map((a) => h("div", { class: "ferr-aviso" }, "⚠ ", a)), r.bom ? h("div", { class: "ferr-bom" }, "✔ ", r.bom) : false);
      ok.hidden = true; fechar.textContent = "Fechar";
    } catch (e) { info.textContent = erroTexto(e); ok.disabled = false; }
  };
  d.append(h("h2", {}, titulo), h("p", { class: "mudo" }, `Foto: ${foto.origem}, ${foto.largura}×${foto.altura} px.`), palco, info, resultado, h("div", { class: "fim" }, fechar, ok));
  d.addEventListener("close", () => { d.remove(); if (feito) aoFeito?.(); });
  document.body.appendChild(d);
  d.showModal();
}

const CORES = { clicar: "#22c55e", arrastar: "#fb923c", inicio: "#d946ef", ancora: "#06b6d4", marcador: "#9ca3af", erro: "#ef4444" };

/** Janela do mapa: a foto com uma caixa por botão (cor = ação) e uma seta até o destino de cada arrasto. */
function janelaDoMapa(r) {
  const d = h("dialog", { class: "ferr-modal", "aria-label": "Mapa de regras" });
  const img = h("img", { class: "ferr-foto", src: r.imagem, alt: "Foto da tela", draggable: false });
  const tela = h("canvas", { class: "ferr-tela", "aria-hidden": "true" });
  const palco = h("div", { class: "ferr-palco semcursor" }, img, tela);
  function desenhar() {
    const w = img.clientWidth, hh = img.clientHeight;
    if (!w) return;
    tela.width = w; tela.height = hh;
    tela.style.width = w + "px"; tela.style.height = hh + "px";
    const k = w / r.largura, c = tela.getContext("2d");
    c.lineWidth = 2; c.font = "12px sans-serif";
    for (const a of r.achados) {
      const cor = CORES[a.acao] ?? CORES.clicar;
      c.strokeStyle = cor; c.fillStyle = cor;
      c.strokeRect(a.x * k, a.y * k, a.w * k, a.h * k);
      const txt = `${a.nome} [${a.acao}]${a.auto ? " auto" : ""}`;
      const tw = c.measureText(txt).width;
      c.fillStyle = "rgba(0,0,0,.65)"; c.fillRect(a.x * k, Math.max(0, a.y * k - 16), tw + 6, 15);
      c.fillStyle = cor; c.fillText(txt, a.x * k + 3, Math.max(11, a.y * k - 4));
    }
    for (const t of r.destinos) {
      if (t.x == null) continue;
      const [px, py] = [t.x * k, t.y * k];
      c.strokeStyle = t.visivel ? "#ef4444" : "#fb923c"; c.fillStyle = c.strokeStyle;
      if (t.de) {
        const [x0, y0] = [t.de[0] * k, t.de[1] * k];
        c.beginPath(); c.moveTo(x0, y0); c.lineTo(px, py); c.stroke();
        const ang = Math.atan2(py - y0, px - x0);
        c.beginPath(); c.moveTo(px, py); c.lineTo(px - 10 * Math.cos(ang - 0.4), py - 10 * Math.sin(ang - 0.4)); c.lineTo(px - 10 * Math.cos(ang + 0.4), py - 10 * Math.sin(ang + 0.4)); c.closePath(); c.fill();
      }
      c.beginPath(); c.moveTo(px - 10, py); c.lineTo(px + 10, py); c.moveTo(px, py - 10); c.lineTo(px, py + 10); c.stroke();
      c.fillText(t.visivel ? "destino" : `${t.nome} (fora da tela)`, px + 8, py - 8);
    }
  }
  const redesenhar = () => desenhar();
  img.addEventListener("load", desenhar);
  window.addEventListener("resize", redesenhar);
  const legenda = h("div", { class: "ferr-legenda" }, Object.entries(CORES).map(([n, cor]) => h("span", {}, h("i", { style: `background:${cor}` }), n)));
  const sem = r.destinos.filter((t) => t.x == null);
  d.append(h("h2", {}, "Mapa de regras"),
    h("p", { class: "mudo" }, `${r.achados.length} botão(ões) à vista · foto: ${r.origem}, ${r.largura}×${r.altura} px. Seta = arrasto até o destino; cruz vermelha = destino.`),
    legenda, palco,
    sem.length > 0 && h("div", { class: "ferr-res" }, sem.map((t) => h("div", { class: "ferr-aviso" }, `⚠ destino de “${t.nome}”: ${t.motivo}`))),
    h("div", { class: "fim" }, h("button", { class: "btn pri", type: "button", onclick: () => d.close() }, "Fechar")));
  d.addEventListener("close", () => { window.removeEventListener("resize", redesenhar); d.remove(); });
  document.body.appendChild(d);
  d.showModal();
}

function listaDe(id, nomes) { return h("datalist", { id }, nomes.map((n) => h("option", { value: n }))); }

function campoNome(rotulo, id, valor, aoMudar) {
  return h("label", { class: "ferr-campo" }, h("span", {}, rotulo), h("input", { class: "campo", type: "text", list: id, value: valor, spellcheck: false, oninput: (e) => aoMudar(e.target.value.trim()) }));
}

function cartao(titulo, ajuda, ...resto) {
  return h("section", { class: "cx" }, h("h3", {}, titulo), h("p", { class: "mudo" }, ajuda), ...resto);
}

export function montarFerramentas(parado) {
  const raiz = h("div", { class: "jg-col" }, h("p", { class: "mudo" }, "Carregando…"));
  api.ferrInfo().then((info) => raiz.replaceChildren(...cartoes(info, parado).filter(Boolean))).catch((e) => raiz.replaceChildren(h("p", { class: "mudo" }, erroTexto(e))));
  return raiz;
}

function cartoes(info, parado) {
  const cabeca = h("p", { class: "mudo" }, `Jogo: ${info.jogo} · ${info.janela ? `janela “${info.janela}”` : "tela inteira (sem janela configurada)"} · confiança ${String(info.confianca).replace(".", ",")}`);
  const bloqueio = !parado ? h("p", { class: "ferr-aviso" }, "Pare a função atual para usar as ferramentas.") : false;
  let atraso = info.atraso;
  const espera = h("label", { class: "ferr-campo" }, h("span", {}, "Espera antes da foto (s)"), h("input", { class: "campo curto", type: "number", min: 0, max: 30, step: 1, value: atraso, "aria-label": "Espera em segundos", oninput: (e) => { atraso = Math.min(30, Math.max(0, Number(e.target.value) || 0)); } }));
  const dicaEspera = "Ao clicar, o programa se esconde, espera esse tempo (deixe o jogo como precisa estar) e tira a foto.";
  const aviso = h("div", { class: "mudo", role: "status" });
  const ocupado = async (botao, fn) => {
    botao.disabled = true; aviso.textContent = "Esperando para tirar a foto…";
    try { await fn(); aviso.textContent = ""; } catch (e) { aviso.textContent = erroTexto(e); }
    botao.disabled = !parado;
  };

  // ---- Recortar
  let nomeRec = "";
  const bRec = h("button", { class: "btn pri", type: "button", disabled: !parado, onclick: () => ocupado(bRec, async () => {
    if (!nomeRec) throw new Error("Digite o nome do botão (ex.: maximo).");
    const foto = await api.ferrCapturar(atraso);
    janelaDaFoto({ foto, titulo: `Recortar “${nomeRec}”`, modo: "retangulo", rotuloOk: `Salvar ${nomeRec}.png`, aoOk: async (s) => {
      let r = await api.ferrRecortar(nomeRec, s.x, s.y, s.w, s.h, false);
      if (r.existe) {
        if (!(await confirmar(`Substituir “${nomeRec}.png”?`, "Já existe uma imagem com esse nome neste jogo.", { ok: "Substituir", perigo: true }))) return "cancelar";
        r = await api.ferrRecortar(nomeRec, s.x, s.y, s.w, s.h, true);
      }
      const casou = r.ocorrencias === 1 ? `casou 1× na tela (certeza ${String(r.certeza).replace(".", ",")})` : `casou ${r.ocorrencias}× na tela`;
      return { texto: `Salvo: ${nomeRec}.png (${r.largura}×${r.altura} px), ${casou}.`, avisos: r.avisos, bom: r.avisos.length ? "" : "recorte bom (único, com textura e tamanho razoável)." };
    } });
  }) }, "Capturar e recortar…");
  const cRec = cartao("Recortar um botão", `Salva a imagem do botão na pasta do jogo. ${dicaEspera}`,
    listaDe("ferr-botoes", info.botoes), campoNome("Nome do botão", "ferr-botoes", "", (v) => { nomeRec = v; }), espera, h("div", { class: "rod" }, bRec));

  // ---- Destino
  let nomeArr = info.arrastam[0] ?? "", ancora = "";
  const selAnc = h("select", { class: "campo", "aria-label": "Âncora", onchange: (e) => { ancora = e.target.value; } }, h("option", { value: "" }, "nenhuma (usar a janela do jogo)"), info.ancoras.map((a) => h("option", { value: a }, a)));
  const bDest = h("button", { class: "btn pri", type: "button", disabled: !parado, onclick: () => ocupado(bDest, async () => {
    if (!nomeArr) throw new Error("Digite o nome do botão que arrasta.");
    const foto = await api.ferrCapturar(atraso);
    janelaDaFoto({ foto, titulo: `Destino do arrasto de “${nomeArr}”`, modo: "ponto", rotuloOk: "Gravar destino", aoOk: async (s) => {
      const r = await api.ferrDestino(nomeArr, s.x, s.y, ancora || null);
      return { texto: `Destino gravado ${r.como}: ${JSON.stringify(r.destino)}`, bom: "pronto: veja em Botões." };
    } });
  }) }, "Capturar e escolher o destino…");
  const cDest = cartao("Definir o destino de um arrasto", `Clique na foto onde o botão deve ser solto. Grava no botoes.json (dá para desfazer na página Botões). ${dicaEspera}`,
    campoNome("Botão que arrasta", "ferr-botoes", nomeArr, (v) => { nomeArr = v; }),
    h("label", { class: "ferr-campo" }, h("span", {}, "Âncora"), selAnc), h("div", { class: "rod" }, bDest));

  // ---- Calibrar o cinza
  let nomeCal = info.pngs[0] ?? "";
  const cal = painelCalibrar({ nome: () => nomeCal, atraso: () => atraso, parado, aviso, ocupado });
  const cCal = cartao("Calibrar o cinza", `Mede a cor do botão normal e cinza para achar o valor de queda_saturacao da regra. ${dicaEspera}`,
    listaDe("ferr-pngs", info.pngs), campoNome("Botão (com imagem)", "ferr-pngs", nomeCal, (v) => { nomeCal = v; cal.zerar(); }),
    ...cal.passos, cal.saida, h("div", { class: "rod" }, cal.gravar));

  // ---- Mapa de regras
  const bMapa = h("button", { class: "btn pri", type: "button", disabled: !parado, onclick: () => ocupado(bMapa, async () => { janelaDoMapa(await api.ferrMapa(atraso)); }) }, "Capturar e mostrar o mapa…");
  const cMapa = cartao("Mapa de regras", `Mostra a foto do jogo com a caixa de cada botão reconhecido, a ação da regra e os destinos dos arrastos. ${dicaEspera}`, h("div", { class: "rod" }, bMapa));

  // ---- Diagnóstico
  const listaDiag = h("div", { class: "ferr-res", role: "status" });
  const bDiag = h("button", { class: "btn pri", type: "button", disabled: !parado, onclick: () => ocupado(bDiag, async () => {
    listaDiag.replaceChildren(h("div", { class: "mudo" }, "Conferindo (a janela do programa se esconde por um instante)…"));
    const r = await api.ferrDiagnostico();
    const simbolo = { ok: "✔", aviso: "⚠", erro: "✖" };
    listaDiag.replaceChildren(...r.linhas.map((l) => h("div", { class: `ferr-diag ${l.nivel}` }, `${simbolo[l.nivel] ?? "•"} ${l.texto}`)), r.arquivo ? h("div", { class: "mudo" }, `Relatório salvo em ${r.arquivo} (mande esse arquivo se precisar de ajuda).`) : false);
  }) }, "Rodar diagnóstico");
  const cDiag = cartao("Diagnóstico", "Confere se tudo está pronto: mouse e escala da tela, janela do jogo, captura, OCR, imagens dos botões e o botoes.json. Salva diagnostico.txt ao lado do programa.", h("div", { class: "rod" }, bDiag), listaDiag);

  return [cabeca, bloqueio, cRec, cDest, cCal, cMapa, cDiag, aviso];
}
