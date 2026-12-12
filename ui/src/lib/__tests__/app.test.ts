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
    expect(screen.getAllByText('Pronto.').length).toBeGreaterThan(0);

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

    await fireEvent.click(screen.getByRole('button', { name: 'Layout em lista' }));
    await waitFor(() => {
      expect(document.querySelectorAll('.cartao.acao-config').length).toBeGreaterThan(0);
    });
    await fireEvent.click(screen.getByRole('button', { name: 'Layout em abas' }));
  });

  it('shows/hides #pausar and #parar by run state and updates #cx/#cy mouse tracker', async () => {
    render(App);

    const pausar = document.getElementById('pausar') as HTMLButtonElement;
    const parar = document.getElementById('parar') as HTMLButtonElement;
    expect(pausar.hidden).toBe(true);
    expect(parar.hidden).toBe(true);

    // Default coordenadas is 'rodape' -> inside .console-barra
    expect(document.querySelector('.console-barra #coord')).toBeInTheDocument();
    appStore.handleEvent({ kind: 'mouse', x: 412, y: 289 });
    await waitFor(() => {
      expect(document.getElementById('cx')?.textContent).toBe('412');
      expect(document.getElementById('cy')?.textContent).toBe('289');
    });

    await appStore.saveConfig({ coordenadas: 'topo' });
    await waitFor(() => {
      expect(document.querySelector('.topo #coord')).toBeInTheDocument();
    });

    await appStore.saveConfig({ coordenadas: 'oculto' });
    await waitFor(() => {
      expect(document.getElementById('coord')).not.toBeInTheDocument();
    });

    appStore.handleEvent({
      kind: 'status',
      modo: 'reproduzir',
      rodando: true,
      pausado: false,
      segundos: 1,
      partida: 0,
      acoes: 1,
      ultimo: null,
      etapa: null,
      escala: null,
      avisos: 0,
    });
    await waitFor(() => {
      expect(pausar.hidden).toBe(false);
      expect(parar.hidden).toBe(false);
    });

    appStore.handleEvent({
      kind: 'status',
      modo: 'gravar',
      rodando: true,
      pausado: false,
      segundos: 1,
      partida: 0,
      acoes: 0,
      ultimo: null,
      etapa: null,
      escala: null,
      avisos: 0,
    });
    await waitFor(() => {
      expect(pausar.hidden).toBe(true);
      expect(parar.hidden).toBe(false);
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

  it('displays Histórico KPIs, 7-day chart, and clears via inline confirmation', async () => {
    render(App);

    await fireEvent.click(screen.getByRole('button', { name: 'Histórico' }));
    await waitFor(() => {
      expect(screen.getByRole('heading', { name: 'Histórico' })).toBeInTheDocument();
      expect(screen.getByLabelText('Ações por dia nos últimos 7 dias')).toBeInTheDocument();
    });
    expect(document.querySelectorAll('.barras > div')).toHaveLength(7);

    await fireEvent.click(screen.getByRole('button', { name: 'Limpar histórico' }));
    expect(screen.getByText('Apagar todas as sessões?')).toBeInTheDocument();
    await fireEvent.click(screen.getByRole('button', { name: 'Apagar' }));
    await waitFor(() => {
      expect(screen.getByText(/Ainda não há sessões/i)).toBeInTheDocument();
    });
  });

  it('formats footer logs without source prefix, parses wait countdown, and preserves last log on finished', async () => {
    render(App);

    appStore.handleEvent({
      kind: 'log',
      source: 'automatico',
      line: '▶ Automático (Imagem) ligado.',
    });
    await waitFor(() => {
      const text = document.getElementById('console-resumo')?.textContent ?? '';
      expect(text).toContain('▶ Automático (Imagem) ligado.');
      expect(text).not.toContain('[automatico]');
    });

    appStore.handleEvent({
      kind: 'log',
      source: 'rotina',
      line: '  esperando 15 s',
    });
    await waitFor(() => {
      const text = document.getElementById('console-resumo')?.textContent ?? '';
      expect(text).toContain('Esperando');
      expect(text).toContain('15');
    });

    appStore.handleEvent({
      kind: 'log',
      source: 'automatico',
      line: 'Fim. Total de ações: 0',
    });
    appStore.handleEvent({
      kind: 'finished',
      modo: 'automatico',
      motivo: 'parado',
    });
    await waitFor(() => {
      const text = document.getElementById('console-resumo')?.textContent ?? '';
      expect(text).toContain('Fim. Total de ações: 0');
      expect(text).not.toContain('automatico: parado');
    });
  });
});
