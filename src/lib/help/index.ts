import type { Locale } from '../i18n';
import { os } from '../platform';
import type { ShowPlace } from './show';

interface HelpTextOverride {
  q?: string;
  a?: string;
  where?: string;
  keys?: string;
}

export interface HelpText {
  q: string;
  a: string;
  where: string;
  keys: string;
  android?: HelpTextOverride;
  androidTopBar?: HelpTextOverride;
}

export function helpTextFor(entry: HelpEntry, lang: Locale, platform: string = os, topBar: boolean = platform !== 'android'): HelpText {
  const base = entry[lang];
  if (platform !== 'android') return base;
  if (topBar) return base.androidTopBar ? { ...base, ...base.androidTopBar } : base;
  return base.android ? { ...base, ...base.android } : base;
}

export interface HelpEntry {
  slug: string;
  topic: number;
  show?: ShowPlace;
  en: HelpText;
  id: HelpText;
}

export const TOPIC_NAMES: Record<Locale, readonly string[]> = {
  en: [
    'Start here',
    'Chapters and scenes',
    'Bold, italics, and headings',
    'Your book as cards',
    'People, places, and things',
    'Notes in the margin',
    'Never lose a draft',
    'Plotting the story',
    'Focus and targets',
    'Research beside your book',
    'Sharing your book',
    'Your files stay yours',
  ],
  id: [
    'Mulai di sini',
    'Bab dan adegan',
    'Tebal, miring, dan judul',
    'Bukumu dalam bentuk kartu',
    'Tokoh, tempat, dan benda',
    'Catatan di margin',
    'Draf tidak akan hilang',
    'Merencanakan cerita',
    'Fokus dan target',
    'Riset di samping bukumu',
    'Membagikan bukumu',
    'File-mu tetap milikmu',
  ],
};

export const GUIDE_CHAPTERS: Record<Locale, readonly string[]> = {
  en: ['Writing', 'Seeing your book', 'Going back and planning', 'Gathering and sharing'],
  id: ['Menulis', 'Melihat bukumu', 'Kembali dan merencanakan', 'Mengumpulkan dan membagikan'],
};

function fold(text: string): string {
  return text
    .toLowerCase()
    .normalize('NFD')
    .replace(/[\u0300-\u036f]/g, '');
}

const IGNORED = new Set(
  'how do i what where the a my is can bagaimana cara apa di mana saya aku kamu yang untuk bisa'.split(' '),
);

export function searchHelp(
  entries: HelpEntry[],
  query: string,
  lang: Locale,
  topics = TOPIC_NAMES[lang],
  platform: string = os,
  topBar: boolean = platform !== 'android',
): HelpEntry[] {
  const words = fold(query)
    .replace(/[^\p{L}\p{N}*]+/gu, ' ')
    .split(/\s+/)
    .filter((w) => w && !IGNORED.has(w));
  if (!words.length) return entries;
  return entries.filter((e) => {
    const t = helpTextFor(e, lang, platform, topBar);
    const hay = fold(`${t.q} ${t.a} ${t.where} ${topics[e.topic - 1]}`);
    return words.every((w) => hay.includes(w));
  });
}
