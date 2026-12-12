<script lang="ts">
  import { api } from '../api';
  import type { SystemDiagnostics_Serialize, UpdateCheckDto } from '../bindings';
  import HotkeyInput from '../components/HotkeyInput.svelte';
  import { appStore } from '../stores/app.svelte';

  let perfilCpu = $state('normal');
  let capturaModo = $state('auto');
  let atalhoPausar = $state('F8');
  let atalhoParar = $state('F9');
  let atalhoGravar = $state('F10');
  let atalhoReproduzir = $state('F11');
  let somTipo = $state('suave');
  let somVolume = $state(60);
  let iconeBandeja = $state(true);
  let diag = $state<SystemDiagnostics_Serialize | null>(null);
  let updateOffer = $state<UpdateCheckDto | null>(null);
  let checkingUpdate = $state(false);

  $effect(() => {
    const cfg = appStore.config;
    perfilCpu = String(cfg.perfil_cpu ?? 'normal');
    capturaModo = String(cfg.captura_modo ?? 'auto');
    atalhoPausar = String(cfg.atalho_pausar ?? 'F8');
    atalhoParar = String(cfg.atalho_parar ?? 'F9');
    atalhoGravar = String(cfg.atalho_gravar ?? 'F10');
    atalhoReproduzir = String(cfg.atalho_reproduzir ?? 'F11');
    somTipo = String(cfg.som_tipo ?? 'suave');
    somVolume = Number(cfg.som_volume ?? 60);
    iconeBandeja = Boolean(cfg.icone_bandeja ?? true);
  });

  async function saveAll() {
    try {
      await appStore.saveConfig({
        perfil_cpu: perfilCpu,
        captura_modo: capturaModo,
        atalho_pausar: atalhoPausar,
        atalho_parar: atalhoParar,
        atalho_gravar: atalhoGravar,
        atalho_reproduzir: atalhoReproduzir,
        som_tipo: somTipo,
        som_volume: somVolume,
        icone_bandeja: iconeBandeja,
      });
      appStore.toast('Configurações salvas.', 'ok');
    } catch (e) {
      appStore.toast(String(e), 'err');
    }
  }

  async function loadDiag() {
    diag = await api.getSystemDiagnostics();
  }

  async function checkUpdates() {
    checkingUpdate = true;
    try {
      updateOffer = await api.cmdCheckUpdates();
      appStore.toast(updateOffer.message || 'Verificação concluída.', 'info');
    } catch (e) {
      appStore.toast(String(e), 'err');
    } finally {
      checkingUpdate = false;
    }
  }
</script>

<div class="grid-2">
  <div class="card">
    <h2>Desempenho e Captura (Jogos)</h2>
    <div class="field" style="margin-bottom: 12px;">
      <label for="cfg-cpu">Perfil de CPU da Visão Computacional</label>
      <select id="cfg-cpu" bind:value={perfilCpu}>
        <option value="leve">Leve (preserva máximo de FPS do jogo)</option>
        <option value="normal">Normal (equilibrado — deixa núcleos livres)</option>
        <option value="rapido">Rápido (máxima velocidade de busca)</option>
      </select>
    </div>

    <div class="field" style="margin-bottom: 12px;">
      <label for="cfg-cap">Modo de captura de tela</label>
      <select id="cfg-cap" bind:value={capturaModo}>
        <option value="auto">Automático (WGC sem borda + fallback GDI)</option>
        <option value="wgc">Windows.Graphics.Capture (WGC)</option>
        <option value="gdi">GDI BitBlt clássico</option>
      </select>
    </div>

    <div class="grid-2" style="margin-bottom: 12px;">
      <div class="field">
        <label for="cfg-som">Som de aviso</label>
        <select id="cfg-som" bind:value={somTipo}>
          <option value="suave">Suave</option>
          <option value="cristal">Cristal</option>
          <option value="clique">Clique</option>
          <option value="alerta">Alerta</option>
          <option value="desligado">Desligado</option>
        </select>
      </div>
      <div class="field">
        <label for="cfg-vol">Volume ({somVolume}%)</label>
        <input id="cfg-vol" type="range" min="0" max="100" bind:value={somVolume} />
      </div>
    </div>

    <label class="row" style="margin-bottom: 12px;">
      <input type="checkbox" bind:checked={iconeBandeja} />
      <span>Mostrar ícone na bandeja e minimizar ao fechar</span>
    </label>

    <div class="row">
      <button type="button" onclick={() => api.playTestSound('clique')}>Testar som</button>
      <button type="button" class="primary" onclick={saveAll}>Salvar configurações</button>
    </div>
  </div>

  <div class="card">
    <h2>Atalhos globais</h2>
    <div style="display: flex; flex-direction: column; gap: 10px; margin-bottom: 12px;">
      <HotkeyInput label="Pausar / Continuar" bind:value={atalhoPausar} />
      <HotkeyInput label="Parar tudo" bind:value={atalhoParar} />
      <HotkeyInput label="Gravar" bind:value={atalhoGravar} />
      <HotkeyInput label="Reproduzir" bind:value={atalhoReproduzir} />
    </div>
    {#if appStore.hotkeyConflicts.length > 0}
      <div class="badge warn" style="margin-bottom: 8px;">
        Conflitos: {appStore.hotkeyConflicts.map((c) => `${c.action} (${c.hotkey})`).join(', ')}
      </div>
    {/if}
  </div>

  <div class="card">
    <h2>Atualizações ({appStore.version})</h2>
    <div class="row" style="margin-bottom: 10px;">
      <button type="button" onclick={checkUpdates} disabled={checkingUpdate}>
        {checkingUpdate ? 'Verificando...' : 'Procurar atualização'}
      </button>
      {#if updateOffer?.has_update}
        <button type="button" class="primary" onclick={() => updateOffer && api.cmdInstallUpdate(updateOffer)}>
          Instalar {updateOffer.version}
        </button>
      {/if}
    </div>
    {#if updateOffer}
      <p class="muted">{updateOffer.message}</p>
    {/if}
  </div>

  <div class="card">
    <h2>Diagnóstico do sistema</h2>
    <button type="button" onclick={loadDiag} style="margin-bottom: 10px;">
      Coletar diagnóstico
    </button>
    {#if diag}
      <div class="muted" style="font-size: 13px; line-height: 1.5;">
        <div>Sistema: {diag.windows_version} (build {diag.build_number})</div>
        <div>WGC suportado: {diag.wgc_supported ? 'Sim' : 'Não'}</div>
        <div>WebView2: {diag.webview2_version ?? 'Não encontrado'}</div>
      </div>
    {/if}
  </div>
</div>
