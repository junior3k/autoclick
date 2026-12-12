<script lang="ts">
  import { api } from '../api';
  import type { WindowInfo } from '../bindings';
  import LogConsole from '../components/LogConsole.svelte';
  import { appStore } from '../stores/app.svelte';

  let modo = $state<'imagem' | 'texto'>('imagem');
  let janela = $state('');
  let palavras = $state('');
  let intervalo = $state(1.5);
  let cooldown = $state(10.0);
  let maxCliques = $state(0);
  let duracao = $state(0);
  let confianca = $state(0.8);
  let windows = $state<WindowInfo[]>([]);

  $effect(() => {
    void refreshWindows();
  });

  async function refreshWindows() {
    windows = await api.listOpenWindows();
  }

  async function startAuto() {
    try {
      await api.cmdStartAuto({
        janela: janela.trim() ? janela.trim() : null,
        modo,
        palavras: palavras.trim() ? palavras.trim() : null,
        intervalo,
        cooldown,
        max_cliques: maxCliques,
        duracao,
        variacao: null,
        confianca,
      });
      appStore.toast('Modo automático iniciado.', 'ok');
    } catch (e) {
      appStore.toast(String(e), 'err');
    }
  }
</script>

<div class="card">
  <h2>Modo Automático (Visão / OCR)</h2>
  <div class="grid-2" style="margin-bottom: 12px;">
    <div class="field">
      <label for="auto-modo">Modo de detecção</label>
      <select id="auto-modo" bind:value={modo}>
        <option value="imagem">Por imagem (templates PNG)</option>
        <option value="texto">Por texto (OCR Windows)</option>
      </select>
    </div>

    <div class="field">
      <label for="auto-janela">Janela alvo (opcional)</label>
      <div class="row">
        <select id="auto-janela" bind:value={janela} style="flex: 1;">
          <option value="">Usar configuração padrão</option>
          {#each windows as w (w.title)}
            <option value={w.title}>{w.title} ({w.exe})</option>
          {/each}
        </select>
        <button type="button" onclick={refreshWindows}>Atualizar</button>
      </div>
    </div>

    {#if modo === 'texto'}
      <div class="field">
        <label for="auto-palavras">Palavras (separadas por vírgula)</label>
        <input id="auto-palavras" type="text" bind:value={palavras} placeholder="Jogar, Continuar" />
      </div>
    {/if}

    <div class="field">
      <label for="auto-int">Intervalo (s)</label>
      <input id="auto-int" type="number" min="0.1" step="0.1" bind:value={intervalo} />
    </div>
    <div class="field">
      <label for="auto-cd">Cooldown por botão (s)</label>
      <input id="auto-cd" type="number" min="0" step="0.5" bind:value={cooldown} />
    </div>
    <div class="field">
      <label for="auto-conf">Confiança mínima (0.4 – 0.99)</label>
      <input id="auto-conf" type="number" min="0.4" max="0.99" step="0.02" bind:value={confianca} />
    </div>
    <div class="field">
      <label for="auto-max">Máx. cliques (0 = ilimitado)</label>
      <input id="auto-max" type="number" min="0" step="1" bind:value={maxCliques} />
    </div>
    <div class="field">
      <label for="auto-dur">Duração máxima (s, 0 = livre)</label>
      <input id="auto-dur" type="number" min="0" step="10" bind:value={duracao} />
    </div>
  </div>

  <div class="row" style="justify-content: space-between;">
    <div class="row">
      <span class="badge">Ações: {appStore.liveStatus.acoes}</span>
      <span class="badge">Tempo: {appStore.liveStatus.segundos.toFixed(1)}s</span>
      {#if appStore.liveStatus.ultimo}
        <span class="badge ok">Último: {appStore.liveStatus.ultimo}</span>
      {/if}
    </div>
    <button type="button" class="primary" disabled={appStore.runStatus.running} onclick={startAuto}>
      Iniciar Automático
    </button>
  </div>
</div>

<LogConsole />
