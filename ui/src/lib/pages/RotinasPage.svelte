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
    ate?: string;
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
  let overview = $state<RoutineOverviewDto>({ rotina_json: '{}', problemas: [], previa: [] });
  let selected = $state(-1);
  let menuRow = $state<number | null>(null);
  let durRow = $state<number | null>(null);

  const parado = $derived(!appStore.runStatus.running);

  function fmtMmSs(t: number | null): string {
    if (t == null) return '··:··';
    const sec = Math.max(0, Math.floor(t));
    const m = Math.floor(sec / 60);
    const s = sec % 60;
    return `${String(m).padStart(2, '0')}:${String(s).padStart(2, '0')}`;
  }

  function fmtTempo(seg: number): string {
    if (seg < 60) return `${seg} s`;
    const m = Math.floor(seg / 60);
    const s = seg % 60;
    return s ? `${m} min ${s} s` : `${m} min`;
  }

  function resumoDurante(lista: string[] | undefined): string {
    if (!lista || lista.length === 0) return 'nenhum';
    return lista.length <= 2 ? lista.join(', ') : `${lista.length} scripts`;
  }

  const previaResumo = $derived.by(() => {
    const linhas = overview.previa;
    const marcas = linhas
      .map(([, x], i) => (x.startsWith('— volta') ? i : -1))
      .filter((i) => i >= 0);
    if (marcas.length < 2) {
      return { linhas, resumo: null as string | null };
    }
    const t0 = linhas[marcas[0]!]?.[0] ?? 0;
    const t1 = linhas[marcas[1]!]?.[0] ?? 0;
    const periodo = Math.max(0, Math.round(t1 - t0));
    const v = routine.voltas ?? 0;
    const resumo =
      v === 0
        ? `Depois repete a cada ${fmtTempo(periodo)}, sem parar.`
        : `Repete ${v} ${v === 1 ? 'vez' : 'vezes'} no total, a cada ${fmtTempo(periodo)}.`;
    return { linhas: linhas.slice(0, marcas[1]!), resumo };
  });

  async function loadAll() {
    try {
      const [ov, sc] = await Promise.all([
        api.cmdGetRoutineOverview(),
        api.cmdListScripts(),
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
      if (routine.itens.length > 0 && selected < 0) selected = 0;
    } catch (e) {
      appStore.addLog(String(e));
    }
  }

  onMount(() => {
    void loadAll();
  });

  $effect(() => {
    const seq = appStore.lastFinishedSeq;
    if (seq > 0) {
      void api
        .cmdListScripts()
        .then((sc) => {
          scripts = sc.map((s) => s.nome);
        })
        .catch(() => {});
    }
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
        segundos: 60,
        durante: [],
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

  function removeItemAt(idx: number) {
    menuRow = null;
    mutate(() => {
      routine.itens.splice(idx, 1);
      selected = Math.min(selected, routine.itens.length - 1);
    });
  }

  function toggleDurante(idx: number, scriptName: string, checked: boolean) {
    const item = routine.itens[idx];
    if (!item) return;
    mutate(() => {
      const set = new Set(item.durante ?? []);
      if (checked) set.add(scriptName);
      else set.delete(scriptName);
      item.durante = [...set];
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

<svelte:window
  onclick={() => {
    menuRow = null;
    durRow = null;
  }}
  onkeydown={(e) => {
    if (e.key === 'Escape' && (menuRow !== null || durRow !== null)) {
      menuRow = null;
      durRow = null;
    }
  }}
/>

<div class="pg">
  <div class="cab">
    <h1>Rotinas</h1>
    <div class="dir">
      <button
        class="btn pri grande"
        type="button"
        disabled={!parado || overview.problemas.length > 0 || routine.itens.length === 0}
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
    <label class="mudo" for="rot-voltas">Repetir</label>
    <input
      id="rot-voltas"
      class="campo"
      type="number"
      min="0"
      aria-label="Voltas (0 = infinito)"
      disabled={!parado}
      bind:value={routine.voltas}
      onchange={() => void persist()}
    />
    <b>{routine.voltas === 0 ? '∞ voltas' : routine.voltas === 1 ? 'volta' : 'voltas'}</b>

    <label class="mudo" for="rot-pausa" style="margin-left:12px">Pausa entre scripts</label>
    <input
      id="rot-pausa"
      class="campo"
      type="number"
      min="0"
      step="0.5"
      aria-label="Pausa entre scripts em segundos"
      disabled={!parado}
      bind:value={routine.pausa_entre_scripts}
      onchange={() => void persist()}
    />
    <b>s</b>
  </div>

  <div class="cartao tabela">
    {#if routine.itens.length === 0}
      <div class="vazio">Rotina vazia. Adicione um script ou uma espera.</div>
    {:else}
      <table>
        <thead>
          <tr>
            <th>#</th>
            <th>Ação</th>
            <th>Repetição / duração</th>
            <th></th>
          </tr>
        </thead>
        <tbody>
          {#each routine.itens as item, idx (idx)}
            <tr
              class:sel-linha={selected === idx}
              onclick={() => {
                if (selected !== idx) selected = idx;
              }}
            >
              <td>{idx + 1}</td>
              <td>
                {#if item.tipo === 'script'}
                  <select
                    class="sel peq"
                    aria-label={`Script do item ${idx + 1}`}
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
                      aria-label={`Vezes do item ${idx + 1}`}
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
                      aria-label={`Segundos do item ${idx + 1}`}
                      disabled={!parado}
                      value={item.segundos ?? 60}
                      onchange={(e) =>
                        mutate(() => {
                          item.segundos = Math.max(1, Number(e.currentTarget.value) || 60);
                        })}
                    />
                    s
                    <span class="mudo">durante:</span>
                    <span
                      class="dur"
                      role="presentation"
                      onclick={(e) => e.stopPropagation()}
                    >
                      <button
                        class="btn peq"
                        type="button"
                        aria-haspopup="true"
                        aria-expanded={durRow === idx}
                        aria-label={`Scripts durante a espera do item ${idx + 1}`}
                        disabled={!parado}
                        onclick={() => {
                          durRow = durRow === idx ? null : idx;
                          menuRow = null;
                          selected = idx;
                        }}
                      >
                        {resumoDurante(item.durante)} ▾
                      </button>
                      {#if durRow === idx}
                        <div class="menu dur-menu" role="group" aria-label="Scripts durante a espera">
                          {#if scripts.length === 0}
                            <div class="mudo" style="padding:8px 12px">Nenhum script ainda.</div>
                          {:else}
                            {#each scripts as n (n)}
                              <label class="dur-item">
                                <input
                                  type="checkbox"
                                  checked={(item.durante ?? []).includes(n)}
                                  disabled={!parado}
                                  onchange={(e) =>
                                    toggleDurante(idx, n, e.currentTarget.checked)}
                                />
                                {n}
                              </label>
                            {/each}
                          {/if}
                        </div>
                      {/if}
                    </span>
                  </span>
                {:else}
                  <span class="mudo">
                    até {item.timeout ?? 60} s · {item.ate === 'sumir' ? 'sumir' : 'aparecer'}
                  </span>
                {/if}
              </td>
              <td style="text-align:right;position:relative">
                <button
                  class="btn leve"
                  type="button"
                  aria-label={`Mais ações do item ${idx + 1}`}
                  aria-expanded={menuRow === idx}
                  disabled={!parado}
                  onclick={(e) => {
                    e.stopPropagation();
                    menuRow = menuRow === idx ? null : idx;
                    durRow = null;
                    selected = idx;
                  }}
                >
                  <svg class="i" viewBox="0 0 16 16" aria-hidden="true">
                    <path
                      d="M3 6.5a1.5 1.5 0 1 1 0 3 1.5 1.5 0 0 1 0-3zm5 0a1.5 1.5 0 1 1 0 3 1.5 1.5 0 0 1 0-3zm5 0a1.5 1.5 0 1 1 0 3 1.5 1.5 0 0 1 0-3z"
                    />
                  </svg>
                </button>
                {#if menuRow === idx}
                  <div
                    class="menu"
                    role="menu"
                    tabindex="-1"
                    onclick={(e) => e.stopPropagation()}
                    onkeydown={(e) => {
                      if (e.key === 'Escape') menuRow = null;
                    }}
                  >
                    <button
                      type="button"
                      role="menuitem"
                      class="risco"
                      onclick={() => removeItemAt(idx)}
                    >
                      Remover item
                    </button>
                  </div>
                {/if}
              </td>
            </tr>
          {/each}
        </tbody>
      </table>
    {/if}
  </div>

  <div class="grupo-btn">
    <button class="btn" type="button" disabled={!parado || scripts.length === 0} onclick={addScript}>
      Script
    </button>
    <button class="btn" type="button" disabled={!parado} onclick={addWait}>Espera</button>
    <button class="btn" type="button" disabled={!parado || selected < 0} onclick={duplicateItem}>
      Duplicar
    </button>
    <button
      class="btn"
      type="button"
      aria-label="Mover para cima"
      disabled={!parado || selected <= 0}
      onclick={() => moveItem(-1)}
    >
      ↑
    </button>
    <button
      class="btn"
      type="button"
      aria-label="Mover para baixo"
      disabled={!parado || selected < 0 || selected >= routine.itens.length - 1}
      onclick={() => moveItem(1)}
    >
      ↓
    </button>
  </div>

  <div class="cartao col">
    <b>O que vai acontecer</b>
    {#if previaResumo.linhas.length === 0}
      <div class="mudo">Nada a mostrar ainda.</div>
    {:else}
      <div class="previa">
        {#each previaResumo.linhas as [t, desc], i (`${i}:${desc}`)}
          <div><span class="mudo">{fmtMmSs(t)}</span> {desc}</div>
        {/each}
        {#if previaResumo.resumo}
          <div class="resumo-previa">{previaResumo.resumo}</div>
        {/if}
      </div>
    {/if}
  </div>

  {#each overview.problemas as p (p)}
    <div class="alerta" role="alert">⚠ {p}</div>
  {/each}
</div>
