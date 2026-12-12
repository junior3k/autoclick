<script lang="ts">
  import { appStore } from '../stores/app.svelte';
</script>

{#if appStore.toasts.length > 0}
  <div class="toast-stack" role="status" aria-live="polite">
    {#each appStore.toasts as t (t.id)}
      <div class="toast {t.kind}">
        <span>{t.text}</span>
        <button type="button" onclick={() => appStore.dismissToast(t.id)} aria-label="Fechar aviso">
          ✕
        </button>
      </div>
    {/each}
  </div>
{/if}

<style>
  .toast-stack {
    position: fixed;
    right: 16px;
    bottom: 16px;
    display: flex;
    flex-direction: column;
    gap: 8px;
    z-index: 1000;
  }
  .toast {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    min-width: 240px;
    max-width: 380px;
    padding: 10px 12px;
    border-radius: 8px;
    background: var(--bg-card);
    border: 1px solid var(--border);
    box-shadow: 0 8px 24px rgba(0, 0, 0, 0.45);
  }
  .toast.ok {
    border-color: var(--accent);
  }
  .toast.warn {
    border-color: var(--warn);
  }
  .toast.err {
    border-color: var(--danger);
  }
  .toast button {
    padding: 2px 6px;
    font-size: 11px;
  }
</style>
