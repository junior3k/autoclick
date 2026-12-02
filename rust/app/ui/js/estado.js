// Estado compartilhado do app: o que o motor está fazendo e o log.
const ouvintes = new Set();
export const estado = { atual: "parado", log: [] };

export function aoMudar(f) { ouvintes.add(f); return () => ouvintes.delete(f); }
export function avisar() { ouvintes.forEach((f) => f(estado)); }

const ouvintesMouse = new Set();
export function aoMouse(f) { ouvintesMouse.add(f); return () => ouvintesMouse.delete(f); }

// Andamento do modo Automático (status, foto ao vivo, fim): chega ~1 vez por segundo e não mexe no console.
const ouvintesAuto = new Set();
export function aoAuto(f) { ouvintesAuto.add(f); return () => ouvintesAuto.delete(f); }

export function aplicar(ev) {
  if (typeof ev.tipo === "string" && ev.tipo.startsWith("auto_")) { ouvintesAuto.forEach((f) => f(ev)); return; }
  // O mouse chega ~15 vezes por segundo: só atualiza os números, sem redesenhar páginas.
  if (ev.tipo === "mouse") { ouvintesMouse.forEach((f) => f(ev.x, ev.y)); return; }
  if (ev.tipo === "estado") estado.atual = ev.estado;
  if (ev.tipo === "log") {
    estado.log.push({ hora: ev.hora, texto: ev.texto });
    if (estado.log.length > 500) estado.log.shift();
  }
  avisar();
}
