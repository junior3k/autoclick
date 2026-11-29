// Funções pequenas usadas por várias páginas.
export function h(tag, attrs = {}, ...filhos) {
  const el = document.createElement(tag);
  for (const [k, v] of Object.entries(attrs)) {
    if (v === false || v == null) continue;
    if (k.startsWith("on")) el.addEventListener(k.slice(2), v);
    else if (k === "class") el.className = v;
    else el.setAttribute(k, v === true ? "" : v);
  }
  for (const f of filhos.flat()) if (f !== false && f != null) el.append(f instanceof Node ? f : document.createTextNode(String(f)));
  return el;
}

export function tempo(seg) {
  if (seg < 60) return `${seg} s`;
  const m = Math.floor(seg / 60), s = seg % 60;
  return s ? `${m} min ${s} s` : `${m} min`;
}

export function resumo(s) {
  if (!s.eventos) return "ainda sem gravação";
  return `${s.eventos} ${s.eventos === 1 ? "evento" : "eventos"} · ${tempo(s.segundos)}`;
}

// Nomes de script viram nomes de arquivo: sem barras nem caracteres proibidos no Windows.
export function nomeValido(nome) {
  return nome.length > 0 && nome.length <= 40 && !/[\\/:*?"<>|]/.test(nome) && !/[. ]$/.test(nome);
}

export function icone(nome) {
  const ns = "http://www.w3.org/2000/svg";
  const svg = document.createElementNS(ns, "svg");
  svg.setAttribute("class", "i");
  svg.setAttribute("viewBox", "0 0 16 16");
  svg.setAttribute("aria-hidden", "true");
  const p = document.createElementNS(ns, "path");
  p.setAttribute("d", {
    play: "M4 2.5v11l9-5.5z",
    ponto: "M8 3a5 5 0 1 0 0 10A5 5 0 0 0 8 3z",
    parar: "M4 4h8v8H4z",
    mais: "M3 6.5a1.5 1.5 0 1 1 0 3 1.5 1.5 0 0 1 0-3zm5 0a1.5 1.5 0 1 1 0 3 1.5 1.5 0 0 1 0-3zm5 0a1.5 1.5 0 1 1 0 3 1.5 1.5 0 0 1 0-3z",
    cima: "M2 11l6-6 6 6z",
  }[nome]);
  svg.append(p);
  return svg;
}
