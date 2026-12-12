<script lang="ts">
  import { onMount } from 'svelte';
  import { api, isTauri } from '../api';
  import type { HistoryOverviewDto } from '../bindings';
  import { appStore } from '../stores/app.svelte';

  interface SessionItem {
    modo?: string;
    motivo?: string;
    duracao_seg?: number;
    partidas?: number;
    total_acoes?: number;
    inicio?: string;
    fim?: string;
  }

  const MODOS: Record<string, string> = {
    gravar: 'Gravar',
    reproduzir: 'Reproduzir',
    rotina: 'Rotina',
    imagem: 'Imagem',
    texto: 'Texto',
    auto: 'Automático',
    automatico: 'Automático',
  };

  let overview = $state<HistoryOverviewDto>({
    agregado: {
      sessoes: 0,
      acoes: 0,
      partidas: 0,
      falhas: 0,
      segundos: 0,
      por_dia: [],
    },
    sessoes_json: '[]',
  });
  let sessions = $state<SessionItem[]>([]);
  let confirmingClear = $state(false);
  let aviso = $state('');

  const maxDay = $derived(
    Math.max(1, ...overview.agregado.por_dia.map(([, n]) => n)),
  );

  function duracao(seg: number | null | undefined): string {
    const s = Math.round(Number(seg ?? 0));
    const hh = Math.floor(s / 3600);
    const mm = Math.floor((s % 3600) / 60);
    const ss = s % 60;
    if (hh) return `${hh} h ${String(mm).padStart(2, '0')} min`;
    return mm ? `${mm} min ${String(ss).padStart(2, '0')} s` : `${ss} s`;
  }

  function quando(iso: string | undefined): string {
    const t = String(iso ?? '');
    return t.length >= 16 ? `${t.slice(8, 10)}/${t.slice(5, 7)} ${t.slice(11, 16)}` : '–';
  }

  function motivo(m: string | undefined): string {
    const t = String(m ?? '');
    if (t === 'concluído' || t === 'concluido') return 'Concluída';
    if (t === 'parado') return 'Parada por você';
    if (t === 'encerrado') return 'Encerrada';
    if (t.startsWith('erro')) return `Erro${t.slice(4)}`;
    return t || '–';
  }

  // `por_dia` vem como "MM/DD" de `aggregate_history`: exibe como "DD/MM" (igual v0.42.3).
  function fmtDay(d: string): string {
    if (d.length >= 10 && d[4] === '-') return `${d.slice(8, 10)}/${d.slice(5, 7)}`;
    if (d.length >= 5) return `${d.slice(3, 5)}/${d.slice(0, 2)}`;
    return d;
  }

  function numero(n: number | undefined): string {
    return Number(n ?? 0).toLocaleString('pt-BR');
  }

  async function refresh() {
    try {
      const ov = await api.cmdGetHistory(7);
      overview = ov;
      sessions = JSON.parse(ov.sessoes_json) as SessionItem[];
    } catch (e) {
      appStore.addLog(String(e));
    }
  }

  onMount(() => {
    void refresh();
  });

  $effect(() => {
    const seq = appStore.lastFinishedSeq;
    if (seq > 0 && !confirmingClear) {
      void refresh();
    }
  });

  async function exportCsv() {
    try {
      if (isTauri) {
        const dest = await api.cmdExportHistoryCsvDialog();
        if (dest) aviso = `Exportado para ${dest}`;
      } else {
        const dest = await appStore.askPrompt(
          'Exportar histórico CSV',
          'Caminho de destino para o arquivo CSV:',
          { initialValue: 'historico.csv', okLabel: 'Exportar' },
        );
        if (!dest) return;
        const count = await api.cmdExportHistoryCsv(dest);
        aviso = `Exportado para ${dest} (${count} sessões)`;
      }
    } catch (e) {
      appStore.addLog(String(e));
    }
  }

  async function clearHistory() {
    try {
      await api.cmdClearHistory();
      confirmingClear = false;
      aviso = 'Histórico apagado.';
      await refresh();
    } catch (e) {
      appStore.addLog(String(e));
    }
  }
</script>

<div class="pg">
  <h1>Histórico</h1>

  <div class="tot">
    <div><b>{numero(overview.agregado.sessoes)}</b><span>Sessões</span></div>
    <div><b>{numero(overview.agregado.acoes)}</b><span>Ações</span></div>
    <div><b>{numero(overview.agregado.partidas)}</b><span>Partidas</span></div>
    <div><b>{duracao(overview.agregado.segundos)}</b><span>Tempo ativo</span></div>
    <div><b>{numero(overview.agregado.falhas)}</b><span>Falhas</span></div>
  </div>

  {#if overview.agregado.por_dia.length > 0}
    <section class="cx">
      <h3>Ações por dia</h3>
      <p class="sub">Últimos 7 dias (cliques e arrastos).</p>
      <div class="barras" role="img" aria-label="Ações por dia nos últimos 7 dias">
        {#each overview.agregado.por_dia as [dia, qtd] (dia)}
          <div>
            <em>{qtd ? numero(qtd) : ''}</em>
            <i style="height:{Math.max(2, Math.round((qtd / maxDay) * 80))}px"></i>
            {fmtDay(dia)}
          </div>
        {/each}
      </div>
    </section>
  {/if}

  {#if sessions.length === 0}
    <section class="cx vazio">
      <p class="mudo">Ainda não há sessões. Grave ou reproduza algo e ela aparece aqui.</p>
    </section>
  {:else}
    <section class="cx tabela">
      <table class="sessoes">
        <thead>
          <tr>
            <th>Terminou</th>
            <th>Função</th>
            <th>Duração</th>
            <th class="n">Ações</th>
            <th class="n">Partidas</th>
            <th>Como terminou</th>
          </tr>
        </thead>
        <tbody>
          {#each sessions as s, i (`${i}:${s.inicio ?? ''}`)}
            <tr>
              <td>{quando(s.fim ?? s.inicio)}</td>
              <td>{MODOS[String(s.modo ?? '')] ?? String(s.modo ?? '–')}</td>
              <td>{duracao(s.duracao_seg)}</td>
              <td class="n">{numero(s.total_acoes)}</td>
              <td class="n">{numero(s.partidas)}</td>
              <td>{motivo(s.motivo)}</td>
            </tr>
          {/each}
        </tbody>
      </table>
    </section>
  {/if}

  <div class="rod">
    <button
      class="btn"
      type="button"
      onclick={() => {
        aviso = '';
        void refresh();
      }}
    >
      Atualizar
    </button>
    <button class="btn" type="button" onclick={() => void exportCsv()}>Exportar CSV…</button>
    {#if !confirmingClear}
      <button
        class="btn leve"
        type="button"
        onclick={() => {
          confirmingClear = true;
        }}
      >
        Limpar histórico
      </button>
    {:else}
      <span class="mudo">Apagar todas as sessões?</span>
      <button class="btn perigo" type="button" onclick={() => void clearHistory()}>
        Apagar
      </button>
      <button
        class="btn"
        type="button"
        onclick={() => {
          confirmingClear = false;
        }}
      >
        Cancelar
      </button>
    {/if}
    {#if aviso}
      <span class="mudo">{aviso}</span>
    {/if}
  </div>
</div>
