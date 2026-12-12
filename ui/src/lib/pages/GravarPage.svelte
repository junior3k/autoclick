<script lang="ts">
  import { api } from '../api';
  import type { ScriptInfo } from '../bindings';
  import EditorGravacaoModal from '../components/EditorGravacaoModal.svelte';
  import LogConsole from '../components/LogConsole.svelte';
  import { appStore } from '../stores/app.svelte';

  let scripts = $state<ScriptInfo[]>([]);
  let selectedScript = $state('principal');
  let newScriptName = $state('');
  let duracao = $state(0);
  let atraso = $state(3);
  let velocidade = $state(1.0);
  let loopCount = $state(1);
  let autoDetect = $state(true);
  let editorOpen = $state(false);

  $effect(() => {
    void appStore.activeGameSlug;
    void refreshScripts();
  });

  async function refreshScripts() {
    scripts = await api.cmdListScripts();
    if (scripts.length > 0 && !scripts.some((s) => s.nome === selectedScript)) {
      selectedScript = scripts[0]?.nome ?? 'principal';
    }
  }

  async function createScript() {
    const name = newScriptName.trim();
    if (!name) return;
    try {
      const created = await api.cmdCreateScript(name);
      newScriptName = '';
      selectedScript = created;
      await refreshScripts();
      appStore.toast(`Script "${created}" criado.`, 'ok');
    } catch (e) {
      appStore.toast(String(e), 'err');
    }
  }

  async function deleteScript(nome: string) {
    const ok = await appStore.askConfirm(
      'Apagar script',
      `Deseja apagar o script "${nome}"?`,
      { confirmLabel: 'Apagar', danger: true },
    );
    if (!ok) return;
    await api.cmdDeleteScript(nome);
    await refreshScripts();
    appStore.toast(`Script "${nome}" apagado.`, 'info');
  }

  async function startRec() {
    try {
      await api.cmdStartRecording({
        script: selectedScript,
        duracao: duracao > 0 ? duracao : null,
        atraso,
        janela: null,
        teclado: null,
        roda: null,
      });
      appStore.toast(`Gravação iniciada (${appStore.stopKeyLabel} para parar).`, 'ok');
    } catch (e) {
      appStore.toast(String(e), 'err');
    }
  }

  async function startPlay() {
    try {
      await api.cmdStartPlayback({
        script: selectedScript,
        velocidade,
        atraso,
        loop_count: loopCount,
        pausa_loop: null,
        janela: null,
        checar_janela: null,
        teclas: null,
        auto_detect: autoDetect,
      });
      appStore.toast(`Reprodução iniciada (${appStore.stopKeyLabel} para parar).`, 'ok');
    } catch (e) {
      appStore.toast(String(e), 'err');
    }
  }
</script>

<div class="grid-2">
  <div class="card">
    <h2>Scripts do jogo ({appStore.activeGameSlug})</h2>
    <div class="row" style="margin-bottom: 10px;">
      <input
        type="text"
        bind:value={newScriptName}
        placeholder="Novo script..."
        aria-label="Nome do novo script"
      />
      <button type="button" onclick={createScript}>Criar script</button>
    </div>

    <div class="field" style="margin-bottom: 10px;">
      <label for="script-select">Script selecionado</label>
      <select id="script-select" bind:value={selectedScript}>
        {#each scripts as s (s.nome)}
          <option value={s.nome}>{s.nome} ({s.eventos} eventos · {s.segundos.toFixed(1)}s)</option>
        {/each}
      </select>
    </div>

    <div class="row">
      <button type="button" onclick={() => (editorOpen = true)} disabled={!selectedScript}>
        Editar eventos
      </button>
      <button
        type="button"
        onclick={async () => {
          if (!selectedScript) return;
          const dup = await api.cmdDuplicateScript(selectedScript);
          await refreshScripts();
          if (dup) selectedScript = dup;
        }}
        disabled={!selectedScript}
      >
        Duplicar
      </button>
      <button
        type="button"
        class="danger"
        onclick={() => deleteScript(selectedScript)}
        disabled={!selectedScript}
      >
        Apagar
      </button>
    </div>
  </div>

  <div class="card">
    <h2>Gravar e Reproduzir</h2>
    <div class="grid-2" style="margin-bottom: 12px;">
      <div class="field">
        <label for="rec-atraso">Atraso inicial (s)</label>
        <input id="rec-atraso" type="number" min="0" step="0.5" bind:value={atraso} />
      </div>
      <div class="field">
        <label for="rec-duracao">Duração máxima (0 = livre)</label>
        <input id="rec-duracao" type="number" min="0" step="1" bind:value={duracao} />
      </div>
      <div class="field">
        <label for="play-vel">Velocidade</label>
        <input id="play-vel" type="number" min="0.2" max="5" step="0.1" bind:value={velocidade} />
      </div>
      <div class="field">
        <label for="play-loops">Voltas (0 = infinito)</label>
        <input id="play-loops" type="number" min="0" step="1" bind:value={loopCount} />
      </div>
    </div>

    <label class="row" style="margin-bottom: 12px;">
      <input type="checkbox" bind:checked={autoDetect} />
      <span>Detectar botões automaticamente durante a reprodução</span>
    </label>

    <div class="row">
      <button type="button" class="danger" disabled={appStore.runStatus.running} onclick={startRec}>
        Gravar (sem visão)
      </button>
      <button type="button" class="primary" disabled={appStore.runStatus.running} onclick={startPlay}>
        Reproduzir
      </button>
      <span class="badge">Parar: {appStore.stopKeyLabel}</span>
    </div>
  </div>
</div>

<LogConsole />

<EditorGravacaoModal
  bind:open={editorOpen}
  scriptName={selectedScript}
  onsaved={refreshScripts}
/>
