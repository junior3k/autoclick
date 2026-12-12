<script lang="ts">
  let {
    src,
    alt = 'Prévia',
    maxHeight = 140,
  }: {
    src: string | null;
    alt?: string;
    maxHeight?: number;
  } = $props();

  let failed = $state(false);

  $effect(() => {
    void src;
    failed = false;
  });
</script>

{#if src && !failed}
  <img
    {src}
    {alt}
    style="max-height: {maxHeight}px; max-width: 100%; border-radius: 6px; border: 1px solid var(--border);"
    onerror={() => (failed = true)}
  />
{:else}
  <div class="thumb-empty muted">Sem imagem</div>
{/if}

<style>
  .thumb-empty {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    padding: 12px 16px;
    border-radius: 6px;
    border: 1px dashed var(--border);
    font-size: 12px;
  }
</style>
