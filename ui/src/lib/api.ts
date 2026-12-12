import { listen } from '@tauri-apps/api/event';
import { commands, type HotkeyConflict } from './bindings';
import { mockCommands } from './mock';

export const isTauri =
  typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;

export const api: typeof commands = isTauri ? commands : mockCommands;

export type AppEvent =
  | { kind: 'log'; source: string; line: string }
  | { kind: 'mouse'; x: number; y: number }
  | { kind: 'live_event'; line: string }
  | {
      kind: 'status';
      modo: string;
      rodando: boolean;
      pausado: boolean;
      segundos: number;
      partida: number;
      acoes: number;
      ultimo: string | null;
      etapa: string | null;
      escala: number | null;
      avisos: number;
    }
  | { kind: 'preview_updated'; url: string }
  | { kind: 'finished'; modo: string; motivo: string }
  | { kind: 'hotkey_triggered'; action: string }
  | { kind: 'hotkey_conflicts'; conflicts: HotkeyConflict[] }
  | { kind: 'game_changed'; slug: string; nome: string };

export async function subscribeAppEvents(
  handler: (ev: AppEvent) => void,
): Promise<() => void> {
  if (!isTauri) {
    return () => {};
  }
  const unlisten = await listen<AppEvent>('app-event', (event) => {
    handler(event.payload);
  });
  return unlisten;
}
