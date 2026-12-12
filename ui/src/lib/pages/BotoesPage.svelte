<script lang="ts">
  import { onMount } from 'svelte';
  import { api, isTauri } from '../api';
  import type { ButtonsOverview_Serialize, LabeledHit } from '../bindings';
  import { appStore } from '../stores/app.svelte';
  import Thumbnail from '../components/Thumbnail.svelte';

  const ACOES = [
    ['clicar', 'clicar'],
    ['arrastar', 'arrastar'],
    ['inicio', 'início'],
    ['ancora', 'âncora'],
    ['marcador', 'marcador'],
    ['erro', 'erro'],
  ] as const;

  const DESCRICAO: Record<string, string> = {
    clicar: 'Clica no botão quando ele aparece.',
    arrastar: 'Segura o botão e solta no destino (ex.: colocar uma torre).',
    inicio: 'Marca o começo de uma partida: zera os contadores. Nunca é clicado.',
    ancora: 'Imagem de referência do mapa (acompanha a câmera). Nunca é clicada.',
    marcador: 'Só serve para as condições “só se à vista”, “ignorar se” e “etapa”. Nunca é clicado.',
    erro: 'Tela de erro ou desconexão: avisa, para o programa ou tenta reconectar.',
  };

  let overview = $state<ButtonsOverview_Serialize>({
    jogo: 'geral',
    botoes: [],
    etapas: [],
    problemas: [],
    pode_desfazer: false,
  });
  let moreMenuOpen = $state(false);
  let editingName = $state<string | null>(null);
  let fields = $state<Record<string, string>>({});
  let editError = $state('');
  let validationNotes = $state<string[]>([]);

  let modalKind = $state<'mapa' | 'recortar' | 'ocr' | 'etapas' | null>(null);
  let modalDialog = $state<HTMLDialogElement | null>(null);
  let refImage = $state<string | null>(null);
  let hits = $state<LabeledHit[]>([]);
  let ocrWords = $state('');
  let cropName = $state('');
  let cropX = $state(100);
  let cropY = $state(100);
  let cropW = $state(80);
  let cropH = $state(40);
  let stagesDraft = $state<{ [key in string]: string }[]>([]);

  const parado = $derived(!appStore.runStatus.running);
  const acao = $derived(fields.acao ?? 'clicar');
  const otherButtons = $derived(
    overview.botoes.map((b) => b.nome).filter((n) => n !== editingName),
  );
  const stageNames = $derived(
    overview.etapas.map((e) => e.etapa ?? e.nome ?? '').filter(Boolean),
  );

  $effect(() => {
    if (!modalDialog) return;
    if (modalKind && !modalDialog.open) {
      modalDialog.showModal();
    } else if (!modalKind && modalDialog.open) {
      modalDialog.close();
    }
  });

  async function refresh() {
    try {
      overview = await api.cmdGetButtonsOverview();
    } catch (e) {
      appStore.addLog(String(e));
    }
  }

  $effect(() => {
    void appStore.activeGameSlug;
    editingName = null;
    void refresh();
  });

  onMount(() => {
    void refresh();
  });

  async function openEditor(name: string) {
    editError = '';
    try {
      fields = await api.cmdGetButtonFields(name);
      if (!fields.acao) fields = { acao: 'clicar', ...fields };
      editingName = name;
    } catch (e) {
      appStore.addLog(String(e));
    }
  }

  async function saveButton() {
    if (!editingName) return;
    editError = '';
    try {
      const notes = await api.cmdSaveButtonFields(editingName, fields);
      validationNotes = notes;
      editingName = null;
      await refresh();
    } catch (e) {
      editError = String(e);
    }
  }

  async function deleteButton() {
    if (!editingName) return;
    const ok = await appStore.askConfirm(
      `Remover regra de “${editingName}”?`,
      'A regra será removida do botoes.json (é possível desfazer logo em seguida).',
      { confirmLabel: 'Remover', danger: true },
    );
    if (!ok) return;
    try {
      await api.cmdDeleteButtonRule(editingName);
      editingName = null;
      await refresh();
    } catch (e) {
      editError = String(e);
    }
  }

  async function undoButtons() {
    moreMenuOpen = false;
    try {
      const ok = await api.cmdUndoButtonsEdit();
      if (ok) {
        await refresh();
        appStore.addLog('Última alteração em Botões desfeita.');
      }
    } catch (e) {
      appStore.addLog(String(e));
    }
  }

  async function openButtonsFolder() {
    moreMenuOpen = false;
    try {
      await api.cmdOpenButtonsFolder();
    } catch (e) {
      appStore.addLog(String(e));
    }
  }

  async function openVisionTest() {
    moreMenuOpen = false;
    try {
      const janela = typeof appStore.config.janela === 'string' ? appStore.config.janela : null;
      refImage = await api.cmdCaptureReferenceScreen(janela || null);
      hits = await api.cmdTestVisionOnReference(Number(appStore.config.confianca ?? 0.8));
      modalKind = 'mapa';
    } catch (e) {
      appStore.addLog(String(e));
    }
  }

  async function openCropModal() {
    const nome = await appStore.askPrompt(
      'Novo botão',
      'Nome da imagem do botão (ex.: maximo). Ela será salva na pasta do jogo.',
      { placeholder: 'maximo', okLabel: 'Continuar' },
    );
    if (!nome) return;
    try {
      const janela = typeof appStore.config.janela === 'string' ? appStore.config.janela : null;
      refImage = await api.cmdCaptureReferenceScreen(janela || null);
      cropName = nome;
      modalKind = 'recortar';
    } catch (e) {
      appStore.addLog(String(e));
    }
  }

  async function saveCrop() {
    try {
      const r = await api.cmdAnalyzeAndSaveCrop(cropX, cropY, cropW, cropH, cropName);
      if (!isTauri) {
        appStore.addLog(`Botão "${cropName}" salvo (${r.occurrences}× na tela).`);
      }
      modalKind = null;
      await refresh();
    } catch (e) {
      appStore.addLog(String(e));
    }
  }

  async function runOcrTest() {
    try {
      const janela = typeof appStore.config.janela === 'string' ? appStore.config.janela : null;
      refImage = await api.cmdCaptureReferenceScreen(janela || null);
      hits = await api.cmdTestOcrOnReference(ocrWords);
    } catch (e) {
      appStore.addLog(String(e));
    }
  }

  async function saveStages() {
    try {
      const warnings = await api.cmdSaveStages(stagesDraft);
      validationNotes = warnings;
      modalKind = null;
      await refresh();
    } catch (e) {
      appStore.addLog(String(e));
    }
  }

  function setField(k: string, v: string) {
    fields = { ...fields, [k]: v };
  }
</script>

<svelte:window
  onclick={() => {
    if (moreMenuOpen) moreMenuOpen = false;
  }}
  onkeydown={(e) => {
    if (e.key === 'Escape' && moreMenuOpen) moreMenuOpen = false;
  }}
/>

<div class="pg">
  <div class="cfg-topo">
    <h1>Botões</h1>
    <div class="bdir">
      <div class="bferr">
        <button
          class="btn"
          type="button"
          disabled={!parado}
          title="Foto do jogo com a caixa de cada botão reconhecido e os destinos dos arrastos."
          onclick={() => void openVisionTest()}
        >
          Mapa
        </button>
        <button
          class="btn principal"
          type="button"
          disabled={!parado}
          title="Recorta da tela a imagem de um botão novo."
          onclick={() => void openCropModal()}
        >
          Recortar novo botão
        </button>
      </div>
      <div class="mais">
        <button
          class="btn"
          type="button"
          aria-haspopup="menu"
          onclick={(e) => {
            e.stopPropagation();
            moreMenuOpen = !moreMenuOpen;
          }}
        >
          Mais ▾
        </button>
        {#if moreMenuOpen}
          <div class="menu" role="menu">
            <button
              type="button"
              role="menuitem"
              onclick={() => {
                moreMenuOpen = false;
                void refresh();
              }}
            >
              Validar
            </button>
            <button type="button" role="menuitem" onclick={() => void openVisionTest()}>
              Testar visão…
            </button>
            <button
              type="button"
              role="menuitem"
              onclick={() => {
                moreMenuOpen = false;
                hits = [];
                modalKind = 'ocr';
              }}
            >
              Testar texto (OCR)…
            </button>
            <button
              type="button"
              role="menuitem"
              onclick={() => {
                moreMenuOpen = false;
                stagesDraft = structuredClone($state.snapshot(overview.etapas));
                modalKind = 'etapas';
              }}
            >
              Etapas do jogo…
            </button>
            <button type="button" role="menuitem" onclick={() => void openButtonsFolder()}>
              Abrir pasta das imagens
            </button>
            <button
              type="button"
              role="menuitem"
              disabled={!overview.pode_desfazer}
              onclick={() => void undoButtons()}
            >
              Desfazer
            </button>
          </div>
        {/if}
      </div>
    </div>
  </div>

  {#if !editingName}
    <div class="mudo">
      Jogo: {overview.jogo} · {overview.botoes.length}
      {overview.botoes.length === 1 ? 'botão' : 'botões'}
    </div>
  {/if}

  {#each overview.problemas as [nome, msg] (`${nome}:${msg}`)}
    <div class="nota" role="alert">
      <strong>{nome}:</strong> {msg}
    </div>
  {/each}

  {#each validationNotes as note (note)}
    <div class="nota">{note}</div>
  {/each}

  {#if editingName}
    {@const editingItem = overview.botoes.find((b) => b.nome === editingName)}
    <datalist id="bot-outros">
      {#each otherButtons as n (n)}
        <option value={n}></option>
      {/each}
    </datalist>
    <datalist id="bot-etapas">
      {#each stageNames as n (n)}
        <option value={n}></option>
      {/each}
    </datalist>

    <div class="beditor">
      <button
        class="btn voltar"
        type="button"
        onclick={() => {
          editingName = null;
        }}
      >
        ← Voltar
      </button>

      <div class="bcab">
        <Thumbnail src={editingItem?.preview_url} alt={editingName} grande />
        <div>
          <div class="bnome">{editingName}</div>
          <div class="mudo">{editingItem?.resumo ?? ''}</div>
        </div>
      </div>

      <section class="cx">
        <h3>Ação do botão</h3>
        <div class="cp">
          <span>Ação</span>
          <div class="cp-ctl">
            <div class="seg" role="radiogroup" aria-label="Ação">
              {#each ACOES as [k, label] (k)}
                <button
                  type="button"
                  class:on={acao === k}
                  role="radio"
                  aria-checked={acao === k}
                  onclick={() => setField('acao', k)}
                >
                  {label}
                </button>
              {/each}
            </div>
          </div>
          <div class="dica">{DESCRICAO[acao] ?? ''}</div>
        </div>
      </section>

      <section class="cx">
        <h3>Quando e quanto</h3>

        <div class="cp">
          <span>Clicar sozinho</span>
          <div class="cp-ctl">
            <div class="seg" role="radiogroup" aria-label="Clicar sozinho">
              {#each ['padrão', 'sim', 'não'] as v (v)}
                <button
                  type="button"
                  class:on={(fields.auto_detect ?? 'padrão') === v}
                  role="radio"
                  aria-checked={(fields.auto_detect ?? 'padrão') === v}
                  onclick={() => setField('auto_detect', v)}
                >
                  {v}
                </button>
              {/each}
            </div>
          </div>
          <div class="dica">“sim” = clica assim que aparece, até durante a reprodução.</div>
        </div>

        <div class="cp">
          <label for="bot-vezes">Vezes por partida</label>
          <div class="cp-ctl">
            <input
              id="bot-vezes"
              class="campo"
              type="number"
              min="0"
              step="1"
              value={fields.vezes ?? '0'}
              oninput={(e) => setField('vezes', e.currentTarget.value)}
            />
          </div>
          <div class="dica">0 = quantas vezes aparecer.</div>
        </div>

        <div class="cp">
          <label for="bot-intervalo">Intervalo mínimo</label>
          <div class="cp-ctl">
            <div class="unid">
              <input
                id="bot-intervalo"
                class="campo"
                type="text"
                value={fields.intervalo ?? ''}
                oninput={(e) => setField('intervalo', e.currentTarget.value)}
              />
              <span class="mudo">s</span>
            </div>
          </div>
        </div>

        <div class="cp">
          <label for="bot-offx">Deslocar o clique</label>
          <div class="cp-ctl">
            <div class="unid">
              <input
                id="bot-offx"
                class="campo"
                type="number"
                value={fields.off_x ?? '0'}
                aria-label="Deslocar X"
                oninput={(e) => setField('off_x', e.currentTarget.value)}
              />
              <span class="mudo">×</span>
              <input
                class="campo"
                type="number"
                value={fields.off_y ?? '0'}
                aria-label="Deslocar Y"
                oninput={(e) => setField('off_y', e.currentTarget.value)}
              />
            </div>
          </div>
          <div class="dica">Mexe o ponto do clique em relação ao centro do botão (px).</div>
        </div>

        <div class="cp">
          <label for="bot-reiniciar">Reinicia o ciclo</label>
          <div class="cp-ctl">
            <label class="chave">
              <input
                id="bot-reiniciar"
                type="checkbox"
                checked={fields.reiniciar_loop === '1'}
                onchange={(e) => setField('reiniciar_loop', e.currentTarget.checked ? '1' : '0')}
              />
              <span class="trilho"></span>
            </label>
          </div>
          <div class="dica">Ex.: o botão “Jogar novamente”.</div>
        </div>

        <div class="cp">
          <label for="bot-escolha">Escolher UM entre vários</label>
          <div class="cp-ctl">
            <select
              id="bot-escolha"
              class="campo largo"
              value={fields.escolha ?? ''}
              onchange={(e) => setField('escolha', e.currentTarget.value)}
            >
              <option value="">—</option>
              <option value="primeiro">primeiro</option>
              <option value="ultimo">último</option>
              <option value="aleatorio">aleatório</option>
            </select>
          </div>
        </div>

        <div class="cp">
          <label for="bot-grupo">Grupo da escolha</label>
          <div class="cp-ctl">
            <input
              id="bot-grupo"
              class="campo"
              type="text"
              value={fields.grupo ?? ''}
              oninput={(e) => setField('grupo', e.currentTarget.value)}
            />
          </div>
        </div>
      </section>

      {#if acao === 'arrastar'}
        <section class="cx">
          <h3>Destino do arrasto</h3>

          <div class="cp">
            <span>Tipo de destino</span>
            <div class="cp-ctl">
              <div class="seg" role="radiogroup" aria-label="Tipo de destino">
                {#each ['janela', 'fixo', 'ancora'] as dt (dt)}
                  <button
                    type="button"
                    class:on={(fields.dest_tipo ?? 'janela') === dt}
                    onclick={() => setField('dest_tipo', dt)}
                  >
                    {dt}
                  </button>
                {/each}
              </div>
            </div>
          </div>

          {#if (fields.dest_tipo ?? 'janela') === 'fixo'}
            <div class="cp">
              <span>Coordenadas fixas</span>
              <div class="cp-ctl">
                <div class="unid">
                  <input
                    class="campo"
                    type="number"
                    value={fields.dest_x ?? ''}
                    aria-label="Destino X"
                    oninput={(e) => setField('dest_x', e.currentTarget.value)}
                  />
                  <span class="mudo">,</span>
                  <input
                    class="campo"
                    type="number"
                    value={fields.dest_y ?? ''}
                    aria-label="Destino Y"
                    oninput={(e) => setField('dest_y', e.currentTarget.value)}
                  />
                </div>
              </div>
            </div>
          {:else if (fields.dest_tipo ?? 'janela') === 'ancora'}
            <div class="cp">
              <span>Âncora e deslocamento</span>
              <div class="cp-ctl">
                <div class="unid">
                  <input
                    class="campo"
                    type="text"
                    list="bot-outros"
                    value={fields.dest_ancora ?? ''}
                    aria-label="Âncora"
                    oninput={(e) => setField('dest_ancora', e.currentTarget.value)}
                  />
                  <span class="mudo">desloca</span>
                  <input
                    class="campo"
                    type="number"
                    value={fields.dest_dx ?? '0'}
                    aria-label="Deslocamento X"
                    oninput={(e) => setField('dest_dx', e.currentTarget.value)}
                  />
                  <span class="mudo">,</span>
                  <input
                    class="campo"
                    type="number"
                    value={fields.dest_dy ?? '0'}
                    aria-label="Deslocamento Y"
                    oninput={(e) => setField('dest_dy', e.currentTarget.value)}
                  />
                </div>
              </div>
            </div>
          {:else}
            <div class="cp">
              <span>Fração da janela</span>
              <div class="cp-ctl">
                <div class="unid">
                  <input
                    class="campo"
                    type="text"
                    value={fields.dest_fx ?? '0.5'}
                    aria-label="Fração X"
                    oninput={(e) => setField('dest_fx', e.currentTarget.value)}
                  />
                  <span class="mudo">,</span>
                  <input
                    class="campo"
                    type="text"
                    value={fields.dest_fy ?? '0.5'}
                    aria-label="Fração Y"
                    oninput={(e) => setField('dest_fy', e.currentTarget.value)}
                  />
                  <span class="mudo">(0 a 1: 0.5 = meio)</span>
                </div>
              </div>
            </div>
          {/if}

          <div class="cp">
            <label for="bot-queda">Queda de saturação</label>
            <div class="cp-ctl">
              <input
                id="bot-queda"
                class="campo"
                type="text"
                value={fields.queda ?? '0.5'}
                oninput={(e) => setField('queda', e.currentTarget.value)}
              />
            </div>
          </div>
        </section>
      {/if}

      {#if acao === 'erro'}
        <section class="cx">
          <h3>Ao ver erro</h3>

          <div class="cp">
            <span>Ação ao ver</span>
            <div class="cp-ctl">
              <div class="seg" role="radiogroup" aria-label="Ação ao ver">
                {#each ['avisar', 'parar', 'reconectar'] as av (av)}
                  <button
                    type="button"
                    class:on={(fields.ao_ver ?? 'avisar') === av}
                    onclick={() => setField('ao_ver', av)}
                  >
                    {av}
                  </button>
                {/each}
              </div>
            </div>
          </div>

          {#if fields.ao_ver === 'reconectar'}
            <div class="cp">
              <label for="bot-recon">Reconectar com o botão</label>
              <div class="cp-ctl">
                <input
                  id="bot-recon"
                  class="campo largo"
                  type="text"
                  list="bot-outros"
                  value={fields.reconectar_com ?? ''}
                  oninput={(e) => setField('reconectar_com', e.currentTarget.value)}
                />
              </div>
            </div>
          {/if}
        </section>
      {/if}

      <section class="cx">
        <h3>Condições</h3>

        <div class="cp">
          <label for="bot-requer">Só se estiver à vista</label>
          <div class="cp-ctl">
            <input
              id="bot-requer"
              class="campo largo"
              type="text"
              list="bot-outros"
              value={fields.requer ?? ''}
              oninput={(e) => setField('requer', e.currentTarget.value)}
            />
          </div>
          <div class="dica">Nomes de outros botões, separados por vírgula.</div>
        </div>

        <div class="cp">
          <label for="bot-ignorar">Ignorar se estiver à vista</label>
          <div class="cp-ctl">
            <input
              id="bot-ignorar"
              class="campo largo"
              type="text"
              list="bot-outros"
              value={fields.ignorar_se ?? ''}
              oninput={(e) => setField('ignorar_se', e.currentTarget.value)}
            />
          </div>
        </div>

        <div class="cp">
          <label for="bot-etapa">Só nesta etapa do jogo</label>
          <div class="cp-ctl">
            <input
              id="bot-etapa"
              class="campo"
              type="text"
              list="bot-etapas"
              value={fields.etapa ?? ''}
              oninput={(e) => setField('etapa', e.currentTarget.value)}
            />
          </div>
        </div>
      </section>

      {#if editError}
        <div class="erro-campo" role="alert">⚠ {editError}</div>
      {/if}

      <div class="bbarra">
        <button class="btn pri" type="button" onclick={() => void saveButton()}>
          Salvar
        </button>
        <button class="btn perigo" type="button" onclick={() => void deleteButton()}>
          Remover regra
        </button>
        <button
          class="btn leve"
          type="button"
          onclick={() => {
            editingName = null;
          }}
        >
          Cancelar
        </button>
      </div>
    </div>
  {:else if overview.botoes.length === 0}
    <div class="mudo">
      Nenhum botão ainda. Clique em “Recortar novo botão” para criar o primeiro a partir da tela do
      jogo (ou coloque PNGs em “Abrir pasta das imagens”, no menu Mais).
    </div>
  {:else}
    {#each overview.botoes as b (b.nome)}
      <div class="row" class:sem={!b.tem_regra}>
        <Thumbnail src={b.preview_url} alt={b.nome} />
        <b>{b.nome}</b>
        <span class="mudo">
          {b.resumo}
          {!b.tem_imagem && b.tem_regra ? ' · ⚠ falta a imagem' : ''}
        </span>
        <span class="grp">
          <button class="btn" type="button" onclick={() => void openEditor(b.nome)}>
            Editar
          </button>
        </span>
      </div>
    {/each}
  {/if}
</div>

<dialog
  bind:this={modalDialog}
  class="esc-janela"
  aria-label="Ferramenta de botões"
  oncancel={(e) => {
    e.preventDefault();
    modalKind = null;
  }}
>
  {#if modalKind === 'mapa'}
    <h2>Mapa / Testar visão</h2>
    {#if refImage}
      <img class="visao-img" src={refImage} alt="Referência" />
    {/if}
    {#if hits.length === 0}
      <p class="mudo">Nenhum botão encontrado na captura atual.</p>
    {:else}
      {#each hits as h (`${h.label}:${h.x}:${h.y}`)}
        <div class="ferr-bom">
          ✔ {h.label} em ({h.x}, {h.y}) {h.w}×{h.h}
        </div>
      {/each}
    {/if}
    <div class="fim">
      <button class="btn pri" type="button" onclick={() => (modalKind = null)}>Fechar</button>
    </div>
  {:else if modalKind === 'recortar'}
    <h2>Recortar “{cropName}”</h2>
    {#if refImage}
      <img class="visao-img" src={refImage} alt="Captura" />
    {/if}
    <div class="rod">
      <label class="ferr-campo"><span>X</span><input class="campo curto" type="number" bind:value={cropX} /></label>
      <label class="ferr-campo"><span>Y</span><input class="campo curto" type="number" bind:value={cropY} /></label>
      <label class="ferr-campo"><span>Largura</span><input class="campo curto" type="number" bind:value={cropW} /></label>
      <label class="ferr-campo"><span>Altura</span><input class="campo curto" type="number" bind:value={cropH} /></label>
    </div>
    <div class="fim">
      <button class="btn" type="button" onclick={() => (modalKind = null)}>Cancelar</button>
      <button class="btn pri" type="button" onclick={() => void saveCrop()}>Salvar {cropName}.png</button>
    </div>
  {:else if modalKind === 'ocr'}
    <h2>Testar texto (OCR)</h2>
    <input
      class="campo"
      type="text"
      bind:value={ocrWords}
      placeholder="Palavras separadas por vírgula…"
    />
    {#each hits as h (`${h.label}:${h.x}:${h.y}`)}
      <div class="ferr-bom">✔ "{h.label}" em ({h.x}, {h.y})</div>
    {/each}
    <div class="fim">
      <button class="btn" type="button" onclick={() => (modalKind = null)}>Fechar</button>
      <button class="btn pri" type="button" onclick={() => void runOcrTest()}>Testar agora</button>
    </div>
  {:else if modalKind === 'etapas'}
    <h2>Etapas do jogo</h2>
    <div class="etapas">
      {#if stagesDraft.length === 0}
        <p class="mudo">Nenhuma etapa configurada.</p>
      {:else}
        {#each stagesDraft as st, i (i)}
          <div class="etapa">
            <label>
              <span>Etapa</span>
              <input
                class="campo"
                type="text"
                value={st.etapa ?? st.nome ?? ''}
                oninput={(e) => {
                  st.etapa = e.currentTarget.value;
                }}
              />
            </label>
            <label>
              <span>Quando</span>
              <input
                class="campo"
                type="text"
                value={st.quando ?? st.marcador ?? ''}
                oninput={(e) => {
                  st.quando = e.currentTarget.value;
                }}
              />
            </label>
          </div>
        {/each}
      {/if}
    </div>
    <div class="fim">
      <button
        class="btn"
        type="button"
        onclick={() => {
          stagesDraft = [...stagesDraft, { etapa: 'nova_etapa', quando: '' }];
        }}
      >
        + Etapa
      </button>
      <button class="btn" type="button" onclick={() => (modalKind = null)}>Cancelar</button>
      <button class="btn pri" type="button" onclick={() => void saveStages()}>Salvar</button>
    </div>
  {/if}
</dialog>
