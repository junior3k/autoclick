<script lang="ts">
  import { api } from '../api';
  import { appStore } from '../stores/app.svelte';

  let newName = $state('');
  let newIds = $state('');
  let detectMsg = $state('');
  let stats = $state<Record<string, unknown>[]>([]);

  $effect(() => {
    void refreshStats();
  });

  async function refreshStats() {
    const raw = await api.cmdGetGameStatisticsJson();
    stats = JSON.parse(raw) as Record<string, unknown>[];
  }

  async function createGame() {
    const nome = newName.trim();
    if (!nome) return;
    try {
      const g = await api.cmdCreateGame(nome, newIds);
      newName = '';
      newIds = '';
      appStore.games = await api.cmdListGames();
      await appStore.switchGame(g.slug);
    } catch (e) {
      appStore.toast(String(e), 'err');
    }
  }

  async function deleteGame(slug: string) {
    const ok = await appStore.askConfirm(
      'Remover jogo',
      `Deseja mover o perfil "${slug}" para a lixeira?`,
      { confirmLabel: 'Remover', danger: true },
    );
    if (!ok) return;
    await api.cmdDeleteGame(slug);
    appStore.games = await api.cmdListGames();
    if (appStore.activeGameSlug === slug) {
      await appStore.switchGame('geral');
    }
  }

  async function detectRoblox() {
    const res = await api.cmdDetectRobloxGame();
    detectMsg = res.message;
    if (res.slug) {
      await appStore.switchGame(res.slug);
    }
  }
</script>

<div class="grid-2">
  <div class="card">
    <h2>Novo perfil de jogo</h2>
    <div class="field" style="margin-bottom: 10px;">
      <label for="jogo-nome">Nome do jogo</label>
      <input id="jogo-nome" type="text" bind:value={newName} placeholder="Ex: Blox Fruits" />
    </div>
    <div class="field" style="margin-bottom: 10px;">
      <label for="jogo-ids">IDs Roblox (separados por vírgula)</label>
      <input id="jogo-ids" type="text" bind:value={newIds} placeholder="2753915549" />
    </div>
    <div class="row">
      <button type="button" class="primary" onclick={createGame}>Criar e ativar</button>
      <button type="button" onclick={detectRoblox}>Detectar pelos logs do Roblox</button>
    </div>
    {#if detectMsg}
      <p class="muted" style="margin-top: 8px;">{detectMsg}</p>
    {/if}
  </div>

  <div class="card">
    <h2>Perfis cadastrados</h2>
    <table>
      <thead>
        <tr>
          <th>Jogo</th>
          <th>IDs</th>
          <th></th>
        </tr>
      </thead>
      <tbody>
        {#each appStore.games as g (g.slug)}
          <tr>
            <td>
              <strong>{g.nome}</strong>
              {#if g.slug === appStore.activeGameSlug}
                <span class="badge ok">Ativo</span>
              {/if}
            </td>
            <td class="muted">{g.ids.join(', ') || '—'}</td>
            <td style="text-align: right;">
              {#if g.slug !== appStore.activeGameSlug}
                <button type="button" onclick={() => appStore.switchGame(g.slug)}>Usar</button>
              {/if}
              {#if g.slug !== 'geral'}
                <button type="button" class="danger" onclick={() => deleteGame(g.slug)}>
                  Remover
                </button>
              {/if}
            </td>
          </tr>
        {/each}
      </tbody>
    </table>
  </div>
</div>

{#if stats.length > 0}
  <div class="card">
    <h3>Resumo por jogo</h3>
    <div class="row">
      {#each stats as st, i (i)}
        <span class="badge">{String(st.jogo ?? '')}: {String(st.sessoes ?? 0)} sessão(ões)</span>
      {/each}
    </div>
  </div>
{/if}
