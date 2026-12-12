<script lang="ts">
  import { api } from '../api';
  import type { WindowInfo } from '../bindings';
  import { appStore } from '../stores/app.svelte';

  interface Props {
    open: boolean;
    onchoose: (title: string) => void;
    onclose: () => void;
  }

  let { open, onchoose, onclose }: Props = $props();
  let dialogEl = $state<HTMLDialogElement | null>(null);
  let windows = $state<WindowInfo[]>([]);
  let selectedIdx = $state(-1);
  let modo = $state<'programa' | 'titulo'>('programa');
  let loading = $state(false);

  const selected = $derived(windows[selectedIdx] ?? null);

  async function refresh() {
    loading = true;
    try {
      windows = await api.listOpenWindows();
      selectedIdx = windows.length > 0 ? 0 : -1;
    } catch (e) {
      appStore.addLog(String(e));
    } finally {
      loading = false;
    }
  }

  $effect(() => {
    if (!dialogEl) return;
    if (open && !dialogEl.open) {
      dialogEl.showModal();
      void refresh();
    } else if (!open && dialogEl.open) {
      dialogEl.close();
    }
  });

  function confirmChoice() {
    if (!selected) return;
    const val = modo === 'programa' ? `exe:${selected.exe}` : selected.title;
    onchoose(val);
    onclose();
  }
</script>

<dialog
  bind:this={dialogEl}
  class="esc-janela"
  aria-label="Escolher a janela"
  oncancel={(e) => {
    e.preventDefault();
    onclose();
  }}
>
  <h2>Escolher a janela</h2>
  <p>Mostra as janelas abertas agora. Clique na do programa ou jogo e confirme.</p>

  {#if loading}
    <p class="mudo">Procurando janelas…</p>
  {:else if windows.length === 0}
    <p class="mudo">Nenhuma janela encontrada. Abra o programa e tente de novo.</p>
  {:else}
    <div class="esc-lista" role="listbox">
      {#each windows as w, i (`${w.exe}:${w.title}`)}
        <button
          type="button"
          role="option"
          aria-selected={i === selectedIdx}
          class="esc-item"
          class:on={i === selectedIdx}
          onclick={() => {
            selectedIdx = i;
          }}
          ondblclick={() => {
            selectedIdx = i;
            confirmChoice();
          }}
        >
          <b>{w.exe}</b>
          <span>{w.title}</span>
          {#if i === 0}
            <em>ativa</em>
          {/if}
        </button>
      {/each}
    </div>
  {/if}

  <div class="ajuda"><b>Como reconhecer a janela</b></div>
  <div class="seg" role="radiogroup" style="margin:6px 0">
    <button
      type="button"
      class:on={modo === 'programa'}
      role="radio"
      aria-checked={modo === 'programa'}
      disabled={!selected}
      onclick={() => {
        modo = 'programa';
      }}
    >
      {selected ? `Pelo programa (${selected.exe})` : 'Pelo programa'}
    </button>
    <button
      type="button"
      class:on={modo === 'titulo'}
      role="radio"
      aria-checked={modo === 'titulo'}
      disabled={!selected}
      onclick={() => {
        modo = 'titulo';
      }}
    >
      Pelo título
    </button>
  </div>
  <p class="mudo esc-dica">
    {modo === 'programa'
      ? 'Acha a janela mesmo se o título mudar (navegador, documento, aba).'
      : 'Usa o título que aparece agora; se ele mudar, a janela deixa de ser achada.'}
  </p>

  <div class="fim">
    <button class="btn" type="button" onclick={onclose}>Cancelar</button>
    <button
      class="btn pri"
      type="button"
      disabled={!selected}
      onclick={confirmChoice}
    >
      Usar esta janela
    </button>
  </div>
</dialog>
