<script lang="ts">
  import { api } from '../api';
  import { appStore } from '../stores/app.svelte';

  interface Props {
    scriptName: string | null;
    onclose: () => void;
    onsaved?: () => void;
  }

  interface EditorLine {
    i: number;
    t: number;
    tipo: string;
    resumo: string;
    bruto: Record<string, unknown>;
  }

  interface EditorView {
    script: string;
    cauda: number;
    linhas: EditorLine[];
    eventos: Record<string, unknown>[];
  }

  let { scriptName, onclose, onsaved }: Props = $props();
  let dialogEl = $state<HTMLDialogElement | null>(null);

  let loading = $state(false);
  let saving = $state(false);
  let aviso = $state('');
  let events = $state<Record<string, unknown>[]>([]);
  let lines = $state<EditorLine[]>([]);
  let cauda = $state(0);
  let savedSnapshot = $state('[]');
  let savedCauda = $state(0);

  let undoStack = $state<string[]>([]);
  let redoStack = $state<string[]>([]);
  let selected = $state<number[]>([]);
  let anchor = $state<number | null>(null);
  let lastSeenStepSignal = $state(appStore.editorStepSignal);
  let markerOpen = $state(false);
  let markerBotao = $state('');
  let markerTimeout = $state(10);
  let markerAte = $state<'aparecer' | 'sumir'>('aparecer');
  let markerEstourar = $state<'continuar' | 'pular_volta' | 'parar'>('continuar');

  const dirty = $derived(
    JSON.stringify(events) !== savedSnapshot || cauda !== savedCauda,
  );

  function fmtSec(s: number): string {
    return `${s.toFixed(2).replace('.', ',')} s`;
  }

  function applyView(view: EditorView) {
    lines = view.linhas;
    events = view.eventos;
    cauda = view.cauda;
    selected = selected.filter((idx) => idx >= 0 && idx < view.eventos.length);
  }

  async function loadScript(name: string) {
    loading = true;
    aviso = '';
    try {
      const raw = await api.cmdLoadEditorViewJson(name);
      const view = JSON.parse(raw) as EditorView;
      applyView(view);
      savedSnapshot = JSON.stringify(view.eventos);
      savedCauda = view.cauda;
      undoStack = [];
      redoStack = [];
      selected = view.eventos.length > 0 ? [0] : [];
      anchor = view.eventos.length > 0 ? 0 : null;
    } catch (e) {
      aviso = String(e);
    } finally {
      loading = false;
    }
  }

  $effect(() => {
    if (!dialogEl) return;
    if (scriptName && !dialogEl.open) {
      dialogEl.showModal();
      void loadScript(scriptName);
    } else if (!scriptName && dialogEl.open) {
      dialogEl.close();
      markerOpen = false;
    }
  });

  $effect(() => {
    const sig = appStore.editorStepSignal;
    if (sig > lastSeenStepSignal) {
      lastSeenStepSignal = sig;
      if (scriptName && events.length > 0) {
        void stepNext();
      }
    }
  });

  function pushUndo() {
    undoStack = [...undoStack.slice(-29), JSON.stringify(events)];
    redoStack = [];
  }

  async function runOp(op: Record<string, unknown>) {
    try {
      pushUndo();
      const raw = await api.cmdApplyEditorOpJson(JSON.stringify(events), JSON.stringify(op));
      const view = JSON.parse(raw) as EditorView;
      applyView(view);
      aviso = '';
    } catch (e) {
      aviso = String(e);
    }
  }

  function undo() {
    const prev = undoStack.at(-1);
    if (!prev) return;
    redoStack = [...redoStack, JSON.stringify(events)];
    undoStack = undoStack.slice(0, -1);
    const parsed = JSON.parse(prev) as Record<string, unknown>[];
    void runRawRebuild(parsed);
  }

  function redo() {
    const next = redoStack.at(-1);
    if (!next) return;
    undoStack = [...undoStack, JSON.stringify(events)];
    redoStack = redoStack.slice(0, -1);
    const parsed = JSON.parse(next) as Record<string, unknown>[];
    void runRawRebuild(parsed);
  }

  async function runRawRebuild(nextEvents: Record<string, unknown>[]) {
    const raw = await api.cmdApplyEditorOpJson(
      JSON.stringify(nextEvents),
      JSON.stringify({ op: 'noop' }),
    );
    const view = JSON.parse(raw) as EditorView;
    applyView(view);
  }

  function selectRow(idx: number, e: MouseEvent) {
    if (e.shiftKey && anchor !== null) {
      const a = Math.min(anchor, idx);
      const b = Math.max(anchor, idx);
      const range: number[] = [];
      for (let k = a; k <= b; k++) range.push(k);
      selected = range;
    } else if (e.ctrlKey || e.metaKey) {
      if (selected.includes(idx)) {
        selected = selected.filter((x) => x !== idx);
      } else {
        selected = [...selected, idx].sort((x, y) => x - y);
      }
      anchor = idx;
    } else {
      selected = [idx];
      anchor = idx;
    }
  }

  async function save() {
    if (!scriptName || !dirty) return true;
    saving = true;
    try {
      await api.cmdSaveEditorEvents(scriptName, JSON.stringify(events), cauda);
      savedSnapshot = JSON.stringify(events);
      savedCauda = cauda;
      aviso = '';
      appStore.addLog(`Gravação "${scriptName}" salva.`);
      onsaved?.();
      return true;
    } catch (e) {
      aviso = `Não consegui salvar: ${String(e)}`;
      return false;
    } finally {
      saving = false;
    }
  }

  async function playSelection() {
    if (selected.length === 0) return;
    const from = Math.min(...selected);
    const to = Math.max(...selected);
    try {
      await api.cmdPlayEditorSlice(JSON.stringify(events), from, to);
      aviso = `Reproduzindo eventos ${from + 1}–${to + 1}…`;
    } catch (e) {
      aviso = String(e);
    }
  }

  async function stepCurrent() {
    if (events.length === 0) return;
    const idx = selected[0] ?? 0;
    try {
      await api.cmdPlayEditorSlice(JSON.stringify(events), idx, idx);
      aviso = `Executando evento ${idx + 1} de ${events.length}…`;
    } catch (e) {
      aviso = String(e);
    }
  }

  async function stepNext() {
    if (events.length === 0) return;
    const idx = selected[0] ?? 0;
    try {
      await api.cmdPlayEditorSlice(JSON.stringify(events), idx, idx);
      const nextIdx = Math.min(events.length - 1, idx + 1);
      selected = [nextIdx];
      anchor = nextIdx;
      aviso = `Executando evento ${idx + 1} de ${events.length}…`;
    } catch (e) {
      aviso = String(e);
    }
  }

  async function insertMarker() {
    const first = selected[0] ?? 0;
    const botao = markerBotao.trim();
    if (!botao) {
      aviso = 'Informe o nome do botão para o marcador.';
      return;
    }
    await runOp({
      op: 'insert_marker',
      index: first,
      botao,
      timeout: Math.max(0.5, Number(markerTimeout) || 10),
      ate: markerAte,
      ao_estourar: markerEstourar,
    });
    markerOpen = false;
  }

  async function computeInverse() {
    const first = selected[0];
    if (first === undefined) return;
    try {
      const res = await api.cmdComputeInverse(JSON.stringify(events), first);
      events = JSON.parse(res.events_json) as Record<string, unknown>[];
      await runRawRebuild(events);
      aviso = res.message ?? 'Evento inverso calculado.';
    } catch (e) {
      aviso = String(e);
    }
  }

  async function closeModal() {
    if (dirty) {
      const ok = await appStore.askConfirm(
        'Descartar alterações?',
        'Você fez alterações nesta gravação que ainda não foram salvas.',
        { confirmLabel: 'Descartar', danger: true },
      );
      if (!ok) return;
    }
    onclose();
  }

  function handleKeydown(e: KeyboardEvent) {
    if (!scriptName) return;
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'z') {
      e.preventDefault();
      undo();
    } else if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'y') {
      e.preventDefault();
      redo();
    } else if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 's') {
      e.preventDefault();
      void save();
    } else if (e.key === 'Delete' && selected.length > 0) {
      e.preventDefault();
      void runOp({ op: 'delete', indices: selected });
    }
  }
</script>

<svelte:window onkeydown={handleKeydown} />

<dialog
  bind:this={dialogEl}
  class="ed"
  aria-label={scriptName ? `Editar ${scriptName}` : 'Editor de gravação'}
  oncancel={(e) => {
    e.preventDefault();
    void closeModal();
  }}
>
  <h2>Editar “{scriptName ?? ''}”</h2>
  <div class="mudo">
    Ctrl+Z desfaz · Ctrl+Y refaz · Ctrl+S salva · Shift/Ctrl marcam vários · Delete apaga
  </div>

  <div class="ed-barra">
    <button
      class="btn"
      type="button"
      disabled={selected.length === 0}
      onclick={() => runOp({ op: 'duplicate', indices: selected })}
    >
      Duplicar
    </button>
    <button
      class="btn"
      type="button"
      disabled={selected.length === 0}
      onclick={() => runOp({ op: 'delete', indices: selected })}
    >
      Apagar
    </button>
    <button
      class="btn"
      type="button"
      disabled={selected.length === 0}
      onclick={() => runOp({ op: 'trim_before', index: selected[0] })}
    >
      Cortar antes
    </button>
    <button
      class="btn"
      type="button"
      disabled={selected.length === 0}
      onclick={() => runOp({ op: 'trim_after', index: selected[0] })}
    >
      Cortar depois
    </button>
    <button
      class="btn"
      type="button"
      onclick={() => runOp({ op: 'shorten_waits', above: 1.5, to: 1.0 })}
    >
      Encurtar esperas
    </button>
    <button
      class="btn"
      type="button"
      disabled={selected.length === 0}
      onclick={computeInverse}
    >
      Inverso
    </button>
    <button
      class="btn"
      type="button"
      onclick={() => {
        markerOpen = !markerOpen;
      }}
    >
      Marcador…
    </button>
    <span class="ed-sep"></span>
    <button class="btn" type="button" disabled={undoStack.length === 0} onclick={undo}>
      Desfazer
    </button>
    <button class="btn" type="button" disabled={redoStack.length === 0} onclick={redo}>
      Refazer
    </button>
    <span class="ed-sep"></span>
    <button
      class="btn"
      type="button"
      disabled={selected.length === 0}
      onclick={playSelection}
    >
      Testar seleção
    </button>
  </div>

  <div class="ed-passo">
    <button
      class="btn"
      type="button"
      disabled={events.length === 0}
      onclick={() => void stepCurrent()}
    >
      Executar selecionado
    </button>
    <button
      class="btn pri"
      type="button"
      disabled={events.length === 0}
      onclick={() => void stepNext()}
    >
      Próximo ({String(appStore.config.atalho_passo ?? 'F6')})
    </button>
  </div>

  {#if markerOpen}
    <div class="ed-barra" style="margin-top:6px">
      <input
        class="campo"
        type="text"
        placeholder="Nome do botão…"
        bind:value={markerBotao}
      />
      <select class="sel" bind:value={markerAte}>
        <option value="aparecer">Até aparecer</option>
        <option value="sumir">Até sumir</option>
      </select>
      <input
        class="campo"
        type="number"
        min="0.5"
        step="0.5"
        style="width:72px"
        bind:value={markerTimeout}
      />
      <span class="mudo">s</span>
      <select class="sel" bind:value={markerEstourar}>
        <option value="continuar">Se estourar: continuar</option>
        <option value="pular_volta">Se estourar: pular volta</option>
        <option value="parar">Se estourar: parar</option>
      </select>
      <button class="btn pri" type="button" onclick={() => void insertMarker()}>
        Inserir
      </button>
      <button class="btn leve" type="button" onclick={() => { markerOpen = false; }}>
        Cancelar
      </button>
    </div>
  {/if}

  <div class="ed-tabela">
    {#if loading}
      <p class="mudo" style="padding:12px">Carregando eventos…</p>
    {:else if lines.length === 0}
      <p class="mudo" style="padding:12px">Este script ainda não possui eventos.</p>
    {:else}
      <table>
        <thead>
          <tr>
            <th>#</th>
            <th class="num">Tempo</th>
            <th class="num">Espera</th>
            <th>Ação</th>
          </tr>
        </thead>
        <tbody>
          {#each lines as row, idx (row.i)}
            {@const prevT = idx > 0 ? (lines[idx - 1]?.t ?? 0) : 0}
            {@const wait = Math.max(0, row.t - prevT)}
            <tr
              class:atual={selected.includes(idx)}
              class:marcador={row.tipo === 'aguardar_marcador'}
              class:tecla={row.tipo === 'tecla'}
              class:longa={wait > 2.5}
              onclick={(e) => selectRow(idx, e)}
            >
              <td>{idx + 1}</td>
              <td class="num">{fmtSec(row.t)}</td>
              <td class="num espera">{fmtSec(wait)}</td>
              <td>{row.resumo}</td>
            </tr>
          {/each}
        </tbody>
      </table>
    {/if}
  </div>

  <div class="ed-aviso">{aviso}</div>

  <div class="ed-fim">
    <div class="ed-rodape mudo">
      {events.length} evento{events.length === 1 ? '' : 's'} · {selected.length} selecionado{selected.length === 1 ? '' : 's'}
      {#if dirty}
        · <strong>Alterações não salvas</strong>
      {/if}
    </div>
    <button class="btn" type="button" onclick={() => void closeModal()}>Fechar</button>
    <button class="btn pri" type="button" disabled={!dirty || saving} onclick={() => void save()}>
      {saving ? 'Salvando…' : 'Salvar'}
    </button>
  </div>
</dialog>
