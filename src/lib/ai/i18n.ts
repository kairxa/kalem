import { shortcutsFor } from '../platform';
import { localeState } from '../i18n/locale.svelte';
import { DEFAULT_LOCALE, LOCALE_CODES, type Locale } from '../i18n/locales';
import type en from './i18n/en.json';

export type AiMessageKey = keyof typeof en;

const files = import.meta.glob<Record<AiMessageKey, string>>('./i18n/*.json', { eager: true, import: 'default' });
const byCode: Record<string, Record<AiMessageKey, string>> = Object.fromEntries(
  Object.entries(files).map(([path, table]) => [path.slice(path.lastIndexOf('/') + 1, -'.json'.length), table]),
);

export const aiMessages = Object.fromEntries(LOCALE_CODES.map((c) => [c, byCode[c] ?? byCode[DEFAULT_LOCALE]])) as Record<
  Locale,
  Record<AiMessageKey, string>
>;

export function ta(key: AiMessageKey, vars?: Record<string, string | number>): string {
  const text = shortcutsFor(aiMessages[localeState.current][key] ?? aiMessages[DEFAULT_LOCALE][key] ?? key);
  if (!vars) return text;
  return text.replace(/\{(\w+)\}/g, (m, name: string) => (name in vars ? String(vars[name]) : m));
}
