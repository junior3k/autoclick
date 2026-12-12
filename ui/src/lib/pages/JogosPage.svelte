<script lang="ts">
  import { onMount } from 'svelte';
  import { api } from '../api';
  import type { GameProfile } from '../bindings';
  import { appStore } from '../stores/app.svelte';

  interface GameStatRow {
    jogo: string;
    nome?: string;
    sessoes?: number;
    segundos?: number;
    voltas?: number;
    voltas_h?: number;
    seg_volta?: number;
  }

  let layout = $state<'simples' | 'completo'>('simples');
  let selectedSlug = $state<string>('geral');
  let editNome = $state('');
  let editIds = $state('');
  let editAssinatura = $state('');
  let cluesText = $state('');
  let stats = $state<GameStatRow[]>([]);
  let msg = $state('');
  let msgErro = $state(false);

  const selectedGame = $derived(
    appStore.games.find((g) => g.slug === selectedSlug) ?? appStore.games[0] ?? null,
  );
  const parado = $derived(!appStore.runStatus.running);
  const comIds = $derived(appStore.games.some((x) => x.ids.length > 0));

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
    if (!selectedGame) return;
    try {
      await api.cmdUpdateGame(
        selectedGame.slug,
        editNome,
        editIds,
        editAssinatura,
        null,
      );
      await refreshGamesAndStats();
      dizer(`Jogo "${editNome}" atualizado.`);
    } catch (e) {
      dizer(String(e), true);
    }
  }

  async function detectRoblox() {
    try {
      const res = await api.cmdDetectRobloxGame();
      dizer(res.message);
      if (res.slug) {
        selectedSlug = res.slug;
        await refreshGamesAndStats();
      }
    } catch (e) {
      dizer(String(e), true);
    }
  }

  async function loadClues() {
    try {
      cluesText = await api.cmdRobloxClues();
    } catch (e) {
      dizer(String(e), true);
    }
  }

  async function exportStatsCsv() {
    const dest = await appStore.askPrompt(
      'Exportar estatísticas CSV',
      'Caminho de destino para o arquivo CSV:',
      { initialValue: 'estatisticas_jogos.csv', okLabel: 'Exportar' },
    );
    if (!dest) return;
    try {
      await api.cmdExportGameStatisticsCsv(dest);
      dizer(`Estatísticas exportadas para ${dest}.`);
    } catch (e) {
      dizer(String(e), true);
    }
  }
</script>

<div class="pg jogos">
  <div class="auto-topo">
    <h1>Jogos</h1>
    <div class="vis">
      <div class="seg">
        <button
          type="button"
          class:on={layout === 'simples'}
          title="Layout simples"
          aria-label="Layout simples"
          aria-pressed={layout === 'simples'}
          onclick={() => {
            layout = 'simples';
          }}
        >
          <svg viewBox="0 0 24 24" aria-hidden="true">
            <rect x="4" y="5" width="16" height="14" rx="2" />
          </svg>
        </button>
        <button
          type="button"
          class:on={layout === 'completo'}
          title="Layout completo"
          aria-label="Layout completo"
          aria-pressed={layout === 'completo'}
          onclick={() => {
            layout = 'completo';
          }}
        >
          <svg viewBox="0 0 24 24" aria-hidden="true">
            <rect x="3" y="4" width="18" height="16" rx="2" />
            <path d="M15 4v16" />
          </svg>
        </button>
      </div>
    </div>
  </div>

  <div class="jg-col">
    <section class="cx">
      <h3>Seus jogos</h3>
      <p class="mudo">
        Em uso: {appStore.activeGameSlug}. “Geral” vale para qualquer programa ou jogo; crie um jogo
        só quando quiser botões e scripts separados.
      </p>

      <div class="jg-tabela">
        <table class="sessoes">
          <thead>
            <tr>
              <th>Jogo</th>
              {#if comIds}
                <th>Ids (Roblox)</th>
              {/if}
              <th class="n">Slug</th>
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
          disabled={!parado || !selectedGame || selectedGame.slug === 'geral'}
          onclick={() => void deleteSelectedGame()}
        >
          Apagar…
        </button>
      </div>
    </section>

    {#if layout === 'completo' && selectedGame}
      <details class="cx jg-roblox" open>
        <summary><strong>Reconhecer o jogo (Roblox e assinatura visual)</strong></summary>

        <div class="cp">
          <label for="jogo-nome">Nome</label>
          <div class="cp-ctl">
            <input id="jogo-nome" class="campo largo" type="text" bind:value={editNome} />
          </div>
        </div>

        <div class="cp">
          <label for="jogo-ids">IDs do jogo</label>
          <div class="cp-ctl">
            <input
              id="jogo-ids"
              class="campo largo"
              type="text"
              bind:value={editIds}
              placeholder="ex.: 16146832113, 16277809958"
            />
          </div>
        </div>

        <div class="cp">
          <label for="jogo-assinatura">Assinatura visual</label>
          <div class="cp-ctl">
            <input
              id="jogo-assinatura"
              class="campo largo"
              type="text"
              bind:value={editAssinatura}
              placeholder="logo_do_jogo, menu_inicial"
            />
          </div>
        </div>

        <div class="rod">
          <button class="btn pri" type="button" onclick={() => void saveGameDetails()}>
            Salvar alterações
          </button>
          <button class="btn" type="button" onclick={() => void detectRoblox()}>
            Detectar pelos logs
          </button>
          <button class="btn" type="button" onclick={() => void loadClues()}>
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
      {#if stats.length === 0}
        <p class="mudo">Ainda não há sessões registradas.</p>
      {:else}
        <div class="jg-tabela">
          <table class="sessoes">
            <thead>
              <tr>
                <th>Jogo</th>
                <th class="n">Sessões</th>
                <th>Tempo ativo</th>
                <th class="n">Voltas</th>
                <th class="n">Voltas/h</th>
                <th class="n">s por volta</th>
              </tr>
            </thead>
            <tbody>
              {#each stats as row (row.jogo)}
                <tr>
                  <td>{row.nome ?? row.jogo}</td>
                  <td class="n">{row.sessoes ?? 0}</td>
                  <td>{fmtDur(row.segundos)}</td>
                  <td class="n">{row.voltas ?? 0}</td>
                  <td class="n">{Number(row.voltas_h ?? 0).toFixed(1)}</td>
                  <td class="n">{Number(row.seg_volta ?? 0).toFixed(1)}</td>
                </tr>
              {/each}
            </tbody>
          </table>
        </div>
      {/if}
      <div class="rod">
        <button class="btn" type="button" onclick={() => void refreshGamesAndStats()}>
          Atualizar
        </button>
        <button class="btn" type="button" onclick={() => void exportStatsCsv()}>
          Exportar CSV…
        </button>
      </div>
    </section>

    {#if msg}
      <div class="jg-msg" class:erro={msgErro} role="status">{msg}</div>
    {/if}
  </div>
</div>
