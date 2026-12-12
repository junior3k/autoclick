<script lang="ts">
  import { appStore } from '../stores/app.svelte';

  let dialogEl = $state<HTMLDialogElement | null>(null);

  $effect(() => {
    if (!dialogEl) return;
    if (appStore.confirm.open && !dialogEl.open) {
      dialogEl.showModal();
    } else if (!appStore.confirm.open && dialogEl.open) {
      dialogEl.close();
    }
  });
</script>

<dialog
  bind:this={dialogEl}
  aria-label={appStore.confirm.title || 'Confirmação'}
  oncancel={(e) => {
    e.preventDefault();
    appStore.resolveConfirm(false);
  }}
>
  <h2>{appStore.confirm.title}</h2>
  <p>{appStore.confirm.body}</p>
  <div class="fim">
    <button
      class="btn"
      type="button"
      data-cancelar
      onclick={() => appStore.resolveConfirm(false)}
    >
      Cancelar
    </button>
    <button
      class="btn {appStore.confirm.danger ? 'perigo' : 'pri'}"
      type="button"
      data-ok
      onclick={() => appStore.resolveConfirm(true)}
    >
      {appStore.confirm.confirmLabel}
    </button>
  </div>
</dialog>
