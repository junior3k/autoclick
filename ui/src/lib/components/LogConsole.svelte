<script lang="ts">
  import { appStore } from '../stores/app.svelte';
</script>

<div class="card">
  <div class="row" style="justify-content: space-between; margin-bottom: 8px;">
    <h3 style="margin: 0;">Registro ao vivo</h3>
    <button type="button" onclick={() => (appStore.logs = [])}>Limpar</button>
  </div>
  <div class="console" role="log" aria-live="polite">
    {#if appStore.logs.length === 0}
      <span class="muted">Nenhuma mensagem ainda.</span>
    {:else}
      {#each appStore.logs as line, idx (idx)}
        <div class="log-line">{line}</div>
      {/each}
    {/if}
  </div>
</div>

<style>
  .console {
    background: var(--bg-input);
    border: 1px solid var(--border);
    border-radius: 8px;
    padding: 10px;
    max-height: 180px;
    overflow-y: auto;
    font-family: Consolas, monospace;
    font-size: 12px;
  }
  .log-line {
    white-space: pre-wrap;
    line-height: 1.45;
  }
</style>
