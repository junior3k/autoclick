import { api } from "../api.js";
import { estado, aoMudar, aoTerminar } from "../estado.js";
import { h, icone, resumo, nomeValido } from "../util.js";
import { confirmar, pedirNome } from "../dialogos.js";
import { abrirEditor } from "../editor_gravacao.js";

// O que estava marcado na página; sobrevive a trocar de página no menu (montar roda de novo a cada visita).
const lembrado = { alvo: null, modo: "uma", voltas: 3 };

export async function montar(raiz, abortada = () => false) {
  let ativo = true;
  const desativada = () => !ativo || abortada();
  const atalhos = await api.atalhos();
  if (desativada()) return;
  let scripts = await api.scripts();
  if (desativada()) return;
  let alvo = scripts.some((s) => s.nome === lembrado.alvo) ? lembrado.alvo : (scripts[0]?.nome ?? null);
  let modo = lembrado.modo;
  let voltas = lembrado.voltas;
  let menuAberto = null;
  const parado = () => estado.atual === "parado";

  const atual = () => scripts.find((s) => s.nome === alvo);
  // Só vale a resposta mais recente: duas atualizações seguidas (botão + fim da gravação) não se atropelam.
  let seq = 0;
  const recarregar = async () => { const minha = ++seq; const lista = await api.scripts(); if (desativada() || minha !== seq) return; scripts = lista; if (!atual()) alvo = scripts[0]?.nome ?? null; desenhar(); };

  async function gravar() {
    // A gravação termina em segundo plano e só então salva o arquivo; quem recarrega a lista é o aviso de “terminou” (abaixo).
    if (estado.atual === "gravando") { await api.gravarParar(); return; }
    if (!alvo && !(await novo())) return;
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
    ["Duplicar", async () => { alvo = (await api.duplicar(s.nome)) ?? alvo; await recarregar(); }],
    ["Renomear", () => renomear(s.nome)],
    ["Apagar", () => apagar(s.nome), true],
  ];

  function linha(s) {
    const aberto = menuAberto === s.nome;
    const escolhido = s.nome === alvo;
    return h("div", { class: "linha" + (escolhido ? " atual" : ""), role: "radio", "aria-checked": escolhido, tabindex: 0,
      onclick: () => { if (parado() && !escolhido) { alvo = s.nome; desenhar(); } },
      onkeydown: (e) => { if ((e.key === "Enter" || e.key === " ") && e.target === e.currentTarget) { e.preventDefault(); if (parado()) { alvo = s.nome; desenhar(); } } } },
      h("span", { class: "marca-radio" }),
      h("b", {}, s.nome),
      h("span", { class: "mudo" }, resumo(s)),
      h("span", { class: "grupo" },
        h("button", { class: "btn", onclick: (e) => { e.stopPropagation(); alert_editar(s.nome); } }, "Editar"),
        h("button", { class: "btn", "aria-label": `Mais ações de ${s.nome}`, "aria-expanded": aberto, disabled: !parado(),
          onclick: (e) => { e.stopPropagation(); menuAberto = aberto ? null : s.nome; desenhar(); } }, icone("mais"))),
      aberto && h("div", { class: "menu", role: "menu", onclick: (e) => e.stopPropagation() },
        itensMenu(s).map(([t, f, risco]) =>
          h("button", { role: "menuitem", class: risco ? "risco" : "", onclick: () => { menuAberto = null; desenhar(); f(); } }, t))));
  }

  const alert_editar = (nome) => abrirEditor(nome, recarregar).catch((e) => document.dispatchEvent(new CustomEvent("ac:log", { detail: `Não consegui abrir “${nome}”: ${String(e?.message ?? e)}` })));

  // F10/F11 agem no que está marcado aqui, então o app precisa saber.
  const avisarSelecao = () => { Object.assign(lembrado, { alvo, modo, voltas }); return api.selecao(alvo, modo, voltas).catch(() => {}); };

  function desenhar() {
    if (desativada()) return;
    if (!alvo && scripts.length) alvo = scripts[0].nome;
    avisarSelecao();
    const gravando = estado.atual === "gravando";
    const s = atual();
    const nome = alvo ? `“${alvo}”` : "";
    const gravado = !!s && s.eventos > 0;
    const quanto = modo === "loop" ? "sem parar, até você apertar" : modo === "n" ? `${voltas} ${voltas === 1 ? "vez" : "vezes"}` : "uma vez";
    const pg = h("div", { class: "pg" },
      h("h1", {}, "Gravar"),
      h("section", { class: "cartao acao" },
        h("button", { class: "btn rec grande botao-acao", disabled: !(parado() || gravando), onclick: gravar },
          icone(gravando ? "parar" : "ponto"), gravando ? "Gravando…" : "Gravar"),
        h("div", { class: "ajuda" },
          h("b", {}, alvo ? `Gravar em ${nome}` : "Gravar um script novo"),
          h("div", { class: "mudo" }, gravando
            ? `Faça o que quer gravar e aperte ${atalhos.parar} para terminar.`
            : alvo ? (gravado ? `Substitui a gravação atual; guardamos uma cópia antes. ${atalhos.parar} termina.` : `Contagem de 3 segundos, depois ${atalhos.parar} termina.`)
                   : "Vamos pedir um nome e começar a gravar."))),
      h("section", { class: "cartao acao" },
        h("button", { class: "btn pri grande botao-acao", disabled: !(parado() && gravado), onclick: () => api.reproduzir(alvo, modo, voltas) },
          icone("play"), "Reproduzir"),
        h("div", { class: "ajuda" },
          h("b", {}, alvo ? `Reproduzir ${nome}` : "Reproduzir"),
          h("div", { class: "mudo" }, gravado ? `Toca ${quanto}. ${atalhos.parar} para tudo, ${atalhos.pausar} pausa.` : "Grave este script primeiro.")),
        h("div", { class: "seg", role: "group", "aria-label": "Repetição" },
          [["uma", "1 vez"], ["n", "N vezes"], ["loop", "Loop"]].map(([v, t]) =>
            h("button", { class: v === modo ? "on" : "", "aria-pressed": v === modo, disabled: !parado(), onclick: () => { modo = v; desenhar(); } }, t)),
          modo === "n" && h("input", { class: "campo", type: "number", min: 1, max: 9999, value: voltas, "aria-label": "Número de voltas",
            disabled: !parado(), oninput: (e) => { voltas = Math.max(1, parseInt(e.target.value) || 1); avisarSelecao(); } }))),
      h("div", { class: "mudo titulo-lista" }, "Seus scripts"),
      h("div", { class: "lista", role: "radiogroup", "aria-label": "Script" },
        scripts.length ? scripts.map(linha) : h("div", { class: "vazio" }, "Nenhum script ainda. Grave o primeiro ou importe um arquivo."),
        h("div", { class: "novos" },
          h("button", { class: "importar", disabled: !parado(), onclick: () => novo() }, "Criar"),
          h("button", { class: "importar", disabled: !parado(), onclick: async () => { alvo = (await api.importar()) ?? alvo; await recarregar(); } }, "Importar"))));
    raiz.replaceChildren(pg);
  }

  const aoClique = () => { if (menuAberto) { menuAberto = null; desenhar(); } };
  const aoEsc = (e) => { if (e.key === "Escape" && menuAberto) { menuAberto = null; desenhar(); } };
  document.addEventListener("click", aoClique);
  document.addEventListener("keydown", aoEsc);
  const sai = aoMudar(desenhar);
  const saiTerminou = aoTerminar(recarregar); // F9/F10 ou fim sozinho: a lista (nº de eventos) muda sem ninguém clicar
  desenhar();
  return () => {
    ativo = false;
    saiTerminou();
    document.removeEventListener("click", aoClique);
    document.removeEventListener("keydown", aoEsc);
    sai();
  };
}
