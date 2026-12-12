<script lang="ts">
  import type { Snippet } from 'svelte';

  let {
    open = $bindable(false),
    title,
    children,
    onclose,
  }: {
    open?: boolean;
    title: string;
    children: Snippet;
    onclose?: () => void;
  } = $props();

  let dlg = $state<HTMLDialogElement | null>(null);

  $effect(() => {
    const el = dlg;
    if (!el) return;
    if (open && !el.open) {
      el.showModal();
    } else if (!open && el.open) {
      el.close();
    }
  });

  function handleClose() {
    open = false;
    onclose?.();
  }
</script>

<dialog bind:this={dlg} onclose={handleClose} aria-label={title}>
  <div class="row" style="justify-content: space-between; margin-bottom: 12px;">
    <h3 style="margin: 0;">{title}</h3>
    <button type="button" onclick={handleClose} aria-label="Fechar">✕</button>
  </div>
  {@render children()}
</dialog>
