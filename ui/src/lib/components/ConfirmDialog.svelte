<script lang="ts">
  import { appStore } from '../stores/app.svelte';

  let dlg = $state<HTMLDialogElement | null>(null);

  $effect(() => {
    const el = dlg;
    if (!el) return;
    if (appStore.confirm.open && !el.open) {
      el.showModal();
    } else if (!appStore.confirm.open && el.open) {
      el.close();
    }
  });
</script>

<dialog
  bind:this={dlg}
  oncancel={(e) => {
    e.preventDefault();
    appStore.resolveConfirm(false);
  }}
  aria-label={appStore.confirm.title}
>
  <h3 style="margin-top: 0;">{appStore.confirm.title}</h3>
  <p class="muted" style="margin-bottom: 16px;">{appStore.confirm.body}</p>
  <div class="row" style="justify-content: flex-end;">
    <button type="button" onclick={() => appStore.resolveConfirm(false)}>Cancelar</button>
    <button
      type="button"
      class={appStore.confirm.danger ? 'danger' : 'primary'}
      onclick={() => appStore.resolveConfirm(true)}
    >
      {appStore.confirm.confirmLabel}
    </button>
  </div>
</dialog>
