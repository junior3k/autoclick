<script lang="ts">
  import { api } from '../api';
  import type { ButtonsOverview_Serialize } from '../bindings';
  import Modal from '../components/Modal.svelte';
  import { appStore } from '../stores/app.svelte';

  let overview = $state<ButtonsOverview_Serialize | null>(null);
  let editOpen = $state(false);
  let editName = $state('');
  let editFields = $state<Record<string, string>>({});

  $effect(() => {
    void appStore.activeGameSlug;
    void refreshButtons();
  });

  async function refreshButtons() {
    overview = await api.cmdGetButtonsOverview();
  }

  async function openEdit(name: string) {
    editName = name;
    editFields = await api.cmdGetButtonFields(name);
    if (!editFields.acao) editFields.acao = 'clicar';
    if (!editFields.confianca) editFields.confianca = '0.8';
    editOpen = true;
  }

  function openNew() {
    editName = '';
    editFields = { acao: 'clicar', imagem: '', confianca: '0.8', auto_detect: 'padrão' };
    editOpen = true;
  }

  async function saveButton() {
    const name = editName.trim();
    if (!name) return;
    try {
      const errs = await api.cmdSaveButtonFields(name, editFields);
      if (errs.length > 0) {
        appStore.toast(errs.join('; '), 'warn');
        return;
      }
      editOpen = false;
      await refreshButtons();
      appStore.toast(`Botão "${name}" salvo.`, 'ok');
    } catch (e) {
      appStore.toast(String(e), 'err');
    }
  }

  async function deleteButton(name: string) {
    const ok = await appStore.askConfirm(
      'Remover regra de botão',
      `Deseja remover "${name}"?`,
      { confirmLabel: 'Remover', danger: true },
    );
    if (!ok) return;
    await api.cmdDeleteButtonRule(name);
    await refreshButtons();
  }

  async function undoEdit() {
    const did = await api.cmdUndoButtonsEdit();
    if (did) {
      await refreshButtons();
      appStore.toast('Alteração desfeita.', 'info');
    }
  }
</script>

<div class="card">
  <div class="row" style="justify-content: space-between; margin-bottom: 12px;">
    <h2 style="margin: 0;">Botões cadastrados ({overview?.jogo ?? appStore.activeGameSlug})</h2>
    <div class="row">
      <button type="button" onclick={undoEdit} disabled={!overview?.pode_desfazer}>
        Desfazer
      </button>
      <button type="button" class="primary" onclick={openNew}>+ Novo botão</button>
    </div>
  </div>

  {#if !overview || overview.botoes.length === 0}
    <p class="muted">Nenhum botão cadastrado para este jogo.</p>
  {:else}
    <table>
      <thead>
        <tr>
          <th>Nome</th>
          <th>Resumo</th>
          <th>Imagem</th>
          <th>Regra</th>
          <th></th>
        </tr>
      </thead>
      <tbody>
        {#each overview.botoes as btn (btn.nome)}
          <tr>
            <td><strong>{btn.nome}</strong></td>
            <td class="muted">{btn.resumo || '—'}</td>
            <td>
              <span class="badge {btn.tem_imagem ? 'ok' : 'warn'}">
                {btn.tem_imagem ? 'PNG ok' : 'Sem PNG'}
              </span>
            </td>
            <td>
              <span class="badge {btn.tem_regra ? 'ok' : ''}">
                {btn.tem_regra ? 'Configurada' : 'Padrão'}
              </span>
            </td>
            <td style="text-align: right;">
              <button type="button" onclick={() => openEdit(btn.nome)}>Editar</button>
              <button type="button" class="danger" onclick={() => deleteButton(btn.nome)}>
                Remover
              </button>
            </td>
          </tr>
        {/each}
      </tbody>
    </table>
  {/if}
</div>

<Modal bind:open={editOpen} title={editName ? `Botão: ${editName}` : 'Novo botão'}>
  <div class="grid-2" style="margin-bottom: 14px;">
    <div class="field">
      <label for="btn-name">Nome da regra</label>
      <input id="btn-name" type="text" bind:value={editName} placeholder="Ex: Jogar" />
    </div>
    <div class="field">
      <label for="btn-acao">Ação</label>
      <select id="btn-acao" bind:value={editFields.acao}>
        <option value="clicar">clicar</option>
        <option value="arrastar">arrastar</option>
        <option value="inicio">inicio</option>
        <option value="ancora">ancora</option>
        <option value="marcador">marcador</option>
        <option value="erro">erro</option>
      </select>
    </div>
    <div class="field">
      <label for="btn-img">Arquivo PNG</label>
      <input id="btn-img" type="text" bind:value={editFields.imagem} placeholder="jogar.png" />
    </div>
    <div class="field">
      <label for="btn-conf">Confiança</label>
      <input id="btn-conf" type="text" bind:value={editFields.confianca} placeholder="0.8" />
    </div>
    <div class="field">
      <label for="btn-auto">Auto-detect na reprodução</label>
      <select id="btn-auto" bind:value={editFields.auto_detect}>
        <option value="padrão">padrão</option>
        <option value="sim">sim</option>
        <option value="não">não</option>
      </select>
    </div>
  </div>
  <div class="row" style="justify-content: flex-end;">
    <button type="button" onclick={() => (editOpen = false)}>Cancelar</button>
    <button type="button" class="primary" onclick={saveButton}>Salvar botão</button>
  </div>
</Modal>
