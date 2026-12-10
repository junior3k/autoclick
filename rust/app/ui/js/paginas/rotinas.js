import { api } from "../api.js";
import { estado, aoMudar, aoTerminar } from "../estado.js";
import { h, icone, tempo } from "../util.js";

const mm = (t) => `${String(Math.floor(t / 60)).padStart(2, "0")}:${String(Math.floor(t % 60)).padStart(2, "0")}`;

// Mostra só a primeira volta e resume as outras ("repete a cada 12 s, sem parar"): a lista inteira só repete o mesmo.
function resumirPrevia(linhas, voltas) {
  const marcas = linhas.map(([, x], i) => (x.startsWith("— volta") ? i : -1)).filter((i) => i >= 0);
  if (marcas.length < 2) return { linhas, resumo: null };
  const periodo = Math.round(linhas[marcas[1]][0] - linhas[marcas[0]][0]);
  const resumo = voltas === 0
    ? `Depois repete a cada ${tempo(periodo)}, sem parar.`
    : `Repete ${voltas} ${voltas === 1 ? "vez" : "vezes"} no total, a cada ${tempo(periodo)}.`;
  return { linhas: linhas.slice(0, marcas[1]), resumo };
}

export async function montar(raiz, abortada = () => false) {
  let ativo = true;
  let timer = null;
  const desativada = () => !ativo || abortada();
  let rot = await api.rotina();
  if (desativada()) return;
  let scripts = (await api.scripts()).map((s) => s.nome);
  if (desativada()) return;
  let sel = rot.itens.length ? 0 : -1;
  let menu = null;
  let menuDur = null; // índice da espera cuja lista "durante" está aberta
  let previa = [];
  let problemas = [];

  const parado = () => estado.atual === "parado";
  const num = (v, min, padrao) => { const n = parseFloat(v); return Number.isFinite(n) && n >= min ? n : padrao; };

  async function salvar() {
    problemas = (await api.rotinaSalvar(rot)) ?? [];
    if (desativada()) return;
    clearTimeout(timer);
    timer = setTimeout(async () => {
      if (desativada()) return;
      previa = await api.rotinaSimular(rot);
      if (!desativada()) desenhar();
    }, 150);
    desenhar();
  }
  function mudar(f) { f(); salvar(); }

  const novoScript = () => ({ tipo: "script", script: scripts[0] ?? "", vezes: 1 });
  const novaEspera = () => ({ tipo: "esperar", segundos: 60, durante: [] });
  const inserir = (it) => mudar(() => { rot.itens.splice(sel + 1, 0, it); sel = sel + 1; });
  const mover = (d) => mudar(() => {
    const j = sel + d;
    if (sel < 0 || j < 0 || j >= rot.itens.length) return;
    [rot.itens[sel], rot.itens[j]] = [rot.itens[j], rot.itens[sel]]; sel = j;
  });

  function celulaO(it, i) {
    if (it.tipo === "script") {
      const nomes = scripts.includes(it.script) ? scripts : [it.script, ...scripts];
      return h("select", { class: "sel peq", "aria-label": `Script do item ${i + 1}`, disabled: !parado(),
        onchange: (e) => mudar(() => { it.script = e.target.value; }) },
        nomes.map((n) => h("option", { value: n, selected: n === it.script }, n)));
    }
    if (it.tipo === "esperar") return h("b", {}, "espera");
    return h("b", {}, `espera o botão [${it.botao ?? "?"}]`);
  }

  function resumoDurante(lista) {
    if (lista.length === 0) return "nenhum";
    return lista.length <= 2 ? lista.join(", ") : `${lista.length} scripts`;
  }

  function celulaQuando(it, i) {
    if (it.tipo === "script") {
      return h("span", { class: "quando" },
        h("input", { class: "campo peq", type: "number", min: 1, value: it.vezes ?? 1, "aria-label": `Vezes do item ${i + 1}`, disabled: !parado(),
          onchange: (e) => mudar(() => { it.vezes = Math.max(1, Math.round(num(e.target.value, 1, 1))); }) }), "×");
    }
    if (it.tipo === "esperar") {
      const outros = scripts;
      return h("span", { class: "quando" },
        h("input", { class: "campo peq", type: "number", min: 1, value: it.segundos ?? 0, "aria-label": `Segundos do item ${i + 1}`, disabled: !parado(),
          onchange: (e) => mudar(() => { it.segundos = num(e.target.value, 1, 60); }) }), "s",
        h("span", { class: "mudo" }, "durante:"),
        h("span", { class: "dur", onclick: (e) => e.stopPropagation() },
          h("button", { class: "btn peq", type: "button", "aria-haspopup": "true", "aria-expanded": menuDur === i, disabled: !parado(),
            "aria-label": `Scripts durante a espera do item ${i + 1}`,
            onclick: () => { menuDur = menuDur === i ? null : i; menu = null; sel = i; desenhar(); } }, `${resumoDurante(it.durante ?? [])}  ▾`),
          menuDur === i && h("div", { class: "menu dur-menu", role: "group", "aria-label": "Scripts durante a espera" },
            outros.length === 0 ? h("div", { class: "mudo", style: "padding:8px 12px" }, "Nenhum script ainda.") :
            outros.map((n) => h("label", { class: "dur-item" },
              h("input", { type: "checkbox", checked: (it.durante ?? []).includes(n), disabled: !parado(),
                onchange: (e) => mudar(() => {
                  const s = new Set(it.durante ?? []); e.target.checked ? s.add(n) : s.delete(n); it.durante = [...s];
                  desenhar();
                }) }), n)))));
    }
    return h("span", { class: "mudo" }, `até ${it.timeout ?? 60} s · ${it.ate === "sumir" ? "sumir" : "aparecer"}`);
  }

  function linha(it, i) {
    return h("tr", { class: i === sel ? "sel-linha" : "", onclick: () => { if (sel !== i) { sel = i; desenhar(); } } },
      h("td", {}, i + 1), h("td", {}, celulaO(it, i)), h("td", {}, celulaQuando(it, i)),
      h("td", { style: "text-align:right;position:relative" },
        h("button", { class: "btn leve", "aria-label": `Mais ações do item ${i + 1}`, "aria-expanded": menu === i, disabled: !parado(),
          onclick: (e) => { e.stopPropagation(); menu = menu === i ? null : i; sel = i; desenhar(); } }, icone("mais")),
        menu === i && h("div", { class: "menu", role: "menu", onclick: (e) => e.stopPropagation() },
          h("button", { role: "menuitem", class: "risco", onclick: () => { menu = null; mudar(() => { rot.itens.splice(i, 1); sel = Math.min(sel, rot.itens.length - 1); }); } }, "Remover item"))));
  }

  function desenhar() {
    if (desativada()) return;
    const voltas = rot.voltas ?? 0;
    const pg = h("div", { class: "pg" },
      h("div", { class: "cab" }, h("h1", {}, "Rotinas"),
        h("div", { class: "dir" },
          h("button", { class: "btn pri grande", disabled: !parado() || problemas.length > 0, onclick: () => api.rotinaIniciar() },
            icone("play"), "Iniciar"))),
      h("div", { class: "ajustes" },
        h("label", { class: "mudo" }, "Repetir"),
        h("input", { class: "campo", type: "number", min: 0, value: voltas, "aria-label": "Voltas (0 = infinito)", disabled: !parado(),
          onchange: (e) => mudar(() => { rot.voltas = Math.round(num(e.target.value, 0, 0)); }) }),
        h("b", {}, voltas === 0 ? "∞ voltas" : voltas === 1 ? "volta" : "voltas"),
        h("label", { class: "mudo", style: "margin-left:12px" }, "Pausa entre scripts"),
        h("input", { class: "campo", type: "number", min: 0, step: 0.5, value: rot.pausa_entre_scripts ?? 0.5, "aria-label": "Pausa entre scripts em segundos", disabled: !parado(),
          onchange: (e) => mudar(() => { rot.pausa_entre_scripts = num(e.target.value, 0, 0.5); }) }),
        h("b", {}, "s")),
      h("div", { class: "cartao tabela" },
        rot.itens.length
          ? h("table", {}, h("thead", {}, h("tr", {}, ["#", "Ação", "Repetição / duração", ""].map((t) => h("th", {}, t)))),
              h("tbody", {}, rot.itens.map(linha)))
          : h("div", { class: "vazio" }, "Rotina vazia. Adicione um script ou uma espera.")),
      h("div", { class: "grupo-btn" },
        h("button", { class: "btn", disabled: !parado() || !scripts.length, onclick: () => inserir(novoScript()) }, "Script"),
        h("button", { class: "btn", disabled: !parado(), onclick: () => inserir(novaEspera()) }, "Espera"),
        h("button", { class: "btn", disabled: !parado() || sel < 0, onclick: () => mudar(() => { rot.itens.splice(sel + 1, 0, structuredClone(rot.itens[sel])); sel++; }) }, "Duplicar"),
        h("button", { class: "btn", "aria-label": "Mover para cima", disabled: !parado() || sel <= 0, onclick: () => mover(-1) }, "↑"),
        h("button", { class: "btn", "aria-label": "Mover para baixo", disabled: !parado() || sel < 0 || sel >= rot.itens.length - 1, onclick: () => mover(1) }, "↓")),
      h("div", { class: "cartao col" },
        h("b", {}, "O que vai acontecer"),
        previa.length ? (() => {
          const { linhas, resumo } = resumirPrevia(previa, voltas);
          return h("div", { class: "previa" },
            linhas.map(([t, x]) => h("div", {}, h("span", { class: "mudo" }, mm(t)), " ", x)),
            resumo && h("div", { class: "resumo-previa" }, resumo));
        })() : h("div", { class: "mudo" }, "Nada a mostrar ainda.")),
      problemas.map((p) => h("div", { class: "alerta" }, "⚠ ", p)));
    raiz.replaceChildren(pg);
  }

  problemas = (await api.rotinaSalvar(rot)) ?? [];
  if (desativada()) return;
  previa = await api.rotinaSimular(rot);
  if (desativada()) return;
  const aoEsc = (e) => { if (e.key === "Escape" && (menu !== null || menuDur !== null)) { menu = null; menuDur = null; desenhar(); } };
  const aoClique = () => { if (menu !== null || menuDur !== null) { menu = null; menuDur = null; desenhar(); } };
  document.addEventListener("keydown", aoEsc);
  document.addEventListener("click", aoClique);
  const sai = aoMudar(desenhar);
  // Gravou ou apagou um script por atalho enquanto esta página estava aberta: a lista de scripts acompanha.
  const saiTerminou = aoTerminar(async () => { const l = (await api.scripts()).map((s) => s.nome); if (desativada()) return; scripts = l; desenhar(); });
  desenhar();
  return () => {
    ativo = false;
    saiTerminou();
    clearTimeout(timer);
    document.removeEventListener("keydown", aoEsc);
    document.removeEventListener("click", aoClique);
    sai();
  };
}
