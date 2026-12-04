import { localeState } from '../i18n/locale.svelte';
import { DEFAULT_LOCALE, LOCALE_CODES, type Locale } from '../i18n/locales';
import { shortcutsFor } from '../platform';
import type en from './i18n/en.json';
import { syncSizeText } from './size';

export type SyncMessageKey = keyof typeof en;

const files = import.meta.glob<Record<SyncMessageKey, string>>('./i18n/*.json', { eager: true, import: 'default' });
const byCode: Record<string, Record<SyncMessageKey, string>> = Object.fromEntries(
  Object.entries(files).map(([path, table]) => [path.slice(path.lastIndexOf('/') + 1, -'.json'.length), table]),
);

export const syncMessages = Object.fromEntries(LOCALE_CODES.map((c) => [c, byCode[c] ?? byCode[DEFAULT_LOCALE]])) as Record<
  Locale,
  Record<SyncMessageKey, string>
>;

export function ts(key: SyncMessageKey, vars?: Record<string, string | number>): string {
  const text = shortcutsFor(syncMessages[localeState.current][key] ?? syncMessages[DEFAULT_LOCALE][key] ?? key);
  if (!vars) return text;
  return text.replace(/\{(\w+)\}/g, (m, name: string) => (name in vars ? String(vars[name]) : m));
}

export function formatSyncSize(bytes: number): string {
  return syncSizeText(bytes, (n) => ts('sync.size.gb', { n }));
}
