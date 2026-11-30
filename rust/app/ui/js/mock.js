// Dados de exemplo para ver e testar a interface fora do app.
// Imita o motor: gravar, reproduzir, parar, renomear, duplicar, apagar.
export function criarMock() {
  let scripts = [
    { nome: "coleta", eventos: 47, segundos: 38 },
    { nome: "loja", eventos: 112, segundos: 80 },
    { nome: "missão diária", eventos: 23, segundos: 15 },
  ];
  const ouvintes = new Set();
  const emitir = (e) => ouvintes.forEach((f) => f(e));
  let timer = null;
  const hora = () => new Date().toTimeString().slice(0, 8);
  const log = (texto) => emitir({ tipo: "log", hora: hora(), texto });
  let pausadoMock = false;
  const cfg = { tema: "escuro", coordenadas: "topo", janela: "", checar_janela: true, teclado: true, atraso: 3, velocidade: 1.0, pausa_loop: 1.0, som_volta: false, som_gravacao: true, som_reproducao: true, som_contagem: false, som_tipo: "sino", som_volume: 37, som_arquivo: "" };
  const estado = (e) => emitir({ tipo: "estado", estado: e });
  const unico = (base) => {
    let n = base, i = 2;
    while (scripts.some((s) => s.nome === n)) n = `${base} ${i++}`;
    return n;
  };
  const pronto = (v) => Promise.resolve(v);
  let rotina = {
    voltas: 0, pausa_entre_scripts: 2, pausa_volta: 1, intervalos: [],
    itens: [
      { tipo: "script", script: "coleta", vezes: 3 },
      { tipo: "esperar", segundos: 300, durante: ["loja"] },
      { tipo: "esperar", segundos: 900, durante: [] },
    ],
  };
  const problemas = (r) => {
    const p = [];
    if (!r.itens.length) return ["A rotina está vazia: adicione ao menos um script."];
    r.itens.forEach((it, i) => {
      if (it.tipo === "script" && !scripts.some((s) => s.nome === it.script)) p.push(`Item ${i + 1}: o script “${it.script}” não existe.`);
      if (it.tipo === "esperar" && !(it.segundos > 0)) p.push(`Item ${i + 1}: o tempo de espera precisa ser maior que zero.`);
    });
    return p;
  };
  const dur = (n) => scripts.find((s) => s.nome === n)?.segundos ?? 0;
  const mm = (t) => `${String(Math.floor(t / 60)).padStart(2, "0")}:${String(Math.floor(t % 60)).padStart(2, "0")}`;
  const simular = (r) => {
    const ev = []; let t = 0, volta = 0;
    while ((r.voltas === 0 || volta < r.voltas) && ev.length < 30 && t < 3600) {
      volta++; ev.push([t, `— volta ${volta} —`]);
      for (const it of r.itens) {
        if (it.tipo === "script") for (let v = 0; v < (it.vezes || 1); v++) { ev.push([t, `${it.script}${it.vezes > 1 ? ` (${v + 1}/${it.vezes})` : ""}`]); t += dur(it.script) + r.pausa_entre_scripts; }
        else if (it.tipo === "esperar") { ev.push([t, `  esperar ${it.segundos} s`]); for (const d of it.durante || []) { ev.push([t, `${d}  (durante a espera)`]); } t += it.segundos; }
      }
      t += r.pausa_volta;
    }
    return ev.map(([s, x]) => [s, x]);
  };

  return {
    mock: true,
    scripts: () => pronto(scripts.map((s) => ({ ...s }))),
    jogo: () => pronto({ nome: "Caramel" }),
    versao: () => pronto("0.16.0 (prévia)"),
    atalhos: () => pronto({ pausar: cfg.atalho_pausar ?? "F8", parar: cfg.atalho_parar ?? "F9", gravar: cfg.atalho_gravar ?? "F10", reproduzir: cfg.atalho_reproduzir ?? "F11" }),
    gravar(nome) {
      estado("gravando");
      log(`● gravando em ${nome}`);
      return pronto();
    },
    gravarParar() {
      estado("parado");
      const alvo = scripts[0];
      log(`■ gravação salva · ${alvo ? alvo.eventos : 0} eventos`);
      return pronto();
    },
    reproduzir(nome, modo, voltas) {
      const s = scripts.find((x) => x.nome === nome);
      estado("reproduzindo");
      log(`▶ ${nome} · ${s ? s.eventos : 0} eventos`);
      let volta = 1;
      const total = modo === "loop" ? Infinity : modo === "n" ? voltas : 1;
      clearInterval(timer);
      timer = setInterval(() => {
        if (volta >= total) {
          clearInterval(timer);
          estado("parado");
          log("■ terminou");
        } else {
          volta++;
          log(`↻ volta ${volta}`);
        }
      }, 1200);
      return pronto();
    },
    pausar() { const p = !pausadoMock; pausadoMock = p; estado(p ? "pausado" : "reproduzindo"); log(p ? "⏸ Pausado." : "▶ Continuando."); return pronto(); },
    parar() { clearInterval(timer); pausadoMock = false; estado("parado"); log("■ parado"); return pronto(); },
    criar(nome) {
      const n = unico(nome);
      scripts.push({ nome: n, eventos: 0, segundos: 0 });
      return pronto(n);
    },
    duplicar(nome) {
      const s = scripts.find((x) => x.nome === nome);
      if (!s) return pronto(null);
      const n = unico(`${nome} cópia`);
      scripts.push({ ...s, nome: n });
      return pronto(n);
    },
    renomear(de, para) {
      const s = scripts.find((x) => x.nome === de);
      if (s) s.nome = para;
      return pronto();
    },
    apagar(nome) {
      scripts = scripts.filter((x) => x.nome !== nome);
      return pronto();
    },
    importar() {
      const n = unico("importado");
      scripts.push({ nome: n, eventos: 9, segundos: 7 });
      return pronto(n);
    },
    rotina: () => pronto(structuredClone(rotina)),
    rotinaSalvar(r) { rotina = structuredClone(r); return pronto(problemas(r)); },
    rotinaSimular: (r) => pronto(simular(r)),
    rotinaIniciar() { estado("reproduzindo"); log("▶ rotina iniciada"); return pronto(); },
    config: () => pronto(structuredClone(cfg)),
    selecao() { return pronto(null); },
    somOuvir(evento) { console.log("som:", evento); return pronto(null); },
    somArquivo() { return pronto("C:\\Sons\\meu_aviso.wav"); },
    configDefinir(chave, valor) {
      const T = { atalho_pausar: ["F8", "Pausar"], atalho_parar: ["F9", "Parar"], atalho_gravar: ["F10", "Gravar"], atalho_reproduzir: ["F11", "Reproduzir"] };
      const dono = T[chave] && Object.entries(T).find(([k, [p]]) => k !== chave && (cfg[k] ?? p) === valor);
      if (dono) return Promise.reject(new Error(`Essa tecla já é o atalho de ${dono[1][1]}. Escolha outra.`));
      cfg[chave] = valor; return pronto(structuredClone(cfg)); },
    aoEvento(cb) {
      // Prévia no navegador: a posição do ponteiro faz o papel do mouse do sistema.
      document.addEventListener("mousemove", (e) => cb({ tipo: "mouse", x: e.screenX, y: e.screenY }));
      ouvintes.add(cb);
      return pronto(() => ouvintes.delete(cb));
    },
  };
}
