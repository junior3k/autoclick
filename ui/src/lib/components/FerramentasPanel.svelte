<script lang="ts">
  import { onMount } from 'svelte';
  import { api, isTauri } from '../api';
  import type { LabeledHit } from '../bindings';
  import { appStore } from '../stores/app.svelte';

  let refUrl = $state<string | null>(null);
  let busy = $state(false);
  let aviso = $state('');

  let cropName = $state('novo_botao');
  let cropX = $state(100);
  let cropY = $state(100);
  let cropW = $state(80);
  let cropH = $state(40);
  let cropResult = $state<string | null>(null);

  let dragButton = $state('');
  let dragX = $state(300);
  let dragY = $state(200);
  let dragResult = $state<string | null>(null);

  let satButton = $state('');
  let satNormal = $state<number | ''>('');
  let satCinza = $state<number | ''>('');
  let satHover = $state<number | ''>('');
  let satResult = $state<{ limit: number | null; warnings: string[] } | null>(null);

  let ocrWords = $state('');
  let visionHits = $state<LabeledHit[]>([]);
  let ocrHits = $state<LabeledHit[]>([]);
  let buttonNames = $state<string[]>([]);

  const parado = $derived(!appStore.runStatus.running);

  async function loadButtons() {
    try {
      const ov = await api.cmdGetButtonsOverview();
      buttonNames = ov.botoes.map((b) => b.nome);
      if (!dragButton && buttonNames[0]) dragButton = buttonNames[0];
      if (!satButton && buttonNames[0]) satButton = buttonNames[0];
    } catch {
      buttonNames = [];
    }
  }

  onMount(() => {
    void loadButtons();
  });

  async function runBusy(fn: () => Promise<void>) {
    if (busy) return;
    busy = true;
    aviso = '';
    try {
      await fn();
    } catch (e) {
      aviso = String(e);
    } finally {
      busy = false;
    }
  }
</script>

<div class="cx">
  <h2>Captura e referência</h2>
  <p class="mudo">
    Captura a tela ou a janela do jogo para recortar botões, testar visão e calibrar o cinza.
  </p>
  <div class="rod">
    <button
      class="btn pri"
      type="button"
      disabled={!parado || busy}
      onclick={() =>
        runBusy(async () => {
          const janela = typeof appStore.config.janela === 'string' ? appStore.config.janela : null;
          refUrl = await api.cmdCaptureReferenceScreen(janela || null);
          appStore.addLog('Tela de referência capturada.');
        })}
    >
      Capturar referência
    </button>
    <button
      class="btn"
      type="button"
      disabled={!parado || busy}
      onclick={() =>
        runBusy(async () => {
          const conf = Number(appStore.config.confianca ?? 0.8);
          visionHits = await api.cmdTestVisionOnReference(conf);
          appStore.addLog(`Teste de visão: ${visionHits.length} botão(ões) encontrado(s).`);
        })}
    >
      Testar visão
    </button>
  </div>
  {#if refUrl}
    <div style="margin-top:10px">
      <img
        src={refUrl}
        alt="Captura de referência"
        style="max-width:100%;max-height:220px;border:1px solid var(--borda);display:block"
      />
    </div>
  {/if}
  {#if visionHits.length > 0}
    <div class="ferr-res">
      {#each visionHits as hit (`${hit.label}:${hit.x}:${hit.y}`)}
        <div class="ferr-bom">
          ✔ {hit.label} em ({hit.x}, {hit.y}) {hit.w}×{hit.h}
          {#if hit.score != null}
            · certeza {hit.score.toFixed(2)}
          {/if}
        </div>
      {/each}
    </div>
  {/if}
</div>

<div class="cx">
  <h2>Recortar um botão</h2>
  <p class="mudo">Salva a imagem do botão na pasta do jogo ativo.</p>
  <label class="ferr-campo">
    <span>Nome do botão</span>
    <input class="campo" type="text" bind:value={cropName} />
  </label>
  <div class="ferr-coords">
    <label class="ferr-campo"><span>X</span><input class="campo num" type="number" bind:value={cropX} /></label>
    <label class="ferr-campo"><span>Y</span><input class="campo num" type="number" bind:value={cropY} /></label>
    <label class="ferr-campo"><span>Largura</span><input class="campo num" type="number" bind:value={cropW} /></label>
    <label class="ferr-campo"><span>Altura</span><input class="campo num" type="number" bind:value={cropH} /></label>
  </div>
  <div class="rod">
    <button
      class="btn pri"
      type="button"
      disabled={!parado || busy || !cropName.trim()}
      onclick={() =>
        runBusy(async () => {
          const r = await api.cmdAnalyzeAndSaveCrop(
            cropX,
            cropY,
            cropW,
            cropH,
            cropName.trim(),
          );
          cropResult = `Salvo em ${r.saved_path ?? cropName.trim()} (${r.occurrences}× na tela${
            r.confidence != null ? `, certeza ${r.confidence.toFixed(2)}` : ''
          }).`;
          await loadButtons();
        })}
    >
      Analisar e salvar recorte
    </button>
  </div>
  {#if cropResult}
    <div class="ferr-res"><div class="ferr-bom">{cropResult}</div></div>
  {/if}
</div>

<div class="cx">
  <h2>Definir o destino de um arrasto</h2>
  <label class="ferr-campo">
    <span>Botão que arrasta</span>
    <select class="campo" bind:value={dragButton}>
      <option value="">Escolha…</option>
      {#each buttonNames as b (b)}
        <option value={b}>{b}</option>
      {/each}
    </select>
  </label>
  <div class="ferr-coords">
    <label class="ferr-campo"><span>Destino X</span><input class="campo num" type="number" bind:value={dragX} /></label>
    <label class="ferr-campo"><span>Destino Y</span><input class="campo num" type="number" bind:value={dragY} /></label>
  </div>
  <div class="rod">
    <button
      class="btn pri"
      type="button"
      disabled={!parado || busy || !dragButton}
      onclick={() =>
        runBusy(async () => {
          dragResult = await api.cmdSaveDragTarget(dragButton, dragX, dragY, 0, 0);
          if (!isTauri) {
            appStore.addLog(`Destino de arrasto salvo para ${dragButton}.`);
          }
        })}
    >
      Gravar destino
    </button>
  </div>
  {#if dragResult}
    <div class="ferr-res"><div class="ferr-bom">Destino gravado: {dragResult}</div></div>
  {/if}
</div>

<div class="cx">
  <h2>Calibrar o cinza</h2>
  <p class="mudo">Calcula o limite de queda de saturação entre o botão normal e desabilitado.</p>
  <label class="ferr-campo">
    <span>Botão</span>
    <select class="campo" bind:value={satButton}>
      <option value="">Opcional…</option>
      {#each buttonNames as b (b)}
        <option value={b}>{b}</option>
      {/each}
    </select>
  </label>
  <div class="ferr-coords">
    <label class="ferr-campo"><span>Normal</span><input class="campo num" type="number" step="0.01" bind:value={satNormal} /></label>
    <label class="ferr-campo"><span>Cinza</span><input class="campo num" type="number" step="0.01" bind:value={satCinza} /></label>
    <label class="ferr-campo"><span>Hover</span><input class="campo num" type="number" step="0.01" bind:value={satHover} /></label>
  </div>
  <div class="rod">
    <button
      class="btn pri"
      type="button"
      disabled={!parado || busy}
      onclick={() =>
        runBusy(async () => {
          satResult = await api.cmdCalibrateSaturation(
            satNormal === '' ? null : Number(satNormal),
            satCinza === '' ? null : Number(satCinza),
            satHover === '' ? null : Number(satHover),
            satButton || null,
          );
        })}
    >
      Calcular queda de saturação
    </button>
  </div>
  {#if satResult}
    <div class="ferr-res">
      {#if satResult.limit != null}
        <div class="ferr-bom">Recomendado: queda_saturacao = {satResult.limit.toFixed(2)}</div>
      {/if}
      {#each satResult.warnings as w (w)}
        <div class="ferr-aviso">⚠ {w}</div>
      {/each}
    </div>
  {/if}
</div>

<div class="cx">
  <h2>Testar texto (OCR)</h2>
  <label class="ferr-campo">
    <span>Palavras (separadas por vírgula)</span>
    <input class="campo" type="text" bind:value={ocrWords} placeholder="Jogar, Continuar" />
  </label>
  <div class="rod">
    <button
      class="btn pri"
      type="button"
      disabled={!parado || busy}
      onclick={() =>
        runBusy(async () => {
          ocrHits = await api.cmdTestOcrOnReference(ocrWords);
        })}
    >
      Testar OCR
    </button>
  </div>
  {#if ocrHits.length > 0}
    <div class="ferr-res">
      {#each ocrHits as hit (`${hit.label}:${hit.x}:${hit.y}`)}
        <div class="ferr-bom">✔ "{hit.label}" em ({hit.x}, {hit.y})</div>
      {/each}
    </div>
  {/if}
</div>

{#if aviso}
  <div class="alerta" role="alert"><span>⚠</span><span>{aviso}</span></div>
{/if}

<style>
  .ferr-coords {
    display: flex;
    flex-wrap: wrap;
    gap: 10px;
    margin-bottom: 8px;
  }
</style>
