<script lang="ts">
  import { api, subscribeAppEvents } from './lib/api';
  import AjudaModal from './lib/components/AjudaModal.svelte';
  import ConfirmDialog from './lib/components/ConfirmDialog.svelte';
  import NovidadesModal from './lib/components/NovidadesModal.svelte';
  import Toast from './lib/components/Toast.svelte';
  import AutomaticoPage from './lib/pages/AutomaticoPage.svelte';
  import BotoesPage from './lib/pages/BotoesPage.svelte';
  import ConfigPage from './lib/pages/ConfigPage.svelte';
  import FerramentasPage from './lib/pages/FerramentasPage.svelte';
  import GravarPage from './lib/pages/GravarPage.svelte';
  import HistoricoPage from './lib/pages/HistoricoPage.svelte';
  import JogosPage from './lib/pages/JogosPage.svelte';
  import RotinasPage from './lib/pages/RotinasPage.svelte';
  import { appStore, type TabId } from './lib/stores/app.svelte';

  const navItems: { id: TabId; label: string }[] = [
    { id: 'gravar', label: 'Gravar e Reproduzir' },
    { id: 'rotinas', label: 'Rotinas' },
    { id: 'automatico', label: 'Automático' },
    { id: 'botoes', label: 'Botões' },
    { id: 'ferramentas', label: 'Ferramentas' },
    { id: 'historico', label: 'Histórico' },
    { id: 'jogos', label: 'Jogos' },
    { id: 'config', label: 'Configurações' },
  ];

  $effect(() => {
    void appStore.refreshCore();
    let disposed = false;
    let unlisten: (() => void) | null = null;
    void subscribeAppEvents((ev) => appStore.handleEvent(ev)).then((fn) => {
      if (disposed) {
        fn();
      } else {
        unlisten = fn;
      }
    });
    return () => {
      disposed = true;
      unlisten?.();
    };
  });
</script>

<div class="app-shell">
  <header class="topbar">
    <div class="topbar-left">
      <span class="brand">Autoclick inteligente</span>
      <span class="badge">v{appStore.version}</span>
      <select
        aria-label="Jogo ativo"
        value={appStore.activeGameSlug}
        onchange={(e) => appStore.switchGame(e.currentTarget.value)}
      >
        {#each appStore.games as g (g.slug)}
          <option value={g.slug}>{g.nome}</option>
        {/each}
      </select>
    </div>

    <div class="topbar-right">
      {#if appStore.runStatus.running}
        <span class="badge {appStore.runStatus.paused ? 'warn' : 'ok'}">
          {appStore.runStatus.paused ? 'Pausado' : appStore.runStatus.mode ?? 'Rodando'}
        </span>
        <button type="button" onclick={() => api.togglePause()}>
          {appStore.runStatus.paused ? 'Continuar' : 'Pausar'} ({appStore.pauseKeyLabel})
        </button>
        <button type="button" class="danger" onclick={() => api.stopRun()}>
          Parar ({appStore.stopKeyLabel})
        </button>
      {:else}
        <span class="badge">Parado</span>
      {/if}
      <button type="button" onclick={() => (appStore.helpOpen = true)}>Ajuda</button>
    </div>
  </header>

  <nav class="sidebar" aria-label="Navegação principal">
    {#each navItems as item (item.id)}
      <button
        type="button"
        class="nav-btn {appStore.activeTab === item.id ? 'active' : ''}"
        onclick={() => (appStore.activeTab = item.id)}
      >
        {item.label}
      </button>
    {/each}
  </nav>

  <main class="main-area">
    {#if appStore.activeTab === 'gravar'}
      <GravarPage />
    {:else if appStore.activeTab === 'rotinas'}
      <RotinasPage />
    {:else if appStore.activeTab === 'automatico'}
      <AutomaticoPage />
    {:else if appStore.activeTab === 'botoes'}
      <BotoesPage />
    {:else if appStore.activeTab === 'ferramentas'}
      <FerramentasPage />
    {:else if appStore.activeTab === 'historico'}
      <HistoricoPage />
    {:else if appStore.activeTab === 'jogos'}
      <JogosPage />
    {:else if appStore.activeTab === 'config'}
      <ConfigPage />
    {/if}
  </main>
</div>

<Toast />
<ConfirmDialog />
<AjudaModal />
<NovidadesModal />
