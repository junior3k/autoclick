<script lang="ts">
  import { api } from '../api';
  import type { LabeledHit } from '../bindings';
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

  let layout = $state<'simples' | 'completo'>(
    (() => {
      try {
        return localStorage.getItem('auto_layout') === 'completo' ? 'completo' : 'simples';
      } catch {
        return 'simples';
      }
    })(),
  );
  let maisAberto = $state(false);
  let fieldError = $state('');
  let alertTestMsg = $state('');
  let testingAlert = $state(false);
  let previewLoading = $state(false);
  let previewResult = $state<{
    img: string;
    hits: LabeledHit[];
    ms: number;
    erro?: string;
  } | null>(null);

  const parado = $derived(!appStore.runStatus.running);
  const rodando = $derived(appStore.runStatus.running);
  const modo = $derived(String(appStore.config.modo_auto ?? 'imagem'));
  const intervalo = $derived(Number(appStore.config.intervalo ?? 1.5));
  const confianca = $derived(Number(appStore.config.confianca ?? 0.8));
  const cooldown = $derived(Number(appStore.config.cooldown ?? 10));
  const variacao = $derived(Number(appStore.config.variacao ?? 0));
  const escala = $derived(String(appStore.config.escala ?? 'auto'));
  const palavras = $derived(
    String(appStore.config.palavras ?? 'ok aceitar continuar proximo'),
  );
  const maxCliques = $derived(Number(appStore.config.max_cliques ?? 0));
  const duracaoAuto = $derived(Number(appStore.config.duracao_auto ?? 0));
  const janela = $derived(String(appStore.config.janela ?? ''));
  const janelaMax = $derived(Number(appStore.config.janela_max ?? 120));
  const inatividade = $derived(Number(appStore.config.inatividade ?? 0));
  const telaParada = $derived(Number(appStore.config.tela_parada ?? 0));
  const aoTravar = $derived(String(appStore.config.ao_travar ?? 'avisar'));
  const logPath = $derived(String(appStore.config.log ?? ''));
  const relatorioPath = $derived(String(appStore.config.relatorio ?? ''));
  const notificarWindows = $derived(Boolean(appStore.config.notificar_windows ?? true));
  const webhook = $derived(String(appStore.config.webhook ?? ''));

  function mm(seg: number): string {
    const s = Math.max(0, Math.round(seg || 0));
    const p = (n: number) => String(n).padStart(2, '0');
    return `${p(Math.floor(s / 3600))}:${p(Math.floor(s / 60) % 60)}:${p(s % 60)}`;
  }

  function toggleLayout() {
    layout = layout === 'simples' ? 'completo' : 'simples';
    try {
      localStorage.setItem('auto_layout', layout);
    } catch {
      // ignore
    }
  }

  async function setCfg(key: string, val: unknown) {
    fieldError = '';
    try {
      await appStore.saveConfig({ [key]: val });
    } catch (e) {
      fieldError = String(e);
      appStore.addLog(fieldError);
    }
  }

  async function startAuto() {
    fieldError = '';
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
      fieldError = String(e);
      appStore.addLog(fieldError);
    }
  }

  async function previewAuto() {
    previewLoading = true;
    const t0 = performance.now();
    try {
      const url = await api.cmdCaptureReferenceScreen(janela || null);
      const hits = await api.cmdTestVisionOnReference(confianca);
      const ms = Math.round(performance.now() - t0);
      previewResult = { img: url, hits, ms };
    } catch (e) {
      previewResult = { img: '', hits: [], ms: 0, erro: String(e) };
    } finally {
      previewLoading = false;
    }
  }

  async function testAlert() {
    testingAlert = true;
    alertTestMsg = 'Enviando…';
    try {
      alertTestMsg = await api.cmdTestAutoAlert();
    } catch (e) {
      alertTestMsg = String(e);
    } finally {
      testingAlert = false;
    }
  }
</script>

<div class="pg auto">
  <div class="auto-topo">
    <h1>Automático</h1>
    <button class="btn leve" type="button" onclick={toggleLayout}>
      {layout === 'simples' ? 'Layout completo' : 'Layout simples'}
    </button>
  </div>

  <p class="mudo">
    Deixe o jogo aberto e ligue: o programa olha a janela e clica sozinho nos botões que você
    configurou.
  </p>

  <div class="auto-grade">
    <div class="auto-col">
      <section class="cx">
        <h3>Como encontrar os botões</h3>
        <div class="modos" role="radiogroup" aria-label="Modo">
          {#each MODOS as [id, titulo, desc] (id)}
            <button
              class="modo"
              class:on={modo === id}
              role="radio"
              aria-checked={modo === id}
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
        <p class="sub">
          De quanto em quanto tempo olhar a tela e quanto esperar antes de clicar de novo no mesmo
          botão.
        </p>

        {#if modo !== 'imagem'}
          <div class="cp">
            <label for="auto-palavras">Textos a procurar</label>
            <div class="cp-ctl">
              <input
                id="auto-palavras"
                class="campo largo"
                type="text"
                placeholder="ok, continuar"
                value={palavras}
                onchange={(e) => void setCfg('palavras', e.currentTarget.value.trim())}
              />
            </div>
            <div class="dica">Separe por vírgula (ex.: Novo jogo, Continuar) ou por espaço.</div>
          </div>
        {/if}

        <div class="cp">
          <label for="auto-intervalo">Olhar a tela a cada</label>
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
          <div class="dica">Menos tempo = mais rápido, mas usa mais o computador.</div>
        </div>

        <div class="cp">
          <label for="auto-cooldown">Esperar entre cliques iguais</label>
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
          <div class="dica">Evita clicar duas vezes no mesmo botão.</div>
        </div>
      </section>

      {#if layout === 'completo'}
        <section class="cx">
          <h3>Segurança e registro</h3>

          <div class="cp">
            <label for="auto-jmax">Janela sumida por mais de</label>
            <div class="cp-ctl">
              <div class="unid">
                <input
                  id="auto-jmax"
                  class="campo"
                  type="number"
                  min="0"
                  max="86400"
                  step="10"
                  value={janelaMax}
                  onchange={(e) => void setCfg('janela_max', Number(e.currentTarget.value))}
                />
                <span class="mudo">s</span>
              </div>
            </div>
            <div class="dica">Desiste se a janela do jogo não voltar. 0 = nunca.</div>
          </div>

          <div class="cp">
            <label for="auto-inat">Sem nenhum clique por</label>
            <div class="cp-ctl">
              <div class="unid">
                <input
                  id="auto-inat"
                  class="campo"
                  type="number"
                  min="0"
                  max="604800"
                  step="30"
                  value={inatividade}
                  onchange={(e) => void setCfg('inatividade', Number(e.currentTarget.value))}
                />
                <span class="mudo">s</span>
              </div>
            </div>
            <div class="dica">Avisa (ou para) se nada for clicado por esse tempo. 0 = desligado.</div>
          </div>

          <div class="cp">
            <label for="auto-tpar">Tela sem mudar por</label>
            <div class="cp-ctl">
              <div class="unid">
                <input
                  id="auto-tpar"
                  class="campo"
                  type="number"
                  min="0"
                  max="86400"
                  step="10"
                  value={telaParada}
                  onchange={(e) => void setCfg('tela_parada', Number(e.currentTarget.value))}
                />
                <span class="mudo">s</span>
              </div>
            </div>
            <div class="dica">Avisa (ou para) se a imagem ficar parada: jogo travado.</div>
          </div>

          <div class="cp">
            <span>Ao travar</span>
            <div class="cp-ctl">
              <div class="seg" role="radiogroup" aria-label="Ao travar">
                <button
                  type="button"
                  class:on={aoTravar === 'avisar'}
                  role="radio"
                  aria-checked={aoTravar === 'avisar'}
                  onclick={() => void setCfg('ao_travar', 'avisar')}
                >
                  Só avisar
                </button>
                <button
                  type="button"
                  class:on={aoTravar === 'parar'}
                  role="radio"
                  aria-checked={aoTravar === 'parar'}
                  onclick={() => void setCfg('ao_travar', 'parar')}
                >
                  Parar
                </button>
              </div>
            </div>
          </div>

          <div class="cp">
            <label for="auto-log">Arquivo de registro</label>
            <div class="cp-ctl">
              <input
                id="auto-log"
                class="campo largo"
                type="text"
                placeholder="C:\Autoclick\registro.csv"
                value={logPath}
                onchange={(e) => void setCfg('log', e.currentTarget.value.trim())}
              />
            </div>
          </div>

          <div class="cp">
            <label for="auto-rel">Relatório final</label>
            <div class="cp-ctl">
              <input
                id="auto-rel"
                class="campo largo"
                type="text"
                placeholder="C:\Autoclick\relatorio.txt"
                value={relatorioPath}
                onchange={(e) => void setCfg('relatorio', e.currentTarget.value.trim())}
              />
            </div>
          </div>

          <div class="cp">
            <label for="auto-notif">Avisar pelo Windows</label>
            <div class="cp-ctl">
              <label class="chave">
                <input
                  id="auto-notif"
                  type="checkbox"
                  checked={notificarWindows}
                  onchange={(e) => void setCfg('notificar_windows', e.currentTarget.checked)}
                />
                <span class="trilho"></span>
              </label>
            </div>
          </div>

          <div class="cp">
            <label for="auto-webhook">Webhook (Discord, Telegram…)</label>
            <div class="cp-ctl">
              <input
                id="auto-webhook"
                class="campo largo"
                type="text"
                placeholder="https://discord.com/api/webhooks/…"
                value={webhook}
                onchange={(e) => void setCfg('webhook', e.currentTarget.value.trim())}
              />
            </div>
          </div>

          <div class="cp">
            <span>Testar aviso</span>
            <div class="cp-ctl">
              <div class="unid">
                <button
                  class="btn leve"
                  type="button"
                  disabled={testingAlert}
                  onclick={() => void testAlert()}
                >
                  Testar aviso
                </button>
                {#if alertTestMsg}
                  <span class="mudo" role="status">{alertTestMsg}</span>
                {/if}
              </div>
            </div>
          </div>
        </section>
      {/if}

      <details
        class="cx auto-mais"
        open={layout === 'completo' || maisAberto}
        ontoggle={(e) => {
          maisAberto = e.currentTarget.open;
        }}
      >
        <summary>Mais opções</summary>

        {#if modo === 'imagem'}
          <div class="cp">
            <label for="auto-confianca">Confiança mínima</label>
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
            <div class="dica">0,8 é um bom começo. Abaixe se não acha; suba se clica errado.</div>
          </div>
        {/if}

        <div class="cp">
          <label for="auto-janela">Janela do jogo</label>
          <div class="cp-ctl">
            <input
              id="auto-janela"
              class="campo largo"
              type="text"
              placeholder="Roblox"
              value={janela}
              onchange={(e) => void setCfg('janela', e.currentTarget.value.trim())}
            />
          </div>
          <div class="dica">Parte do título. Vazio = a tela inteira.</div>
        </div>

        <div class="cp">
          <label for="auto-max-cliques">Parar após</label>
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
          <div class="dica">Número de cliques. 0 = sem limite.</div>
        </div>

        {#if layout === 'completo'}
          <div class="cp">
            <label for="auto-variacao">Variação dos tempos</label>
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

          {#if modo === 'imagem'}
            <div class="cp">
              <label for="auto-escala">Tamanho dos botões</label>
              <div class="cp-ctl">
                <input
                  id="auto-escala"
                  class="campo"
                  type="text"
                  placeholder="auto"
                  value={escala}
                  onchange={(e) => void setCfg('escala', e.currentTarget.value.trim())}
                />
              </div>
              <div class="dica">“auto” acha sozinho, ou informe um fator (ex.: 0.8).</div>
            </div>
          {/if}

          <div class="cp">
            <label for="auto-duracao">Parar depois de</label>
            <div class="cp-ctl">
              <div class="unid">
                <input
                  id="auto-duracao"
                  class="campo"
                  type="number"
                  min="0"
                  step="60"
                  value={duracaoAuto}
                  onchange={(e) => void setCfg('duracao_auto', Number(e.currentTarget.value))}
                />
                <span class="mudo">s</span>
              </div>
            </div>
          </div>
        {/if}
      </details>
    </div>

    <aside class="auto-lat">
      <section class="cx">
        <h3>Partidas</h3>
        <dl class="auto-dl">
          {#if rodando}
            <dt>Tempo ligado</dt>
            <dd>{mm(appStore.liveStatus.segundos)}</dd>
            <dt>Partida</dt>
            <dd>#{appStore.liveStatus.partida}</dd>
            <dt>Ações</dt>
            <dd>{appStore.liveStatus.acoes}</dd>
            <dt>Último</dt>
            <dd>{appStore.liveStatus.ultimo ?? '—'}</dd>
            {#if appStore.liveStatus.etapa}
              <dt>Etapa</dt>
              <dd>{appStore.liveStatus.etapa}</dd>
            {/if}
            {#if appStore.liveStatus.escala}
              <dt>Tamanho dos botões</dt>
              <dd>{Math.round(appStore.liveStatus.escala * 100)}%</dd>
            {/if}
            {#if appStore.liveStatus.avisos}
              <dt>Avisos</dt>
              <dd>{appStore.liveStatus.avisos}</dd>
            {/if}
          {:else}
            <dt></dt>
            <dd>Quando ligar, o andamento aparece aqui.</dd>
          {/if}
        </dl>
      </section>

      {#if layout === 'completo'}
        <section class="cx">
          <h3>Visão ao vivo</h3>
          {#if rodando && appStore.previewUrl}
            <img
              class="visao-img"
              src={appStore.previewUrl}
              alt="O que o programa está vendo agora"
            />
          {:else}
            <p class="mudo">
              {rodando
                ? 'Esperando a primeira foto…'
                : 'Aparece aqui enquanto o Automático estiver ligado.'}
            </p>
          {/if}
        </section>
      {/if}
    </aside>
  </div>

  <div class="auto-acoes">
    <button
      class="btn"
      type="button"
      disabled={!parado || previewLoading}
      onclick={() => void previewAuto()}
    >
      Pré-visualizar
    </button>
    <button class="btn principal" type="button" disabled={!parado} onclick={() => void startAuto()}>
      {rodando ? 'Ligado' : 'Iniciar'}
    </button>
  </div>

  {#if fieldError}
    <div class="erro-campo" role="alert">⚠ {fieldError}</div>
  {/if}

  {#if previewResult}
    <div class="auto-resultado">
      <h3>Pré-visualização</h3>
      {#if previewResult.erro}
        <p class="aviso">{previewResult.erro}</p>
      {:else}
        <p class="mudo">Levou {previewResult.ms} ms. Nada foi clicado.</p>
        {#if previewResult.img}
          <img
            class="visao-img"
            src={previewResult.img}
            alt="Captura com o que seria clicado"
          />
        {/if}
        {#if previewResult.hits.length > 0}
          <ul class="problemas">
            {#each previewResult.hits as hit (`${hit.label}:${hit.x}:${hit.y}`)}
              <li class="ok">
                ✔ {hit.label} — ({hit.x}, {hit.y})
                {#if hit.score != null && hit.score !== 1}
                  , confiança {hit.score.toFixed(2)}
                {/if}
              </li>
            {/each}
          </ul>
        {:else}
          <p class="aviso">Nenhum botão foi achado agora.</p>
        {/if}
      {/if}
    </div>
  {/if}
</div>
