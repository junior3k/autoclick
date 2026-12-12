<script lang="ts">
  import Modal from './Modal.svelte';
  import { appStore } from '../stores/app.svelte';
</script>

<Modal bind:open={appStore.helpOpen} title="Ajuda rápida — Autoclick inteligente">
  <div style="display: flex; flex-direction: column; gap: 10px; line-height: 1.5;">
    <p>
      <strong>Gravar e Reproduzir:</strong> A gravação é 100% passiva (sem visão computacional em
      segundo plano) para não afetar o FPS do jogo. Na reprodução, ative <em>Detectar botões</em>
      para clicar automaticamente em pop-ups configurados.
    </p>
    <p>
      <strong>Rotinas:</strong> Encadeie múltiplos scripts, pausas e esperas por botão
      (<code>esperar_botao</code>) com prévia de linha do tempo.
    </p>
    <p>
      <strong>Automático:</strong> Detecta botões por imagem (visão com pool paralelo configurável em
      Configurações) ou por texto (OCR nativo do Windows).
    </p>
    <p>
      <strong>Parada de emergência:</strong> Pressione <strong>{appStore.stopKeyLabel}</strong> ou
      mova o cursor para o canto superior esquerdo da tela.
    </p>
  </div>
</Modal>
