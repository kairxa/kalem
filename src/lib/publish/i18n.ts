import { localeState } from '../i18n/locale.svelte';
import { DEFAULT_LOCALE, LOCALE_CODES, type Locale } from '../i18n/locales';
import { shortcutsFor } from '../platform';
import type en from './i18n/en.json';

export type PublishMessageKey = keyof typeof en;

const files = import.meta.glob<Record<PublishMessageKey, string>>('./i18n/*.json', { eager: true, import: 'default' });
const byCode: Record<string, Record<PublishMessageKey, string>> = Object.fromEntries(
  Object.entries(files).map(([path, table]) => [path.slice(path.lastIndexOf('/') + 1, -'.json'.length), table]),
);

const publishMessages = Object.fromEntries(LOCALE_CODES.map((c) => [c, byCode[c] ?? byCode[DEFAULT_LOCALE]])) as Record<
  Locale,
  Record<PublishMessageKey, string>
>;

export function tp(key: PublishMessageKey, vars?: Record<string, string | number>): string {
  const text = shortcutsFor(publishMessages[localeState.current][key] ?? publishMessages[DEFAULT_LOCALE][key] ?? key);
  if (!vars) return text;
  return text.replace(/\{(\w+)\}/g, (m, name: string) => (name in vars ? String(vars[name]) : m));
}

export function formatPublishBytes(bytes: number): string {
  if (bytes >= 1_000_000_000) return `${(bytes / 1_000_000_000).toFixed(2)} GB`;
  if (bytes >= 1_000_000) return `${(bytes / 1_000_000).toFixed(1)} MB`;
  if (bytes >= 1_000) return `${Math.max(1, Math.round(bytes / 1_000))} KB`;
  return `${bytes} B`;
}

export function publishErrorText(code: string, fallback: string, chapters?: string[]): string {
  if (code === 'unknown') {
    return fallback || tp('publish.err.unknown');
  }
  const key = `publish.err.${code}` as PublishMessageKey;
  if (key in publishMessages[DEFAULT_LOCALE]) {
    return tp(key, { chapters: chapters?.join(', ') ?? '' });
  }
  return fallback || tp('publish.err.unknown');
}
