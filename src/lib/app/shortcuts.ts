import { TAB_VIEWS, type TabView } from '../stores/ui.svelte';

export type GlobalShortcut =
  | { kind: 'view'; view: TabView; modalBlocked: true; settingsBlocked?: false }
  | { kind: 'snapshot' | 'search' | 'timeline' | 'settings'; modalBlocked: true; settingsBlocked?: false }
  | { kind: 'contents' | 'focus'; modalBlocked: true; settingsBlocked: true }
  | { kind: 'escape' | 'save' | 'perf'; modalBlocked?: false; settingsBlocked?: false };

function viewKey(e: KeyboardEvent): TabView | null {
  const n = ['1', '2', '3', '4', '5'].indexOf(e.key) + 1 || ['Digit1', 'Digit2', 'Digit3', 'Digit4', 'Digit5'].indexOf(e.code) + 1;
  return n ? TAB_VIEWS[n - 1] : null;
}

function matchShiftMod(e: KeyboardEvent, key: string): GlobalShortcut | null {
  if (key === 's' || e.code === 'KeyS') return { kind: 'snapshot', modalBlocked: true };
  if (key === 'f' || e.code === 'KeyF') return { kind: 'search', modalBlocked: true };
  if (key === 't' || e.code === 'KeyT') return { kind: 'timeline', modalBlocked: true };
  return null;
}

function matchPlainMod(e: KeyboardEvent): GlobalShortcut | null {
  const digit = viewKey(e);
  if (digit) return { kind: 'view', view: digit, modalBlocked: true };
  if (e.key === '\\' || e.code === 'Backslash') return { kind: 'contents', modalBlocked: true, settingsBlocked: true };
  if (e.key === '.' || e.code === 'Period') return { kind: 'focus', modalBlocked: true, settingsBlocked: true };
  if (e.key === ',' || e.code === 'Comma') return { kind: 'settings', modalBlocked: true };
  return null;
}

export function matchGlobalShortcut(e: KeyboardEvent, debug: boolean): GlobalShortcut | null {
  const mod = e.ctrlKey || e.metaKey;
  const key = e.key.toLowerCase();
  if (mod && !e.altKey) {
    if (e.shiftKey) {
      const shifted = matchShiftMod(e, key);
      if (shifted) return shifted;
    } else {
      const plain = matchPlainMod(e);
      if (plain) return plain;
    }
    if (e.key === '\\' || e.code === 'Backslash') return { kind: 'contents', modalBlocked: true, settingsBlocked: true };
  }
  if (e.key === 'Escape') return { kind: 'escape' };
  if (mod && !e.altKey && key === 's') return { kind: 'save' };
  if (debug && e.ctrlKey && e.altKey && (key === 'p' || e.code === 'KeyP')) return { kind: 'perf' };
  return null;
}
