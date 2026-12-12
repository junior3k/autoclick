<script lang="ts">
  import { api } from '../api';
  import type { HistoryOverviewDto } from '../bindings';
  import { appStore } from '../stores/app.svelte';

  let days = $state(30);
  let overview = $state<HistoryOverviewDto | null>(null);
  let sessoes = $derived.by(() => {
    if (!overview) return [];
    try {
      return JSON.parse(overview.sessoes_json) as Record<string, unknown>[];
    } catch {
      return [];
    }
  });

  $effect(() => {
    void loadHistory(days);
  });

  async function loadHistory(d: number) {
    overview = await api.cmdGetHistory(d);
  }

  async function clearHistory() {
    const ok = await appStore.askConfirm(
      'Limpar histórico',
      'Apagar todas as sessões registradas do histórico?',
      { confirmLabel: 'Limpar tudo', danger: true },
    );
    if (!ok) return;
    await api.cmdClearHistory();
    await loadHistory(days);
    appStore.toast('Histórico limpo.', 'info');
  }

  async function exportCsv() {
    const count = await api.cmdExportHistoryCsv('historico_exportado.csv');
    appStore.toast(`Exportadas ${count} sessão(ões) para historico_exportado.csv.`, 'ok');
  }
</script>

<div class="card">
  <div class="row" style="justify-content: space-between; margin-bottom: 12px;">
    <div class="row">
      <h2 style="margin: 0;">Histórico de sessões</h2>
      <select bind:value={days}>
        <option value={7}>Últimos 7 dias</option>
        <option value={30}>Últimos 30 dias</option>
        <option value={365}>Último ano</option>
      </select>
    </div>
    <div class="row">
      <button type="button" onclick={exportCsv}>Exportar CSV</button>
      <button type="button" class="danger" onclick={clearHistory}>Limpar histórico</button>
    </div>
  </div>

  {#if overview}
    <div class="row" style="margin-bottom: 12px;">
      <span class="badge">Sessões: {overview.agregado.sessoes}</span>
      <span class="badge ok">Ações: {overview.agregado.acoes}</span>
      <span class="badge">Tempo total: {(overview.agregado.segundos ?? 0).toFixed(1)}s</span>
    </div>

    {#if sessoes.length === 0}
      <p class="muted">Nenhuma sessão registrada neste período.</p>
    {:else}
      <table>
        <thead>
          <tr>
            <th>Modo</th>
            <th>Jogo</th>
            <th>Motivo</th>
            <th>Ações</th>
            <th>Duração</th>
          </tr>
        </thead>
        <tbody>
          {#each sessoes as row, idx (idx)}
            <tr>
              <td>{String(row.modo ?? '')}</td>
              <td>{String(row.jogo ?? '')}</td>
              <td>{String(row.motivo ?? '')}</td>
              <td>{String(row.total_acoes ?? 0)}</td>
              <td>{Number(row.duracao_seg ?? 0).toFixed(1)}s</td>
            </tr>
          {/each}
        </tbody>
      </table>
    {/if}
  {/if}
</div>
