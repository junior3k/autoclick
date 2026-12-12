<script lang="ts">
  import { onMount } from 'svelte';
  import { api, isTauri } from '../api';
  import type { GameProfile } from '../bindings';
  import { appStore } from '../stores/app.svelte';

  interface GameStatRow {
    jogo: string;
    nome?: string;
    sessoes?: number;
    segundos?: number;
    voltas?: number;
    voltas_hora?: number;
    seg_por_volta?: number;
    acoes?: number;
    botoes?: Record<string, number>;
  }

  let layout = $state<'simples' | 'completo'>(
    (() => {
      try {
        return localStorage.getItem('jogos_layout') === 'completo' ? 'completo' : 'simples';
      } catch {
        return 'simples';
      }
    })(),
  );
  let selectedSlug = $state<string>('geral');
  let editNome = $state('');
  let editIds = $state('');
  let editAssinatura = $state('');
  let cluesText = $state('');
  let stats = $state<GameStatRow[]>([]);
  let msg = $state('');
  let msgErro = $state(false);
  let infoStatus = $state('');

  const selectedGame = $derived(
    appStore.games.find((g) => g.slug === selectedSlug) ?? appStore.games[0] ?? null,
  );
  const parado = $derived(!appStore.runStatus.running);
  const comIds = $derived(appStore.games.some((x) => x.ids.length > 0));
  const isGeral = $derived(!selectedGame || selectedGame.slug === 'geral');

  const topClicks = $derived.by(() => {
    const row = stats.find((r) => r.jogo === appStore.activeGameSlug);
    if (!row?.botoes) return [] as [string, number][];
    return Object.entries(row.botoes)
      .sort((a, b) => b[1] - a[1])
      .slice(0, 6);
  });

  function gameDisplayName(slug: string): string {
    return appStore.games.find((g) => g.slug === slug)?.nome ?? slug;
  }

  function fmtDur(seg: number | undefined): string {
    const s = Math.max(0, Math.round(Number(seg ?? 0)));
    const h = Math.floor(s / 3600);
    const m = Math.floor((s % 3600) / 60);
    const r = s % 60;
    if (h) return `${h} h ${String(m).padStart(2, '0')} min`;
    return m ? `${m} min` : `${r} s`;
  }

  function dizer(texto: string, erro = false) {
    msg = texto;
    msgErro = erro;
  }

  function toggleLayout() {
    layout = layout === 'simples' ? 'completo' : 'simples';
    try {
      localStorage.setItem('jogos_layout', layout);
    } catch {
      // ignore
    }
  }

  function syncForm(g: GameProfile | null) {
    if (!g) return;
    editNome = g.nome;
    editIds = g.ids.join(', ');
    editAssinatura = g.assinatura.join(', ');
  }

  async function refreshGamesAndStats() {
    try {
      const [list, statsRaw] = await Promise.all([
        api.cmdListGames(),
        api.cmdGetGameStatisticsJson(),
      ]);
      appStore.games = list;
      stats = JSON.parse(statsRaw) as GameStatRow[];
      if (!list.some((g) => g.slug === selectedSlug)) {
        selectedSlug = appStore.activeGameSlug;
      }
      syncForm(list.find((g) => g.slug === selectedSlug) ?? list[0] ?? null);
    } catch (e) {
      dizer(String(e), true);
    }
  }

  onMount(() => {
    selectedSlug = appStore.activeGameSlug;
    void refreshGamesAndStats();
  });

  $effect(() => {
    const seq = appStore.lastFinishedSeq;
    if (seq > 0) {
      void refreshGamesAndStats();
    }
  });

  async function useSelectedGame() {
    if (!selectedSlug) return;
    try {
      await appStore.switchGame(selectedSlug);
      dizer(`Jogo em uso: ${selectedGame?.nome ?? selectedSlug}.`);
    } catch (e) {
      dizer(String(e), true);
    }
  }

  async function newGame() {
    const nome = await appStore.askPrompt(
      'Novo jogo',
      'Nome do programa ou jogo (ex.: Planilha, Blox Fruits):',
      { placeholder: 'ex.: Anime Vanguards', okLabel: 'Criar' },
    );
    if (!nome) return;
    try {
      const created = await api.cmdCreateGame(nome, '');
      selectedSlug = created.slug;
      await refreshGamesAndStats();
      await appStore.switchGame(created.slug);
      dizer(`Jogo criado e em uso: ${created.nome}.`);
    } catch (e) {
      dizer(String(e), true);
    }
  }

  async function deleteSelectedGame() {
    if (!selectedGame || selectedGame.slug === 'geral') return;
    const ok = await appStore.askConfirm(
      `Apagar “${selectedGame.nome}”?`,
      'Os botões, regras e gravações dele vão para a pasta jogos/_apagados; dá para recuperar à mão.',
      { confirmLabel: 'Apagar', danger: true },
    );
    if (!ok) return;
    try {
      await api.cmdDeleteGame(selectedGame.slug);
      selectedSlug = 'geral';
      await refreshGamesAndStats();
      await appStore.switchGame('geral');
      dizer(`“${selectedGame.nome}” apagado.`);
    } catch (e) {
      dizer(String(e), true);
    }
  }

  async function saveGameDetails() {
    if (!selectedGame || isGeral) return;
    try {
      await api.cmdUpdateGame(
        selectedGame.slug,
        editNome,
        editIds,
        editAssinatura,
        null,
      );
      await refreshGamesAndStats();
      infoStatus = 'Salvo.';
    } catch (e) {
      infoStatus = String(e);
    }
  }

  async function detectRoblox() {
    try {
      const res = await api.cmdDetectRobloxGame();
      infoStatus = res.message;
      if (res.slug) {
        selectedSlug = res.slug;
        await refreshGamesAndStats();
      }
    } catch (e) {
      infoStatus = String(e);
    }
  }

  async function loadClues() {
    try {
      cluesText = await api.cmdRobloxClues();
    } catch (e) {
      infoStatus = String(e);
    }
  }

  async function exportStatsCsv() {
    try {
      if (isTauri) {
        const dest = await api.cmdExportGameStatisticsCsvDialog();
        if (dest) dizer(`Estatísticas salvas em ${dest}`);
      } else {
        const dest = await appStore.askPrompt(
          'Exportar estatísticas CSV',
          'Caminho de destino para o arquivo CSV:',
          { initialValue: 'estatisticas_jogos.csv', okLabel: 'Exportar' },
        );
        if (!dest) return;
        await api.cmdExportGameStatisticsCsv(dest);
        dizer(`Estatísticas salvas em ${dest}`);
      }
    } catch (e) {
      dizer(String(e), true);
    }
  }
</script>

<div class="pg jogos">
  <div class="auto-topo">
    <h1>Jogos</h1>
    <button class="btn leve" type="button" onclick={toggleLayout}>
      {layout === 'simples' ? 'Layout completo' : 'Layout simples'}
    </button>
  </div>

  <div class="jg-col">
    <section class="cx">
      <h3>Seus jogos</h3>
      <p class="mudo">
        Em uso: {gameDisplayName(appStore.activeGameSlug)}. “Geral” vale para qualquer programa ou
        jogo; crie um jogo só quando quiser botões e scripts separados.
      </p>

      <div class="jg-tabela">
        <table class="sessoes">
          <thead>
            <tr>
              <th>Jogo</th>
              {#if comIds}
                <th>Ids (Roblox)</th>
              {/if}
              <th class="n">Pasta</th>
            </tr>
          </thead>
          <tbody>
            {#each appStore.games as g (g.slug)}
              <tr
                class:on={selectedSlug === g.slug}
                tabindex="0"
                aria-selected={selectedSlug === g.slug}
                onclick={() => {
                  selectedSlug = g.slug;
                  syncForm(g);
                }}
                onkeydown={(e) => {
                  if (e.key === 'Enter' || e.key === ' ') {
                    e.preventDefault();
                    selectedSlug = g.slug;
                    syncForm(g);
                  }
                }}
              >
                <td>{appStore.activeGameSlug === g.slug ? '▶ ' : ''}{g.nome}</td>
                {#if comIds}
                  <td class="mudo">{g.ids.length ? g.ids.join(', ') : '—'}</td>
                {/if}
                <td class="n mudo">{g.slug}</td>
              </tr>
            {/each}
          </tbody>
        </table>
      </div>

      <div class="rod">
        <button
          class="btn pri"
          type="button"
          disabled={!parado || !selectedSlug || selectedSlug === appStore.activeGameSlug}
          onclick={() => void useSelectedGame()}
        >
          Usar este jogo
        </button>
        <button class="btn leve" type="button" disabled={!parado} onclick={() => void newGame()}>
          Novo jogo…
        </button>
        <span class="grow"></span>
        <button
          class="btn perigo"
          type="button"
          disabled={!parado || isGeral}
          onclick={() => void deleteSelectedGame()}
        >
          Apagar…
        </button>
      </div>
    </section>

    {#if layout === 'completo'}
      <section class="cx">
        <h3>Reconhecer o jogo</h3>
        <p class="mudo">
          {isGeral
            ? 'O jogo Geral não tem assinatura. Escolha ou crie um jogo para cadastrar.'
            : 'Assinatura: nomes de PNGs (pasta de botões do jogo) que só existem nesse jogo.'}
        </p>

        <div class="cp">
          <label for="jogo-assinatura">Assinatura visual (nomes de PNG)</label>
          <div class="cp-ctl">
            <input
              id="jogo-assinatura"
              class="campo largo"
              type="text"
              disabled={isGeral}
              bind:value={editAssinatura}
              placeholder="logo_do_jogo, menu_inicial"
            />
          </div>
        </div>

        <div class="rod">
          <button
            class="btn leve"
            type="button"
            disabled={isGeral}
            onclick={() => void saveGameDetails()}
          >
            Salvar assinatura
          </button>
        </div>
        {#if infoStatus}
          <div class="mudo" role="status">{infoStatus}</div>
        {/if}
      </section>

      <details
        class="cx jg-roblox"
        open={Boolean(appStore.config.detectar_jogo) || (!isGeral && (selectedGame?.ids.length ?? 0) > 0)}
      >
        <summary><b>Roblox (opcional)</b></summary>
        <p class="mudo">
          Só para quem joga Roblox. Ids: o número que aparece no link do jogo
          (roblox.com/games/NÚMERO/nome).
        </p>

        <label class="jg-liga">
          <input
            type="checkbox"
            checked={Boolean(appStore.config.detectar_jogo ?? true)}
            onchange={(e) => void appStore.saveConfig({ detectar_jogo: e.currentTarget.checked })}
          />
          <span>Trocar de jogo sozinho pelos logs do Roblox (experimental)</span>
        </label>

        <div class="cp">
          <label for="jogo-ids">Ids (separados por vírgula)</label>
          <div class="cp-ctl">
            <input
              id="jogo-ids"
              class="campo largo"
              type="text"
              disabled={isGeral}
              bind:value={editIds}
              placeholder="123456, 789012"
            />
          </div>
        </div>

        <div class="rod">
          <button
            class="btn leve"
            type="button"
            disabled={isGeral}
            onclick={() => void saveGameDetails()}
          >
            Salvar ids
          </button>
          <button class="btn leve" type="button" onclick={() => void detectRoblox()}>
            Detectar pelos logs
          </button>
          <button class="btn leve" type="button" onclick={() => void loadClues()}>
            Coletar pistas dos logs
          </button>
        </div>

        {#if cluesText}
          <pre class="console-log" style="margin-top:10px;height:auto">{cluesText}</pre>
        {/if}
      </details>
    {/if}

    <section class="cx">
      <h3>Estatísticas por jogo</h3>
      <p class="sub">Calculadas do Histórico (voltas por hora, tempo médio de volta).</p>
      {#if stats.length === 0}
        <p class="mudo">Ainda não há sessões no Histórico.</p>
      {:else}
        <div class="jg-tabela">
          <table class="sessoes">
            <thead>
              <tr>
                <th>Jogo</th>
                <th class="n">Sessões</th>
                <th class="n">Tempo ativo</th>
                <th class="n">Voltas</th>
                <th class="n">Voltas/h</th>
                <th class="n">s por volta</th>
              </tr>
            </thead>
            <tbody>
              {#each stats as row (row.jogo)}
                <tr>
                  <td>{row.nome ?? gameDisplayName(row.jogo)}</td>
                  <td class="n">{row.sessoes ?? 0}</td>
                  <td class="n">{fmtDur(row.segundos)}</td>
                  <td class="n">{row.voltas ?? 0}</td>
                  <td class="n">{row.voltas_hora ? row.voltas_hora.toFixed(1) : '—'}</td>
                  <td class="n">{row.seg_por_volta ? row.seg_por_volta.toFixed(1) : '—'}</td>
                </tr>
              {/each}
            </tbody>
          </table>
        </div>
      {/if}

      <div class="rod">
        <button class="btn leve" type="button" onclick={() => void refreshGamesAndStats()}>
          Atualizar
        </button>
        <button class="btn leve" type="button" onclick={() => void exportStatsCsv()}>
          Exportar CSV…
        </button>
      </div>

      {#if topClicks.length > 0}
        <p class="mudo">
          Cliques por botão (jogo em uso): {topClicks.map(([k, v]) => `${k} ${v}`).join(', ')}
        </p>
      {/if}
    </section>

    {#if msg}
      <div class="jg-msg" class:erro={msgErro} role="status">{msg}</div>
    {/if}
  </div>
</div>
