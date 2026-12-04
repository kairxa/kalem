import { readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import type { Locale } from '../../src/lib/i18n/locales';

const dir = join(dirname(fileURLToPath(import.meta.url)), '../../src-tauri/resources/templates');

const sheet = (lang: Locale, kind: 'character' | 'place' | 'item' | 'lore'): string => readFileSync(join(dir, lang, `${kind}.md`), 'utf8');

export const sheetBody = (lang: Locale, kind: 'character' | 'place' | 'item' | 'lore'): string => {
  const text = sheet(lang, kind);
  return text.slice(text.indexOf('\n---\n', 3) + 5);
};

export interface DataName {
  t: string;
  n?: string;
  g?: string;
}
export const namesData = (): { cultures: Record<string, { given?: DataName[]; family?: DataName[] }> } =>
  JSON.parse(readFileSync(join(dir, '..', 'names.v1.json'), 'utf8'));
