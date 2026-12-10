// Estado compartilhado do app: o que o motor está fazendo e o log.
const ouvintes = new Set();
export const estado = { atual: "parado", log: [], espera: null }; // espera: instante (ms) em que a espera da rotina termina

/** Tempo que falta, só com as unidades necessárias: 01:12:45 · 08:32 · 45. */
export function formatarContagem(segundos) {
  const t = Math.max(0, Math.ceil(segundos));
  const [hh, mm, ss] = [Math.floor(t / 3600), Math.floor((t % 3600) / 60), t % 60];
  const d = (n) => String(n).padStart(2, "0");
  return hh > 0 ? `${d(hh)}:${d(mm)}:${d(ss)}` : mm > 0 ? `${d(mm)}:${d(ss)}` : d(ss);
}

export function aoMudar(f) { ouvintes.add(f); return () => ouvintes.delete(f); }
export function avisar() { ouvintes.forEach((f) => f(estado)); }

const ouvintesMouse = new Set();
export function aoMouse(f) { ouvintesMouse.add(f); return () => ouvintesMouse.delete(f); }

// Andamento do modo Automático (status, foto ao vivo, fim): chega ~1 vez por segundo e não mexe no console.
const ouvintesAuto = new Set();
export function aoAuto(f) { ouvintesAuto.add(f); return () => ouvintesAuto.delete(f); }

// Quando uma gravação/reprodução termina (por botão, atalho ou sozinha), os arquivos já foram gravados:
// as páginas que mostram scripts, histórico ou estatísticas se atualizam por aqui.
export function aoTerminar(f) { const g = () => f(); window.addEventListener("sessao-terminou", g); return () => window.removeEventListener("sessao-terminou", g); }

export function aplicar(ev) {
  if (typeof ev.tipo === "string" && ev.tipo.startsWith("auto_")) { ouvintesAuto.forEach((f) => f(ev)); return; }
  // O mouse chega ~15 vezes por segundo: só atualiza os números, sem redesenhar páginas.
  if (ev.tipo === "mouse") { ouvintesMouse.forEach((f) => f(ev.x, ev.y)); return; }
  if (ev.tipo === "estado") {
    const antes = estado.atual;
    estado.atual = ev.estado;
    if (ev.estado === "parado") estado.espera = null;
    if (ev.estado === "parado" && antes !== "parado") setTimeout(() => window.dispatchEvent(new CustomEvent("sessao-terminou", { detail: { antes } })), 0);
  }
  if (ev.tipo === "log") {
    const espera = /^\s*esperando\s+(\d+(?:\.\d+)?)\s+s\s*$/i.exec(ev.texto ?? ""); // linha que a rotina escreve ao começar uma espera
    if (espera) estado.espera = Date.now() + Number(espera[1]) * 1000;
    estado.log.push({ hora: ev.hora, texto: ev.texto });
    if (estado.log.length > 500) estado.log.shift();
  }
  avisar();
}
