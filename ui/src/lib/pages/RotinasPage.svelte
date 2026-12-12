<script lang="ts">
  import { api } from '../api';
  import type { ScriptInfo } from '../bindings';
  import LogConsole from '../components/LogConsole.svelte';
  import { appStore } from '../stores/app.svelte';

  interface RoutineStep {
    tipo: 'script' | 'esperar' | 'esperar_botao';
    script?: string;
    vezes?: number;
    segundos?: number;
    botao?: string;
    timeout?: number;
  }

  let steps = $state<RoutineStep[]>([]);
  let voltas = $state(1);
  let problems = $state<string[]>([]);
  let preview = $state<[number | null, string][]>([]);
  let scripts = $state<ScriptInfo[]>([]);

  $effect(() => {
    void appStore.activeGameSlug;
    void loadRoutine();
  });

  async function loadRoutine() {
    const [ov, sc] = await Promise.all([api.cmdGetRoutineOverview(), api.cmdListScripts()]);
    scripts = sc;
    const parsed = JSON.parse(ov.rotina_json) as {
      itens?: RoutineStep[];
      voltas?: number;
    };
    steps = parsed.itens ?? [];
    voltas = Number(parsed.voltas ?? 1);
    problems = ov.problemas;
    preview = ov.previa;
  }

  async function saveRoutine() {
    try {
      const ov = await api.cmdSaveRoutine(
        JSON.stringify({
          itens: steps,
          intervalos: [],
          voltas,
          pausa_entre_scripts: 0.5,
          pausa_volta: 1.0,
        }),
      );
      problems = ov.problemas;
      preview = ov.previa;
      appStore.toast('Rotina salva.', 'ok');
    } catch (e) {
      appStore.toast(String(e), 'err');
    }
  }

  function addStep(tipo: RoutineStep['tipo']) {
    if (tipo === 'script') {
      steps = [...steps, { tipo: 'script', script: scripts[0]?.nome ?? 'principal', vezes: 1 }];
    } else if (tipo === 'esperar') {
      steps = [...steps, { tipo: 'esperar', segundos: 2.0 }];
    } else {
      steps = [...steps, { tipo: 'esperar_botao', botao: 'Jogar', timeout: 15 }];
    }
  }

  async function startRoutine() {
    try {
      await api.cmdStartRoutine();
      appStore.toast('Rotina iniciada.', 'ok');
    } catch (e) {
      appStore.toast(String(e), 'err');
    }
  }
</script>

<div class="card">
  <div class="row" style="justify-content: space-between; margin-bottom: 12px;">
    <h2 style="margin: 0;">Etapas da rotina</h2>
    <div class="row">
      <button type="button" onclick={() => addStep('script')}>+ Script</button>
      <button type="button" onclick={() => addStep('esperar')}>+ Esperar</button>
      <button type="button" onclick={() => addStep('esperar_botao')}>+ Esperar botão</button>
    </div>
  </div>

  {#if steps.length === 0}
    <p class="muted">Nenhuma etapa adicionada.</p>
  {:else}
    <div style="display: flex; flex-direction: column; gap: 8px; margin-bottom: 12px;">
      {#each steps as step, idx (idx)}
        <div class="row" style="padding: 8px; border: 1px solid var(--border); border-radius: 8px;">
          <span class="badge">{idx + 1}. {step.tipo}</span>
          {#if step.tipo === 'script'}
            <select bind:value={step.script}>
              {#each scripts as s (s.nome)}
                <option value={s.nome}>{s.nome}</option>
              {/each}
            </select>
            <input type="number" min="1" bind:value={step.vezes} style="width: 72px;" />
          {:else if step.tipo === 'esperar'}
            <input type="number" min="0.1" step="0.5" bind:value={step.segundos} style="width: 90px;" />
            <span class="muted">segundos</span>
          {:else}
            <input type="text" bind:value={step.botao} placeholder="Nome do botão" />
            <input type="number" min="1" bind:value={step.timeout} style="width: 80px;" />
            <span class="muted">s limite</span>
          {/if}
          <button
            type="button"
            class="danger"
            onclick={() => (steps = steps.filter((_, i) => i !== idx))}
          >
            Remover
          </button>
        </div>
      {/each}
    </div>
  {/if}

  <div class="row" style="justify-content: space-between;">
    <label class="row">
      <span class="muted">Voltas (0 = infinito):</span>
      <input type="number" min="0" bind:value={voltas} style="width: 80px;" />
    </label>
    <div class="row">
      <button type="button" onclick={saveRoutine}>Salvar rotina</button>
      <button type="button" class="primary" disabled={appStore.runStatus.running} onclick={startRoutine}>
        Executar rotina
      </button>
    </div>
  </div>
</div>

{#if problems.length > 0}
  <div class="card" style="border-color: var(--warn);">
    <h3>Avisos de validação</h3>
    <ul>
      {#each problems as p (p)}
        <li>{p}</li>
      {/each}
    </ul>
  </div>
{/if}

<div class="card">
  <h3>Prévia da linha do tempo</h3>
  {#each preview as [t, desc], i (i)}
    <div class="muted">{(t ?? 0).toFixed(1)}s — {desc}</div>
  {/each}
</div>

<LogConsole />
