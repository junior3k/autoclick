import { api, type AppEvent } from '../api';
import type {
  GameProfile,
  HotkeyConflict,
  RunStatusDto_Serialize,
  UpdateInfoDto,
} from '../bindings';

export type TabId =
  | 'gravar'
  | 'rotinas'
  | 'automatico'
  | 'botoes'
  | 'jogos'
  | 'historico'
  | 'config'
  | 'ajuda';

export type TemaId = 'escuro' | 'claro';
export type CoordPos = 'topo' | 'rodape' | 'oculto';

export interface ConfirmState {
  open: boolean;
  title: string;
  body: string;
  confirmLabel: string;
  danger: boolean;
  resolve: ((ok: boolean) => void) | null;
}

export interface PromptState {
  open: boolean;
  title: string;
  body: string;
  initialValue: string;
  placeholder: string;
  okLabel: string;
  resolve: ((value: string | null) => void) | null;
}

function applyThemeToDocument(tema: TemaId) {
  if (typeof document !== 'undefined') {
    document.documentElement.dataset.tema = tema;
  }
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
  consoleOpen = $state(false);
  consoleSummary = $state('Pronto.');
  mouseCoord = $state<{ x: number | null; y: number | null }>({ x: null, y: null });
  previewUrl = $state<string | null>(null);
  hotkeyConflicts = $state<HotkeyConflict[]>([]);
  updateInfo = $state<UpdateInfoDto | null>(null);
  novidadesRaw = $state<string | null>(null);

  confirm = $state<ConfirmState>({
    open: false,
    title: '',
    body: '',
    confirmLabel: 'Confirmar',
    danger: false,
    resolve: null,
  });

  prompt = $state<PromptState>({
    open: false,
    title: '',
    body: '',
    initialValue: '',
    placeholder: '',
    okLabel: 'Criar',
    resolve: null,
  });

  activeGameSlug = $derived(
    typeof this.config.jogo === 'string' && this.config.jogo ? this.config.jogo : 'geral',
  );

  tema = $derived<TemaId>(this.config.tema === 'claro' ? 'claro' : 'escuro');

  coordPos = $derived<CoordPos>(
    this.config.coordenadas === 'rodape' || this.config.coordenadas === 'oculto'
      ? this.config.coordenadas
      : 'topo',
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

  addLog(line: string) {
    const clean = line.trim();
    if (!clean) return;
    this.logs = [...this.logs.slice(-499), clean];
    this.consoleSummary = clean;
  }

  clearLogs() {
    this.logs = [];
    this.consoleSummary = 'Pronto.';
  }

  toast(text: string, _kind: 'info' | 'ok' | 'warn' | 'err' = 'info') {
    this.addLog(text);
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

  askPrompt(
    title: string,
    body: string,
    opts?: { initialValue?: string; placeholder?: string; okLabel?: string },
  ): Promise<string | null> {
    return new Promise((resolve) => {
      this.prompt = {
        open: true,
        title,
        body,
        initialValue: opts?.initialValue ?? '',
        placeholder: opts?.placeholder ?? '',
        okLabel: opts?.okLabel ?? 'Criar',
        resolve,
      };
    });
  }

  resolvePrompt(value: string | null) {
    const cb = this.prompt.resolve;
    this.prompt = { ...this.prompt, open: false, resolve: null };
    cb?.(value);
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
    applyThemeToDocument(this.config.tema === 'claro' ? 'claro' : 'escuro');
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
    if (patch.tema === 'claro' || patch.tema === 'escuro') {
      applyThemeToDocument(patch.tema);
    }
    if (res.conflicts.length > 0) {
      this.hotkeyConflicts = res.conflicts;
      this.addLog(`${res.conflicts.length} atalho(s) em conflito.`);
    } else if (
      Object.keys(patch).some((k) => k.startsWith('atalho_')) &&
      this.hotkeyConflicts.length > 0
    ) {
      this.hotkeyConflicts = await api.listHotkeyConflicts();
    }
    return res;
  }

  async switchGame(slug: string) {
    await api.cmdSwitchGame(slug);
    const cfgRaw = await api.getConfigJson();
    this.config = JSON.parse(cfgRaw) as Record<string, unknown>;
    applyThemeToDocument(this.config.tema === 'claro' ? 'claro' : 'escuro');
    this.addLog(`Jogo ativo: ${slug}`);
  }

  handleEvent(ev: AppEvent) {
    switch (ev.kind) {
      case 'log':
      case 'live_event': {
        const line = ev.kind === 'log' ? `[${ev.source}] ${ev.line}` : ev.line;
        this.addLog(line);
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
        this.addLog(`${ev.modo}: ${ev.motivo}`);
        break;
      case 'hotkey_conflicts':
        this.hotkeyConflicts = ev.conflicts;
        break;
      case 'hotkey_triggered':
        break;
      case 'preview_updated':
        this.previewUrl = ev.url;
        break;
    }
  }
}

export const appStore = new AppStore();
