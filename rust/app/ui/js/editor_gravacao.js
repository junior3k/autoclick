// Editor de gravação (janela por cima da página Gravar): tabela de eventos + operações da barra.
// A lista inteira vai e volta para o Rust a cada operação (edit_operar); o desfazer/refazer guarda cópias aqui.
import { api } from "./api.js";
import { h } from "./util.js";
import { confirmar, pedirNome } from "./dialogos.js";

const erroTexto = (e) => String(e?.message ?? e);
const numero = (t) => Number(String(t).trim().replace(",", "."));

const MODIFICADORAS = { ShiftLeft: 0xa0, ShiftRight: 0xa1, ControlLeft: 0xa2, ControlRight: 0xa3, AltLeft: 0xa4, AltRight: 0xa5, MetaLeft: 0x5b, MetaRight: 0x5c };
const vkDoEvento = (e) => MODIFICADORAS[e.code] ?? e.keyCode; // keyCode do navegador = código de tecla do Windows

/** Janela de formulário. `campos`: {k, rotulo, tipo: texto|numero|select|check|tecla, valor, opcoes, ajuda}. Devolve os valores ou null. */
function formulario(titulo, texto, campos, { ok = "Aplicar" } = {}) {
  return new Promise((resolver) => {
    const d = h("dialog", { class: "ed-marcador", "aria-label": titulo });
    const v = {};
    let capturando = null;
    campos.forEach((c) => { v[c.k] = c.valor ?? ""; });
    const fim = (r) => { if (capturando) document.removeEventListener("keydown", capturando, true); d.close(); d.remove(); resolver(r); };
    const linhas = campos.map((c) => {
      let el;
      if (c.tipo === "select") el = h("select", { class: "campo", onchange: (e) => { v[c.k] = e.target.value; } }, c.opcoes.map(([val, rot]) => h("option", { value: val, selected: val === v[c.k] }, rot)));
      else if (c.tipo === "check") el = h("input", { type: "checkbox", checked: !!v[c.k], onchange: (e) => { v[c.k] = e.target.checked; } });
      else if (c.tipo === "tecla") {
        const campo = h("input", { class: "campo", type: "text", value: v[c.k], spellcheck: false, oninput: (e) => { v[c.k] = e.target.value; v.vk = undefined; } });
        const bt = h("button", { class: "btn", type: "button" }, "Capturar");
        bt.onclick = () => {
          if (capturando) { document.removeEventListener("keydown", capturando, true); capturando = null; bt.textContent = "Capturar"; return; }
          bt.textContent = "Aperte a tecla… (clique para cancelar)";
          capturando = async (e) => {
            e.preventDefault(); e.stopPropagation();
            document.removeEventListener("keydown", capturando, true); capturando = null; bt.textContent = "Capturar";
            const vk = vkDoEvento(e);
            v.vk = vk; v[c.k] = await api.editNomeDaTecla(vk); campo.value = v[c.k];
          };
          document.addEventListener("keydown", capturando, true);
          campo.blur();
        };
        el = h("div", { class: "ed-tecla" }, campo, bt);
      } else el = h("input", { class: "campo", type: "text", inputmode: c.tipo === "numero" ? "decimal" : "text", value: v[c.k], spellcheck: false, oninput: (e) => { v[c.k] = e.target.value; } });
      return h("label", { class: c.tipo === "check" ? "ed-campo ed-check" : "ed-campo" }, h("span", {}, c.rotulo), el, c.ajuda ? h("small", { class: "mudo" }, c.ajuda) : null);
    });
    d.append(...[h("h2", {}, titulo), texto ? h("p", {}, texto) : null, ...linhas,
      h("div", { class: "fim" }, h("button", { class: "btn", type: "button", "data-cancelar": "", onclick: () => fim(null) }, "Cancelar"),
        h("button", { class: "btn pri", type: "button", onclick: () => fim(v) }, ok))].filter(Boolean));
    d.addEventListener("cancel", (e) => { e.preventDefault(); if (!capturando) fim(null); });
    d.addEventListener("keydown", (e) => { if (e.key === "Enter" && !capturando && e.target.tagName === "INPUT" && e.target.type !== "checkbox") { e.preventDefault(); fim(v); } });
    document.body.appendChild(d);
    d.showModal();
    d.querySelector("input,select")?.focus();
  });
}

function dialogoMarcador(botoes) {
  return new Promise((resolver) => {
    const d = h("dialog", { class: "ed-marcador", "aria-label": "Marcador de verificação" });
    const dados = { botao: botoes[0] ?? "", ate: "aparecer", timeout: "30", ao_estourar: "avisar" };
    const campo = (rotulo, el) => h("label", { class: "ed-campo" }, h("span", {}, rotulo), el);
    const sel = (k, valores) => h("select", { class: "campo", onchange: (e) => { dados[k] = e.target.value; } }, valores.map((v) => h("option", { value: v, selected: v === dados[k] }, v)));
    const fim = (v) => { d.close(); d.remove(); resolver(v); };
    d.append(h("h2", {}, "Marcador de verificação"),
      h("p", {}, "A reprodução espera aqui até a condição acontecer (o tempo gasto não atrapalha o ritmo do resto)."),
      h("datalist", { id: "ed-botoes" }, botoes.map((b) => h("option", { value: b }))),
      campo("Botão", h("input", { class: "campo", type: "text", list: "ed-botoes", value: dados.botao, spellcheck: false, oninput: (e) => { dados.botao = e.target.value; } })),
      campo("Esperar até", sel("ate", ["aparecer", "sumir"])),
      campo("Tempo máximo (s)", h("input", { class: "campo", type: "number", min: 1, max: 3600, value: dados.timeout, oninput: (e) => { dados.timeout = e.target.value; } })),
      campo("Se estourar", sel("ao_estourar", ["avisar", "parar", "pular"])),
      h("p", { class: "mudo" }, "avisar = alerta e segue · parar = encerra · pular = só segue"),
      h("div", { class: "fim" }, h("button", { class: "btn", type: "button", "data-cancelar": "", onclick: () => fim(null) }, "Cancelar"),
        h("button", { class: "btn pri", type: "button", onclick: () => fim({ botao: dados.botao.trim(), timeout: numero(dados.timeout), ate: dados.ate, ao_estourar: dados.ao_estourar }) }, "Inserir")));
    d.addEventListener("cancel", (e) => { e.preventDefault(); fim(null); });
    document.body.appendChild(d);
    d.showModal();
  });
}

function perguntarAoFechar() {
  return new Promise((resolver) => {
    const d = h("dialog", { "aria-label": "Editar gravação" });
    const fim = (v) => { d.close(); d.remove(); resolver(v); };
    d.append(h("h2", {}, "Editar gravação"), h("p", {}, "Salvar as alterações antes de fechar?"),
      h("div", { class: "fim" }, h("button", { class: "btn", type: "button", onclick: () => fim("cancelar") }, "Continuar editando"),
        h("button", { class: "btn perigo", type: "button", onclick: () => fim("descartar") }, "Descartar"),
        h("button", { class: "btn pri", type: "button", onclick: () => fim("salvar") }, "Salvar")));
    d.addEventListener("cancel", (e) => { e.preventDefault(); fim("cancelar"); });
    document.body.appendChild(d);
    d.showModal();
  });
}

/** Abre o editor do script `nome`. `aoSalvar()` roda depois de cada salvamento (para a lista atualizar). */
export async function abrirEditor(nome, aoSalvar) {
  const inicial = await api.editCarregar(nome);
  let eventos = inicial.eventos, vista = inicial, cauda = inicial.cauda;
  let salvo = JSON.stringify(eventos), caudaSalva = cauda;
  const passado = [], futuro = [];
  let sel = new Set(), ancora = null;
  const rect = inicial.janela?.rect ?? null;
  let contagem = Number.isFinite(inicial.contagem) ? inicial.contagem : 3;
  let esconderPasso = inicial.esconder_passo !== false, esconderVoltar = inicial.esconder_voltar !== false;
  let proximo = 0, executando = false, feitos = new Set(), registro = "", hist = [];
  let soltarOuvintes = [];

  const d = h("dialog", { class: "ed", "aria-label": `Editar ${nome}` });
  const aviso = h("div", { class: "ed-aviso", role: "status" });
  const tabela = h("div", { class: "ed-tabela", tabindex: 0, "aria-label": "Eventos da gravação" });
  const rodape = h("div", { class: "mudo ed-rodape" });
  const barra = h("div", { class: "ed-barra" });
  const bSalvar = h("button", { class: "btn pri", type: "button", onclick: () => salvar() }, "Salvar");
  const bFechar = h("button", { class: "btn", type: "button", onclick: () => fechar() }, "Fechar");
  const sujo = () => JSON.stringify(eventos) !== salvo || cauda !== caudaSalva;

  const botao = (texto, fn, { perigo = false, desligado = false } = {}) =>
    h("button", { class: `btn${perigo ? " risco" : ""}`, type: "button", disabled: desligado, onclick: () => fn().catch((e) => { aviso.textContent = erroTexto(e); }) }, texto);

  function desenhar() {
    barra.replaceChildren(
      botao("Desfazer", desfazer, { desligado: passado.length === 0 }), botao("Refazer", refazer, { desligado: futuro.length === 0 }),
      h("span", { class: "ed-sep" }),
      h("button", { class: "btn pri", type: "button", onclick: () => editar().catch((e) => { aviso.textContent = erroTexto(e); }) }, "Editar evento…"),
      botao("Inserir…", inserir),
      botao("Apagar", () => operar("apagar"), { perigo: true }), botao("Duplicar", () => operar("duplicar")),
      h("span", { class: "ed-sep" }),
      botao("Inserir espera…", espera), botao("Ajustar tempo…", ajustar), botao("Encurtar esperas…", encurtar), botao("Inserir marcador…", marcador),
      botao("Cortar antes", () => cortar("cortar_antes")), botao("Cortar depois", () => cortar("cortar_depois")), botao("Espera final…", esperaFinal));
    painel();
    tabela.replaceChildren(h("table", {},
      h("thead", {}, h("tr", {}, h("th", { class: "num" }, "#"), h("th", { class: "num" }, "Tempo (s)"), h("th", { class: "num" }, "Espera (s)"), h("th", {}, "Tipo"), h("th", {}, "Detalhes"))),
      h("tbody", {}, vista.linhas.map((l, i) => h("tr", { class: `${sel.has(i) ? "sel-linha " : ""}${l.longa ? "longa " : ""}${feitos.has(i) ? "feito " : ""}${i === proximo && (feitos.size || proximo > 0) ? "atual " : ""}${l.classe}`, "aria-selected": sel.has(i), "data-i": i,
        onclick: (e) => escolher(i, e), ondblclick: () => editar().catch((x) => { aviso.textContent = erroTexto(x); }) },
        h("td", { class: "num" }, i + 1), h("td", { class: "num" }, l.t),
        h("td", { class: "num espera", title: "Duplo clique no número para mudar a espera", ondblclick: (e) => { e.stopPropagation(); escolher(i, e); mudarEspera(i).catch((x) => { aviso.textContent = erroTexto(x); }); } }, `${l.longa ? "⚠ " : ""}${l.espera}`),
        h("td", {}, l.tipo), h("td", {}, l.det, i === proximo && (proximo > 0 || feitos.size) ? h("span", { class: "ed-marca" }, " ◀ marcador: próximo evento daqui") : null))))));
    tabela.querySelector(".sel-linha")?.scrollIntoView({ block: "nearest" });
    const avisos = vista.problemas;
    rodape.replaceChildren(
      `${eventos.length} evento(s) · duração ${vista.duracao.toFixed(1).replace(".", ",")} s${vista.longas ? ` · ${vista.longas} espera(s) longa(s) (em laranja)` : ""}` + (cauda ? `, mais espera final ${String(cauda).replace(".", ",")} s` : " (sem espera final)") + (sujo() ? "  ·  ● alterações não salvas" : ""),
      ...avisos.map((a) => h("div", { class: "ed-problema" }, `⚠ ${a}`)));
    bSalvar.disabled = !sujo();
  }

  function escolher(i, e) {
    if (e.shiftKey && ancora !== null) { const [a, b] = [Math.min(ancora, i), Math.max(ancora, i)]; sel = new Set(Array.from({ length: b - a + 1 }, (_, k) => a + k)); }
    else if (e.ctrlKey || e.metaKey) { sel.has(i) ? sel.delete(i) : sel.add(i); ancora = i; }
    else { sel = new Set([i]); ancora = i; }
    desenhar();
  }

  async function operar(op, params = {}, { historico = true } = {}) {
    aviso.textContent = "";
    const r = await api.editOperar(op, eventos, [...sel].sort((a, b) => a - b), params);
    if (historico) { passado.push(eventos); futuro.length = 0; if (passado.length > 100) passado.shift(); }
    eventos = r.eventos; vista = r; sel = new Set(r.selecao);
    if (r.aviso) aviso.textContent = `⚠ ${r.aviso}`;
    desenhar();
  }
  async function trocar(de, para) {
    if (!de.length) return;
    para.push(eventos); eventos = de.pop();
    sel = new Set(); vista = await api.editOperar("ver", eventos, [], {});
    desenhar();
  }
  const desfazer = () => trocar(passado, futuro);
  const refazer = () => trocar(futuro, passado);

  async function pedirNumero(titulo, texto, valor) {
    const t = await pedirNome(titulo, texto, String(valor), { ok: "OK" });
    if (t === null) return null;
    const n = numero(t);
    if (!Number.isFinite(n)) throw new Error("Digite um número (ex.: 2,5).");
    return n;
  }
  const primeiro = () => Math.min(...sel);
  async function espera() {
    if (sel.size === 0) throw new Error("Selecione o evento ANTES do qual a espera entra.");
    const v = await pedirNumero("Inserir espera", "Segundos de espera a inserir antes do evento selecionado (negativo encurta a pausa):", 2);
    if (v !== null) await operar("espera", { valor: v });
  }
  async function ajustar() {
    if (sel.size === 0) throw new Error("Selecione o evento a ajustar.");
    const i = primeiro();
    const v = await pedirNumero("Ajustar tempo", `Novo instante do evento ${i + 1} (segundos desde o início):`, String(vista.linhas[i].t).replace(/\.?0+$/, "") || "0");
    if (v !== null) await operar("ajustar", { valor: v });
  }
  async function marcador() {
    const r = await dialogoMarcador(inicial.botoes);
    if (r) await operar("marcador", r);
  }
  async function esperaFinal() {
    const v = await pedirNumero("Espera final", "Segundos que a reprodução espera DEPOIS da última ação antes de recomeçar o loop (ex.: se o jogo só termina 3 min depois do último clique):", cauda);
    if (v !== null) { cauda = Math.round(Math.max(0, v) * 1000) / 1000; desenhar(); }
  }
  async function cortar(op) {
    if (sel.size === 0) throw new Error("Selecione um evento.");
    const antes = op === "cortar_antes";
    const n = antes ? primeiro() : eventos.length - 1 - Math.max(...sel);
    if (n <= 0) throw new Error(antes ? "Selecione um evento que não seja o primeiro." : "Selecione um evento que não seja o último.");
    if (await confirmar("Cortar", `Apagar os ${n} evento(s) ${antes ? "antes" : "depois"} do selecionado?`, { ok: "Apagar", perigo: true })) await operar(op);
  }

  const tipoDe = (i) => eventos[i]?.tipo;
  const num = (t) => { const n = numero(t); if (!Number.isFinite(n)) throw new Error("Digite um número (ex.: 2,5)."); return n; };
  const inteiro = (t) => Math.round(num(t));

  async function editar() {
    if (sel.size === 0) throw new Error("Selecione o evento a editar.");
    const i = primeiro(), e = eventos[i], tipo = tipoDe(i);
    const campos = [];
    if (tipo === "tecla") campos.push({ k: "tecla", rotulo: "Tecla", tipo: "tecla", valor: e.tecla ?? "", ajuda: "Digite o nome (A, 5, F3, Espaço, Shift…) ou use Capturar." },
      { k: "estado", rotulo: "Estado", tipo: "select", valor: e.estado, opcoes: [["baixo", "baixo (apertar)"], ["cima", "cima (soltar)"]] });
    else if (tipo === "clique" || tipo === "arrasto") {
      campos.push({ k: "mouse", rotulo: "Botão do mouse", tipo: "select", valor: e.mouse ?? "esquerdo", opcoes: [["esquerdo", "esquerdo"], ["direito", "direito"]] },
        { k: "x", rotulo: "X", tipo: "numero", valor: e.x }, { k: "y", rotulo: "Y", tipo: "numero", valor: e.y });
      if (tipo === "arrasto") campos.push({ k: "x2", rotulo: "X final", tipo: "numero", valor: e.x2 }, { k: "y2", rotulo: "Y final", tipo: "numero", valor: e.y2 });
      campos.push({ k: "duracao", rotulo: "Duração (s)", tipo: "numero", valor: e.duracao ?? 0.08 }, { k: "botao", rotulo: "Nome do botão (opcional)", tipo: "texto", valor: e.botao ?? "" });
    } else if (tipo === "roda") campos.push({ k: "passos", rotulo: "Passos", tipo: "numero", valor: e.passos, ajuda: "Positivo = para cima; negativo = para baixo." },
      { k: "x", rotulo: "X", tipo: "numero", valor: e.x }, { k: "y", rotulo: "Y", tipo: "numero", valor: e.y }, { k: "duracao", rotulo: "Duração (s)", tipo: "numero", valor: e.duracao ?? 0 });
    else if (tipo === "aguardar") campos.push({ k: "botao", rotulo: "Botão", tipo: "texto", valor: e.botao ?? "" },
      { k: "ate", rotulo: "Esperar até", tipo: "select", valor: e.ate ?? "aparecer", opcoes: [["aparecer", "aparecer"], ["sumir", "sumir"]] },
      { k: "timeout", rotulo: "Tempo máximo (s)", tipo: "numero", valor: e.timeout ?? 30 },
      { k: "ao_estourar", rotulo: "Se estourar", tipo: "select", valor: e.ao_estourar ?? "avisar", opcoes: [["avisar", "avisar"], ["parar", "parar"], ["pular", "pular"]] });
    campos.push({ k: "t", rotulo: "Tempo (s desde o início)", tipo: "numero", valor: String(e.t).replace(".", ","), ajuda: "Mudar o tempo reordena a lista; o evento continua sendo o mesmo." });
    const r = await formulario(`Editar evento ${i + 1} — ${vista.linhas[i].tipo}`, "", campos);
    if (!r) return;
    const p = { rect };
    for (const c of campos) {
      if (c.k === "tecla") { if (r.vk !== undefined) p.vk = r.vk; else if (String(r.tecla).trim() !== String(e.tecla ?? "")) p.tecla = r.tecla; }
      else if (["x", "y", "x2", "y2", "passos"].includes(c.k)) p[c.k] = inteiro(r[c.k]);
      else if (["duracao", "timeout", "t"].includes(c.k)) p[c.k] = num(r[c.k]);
      else p[c.k] = r[c.k];
    }
    await operar("editar", p);
  }

  async function inserir() {
    const depois = sel.size ? Math.max(...sel) : null;
    const t0 = depois === null ? (eventos.at(-1)?.t ?? 0) + 0.5 : eventos[depois].t + 0.1;
    const base = [{ k: "tipo", rotulo: "O que inserir", tipo: "select", valor: "tecla", opcoes: [["tecla", "Tecla"], ["clique", "Clique"], ["roda", "Roda do mouse"]] }];
    const t = await formulario("Inserir evento", "Escolha o tipo; na próxima janela você preenche os detalhes.", base, { ok: "Continuar" });
    if (!t) return;
    const quando = { k: "t", rotulo: "Tempo (s desde o início)", tipo: "numero", valor: String(Math.round(t0 * 100) / 100).replace(".", ","), ajuda: depois === null ? "Sem evento marcado: entra no fim." : `Logo depois do evento ${depois + 1}.` };
    const campos = t.tipo === "tecla"
      ? [{ k: "tecla", rotulo: "Tecla", tipo: "tecla", valor: "", ajuda: "Digite o nome (A, 5, F3, Espaço, Shift…) ou use Capturar." },
         { k: "modo", rotulo: "Ação", tipo: "select", valor: "apertar_soltar", opcoes: [["apertar_soltar", "apertar e soltar"], ["apertar", "só apertar"], ["soltar", "só soltar"]] },
         { k: "intervalo", rotulo: "Tempo apertada (s)", tipo: "numero", valor: "0,08" }, quando]
      : t.tipo === "clique"
        ? [{ k: "mouse", rotulo: "Botão do mouse", tipo: "select", valor: "esquerdo", opcoes: [["esquerdo", "esquerdo"], ["direito", "direito"]] },
           { k: "x", rotulo: "X", tipo: "numero", valor: "" }, { k: "y", rotulo: "Y", tipo: "numero", valor: "" }, { k: "botao", rotulo: "Nome do botão (opcional)", tipo: "texto", valor: "" }, quando]
        : [{ k: "passos", rotulo: "Passos", tipo: "numero", valor: "-3", ajuda: "Positivo = para cima; negativo = para baixo." },
           { k: "x", rotulo: "X", tipo: "numero", valor: "" }, { k: "y", rotulo: "Y", tipo: "numero", valor: "" }, quando];
    const r = await formulario(`Inserir ${t.tipo === "tecla" ? "tecla" : t.tipo === "clique" ? "clique" : "roda do mouse"}`, "", campos, { ok: "Inserir" });
    if (!r) return;
    const p = { tipo: t.tipo, rect, t: num(r.t) };
    if (t.tipo === "tecla") { if (r.vk !== undefined) p.vk = r.vk; else p.tecla = r.tecla; p.modo = r.modo; p.intervalo = num(r.intervalo); }
    else { p.x = inteiro(r.x); p.y = inteiro(r.y); if (t.tipo === "clique") { p.mouse = r.mouse; p.botao = r.botao; } else p.passos = inteiro(r.passos); }
    // a seleção atual só serve de referência para o tempo; as operações usam "depois"
    await operar("inserir", p);
  }

  async function mudarEspera(i) {
    const atual = vista.linhas[i].espera;
    const r = await formulario(`Espera antes do evento ${i + 1}`, "Quanto tempo o evento fica esperando depois do anterior (o primeiro conta desde o início).",
      [{ k: "v", rotulo: "Espera (s)", tipo: "numero", valor: String(atual).replace(".", ",") },
       { k: "deslocar", rotulo: "Mover os eventos seguintes junto", tipo: "check", valor: true, ajuda: "Desmarcado: só este evento muda de lugar." }]);
    if (r) await operar("espera_antes", { valor: num(r.v), deslocar: !!r.deslocar });
  }

  async function encurtar() {
    const ts = eventos.map((e) => e.t);
    const r = await formulario("Encurtar esperas longas", "Toda espera maior que o limite passa a durar o novo valor; o resto do script acompanha.",
      [{ k: "acima", rotulo: "Esperas acima de (s)", tipo: "numero", valor: "5" }, { k: "para", rotulo: "Passam a durar (s)", tipo: "numero", valor: "1" }], { ok: "Encurtar" });
    if (!r) return;
    const acima = num(r.acima), para = num(r.para);
    const gaps = ts.map((t, k) => t - (k ? ts[k - 1] : 0)).filter((g) => g > acima);
    if (!gaps.length) throw new Error(`Não há esperas acima de ${String(acima).replace(".", ",")} s.`);
    if (!(await confirmar("Encurtar esperas", `${gaps.length} espera(s) acima de ${String(acima).replace(".", ",")} s (a maior: ${Math.max(...gaps).toFixed(1).replace(".", ",")} s) vão para ${String(para).replace(".", ",")} s. Continuar?`, { ok: "Encurtar" }))) return;
    await operar("encurtar_esperas", { acima, para });
  }

  // ---------- passo a passo: roda de verdade no jogo ----------
  const fmtP = (p) => (p ? `(${p[0]}, ${p[1]})` : "—");
  function painel() {
    const bt = (rotulo, fn, extra = {}) => h("button", { class: "btn", type: "button", disabled: executando, onclick: () => fn().catch((e) => { aviso.textContent = erroTexto(e); }), ...extra }, rotulo);
    const campoContagem = h("input", { class: "campo ed-contagem", type: "number", min: 0, max: 60, step: 1, value: contagem, "aria-label": "Contagem em segundos",
      onchange: (e) => { const n = Math.max(0, Math.min(60, Math.round(Number(e.target.value) || 0))); contagem = n; e.target.value = n; api.configDefinir("passo_contagem", n).catch(() => {}); } });
    const chave = (rotulo, ligado, aoMudar) => h("label", { class: "ed-liga mudo" },
      h("span", { class: "chave" }, h("input", { type: "checkbox", checked: ligado, "aria-label": rotulo, onchange: aoMudar }), h("span", { class: "trilho" })), rotulo);
    painelEl.replaceChildren(...[
      h("div", { class: "ed-linha" },
        bt("⏮ Voltar", () => voltarNoJogo(), { class: "btn pri", disabled: executando || proximo <= 0, title: "Desfaz no jogo o último evento executado (tecla oposta pelo mesmo tempo; roda ao contrário; cliques só avisam)" }),
        bt("▶ Próximo", () => rodar(proximo, proximo, { avancar: true }), { class: "btn pri", title: proximo < eventos.length ? `Executa o evento ${proximo + 1} e avança` : "Fim do script" }),
        bt("▶ Executar este evento", () => rodar(primeiro(), Math.max(...sel))),
        bt("Tocar até aqui", () => rodar(0, Math.max(...sel))), bt("Tocar daqui em diante", () => rodar(primeiro(), eventos.length - 1)),
        executando ? h("button", { class: "btn risco", type: "button", onclick: () => api.parar() }, "Parar") : null),
      h("div", { class: "ed-linha" },
        h("label", { class: "mudo" }, "Contagem ", campoContagem, " s"),
        chave("Esconder esta janela ao executar", esconderPasso, (e) => { esconderPasso = e.target.checked; api.configDefinir("passo_esconder", esconderPasso).catch(() => {}); }),
        chave("Esconder também ao voltar", esconderVoltar, (e) => { esconderVoltar = e.target.checked; api.configDefinir("voltar_esconder", esconderVoltar).catch(() => {}); }),
        h("span", { class: "mudo ed-dica" }, "Atalho do próximo passo: F6 (jogo à frente, sem contagem)")),
      (hist.length || registro) ? h("div", { class: "ed-registro" }, ...[...hist, registro].filter(Boolean).map((l) => h("div", {}, l))) : null].filter(Boolean));
  }
  const painelEl = h("div", { class: "ed-passo" });

  async function rodar(de, ate, { avancar = false, atalho = false } = {}) {
    if (executando) return;
    if (!eventos.length) throw new Error("O script não tem eventos.");
    if (!atalho && !avancar && sel.size === 0) throw new Error("Selecione o evento a executar.");
    if (de === undefined || de === null || de >= eventos.length) throw new Error("Não há mais eventos: o passo a passo chegou ao fim.");
    aviso.textContent = "";
    executando = true; ultimo = { de, ate, avancar };
    registro = atalho ? "" : (contagem > 0 ? `Começa em ${contagem} s: deixe o jogo na tela…` : "Executando…");
    desenhar();
    try { await api.editPasso(nome, eventos, de, ate, atalho ? 0 : contagem, atalho ? false : esconderPasso); }
    catch (e) { executando = false; registro = ""; desenhar(); throw e; }
  }
  let ultimo = null;
  async function voltarNoJogo() {
    if (executando || proximo <= 0) return;
    if (!eventos.length) throw new Error("O script não tem eventos.");
    const indice = Math.min(proximo, eventos.length) - 1;
    aviso.textContent = "";
    executando = true; ultimo = { de: indice, ate: indice, voltar: true };
    registro = contagem > 0 ? `Voltando em ${contagem} s: deixe o jogo na tela…` : "Voltando…";
    desenhar();
    try { await api.editVoltar(nome, eventos, indice, contagem, esconderVoltar); }
    catch (e) { executando = false; registro = ""; desenhar(); throw e; }
  }
  function terminouPasso(r) {
    executando = false;
    const { de, ate } = ultimo ?? r;
    if (r.voltar) {
      if (r.ok) { feitos.delete(de); proximo = de; sel = new Set([de]); ancora = de; }
      registro = `${r.ok ? "⏮" : "✖"} ${r.aviso || `evento ${de + 1}`}${r.ok ? "" : ` (${r.motivo || "falhou"})`}`
        + (r.cursor && !r.sem_acao ? ` · cursor em ${fmtP(r.cursor)}` : "") + (r.janela_ativa === false ? " · ⚠ a janela do jogo não estava ativa" : "");
      hist = [...hist, registro].slice(-5); registro = "";
      desenhar();
      return;
    }
    if (r.ok) {
      for (let k = de; k <= ate; k++) feitos.add(k);
      proximo = Math.min(ate + 1, eventos.length);
      if (proximo < eventos.length) { sel = new Set([proximo]); ancora = proximo; }
    }
    const dif = r.esperado && r.cursor ? [r.cursor[0] - r.esperado[0], r.cursor[1] - r.esperado[1]] : null;
    registro = `${r.ok ? "✔" : "✖"} evento ${de + 1}${ate > de ? `–${ate + 1}` : ""}${r.ok ? "" : ` (${r.motivo || "falhou"})`}`
      + (r.esperado ? ` · esperado ${fmtP(r.esperado)} · cursor em ${fmtP(r.cursor)}${dif && (dif[0] || dif[1]) ? ` · diferença (${dif[0]}, ${dif[1]})` : ""}` : "")
      + (r.janela_ativa === false ? " · ⚠ a janela do jogo não estava ativa" : "")
      + (r.ok && proximo >= eventos.length ? " · fim do script" : "");
    hist = [...hist, registro].slice(-5); registro = "";
    desenhar();
  }

  async function salvar() {
    if (!sujo()) return true;
    try {
      const r = await api.editSalvar(nome, eventos, cauda);
      salvo = JSON.stringify(eventos); caudaSalva = cauda;
      document.dispatchEvent(new CustomEvent("ac:log", { detail: `Gravação salva em ${r.caminho}${r.bak ? ` (original guardado em ${r.bak})` : ""}` }));
      aviso.textContent = "";
      desenhar();
      aoSalvar?.();
      return true;
    } catch (e) { aviso.textContent = `Não consegui salvar: ${erroTexto(e)}`; return false; }
  }
  async function fechar() {
    if (sujo()) {
      const r = await perguntarAoFechar();
      if (r === "cancelar" || (r === "salvar" && !(await salvar()))) return;
    }
    d.close();
  }

  d.addEventListener("cancel", (e) => { e.preventDefault(); fechar(); });
  const teclas = (e) => {
    if (document.querySelectorAll("dialog[open]").length !== 1) return; // há outra janela (nome, marcador…) por cima
    const emCampo = e.target instanceof HTMLInputElement || e.target instanceof HTMLSelectElement;
    if ((e.ctrlKey || e.metaKey) && e.key === "z") { e.preventDefault(); desfazer(); }
    else if ((e.ctrlKey || e.metaKey) && e.key === "y") { e.preventDefault(); refazer(); }
    else if ((e.ctrlKey || e.metaKey) && e.key === "s") { e.preventDefault(); salvar(); }
    else if (e.key === "Enter" && !emCampo && sel.size) { e.preventDefault(); editar().catch((x) => { aviso.textContent = erroTexto(x); }); }
    else if (e.key === "Delete" && !emCampo && sel.size) { e.preventDefault(); operar("apagar").catch((x) => { aviso.textContent = erroTexto(x); }); }
  };
  // no document: depois de redesenhar a barra o foco volta para o <body>, que não é filho da janela
  document.addEventListener("keydown", teclas);
  d.addEventListener("close", () => { document.removeEventListener("keydown", teclas); soltarOuvintes.forEach((f) => f()); api.editPassoSoltar().catch(() => {}); d.remove(); });
  Promise.resolve(api.aoPassoFim(terminouPasso)).then((f) => soltarOuvintes.push(f));
  Promise.resolve(api.aoEditorPasso(() => rodar(proximo, proximo, { avancar: true, atalho: true }).catch((e) => { aviso.textContent = erroTexto(e); }))).then((f) => soltarOuvintes.push(f));
  d.append(h("h2", {}, `Editar “${nome}”`), h("div", { class: "mudo" }, "Enter ou duplo clique edita · Ctrl+Z desfaz · Ctrl+Y refaz · Ctrl+S salva · Shift/Ctrl marcam vários · Delete apaga"),
    barra, painelEl, tabela, aviso, h("div", { class: "ed-fim" }, rodape, bFechar, bSalvar));
  document.body.appendChild(d);
  desenhar();
  d.showModal();
}
