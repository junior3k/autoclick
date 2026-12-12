<script lang="ts">
  import { appStore } from '../stores/app.svelte';

  let dialogEl = $state<HTMLDialogElement | null>(null);

  const lines = $derived(
    String(appStore.novidadesRaw ?? '')
      .split('\n')
      .map((l) => l.replace(/^\s*[-*•]\s*/, '').trim())
      .filter(Boolean),
  );

  $effect(() => {
    if (!dialogEl) return;
    if (appStore.novidadesRaw && !dialogEl.open) {
      dialogEl.showModal();
    } else if (!appStore.novidadesRaw && dialogEl.open) {
      dialogEl.close();
    }
  });

  function close() {
    appStore.novidadesRaw = null;
  }
</script>

<dialog
  bind:this={dialogEl}
  aria-label="Novidades"
  oncancel={(e) => {
    e.preventDefault();
    close();
  }}
>
  <h2>O que mudou na versão {appStore.version}</h2>
  {#if lines.length > 0}
    <ul>
      {#each lines as item (item)}
        <li>{item}</li>
      {/each}
    </ul>
  {:else}
    <p class="mudo">Sem notas para esta versão.</p>
  {/if}
  <div class="fim">
    <button class="btn pri" type="button" onclick={close}>Entendi</button>
  </div>
</dialog>
