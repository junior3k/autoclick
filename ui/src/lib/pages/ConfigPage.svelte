<script lang="ts">
  import { onMount, type Snippet } from 'svelte';
  import { api, isTauri } from '../api';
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
  let revertingUpdate = $state(false);
  let diagCopied = $state(false);

  const tema = $derived(appStore.config.tema === 'claro' ? 'claro' : 'escuro');
  const coordenadas = $derived(
    appStore.config.coordenadas === 'topo' || appStore.config.coordenadas === 'oculto'
      ? appStore.config.coordenadas
      : 'rodape',
  );
  const perfilCpu = $derived(String(appStore.config.perfil_cpu ?? 'normal'));
  const capturaModo = $derived(String(appStore.config.captura_modo ?? 'auto'));
  const somTipo = $derived(String(appStore.config.som_tipo ?? 'sino'));
  const janelaVal = $derived(String(appStore.config.janela ?? '').trim());
  const janelaHint = $derived.by(() => {
    if (!janelaVal) {
      return 'Vazio: ao gravar o app usa a janela do seu primeiro clique.';
    }
    if (janelaVal.toLowerCase().startsWith('exe:')) {
      return `Reconhecendo pelo programa ${janelaVal.slice(4).trim() || '(vazio)'}.`;
    }
    return 'Reconhecendo pelo título.';
  });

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

  async function pickSoundFile() {
    if (isTauri) {
      const path = await api.cmdPickSoundFile();
      if (path) {
        await save('som_arquivo', path);
      }
      return;
    }
    const path = await appStore.askPrompt(
      'Arquivo de som (.wav)',
      'Informe o caminho do arquivo .wav:',
      {
        initialValue: String(appStore.config.som_arquivo ?? ''),
        placeholder: 'C:\\Sons\\aviso.wav',
        okLabel: 'Salvar',
      },
    );
    if (path !== null) {
      await save('som_arquivo', path.trim());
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

  async function revertUpdate() {
    const ok = await appStore.askConfirm(
      'Voltar à versão anterior',
      'Restaurar o executável da versão anterior e reiniciar?',
      { confirmLabel: 'Voltar', danger: true },
    );
    if (!ok) return;
    revertingUpdate = true;
    try {
      await api.cmdRevertUpdate();
      appStore.addLog('Versão anterior restaurada.');
    } catch (e) {
      appStore.addLog(String(e));
    } finally {
      revertingUpdate = false;
    }
  }

  async function copyDiagnostics() {
    const d = diag ?? (await api.getSystemDiagnostics().catch(() => null));
    if (!d) return;
    diag = d;
    const text = [
      `AutoClick Inteligente v${appStore.version}`,
      `Sistema: ${d.windows_version} (Build ${d.build_number})`,
      `WGC: ${d.wgc_supported ? 'Suportado' : 'Indisponível (GDI)'}`,
      `WebView2: ${d.webview2_version ?? 'Não detectado'}`,
      `Perfil CPU: ${perfilCpu}`,
      `Captura: ${capturaModo}`,
    ].join('\n');
    try {
      await navigator.clipboard.writeText(text);
      diagCopied = true;
      setTimeout(() => {
        diagCopied = false;
      }, 2000);
    } catch {
      appStore.addLog(text);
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

{#snippet cfgRow(title: string, help: string, control: Snippet, forId?: string)}
  {#if layout === 'lista'}
    <div class="cartao acao-config">
      <div class="ajuda">
        <b>{title}</b>
        {#if help}
          <div class="mudo">{help}</div>
        {/if}
      </div>
      <div class="cp-ctl">
        {@render control()}
      </div>
    </div>
  {:else}
    <div class="cp">
      {#if forId}
        <label for={forId}>{title}</label>
      {:else}
        <span>{title}</span>
      {/if}
      <div class="cp-ctl">
        {@render control()}
      </div>
      {#if help}
        <div class="dica">{help}</div>
      {/if}
    </div>
  {/if}
{/snippet}

{#snippet cfgCard(title: string, sub: string, body: Snippet)}
  {#if layout === 'lista'}
    <div class="mudo titulo-lista">{title}</div>
    {@render body()}
  {:else}
    <section class="cx">
      <h3>{title}</h3>
      {#if sub}
        <p class="sub">{sub}</p>
      {/if}
      {@render body()}
    </section>
  {/if}
{/snippet}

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
      {#snippet geralJogoBody()}
        {#snippet janelaCtl()}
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
        {/snippet}
        {@render cfgRow('Janela do programa ou jogo', janelaHint, janelaCtl, 'cfg-janela')}

        {#snippet checarJanelaCtl()}
          <label class="chave">
            <input
              id="cfg-checar-janela"
              type="checkbox"
              checked={Boolean(appStore.config.checar_janela ?? true)}
              onchange={(e) => void save('checar_janela', e.currentTarget.checked)}
            />
            <span class="trilho"></span>
          </label>
        {/snippet}
        {@render cfgRow(
          'Conferir a janela antes de clicar',
          'Traz a janela do jogo para a frente e só clica se ela estiver ativa. Recomendado.',
          checarJanelaCtl,
          'cfg-checar-janela',
        )}
      {/snippet}
      {@render cfgCard('Jogo', '', geralJogoBody)}

      {#snippet geralJanelaBody()}
        {#snippet bandejaCtl()}
          <label class="chave">
            <input
              id="cfg-bandeja"
              type="checkbox"
              checked={Boolean(appStore.config.icone_bandeja ?? true)}
              onchange={(e) => void save('icone_bandeja', e.currentTarget.checked)}
            />
            <span class="trilho"></span>
          </label>
        {/snippet}
        {@render cfgRow(
          'Ícone na bandeja',
          'Mostra um ícone perto do relógio com menu rápido para pausar, parar ou sair.',
          bandejaCtl,
          'cfg-bandeja',
        )}
      {/snippet}
      {@render cfgCard('Janela', '', geralJanelaBody)}

      {#snippet geralAparenciaBody()}
        {#snippet temaCtl()}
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
        {/snippet}
        {@render cfgRow('Tema', 'Cores da janela.', temaCtl)}

        {#snippet coordCtl()}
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
        {/snippet}
        {@render cfgRow('Coordenadas do mouse', 'Mostra a posição do mouse em tempo real.', coordCtl)}
      {/snippet}
      {@render cfgCard('Aparência', '', geralAparenciaBody)}

      {#snippet geralDesempenhoBody()}
        {#snippet cpuCtl()}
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
        {/snippet}
        {@render cfgRow(
          'Perfil de CPU',
          'Limita os núcleos usados pela visão para não derrubar o FPS do jogo em segundo plano.',
          cpuCtl,
        )}

        {#snippet capturaCtl()}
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
        {/snippet}
        {@render cfgRow(
          'Modo de captura',
          'WGC sem borda quando disponível; GDI é compatível com qualquer janela.',
          capturaCtl,
        )}
      {/snippet}
      {@render cfgCard('Desempenho e captura', '', geralDesempenhoBody)}
    {/if}

    {#if showSection('gravacao')}
      {#snippet gravacaoBody()}
        {#snippet atrasoCtl()}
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
        {/snippet}
        {@render cfgRow(
          'Contagem antes de gravar',
          'Tempo para você ir até o jogo. Na reprodução e nas rotinas também.',
          atrasoCtl,
          'cfg-atraso',
        )}

        {#snippet tecladoCtl()}
          <label class="chave">
            <input
              id="cfg-teclado"
              type="checkbox"
              checked={Boolean(appStore.config.teclado ?? true)}
              onchange={(e) => void save('teclado', e.currentTarget.checked)}
            />
            <span class="trilho"></span>
          </label>
        {/snippet}
        {@render cfgRow(
          'Gravar o teclado',
          'Registra também as teclas apertadas, não só o mouse.',
          tecladoCtl,
          'cfg-teclado',
        )}

        {#snippet rodaCtl()}
          <label class="chave">
            <input
              id="cfg-roda"
              type="checkbox"
              checked={Boolean(appStore.config.gravar_roda ?? true)}
              onchange={(e) => void save('gravar_roda', e.currentTarget.checked)}
            />
            <span class="trilho"></span>
          </label>
        {/snippet}
        {@render cfgRow(
          'Gravar a roda do mouse',
          'Registra também o scroll e o repete na reprodução.',
          rodaCtl,
          'cfg-roda',
        )}
      {/snippet}
      {@render cfgCard('Gravação', '', gravacaoBody)}

      {#snippet reproBody()}
        {#snippet velCtl()}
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
        {/snippet}
        {@render cfgRow('Velocidade', '1 = igual à gravação; 2 = o dobro; 0,5 = metade.', velCtl, 'cfg-vel')}

        {#snippet pausaLoopCtl()}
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
        {/snippet}
        {@render cfgRow(
          'Pausa entre voltas',
          'Espera entre uma volta e outra no modo repetir.',
          pausaLoopCtl,
          'cfg-pausa-loop',
        )}
      {/snippet}
      {@render cfgCard('Reprodução', '', reproBody)}
    {/if}

    {#if showSection('atalhos')}
      {#snippet atalhosBody()}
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

        {#snippet opostasCtl()}
          <input
            id="cfg-opostas"
            class="campo largo"
            type="text"
            value={String(appStore.config.teclas_opostas ?? 'w=s,a=d')}
            onchange={(e) => void save('teclas_opostas', e.currentTarget.value)}
          />
        {/snippet}
        {@render cfgRow(
          'Teclas opostas',
          'Pares usados pelo comando Inverso no editor de gravação.',
          opostasCtl,
          'cfg-opostas',
        )}
      {/snippet}
      {@render cfgCard(
        'Atalhos de teclado',
        'Funcionam mesmo com o jogo em primeiro plano. Clique em Mudar e aperte a nova tecla.',
        atalhosBody,
      )}
    {/if}

    {#if showSection('sons')}
      {#snippet sonsBody()}
        {#snippet somGravacaoCtl()}
          <div class="unid">
            <button class="btn" type="button" onclick={() => void api.playTestSound('gravar_inicio')}>
              Ouvir início
            </button>
            <button class="btn" type="button" onclick={() => void api.playTestSound('gravar_fim')}>
              Ouvir fim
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
        {/snippet}
        {@render cfgRow('Gravação', '', somGravacaoCtl, 'cfg-som-gravacao')}

        {#snippet somReproCtl()}
          <div class="unid">
            <button class="btn" type="button" onclick={() => void api.playTestSound('repro_inicio')}>
              Ouvir início
            </button>
            <button class="btn" type="button" onclick={() => void api.playTestSound('repro_fim')}>
              Ouvir fim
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
        {/snippet}
        {@render cfgRow('Reprodução e rotinas', '', somReproCtl, 'cfg-som-repro')}

        {#snippet somVoltaCtl()}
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
        {/snippet}
        {@render cfgRow('Fim de cada volta', '', somVoltaCtl, 'cfg-som-volta')}

        {#snippet somContagemCtl()}
          <div class="unid">
            <button class="btn" type="button" onclick={() => void api.playTestSound('tique')}>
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
        {/snippet}
        {@render cfgRow('Contagem inicial', '', somContagemCtl, 'cfg-som-contagem')}

        {#snippet notifCtl()}
          <label class="chave">
            <input
              id="cfg-notif"
              type="checkbox"
              checked={Boolean(appStore.config.notificar_windows ?? true)}
              onchange={(e) => void save('notificar_windows', e.currentTarget.checked)}
            />
            <span class="trilho"></span>
          </label>
        {/snippet}
        {@render cfgRow('Notificações do Windows', '', notifCtl, 'cfg-notif')}

        {#snippet somTipoCtl()}
          <div class="seg" role="radiogroup" aria-label="Estilo do som">
            {#each [['sino', 'Sino'], ['gota', 'Gota'], ['marimba', 'Marimba'], ['discreto', 'Discreto'], ['arquivo', 'Meu arquivo']] as [val, label] (val)}
              <button
                type="button"
                class:on={somTipo === val}
                role="radio"
                aria-checked={somTipo === val}
                onclick={() => void save('som_tipo', val)}
              >
                {label}
              </button>
            {/each}
          </div>
        {/snippet}
        {@render cfgRow('Estilo do som', '', somTipoCtl)}

        {#snippet somVolCtl()}
          <div class="unid">
            <input
              id="cfg-som-vol"
              class="campo"
              type="number"
              min="0"
              max="100"
              value={Math.round(Number(appStore.config.som_volume ?? 60))}
              onchange={(e) => void save('som_volume', Number(e.currentTarget.value))}
            />
            <span class="mudo">%</span>
          </div>
        {/snippet}
        {@render cfgRow('Volume', '', somVolCtl, 'cfg-som-vol')}

        {#if somTipo === 'arquivo'}
          {#snippet somArquivoCtl()}
            <div class="janela-campo">
              <input
                id="cfg-som-arquivo"
                class="campo largo"
                type="text"
                placeholder="Caminho do arquivo .wav…"
                value={String(appStore.config.som_arquivo ?? '')}
                onchange={(e) => void save('som_arquivo', e.currentTarget.value.trim())}
              />
              <button class="btn" type="button" onclick={() => void pickSoundFile()}>
                Escolher…
              </button>
            </div>
          {/snippet}
          {@render cfgRow('Meu arquivo .wav', '', somArquivoCtl, 'cfg-som-arquivo')}
        {/if}
      {/snippet}
      {@render cfgCard('Sons', 'Avisos suaves; nunca atrapalham o jogo.', sonsBody)}
    {/if}

    {#if showSection('jogos')}
      {#snippet jogosBody()}
        {#snippet detectarCtl()}
          <label class="chave">
            <input
              id="cfg-detectar"
              type="checkbox"
              checked={Boolean(appStore.config.detectar_jogo ?? true)}
              onchange={(e) => void save('detectar_jogo', e.currentTarget.checked)}
            />
            <span class="trilho"></span>
          </label>
        {/snippet}
        {@render cfgRow(
          'Detectar jogo automaticamente',
          'Alterna o perfil conforme os logs locais do Roblox.',
          detectarCtl,
          'cfg-detectar',
        )}
      {/snippet}
      {@render cfgCard('Jogos e ferramentas', '', jogosBody)}

      <FerramentasPanel />
    {/if}

    {#if showSection('manutencao')}
      {#snippet manutencaoAtuBody()}
        {#snippet atuAbrirCtl()}
          <label class="chave">
            <input
              id="cfg-atu-abrir"
              type="checkbox"
              checked={Boolean(appStore.config.atualizar_ao_abrir ?? true)}
              onchange={(e) => void save('atualizar_ao_abrir', e.currentTarget.checked)}
            />
            <span class="trilho"></span>
          </label>
        {/snippet}
        {@render cfgRow(
          'Procurar atualização ao abrir',
          'Só avisa; nunca instala sozinho.',
          atuAbrirCtl,
          'cfg-atu-abrir',
        )}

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
            {#if appStore.updateInfo?.reverter}
              <button
                class="btn leve"
                type="button"
                disabled={revertingUpdate}
                onclick={() => void revertUpdate()}
              >
                {revertingUpdate ? 'Voltando…' : 'Voltar à versão anterior'}
              </button>
            {/if}
          </div>
          {#if updateOffer}
            <div class="res" class:ok={!updateOffer.has_update && updateOffer.failures.length === 0}>
              {updateOffer.message}
            </div>
          {/if}
        </div>
      {/snippet}
      {@render cfgCard('Atualização', 'O programa confere a assinatura antes de instalar.', manutencaoAtuBody)}

      {#snippet diagBody()}
        {#if diag}
          <dl class="auto-dl">
            <dt>Sistema</dt>
            <dd>{diag.windows_version} (Build {diag.build_number})</dd>
            <dt>WGC</dt>
            <dd>{diag.wgc_supported ? 'Suportado' : 'Indisponível (usará GDI)'}</dd>
            <dt>WebView2</dt>
            <dd>{diag.webview2_version ?? 'Não detectado'}</dd>
          </dl>
          <div class="linha-atu" style="margin-top:10px">
            <button class="btn" type="button" onclick={() => void copyDiagnostics()}>
              {diagCopied ? 'Copiado!' : 'Copiar diagnóstico'}
            </button>
          </div>
        {:else}
          <p class="mudo">Carregando diagnóstico…</p>
        {/if}
      {/snippet}
      {@render cfgCard('Diagnóstico do sistema', '', diagBody)}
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
