import { t, type MessageKey } from '../../i18n';
import type { GeneratedName } from '../../ipc';
import { codex, foldName } from '../../stores/codex.svelte';
import type { CodexEntry } from '../../ipc';
import { culturesOf } from '../../stores/names.svelte';
import { ui } from '../../stores/ui.svelte';
import { openEntry } from '../codex/open';

export async function createFromName(name: GeneratedName): Promise<void> {
  const id = await codex.fromName(name);
  if (id) ui.toast(t('names.created', { name: name.display }), 'info', { action: { label: t('codex.openEntry'), run: () => void openEntry(id) } });
}

export function cultureName(code: string, fallback?: string): string {
  const key = `names.culture.${code}` as MessageKey;
  const text = t(key);
  return text === key ? (fallback ?? code) : text;
}

export const cultureLabel = (name: Pick<GeneratedName, 'culture'>): string => culturesOf(name).map((c) => cultureName(c)).join(' + ');

export function nativeOf(name: GeneratedName): string | null {
  if (!name.parts.length || name.parts.some((p) => !p.native)) return null;
  const tight = culturesOf(name).every((c) => c === 'ja' || c === 'zh' || c === 'ko');
  return name.parts.map((p) => p.native).join(tight ? '' : ' ');
}

export interface NameClash {
  entry: CodexEntry;
  part: string | null;
  alias: boolean;
}

export function nameClash(name: GeneratedName): NameClash | null {
  const full = codex.clash(name.display);
  if (full) {
    return { entry: full, part: null, alias: foldName(full.title) !== foldName(name.display) };
  }
  for (const p of name.parts) {
    const hit = codex.clash(p.text);
    if (hit) {
      return { entry: hit, part: p.text, alias: foldName(hit.title) !== foldName(p.text) };
    }
  }
  return null;
}

export function clashBadge(clash: NameClash): string {
  return clash.part === null ? t('names.inCodex') : t('names.overlap');
}

export function clashAria(clash: NameClash): string {
  if (clash.part === null) return t('names.clash', { title: clash.entry.title });
  return clash.alias
    ? t('names.clashPartAlias', { part: clash.part, title: clash.entry.title })
    : t('names.clashPartTitle', { part: clash.part, title: clash.entry.title });
}

export function clashAskText(clash: NameClash): string {
  if (clash.part === null) return t('names.clashAsk', { title: clash.entry.title });
  return clash.alias
    ? t('names.clashPartAlias', { part: clash.part, title: clash.entry.title })
    : t('names.clashPartTitle', { part: clash.part, title: clash.entry.title });
}

function rowColumnCount(rows: readonly HTMLElement[]): number {
  if (rows.length <= 1) return 1;
  let cols = 1;
  const firstTop = rows[0].getBoundingClientRect().top;
  while (cols < rows.length && Math.abs(rows[cols].getBoundingClientRect().top - firstTop) <= 4) cols++;
  return cols;
}

function nextRowIndex(key: string, i: number, cols: number, len: number, onRow: boolean): number | null {
  if (key === 'ArrowDown') return i + cols;
  if (key === 'ArrowUp') return i - cols;
  if (cols > 1 && onRow && key === 'ArrowRight') return i + 1;
  if (cols > 1 && onRow && key === 'ArrowLeft') return i - 1;
  if (key === 'Home') return 0;
  if (key === 'End') return len - 1;
  return null;
}

export function rowKeys(e: KeyboardEvent, list: HTMLElement | undefined): void {
  if (!list || e.altKey || e.ctrlKey || e.metaKey || e.shiftKey) return;
  const target = e.target as HTMLElement;
  const rows = [...list.querySelectorAll<HTMLElement>('[data-row]')];
  const here = target.closest<HTMLElement>('[data-row]');
  const i = here ? rows.indexOf(here) : -1;
  if (i < 0) return;
  const cols = rowColumnCount(rows);
  const to = nextRowIndex(e.key, i, cols, rows.length, target === here);
  if (to === null || !rows[to]) return;
  e.preventDefault();
  const same = target !== here && target.dataset.testid ? rows[to].querySelector<HTMLElement>(`[data-testid="${target.dataset.testid}"]`) : null;
  (same ?? rows[to]).focus();
}
