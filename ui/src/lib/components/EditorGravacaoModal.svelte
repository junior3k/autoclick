<script lang="ts">
  import Modal from './Modal.svelte';
  import { api } from '../api';
  import { appStore } from '../stores/app.svelte';

  let {
    open = $bindable(false),
    scriptName,
    onsaved,
  }: {
    open?: boolean;
    scriptName: string;
    onsaved?: () => void;
  } = $props();

  interface EditorRow {
    i: number;
    t: number;
    tipo: string;
    resumo: string;
  }

  let rows = $state<EditorRow[]>([]);
  let events = $state<Record<string, unknown>[]>([]);
  let selected = $state<Set<number>>(new Set());
  let cauda = $state(0);
  let busy = $state(false);
  let waitAbove = $state(2.0);
  let waitTo = $state(1.0);

  $effect(() => {
    if (open && scriptName) {
      void loadView();
    }
  });

  function applyViewJson(raw: string) {
    const data = JSON.parse(raw) as {
      linhas?: EditorRow[];
      eventos?: Record<string, unknown>[];
      cauda?: number;
    };
    rows = data.linhas ?? [];
    events = data.eventos ?? [];
    cauda = Number(data.cauda ?? 0);
    selected = new Set();
  }

  async function loadView() {
    busy = true;
    try {
      const raw = await api.cmdLoadEditorViewJson(scriptName);
      applyViewJson(raw);
    } catch (e) {
      appStore.toast(String(e), 'err');
    } finally {
      busy = false;
    }
  }

  async function runOp(op: Record<string, unknown>) {
    busy = true;
    try {
      const raw = await api.cmdApplyEditorOpJson(JSON.stringify(events), JSON.stringify(op));
      applyViewJson(raw);
    } catch (e) {
      appStore.toast(String(e), 'err');
    } finally {
      busy = false;
    }
  }

  async function save() {
    busy = true;
    try {
      await api.cmdSaveEditorEvents(scriptName, JSON.stringify(events), cauda);
      appStore.toast('Gravação salva.', 'ok');
      open = false;
      onsaved?.();
    } catch (e) {
      appStore.toast(String(e), 'err');
    } finally {
      busy = false;
    }
  }

  function toggleRow(i: number) {
    const next = new Set(selected);
    if (next.has(i)) next.delete(i);
    else next.add(i);
    selected = next;
  }
</script>

<Modal bind:open title="Editor de gravação — {scriptName}">
  <div style="display: flex; flex-direction: column; gap: 12px;">
    <div class="row">
      <button
        type="button"
        disabled={busy || selected.size === 0}
        onclick={() => runOp({ op: 'delete', indices: [...selected] })}
      >
        Apagar selecionados ({selected.size})
      </button>
      <button
        type="button"
        disabled={busy || selected.size === 0}
        onclick={() => runOp({ op: 'duplicate', indices: [...selected] })}
      >
        Duplicar
      </button>
      <label class="row" style="gap: 4px;">
        <span class="muted">Encurtar esperas &gt;</span>
        <input type="number" step="0.5" bind:value={waitAbove} style="width: 68px;" />
        <span class="muted">para</span>
        <input type="number" step="0.5" bind:value={waitTo} style="width: 68px;" />
        <button
          type="button"
          disabled={busy}
          onclick={() => runOp({ op: 'shorten_waits', above: waitAbove, to: waitTo })}
        >
          Aplicar
        </button>
      </label>
    </div>

    <div style="max-height: 290px; overflow-y: auto; border: 1px solid var(--border); border-radius: 8px;">
      <table>
        <thead>
          <tr>
            <th></th>
            <th>#</th>
            <th>Tempo (s)</th>
            <th>Tipo</th>
            <th>Resumo</th>
          </tr>
        </thead>
        <tbody>
          {#if rows.length === 0}
            <tr>
              <td colspan="5" class="muted">Nenhum evento neste script.</td>
            </tr>
          {:else}
            {#each rows as row (row.i)}
              <tr>
                <td>
                  <input
                    type="checkbox"
                    checked={selected.has(row.i)}
                    onchange={() => toggleRow(row.i)}
                  />
                </td>
                <td>{row.i + 1}</td>
                <td>{row.t.toFixed(2)}s</td>
                <td>{row.tipo}</td>
                <td>{row.resumo}</td>
              </tr>
            {/each}
          {/if}
        </tbody>
      </table>
    </div>

    <div class="row" style="justify-content: space-between;">
      <label class="row">
        <span class="muted">Cauda (s):</span>
        <input type="number" step="0.1" bind:value={cauda} style="width: 80px;" />
      </label>
      <div class="row">
        <button
          type="button"
          disabled={busy || events.length === 0}
          onclick={() => api.cmdPlayEditorSlice(JSON.stringify(events), 0, events.length - 1)}
        >
          Testar trecho
        </button>
        <button type="button" class="primary" disabled={busy} onclick={save}>
          Salvar alterações
        </button>
      </div>
    </div>
  </div>
</Modal>
