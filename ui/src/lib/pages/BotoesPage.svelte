<script lang="ts">
  import { onMount } from 'svelte';
  import { api } from '../api';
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
    try {
      const notes = await api.cmdSaveButtonFields(editingName, fields);
      validationNotes = notes;
      editingName = null;
      await refresh();
    } catch (e) {
      appStore.addLog(String(e));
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
      appStore.addLog(String(e));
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
      appStore.addLog(`Botão "${cropName}" salvo (${r.occurrences}× na tela).`);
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
</script>

<div class="pg">
  <div class="cfg-topo">
    <div>
      <h1>Botões</h1>
      <div class="mudo">
        Jogo: <strong>{overview.jogo}</strong> · {overview.botoes.length} botão{overview.botoes.length === 1 ? '' : 'es'}
      </div>
    </div>

    <div class="bdir">
      <div class="bferr">
        <button
          class="btn"
          type="button"
          disabled={!parado}
          onclick={() => void openVisionTest()}
        >
          Mapa
        </button>
      </div>
      <button
        class="btn principal"
        type="button"
        disabled={!parado}
        onclick={() => void openCropModal()}
      >
        Recortar novo botão
      </button>
      <div class="mais">
        <button
          class="btn"
          type="button"
          onclick={() => {
            moreMenuOpen = !moreMenuOpen;
          }}
        >
          Mais ▾
        </button>
        {#if moreMenuOpen}
          <div class="menu">
            <button
              type="button"
              onclick={() => {
                moreMenuOpen = false;
                void refresh();
              }}
            >
              Validar
            </button>
            <button type="button" onclick={() => void openVisionTest()}>
              Testar visão…
            </button>
            <button
              type="button"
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
              onclick={() => {
                moreMenuOpen = false;
                stagesDraft = structuredClone($state.snapshot(overview.etapas));
                modalKind = 'etapas';
              }}
            >
              Etapas do jogo…
            </button>
            <button
              type="button"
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
                  class:on={(fields.acao ?? 'clicar') === k}
                  onclick={() => {
                    fields = { ...fields, acao: k };
                  }}
                >
                  {label}
                </button>
              {/each}
            </div>
          </div>
          <div class="dica">{DESCRICAO[fields.acao ?? 'clicar'] ?? ''}</div>
        </div>
      </section>

      <section class="cx">
        <h3>Aparência e condições</h3>

        <div class="cp">
          <label for="bot-img">Imagem (.png)</label>
          <div class="cp-ctl">
            <input
              id="bot-img"
              class="campo largo"
              type="text"
              value={fields.imagem ?? ''}
              oninput={(e) => {
                fields = { ...fields, imagem: e.currentTarget.value };
              }}
            />
          </div>
        </div>

        <div class="cp">
          <label for="bot-conf">Confiança</label>
          <div class="cp-ctl">
            <input
              id="bot-conf"
              class="campo"
              type="text"
              value={fields.confianca ?? ''}
              placeholder="0.8"
              oninput={(e) => {
                fields = { ...fields, confianca: e.currentTarget.value };
              }}
            />
          </div>
        </div>

        <div class="cp">
          <label for="bot-prioridade">Prioridade</label>
          <div class="cp-ctl">
            <input
              id="bot-prioridade"
              class="campo"
              type="text"
              value={fields.prioridade ?? ''}
              placeholder="1"
              oninput={(e) => {
                fields = { ...fields, prioridade: e.currentTarget.value };
              }}
            />
          </div>
        </div>

        <div class="cp">
          <label for="bot-so-se">Só se à vista</label>
          <div class="cp-ctl">
            <input
              id="bot-so-se"
              class="campo largo"
              type="text"
              value={fields.so_se_a_vista ?? ''}
              oninput={(e) => {
                fields = { ...fields, so_se_a_vista: e.currentTarget.value };
              }}
            />
          </div>
        </div>

        <div class="cp">
          <label for="bot-ignorar">Ignorar se</label>
          <div class="cp-ctl">
            <input
              id="bot-ignorar"
              class="campo largo"
              type="text"
              value={fields.ignorar_se ?? ''}
              oninput={(e) => {
                fields = { ...fields, ignorar_se: e.currentTarget.value };
              }}
            />
          </div>
        </div>
      </section>

      <div class="bbarra">
        <button class="btn perigo" type="button" onclick={() => void deleteButton()}>
          Remover regra
        </button>
        <button class="btn pri" type="button" onclick={() => void saveButton()}>
          Salvar
        </button>
      </div>
    </div>
  {:else if overview.botoes.length === 0}
    <div class="cx vazio">
      <p class="mudo">Nenhum botão cadastrado para este jogo ainda.</p>
    </div>
  {:else}
    <div class="lista">
      {#each overview.botoes as b (b.nome)}
        <div class="row" class:sem={!b.tem_regra}>
          <Thumbnail src={b.preview_url} alt={b.nome} />
          <div>
            <b>{b.nome}</b>
            <div class="mudo">
              {b.resumo || (b.tem_imagem ? `${b.largura ?? 0}×${b.altura ?? 0} px` : 'Sem regra')}
            </div>
          </div>
          <div class="grp">
            <button class="btn" type="button" onclick={() => void openEditor(b.nome)}>
              Editar
            </button>
          </div>
        </div>
      {/each}
    </div>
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
              <span>Nome</span>
              <input
                class="campo"
                type="text"
                value={st.nome ?? ''}
                oninput={(e) => {
                  st.nome = e.currentTarget.value;
                }}
              />
            </label>
            <label>
              <span>Marcador</span>
              <input
                class="campo"
                type="text"
                value={st.marcador ?? ''}
                oninput={(e) => {
                  st.marcador = e.currentTarget.value;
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
          stagesDraft = [...stagesDraft, { nome: 'nova_etapa', marcador: '' }];
        }}
      >
        + Etapa
      </button>
      <button class="btn" type="button" onclick={() => (modalKind = null)}>Cancelar</button>
      <button class="btn pri" type="button" onclick={() => void saveStages()}>Salvar</button>
    </div>
  {/if}
</dialog>
