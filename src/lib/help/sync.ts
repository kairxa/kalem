import type { Locale } from '../i18n';
import type { HelpEntry } from './index';

export interface SyncHelp {
  topic: Record<Locale, string>;
  pillFirst: Record<Locale, string>;
  entries: HelpEntry[];
}

export interface PublishHelp {
  topic: Record<Locale, string>;
  entries: HelpEntry[];
}

export function mergeSyncEntries(base: HelpEntry[], sync: HelpEntry[]): HelpEntry[] {
  if (!sync.length) return base;
  const over = new Map(sync.map((e) => [e.slug, e]));
  const merged = base.map((e) => over.get(e.slug) ?? e);
  const slugs = new Set(base.map((e) => e.slug));
  for (const e of sync) if (!slugs.has(e.slug)) merged.push(e);
  return merged;
}
