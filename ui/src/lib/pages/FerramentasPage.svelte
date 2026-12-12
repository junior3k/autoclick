<script lang="ts">
  import { api } from '../api';
  import type { LabeledHit } from '../bindings';
  import Thumbnail from '../components/Thumbnail.svelte';
  import { appStore } from '../stores/app.svelte';

  let previewUrl = $state<string | null>(null);
  let cropX = $state(0);
  let cropY = $state(0);
  let cropW = $state(80);
  let cropH = $state(40);
  let saveName = $state('');
  let cropMsg = $state('');
  let visionHits = $state<LabeledHit[]>([]);
  let ocrWords = $state('Jogar, Continuar');
  let ocrHits = $state<LabeledHit[]>([]);
  let satNormal = $state(80);
  let satGray = $state(25);
  let satResult = $state('');

  async function captureScreen() {
    try {
      previewUrl = await api.cmdCaptureReferenceScreen(null);
      appStore.toast('Tela de referência capturada.', 'ok');
    } catch (e) {
      appStore.toast(String(e), 'err');
    }
  }

  async function analyzeCrop() {
    try {
      const res = await api.cmdAnalyzeAndSaveCrop(
        cropX,
        cropY,
        cropW,
        cropH,
        saveName.trim() ? saveName.trim() : null,
      );
      cropMsg = `Ocorrências: ${res.occurrences} · Confiança: ${((res.confidence ?? 0) * 100).toFixed(0)}%${
        res.saved_path ? ` · Salvo em ${res.saved_path}` : ''
      }`;
      if (res.warnings.length > 0) {
        cropMsg += ` · Avisos: ${res.warnings.join('; ')}`;
      }
    } catch (e) {
      appStore.toast(String(e), 'err');
    }
  }

  async function testVision() {
    try {
      visionHits = await api.cmdTestVisionOnReference(0.8);
      appStore.toast(`${visionHits.length} botão(ões) encontrado(s).`, 'info');
    } catch (e) {
      appStore.toast(String(e), 'err');
    }
  }

  async function testOcr() {
    try {
      ocrHits = await api.cmdTestOcrOnReference(ocrWords);
      appStore.toast(`${ocrHits.length} texto(s) encontrado(s).`, 'info');
    } catch (e) {
      appStore.toast(String(e), 'err');
    }
  }

  async function calcSaturation() {
    const res = await api.cmdCalibrateSaturation(satNormal, satGray, null, null);
    satResult =
      res.limit !== null
        ? `Queda recomendada: ${res.limit.toFixed(2)}`
        : res.warnings.join('; ');
  }
</script>

<div class="grid-2">
  <div class="card">
    <h2>Captura de referência</h2>
    <div class="row" style="margin-bottom: 12px;">
      <button type="button" class="primary" onclick={captureScreen}>Capturar tela</button>
      <button type="button" onclick={testVision}>Testar visão</button>
    </div>
    <Thumbnail src={previewUrl} alt="Captura de referência" maxHeight={180} />
    {#if visionHits.length > 0}
      <div style="margin-top: 10px;">
        {#each visionHits as hit, i (i)}
          <div class="badge ok" style="margin-right: 6px;">
            {hit.label} ({((hit.score ?? 0) * 100).toFixed(0)}%)
          </div>
        {/each}
      </div>
    {/if}
  </div>

  <div class="card">
    <h2>Recorte e análise</h2>
    <div class="grid-2" style="margin-bottom: 10px;">
      <div class="field"><label for="cx">X</label><input id="cx" type="number" bind:value={cropX} /></div>
      <div class="field"><label for="cy">Y</label><input id="cy" type="number" bind:value={cropY} /></div>
      <div class="field"><label for="cw">Largura</label><input id="cw" type="number" bind:value={cropW} /></div>
      <div class="field"><label for="ch">Altura</label><input id="ch" type="number" bind:value={cropH} /></div>
    </div>
    <div class="row" style="margin-bottom: 8px;">
      <input type="text" bind:value={saveName} placeholder="Salvar como botão (opcional)" />
      <button type="button" onclick={analyzeCrop}>Analisar recorte</button>
    </div>
    {#if cropMsg}
      <p class="muted">{cropMsg}</p>
    {/if}
  </div>

  <div class="card">
    <h2>Teste de OCR (Windows)</h2>
    <div class="row" style="margin-bottom: 8px;">
      <input type="text" bind:value={ocrWords} style="flex: 1;" />
      <button type="button" onclick={testOcr}>Ler texto</button>
    </div>
    {#each ocrHits as h, i (i)}
      <div class="badge ok" style="margin-right: 6px;">{h.label} ({h.x}, {h.y})</div>
    {/each}
  </div>

  <div class="card">
    <h2>Calibrar confirmação por cinza</h2>
    <div class="row" style="margin-bottom: 8px;">
      <label class="field">
        <span>Normal</span>
        <input type="number" bind:value={satNormal} style="width: 90px;" />
      </label>
      <label class="field">
        <span>Cinza</span>
        <input type="number" bind:value={satGray} style="width: 90px;" />
      </label>
      <button type="button" onclick={calcSaturation}>Calcular</button>
    </div>
    {#if satResult}
      <p class="muted">{satResult}</p>
    {/if}
  </div>
</div>
