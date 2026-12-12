import { fireEvent, render, screen, waitFor, within } from '@testing-library/svelte';
import { beforeEach, describe, expect, it } from 'vitest';
import App from '../../App.svelte';
import { appStore } from '../stores/app.svelte';

describe('Autoclick restored original UI', () => {
  beforeEach(() => {
    appStore.activeTab = 'gravar';
    appStore.consoleOpen = false;
    appStore.clearLogs();
    document.documentElement.dataset.tema = 'escuro';
  });

  it('renders original sidebar, topbar, and collapsible console', async () => {
    render(App);

    await waitFor(() => {
      expect(screen.getByText('Autoclick')).toBeInTheDocument();
    });

    const nav = screen.getByRole('navigation', { name: 'Menu' });
    for (const label of [
      'Gravar',
      'Rotinas',
      'Automático',
      'Botões',
      'Jogos',
      'Histórico',
      'Configurações',
      'Ajuda',
    ]) {
      expect(within(nav).getByRole('button', { name: label })).toBeInTheDocument();
    }

    expect(screen.getByText('Parado')).toBeInTheDocument();
    expect(screen.getByText('Pronto.')).toBeInTheDocument();

    expect(document.querySelector('.pg')).toBeInTheDocument();
    expect(document.querySelector('.novos .importar')).toBeInTheDocument();

    const consoleToggle = screen.getByRole('button', { name: /Mensagens/i });
    expect(consoleToggle).toHaveAttribute('aria-expanded', 'false');
    await fireEvent.click(consoleToggle);
    expect(consoleToggle).toHaveAttribute('aria-expanded', 'true');
  });

  it('switches themes and persists cpu profile and capture mode in Configurações', async () => {
    render(App);

    await fireEvent.click(screen.getByRole('button', { name: 'Configurações' }));

    await waitFor(() => {
      expect(screen.getByRole('heading', { name: 'Configurações' })).toBeInTheDocument();
    });

    expect(document.querySelector('.vis .seg button')).toBeInTheDocument();
    expect(document.querySelector('.chave > .trilho')).toBeInTheDocument();

    await fireEvent.click(screen.getByRole('radio', { name: 'Claro' }));
    await waitFor(() => {
      expect(document.documentElement.dataset.tema).toBe('claro');
    });

    await fireEvent.click(screen.getByRole('radio', { name: 'Escuro' }));
    await waitFor(() => {
      expect(document.documentElement.dataset.tema).toBe('escuro');
    });

    await fireEvent.click(screen.getByRole('radio', { name: 'Leve' }));
    await fireEvent.click(screen.getByRole('radio', { name: 'WGC' }));

    await waitFor(() => {
      expect(appStore.config.perfil_cpu).toBe('leve');
      expect(appStore.config.captura_modo).toBe('wgc');
    });
  });

  it('navigates to Ajuda full page and switches topics', async () => {
    render(App);

    await fireEvent.click(screen.getByRole('button', { name: 'Ajuda' }));
    await waitFor(() => {
      expect(screen.getByRole('heading', { name: 'Ajuda' })).toBeInTheDocument();
      expect(screen.getByRole('heading', { name: 'Primeiros passos' })).toBeInTheDocument();
    });

    await fireEvent.click(screen.getByRole('button', { name: 'Desempenho e captura' }));
    await waitFor(() => {
      expect(screen.getByRole('heading', { name: 'Desempenho e captura' })).toBeInTheDocument();
    });
  });

  it('displays Histórico KPIs, 7-day chart, and clears via native dialog', async () => {
    render(App);

    await fireEvent.click(screen.getByRole('button', { name: 'Histórico' }));
    await waitFor(() => {
      expect(screen.getByRole('heading', { name: 'Histórico' })).toBeInTheDocument();
      expect(screen.getByLabelText('Ações por dia nos últimos 7 dias')).toBeInTheDocument();
    });

    await fireEvent.click(screen.getByRole('button', { name: 'Limpar histórico' }));
    const dialog = await screen.findByRole('dialog', { name: 'Limpar histórico?' });
    await fireEvent.click(within(dialog).getByRole('button', { name: 'Limpar' }));
    await waitFor(() => {
      expect(screen.getByText(/Ainda não há sessões/i)).toBeInTheDocument();
    });
  });
});
