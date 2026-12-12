<script lang="ts">
  interface Props {
    label: string;
    help?: string;
    value: string;
    defaultValue: string;
    conflict?: string;
    onchange: (next: string) => void;
  }

  let { label, help = '', value, defaultValue, conflict = '', onchange }: Props = $props();
  let capturing = $state(false);

  const SPECIAL_KEYS: Record<string, string> = {
    Escape: 'ESC',
    ' ': 'SPACE',
    Spacebar: 'SPACE',
    Enter: 'ENTER',
    Tab: 'TAB',
    Backspace: 'BACKSPACE',
    Delete: 'DELETE',
    Insert: 'INSERT',
    Home: 'HOME',
    End: 'END',
    PageUp: 'PAGEUP',
    PageDown: 'PAGEDOWN',
    ArrowUp: 'UP',
    ArrowDown: 'DOWN',
    ArrowLeft: 'LEFT',
    ArrowRight: 'RIGHT',
  };

  const parts = $derived(
    String(value || defaultValue)
      .split(/\+(?=.)/)
      .filter(Boolean),
  );

  function formatKeyEvent(e: KeyboardEvent): string | null {
    if (['Control', 'Shift', 'Alt', 'Meta'].includes(e.key)) {
      return null;
    }
    const combo: string[] = [];
    if (e.ctrlKey) combo.push('Ctrl');
    if (e.altKey) combo.push('Alt');
    if (e.shiftKey) combo.push('Shift');

    let keyName = SPECIAL_KEYS[e.key];
    if (!keyName) {
      keyName = e.key.length === 1 ? e.key.toUpperCase() : e.key.toUpperCase();
    }
    combo.push(keyName);
    return combo.join('+');
  }

  function handleKeydown(e: KeyboardEvent) {
    if (!capturing) return;
    e.preventDefault();
    e.stopPropagation();
    if (e.key === 'Escape') {
      capturing = false;
      return;
    }
    const combo = formatKeyEvent(e);
    if (combo) {
      capturing = false;
      onchange(combo);
    }
  }
</script>

<svelte:window onkeydown={handleKeydown} />

<div class="cp">
  <span>{label}</span>
  <div class="cp-ctl">
    <div class="unid">
      <span class="caps">
        {#if capturing}
          <kbd class="k seg">?</kbd>
        {:else}
          {#each parts as part, i (i)}
            {#if i > 0}
              <span class="mais">+</span>
            {/if}
            <kbd class="k">{part}</kbd>
          {/each}
        {/if}
      </span>
      <button
        class="btn"
        type="button"
        onclick={() => {
          capturing = !capturing;
        }}
      >
        {capturing ? 'Cancelar' : 'Mudar'}
      </button>
      <button
        class="btn leve"
        type="button"
        disabled={capturing || value === defaultValue}
        onclick={() => {
          capturing = false;
          onchange(defaultValue);
        }}
      >
        Padrão
      </button>
    </div>
    {#if capturing}
      <div class="aguarda">
        <i></i>Segure Ctrl, Alt ou Shift e aperte a tecla final. Esc cancela.
      </div>
    {/if}
  </div>
  {#if help || conflict}
    <div class="dica">
      {help}
      {#if conflict}
        <div class="erro-campo">⚠ {conflict}</div>
      {/if}
    </div>
  {/if}
</div>
