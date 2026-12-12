import { expect, test } from '@playwright/test';

test('restored original UI navigates all 8 pages, toggles themes, console, and modals cleanly', async ({
  page,
}) => {
  const errors: string[] = [];
  page.on('pageerror', (err) => errors.push(err.message));
  page.on('console', (msg) => {
    if (msg.type() === 'error') errors.push(msg.text());
  });

  await page.goto('/');

  // Shell & Gravar page
  await expect(page.locator('.marca')).toContainText('Autoclick');
  await expect(page.locator('#estado-texto')).toHaveText('Parado');
  await expect(page.getByRole('heading', { name: 'Gravar' })).toBeVisible();
  await expect(page.locator('.pg')).toBeVisible();
  await expect(page.locator('.novos .importar')).toHaveCount(2);

  // Collapsible console
  const consoleBtn = page.locator('#console-barra');
  await expect(consoleBtn).toHaveAttribute('aria-expanded', 'false');
  await consoleBtn.click();
  await expect(consoleBtn).toHaveAttribute('aria-expanded', 'true');
  await consoleBtn.click();

  // Create script via PromptDialog and open EditorGravacaoModal
  await page.getByRole('button', { name: 'Criar', exact: true }).click();
  await page.locator('dialog[open] input.campo').fill('teste_e2e');
  await page.locator('dialog[open] button[data-ok]').click();
  await expect(page.locator('.lista')).toContainText('teste_e2e');

  await page.getByRole('button', { name: 'Editar' }).first().click();
  await expect(page.locator('dialog.ed[open]')).toBeVisible();
  await page.locator('dialog.ed[open]').getByRole('button', { name: 'Fechar' }).click();

  // Navigate through remaining pages
  await page.locator('nav.lateral').getByRole('button', { name: 'Rotinas' }).click();
  await expect(page.getByRole('heading', { name: 'Rotinas' })).toBeVisible();

  await page.locator('nav.lateral').getByRole('button', { name: 'Automático' }).click();
  await expect(page.getByRole('heading', { name: 'Automático' })).toBeVisible();
  await expect(page.locator('.modo.on')).toBeVisible();
  await expect(page.locator('.vis .seg button')).toHaveCount(2);

  await page.locator('nav.lateral').getByRole('button', { name: 'Botões' }).click();
  await expect(page.getByRole('heading', { name: 'Botões' })).toBeVisible();

  await page.locator('nav.lateral').getByRole('button', { name: 'Jogos' }).click();
  await expect(page.getByRole('heading', { name: 'Jogos', exact: true })).toBeVisible();

  await page.locator('nav.lateral').getByRole('button', { name: 'Histórico' }).click();
  await expect(page.getByRole('heading', { name: 'Histórico' })).toBeVisible();
  await expect(page.getByLabel('Ações por dia nos últimos 7 dias')).toBeVisible();

  // Configurações: theme toggle + CPU profile + capture mode + tabs
  await page.locator('nav.lateral').getByRole('button', { name: 'Configurações' }).click();
  await expect(page.getByRole('heading', { name: 'Configurações' })).toBeVisible();
  await expect(page.locator('.chave > .trilho').first()).toBeVisible();

  await page.getByRole('radio', { name: 'Claro' }).click();
  await expect(page.locator('html')).toHaveAttribute('data-tema', 'claro');
  await page.getByRole('radio', { name: 'Escuro' }).click();
  await expect(page.locator('html')).toHaveAttribute('data-tema', 'escuro');

  await page.getByRole('radio', { name: 'Leve' }).click();
  await page.getByRole('radio', { name: 'WGC' }).click();

  await page.getByRole('tab', { name: 'Atalhos' }).click();
  await expect(page.getByText('Pausar / Continuar')).toBeVisible();

  // Ajuda full page
  await page.locator('nav.lateral').getByRole('button', { name: 'Ajuda' }).click();
  await expect(page.getByRole('heading', { name: 'Ajuda' })).toBeVisible();
  await page.getByRole('button', { name: 'Desempenho e captura' }).click();
  await expect(page.getByRole('heading', { name: 'Desempenho e captura' })).toBeVisible();

  expect(errors).toEqual([]);
});
