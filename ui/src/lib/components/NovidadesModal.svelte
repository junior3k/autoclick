<script lang="ts">
  import Modal from './Modal.svelte';
  import { appStore } from '../stores/app.svelte';

  let open = $derived(appStore.novidadesRaw !== null);
  let parsed = $derived.by(() => {
    if (!appStore.novidadesRaw) return null;
    try {
      return JSON.parse(appStore.novidadesRaw) as { versao?: string; notas?: string };
    } catch {
      return null;
    }
  });
</script>

{#if parsed}
  <Modal
    open={open}
    title="Novidades da versão {parsed.versao ?? appStore.version}"
    onclose={() => (appStore.novidadesRaw = null)}
  >
    <p style="white-space: pre-wrap; line-height: 1.5;">{parsed.notas ?? ''}</p>
    <div class="row" style="justify-content: flex-end; margin-top: 14px;">
      <button type="button" class="primary" onclick={() => (appStore.novidadesRaw = null)}>
        Entendi
      </button>
    </div>
  </Modal>
{/if}
