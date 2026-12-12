<script lang="ts">
  import { onMount } from 'svelte';
  import { api } from '../api';
  import type { SystemDiagnostics_Serialize, UpdateCheckDto } from '../bindings';
  import { appStore } from '../stores/app.svelte';
  import HotkeyInput from '../components/HotkeyInput.svelte';
  import EscolherJanelaModal from '../components/EscolherJanelaModal.svelte';
  import FerramentasPanel from '../components/FerramentasPanel.svelte';

  type CfgTab = 'geral' | 'gravacao' | 'atalhos' | 'sons' | 'jogos' | 'manutencao';

  const ABAS: [CfgTab, string][] = [
    ['geral', 'Geral'],
    ['gravacao', 'Gravação'],
    ['atalhos', 'Atalhos'],
    ['sons', 'Avisos e sons'],
    ['jogos', 'Jogos'],
    ['manutencao', 'Manutenção'],
  ];

  let aba = $state<CfgTab>('geral');
  let layout = $state<'abas' | 'lista'>('abas');
  let windowPickerOpen = $state(false);
  let fieldError = $state('');
  let diag = $state<SystemDiagnostics_Serialize | null>(null);
  let updateOffer = $state<UpdateCheckDto | null>(null);
  let checkingUpdate = $state(false);
  let installingUpdate = $state(false);

  const tema = $derived(appStore.config.tema === 'claro' ? 'claro' : 'escuro');
  const coordenadas = $derived(
    appStore.config.coordenadas === 'rodape' || appStore.config.coordenadas === 'oculto'
      ? appStore.config.coordenadas
      : 'topo',
  );
  const perfilCpu = $derived(String(appStore.config.perfil_cpu ?? 'normal'));
  const capturaModo = $derived(String(appStore.config.captura_modo ?? 'auto'));

  function conflictFor(action: string): string {
    return appStore.hotkeyConflicts.find((c) => c.action === action)?.reason ?? '';
  }

  async function save(key: string, val: unknown) {
    fieldError = '';
    try {
      await appStore.saveConfig({ [key]: val });
    } catch (e) {
      fieldError = String(e);
      appStore.addLog(fieldError);
    }
  }

  async function checkUpdates() {
    checkingUpdate = true;
    try {
      updateOffer = await api.cmdCheckUpdates();
      appStore.addLog(updateOffer.message);
    } catch (e) {
      appStore.addLog(String(e));
    } finally {
      checkingUpdate = false;
    }
  }

  async function installUpdate() {
    if (!updateOffer) return;
    installingUpdate = true;
    try {
      await api.cmdInstallUpdate(updateOffer);
      appStore.addLog('Atualização instalada. Reinicie o aplicativo se solicitado.');
    } catch (e) {
      appStore.addLog(String(e));
    } finally {
      installingUpdate = false;
    }
  }

  onMount(() => {
    void api
      .getSystemDiagnostics()
      .then((d) => {
        diag = d;
      })
      .catch(() => {});
  });

  const showSection = (id: CfgTab) => layout === 'lista' || aba === id;
</script>

<div class="pg">
  <div class="cfg-topo">
    <h1>Configurações</h1>
    <div class="vis">
      <div class="seg">
        <button
          type="button"
          class:on={layout === 'abas'}
          title="Layout em abas"
          aria-label="Layout em abas"
          aria-pressed={layout === 'abas'}
          onclick={() => {
            layout = 'abas';
          }}
        >
          <svg viewBox="0 0 24 24" aria-hidden="true">
            <rect x="3" y="4" width="18" height="16" rx="2" />
            <path d="M3 9h18M9 9v11" />
          </svg>
        </button>
        <button
          type="button"
          class:on={layout === 'lista'}
          title="Layout em lista"
          aria-label="Layout em lista"
          aria-pressed={layout === 'lista'}
          onclick={() => {
            layout = 'lista';
          }}
        >
          <svg viewBox="0 0 24 24" aria-hidden="true">
            <path d="M4 7h16M4 12h16M4 17h16" />
          </svg>
        </button>
      </div>
    </div>
  </div>

  {#if layout === 'abas'}
    <div class="abas" role="tablist" aria-label="Seções de configuração">
      {#each ABAS as [id, label] (id)}
        <button
          type="button"
          role="tab"
          aria-selected={aba === id}
          class:on={aba === id}
          onclick={() => {
            aba = id;
          }}
        >
          {label}
        </button>
      {/each}
    </div>
  {/if}

  {#if fieldError}
    <div class="erro-campo" role="alert">⚠ {fieldError}</div>
  {/if}

  <div class="aba-corpo">
    {#if showSection('geral')}
      <section class="cx">
        <h3>Jogo</h3>

        <div class="cp">
          <label for="cfg-janela">Janela do programa ou jogo</label>
          <div class="cp-ctl">
            <div class="janela-campo">
              <input
                id="cfg-janela"
                class="campo largo"
                type="text"
                placeholder="Bloco de Notas, Chrome, o nome do jogo…"
                value={String(appStore.config.janela ?? '')}
                onchange={(e) => void save('janela', e.currentTarget.value.trim())}
              />
              <button
                class="btn pri"
                type="button"
                onclick={() => (windowPickerOpen = true)}
              >
                Escolher janela…
              </button>
            </div>
          </div>
          <div class="dica">
            Parte do título basta. Deixando vazio, ao gravar o app usa a janela do seu primeiro clique.
          </div>
        </div>

        <div class="cp">
          <label for="cfg-checar-janela">Conferir a janela antes de clicar</label>
          <div class="cp-ctl">
            <label class="chave">
              <input
                id="cfg-checar-janela"
                type="checkbox"
                checked={Boolean(appStore.config.checar_janela ?? true)}
                onchange={(e) => void save('checar_janela', e.currentTarget.checked)}
              />
              <span class="trilho"></span>
            </label>
          </div>
          <div class="dica">
            Traz a janela do jogo para a frente e só clica se ela estiver ativa. Recomendado.
          </div>
        </div>
      </section>

      <section class="cx">
        <h3>Janela</h3>
        <div class="cp">
          <label for="cfg-bandeja">Ícone na bandeja</label>
          <div class="cp-ctl">
            <label class="chave">
              <input
                id="cfg-bandeja"
                type="checkbox"
                checked={Boolean(appStore.config.icone_bandeja ?? true)}
                onchange={(e) => void save('icone_bandeja', e.currentTarget.checked)}
              />
              <span class="trilho"></span>
            </label>
          </div>
          <div class="dica">
            Mostra um ícone perto do relógio com menu rápido para pausar, parar ou sair.
          </div>
        </div>
      </section>

      <section class="cx">
        <h3>Aparência</h3>

        <div class="cp">
          <span>Tema</span>
          <div class="cp-ctl">
            <div class="seg" role="radiogroup" aria-label="Tema">
              <button
                type="button"
                class:on={tema === 'escuro'}
                role="radio"
                aria-checked={tema === 'escuro'}
                onclick={() => void save('tema', 'escuro')}
              >
                Escuro
              </button>
              <button
                type="button"
                class:on={tema === 'claro'}
                role="radio"
                aria-checked={tema === 'claro'}
                onclick={() => void save('tema', 'claro')}
              >
                Claro
              </button>
            </div>
          </div>
          <div class="dica">Cores da janela.</div>
        </div>

        <div class="cp">
          <span>Coordenadas do mouse</span>
          <div class="cp-ctl">
            <div class="seg" role="radiogroup" aria-label="Coordenadas do mouse">
              <button
                type="button"
                class:on={coordenadas === 'topo'}
                role="radio"
                aria-checked={coordenadas === 'topo'}
                onclick={() => void save('coordenadas', 'topo')}
              >
                Topo
              </button>
              <button
                type="button"
                class:on={coordenadas === 'rodape'}
                role="radio"
                aria-checked={coordenadas === 'rodape'}
                onclick={() => void save('coordenadas', 'rodape')}
              >
                Rodapé
              </button>
              <button
                type="button"
                class:on={coordenadas === 'oculto'}
                role="radio"
                aria-checked={coordenadas === 'oculto'}
                onclick={() => void save('coordenadas', 'oculto')}
              >
                Não mostrar
              </button>
            </div>
          </div>
          <div class="dica">Mostra a posição do mouse em tempo real.</div>
        </div>
      </section>

      <section class="cx">
        <h3>Desempenho e captura</h3>

        <div class="cp">
          <span>Perfil de CPU</span>
          <div class="cp-ctl">
            <div class="seg" role="radiogroup" aria-label="Perfil de CPU">
              <button
                type="button"
                class:on={perfilCpu === 'leve'}
                role="radio"
                aria-checked={perfilCpu === 'leve'}
                onclick={() => void save('perfil_cpu', 'leve')}
              >
                Leve
              </button>
              <button
                type="button"
                class:on={perfilCpu === 'normal'}
                role="radio"
                aria-checked={perfilCpu === 'normal'}
                onclick={() => void save('perfil_cpu', 'normal')}
              >
                Normal
              </button>
              <button
                type="button"
                class:on={perfilCpu === 'rapido'}
                role="radio"
                aria-checked={perfilCpu === 'rapido'}
                onclick={() => void save('perfil_cpu', 'rapido')}
              >
                Rápido
              </button>
            </div>
          </div>
          <div class="dica">
            Limita os núcleos usados pela visão para não derrubar o FPS do jogo em segundo plano.
          </div>
        </div>

        <div class="cp">
          <span>Modo de captura</span>
          <div class="cp-ctl">
            <div class="seg" role="radiogroup" aria-label="Modo de captura">
              <button
                type="button"
                class:on={capturaModo === 'auto'}
                role="radio"
                aria-checked={capturaModo === 'auto'}
                onclick={() => void save('captura_modo', 'auto')}
              >
                Automático
              </button>
              <button
                type="button"
                class:on={capturaModo === 'wgc'}
                role="radio"
                aria-checked={capturaModo === 'wgc'}
                onclick={() => void save('captura_modo', 'wgc')}
              >
                WGC
              </button>
              <button
                type="button"
                class:on={capturaModo === 'gdi'}
                role="radio"
                aria-checked={capturaModo === 'gdi'}
                onclick={() => void save('captura_modo', 'gdi')}
              >
                GDI
              </button>
            </div>
          </div>
          <div class="dica">
            WGC sem borda quando disponível; GDI é compatível com qualquer janela.
          </div>
        </div>
      </section>
    {/if}

    {#if showSection('gravacao')}
      <section class="cx">
        <h3>Gravação</h3>

        <div class="cp">
          <label for="cfg-atraso">Contagem antes de gravar</label>
          <div class="cp-ctl">
            <div class="unid">
              <input
                id="cfg-atraso"
                class="campo"
                type="number"
                min="0"
                max="60"
                value={Number(appStore.config.atraso ?? 3)}
                onchange={(e) => void save('atraso', Number(e.currentTarget.value))}
              />
              <span class="mudo">s</span>
            </div>
          </div>
          <div class="dica">Tempo para você ir até o jogo. Na reprodução e nas rotinas também.</div>
        </div>

        <div class="cp">
          <label for="cfg-teclado">Gravar o teclado</label>
          <div class="cp-ctl">
            <label class="chave">
              <input
                id="cfg-teclado"
                type="checkbox"
                checked={Boolean(appStore.config.teclado ?? true)}
                onchange={(e) => void save('teclado', e.currentTarget.checked)}
              />
              <span class="trilho"></span>
            </label>
          </div>
          <div class="dica">Registra também as teclas apertadas, não só o mouse.</div>
        </div>

        <div class="cp">
          <label for="cfg-roda">Gravar a roda do mouse</label>
          <div class="cp-ctl">
            <label class="chave">
              <input
                id="cfg-roda"
                type="checkbox"
                checked={Boolean(appStore.config.gravar_roda ?? true)}
                onchange={(e) => void save('gravar_roda', e.currentTarget.checked)}
              />
              <span class="trilho"></span>
            </label>
          </div>
          <div class="dica">Registra também o scroll e o repete na reprodução.</div>
        </div>
      </section>

      <section class="cx">
        <h3>Reprodução</h3>

        <div class="cp">
          <label for="cfg-vel">Velocidade</label>
          <div class="cp-ctl">
            <div class="unid">
              <input
                id="cfg-vel"
                class="campo"
                type="number"
                min="0.1"
                max="5"
                step="0.1"
                value={Number(appStore.config.velocidade ?? 1)}
                onchange={(e) => void save('velocidade', Number(e.currentTarget.value))}
              />
              <span class="mudo">×</span>
            </div>
          </div>
          <div class="dica">1 = igual à gravação; 2 = o dobro; 0,5 = metade.</div>
        </div>

        <div class="cp">
          <label for="cfg-pausa-loop">Pausa entre voltas</label>
          <div class="cp-ctl">
            <div class="unid">
              <input
                id="cfg-pausa-loop"
                class="campo"
                type="number"
                min="0"
                max="3600"
                step="0.5"
                value={Number(appStore.config.pausa_loop ?? 1)}
                onchange={(e) => void save('pausa_loop', Number(e.currentTarget.value))}
              />
              <span class="mudo">s</span>
            </div>
          </div>
          <div class="dica">Espera entre uma volta e outra no modo repetir.</div>
        </div>
      </section>
    {/if}

    {#if showSection('atalhos')}
      <section class="cx">
        <h3>Atalhos de teclado</h3>
        <p class="sub">
          Funcionam mesmo com o jogo em primeiro plano. Clique em Mudar e aperte a nova tecla.
        </p>

        <HotkeyInput
          label="Pausar / continuar"
          help="Pausa a reprodução e continua de onde parou."
          value={String(appStore.config.atalho_pausar ?? 'F8')}
          defaultValue="F8"
          conflict={conflictFor('pausar')}
          onchange={(v) => void save('atalho_pausar', v)}
        />
        <HotkeyInput
          label="Parar"
          help="Para a gravação ou a reprodução."
          value={String(appStore.config.atalho_parar ?? 'F9')}
          defaultValue="F9"
          conflict={conflictFor('parar')}
          onchange={(v) => void save('atalho_parar', v)}
        />
        <HotkeyInput
          label="Iniciar / parar gravação"
          help="Age no script marcado na página Gravar; apertar de novo termina."
          value={String(appStore.config.atalho_gravar ?? 'F10')}
          defaultValue="F10"
          conflict={conflictFor('gravar')}
          onchange={(v) => void save('atalho_gravar', v)}
        />
        <HotkeyInput
          label="Iniciar / parar reprodução"
          help="Reproduz o script marcado; apertar de novo para."
          value={String(appStore.config.atalho_reproduzir ?? 'F11')}
          defaultValue="F11"
          conflict={conflictFor('reproduzir')}
          onchange={(v) => void save('atalho_reproduzir', v)}
        />
        <HotkeyInput
          label="Próximo passo (editor de script)"
          help="Com o editor aberto e o jogo à frente, executa o próximo evento e avança a seleção."
          value={String(appStore.config.atalho_passo ?? 'F6')}
          defaultValue="F6"
          conflict={conflictFor('passo')}
          onchange={(v) => void save('atalho_passo', v)}
        />

        <div class="cp">
          <label for="cfg-opostas">Teclas opostas</label>
          <div class="cp-ctl">
            <input
              id="cfg-opostas"
              class="campo largo"
              type="text"
              value={String(appStore.config.teclas_opostas ?? 'w=s,a=d')}
              onchange={(e) => void save('teclas_opostas', e.currentTarget.value)}
            />
          </div>
          <div class="dica">Pares usados pelo comando Inverso no editor de gravação.</div>
        </div>
      </section>
    {/if}

    {#if showSection('sons')}
      <section class="cx">
        <h3>Sons</h3>
        <p class="sub">Avisos suaves; nunca atrapalham o jogo.</p>

        <div class="cp">
          <label for="cfg-som-volta">Fim de cada volta</label>
          <div class="cp-ctl">
            <div class="unid">
              <button class="btn" type="button" onclick={() => void api.playTestSound('volta')}>
                Ouvir
              </button>
              <label class="chave">
                <input
                  id="cfg-som-volta"
                  type="checkbox"
                  checked={Boolean(appStore.config.som_volta ?? false)}
                  onchange={(e) => void save('som_volta', e.currentTarget.checked)}
                />
                <span class="trilho"></span>
              </label>
            </div>
          </div>
        </div>

        <div class="cp">
          <label for="cfg-som-gravacao">Gravação</label>
          <div class="cp-ctl">
            <div class="unid">
              <button class="btn" type="button" onclick={() => void api.playTestSound('gravacao')}>
                Ouvir
              </button>
              <label class="chave">
                <input
                  id="cfg-som-gravacao"
                  type="checkbox"
                  checked={Boolean(appStore.config.som_gravacao ?? true)}
                  onchange={(e) => void save('som_gravacao', e.currentTarget.checked)}
                />
                <span class="trilho"></span>
              </label>
            </div>
          </div>
        </div>

        <div class="cp">
          <label for="cfg-som-repro">Reprodução e rotinas</label>
          <div class="cp-ctl">
            <div class="unid">
              <button
                class="btn"
                type="button"
                onclick={() => void api.playTestSound('reproducao')}
              >
                Ouvir
              </button>
              <label class="chave">
                <input
                  id="cfg-som-repro"
                  type="checkbox"
                  checked={Boolean(appStore.config.som_reproducao ?? false)}
                  onchange={(e) => void save('som_reproducao', e.currentTarget.checked)}
                />
                <span class="trilho"></span>
              </label>
            </div>
          </div>
        </div>

        <div class="cp">
          <label for="cfg-som-contagem">Contagem inicial</label>
          <div class="cp-ctl">
            <div class="unid">
              <button class="btn" type="button" onclick={() => void api.playTestSound('contagem')}>
                Ouvir
              </button>
              <label class="chave">
                <input
                  id="cfg-som-contagem"
                  type="checkbox"
                  checked={Boolean(appStore.config.som_contagem ?? false)}
                  onchange={(e) => void save('som_contagem', e.currentTarget.checked)}
                />
                <span class="trilho"></span>
              </label>
            </div>
          </div>
        </div>

        <div class="cp">
          <label for="cfg-notif">Notificações do Windows</label>
          <div class="cp-ctl">
            <label class="chave">
              <input
                id="cfg-notif"
                type="checkbox"
                checked={Boolean(appStore.config.notificar_windows ?? true)}
                onchange={(e) => void save('notificar_windows', e.currentTarget.checked)}
              />
              <span class="trilho"></span>
            </label>
          </div>
        </div>

        <div class="cp">
          <label for="cfg-som-tipo">Estilo do som</label>
          <div class="cp-ctl">
            <select
              id="cfg-som-tipo"
              class="sel"
              value={String(appStore.config.som_tipo ?? 'sino')}
              onchange={(e) => void save('som_tipo', e.currentTarget.value)}
            >
              <option value="sino">Sino</option>
              <option value="gota">Gota</option>
              <option value="marimba">Marimba</option>
              <option value="discreto">Discreto</option>
              <option value="arquivo">Meu arquivo</option>
            </select>
          </div>
        </div>

        <div class="cp">
          <label for="cfg-som-vol">Volume ({Math.round(Number(appStore.config.som_volume ?? 60))}%)</label>
          <div class="cp-ctl">
            <input
              id="cfg-som-vol"
              type="range"
              min="0"
              max="100"
              value={Number(appStore.config.som_volume ?? 60)}
              onchange={(e) => void save('som_volume', Number(e.currentTarget.value))}
            />
          </div>
        </div>
      </section>
    {/if}

    {#if showSection('jogos')}
      <section class="cx">
        <h3>Jogos e ferramentas</h3>
        <div class="cp">
          <label for="cfg-detectar">Detectar jogo automaticamente</label>
          <div class="cp-ctl">
            <label class="chave">
              <input
                id="cfg-detectar"
                type="checkbox"
                checked={Boolean(appStore.config.detectar_jogo ?? true)}
                onchange={(e) => void save('detectar_jogo', e.currentTarget.checked)}
              />
              <span class="trilho"></span>
            </label>
          </div>
          <div class="dica">Alterna o perfil conforme os logs locais do Roblox.</div>
        </div>
      </section>

      <FerramentasPanel />
    {/if}

    {#if showSection('manutencao')}
      <section class="cx">
        <h3>Atualização</h3>
        <p class="sub">O programa confere a assinatura antes de instalar.</p>

        <div class="cp">
          <label for="cfg-atu-abrir">Procurar atualização ao abrir</label>
          <div class="cp-ctl">
            <label class="chave">
              <input
                id="cfg-atu-abrir"
                type="checkbox"
                checked={Boolean(appStore.config.atualizar_ao_abrir ?? true)}
                onchange={(e) => void save('atualizar_ao_abrir', e.currentTarget.checked)}
              />
              <span class="trilho"></span>
            </label>
          </div>
          <div class="dica">Só avisa; nunca instala sozinho.</div>
        </div>

        <div class="atu" style="margin-top:14px">
          <div class="ver">Versão instalada: v{appStore.version}</div>
          <div class="linha-atu">
            <button
              class="btn"
              type="button"
              disabled={checkingUpdate}
              onclick={() => void checkUpdates()}
            >
              {checkingUpdate ? 'Procurando…' : 'Procurar atualização'}
            </button>
            {#if updateOffer?.has_update}
              <button
                class="btn pri"
                type="button"
                disabled={installingUpdate}
                onclick={() => void installUpdate()}
              >
                {installingUpdate ? 'Instalando…' : `Instalar a versão ${updateOffer.version}`}
              </button>
            {/if}
          </div>
          {#if updateOffer}
            <div class="res" class:ok={!updateOffer.has_update && updateOffer.failures.length === 0}>
              {updateOffer.message}
            </div>
          {/if}
        </div>
      </section>

      <section class="cx">
        <h3>Diagnóstico do sistema</h3>
        {#if diag}
          <dl class="auto-dl">
            <dt>Sistema</dt>
            <dd>{diag.windows_version} (Build {diag.build_number})</dd>
            <dt>WGC</dt>
            <dd>{diag.wgc_supported ? 'Suportado' : 'Indisponível (usará GDI)'}</dd>
            <dt>WebView2</dt>
            <dd>{diag.webview2_version ?? 'Não detectado'}</dd>
          </dl>
        {:else}
          <p class="mudo">Carregando diagnóstico…</p>
        {/if}
      </section>
    {/if}
  </div>
</div>

<EscolherJanelaModal
  open={windowPickerOpen}
  onchoose={(title) => void save('janela', title)}
  onclose={() => {
    windowPickerOpen = false;
  }}
/>
