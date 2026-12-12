<script lang="ts">
  interface Props {
    src: string | null | undefined;
    alt: string;
    grande?: boolean;
  }

  let { src, alt, grande = false }: Props = $props();
  let failed = $state(false);

  $effect(() => {
    void src;
    failed = false;
  });
</script>

<span class="bth" class:grande>
  {#if src && !failed}
    <img
      {src}
      {alt}
      onerror={() => {
        failed = true;
      }}
    />
  {:else}
    img
  {/if}
</span>
