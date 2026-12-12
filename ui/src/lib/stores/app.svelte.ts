import { api, isTauri, type AppEvent } from '../api';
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

export interface LogEntry {
  hora: string;
  texto: string;
}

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

export function formatCountdown(seconds: number): string {
  const t = Math.max(0, Math.ceil(seconds));
  const hh = Math.floor(t / 3600);
  const mm = Math.floor((t % 3600) / 60);
  const ss = t % 60;
  const d = (n: number) => String(n).padStart(2, '0');
  return hh > 0 ? `${d(hh)}:${d(mm)}:${d(ss)}` : mm > 0 ? `${d(mm)}:${d(ss)}` : d(ss);
}

const VALID_TABS: TabId[] = [
  'gravar',
  'rotinas',
  'automatico',
  'botoes',
  'jogos',
  'historico',
  'config',
  'ajuda',
];

function initialTab(): TabId {
  try {
    const hash = typeof location !== 'undefined' ? location.hash.slice(1) : '';
    if (VALID_TABS.includes(hash as TabId)) return hash as TabId;
    const saved = typeof sessionStorage !== 'undefined' ? sessionStorage.getItem('pagina') : '';
    if (VALID_TABS.includes(saved as TabId)) return saved as TabId;
  } catch {
    // ignore storage errors
  }
  return 'gravar';
}

class AppStore {
  activeTab = $state<TabId>(initialTab());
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

  logEntries = $state<LogEntry[]>([]);
  logs = $derived(this.logEntries.map((l) => `[${l.hora}] ${l.texto}`));
  waitUntilMs = $state<number | null>(null);
  consoleOpen = $state(false);

  mouseCoord = $state<{ x: number | null; y: number | null }>({ x: null, y: null });
  previewUrl = $state<string | null>(null);
  hotkeyConflicts = $state<HotkeyConflict[]>([]);
  updateInfo = $state<UpdateInfoDto | null>(null);
  novidadesRaw = $state<string | null>(null);

  // Persisted Gravar page selection (like v0.42.3 `lembrado`) for F10/F11 & tab switching
  selectedScript = $state<string | null>(null);
  loopMode = $state<'uma' | 'n' | 'loop'>('uma');
  repeatCount = $state(3);

  lastFinishedSeq = $state(0);
  editorStepSignal = $state(0);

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
    this.config.coordenadas === 'topo' || this.config.coordenadas === 'oculto'
      ? this.config.coordenadas
      : 'rodape',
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

  setTab(tab: TabId) {
    this.activeTab = tab;
    try {
      if (typeof sessionStorage !== 'undefined') sessionStorage.setItem('pagina', tab);
      if (typeof history !== 'undefined') history.replaceState(null, '', `#${tab}`);
    } catch {
      // ignore
    }
  }

  addLog(line: string) {
    const clean = line.trim();
    if (!clean) return;
    const waitMatch = /^\s*esperando\s+(\d+(?:\.\d+)?)\s+s\s*$/i.exec(clean);
    if (waitMatch) {
      this.waitUntilMs = Date.now() + Number(waitMatch[1]) * 1000;
    }
    const hora = new Date().toTimeString().slice(0, 8);
    this.logEntries = [...this.logEntries.slice(-499), { hora, texto: clean }];
  }

  clearLogs() {
    this.logEntries = [];
    this.waitUntilMs = null;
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
    const [cfgRaw, gamesList, status, ver, upd, nov, conflicts] = await Promise.all([
      api.getConfigJson(),
      api.cmdListGames(),
      api.getRunStatus(),
      api.getAppVersion(),
      api.cmdGetUpdateInfo(),
      api.cmdGetNovidades(),
      api.listHotkeyConflicts(),
    ]);
    this.config = JSON.parse(cfgRaw) as Record<string, unknown>;
    applyThemeToDocument(this.config.tema === 'claro' ? 'claro' : 'escuro');
    this.games = gamesList;
    this.runStatus = status;
    this.version = ver;
    this.updateInfo = upd;
    this.hotkeyConflicts = conflicts;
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
    } else if (Object.keys(patch).some((k) => k.startsWith('atalho_'))) {
      this.hotkeyConflicts = await api.listHotkeyConflicts();
    }
    return res;
  }

  async switchGame(slug: string) {
    const game = await api.cmdSwitchGame(slug);
    const cfgRaw = await api.getConfigJson();
    this.config = JSON.parse(cfgRaw) as Record<string, unknown>;
    applyThemeToDocument(this.config.tema === 'claro' ? 'claro' : 'escuro');
    if (!isTauri) {
      this.addLog(`🎮 Jogo: ${game.nome}`);
    }
  }

  async handleHotkeyAction(action: string) {
    if (action === 'gravar') {
      if (this.runStatus.running && this.runStatus.mode === 'gravar') {
        await api.stopRun();
      } else if (!this.runStatus.running && this.selectedScript) {
        await api.cmdStartRecording({
          script: this.selectedScript,
          duracao: null,
          atraso: Number(this.config.atraso ?? 3),
          janela:
            typeof this.config.janela === 'string' && this.config.janela
              ? this.config.janela
              : null,
          teclado: Boolean(this.config.teclado ?? true),
          roda: Boolean(this.config.gravar_roda ?? true),
        });
      }
    } else if (action === 'reproduzir') {
      if (this.runStatus.running && this.runStatus.mode === 'reproduzir') {
        await api.stopRun();
      } else if (!this.runStatus.running && this.selectedScript) {
        const loopCount =
          this.loopMode === 'uma' ? 1 : this.loopMode === 'n' ? Math.max(1, this.repeatCount) : 0;
        await api.cmdStartPlayback({
          script: this.selectedScript,
          velocidade: Number(this.config.velocidade ?? 1),
          atraso: Number(this.config.atraso ?? 3),
          loop_count: loopCount,
          pausa_loop: Number(this.config.pausa_loop ?? 1),
          janela:
            typeof this.config.janela === 'string' && this.config.janela
              ? this.config.janela
              : null,
          checar_janela: Boolean(this.config.checar_janela ?? true),
          teclas: Boolean(this.config.teclado ?? true),
          auto_detect: Boolean(this.config.detectar_jogo ?? true),
        });
      }
    } else if (action === 'passo') {
      this.editorStepSignal += 1;
    }
  }

  handleEvent(ev: AppEvent) {
    switch (ev.kind) {
      case 'mouse':
        this.mouseCoord = { x: ev.x, y: ev.y };
        break;
      case 'log':
      case 'live_event':
        this.addLog(ev.line);
        break;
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
        if (!ev.rodando) this.waitUntilMs = null;
        break;
      case 'finished':
        this.runStatus = { running: false, paused: false, mode: null };
        this.waitUntilMs = null;
        this.lastFinishedSeq += 1;
        break;
      case 'game_changed':
        void (async () => {
          const [cfgRaw, gamesList] = await Promise.all([
            api.getConfigJson(),
            api.cmdListGames(),
          ]);
          this.config = JSON.parse(cfgRaw) as Record<string, unknown>;
          applyThemeToDocument(this.config.tema === 'claro' ? 'claro' : 'escuro');
          this.games = gamesList;
        })();
        break;
      case 'hotkey_conflicts':
        this.hotkeyConflicts = ev.conflicts;
        break;
      case 'hotkey_triggered':
        void this.handleHotkeyAction(ev.action);
        break;
      case 'preview_updated':
        this.previewUrl = ev.url;
        break;
    }
  }
}

export const appStore = new AppStore();
