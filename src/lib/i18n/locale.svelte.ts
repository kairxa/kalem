import { DEFAULT_LOCALE, LOCALE_CODES, type Locale } from './locales';

export type { Locale };

export function detectLocale(lang = typeof navigator === 'undefined' ? 'en' : navigator.language): Locale {
  const primary = lang.toLowerCase().split(/[-_]/)[0];
  return LOCALE_CODES.find((c) => c === primary) ?? DEFAULT_LOCALE;
}

export const localeState = $state<{ current: Locale }>({ current: detectLocale() });
