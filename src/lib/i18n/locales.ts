import enMessages from './en.json';
import idMessages from './id.json';

export type MessageKey = keyof typeof enMessages;

export interface LocaleDef {
  code: string;
  nativeName: string;
  intl: string;
  weekStart: number;
  settingsKey: MessageKey;
  messages: Record<MessageKey, string>;
}

export const LOCALES = {
  en: {
    code: 'en',
    nativeName: 'English',
    intl: 'en-GB',
    weekStart: 1,
    settingsKey: 'settings.languageEn',
    messages: enMessages,
  },
  id: {
    code: 'id',
    nativeName: 'Bahasa Indonesia',
    intl: 'id-ID',
    weekStart: 0,
    settingsKey: 'settings.languageId',
    messages: idMessages,
  },
} as const satisfies Record<string, LocaleDef>;

export type Locale = keyof typeof LOCALES;
export const LOCALE_CODES = Object.keys(LOCALES) as Locale[];
export const isLocale = (v: unknown): v is Locale => typeof v === 'string' && Object.hasOwn(LOCALES, v);
export const DEFAULT_LOCALE: Locale = 'en';
