import { test, expect } from '@playwright/test';

test.describe('Autoclick Svelte 5 UI E2E', () => {
  test('navigates all 8 pages, updates settings, edits scripts, buttons, history, and help', async ({
    page,
  }) => {
    const errors: string[] = [];
    page.on('pageerror', (err) => errors.push(err.message));

    await page.goto('/');
    await expect(page.getByText('Autoclick inteligente', { exact: true })).toBeVisible();

    // 1. Gravar e Reproduzir: create script and open EditorGravacaoModal
    await page.getByLabel('Nome do novo script').fill('farm_e2e');
    await page.getByRole('button', { name: 'Criar script' }).click();
    await page.getByRole('button', { name: 'Editar eventos' }).click();
    await expect(page.getByRole('dialog')).toBeVisible();
    await page.getByRole('button', { name: 'Fechar', exact: true }).click();

    // 2. Rotinas
    await page.getByRole('button', { name: 'Rotinas' }).click();
    await expect(page.getByText('Etapas da rotina')).toBeVisible();

    // 3. Automático
    await page.getByRole('button', { name: 'Automático' }).click();
    await expect(page.getByText('Modo Automático (Visão / OCR)')).toBeVisible();

    // 4. Botões: add button + undo
    await page.getByRole('button', { name: 'Botões' }).click();
    await page.getByRole('button', { name: '+ Novo botão' }).click();
    await page.getByLabel('Nome da regra').fill('E2EBotao');
    await page.getByRole('button', { name: 'Salvar botão' }).click();
    await expect(page.getByText('E2EBotao', { exact: true })).toBeVisible();
    await page.getByRole('button', { name: 'Desfazer' }).click();
    await expect(page.getByText('E2EBotao', { exact: true })).not.toBeVisible();

    // 5. Ferramentas
    await page.getByRole('button', { name: 'Ferramentas' }).click();
    await page.getByRole('button', { name: 'Capturar tela' }).click();
    await page.getByRole('button', { name: 'Testar visão' }).click();
    await expect(page.getByText(/Jogar \(94%\)/)).toBeVisible();

    // 6. Jogos
    await page.getByRole('button', { name: 'Jogos' }).click();
    await expect(page.getByText('Perfis cadastrados')).toBeVisible();

    // 7. Configurações: CPU profile, capture mode, diagnostics
    await page.getByRole('button', { name: 'Configurações' }).click();
    await page.getByLabel('Perfil de CPU da Visão Computacional').selectOption('leve');
    await page.getByLabel('Modo de captura de tela').selectOption('gdi');
    await page.getByRole('button', { name: 'Salvar configurações' }).click();
    await page.getByRole('button', { name: 'Coletar diagnóstico' }).click();
    await expect(page.getByText(/WGC suportado:/)).toBeVisible();

    // 8. Histórico: clear via native <dialog>
    await page.getByRole('button', { name: 'Histórico' }).click();
    await page.getByRole('button', { name: 'Limpar histórico' }).click();
    await page.getByRole('button', { name: 'Limpar tudo' }).click();
    await expect(page.getByText('Nenhuma sessão registrada neste período.')).toBeVisible();

    // 9. Ajuda modal
    await page.getByRole('button', { name: 'Ajuda' }).click();
    await expect(page.getByText('Ajuda rápida — Autoclick inteligente')).toBeVisible();
    await page.getByRole('button', { name: 'Fechar', exact: true }).click();

    expect(errors).toEqual([]);
  });
});
