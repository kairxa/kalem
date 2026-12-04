import { readdirSync, readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import type { Locale } from '../../src/lib/i18n/locales';

const dir = join(dirname(fileURLToPath(import.meta.url)), '../../src/lib/i18n');
const files = Object.fromEntries(
  readdirSync(dir)
    .filter((f) => /^[a-z]{2,3}\.json$/.test(f))
    .map((f) => [f.slice(0, -5), JSON.parse(readFileSync(join(dir, f), 'utf8'))]),
) as Record<Locale, Record<string, string>>;

export function t(lang: Locale, key: string, vars: Record<string, string | number> = {}): string {
  const s = files[lang][key];
  if (s === undefined) throw new Error(`no ${lang} string ${key}`);
  return s.replace(/\{(\w+)\}/g, (_, k: string) => String(vars[k] ?? `{${k}}`));
}

const syncDir = join(dirname(fileURLToPath(import.meta.url)), '../../src/lib/sync/i18n');
const syncFiles = Object.fromEntries(
  readdirSync(syncDir)
    .filter((f) => /^[a-z]{2,3}\.json$/.test(f))
    .map((f) => [f.slice(0, -5), JSON.parse(readFileSync(join(syncDir, f), 'utf8'))]),
) as Record<Locale, Record<string, string>>;

export function ts(lang: Locale, key: string, vars: Record<string, string | number> = {}): string {
  const s = syncFiles[lang][key];
  if (s === undefined) throw new Error(`no ${lang} sync string ${key}`);
  return s.replace(/\{(\w+)\}/g, (_, k: string) => String(vars[k] ?? `{${k}}`));
}
