<script lang="ts">
  import { onMount } from 'svelte';
  import { api } from '../api';
  import type { ScriptInfo } from '../bindings';
  import { appStore } from '../stores/app.svelte';
  import EditorGravacaoModal from '../components/EditorGravacaoModal.svelte';

  let scripts = $state<ScriptInfo[]>([]);
  let selected = $state<string | null>(null);
  let loopMode = $state<'uma' | 'n' | 'loop'>('uma');
  let repeatCount = $state(3);
  let menuOpenFor = $state<string | null>(null);
  let editingScript = $state<string | null>(null);
  let loading = $state(false);

  const parado = $derived(!appStore.runStatus.running);
  const gravando = $derived(
    appStore.runStatus.running && appStore.runStatus.mode === 'gravar',
  );
  const currentScript = $derived(scripts.find((s) => s.nome === selected) ?? null);
  const gravado = $derived(Boolean(currentScript && currentScript.eventos > 0));

  function fmtTempo(seg: number): string {
    if (seg < 60) return `${Math.round(seg)} s`;
    const m = Math.floor(seg / 60);
    const s = Math.round(seg % 60);
    return s ? `${m} min ${s} s` : `${m} min`;
  }

  function resumoScript(s: ScriptInfo): string {
    if (!s.eventos) return 'ainda sem gravação';
    return `${s.eventos} ${s.eventos === 1 ? 'evento' : 'eventos'} · ${fmtTempo(s.segundos)}`;
  }

  const quantoTexto = $derived(
    loopMode === 'loop'
      ? 'sem parar, até você apertar'
      : loopMode === 'n'
        ? `${repeatCount} ${repeatCount === 1 ? 'vez' : 'vezes'}`
        : 'uma vez',
  );

  async function refreshScripts() {
    loading = true;
    try {
      const list = await api.cmdListScripts();
      scripts = list;
      if (!selected || !list.some((s) => s.nome === selected)) {
        selected = list[0]?.nome ?? null;
      }
    } catch (e) {
      appStore.addLog(String(e));
    } finally {
      loading = false;
    }
  }

  $effect(() => {
    void appStore.activeGameSlug;
    void refreshScripts();
  });

  onMount(() => {
    void refreshScripts();
  });

  async function createScript() {
    const nome = await appStore.askPrompt(
      'Novo script',
      'Dê um nome ao script. Ele vira um arquivo na pasta de gravações.',
      { placeholder: 'ex.: farm_principal', okLabel: 'Criar' },
    );
    if (!nome) return;
    try {
      const created = await api.cmdCreateScript(nome);
      selected = created;
      await refreshScripts();
      appStore.addLog(`Script "${created}" criado.`);
    } catch (e) {
      appStore.addLog(String(e));
    }
  }

  async function importScript() {
    const path = await appStore.askPrompt(
      'Importar script',
      'Informe o caminho completo do arquivo .json para importar.',
      { placeholder: 'C:\\caminho\\script.json', okLabel: 'Importar' },
    );
    if (!path) return;
    try {
      const imported = await api.cmdImportScript(path);
      selected = imported;
      await refreshScripts();
      appStore.addLog(`Script "${imported}" importado.`);
    } catch (e) {
      appStore.addLog(String(e));
    }
  }

  async function startRecording() {
    if (gravando) {
      await api.stopRun();
      return;
    }
    if (!selected) {
      await createScript();
      if (!selected) return;
    }
    if (currentScript && currentScript.eventos > 0) {
      const ok = await appStore.askConfirm(
        `Substituir a gravação de “${selected}”?`,
        `Já existe uma gravação com ${resumoScript(currentScript)}. Uma cópia de segurança é guardada antes de substituir.`,
        { confirmLabel: 'Substituir', danger: true },
      );
      if (!ok) return;
    }
    try {
      await api.cmdStartRecording({
        script: selected,
        duracao: null,
        atraso: Number(appStore.config.atraso ?? 3),
        janela:
          typeof appStore.config.janela === 'string' && appStore.config.janela
            ? appStore.config.janela
            : null,
        teclado: Boolean(appStore.config.teclado ?? true),
        roda: Boolean(appStore.config.gravar_roda ?? true),
      });
    } catch (e) {
      appStore.addLog(String(e));
    }
  }

  async function startPlayback() {
    if (!selected) return;
    const loopCount = loopMode === 'uma' ? 1 : loopMode === 'n' ? Math.max(1, repeatCount) : 0;
    try {
      await api.cmdStartPlayback({
        script: selected,
        velocidade: Number(appStore.config.velocidade ?? 1),
        atraso: Number(appStore.config.atraso ?? 3),
        loop_count: loopCount,
        pausa_loop: Number(appStore.config.pausa_loop ?? 1),
        janela:
          typeof appStore.config.janela === 'string' && appStore.config.janela
            ? appStore.config.janela
            : null,
        checar_janela: Boolean(appStore.config.checar_janela ?? true),
        teclas: Boolean(appStore.config.teclado ?? true),
        auto_detect: Boolean(appStore.config.detectar_jogo ?? true),
      });
    } catch (e) {
      appStore.addLog(String(e));
    }
  }

  async function duplicateScript(name: string) {
    menuOpenFor = null;
    try {
      const copy = await api.cmdDuplicateScript(name);
      if (copy) selected = copy;
      await refreshScripts();
    } catch (e) {
      appStore.addLog(String(e));
    }
  }

  async function renameScript(name: string) {
    menuOpenFor = null;
    const novo = await appStore.askPrompt(
      'Renomear script',
      'O nome novo vale também nas rotinas que usam este script.',
      { initialValue: name, okLabel: 'Renomear' },
    );
    if (!novo || novo === name) return;
    try {
      const renamed = await api.cmdRenameScript(name, novo);
      if (selected === name) selected = renamed;
      await refreshScripts();
    } catch (e) {
      appStore.addLog(String(e));
    }
  }

  async function generateRules(name: string) {
    menuOpenFor = null;
    try {
      const msgs = await api.cmdGenerateRulesFromScript(name, false);
      appStore.addLog(msgs.join(' ') || `Regras geradas a partir de "${name}".`);
    } catch (e) {
      appStore.addLog(String(e));
    }
  }

  async function deleteScript(name: string) {
    menuOpenFor = null;
    const ok = await appStore.askConfirm(
      `Apagar “${name}”?`,
      'Uma cópia de segurança (.bak) fica na pasta, caso você mude de ideia.',
      { confirmLabel: 'Apagar', danger: true },
    );
    if (!ok) return;
    try {
      await api.cmdDeleteScript(name);
      await refreshScripts();
    } catch (e) {
      appStore.addLog(String(e));
    }
  }
</script>

<div class="pg">
  <h1>Gravar</h1>

  <section class="cartao acao">
    <button
      class="btn rec grande botao-acao"
      type="button"
      disabled={!(parado || gravando)}
      onclick={startRecording}
    >
      <svg class="i" viewBox="0 0 16 16" aria-hidden="true">
        <path
          d={gravando
            ? 'M4 4h8v8H4z'
            : 'M8 3a5 5 0 1 0 0 10A5 5 0 0 0 8 3z'}
        />
      </svg>
      {gravando ? 'Gravando…' : 'Gravar'}
    </button>
    <div class="ajuda">
      <b>{selected ? `Gravar em “${selected}”` : 'Gravar um script novo'}</b>
      <div class="mudo">
        {#if gravando}
          Faça o que quer gravar e aperte {appStore.stopKeyLabel} para terminar.
        {:else if selected}
          {gravado
            ? `Substitui a gravação atual; guardamos uma cópia antes. ${appStore.stopKeyLabel} termina.`
            : `Contagem de ${Number(appStore.config.atraso ?? 3)} segundos, depois ${appStore.stopKeyLabel} termina.`}
        {:else}
          Vamos pedir um nome e começar a gravar.
        {/if}
      </div>
    </div>
  </section>

  <section class="cartao acao">
    <button
      class="btn pri grande botao-acao"
      type="button"
      disabled={!(parado && gravado)}
      onclick={startPlayback}
    >
      <svg class="i" viewBox="0 0 16 16" aria-hidden="true">
        <path d="M4 2.5v11l9-5.5z" />
      </svg>
      Reproduzir
    </button>
    <div class="ajuda">
      <b>{selected ? `Reproduzir “${selected}”` : 'Reproduzir'}</b>
      <div class="mudo">
        {#if gravado}
          Toca {quantoTexto}. {appStore.stopKeyLabel} para tudo, {appStore.pauseKeyLabel} pausa.
        {:else}
          Grave este script primeiro.
        {/if}
      </div>
    </div>
    <div class="seg" role="group" aria-label="Repetição">
      <button
        type="button"
        class:on={loopMode === 'uma'}
        aria-pressed={loopMode === 'uma'}
        disabled={!parado}
        onclick={() => {
          loopMode = 'uma';
        }}
      >
        1 vez
      </button>
      <button
        type="button"
        class:on={loopMode === 'n'}
        aria-pressed={loopMode === 'n'}
        disabled={!parado}
        onclick={() => {
          loopMode = 'n';
        }}
      >
        N vezes
      </button>
      <button
        type="button"
        class:on={loopMode === 'loop'}
        aria-pressed={loopMode === 'loop'}
        disabled={!parado}
        onclick={() => {
          loopMode = 'loop';
        }}
      >
        Loop
      </button>
      {#if loopMode === 'n'}
        <input
          class="campo"
          type="number"
          min="1"
          max="9999"
          aria-label="Número de voltas"
          disabled={!parado}
          bind:value={repeatCount}
        />
      {/if}
    </div>
  </section>

  <div class="mudo titulo-lista">Seus scripts</div>
  <div class="lista" role="radiogroup" aria-label="Script">
    {#if loading && scripts.length === 0}
      <div class="vazio">Carregando scripts…</div>
    {:else if scripts.length === 0}
      <div class="vazio">Nenhum script ainda. Grave o primeiro ou importe um arquivo.</div>
    {:else}
      {#each scripts as s (s.nome)}
        {@const escolhido = selected === s.nome}
        {@const aberto = menuOpenFor === s.nome}
        <div
          class="linha"
          class:atual={escolhido}
          role="radio"
          aria-checked={escolhido}
          tabindex="0"
          onclick={() => {
            if (parado && !escolhido) selected = s.nome;
          }}
          onkeydown={(e) => {
            if ((e.key === 'Enter' || e.key === ' ') && e.target === e.currentTarget) {
              e.preventDefault();
              if (parado) selected = s.nome;
            }
          }}
        >
          <span class="marca-radio"></span>
          <b>{s.nome}</b>
          <span class="mudo">{resumoScript(s)}</span>
          <span class="grupo">
            <button
              class="btn"
              type="button"
              onclick={(e) => {
                e.stopPropagation();
                editingScript = s.nome;
              }}
            >
              Editar
            </button>
            <button
              class="btn"
              type="button"
              aria-label={`Mais ações de ${s.nome}`}
              aria-expanded={aberto}
              disabled={!parado}
              onclick={(e) => {
                e.stopPropagation();
                menuOpenFor = aberto ? null : s.nome;
              }}
            >
              <svg class="i" viewBox="0 0 16 16" aria-hidden="true">
                <path
                  d="M3 6.5a1.5 1.5 0 1 1 0 3 1.5 1.5 0 0 1 0-3zm5 0a1.5 1.5 0 1 1 0 3 1.5 1.5 0 0 1 0-3zm5 0a1.5 1.5 0 1 1 0 3 1.5 1.5 0 0 1 0-3z"
                />
              </svg>
            </button>
          </span>

          {#if aberto}
            <div class="menu" role="menu">
              <button
                type="button"
                role="menuitem"
                onclick={(e) => {
                  e.stopPropagation();
                  void duplicateScript(s.nome);
                }}
              >
                Duplicar
              </button>
              <button
                type="button"
                role="menuitem"
                onclick={(e) => {
                  e.stopPropagation();
                  void renameScript(s.nome);
                }}
              >
                Renomear
              </button>
              <button
                type="button"
                role="menuitem"
                onclick={(e) => {
                  e.stopPropagation();
                  void generateRules(s.nome);
                }}
              >
                Gerar regras
              </button>
              <button
                class="risco"
                type="button"
                role="menuitem"
                onclick={(e) => {
                  e.stopPropagation();
                  void deleteScript(s.nome);
                }}
              >
                Apagar
              </button>
            </div>
          {/if}
        </div>
      {/each}
    {/if}

    <div class="novos">
      <button
        class="importar"
        type="button"
        disabled={!parado}
        onclick={() => void createScript()}
      >
        Criar
      </button>
      <button
        class="importar"
        type="button"
        disabled={!parado}
        onclick={() => void importScript()}
      >
        Importar
      </button>
    </div>
  </div>
</div>

<EditorGravacaoModal
  scriptName={editingScript}
  onclose={() => {
    editingScript = null;
  }}
  onsaved={() => void refreshScripts()}
/>
