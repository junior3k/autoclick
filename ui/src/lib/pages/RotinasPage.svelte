<script lang="ts">
  import { onMount } from 'svelte';
  import { api } from '../api';
  import type { RoutineOverviewDto } from '../bindings';
  import { appStore } from '../stores/app.svelte';

  interface RoutineItem {
    tipo: 'script' | 'esperar' | 'esperar_botao';
    script?: string;
    vezes?: number;
    segundos?: number;
    durante?: string[];
    botao?: string;
    timeout?: number;
  }

  interface RoutineData {
    itens: RoutineItem[];
    voltas: number;
    pausa_entre_scripts: number;
    pausa_volta: number;
  }

  let routine = $state<RoutineData>({
    itens: [],
    voltas: 1,
    pausa_entre_scripts: 0.5,
    pausa_volta: 1.0,
  });
  let scripts = $state<string[]>([]);
  let buttons = $state<string[]>([]);
  let overview = $state<RoutineOverviewDto>({ rotina_json: '{}', problemas: [], previa: [] });
  let selected = $state(-1);

  const parado = $derived(!appStore.runStatus.running);

  function fmtMmSs(t: number | null): string {
    if (t == null) return '··:··';
    const sec = Math.max(0, Math.floor(t));
    const m = Math.floor(sec / 60);
    const s = sec % 60;
    return `${String(m).padStart(2, '0')}:${String(s).padStart(2, '0')}`;
  }

  async function loadAll() {
    try {
      const [ov, sc, bt] = await Promise.all([
        api.cmdGetRoutineOverview(),
        api.cmdListScripts(),
        api.cmdGetButtonsOverview(),
      ]);
      overview = ov;
      routine = {
        itens: [],
        voltas: 1,
        pausa_entre_scripts: 0.5,
        pausa_volta: 1.0,
        ...(JSON.parse(ov.rotina_json) as Partial<RoutineData>),
      };
      scripts = sc.map((s) => s.nome);
      buttons = bt.botoes.map((b) => b.nome);
      if (routine.itens.length > 0 && selected < 0) selected = 0;
    } catch (e) {
      appStore.addLog(String(e));
    }
  }

  onMount(() => {
    void loadAll();
  });

  async function persist() {
    try {
      overview = await api.cmdSaveRoutine(JSON.stringify(routine));
    } catch (e) {
      appStore.addLog(String(e));
    }
  }

  function mutate(fn: () => void) {
    fn();
    void persist();
  }

  function addScript() {
    mutate(() => {
      const idx = selected + 1;
      routine.itens.splice(idx, 0, {
        tipo: 'script',
        script: scripts[0] ?? 'principal',
        vezes: 1,
      });
      selected = idx;
    });
  }

  function addWait() {
    mutate(() => {
      const idx = selected + 1;
      routine.itens.splice(idx, 0, {
        tipo: 'esperar',
        segundos: 30,
        durante: [],
      });
      selected = idx;
    });
  }

  function addWaitButton() {
    mutate(() => {
      const idx = selected + 1;
      routine.itens.splice(idx, 0, {
        tipo: 'esperar_botao',
        botao: buttons[0] ?? 'Jogar',
        timeout: 60,
      });
      selected = idx;
    });
  }

  function duplicateItem() {
    const current = routine.itens[selected];
    if (!current) return;
    mutate(() => {
      const copy = structuredClone($state.snapshot(current));
      routine.itens.splice(selected + 1, 0, copy);
      selected += 1;
    });
  }

  function moveItem(delta: number) {
    const next = selected + delta;
    const curItem = routine.itens[selected];
    const nextItem = routine.itens[next];
    if (!curItem || !nextItem) return;
    mutate(() => {
      routine.itens[selected] = nextItem;
      routine.itens[next] = curItem;
      selected = next;
    });
  }

  function removeItem() {
    if (selected < 0 || selected >= routine.itens.length) return;
    mutate(() => {
      routine.itens.splice(selected, 1);
      if (selected >= routine.itens.length) selected = routine.itens.length - 1;
    });
  }

  async function startRoutine() {
    try {
      await api.cmdStartRoutine();
    } catch (e) {
      appStore.addLog(String(e));
    }
  }
</script>

<div class="pg">
  <div class="cab">
    <h1>Rotinas</h1>
    <div class="dir">
      <button
        class="btn pri grande"
        type="button"
        disabled={!parado || routine.itens.length === 0}
        onclick={startRoutine}
      >
        <svg class="i" viewBox="0 0 16 16" aria-hidden="true">
          <path d="M4 2.5v11l9-5.5z" />
        </svg>
        Iniciar
      </button>
    </div>
  </div>

  <div class="ajustes">
    <span class="chip">
      Repetir
      <input
        class="campo peq"
        type="number"
        min="0"
        aria-label="Voltas"
        disabled={!parado}
        bind:value={routine.voltas}
        onchange={() => void persist()}
      />
      <span class="mudo">{routine.voltas === 0 ? '∞ voltas' : 'voltas'}</span>
    </span>
    <span class="chip">
      Pausa entre scripts
      <input
        class="campo peq"
        type="number"
        min="0"
        step="0.5"
        aria-label="Pausa entre scripts"
        disabled={!parado}
        bind:value={routine.pausa_entre_scripts}
        onchange={() => void persist()}
      />
      <span class="mudo">s</span>
    </span>
    <span class="chip">
      Pausa entre voltas
      <input
        class="campo peq"
        type="number"
        min="0"
        step="0.5"
        aria-label="Pausa entre voltas"
        disabled={!parado}
        bind:value={routine.pausa_volta}
        onchange={() => void persist()}
      />
      <span class="mudo">s</span>
    </span>
  </div>

  <div class="cartao tabela">
    <table>
      <thead>
        <tr>
          <th style="width:42px">#</th>
          <th>Ação</th>
          <th>Repetição / duração</th>
        </tr>
      </thead>
      <tbody>
        {#if routine.itens.length === 0}
          <tr>
            <td colspan="3" class="mudo">
              A rotina está vazia. Use os botões abaixo para adicionar scripts ou esperas.
            </td>
          </tr>
        {:else}
          {#each routine.itens as item, idx (idx)}
            <tr
              class:sel-linha={selected === idx}
              onclick={() => {
                selected = idx;
              }}
            >
              <td>{idx + 1}</td>
              <td>
                {#if item.tipo === 'script'}
                  <select
                    class="sel peq"
                    disabled={!parado}
                    value={item.script ?? ''}
                    onchange={(e) =>
                      mutate(() => {
                        item.script = e.currentTarget.value;
                      })}
                  >
                    {#each scripts as n (n)}
                      <option value={n}>{n}</option>
                    {/each}
                    {#if item.script && !scripts.includes(item.script)}
                      <option value={item.script}>{item.script}</option>
                    {/if}
                  </select>
                {:else if item.tipo === 'esperar'}
                  <b>espera</b>
                {:else}
                  <b>espera o botão [{item.botao ?? '?'}]</b>
                {/if}
              </td>
              <td>
                {#if item.tipo === 'script'}
                  <span class="quando">
                    <input
                      class="campo peq"
                      type="number"
                      min="1"
                      disabled={!parado}
                      value={item.vezes ?? 1}
                      onchange={(e) =>
                        mutate(() => {
                          item.vezes = Math.max(1, Number(e.currentTarget.value) || 1);
                        })}
                    />
                    ×
                  </span>
                {:else if item.tipo === 'esperar'}
                  <span class="quando">
                    <input
                      class="campo peq"
                      type="number"
                      min="1"
                      disabled={!parado}
                      value={item.segundos ?? 30}
                      onchange={(e) =>
                        mutate(() => {
                          item.segundos = Math.max(1, Number(e.currentTarget.value) || 1);
                        })}
                    />
                    s
                  </span>
                {:else}
                  <span class="quando">
                    <select
                      class="sel peq"
                      disabled={!parado}
                      value={item.botao ?? ''}
                      onchange={(e) =>
                        mutate(() => {
                          item.botao = e.currentTarget.value;
                        })}
                    >
                      {#each buttons as b (b)}
                        <option value={b}>{b}</option>
                      {/each}
                    </select>
                    até
                    <input
                      class="campo peq"
                      type="number"
                      min="1"
                      disabled={!parado}
                      value={item.timeout ?? 60}
                      onchange={(e) =>
                        mutate(() => {
                          item.timeout = Math.max(1, Number(e.currentTarget.value) || 1);
                        })}
                    />
                    s
                  </span>
                {/if}
              </td>
            </tr>
          {/each}
        {/if}
      </tbody>
    </table>
  </div>

  <div class="grupo-btn">
    <button class="btn" type="button" disabled={!parado} onclick={addScript}>Script</button>
    <button class="btn" type="button" disabled={!parado} onclick={addWait}>Espera</button>
    <button class="btn" type="button" disabled={!parado} onclick={addWaitButton}>
      Esperar botão
    </button>
    <button class="btn" type="button" disabled={!parado || selected < 0} onclick={duplicateItem}>
      Duplicar
    </button>
    <button
      class="btn"
      type="button"
      disabled={!parado || selected <= 0}
      onclick={() => moveItem(-1)}
    >
      ↑
    </button>
    <button
      class="btn"
      type="button"
      disabled={!parado || selected < 0 || selected >= routine.itens.length - 1}
      onclick={() => moveItem(1)}
    >
      ↓
    </button>
    <button class="btn perigo" type="button" disabled={!parado || selected < 0} onclick={removeItem}>
      Remover
    </button>
  </div>

  {#each overview.problemas as p (p)}
    <div class="alerta" role="alert">⚠ {p}</div>
  {/each}

  <div class="cartao col">
    <b>O que vai acontecer</b>
    {#if overview.previa.length === 0}
      <div class="mudo">Sem passos para simular.</div>
    {:else}
      <div class="previa">
        {#each overview.previa as [t, desc], i (`${i}:${desc}`)}
          <div>{fmtMmSs(t)} · {desc}</div>
        {/each}
      </div>
    {/if}
  </div>
</div>
