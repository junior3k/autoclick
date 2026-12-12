<script lang="ts">
  import { api } from '../api';
  import { appStore } from '../stores/app.svelte';

  const MODOS = [
    ['imagem', 'Imagem', 'Procura as imagens dos botões (página Botões). É o mais preciso.'],
    ['texto', 'Texto (OCR)', 'Lê o texto da janela e procura as palavras que você digitar.'],
    [
      'auto',
      'Automático (OCR)',
      'Procura as palavras dentro de cada linha de texto lida na janela.',
    ],
  ] as const;

  let layout = $state<'simples' | 'completo'>('simples');

  const parado = $derived(!appStore.runStatus.running);
  const modo = $derived(String(appStore.config.modo_auto ?? 'imagem'));
  const intervalo = $derived(Number(appStore.config.intervalo ?? 1.5));
  const confianca = $derived(Number(appStore.config.confianca ?? 0.8));
  const cooldown = $derived(Number(appStore.config.cooldown ?? 10));
  const variacao = $derived(Number(appStore.config.variacao ?? 0));
  const palavras = $derived(
    String(appStore.config.palavras ?? 'ok aceitar continuar proximo'),
  );
  const maxCliques = $derived(Number(appStore.config.max_cliques ?? 0));
  const duracaoAuto = $derived(Number(appStore.config.duracao_auto ?? 0));
  const janela = $derived(String(appStore.config.janela ?? ''));

  function fmtTempo(seg: number): string {
    const s = Math.max(0, Math.floor(seg));
    const m = Math.floor(s / 60);
    const r = s % 60;
    return `${String(m).padStart(2, '0')}:${String(r).padStart(2, '0')}`;
  }

  async function setCfg(key: string, val: unknown) {
    try {
      await appStore.saveConfig({ [key]: val });
    } catch (e) {
      appStore.addLog(String(e));
    }
  }

  async function startAuto() {
    try {
      await api.cmdStartAuto({
        modo,
        intervalo,
        cooldown,
        confianca,
        variacao,
        max_cliques: maxCliques,
        duracao: duracaoAuto,
        janela: janela || null,
        palavras: palavras || null,
      });
    } catch (e) {
      appStore.addLog(String(e));
    }
  }

  async function previewAuto() {
    try {
      const hits = await api.cmdTestVisionOnReference(confianca);
      appStore.addLog(`Pré-visualização: ${hits.length} alvo(s) encontrado(s).`);
    } catch (e) {
      appStore.addLog(String(e));
    }
  }
</script>

<div class="pg">
  <div class="auto-topo">
    <h1>Automático</h1>
    <div class="vis">
      <div class="seg">
        <button
          type="button"
          class:on={layout === 'simples'}
          title="Layout simples"
          aria-label="Layout simples"
          aria-pressed={layout === 'simples'}
          onclick={() => {
            layout = 'simples';
          }}
        >
          <svg viewBox="0 0 24 24" aria-hidden="true">
            <rect x="4" y="5" width="16" height="14" rx="2" />
          </svg>
        </button>
        <button
          type="button"
          class:on={layout === 'completo'}
          title="Layout completo"
          aria-label="Layout completo"
          aria-pressed={layout === 'completo'}
          onclick={() => {
            layout = 'completo';
          }}
        >
          <svg viewBox="0 0 24 24" aria-hidden="true">
            <rect x="3" y="4" width="18" height="16" rx="2" />
            <path d="M15 4v16" />
          </svg>
        </button>
      </div>
    </div>
  </div>

  {#snippet colunaPrincipal()}
    <div class="auto-col">
      <section class="cx">
        <h3>Modo</h3>
        <div class="modos">
          {#each MODOS as [id, titulo, desc] (id)}
            <button
              class="modo"
              class:on={modo === id}
              type="button"
              onclick={() => void setCfg('modo_auto', id)}
            >
              <b>{titulo}</b>
              <span>{desc}</span>
            </button>
          {/each}
        </div>
      </section>

      <section class="cx">
        <h3>Varredura</h3>

        <div class="cp">
          <label for="auto-intervalo">Intervalo</label>
          <div class="cp-ctl">
            <div class="unid">
              <input
                id="auto-intervalo"
                class="campo"
                type="number"
                min="0.1"
                max="60"
                step="0.1"
                value={intervalo}
                onchange={(e) => void setCfg('intervalo', Number(e.currentTarget.value))}
              />
              <span class="mudo">s</span>
            </div>
          </div>
          <div class="dica">Tempo entre uma verificação da tela e a próxima.</div>
        </div>

        <div class="cp">
          <label for="auto-confianca">Confiança</label>
          <div class="cp-ctl">
            <input
              id="auto-confianca"
              class="campo"
              type="number"
              min="0.3"
              max="1"
              step="0.05"
              value={confianca}
              onchange={(e) => void setCfg('confianca', Number(e.currentTarget.value))}
            />
          </div>
          <div class="dica">Quão parecida a imagem precisa estar (0,80 é um bom padrão).</div>
        </div>

        <div class="cp">
          <label for="auto-cooldown">Cooldown</label>
          <div class="cp-ctl">
            <div class="unid">
              <input
                id="auto-cooldown"
                class="campo"
                type="number"
                min="0"
                max="3600"
                step="1"
                value={cooldown}
                onchange={(e) => void setCfg('cooldown', Number(e.currentTarget.value))}
              />
              <span class="mudo">s</span>
            </div>
          </div>
          <div class="dica">Espera mínima antes de clicar no mesmo botão novamente.</div>
        </div>

        {#if modo === 'texto' || modo === 'auto'}
          <div class="cp">
            <label for="auto-palavras">Palavras OCR</label>
            <div class="cp-ctl">
              <input
                id="auto-palavras"
                class="campo largo"
                type="text"
                value={palavras}
                onchange={(e) => void setCfg('palavras', e.currentTarget.value)}
              />
            </div>
            <div class="dica">Palavras separadas por espaço que o leitor de texto procura.</div>
          </div>
        {/if}
      </section>

      <details class="cx auto-mais" open={layout === 'completo'}>
        <summary>Mais opções</summary>

        <div class="cp">
          <label for="auto-variacao">Variação de tempo</label>
          <div class="cp-ctl">
            <input
              id="auto-variacao"
              class="campo"
              type="number"
              min="0"
              max="0.9"
              step="0.05"
              value={variacao}
              onchange={(e) => void setCfg('variacao', Number(e.currentTarget.value))}
            />
          </div>
        </div>

        <div class="cp">
          <label for="auto-max-cliques">Limite de cliques</label>
          <div class="cp-ctl">
            <input
              id="auto-max-cliques"
              class="campo"
              type="number"
              min="0"
              step="1"
              value={maxCliques}
              onchange={(e) => void setCfg('max_cliques', Number(e.currentTarget.value))}
            />
          </div>
          <div class="dica">0 significa sem limite.</div>
        </div>

        <div class="cp">
          <label for="auto-duracao">Duração máxima</label>
          <div class="cp-ctl">
            <div class="unid">
              <input
                id="auto-duracao"
                class="campo"
                type="number"
                min="0"
                step="10"
                value={duracaoAuto}
                onchange={(e) => void setCfg('duracao_auto', Number(e.currentTarget.value))}
              />
              <span class="mudo">s</span>
            </div>
          </div>
        </div>

        <div class="cp">
          <label for="auto-janela">Janela alvo</label>
          <div class="cp-ctl">
            <input
              id="auto-janela"
              class="campo largo"
              type="text"
              value={janela}
              placeholder="Deixe vazio para usar a de Configurações"
              onchange={(e) => void setCfg('janela', e.currentTarget.value)}
            />
          </div>
        </div>
      </details>
    </div>
  {/snippet}

  {#if layout === 'completo'}
    <div class="auto-grade">
      {@render colunaPrincipal()}

      <aside class="auto-lat">
        <section class="cx">
          <h3>Partidas</h3>
          <dl class="auto-dl">
            <dt>Tempo ativo</dt>
            <dd>{fmtTempo(appStore.liveStatus.segundos)}</dd>
            <dt>Partidas</dt>
            <dd>{appStore.liveStatus.partida}</dd>
            <dt>Ações</dt>
            <dd>{appStore.liveStatus.acoes}</dd>
            <dt>Último</dt>
            <dd>{appStore.liveStatus.ultimo ?? '—'}</dd>
            <dt>Etapa</dt>
            <dd>{appStore.liveStatus.etapa ?? '—'}</dd>
            <dt>Avisos</dt>
            <dd>{appStore.liveStatus.avisos}</dd>
          </dl>
        </section>

        <section class="cx">
          <h3>Visão ao vivo</h3>
          {#if appStore.previewUrl}
            <img class="visao-img" src={appStore.previewUrl} alt="Visão ao vivo" />
          {:else}
            <p class="mudo">A pré-visualização aparece aqui quando o Automático está rodando.</p>
          {/if}
        </section>
      </aside>
    </div>
  {:else}
    {@render colunaPrincipal()}
  {/if}

  <div class="auto-acoes">
    <button class="btn" type="button" disabled={!parado} onclick={previewAuto}>
      Pré-visualizar
    </button>
    <button class="btn principal" type="button" disabled={!parado} onclick={startAuto}>
      Iniciar
    </button>
  </div>
</div>
