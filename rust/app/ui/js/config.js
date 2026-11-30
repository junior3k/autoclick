// Aplica as configurações de aparência que valem para o app todo (tema e coordenadas do mouse).
import { aoMouse } from "./estado.js";

const q = (s) => document.querySelector(s);
let cfg = { tema: "escuro", coordenadas: "rodape" };
const forcado = new URLSearchParams(location.search).get("tema"); // só para as capturas de tela de teste

export function aplicarConfig(nova) {
  cfg = { ...cfg, ...nova };
  document.documentElement.dataset.tema = forcado === "claro" || forcado === "escuro" ? forcado : cfg.tema === "claro" ? "claro" : "escuro";
  const c = q("#coord");
  const modo = ["topo", "rodape", "oculto"].includes(cfg.coordenadas) ? cfg.coordenadas : "rodape";
  c.hidden = modo === "oculto";
  if (modo === "rodape") q("#console-barra").insertBefore(c, q("#console-barra .mais"));
  else q(".topo").insertBefore(c, q(".topo .acoes"));
  window.dispatchEvent(new Event("config"));
}

export const configAtual = () => cfg;

export function ligarMouse() {
  aoMouse((x, y) => { q("#cx").textContent = x; q("#cy").textContent = y; });
}
