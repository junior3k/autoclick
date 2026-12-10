import { api } from "../api.js";
import { h } from "../util.js";
import { aoTerminar } from "../estado.js";

// "1 h 05 min", "4 min 12 s", "38 s"
function duracao(seg) {
  const s = Math.round(seg), hh = Math.floor(s / 3600), mm = Math.floor((s % 3600) / 60), ss = s % 60;
  if (hh) return `${hh} h ${String(mm).padStart(2, "0")} min`;
  return mm ? `${mm} min ${String(ss).padStart(2, "0")} s` : `${ss} s`;
}

const MODOS = { gravar: "Gravar", reproduzir: "Reproduzir", rotina: "Rotina", imagem: "Imagem", texto: "Texto", auto: "Automático" };

function motivo(m) {
  const t = String(m ?? "");
  if (t === "concluído") return "Concluída";
  if (t === "parado") return "Parada por você";
  if (t === "encerrado") return "Encerrada";
  if (t.startsWith("erro")) return "Erro" + t.slice(4);
  return t;
}

// "2026-11-30T01:42:10" → "30/11 01:42"
function quando(iso) {
  const t = String(iso ?? "");
  return t.length >= 16 ? `${t.slice(8, 10)}/${t.slice(5, 7)} ${t.slice(11, 16)}` : "–";
}

const numero = (n) => Number(n ?? 0).toLocaleString("pt-BR");

function totais(t) {
  const itens = [[numero(t.sessoes), "Sessões"], [numero(t.acoes), "Ações"], [numero(t.partidas), "Partidas"], [duracao(t.segundos), "Tempo ativo"], [numero(t.falhas), "Falhas"]];
  return h("div", { class: "tot" }, itens.map(([v, r]) => h("div", {}, h("b", {}, v), h("span", {}, r))));
}

function grafico(dias) {
  const max = Math.max(1, ...dias.map(([, n]) => n));
  return h("section", { class: "cx" }, h("h3", {}, "Ações por dia"), h("p", { class: "sub" }, "Últimos 7 dias (cliques e arrastos)."),
    h("div", { class: "barras", role: "img", "aria-label": "Ações por dia nos últimos 7 dias" },
      dias.map(([d, n]) => h("div", {}, h("em", {}, n ? numero(n) : ""),
        h("i", { style: `height:${Math.max(2, Math.round((n / max) * 80))}px` }), `${d.slice(3, 5)}/${d.slice(0, 2)}`))));
}

function tabela(sessoes) {
  if (!sessoes.length) {
    return h("section", { class: "cx vazio" }, h("p", { class: "mudo" }, "Ainda não há sessões. Grave ou reproduza algo e ela aparece aqui."));
  }
  const cab = ["Terminou", "Função", "Duração", "Ações", "Partidas", "Como terminou"];
  return h("section", { class: "cx tabela" },
    h("table", { class: "sessoes" },
      h("thead", {}, h("tr", {}, cab.map((c, i) => h("th", { class: i === 3 || i === 4 ? "n" : "" }, c)))),
      h("tbody", {}, sessoes.map((s) => h("tr", {},
        h("td", {}, quando(s.fim ?? s.inicio)),
        h("td", {}, MODOS[s.modo] ?? String(s.modo ?? "–")),
        h("td", {}, duracao(Number(s.duracao_seg ?? 0))),
        h("td", { class: "n" }, numero(s.total_acoes)),
        h("td", { class: "n" }, numero(s.partidas)),
        h("td", {}, motivo(s.motivo)))))));
}

export async function montar(area, abortada = () => false) {
  let aviso = "";
  let ativo = true;
  async function desenhar() {
    const d = await api.historico();
    if (abortada() || !ativo) return;
    const limpar = h("button", { class: "btn leve", onclick: () => {
      limpar.hidden = true; sim.hidden = false; nao.hidden = false; pergunta.hidden = false;
    } }, "Limpar histórico");
    const pergunta = h("span", { class: "mudo", hidden: true }, "Apagar todas as sessões?");
    const sim = h("button", { class: "btn perigo", hidden: true, onclick: async () => { await api.historicoLimpar(); aviso = "Histórico apagado."; desenhar(); } }, "Apagar");
    const nao = h("button", { class: "btn", hidden: true, onclick: () => desenhar() }, "Cancelar");
    area.replaceChildren(h("div", { class: "pg" }, h("h1", {}, "Histórico"),
      totais(d.totais), grafico(d.por_dia), tabela(d.sessoes),
      h("div", { class: "rod" },
        h("button", { class: "btn", onclick: () => { aviso = ""; desenhar(); } }, "Atualizar"),
        h("button", { class: "btn", onclick: async () => {
          const p = await api.historicoExportar();
          if (p) { aviso = `Exportado para ${p}`; desenhar(); }
        } }, "Exportar CSV…"),
        limpar, pergunta, sim, nao, aviso && h("span", { class: "mudo" }, aviso))));
  }
  await desenhar();
  // Terminou uma sessão (atalho, rotina, automático…): entra na lista sem precisar de “Atualizar”.
  // Se a pergunta “Apagar todas as sessões?” está aberta, não mexe nela.
  const sai = aoTerminar(() => { if (ativo && !area.querySelector(".btn.perigo:not([hidden])")) desenhar(); });
  return () => { ativo = false; sai(); };
}
