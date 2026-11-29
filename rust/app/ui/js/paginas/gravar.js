import { api } from "../api.js";
import { estado, aoMudar } from "../estado.js";
import { h, icone, resumo, nomeValido } from "../util.js";
import { confirmar, pedirNome } from "../dialogos.js";

const NOVO = "__novo__";

export async function montar(raiz) {
  const atalhos = await api.atalhos();
  let scripts = await api.scripts();
  let alvo = scripts[0]?.nome ?? null;
  let modo = "uma";
  let voltas = 3;
  let menuAberto = null;
  const parado = () => estado.atual === "parado";

  const atual = () => scripts.find((s) => s.nome === alvo);
  const recarregar = async () => { scripts = await api.scripts(); if (!atual()) alvo = scripts[0]?.nome ?? null; desenhar(); };

  async function gravar() {
    if (estado.atual === "gravando") { await api.gravarParar(); await recarregar(); return; }
    if (!alvo) return;
    const s = atual();
    if (s && s.eventos > 0) {
      const ok = await confirmar(`Substituir a gravação de “${alvo}”?`,
        `Já existe uma gravação com ${resumo(s)}. Uma cópia de segurança é guardada antes de substituir.`,
        { ok: "Substituir", perigo: true });
      if (!ok) return;
    }
    await api.gravar(alvo);
  }

  async function novo() {
    let texto = "Dê um nome ao script. Ele vira um arquivo na pasta de gravações.";
    for (;;) {
      const nome = await pedirNome("Novo script", texto);
      if (nome == null) return false;
      if (!nomeValido(nome)) { texto = "Nome inválido: não use \\ / : * ? \" < > | nem termine com ponto ou espaço."; continue; }
      if (scripts.some((s) => s.nome === nome)) { texto = "Já existe um script com esse nome. Escolha outro."; continue; }
      alvo = await api.criar(nome);
      await recarregar();
      return true;
    }
  }

  async function renomear(nome) {
    let texto = "O nome novo vale também nas rotinas que usam este script.";
    for (;;) {
      const novoNome = await pedirNome("Renomear script", texto, nome);
      if (novoNome == null || novoNome === nome) return;
      if (!nomeValido(novoNome)) { texto = "Nome inválido: não use \\ / : * ? \" < > | nem termine com ponto ou espaço."; continue; }
      if (scripts.some((s) => s.nome === novoNome)) { texto = "Já existe um script com esse nome."; continue; }
      await api.renomear(nome, novoNome);
      if (alvo === nome) alvo = novoNome;
      return recarregar();
    }
  }

  async function apagar(nome) {
    const ok = await confirmar(`Apagar “${nome}”?`, "Uma cópia de segurança (.bak) fica na pasta, caso você mude de ideia.", { ok: "Apagar", perigo: true });
    if (!ok) return;
    await api.apagar(nome);
    await recarregar();
  }

  const itensMenu = (s) => [
    ["Usar para gravar", () => { alvo = s.nome; desenhar(); }],
    ["Duplicar", async () => { alvo = (await api.duplicar(s.nome)) ?? alvo; await recarregar(); }],
    ["Renomear", () => renomear(s.nome)],
    ["Apagar", () => apagar(s.nome), true],
  ];

  function linha(s) {
    const aberto = menuAberto === s.nome;
    return h("div", { class: "linha" + (s.nome === alvo ? " atual" : "") },
      h("b", {}, s.nome),
      h("span", { class: "mudo" }, resumo(s)),
      h("span", { class: "grupo" },
        h("button", { class: "btn", onclick: () => alert_editar(s.nome) }, "Editar"),
        h("button", { class: "btn", "aria-label": `Mais ações de ${s.nome}`, "aria-expanded": aberto,
          onclick: (e) => { e.stopPropagation(); menuAberto = aberto ? null : s.nome; desenhar(); } }, icone("mais"))),
      aberto && h("div", { class: "menu", role: "menu", onclick: (e) => e.stopPropagation() },
        itensMenu(s).map(([t, f, risco]) =>
          h("button", { role: "menuitem", class: risco ? "risco" : "", onclick: () => { menuAberto = null; desenhar(); f(); } }, t))));
  }

  function alert_editar(nome) {
    // A página do editor entra numa próxima parte; por ora só avisa no console.
    document.dispatchEvent(new CustomEvent("ac:log", { detail: `Editar “${nome}” chega na próxima parte.` }));
  }

  function desenhar() {
    if (!alvo && scripts.length) alvo = scripts[0].nome;
    const gravando = estado.atual === "gravando";
    const pg = h("div", { class: "pg" },
      h("div", { class: "cab" },
        h("h1", {}, "Gravar"),
        h("div", { class: "dir" },
          h("select", { class: "sel", "aria-label": "Repetição", disabled: !parado(),
            onchange: (e) => { modo = e.target.value; desenhar(); } },
            [["uma", "Uma vez"], ["n", "Repetir N vezes"], ["loop", "Em loop"]]
              .map(([v, t]) => h("option", { value: v, selected: v === modo }, t))),
          modo === "n" && h("input", { class: "campo", type: "number", min: 1, max: 9999, value: voltas, "aria-label": "Número de voltas",
            disabled: !parado(), oninput: (e) => { voltas = Math.max(1, parseInt(e.target.value) || 1); } }),
          h("button", { class: "btn pri grande", disabled: !alvo || !(parado() || estado.atual === "reproduzindo" || estado.atual === "pausado"),
            onclick: () => (parado() ? api.reproduzir(alvo, modo, voltas) : api.parar()) },
            icone(parado() ? "play" : "parar"), parado() ? "Reproduzir" : "Parar"))),
      h("div", { class: "cartao" },
        h("button", { class: "btn rec grande", disabled: !alvo || (!gravando && !parado()), onclick: gravar },
          icone(gravando ? "parar" : "ponto"), gravando ? "Terminar" : "Gravar"),
        h("div", { class: "ajuda" },
          h("b", {}, alvo ? `Gravando em: ${alvo}` : "Crie um script para gravar"),
          h("div", { class: "mudo" }, `Aperte ${atalhos.parar} para terminar. Já tem gravação neste nome? Pedimos confirmação antes de substituir.`)),
        // Sem scripts a lista só teria "+ Novo script…" (escolher o que já está escolhido não dispara nada): vira botão.
        scripts.length
          ? h("select", { class: "sel", "aria-label": "Script", disabled: !parado(),
              onchange: async (e) => { if (e.target.value === NOVO) { if (!(await novo())) desenhar(); } else { alvo = e.target.value; desenhar(); } } },
              scripts.map((s) => h("option", { value: s.nome, selected: s.nome === alvo }, s.nome)),
              h("option", { value: NOVO }, "+ Novo script…"))
          : h("button", { class: "btn", disabled: !parado(), onclick: () => novo() }, "+ Novo script…")),
      h("div", { class: "mudo titulo-lista" }, "Seus scripts"),
      h("div", { class: "lista" },
        scripts.length ? scripts.map(linha) : h("div", { class: "vazio" }, "Nenhum script ainda. Grave o primeiro ou importe um arquivo."),
        h("button", { class: "importar", onclick: async () => { alvo = (await api.importar()) ?? alvo; await recarregar(); } }, "+ Importar arquivo .json")));
    raiz.replaceChildren(pg);
  }

  document.addEventListener("click", () => { if (menuAberto) { menuAberto = null; desenhar(); } });
  document.addEventListener("keydown", (e) => { if (e.key === "Escape" && menuAberto) { menuAberto = null; desenhar(); } });
  aoMudar(desenhar);
  desenhar();
}
