<script lang="ts">
  let {
    value = $bindable(''),
    label,
    onchange,
  }: {
    value?: string;
    label: string;
    onchange?: (next: string) => void;
  } = $props();

  let listening = $state(false);
  const inputId = $derived(`hk-${label.toLowerCase().replace(/[^a-z0-9]+/g, '-')}`);

  function handleKeyDown(e: KeyboardEvent) {
    if (!listening) return;
    e.preventDefault();
    e.stopPropagation();
    if (e.key === 'Escape') {
      listening = false;
      return;
    }
    if (['Control', 'Shift', 'Alt', 'Meta'].includes(e.key)) {
      return;
    }
    const parts: string[] = [];
    if (e.ctrlKey) parts.push('Ctrl');
    if (e.altKey) parts.push('Alt');
    if (e.shiftKey) parts.push('Shift');
    const keyName = e.key.length === 1 ? e.key.toUpperCase() : e.key;
    parts.push(keyName);
    value = parts.join('+');
    listening = false;
    onchange?.(value);
  }
</script>

<div class="field">
  <label for={inputId}>{label}</label>
  <div class="row">
    <input
      id={inputId}
      type="text"
      bind:value
      readonly={listening}
      placeholder="Ex: F9"
      onkeydown={handleKeyDown}
      onchange={() => onchange?.(value)}
      style="width: 140px;"
    />
    <button
      type="button"
      class={listening ? 'primary' : ''}
      onclick={() => (listening = !listening)}
    >
      {listening ? 'Pressione a tecla...' : 'Capturar'}
    </button>
  </div>
</div>
