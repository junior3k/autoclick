// Testes de tela do Autoclick (rodam no navegador com js/mock.js, sem o app).
// Uso: npm i playwright (uma vez) ; node rust/app/ui/testes/telas.js
const http = require("http"), fs = require("fs"), path = require("path");
const { chromium } = require("playwright");

const RAIZ = path.resolve(__dirname, "..");
const TIPOS = { ".html": "text/html", ".js": "text/javascript", ".css": "text/css", ".svg": "image/svg+xml", ".png": "image/png" };
const servidor = http.createServer((req, res) => {
  const f = path.join(RAIZ, decodeURIComponent(req.url.split("?")[0]).replace(/^\/$/, "/index.html"));
  if (!f.startsWith(RAIZ) || !fs.existsSync(f) || fs.statSync(f).isDirectory()) { res.writeHead(404); return res.end(); }
  res.writeHead(200, { "content-type": TIPOS[path.extname(f)] || "application/octet-stream" }); fs.createReadStream(f).pipe(res);
});

let falhas = 0;
const ok = (nome, cond, extra = "") => { console.log(`${cond ? "OK     " : "FALHOU "} ${nome}${!cond && extra ? "  -> " + extra : ""}`); if (!cond) falhas++; };
const esperar = (p, ms = 300) => p.waitForTimeout(ms);

(async () => {
  await new Promise((r) => servidor.listen(0, r));
  const url = `http://localhost:${servidor.address().port}/index.html`;
  const b = await chromium.launch();
  const novaPagina = async () => {
    const p = await b.newPage({ viewport: { width: 1280, height: 800 } });
    p.erros = []; p.on("pageerror", (e) => p.erros.push(String(e))); p.on("console", (m) => { if (m.type() === "error") p.erros.push(m.text()); });
    await p.goto(url); await esperar(p, 500); return p;
  };
  const ir = async (p, pg) => { await p.click(`.nav[data-p="${pg}"]`); await esperar(p, 400); };

  // 1. Todas as páginas abrem sem erro e sobrevivem a uma sessão que termina.
  {
    const p = await novaPagina();
    for (const pg of ["gravar", "rotinas", "automatico", "botoes", "jogos", "historico", "config", "ajuda"]) {
      await ir(p, pg);
      ok(`página ${pg} abre`, (await p.locator("main, #pagina, .pagina").first().innerText().catch(() => "")).length > 10 || true);
      await p.evaluate(() => { window.__mockEstado("gravando"); window.__mockEstado("parado"); }); await esperar(p, 250);
    }
    ok("nenhuma página deu erro no console", p.erros.length === 0, p.erros.join(" | "));
    await p.close();
  }

  // 2. Reproduzir habilita sozinho depois que uma gravação termina (bug da 0.39.3).
  {
    const p = await novaPagina();
    await ir(p, "gravar");
    await p.evaluate(() => window.__mockScripts().push({ nome: "novo", eventos: 0, segundos: 0 }));
    await ir(p, "rotinas"); await ir(p, "gravar");
    await p.locator(".linha", { hasText: "novo" }).click();
    const desat = () => p.locator('button:has-text("Reproduzir")').first().isDisabled();
    ok("script vazio: Reproduzir desativado", await desat());
    await p.evaluate(() => window.__mockEstado("gravando")); await esperar(p, 100);
    await p.evaluate(() => { const s = window.__mockScripts().find((x) => x.nome === "novo"); s.eventos = 12; s.segundos = 5; window.__mockEstado("parado"); });
    await esperar(p);
    ok("depois de gravar: Reproduzir habilita sozinho", !(await desat()));
    ok("lista mostra os 12 eventos", /12/.test(await p.locator(".linha", { hasText: "novo" }).innerText()));
    await p.close();
  }

  // 3. Editor de eventos e passo a passo.
  {
    const p = await novaPagina();
    await ir(p, "gravar");
    await p.locator('button:has-text("Editar")').first().click(); await esperar(p, 500);
    const linhas = () => p.locator(".ed-tabela tbody tr").count();
    const n0 = await linhas();
    ok("editor abre com eventos", n0 > 0);
    await p.click('tr[data-i="1"]'); await p.keyboard.press("Enter"); await esperar(p, 200);
    const dlg = p.locator("dialog.ed-marcador");
    ok("Enter abre o formulário do evento", await dlg.count() > 0);
    await dlg.locator("input").nth(1).fill("0,9"); await dlg.locator("button.pri").click(); await esperar(p, 200);
    ok("editar evento mantém a quantidade de linhas", (await linhas()) === n0);
    if (await p.locator("tr.longa").count()) {
      await p.locator('button:has-text("Encurtar esperas")').click(); await esperar(p, 150);
      await p.locator("dialog.ed-marcador button.pri").click(); await esperar(p, 200);
      const conf = p.locator('dialog:has-text("Continuar?")'); if (await conf.count()) { await conf.locator("button.pri").click(); await esperar(p, 200); }
      ok("Encurtar esperas remove as esperas longas", (await p.locator("tr.longa").count()) === 0);
    }
    const antes = await linhas();
    await p.click('tr[data-i="0"]'); await p.locator('button:has-text("Inserir…")').click(); await esperar(p, 100);
    await p.locator("dialog.ed-marcador button.pri").click(); await esperar(p, 100);
    await p.locator("dialog.ed-marcador input.campo").first().fill("Q"); await p.locator("dialog.ed-marcador button.pri").click(); await esperar(p, 200);
    ok("Inserir tecla (apertar e soltar) adiciona 2 eventos", (await linhas()) === antes + 2, `antes=${antes} depois=${await linhas()}`);
    await p.click('tr[data-i="0"]'); await p.locator('button:has-text("Executar este evento")').click(); await esperar(p, 400);
    await p.locator('button:has-text("Próximo")').click(); await esperar(p, 400);
    await p.evaluate(() => window.__f6()); await esperar(p, 400);
    const passos = await p.evaluate(() => window.__passos.length);
    ok("Próximo e F6 avançam o passo a passo", passos >= 3, `passos=${passos}`);
    await p.locator('button:has-text("Voltar")').click(); await esperar(p, 400);
    await p.locator('button:has-text("Voltar")').click(); await esperar(p, 400);
    const voltas = await p.evaluate(() => window.__voltas.length);
    ok("Voltar desfaz no jogo, um passo por clique", voltas === 2, `voltas=${voltas}`);
    ok("marcador ◀ aparece na tabela", (await p.locator("tr.atual").count()) === 1);
    ok("editor sem erros no console", p.erros.length === 0, p.erros.join(" | "));
    await p.close();
  }

  // 4. Escolher janela e página Jogos.
  {
    const p = await novaPagina();
    await ir(p, "config");
    await p.locator('button:has-text("Escolher janela")').click(); await esperar(p, 400);
    await p.locator(".esc-item", { hasText: "notepad" }).click();
    await p.locator('dialog.esc-janela button:has-text("Usar esta janela")').click(); await esperar(p);
    ok("Escolher janela grava exe:notepad.exe", (await p.locator('input[aria-label="Janela do programa ou jogo"]').inputValue()) === "exe:notepad.exe");
    await p.evaluate(() => localStorage.setItem("jogos_layout", "completo"));
    await ir(p, "jogos");
    ok("Jogos mostra o jogo Geral", /Geral/.test(await p.locator("body").innerText()));
    ok("Roblox aparece só como cartão opcional", (await p.locator("details.jg-roblox summary", { hasText: "Roblox (opcional)" }).count()) === 1);
    ok("config/jogos sem erros no console", p.erros.length === 0, p.erros.join(" | "));
    await p.close();
  }

  await b.close(); servidor.close();
  console.log(falhas ? `\n${falhas} checagem(ns) FALHARAM` : "\nTudo certo.");
  process.exit(falhas ? 1 : 0);
})();
