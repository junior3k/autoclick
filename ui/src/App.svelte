<script lang="ts">
  import { onMount } from 'svelte';
  import { api, subscribeAppEvents } from './lib/api';
  import { appStore, type TabId } from './lib/stores/app.svelte';
  import ConfirmDialog from './lib/components/ConfirmDialog.svelte';
  import PromptDialog from './lib/components/PromptDialog.svelte';
  import NovidadesModal from './lib/components/NovidadesModal.svelte';
  import GravarPage from './lib/pages/GravarPage.svelte';
  import RotinasPage from './lib/pages/RotinasPage.svelte';
  import AutomaticoPage from './lib/pages/AutomaticoPage.svelte';
  import BotoesPage from './lib/pages/BotoesPage.svelte';
  import JogosPage from './lib/pages/JogosPage.svelte';
  import HistoricoPage from './lib/pages/HistoricoPage.svelte';
  import ConfigPage from './lib/pages/ConfigPage.svelte';
  import AjudaPage from './lib/pages/AjudaPage.svelte';

  const estadoAttr = $derived.by(() => {
    if (!appStore.runStatus.running) return 'parado';
    if (appStore.runStatus.paused) return 'pausado';
    if (appStore.runStatus.mode === 'gravar') return 'gravando';
    return 'reproduzindo';
  });

  const estadoTexto = $derived.by(() => {
    if (!appStore.runStatus.running) return 'Parado';
    if (appStore.runStatus.paused) return 'Pausado';
    switch (appStore.runStatus.mode) {
      case 'gravar':
        return 'Gravando';
      case 'reproduzir':
        return 'Reproduzindo';
      case 'rotina':
        return 'Em rotina';
      case 'automatico':
        return 'Automático';
      default:
        return 'Em execução';
    }
  });

  function navTo(tab: TabId) {
    appStore.activeTab = tab;
  }

  async function handlePause() {
    try {
      await api.togglePause();
    } catch (e) {
      appStore.addLog(String(e));
    }
  }

  async function handleStop() {
    try {
      await api.stopRun();
    } catch (e) {
      appStore.addLog(String(e));
    }
  }

  async function copyLogs() {
    try {
      await navigator.clipboard.writeText(appStore.logs.join('\n'));
      appStore.addLog('Mensagens copiadas.');
    } catch {
      appStore.addLog('Não foi possível copiar para a área de transferência.');
    }
  }

  onMount(() => {
    let unlisten: (() => void) | null = null;
    let active = true;

    void (async () => {
      try {
        await appStore.refreshCore();
        if (!active) return;
        unlisten = await subscribeAppEvents((ev) => appStore.handleEvent(ev));
      } catch (e) {
        appStore.addLog(`Erro ao iniciar interface: ${String(e)}`);
      }
    })();

    return () => {
      active = false;
      unlisten?.();
    };
  });
</script>

<div class="app">
  <nav class="lateral" aria-label="Menu">
    <div class="marca"><span class="logo">A</span>Autoclick</div>

    <button
      class="nav"
      class:ativo={appStore.activeTab === 'gravar'}
      data-p="gravar"
      type="button"
      onclick={() => navTo('gravar')}
    >
      <svg class="ic" viewBox="0 0 24 24" aria-hidden="true">
        <circle cx="12" cy="12" r="8.5" />
        <circle cx="12" cy="12" r="3.4" fill="currentColor" stroke="none" />
      </svg>
      Gravar
    </button>

    <button
      class="nav"
      class:ativo={appStore.activeTab === 'rotinas'}
      data-p="rotinas"
      type="button"
      onclick={() => navTo('rotinas')}
    >
      <svg class="ic" viewBox="0 0 24 24" aria-hidden="true">
        <path d="M17 3l3 3-3 3" />
        <path d="M20 6H9a5 5 0 0 0-5 5v.5" />
        <path d="M7 21l-3-3 3-3" />
        <path d="M4 18h11a5 5 0 0 0 5-5v-.5" />
      </svg>
      Rotinas
    </button>

    <button
      class="nav"
      class:ativo={appStore.activeTab === 'automatico'}
      data-p="automatico"
      type="button"
      onclick={() => navTo('automatico')}
    >
      <svg class="ic" viewBox="0 0 24 24" aria-hidden="true">
        <path d="M13 2.5L5 13.5h6.2L10.5 21.5 19 10.5h-6.3z" />
      </svg>
      Automático
    </button>

    <button
      class="nav"
      class:ativo={appStore.activeTab === 'botoes'}
      data-p="botoes"
      type="button"
      onclick={() => navTo('botoes')}
    >
      <svg class="ic" viewBox="0 0 24 24" aria-hidden="true">
        <path d="M5.5 3.5l13 6-5.6 2-2.1 5.7z" />
        <path d="M14.5 15l4.5 4.5" />
      </svg>
      Botões
    </button>

    <button
      class="nav"
      class:ativo={appStore.activeTab === 'jogos'}
      data-p="jogos"
      type="button"
      onclick={() => navTo('jogos')}
    >
      <svg class="ic" viewBox="0 0 24 24" aria-hidden="true">
        <rect x="3.5" y="7" width="17" height="10.5" rx="4" />
        <path d="M8 10.5v3.5M6.25 12.25h3.5" />
        <circle cx="15.5" cy="11.2" r=".7" fill="currentColor" />
        <circle cx="17.5" cy="13.2" r=".7" fill="currentColor" />
      </svg>
      Jogos
    </button>

    <button
      class="nav"
      class:ativo={appStore.activeTab === 'historico'}
      data-p="historico"
      type="button"
      onclick={() => navTo('historico')}
    >
      <svg class="ic" viewBox="0 0 24 24" aria-hidden="true">
        <circle cx="12" cy="12" r="8.5" />
        <path d="M12 7.5V12l3 2" />
      </svg>
      Histórico
    </button>

    <div class="rodape-menu">
      <button
        class="nav"
        class:ativo={appStore.activeTab === 'config'}
        data-p="config"
        type="button"
        onclick={() => navTo('config')}
      >
        <svg class="ic" viewBox="0 0 24 24" aria-hidden="true">
          <path
            d="M11.13 4.65 L11.41 2.62 L12.59 2.62 L12.87 4.65 L16.58 6.19 L18.22 4.95 L19.05 5.78 L17.81 7.42 L19.35 11.13 L21.38 11.41 L21.38 12.59 L19.35 12.87 L17.81 16.58 L19.05 18.22 L18.22 19.05 L16.58 17.81 L12.87 19.35 L12.59 21.38 L11.41 21.38 L11.13 19.35 L7.42 17.81 L5.78 19.05 L4.95 18.22 L6.19 16.58 L4.65 12.87 L2.62 12.59 L2.62 11.41 L4.65 11.13 L6.19 7.42 L4.95 5.78 L5.78 4.95 L7.42 6.19z"
          />
          <circle cx="12" cy="12" r="2.8" />
        </svg>
        Configurações
      </button>

      <button
        class="nav"
        class:ativo={appStore.activeTab === 'ajuda'}
        data-p="ajuda"
        type="button"
        onclick={() => navTo('ajuda')}
      >
        <svg class="ic" viewBox="0 0 24 24" aria-hidden="true">
          <circle cx="12" cy="12" r="8.5" />
          <path d="M9.6 9.6a2.5 2.5 0 1 1 3.6 2.2c-.8.4-1.2 1-1.2 1.8" />
          <circle cx="12" cy="17" r=".6" fill="currentColor" />
        </svg>
        Ajuda
      </button>

      <div class="versao" id="versao" aria-label="Versão do aplicativo">
        v{appStore.version}
      </div>
    </div>
  </nav>

  <div class="principal">
    <header class="topo">
      <select
        class="sel jogo"
        id="jogo"
        aria-label="Jogo"
        value={appStore.activeGameSlug}
        onchange={(e) => appStore.switchGame(e.currentTarget.value)}
      >
        {#each appStore.games as g (g.slug)}
          <option value={g.slug}>{g.nome}</option>
        {/each}
      </select>

      <span class="estado" id="estado" data-e={estadoAttr}>
        <span class="ponto"></span>
        <span id="estado-texto">{estadoTexto}</span>
      </span>

      {#if appStore.coordPos === 'topo'}
        <div class="coord" id="coord" title="Posição do mouse na tela agora">
          <span class="rot">Mouse</span>
          <span class="par"><i>X</i><b id="cx">{appStore.mouseCoord.x ?? '–'}</b></span>
          <span class="par"><i>Y</i><b id="cy">{appStore.mouseCoord.y ?? '–'}</b></span>
        </div>
      {/if}

      <div class="acoes">
        <button
          class="btn"
          id="pausar"
          type="button"
          disabled={!appStore.runStatus.running}
          onclick={handlePause}
        >
          {appStore.runStatus.paused ? 'Continuar' : 'Pausar'}
        </button>
        <button
          class="btn perigo"
          id="parar"
          type="button"
          disabled={!appStore.runStatus.running}
          onclick={handleStop}
        >
          Parar
        </button>
      </div>
    </header>

    <main class="pagina" id="pagina">
      {#if appStore.activeTab === 'gravar'}
        <GravarPage />
      {:else if appStore.activeTab === 'rotinas'}
        <RotinasPage />
      {:else if appStore.activeTab === 'automatico'}
        <AutomaticoPage />
      {:else if appStore.activeTab === 'botoes'}
        <BotoesPage />
      {:else if appStore.activeTab === 'jogos'}
        <JogosPage />
      {:else if appStore.activeTab === 'historico'}
        <HistoricoPage />
      {:else if appStore.activeTab === 'config'}
        <ConfigPage />
      {:else if appStore.activeTab === 'ajuda'}
        <AjudaPage />
      {/if}
    </main>

    <section
      class="console"
      class:aberto={appStore.consoleOpen}
      id="console"
      aria-label="Mensagens"
    >
      <button
        class="console-barra"
        id="console-barra"
        type="button"
        aria-expanded={appStore.consoleOpen}
        onclick={() => {
          appStore.consoleOpen = !appStore.consoleOpen;
        }}
      >
        <span id="console-resumo">{appStore.consoleSummary}</span>
        {#if appStore.coordPos === 'rodape'}
          <span class="coord" title="Posição do mouse na tela agora">
            <span class="rot">Mouse</span>
            <span class="par"><i>X</i><b>{appStore.mouseCoord.x ?? '–'}</b></span>
            <span class="par"><i>Y</i><b>{appStore.mouseCoord.y ?? '–'}</b></span>
          </span>
        {/if}
        <span class="mais">Mensagens <span class="seta"></span></span>
      </button>

      <div class="console-corpo">
        <div class="console-acoes">
          <button class="btn" id="console-copiar" type="button" onclick={copyLogs}>
            Copiar
          </button>
          <button
            class="btn"
            id="console-limpar"
            type="button"
            onclick={() => appStore.clearLogs()}
          >
            Limpar
          </button>
        </div>
        <div class="console-log" id="console-log" role="log">
          {#each appStore.logs as line, idx (`${idx}:${line}`)}
            <div>{line}</div>
          {/each}
        </div>
      </div>
    </section>
  </div>
</div>

<ConfirmDialog />
<PromptDialog />
<NovidadesModal />
