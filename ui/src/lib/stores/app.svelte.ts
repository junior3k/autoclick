import { api, type AppEvent } from '../api';
import type { GameProfile, HotkeyConflict, RunStatusDto_Serialize, UpdateInfoDto } from '../bindings';

export type TabId =
  | 'gravar'
  | 'rotinas'
  | 'automatico'
  | 'botoes'
  | 'ferramentas'
  | 'historico'
  | 'jogos'
  | 'config';

export interface ToastItem {
  id: number;
  kind: 'info' | 'ok' | 'warn' | 'err';
  text: string;
}

export interface ConfirmState {
  open: boolean;
  title: string;
  body: string;
  confirmLabel: string;
  danger: boolean;
  resolve: ((ok: boolean) => void) | null;
}

class AppStore {
  activeTab = $state<TabId>('gravar');
  version = $state('0.43.0');
  config = $state<Record<string, unknown>>({});
  games = $state<GameProfile[]>([]);
  runStatus = $state<RunStatusDto_Serialize>({ running: false, paused: false, mode: null });
  liveStatus = $state<{
    segundos: number;
    partida: number;
    acoes: number;
    ultimo: string | null;
    etapa: string | null;
    escala: number | null;
    avisos: number;
  }>({
    segundos: 0,
    partida: 0,
    acoes: 0,
    ultimo: null,
    etapa: null,
    escala: null,
    avisos: 0,
  });
  logs = $state<string[]>([]);
  toasts = $state<ToastItem[]>([]);
  hotkeyConflicts = $state<HotkeyConflict[]>([]);
  updateInfo = $state<UpdateInfoDto | null>(null);
  novidadesRaw = $state<string | null>(null);
  helpOpen = $state(false);
  confirm = $state<ConfirmState>({
    open: false,
    title: '',
    body: '',
    confirmLabel: 'Confirmar',
    danger: false,
    resolve: null,
  });

  #nextToastId = 1;

  activeGameSlug = $derived(
    typeof this.config.jogo === 'string' && this.config.jogo ? this.config.jogo : 'geral',
  );

  stopKeyLabel = $derived(
    typeof this.config.atalho_parar === 'string' && this.config.atalho_parar
      ? this.config.atalho_parar
      : 'F9',
  );

  pauseKeyLabel = $derived(
    typeof this.config.atalho_pausar === 'string' && this.config.atalho_pausar
      ? this.config.atalho_pausar
      : 'F8',
  );

  toast(text: string, kind: ToastItem['kind'] = 'info') {
    const id = this.#nextToastId++;
    this.toasts = [...this.toasts, { id, kind, text }];
    setTimeout(() => {
      this.toasts = this.toasts.filter((t) => t.id !== id);
    }, 4000);
  }

  dismissToast(id: number) {
    this.toasts = this.toasts.filter((t) => t.id !== id);
  }

  askConfirm(
    title: string,
    body: string,
    opts?: { confirmLabel?: string; danger?: boolean },
  ): Promise<boolean> {
    return new Promise((resolve) => {
      this.confirm = {
        open: true,
        title,
        body,
        confirmLabel: opts?.confirmLabel ?? 'Confirmar',
        danger: opts?.danger ?? false,
        resolve,
      };
    });
  }

  resolveConfirm(ok: boolean) {
    const cb = this.confirm.resolve;
    this.confirm = { ...this.confirm, open: false, resolve: null };
    cb?.(ok);
  }

  async refreshCore() {
    const [cfgRaw, gamesList, status, ver, upd, nov] = await Promise.all([
      api.getConfigJson(),
      api.cmdListGames(),
      api.getRunStatus(),
      api.getAppVersion(),
      api.cmdGetUpdateInfo(),
      api.cmdGetNovidades(),
    ]);
    this.config = JSON.parse(cfgRaw) as Record<string, unknown>;
    this.games = gamesList;
    this.runStatus = status;
    this.version = ver;
    this.updateInfo = upd;
    if (nov) this.novidadesRaw = nov;
    await api.cmdAppReady();
  }

  async saveConfig(patch: Record<string, unknown>) {
    const res = await api.saveConfigJson(JSON.stringify(patch));
    this.config = { ...this.config, ...patch };
    if (res.conflicts.length > 0) {
      this.hotkeyConflicts = res.conflicts;
      this.toast(`${res.conflicts.length} atalho(s) em conflito.`, 'warn');
    }
    return res;
  }

  async switchGame(slug: string) {
    await api.cmdSwitchGame(slug);
    const cfgRaw = await api.getConfigJson();
    this.config = JSON.parse(cfgRaw) as Record<string, unknown>;
    this.toast(`Jogo ativo: ${slug}`, 'ok');
  }

  handleEvent(ev: AppEvent) {
    switch (ev.kind) {
      case 'log':
      case 'live_event': {
        const line = ev.kind === 'log' ? `[${ev.source}] ${ev.line}` : ev.line;
        this.logs = [...this.logs.slice(-199), line];
        break;
      }
      case 'status':
        this.runStatus = {
          running: ev.rodando,
          paused: ev.pausado,
          mode: ev.modo,
        };
        this.liveStatus = {
          segundos: ev.segundos,
          partida: ev.partida,
          acoes: ev.acoes,
          ultimo: ev.ultimo,
          etapa: ev.etapa,
          escala: ev.escala,
          avisos: ev.avisos,
        };
        break;
      case 'finished':
        this.runStatus = { running: false, paused: false, mode: null };
        this.toast(`${ev.modo}: ${ev.motivo}`, 'info');
        break;
      case 'hotkey_conflicts':
        this.hotkeyConflicts = ev.conflicts;
        break;
      case 'hotkey_triggered':
        break;
      case 'preview_updated':
        break;
    }
  }
}

export const appStore = new AppStore();
