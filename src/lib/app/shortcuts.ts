import { usesMacShortcuts } from '../platform';
import { TAB_VIEWS, type TabView } from '../stores/ui.svelte';

export type GlobalShortcut =
  | { kind: 'view'; view: TabView; modalBlocked: true; settingsBlocked?: false }
  | { kind: 'help'; via: 'f1' | 'question'; modalBlocked?: boolean; settingsBlocked?: false }
  | { kind: 'switcher'; mode: 'all' | 'commands'; modalBlocked: true; settingsBlocked: true }
  | { kind: 'sceneFind'; replace: boolean; modalBlocked: true; settingsBlocked: true }
  | { kind: 'sceneFindNav'; dir: 1 | -1; modalBlocked: true; settingsBlocked: true }
  | { kind: 'codex' | 'snapshot' | 'search' | 'timeline' | 'settings'; modalBlocked: true; settingsBlocked?: false }
  | { kind: 'contents' | 'focus'; modalBlocked: true; settingsBlocked: true }
  | { kind: 'escape' | 'save' | 'perf'; modalBlocked?: false; settingsBlocked?: false };

function viewKey(e: KeyboardEvent): TabView | null {
  const n = ['1', '2', '3', '4', '5'].indexOf(e.key) + 1 || ['Digit1', 'Digit2', 'Digit3', 'Digit4', 'Digit5'].indexOf(e.code) + 1;
  return n ? TAB_VIEWS[n - 1] : null;
}

function matchSwitcher(e: KeyboardEvent, key: string): GlobalShortcut | null {
  const switcherMod = usesMacShortcuts() ? e.metaKey && !e.ctrlKey : e.ctrlKey && !e.metaKey;
  if (!switcherMod || e.altKey) return null;
  if (key === 'p' || e.code === 'KeyP') {
    return { kind: 'switcher', mode: e.shiftKey ? 'commands' : 'all', modalBlocked: true, settingsBlocked: true };
  }
  return null;
}

function matchSceneFind(e: KeyboardEvent, key: string): GlobalShortcut | null {
  const mac = usesMacShortcuts();
  const strictMod = mac ? e.metaKey && !e.ctrlKey : e.ctrlKey && !e.metaKey;
  if (!strictMod || e.shiftKey) return null;
  if (!e.altKey && (key === 'f' || e.code === 'KeyF')) {
    return { kind: 'sceneFind', replace: false, modalBlocked: true, settingsBlocked: true };
  }
  if (!mac && !e.altKey && (key === 'h' || e.code === 'KeyH')) {
    return { kind: 'sceneFind', replace: true, modalBlocked: true, settingsBlocked: true };
  }
  return null;
}

function matchFindNav(e: KeyboardEvent): GlobalShortcut | null {
  if (e.ctrlKey || e.metaKey || e.altKey || e.key !== 'F3') return null;
  return { kind: 'sceneFindNav', dir: e.shiftKey ? -1 : 1, modalBlocked: true, settingsBlocked: true };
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
  if (e.key === '6' || e.code === 'Digit6') return { kind: 'codex', modalBlocked: true };
  if (e.key === '\\' || e.code === 'Backslash') return { kind: 'contents', modalBlocked: true, settingsBlocked: true };
  if (e.key === '.' || e.code === 'Period') return { kind: 'focus', modalBlocked: true, settingsBlocked: true };
  if (e.key === ',' || e.code === 'Comma') return { kind: 'settings', modalBlocked: true };
  return null;
}

function matchHelpKey(e: KeyboardEvent): GlobalShortcut | null {
  if (e.ctrlKey || e.metaKey || e.altKey) return null;
  if (e.key === 'F1') return { kind: 'help', via: 'f1', modalBlocked: true };
  if (e.key === '?') return { kind: 'help', via: 'question', modalBlocked: false };
  return null;
}

function matchStrict(e: KeyboardEvent, key: string): GlobalShortcut | null {
  return matchSwitcher(e, key) ?? matchSceneFind(e, key) ?? matchFindNav(e);
}

function matchModShortcut(e: KeyboardEvent, key: string): GlobalShortcut | null {
  if (!(e.ctrlKey || e.metaKey) || e.altKey) return null;
  const matched = e.shiftKey ? matchShiftMod(e, key) : matchPlainMod(e);
  if (matched) return matched;
  if (e.key === '\\' || e.code === 'Backslash') return { kind: 'contents', modalBlocked: true, settingsBlocked: true };
  if (key === 's') return { kind: 'save' };
  return null;
}

export function matchGlobalShortcut(e: KeyboardEvent, debug: boolean): GlobalShortcut | null {
  const key = e.key.toLowerCase();
  const strict = matchStrict(e, key);
  if (strict) return strict;
  const mod = matchModShortcut(e, key);
  if (mod) return mod;
  if (e.key === 'Escape') return { kind: 'escape' };
  const help = matchHelpKey(e);
  if (help) return help;
  if (debug && e.ctrlKey && e.altKey && (key === 'p' || e.code === 'KeyP')) return { kind: 'perf' };
  return null;
}
