// Dados de exemplo para ver e testar a interface fora do app.
// Imita o motor: gravar, reproduzir, parar, renomear, duplicar, apagar.
function pngMock(cor, w = 640, h = 360) {
  const c = document.createElement("canvas"); c.width = w; c.height = h;
  const x = c.getContext("2d"); x.fillStyle = cor; x.fillRect(0, 0, w, h);
  x.strokeStyle = "#00dc00"; x.lineWidth = 2; x.strokeRect(w * 0.45, h * 0.5, w * 0.1, h * 0.07);
  return c.toDataURL();
}


function vistaEdicao(eventos) {
  const rot = { clique: "Clique", tecla: "Tecla", arrasto: "Arrasto", roda: "Roda", aguardar: "Marcador" };
  const det = (e) => e.tipo === "clique" ? `esquerdo em (${e.x}, ${e.y})${e.botao ? ` [${e.botao}]` : ""}` : e.tipo === "tecla" ? `${e.tecla} ${e.estado === "baixo" ? "↓" : "↑"}`
    : e.tipo === "roda" ? `${e.passos < 0 ? "↓ para baixo" : "↑ para cima"} ×${Math.abs(e.passos)} em (${e.x}, ${e.y})`
    : e.tipo === "arrasto" ? `(${e.x}, ${e.y}) até (${e.x2}, ${e.y2}) [${e.botao}]` : `esperar [${e.botao}] ${e.ate} (até ${e.timeout}s; se estourar: ${e.ao_estourar})`;
  const linhas = eventos.map((e, k) => { const g = e.t - (k ? eventos[k - 1].t : 0);
    return { t: e.t.toFixed(2), espera: g.toFixed(2), longa: g > 5, tipo: rot[e.tipo], det: det(e), classe: e.tipo === "aguardar" ? "marcador" : e.tipo === "tecla" ? "tecla" : "" }; });
  return { eventos, linhas, longas: linhas.filter((l) => l.longa).length,
    duracao: Math.max(0, ...eventos.map((e) => e.t)), problemas: [] };
}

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
  const cfg = { tema: "escuro", coordenadas: "rodape", janela: "", checar_janela: true, teclado: true, gravar_roda: true, atraso: 3, velocidade: 1.0, pausa_loop: 1.0, som_volta: false, som_gravacao: true, som_reproducao: true, som_contagem: false, som_tipo: "sino", som_volume: 37, som_arquivo: "" };
  const estado = (e) => emitir({ tipo: "estado", estado: e });
  window.__mockEstado = estado; window.__mockScripts = () => scripts; // só para testes no navegador: simula o atalho F9/F10
  const unico = (base) => {
    let n = base, i = 2;
    while (scripts.some((s) => s.nome === n)) n = `${base} ${i++}`;
    return n;
  };
  const pronto = (v) => Promise.resolve(v);
  const ouvPasso = new Set(), ouvF6 = new Set();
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

  // Jogos (prévia no navegador): lista na memória.
  const jogosMock = [
    { slug: "geral", nome: "Geral", ids: [], assinatura: [], botoes: null, geral: true, opcoes: 0 },
    { slug: "caramel", nome: "Caramel", ids: ["123456", "789012"], assinatura: ["logo_caramel"], botoes: 12, geral: false, opcoes: 3 },
    { slug: "blox-fruits", nome: "Blox Fruits", ids: [], assinatura: [], botoes: 3, geral: false, opcoes: 0 },
  ];
  let atualMock = "caramel";
  const listaJogos = () => ({ atual: atualMock, nome_atual: jogosMock.find((j) => j.slug === atualMock).nome, jogos: structuredClone(jogosMock), detectar_jogo: cfg.detectar_jogo === true });
  const trocarJogo = (slug) => {
    if (!jogosMock.some((j) => j.slug === slug)) return Promise.reject(new Error("Esse jogo não existe."));
    atualMock = slug; const nome = jogosMock.find((j) => j.slug === slug).nome;
    log(`🎮 Jogo: ${nome}`); emitir({ tipo: "jogo", nome });
    return pronto(listaJogos());
  };

  return {
    mock: true,
    scripts: () => pronto(scripts.map((s) => ({ ...s }))),
    jogo: () => pronto({ nome: jogosMock.find((j) => j.slug === atualMock).nome }),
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
    editCarregar(nome) {
      const eventos = [{ t: 0, tipo: "clique", x: 640, y: 360, mouse: "esquerdo" }, { t: 0.42, tipo: "tecla", tecla: "e", vk: 69, estado: "baixo" }, { t: 0.55, tipo: "tecla", tecla: "e", vk: 69, estado: "cima" },
        { t: 1.1, tipo: "clique", x: 812, y: 440, mouse: "esquerdo", botao: "maximo" }, { t: 1.8, tipo: "aguardar", botao: "maximo", timeout: 30, ate: "aparecer", ao_estourar: "avisar" }, { t: 2.35, tipo: "clique", x: 700, y: 520, mouse: "esquerdo" },
        { t: 3, tipo: "arrasto", x: 200, y: 500, x2: 640, y2: 300, botao: "torre" }, { t: 12.2, tipo: "clique", x: 640, y: 360, mouse: "esquerdo" }];
      return pronto({ ...vistaEdicao(eventos), nome, janela: { rect: [0, 0, 1280, 720] }, contagem: 3, esconder_passo: true, esconder_voltar: true, caminho: `jogos/caramel/gravacoes/${nome}.json`, cauda: 2, botoes: ["maximo", "proxima", "torre"] });
    },
    editOperar(op, eventos, indices, params) {
      const idx = [...indices].sort((a, b) => a - b), i = idx[0];
      let n = eventos.map((e) => ({ ...e })), selecao = idx, aviso = null;
      if (op === "apagar") { n = n.filter((_, k) => !idx.includes(k)); selecao = [i]; }
      else if (op === "duplicar") { n = [...n, ...idx.map((k) => ({ ...eventos[k], t: Math.round((eventos.at(-1).t + 0.3 + k * 0.1) * 100) / 100 }))]; selecao = []; }
      else if (op === "espera") { if (!Number.isFinite(params.valor)) return Promise.reject(new Error("Digite um número (ex.: 2,5).")); n.slice(i).forEach((e) => { e.t = Math.round((e.t + params.valor) * 1e4) / 1e4; }); selecao = [i]; }
      else if (op === "ajustar") { n[i].t = params.valor; n.sort((a, b) => a.t - b.t); selecao = [i]; }
      else if (op === "marcador") { if (!params.botao) return Promise.reject(new Error("Escolha o botão a verificar.")); const p = i ?? n.length; n.splice(p, 0, { t: n[p]?.t ?? 0, tipo: "aguardar", ...params }); selecao = [p]; }
      else if (op === "ver") { selecao = []; }
      else if (op === "editar") {
        const e = n[i]; const { rect, ...resto } = params;
        if (resto.tecla !== undefined && resto.vk === undefined) resto.vk = resto.tecla.toUpperCase().charCodeAt(0);
        Object.assign(e, resto); n.sort((a, b) => a.t - b.t); selecao = [n.indexOf(e)];
      }
      else if (op === "inserir") {
        const { rect, modo, intervalo, tipo, t, ...r } = params; const t0 = t ?? (n.at(-1)?.t ?? 0) + 0.5;
        let novos;
        if (tipo === "tecla") { const nome = r.tecla || String.fromCharCode(r.vk); const mk = (tt, est) => ({ t: tt, tipo: "tecla", tecla: nome, vk: r.vk ?? nome.toUpperCase().charCodeAt(0), estado: est });
          novos = modo === "apertar" ? [mk(t0, "baixo")] : modo === "soltar" ? [mk(t0, "cima")] : [mk(t0, "baixo"), mk(Math.round((t0 + intervalo) * 1e4) / 1e4, "cima")]; }
        else if (tipo === "clique") novos = [{ t: t0, tipo: "clique", mouse: r.mouse, x: r.x, y: r.y, botao: r.botao }];
        else novos = [{ t: t0, tipo: "roda", passos: r.passos, x: r.x, y: r.y, duracao: 0 }];
        n.push(...novos); n.sort((a, b) => a.t - b.t); selecao = novos.map((e) => n.indexOf(e));
      }
      else if (op === "espera_antes") {
        const g = n[i].t - (i ? n[i - 1].t : 0), d = params.valor - g;
        if (params.deslocar) n.slice(i).forEach((e) => { e.t = Math.round((e.t + d) * 1e4) / 1e4; }); else { n[i].t = Math.round((n[i].t + d) * 1e4) / 1e4; n.sort((a, b) => a.t - b.t); }
        selecao = [i];
      }
      else if (op === "encurtar_esperas") {
        if (params.para >= params.acima) return Promise.reject(new Error("O novo valor precisa ser menor que o limite."));
        let corte = 0, c = 0, ant = 0; n.forEach((e) => { const g = e.t - ant; ant = e.t; if (g > params.acima) { corte += g - params.para; c++; } e.t = Math.round((e.t - corte) * 1e4) / 1e4; });
        if (!c) return Promise.reject(new Error("Não há esperas acima do limite."));
        aviso = `${c} espera(s) encurtada(s); o script ficou ${corte.toFixed(1)} s mais curto.`;
      }
      else if (op === "cortar_antes") { const b = n[i].t; n = n.slice(i).map((e) => ({ ...e, t: Math.round((e.t - b) * 100) / 100 })); selecao = [0]; }
      else if (op === "cortar_depois") { n = n.slice(0, idx.at(-1) + 1); selecao = []; }
      return pronto({ ...vistaEdicao(n), selecao, aviso });
    },
    editNomeDaTecla: (vk) => pronto(vk >= 65 && vk <= 90 ? String.fromCharCode(vk) : vk >= 48 && vk <= 57 ? String.fromCharCode(vk) : vk === 32 ? "Espaço" : `VK_${vk.toString(16).toUpperCase()}`),
    editPasso(nome, eventos, de, ate, contagem) {
      window.__passos = (window.__passos ?? []).concat([[de, ate, contagem]]);
      estado("reproduzindo");
      setTimeout(() => { estado("parado"); const e = eventos[ate]; const esp = e?.x !== undefined ? [e.x, e.y] : null;
        ouvPasso.forEach((cb) => cb({ ok: true, motivo: "", de, ate, esperado: esp, cursor: esp ? [esp[0] + 1, esp[1]] : null, janela_ativa: true })); }, 150 + contagem * 0);
      return pronto();
    },
    janelasListar: () => pronto([
      { titulo: "Planilha de custos — Google Chrome", programa: "chrome.exe", ativa: true, valor_programa: "exe:chrome.exe" },
      { titulo: "Sem título - Bloco de Notas", programa: "notepad.exe", ativa: false, valor_programa: "exe:notepad.exe" },
      { titulo: "Roblox", programa: "robloxplayerbeta.exe", ativa: false, valor_programa: "exe:robloxplayerbeta.exe" }]),
    editVoltar(nome, eventos, indice, contagem, esconder) {
      window.__voltas = (window.__voltas ?? []).concat([[indice, contagem, esconder]]);
      const e = eventos[indice];
      const aviso = e.tipo === "tecla" && e.estado === "cima" ? `evento ${indice + 1}: segurou S por 0,8 s (oposta de ${e.tecla}).` : e.tipo === "tecla" ? `evento ${indice + 1}: ${e.tecla} ↓ não tem o que desfazer (só a soltura move o personagem).` : `evento ${indice + 1}: clique/arrasto não foi desfeito.`;
      setTimeout(() => ouvPasso.forEach((cb) => cb({ ok: true, motivo: "", voltar: true, de: indice, ate: indice, esperado: null, cursor: [640, 360], janela_ativa: true, aviso })), 150);
      return pronto();
    },
    editPassoSoltar: () => pronto(),
    aoEditorPasso(cb) { ouvF6.add(cb); window.__f6 = () => ouvF6.forEach((f) => f()); return pronto(() => ouvF6.delete(cb)); },
    aoPassoFim(cb) { ouvPasso.add(cb); return pronto(() => ouvPasso.delete(cb)); },
    editSalvar(nome) { return pronto({ caminho: `jogos/caramel/gravacoes/${nome}.json`, bak: `jogos/caramel/gravacoes/${nome}.bak.json` }); },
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
    // No navegador (sem o app) a captura espera uma tecla do próprio teclado.
    atalhoCapturar() {
      const mods = (e) => [e.ctrlKey && "Ctrl", e.altKey && "Alt", e.shiftKey && "Shift"].filter(Boolean);
      return new Promise((res) => {
        const solta = (fn) => { removeEventListener("keydown", fn); };
        const f = (e) => {
          e.preventDefault();
          if (e.key === "Escape") { solta(f); return res(null); }
          if (["Control", "Alt", "Shift"].includes(e.key)) { ouvintes.forEach((cb) => cb({ tipo: "atalho", texto: mods(e).join("+") })); return; }
          solta(f);
          const n = e.key === " " ? "Espaço" : e.key.length === 1 ? e.key.toUpperCase() : e.key;
          res([...mods(e), n].join("+"));
        };
        addEventListener("keydown", f);
      });
    },
    historico() {
      const d = (n, h, m) => { const t = new Date(Date.now() - n * 86400000); t.setHours(h, m, 0, 0); return t.toISOString().slice(0, 19); };
      const S = [[0, 1, 42, "rotina", 252, 95, "concluído"], [1, 22, 10, "reproduzir", 3900, 430, "parado"], [1, 19, 3, "reproduzir", 760, 180, "concluído"],
        [2, 21, 20, "gravar", 38, 47, "parado"], [2, 15, 44, "rotina", 7800, 260, "erro: janela não encontrada"]];
      const sessoes = S.map(([n, h, m, modo, seg, acoes, motivo]) => ({ fim: d(n, h, m), modo, duracao_seg: seg, total_acoes: acoes, partidas: 0, falhas: {}, motivo }));
      const por = {}; for (const s of sessoes) { const k = s.fim.slice(5, 10).replace("-", "/"); por[k] = (por[k] ?? 0) + s.total_acoes; }
      const dias = Array.from({ length: 7 }, (_, i) => { const t = new Date(Date.now() - (6 - i) * 86400000); const k = t.toISOString().slice(5, 10).replace("-", "/"); return [k, por[k] ?? 0]; });
      return pronto({ totais: { sessoes: sessoes.length, acoes: sessoes.reduce((a, s) => a + s.total_acoes, 0), partidas: 0, falhas: 1, segundos: sessoes.reduce((a, s) => a + s.duracao_seg, 0) }, por_dia: dias, sessoes });
    },
    historicoExportar() { return pronto("C:\\historico.csv"); },
    historicoLimpar() { return pronto(null); },
    selecao() { return pronto(null); },
    atualizacaoInfo() { return pronto({ versao: "0.25.1", servidor: true, chave: true, reverter: true, oferta: null }); },
    atualizacaoVerificar() {
      return new Promise((ok) => setTimeout(() => ok({ nova: true, obrigatoria: false, versao: "0.25.1", versao_atual: "0.22.0", canal: "estavel", notas: "- Página Ajuda\n- Ícone na bandeja", tamanho: 4800000, mensagem: "" }), 600));
    },
    atualizacaoInstalar() {
      return new Promise((ok) => { let f = 0; const t = setInterval(() => { f += 480000; emitir({ tipo: "atualizacao", feito: f, total: 4800000 }); if (f >= 4800000) { clearInterval(t); ok(null); } }, 120); });
    },
    atualizacaoReverter() { return pronto(null); },
    atualizacaoDiagnostico() { return pronto("Autoclick 0.25.1\nWindows: (exemplo)\nRegistro da rede: (exemplo)"); },
    pronto() { return pronto(null); },
    novidades() { return pronto(location.search.includes("novidades") ? { versao: "0.25.1", notas: "- Atualização do programa dentro dele\n- Botão Voltar à versão anterior" } : null); },
    ...botoesMock(),
    autoIniciar() {
      estado("reproduzindo"); log("▶ Automático (imagem) ligado.");
      let seg = 0, acoes = 0;
      clearInterval(timer);
      timer = setInterval(() => {
        seg++; if (seg % 3 === 0) acoes++;
        emitir({ tipo: "auto_status", segundos: seg, partida: 1 + Math.floor(seg / 20), acoes, ultimo: acoes ? "clique em maximo" : "-", etapa: "fase1", escala: 0.85, avisos: 0 });
        emitir({ tipo: "auto_previa", imagem: pngMock("#2b3a55"), largura: 1280, altura: 720, achados: ["maximo", "proxima"] });
      }, 1000);
      return pronto();
    },
    autoTestarAviso() {
      const webhook = (cfg.webhook ?? "").trim(), win = cfg.notificar_windows ?? true;
      if (!win && !webhook) return Promise.reject(new Error("Ligue o aviso do Windows ou informe um webhook para testar."));
      const ok = { usado: true, ok: true, mensagem: "enviado" };
      return new Promise((r) => setTimeout(() => r({ windows: win ? ok : { usado: false }, webhook: webhook ? { usado: true, ok: false, mensagem: "HTTP 404" } : { usado: false } }), 500));
    },
    autoPrevisualizar() {
      return new Promise((ok) => setTimeout(() => ok({ origem: "janela do jogo", modo: "imagem", largura: 1280, altura: 720, ms: 140, escala: 0.85, imagem: pngMock("#2b3a55", 900, 506),
        achados: [{ nome: "maximo", confianca: 0.93, x: 640, y: 400, acao: "clicar", escala: 0.85 }, { nome: "proxima", confianca: 0.88, x: 900, y: 610, acao: "clicar", escala: 0.85 }] }), 400));
    },
    ferrInfo: () => pronto({ botoes: ["maximo", "proxima", "torre", "logo_caramel"], pngs: ["maximo", "proxima", "logo_caramel"], arrastam: ["torre"], ancoras: ["logo_caramel"], janela: "Roblox", confianca: 0.8, atraso: 1, jogo: "caramel" }),
    ferrCapturar: () => new Promise((ok) => setTimeout(() => ok({ largura: 1280, altura: 720, origem: "janela “Roblox”", vista_largura: 1280, vista_altura: 720, imagem: pngMock("#243b6b", 1280, 720) }), 600)),
    ferrRecortar: (nome, x, y, w, h, substituir) => nome === "maximo" && !substituir ? pronto({ existe: true })
      : pronto({ salvo: true, arquivo: `C:\\Autoclick\\${nome}.png`, largura: w, altura: h, ocorrencias: w < 40 ? 2 : 1, certeza: 1, avisos: w < 40 ? [`o recorte aparece 2x na tela: é ambíguo. Se forem cartas/botões parecidos, use "escolha" no json; senão recorte de novo incluindo algo único.`] : [] }),
    ferrDestino: (nome, x, y, ancora) => pronto({ destino: ancora ? { ancora, offset: [x - 100, y - 50] } : { janela: [Math.round(x / 12.8) / 100, Math.round(y / 7.2) / 100] }, como: ancora ? "em relação à âncora" : "como fração da janela do jogo" }),
    ferrMedir: (nome, passo) => new Promise((ok) => setTimeout(() => ok({ passo, saturacao: { normal: 142.3, cinza: 21.8, hover: 90.5 }[passo] }), 400)),
    ferrQueda: (nome, normal, cinza, hover, gravar) => pronto({ valor: hover == null ? 0.58 : 0.42, avisos: [], gravado: !!gravar }),
    ferrMapa: () => new Promise((ok) => setTimeout(() => ok({ largura: 1280, altura: 720, origem: "janela “Roblox”", vista_largura: 1280, vista_altura: 720, imagem: pngMock("#243b6b", 1280, 720),
      achados: [{ nome: "maximo", x: 576, y: 360, w: 128, h: 50, certeza: 0.97, acao: "clicar", auto: false }, { nome: "torre", x: 200, y: 500, w: 90, h: 90, certeza: 0.91, acao: "arrastar", auto: false }, { nome: "logo_caramel", x: 40, y: 30, w: 120, h: 40, certeza: 0.99, acao: "ancora", auto: false }],
      destinos: [{ nome: "torre", visivel: true, de: [245, 545], x: 640, y: 300 }, { nome: "outra", visivel: false, de: null, motivo: "a âncora 'x' não está visível" }] }), 600)),
    ferrDiagnostico: () => new Promise((ok) => setTimeout(() => ok({ arquivo: "C:\\Autoclick\\diagnostico.txt", linhas: [
      { nivel: "ok", texto: "Autoclick 0.32.0 no Windows, jogo “caramel”" }, { nivel: "ok", texto: "SendInput: pediu (101,201), o cursor foi para (101,201)" },
      { nivel: "aviso", texto: "OCR do Windows indisponível (idioma não instalado); só é preciso nos modos texto e automático" },
      { nivel: "ok", texto: "janela “Roblox”: 1280x720 em (100,50)" }, { nivel: "ok", texto: "captura (janela “Roblox”): 1280x720 px em 38 ms" },
      { nivel: "ok", texto: "3 imagem(ns) de botão; 2 reconhecida(s) agora (120 ms)" }, { nivel: "erro", texto: "'torre': a âncora do destino 'xyz' não existe." },
      { nivel: "erro", texto: "Resultado: há problemas (✖) acima; corrija antes de usar." }] }), 700)),
    jogosListar: () => pronto(listaJogos()),
    jogosUsar: (slug) => trocarJogo(slug),
    jogosNovo(nome, ids) {
      const slug = nome.toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-|-$/g, "") || "jogo";
      jogosMock.push({ slug, nome, ids: ids ?? [], assinatura: [], botoes: 0, geral: false, opcoes: 0 });
      return trocarJogo(slug);
    },
    jogosApagar(slug) {
      if (slug === "geral") return Promise.reject(new Error("O jogo Geral não pode ser apagado."));
      if (slug === atualMock) atualMock = "geral";
      jogosMock.splice(jogosMock.findIndex((j) => j.slug === slug), 1);
      emitir({ tipo: "jogo", nome: jogosMock.find((j) => j.slug === atualMock).nome });
      return pronto(listaJogos());
    },
    jogosOpcoesSalvar() { log("✔ Opções guardadas no jogo em uso."); return pronto(null); },
    jogosIdsSalvar(slug, ids, assinatura) {
      const j = jogosMock.find((x) => x.slug === slug);
      j.ids = ids.split(/[,;]/).map((x) => x.trim()).filter(Boolean); j.assinatura = assinatura.split(/[,;]/).map((x) => x.trim()).filter(Boolean);
      return pronto(listaJogos());
    },
    jogosDetectarLogs: () => pronto({ mensagem: "Os logs mostram o id 555555, que nenhum jogo cadastrado tem. Use “Cadastrar o jogo detectado”.", lista: listaJogos() }),
    jogosDetectarTela: () => pronto({ mensagem: "Nenhum jogo cadastrado foi reconhecido pela tela (ponha PNGs da pasta do jogo na “assinatura”).", lista: listaJogos() }),
    jogosNomeSugerido: () => new Promise((ok) => setTimeout(() => ok({ ids: ["555555", "999000"], nome: "Meu jogo novo" }), 500)),
    jogosPistas: () => pronto({ arquivo: "C:\\Autoclick\\pistas_roblox.txt", resumo: "Ids encontrados: 555555" }),
    jogosEstatisticas: () => pronto({ linhas: [
      { jogo: "caramel", nome: "Caramel", sessoes: 14, segundos: 18240, voltas: 96, acoes: 410, voltas_hora: 18.9, seg_por_volta: 190 },
      { jogo: "geral", nome: "Geral", sessoes: 3, segundos: 900, voltas: 0, acoes: 22, voltas_hora: 0, seg_por_volta: 0 }], top: [["maximo", 210], ["proxima", 120]] }),
    jogosExportar: () => pronto("C:\\estatisticas.csv"),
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

// Botões (prévia no navegador): alguns botões na memória, com os mesmos campos de texto que o programa usa.
function botoesMock() {
  const pronto = (v) => Promise.resolve(v);
  const base = { acao: "clicar", auto_detect: "padrão", vezes: "0", intervalo: "", off_x: "0", off_y: "0", reiniciar_loop: "0", escolha: "", grupo: "", requer: "", ignorar_se: "", etapa: "",
    confirmar_cinza: "0", queda: "0.5", tentativas: "3", espera_conf: "0.7", ao_ver: "avisar", reconectar_com: "", dest_tipo: "nenhum", dest_x: "", dest_y: "", dest_fx: "", dest_fy: "", dest_ancora: "", dest_dx: "0", dest_dy: "0" };
  const B = {
    jogar_novamente: { ...base, auto_detect: "sim", intervalo: "2", reiniciar_loop: "1" },
    maximo: { ...base, auto_detect: "sim" },
    proxima: { ...base, intervalo: "2" },
    torre: { ...base, acao: "arrastar", vezes: "1", confirmar_cinza: "1", dest_tipo: "ancora", dest_ancora: "mapa_ref", dest_dx: "320", dest_dy: "-140" },
    mapa_ref: { ...base, acao: "ancora" },
    desconectado: { ...base, acao: "erro", ao_ver: "reconectar", reconectar_com: "ok" },
  };
  const ext = ["menu_novo"]; // imagem sem regra
  let etapas = [{ etapa: "fase1", quando: "maximo", timeout: "30", ao_estourar: "parar" }];
  const resumo = (c) => [{ clicar: "clica", arrastar: "arrasta e solta", inicio: "marca o início da partida", ancora: "âncora do mapa", marcador: "só marcador", erro: "tela de erro" }[c.acao],
    c.auto_detect === "sim" && "sozinho", c.intervalo && `a cada ${c.intervalo} s`, c.reiniciar_loop === "1" && "reinicia o ciclo"].filter(Boolean).join(" · ");
  const png = (cor) => { const c = document.createElement("canvas"); c.width = 106; c.height = 36; const x = c.getContext("2d"); x.fillStyle = cor; x.fillRect(0, 0, 106, 36); x.fillStyle = "#fff8"; x.fillRect(8, 12, 90, 12); return c.toDataURL(); };
  const cores = ["#3a5bd0", "#2c8c6a", "#b8742a", "#8a3fb0", "#566", "#a33", "#445"];
  const visao = () => ({ jogo: "Caramel", pasta: "jogos/caramel/botoes", arquivo: "jogos/caramel/botoes.json", janela: "Roblox", desfazer: false, refazer: false, etapas: structuredClone(etapas),
    itens: [...Object.entries(B).map(([nome, c]) => ({ nome, regra: true, acao: c.acao, resumo: resumo(c), imagem: true })), ...ext.map((nome) => ({ nome, regra: false, acao: "", resumo: "sem regra: é clicado sempre que aparece", imagem: true }))] });
  return {
    botoesListar: () => pronto(visao()),
    botoesObter(nome) {
      const nomes = [...Object.keys(B), ...ext];
      return pronto({ nome, campos: { ...(B[nome] ?? base) }, tem_regra: !!B[nome], outros: nomes.filter((n) => n !== nome), etapas: etapas.map((e) => e.etapa),
        imagem: { arquivo: `${nome}.png`, largura: 212, altura: 58, miniatura: png(cores[nomes.indexOf(nome) % cores.length]) } });
    },
    botoesSalvar(nome, campos) {
      const erros = [];
      if (campos.acao === "arrastar" && campos.dest_tipo === "nenhum") erros.push("• “arrastar” precisa de um destino (fixo, fração da janela ou âncora).");
      if (!/^-?\d+$/.test(String(campos.vezes).trim() || "0")) erros.push("• “vezes” deve ser um número inteiro.");
      if (erros.length) return Promise.reject(new Error(erros.join("\n")));
      B[nome] = { ...campos }; const i = ext.indexOf(nome); if (i >= 0) ext.splice(i, 1);
      return pronto(visao());
    },
    botoesRemover(nome) { delete B[nome]; ext.push(nome); return pronto(visao()); },
    botoesDesfazer: () => pronto(visao()),
    botoesValidar: () => pronto([{ nivel: "aviso", msg: "a imagem 'menu_novo' não tem regra (será clicada sempre que aparecer)." }]),
    botoesFluxoSalvar(lista) { etapas = lista.map((e) => ({ ...e })); return pronto(visao()); },
    botoesAbrirPasta: () => pronto(null),
    visaoTexto: (textos) => pronto({ origem: "janela “Jogo”", largura: 1280, altura: 720, ms: 420,
      achados: [{ nome: textos.split(",")[0].trim(), x: 640, y: 500 }], nao_achados: [], lidas: ["jogar", "novo", "sair", "menu"],
      imagem: "data:image/svg+xml;utf8," + encodeURIComponent("<svg xmlns='http://www.w3.org/2000/svg' width='900' height='506'><rect width='900' height='506' fill='#223'/><rect x='410' y='330' width='90' height='34' fill='none' stroke='#0d0' stroke-width='3'/></svg>") }),
    visaoTestar: () => pronto({ origem: "janela “Jogo”", largura: 1280, altura: 720, ms: 180, escala: 0.72, confianca: 0.8,
      achados: [{ nome: "jogar", confianca: 0.97, x: 640, y: 500, escala: 0.72 }], nao_achados: ["menu_novo"], ignorados: [],
      imagem: "data:image/svg+xml;utf8," + encodeURIComponent("<svg xmlns='http://www.w3.org/2000/svg' width='900' height='506'><rect width='900' height='506' fill='#223'/><rect x='410' y='330' width='90' height='34' fill='none' stroke='#0d0' stroke-width='3'/></svg>") }),
  };
}
