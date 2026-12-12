import type {
  AutoStartArgs_Deserialize,
  ButtonsOverview_Serialize,
  CropResultDto_Serialize,
  DetectGameResult_Serialize,
  GameProfile,
  HistoryOverviewDto,
  HotkeyConflict,
  InverseResultDto_Serialize,
  LabeledHit,
  PlaybackStartArgs_Deserialize,
  RecordStartArgs_Deserialize,
  RoutineOverviewDto,
  RunStatusDto_Serialize,
  SaturationResultDto_Serialize,
  SaveConfigResult,
  ScriptInfo,
  SystemDiagnostics_Serialize,
  UpdateCheckDto,
  UpdateInfoDto,
  WindowInfo,
  commands,
} from './bindings';

type CommandsMap = typeof commands;

let config: Record<string, unknown> = {
  tema: 'escuro',
  coordenadas: 'rodape',
  jogo: 'geral',
  janela: '',
  atalho_pausar: 'F8',
  atalho_parar: 'F9',
  atalho_gravar: 'F10',
  atalho_reproduzir: 'F11',
  atalho_passo: 'F6',
  perfil_cpu: 'normal',
  captura_modo: 'auto',
  atraso: 3,
  velocidade: 1,
  pausa_loop: 1,
  checar_janela: true,
  teclado: true,
  gravar_roda: true,
  modo_auto: 'imagem',
  intervalo: 1.5,
  cooldown: 10,
  confianca: 0.8,
  max_cliques: 0,
  duracao_auto: 0,
  variacao: 0,
  som_tipo: 'sino',
  som_volume: 60,
  som_volta: false,
  som_gravacao: true,
  som_reproducao: false,
  som_contagem: false,
  notificar_windows: true,
  icone_bandeja: true,
  atualizar_ao_abrir: true,
  detectar_jogo: true,
  teclas_opostas: 'w=s,a=d',
};

let games: GameProfile[] = [
  { slug: 'geral', nome: 'Geral', ids: [], assinatura: [] },
];

const scriptsByGame: Record<string, ScriptInfo[]> = {
  geral: [{ nome: 'principal', eventos: 2, segundos: 1.5 }],
};

const eventsByScript: Record<string, Record<string, unknown>[]> = {
  'geral:principal': [
    { t: 0.5, tipo: 'clique', x: 120, y: 240, botao: 'esquerdo' },
    { t: 1.5, tipo: 'clique', x: 300, y: 200, botao: 'esquerdo' },
  ],
};

const buttonsByGame: Record<string, Record<string, Record<string, string>>> = {
  geral: {
    Jogar: { acao: 'clicar', imagem: 'jogar.png', confianca: '0.8', auto_detect: 'sim' },
  },
};

const undoByGame: Record<string, Record<string, Record<string, string>>[]> = {};

let routineJson = JSON.stringify({
  itens: [{ tipo: 'script', script: 'principal', vezes: 1 }],
  intervalos: [],
  voltas: 1,
  pausa_entre_scripts: 0.5,
  pausa_volta: 1.0,
});

let historySessions: Record<string, unknown>[] = [
  {
    modo: 'automatico',
    motivo: 'concluido',
    jogo: 'geral',
    duracao_seg: 14.2,
    pausado_seg: 0,
    partidas: 1,
    total_acoes: 4,
    inicio: '2026-12-12T10:00:00',
    fim: '2026-12-12T10:00:14',
    cliques: { Jogar: 4 },
    arrastos: {},
    falhas: {},
  },
];

let runStatus: RunStatusDto_Serialize = {
  running: false,
  paused: false,
  mode: null,
};

function activeSlug(): string {
  return typeof config.jogo === 'string' && config.jogo ? config.jogo : 'geral';
}

function gameButtons(): Record<string, Record<string, string>> {
  const s = activeSlug();
  if (!buttonsByGame[s]) buttonsByGame[s] = {};
  return buttonsByGame[s];
}

function buildEditorView(events: Record<string, unknown>[], script: string): string {
  const linhas = events.map((ev, i) => ({
    i,
    t: Number(ev.t ?? 0),
    tipo: String(ev.tipo ?? 'clique'),
    resumo:
      ev.tipo === 'aguardar_marcador'
        ? `Aguardar ${String(ev.botao ?? '')}`
        : `Clique (${String(ev.x ?? 0)}, ${String(ev.y ?? 0)})`,
    bruto: ev,
  }));
  return JSON.stringify({ script, cauda: 0, linhas, eventos: events });
}

export const mockCommands: CommandsMap = {
  getConfigJson: async () => JSON.stringify(config),
  saveConfigJson: async (updatesJson: string): Promise<SaveConfigResult> => {
    const patch = JSON.parse(updatesJson) as Record<string, unknown>;
    let changed = false;
    for (const [k, v] of Object.entries(patch)) {
      if (JSON.stringify(config[k]) !== JSON.stringify(v)) {
        config[k] = v;
        changed = true;
      }
    }
    return { changed, conflicts: [] };
  },
  getSystemDiagnostics: async (): Promise<SystemDiagnostics_Serialize> => ({
    windows_version: 'Windows 11 (Mock)',
    build_number: 26100,
    wgc_supported: true,
    webview2_version: '130.0.0.0',
  }),
  listOpenWindows: async (): Promise<WindowInfo[]> => [
    { title: 'Roblox', exe: 'RobloxPlayerBeta.exe', rect: [0, 0, 1280, 720] },
    { title: 'Notepad', exe: 'notepad.exe', rect: [100, 100, 800, 600] },
  ],
  playTestSound: async () => {},
  listHotkeyConflicts: async (): Promise<HotkeyConflict[]> => [],
  getAppVersion: async () => '0.43.0',
  getRunStatus: async (): Promise<RunStatusDto_Serialize> => ({ ...runStatus }),
  togglePause: async () => {
    if (!runStatus.running) return false;
    runStatus.paused = !runStatus.paused;
    return runStatus.paused;
  },
  stopRun: async () => {
    runStatus = { running: false, paused: false, mode: null };
  },
  cmdListGames: async () => [...games],
  cmdSwitchGame: async (slug: string) => {
    const found = games.find((g) => g.slug === slug);
    if (!found) throw new Error(`Jogo '${slug}' não encontrado.`);
    config.jogo = found.slug;
    return found;
  },
  cmdCreateGame: async (nome: string, idsCsv: string) => {
    const slug = nome.trim().toLowerCase().replace(/[^a-z0-9]+/g, '_');
    const created: GameProfile = {
      slug,
      nome: nome.trim(),
      ids: idsCsv
        .split(',')
        .map((s) => s.trim())
        .filter(Boolean),
      assinatura: [],
    };
    games.push(created);
    scriptsByGame[slug] = [];
    buttonsByGame[slug] = {};
    return created;
  },
  cmdUpdateGame: async (slug: string, nome: string, idsCsv: string, assinaturaCsv: string) => {
    const g = games.find((x) => x.slug === slug);
    if (!g) throw new Error('Jogo não encontrado');
    g.nome = nome;
    g.ids = idsCsv.split(',').map((s) => s.trim()).filter(Boolean);
    g.assinatura = assinaturaCsv.split(',').map((s) => s.trim()).filter(Boolean);
    return g;
  },
  cmdDeleteGame: async (slug: string) => {
    if (slug === 'geral') return false;
    games = games.filter((g) => g.slug !== slug);
    if (config.jogo === slug) config.jogo = 'geral';
    return true;
  },
  cmdDetectRobloxGame: async (): Promise<DetectGameResult_Serialize> => ({
    slug: null,
    detected_id: '',
    message: 'Nenhum log recente do Roblox encontrado (modo navegador).',
  }),
  cmdRobloxClues: async () => 'Modo navegador: logs locais indisponíveis.',
  cmdGetGameStatisticsJson: async () =>
    JSON.stringify([
      {
        jogo: 'geral',
        nome: 'Geral',
        sessoes: historySessions.length,
        segundos: historySessions.reduce((acc, s) => acc + Number(s.duracao_seg ?? 0), 0),
        voltas: historySessions.length,
        voltas_hora: historySessions.length ? 12.5 : 0,
        seg_por_volta: historySessions.length ? 14.2 : 0,
        acoes: 4,
        botoes: { Jogar: 4 },
      },
    ]),
  cmdExportGameStatisticsCsv: async () => null,
  cmdStartRecording: async (_args: RecordStartArgs_Deserialize) => {
    runStatus = { running: true, paused: false, mode: 'gravar' };
    return null;
  },
  cmdListScripts: async () => [...(scriptsByGame[activeSlug()] ?? [])],
  cmdCreateScript: async (nome: string) => {
    const s = activeSlug();
    scriptsByGame[s] = scriptsByGame[s] ?? [];
    scriptsByGame[s].push({ nome, eventos: 0, segundos: 0 });
    eventsByScript[`${s}:${nome}`] = [];
    return nome;
  },
  cmdDuplicateScript: async (nome: string) => {
    const s = activeSlug();
    const copy = `${nome}_copia`;
    scriptsByGame[s] = scriptsByGame[s] ?? [];
    scriptsByGame[s].push({ nome: copy, eventos: 0, segundos: 0 });
    eventsByScript[`${s}:${copy}`] = [...(eventsByScript[`${s}:${nome}`] ?? [])];
    return copy;
  },
  cmdRenameScript: async (nome: string, novo: string) => {
    const s = activeSlug();
    const list = scriptsByGame[s] ?? [];
    const item = list.find((x) => x.nome === nome);
    if (item) item.nome = novo;
    eventsByScript[`${s}:${novo}`] = eventsByScript[`${s}:${nome}`] ?? [];
    return novo;
  },
  cmdDeleteScript: async (nome: string) => {
    const s = activeSlug();
    scriptsByGame[s] = (scriptsByGame[s] ?? []).filter((x) => x.nome !== nome);
    return true;
  },
  cmdImportScript: async (srcPath: string) => srcPath.split(/[\\/]/).pop() ?? 'importado',
  cmdLoadEditorViewJson: async (script: string) => {
    const key = `${activeSlug()}:${script}`;
    return buildEditorView(eventsByScript[key] ?? [], script);
  },
  cmdApplyEditorOpJson: async (eventsJson: string, opJson: string) => {
    const evs = JSON.parse(eventsJson) as Record<string, unknown>[];
    const op = JSON.parse(opJson) as { op: string; indices?: number[]; above?: number; to?: number };
    let next = [...evs];
    if (op.op === 'delete' && op.indices) {
      const drop = new Set(op.indices);
      next = next.filter((_, idx) => !drop.has(idx));
    } else if (op.op === 'shorten_waits') {
      next = next.map((e, i) => ({ ...e, t: (i + 1) * 0.5 }));
    }
    return buildEditorView(next, 'editado');
  },
  cmdSaveEditorEvents: async (script: string, eventsJson: string) => {
    const evs = JSON.parse(eventsJson) as Record<string, unknown>[];
    eventsByScript[`${activeSlug()}:${script}`] = evs;
    return null;
  },
  cmdGenerateRulesFromScript: async () => ['Regras geradas a partir do script.'],
  cmdComputeInverse: async (eventsJson: string): Promise<InverseResultDto_Serialize> => ({
    events_json: eventsJson,
    message: null,
  }),
  cmdRecordingAdjustmentsJson: async () =>
    JSON.stringify({ pasta: 'jogos/geral/botoes', nome_parar: String(config.atalho_parar ?? 'F9') }),
  cmdStartPlayback: async (_args: PlaybackStartArgs_Deserialize) => {
    runStatus = { running: true, paused: false, mode: 'reproduzir' };
    return null;
  },
  cmdPlayEditorSlice: async () => null,
  cmdGetRoutineOverview: async (): Promise<RoutineOverviewDto> => ({
    rotina_json: routineJson,
    problemas: [],
    previa: [
      [0, 'Script principal (1x)'],
      [1.5, 'Fim da volta 1'],
    ],
  }),
  cmdSaveRoutine: async (newJson: string): Promise<RoutineOverviewDto> => {
    routineJson = newJson;
    return {
      rotina_json: routineJson,
      problemas: [],
      previa: [[0, 'Rotina atualizada']],
    };
  },
  cmdStartRoutine: async () => {
    runStatus = { running: true, paused: false, mode: 'rotina' };
    return null;
  },
  cmdStartAuto: async (_args: AutoStartArgs_Deserialize) => {
    runStatus = { running: true, paused: false, mode: 'automatico' };
    return null;
  },
  cmdGetButtonsOverview: async (): Promise<ButtonsOverview_Serialize> => {
    const s = activeSlug();
    const btns = gameButtons();
    return {
      jogo: s,
      botoes: Object.entries(btns).map(([nome, f]) => ({
        nome,
        tem_imagem: Boolean(f.imagem),
        tem_regra: true,
        resumo: `${f.acao ?? 'clicar'} · ${f.imagem ?? ''}`,
        largura: 64,
        altura: 32,
        preview_url: null,
      })),
      etapas: [],
      problemas: [],
      pode_desfazer: (undoByGame[s]?.length ?? 0) > 0,
    };
  },
  cmdGetButtonFields: async (name: string) => ({ ...(gameButtons()[name] ?? {}) }),
  cmdSaveButtonFields: async (name: string, fields: Record<string, string>) => {
    const s = activeSlug();
    undoByGame[s] = undoByGame[s] ?? [];
    undoByGame[s].push(structuredClone(gameButtons()));
    gameButtons()[name] = { ...fields };
    return [];
  },
  cmdDeleteButtonRule: async (name: string) => {
    const s = activeSlug();
    undoByGame[s] = undoByGame[s] ?? [];
    undoByGame[s].push(structuredClone(gameButtons()));
    delete gameButtons()[name];
    return null;
  },
  cmdSaveStages: async () => [],
  cmdUndoButtonsEdit: async () => {
    const s = activeSlug();
    const prev = undoByGame[s]?.pop();
    if (!prev) return false;
    buttonsByGame[s] = prev;
    return true;
  },
  cmdCaptureReferenceScreen: async () =>
    'data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==',
  cmdAnalyzeAndSaveCrop: async (): Promise<CropResultDto_Serialize> => ({
    warnings: [],
    occurrences: 1,
    confidence: 0.96,
    saved_path: 'jogos/geral/botoes/recorte.png',
  }),
  cmdTestVisionOnReference: async (): Promise<LabeledHit[]> => [
    { label: 'Jogar', x: 100, y: 200, w: 64, h: 32, score: 0.94, scale: 1.0 },
  ],
  cmdCalibrateSaturation: async (): Promise<SaturationResultDto_Serialize> => ({
    limit: 0.48,
    warnings: [],
  }),
  cmdSaveDragTarget: async () => JSON.stringify({ x: 300, y: 200 }),
  cmdTestOcrOnReference: async (): Promise<LabeledHit[]> => [
    { label: 'Jogar', x: 110, y: 210, w: 50, h: 18, score: 1.0, scale: 1.0 },
  ],
  cmdGetHistory: async (days: number): Promise<HistoryOverviewDto> => {
    const allDays: [string, number][] = historySessions.length
      ? [
          ['12/06', 0],
          ['12/07', 2],
          ['12/08', 0],
          ['12/09', 5],
          ['12/10', 3],
          ['12/11', 1],
          ['12/12', 4],
        ]
      : [];
    return {
      agregado: {
        sessoes: historySessions.length,
        acoes: historySessions.reduce((acc, s) => acc + Number(s.total_acoes ?? 0), 0),
        partidas: historySessions.length,
        falhas: 0,
        segundos: historySessions.reduce((acc, s) => acc + Number(s.duracao_seg ?? 0), 0),
        por_dia: allDays.slice(-Math.max(1, days)),
      },
      sessoes_json: JSON.stringify(historySessions),
    };
  },
  cmdExportHistoryCsv: async () => historySessions.length,
  cmdClearHistory: async () => {
    historySessions = [];
    return null;
  },
  cmdGetUpdateInfo: async (): Promise<UpdateInfoDto> => ({
    versao: '0.43.0',
    servidor: true,
    chave: true,
    reverter: false,
  }),
  cmdCheckUpdates: async (): Promise<UpdateCheckDto> => ({
    has_update: false,
    mandatory: false,
    version: '0.43.0',
    current_version: '0.43.0',
    notes: '',
    message: 'Você já está na versão mais recente.',
    url: '',
    sha256: '',
    size: 0,
    signature: '',
    failures: [],
  }),
  cmdInstallUpdate: async () => null,
  cmdRevertUpdate: async () => null,
  cmdAppReady: async () => {},
  cmdGetNovidades: async () => null,
  cmdPickImportScript: async () => null,
  cmdPickSoundFile: async () => null,
  cmdExportHistoryCsvDialog: async () => 'historico.csv',
  cmdExportGameStatisticsCsvDialog: async () => 'estatisticas_jogos.csv',
  cmdOpenButtonsFolder: async () => null,
  cmdTestAutoAlert: async () => 'Windows: ok (modo navegador)',
};
