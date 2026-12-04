import { shortcutsFor } from '../platform';
import { DEFAULT_LOCALE, LOCALES, LOCALE_CODES, type MessageKey } from './locales';
import { detectLocale, localeState, type Locale } from './locale.svelte';

export { detectLocale, type Locale, type MessageKey };

export const messages: Record<Locale, Record<MessageKey, string>> = Object.fromEntries(
  LOCALE_CODES.map((c) => [c, LOCALES[c].messages]),
) as Record<Locale, Record<MessageKey, string>>;

export function setLocale(next: Locale): void {
  localeState.current = next;
  if (typeof document !== 'undefined') document.documentElement.lang = next;
}

export function getLocale(): Locale {
  return localeState.current;
}

export function intlTag(): string {
  return LOCALES[localeState.current].intl;
}

export function t(key: MessageKey, vars?: Record<string, string | number>): string {
  const text = shortcutsFor(messages[localeState.current][key] ?? messages[DEFAULT_LOCALE][key] ?? key);
  if (!vars) return text;
  return text.replace(/\{(\w+)\}/g, (m, name: string) => (name in vars ? String(vars[name]) : m));
}
