import { describe, it, expect, vi } from 'vitest';
import { render, screen, fireEvent, waitFor } from '@testing-library/svelte';
import App from '../../App.svelte';
import ConfigPage from '../pages/ConfigPage.svelte';
import BotoesPage from '../pages/BotoesPage.svelte';
import HistoricoPage from '../pages/HistoricoPage.svelte';
import ConfirmDialog from '../components/ConfirmDialog.svelte';
import { appStore } from '../stores/app.svelte';
import { api } from '../api';

describe('Autoclick Svelte 5 UI', () => {
  it('renders all 8 navigation tabs and switches pages', async () => {
    render(App);
    const tabs = [
      'Gravar e Reproduzir',
      'Rotinas',
      'Automático',
      'Botões',
      'Ferramentas',
      'Histórico',
      'Jogos',
      'Configurações',
    ];
    for (const label of tabs) {
      expect(screen.getByRole('button', { name: label })).toBeInTheDocument();
    }
    await fireEvent.click(screen.getByRole('button', { name: 'Configurações' }));
    expect(await screen.findByText('Desempenho e Captura (Jogos)')).toBeInTheDocument();
  });

  it('saves perfil_cpu and captura_modo in ConfigPage', async () => {
    await appStore.refreshCore();
    render(ConfigPage);

    const cpuSelect = screen.getByLabelText('Perfil de CPU da Visão Computacional');
    const capSelect = screen.getByLabelText('Modo de captura de tela');
    await fireEvent.change(cpuSelect, { target: { value: 'leve' } });
    await fireEvent.change(capSelect, { target: { value: 'gdi' } });

    await fireEvent.click(screen.getByRole('button', { name: 'Salvar configurações' }));

    await waitFor(async () => {
      const cfg = JSON.parse(await api.getConfigJson()) as Record<string, unknown>;
      expect(cfg.perfil_cpu).toBe('leve');
      expect(cfg.captura_modo).toBe('gdi');
    });
  });

  it('creates a button and enables per-game undo in BotoesPage', async () => {
    render(BotoesPage);
    await screen.findByText('Jogar');

    await fireEvent.click(screen.getByRole('button', { name: '+ Novo botão' }));
    const nameInput = screen.getByLabelText('Nome da regra');
    await fireEvent.input(nameInput, { target: { value: 'Confirmar' } });
    await fireEvent.click(screen.getByRole('button', { name: 'Salvar botão' }));

    expect(await screen.findByText('Confirmar')).toBeInTheDocument();
    const undoBtn = screen.getByRole('button', { name: 'Desfazer' });
    expect(undoBtn).not.toBeDisabled();

    await fireEvent.click(undoBtn);
    await waitFor(() => {
      expect(screen.queryByText('Confirmar')).not.toBeInTheDocument();
    });
  });

  it('uses native <dialog> ConfirmDialog instead of window.confirm/alert', async () => {
    const confirmSpy = vi.spyOn(window, 'confirm').mockImplementation(() => true);
    const alertSpy = vi.spyOn(window, 'alert').mockImplementation(() => {});

    render(ConfirmDialog);
    render(HistoricoPage);

    await screen.findByText('automatico');
    await fireEvent.click(screen.getByRole('button', { name: 'Limpar histórico' }));

    const dlgBtn = await screen.findByRole('button', { name: 'Limpar tudo' });
    await fireEvent.click(dlgBtn);

    expect(await screen.findByText('Nenhuma sessão registrada neste período.')).toBeInTheDocument();
    expect(confirmSpy).not.toHaveBeenCalled();
    expect(alertSpy).not.toHaveBeenCalled();

    confirmSpy.mockRestore();
    alertSpy.mockRestore();
  });

  it('updates reactive store on AppEvent status, log, finished, and hotkey_conflicts', () => {
    appStore.handleEvent({
      kind: 'status',
      modo: 'automatico',
      rodando: true,
      pausado: false,
      segundos: 12.5,
      partida: 2,
      acoes: 7,
      ultimo: 'Jogar',
      etapa: null,
      escala: 1.0,
      avisos: 0,
    });
    expect(appStore.runStatus.running).toBe(true);
    expect(appStore.liveStatus.acoes).toBe(7);

    appStore.handleEvent({
      kind: 'hotkey_conflicts',
      conflicts: [{ action: 'parar', hotkey: 'F9', reason: 'em uso' }],
    });
    expect(appStore.hotkeyConflicts.length).toBe(1);

    appStore.handleEvent({ kind: 'finished', modo: 'automatico', motivo: 'fim' });
    expect(appStore.runStatus.running).toBe(false);
  });
});
