<script lang="ts">
  import { appStore } from '../stores/app.svelte';

  let dialogEl = $state<HTMLDialogElement | null>(null);
  let inputEl = $state<HTMLInputElement | null>(null);
  let value = $state('');

  $effect(() => {
    if (!dialogEl) return;
    if (appStore.prompt.open && !dialogEl.open) {
      value = appStore.prompt.initialValue;
      dialogEl.showModal();
      queueMicrotask(() => inputEl?.select());
    } else if (!appStore.prompt.open && dialogEl.open) {
      dialogEl.close();
    }
  });

  function submit() {
    const trimmed = value.trim();
    if (!trimmed) return;
    appStore.resolvePrompt(trimmed);
  }
</script>

<dialog
  bind:this={dialogEl}
  aria-label={appStore.prompt.title || 'Entrada'}
  oncancel={(e) => {
    e.preventDefault();
    appStore.resolvePrompt(null);
  }}
>
  <h2>{appStore.prompt.title}</h2>
  <p>{appStore.prompt.body}</p>
  <input
    bind:this={inputEl}
    bind:value
    class="campo"
    maxlength="120"
    placeholder={appStore.prompt.placeholder}
    aria-label={appStore.prompt.title || 'Nome'}
    onkeydown={(e) => {
      if (e.key === 'Enter') {
        e.preventDefault();
        submit();
      }
    }}
  />
  <div class="fim">
    <button
      class="btn"
      type="button"
      data-cancelar
      onclick={() => appStore.resolvePrompt(null)}
    >
      Cancelar
    </button>
    <button class="btn pri" type="button" data-ok onclick={submit}>
      {appStore.prompt.okLabel}
    </button>
  </div>
</dialog>
