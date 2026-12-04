import { readdirSync, readFileSync, statSync } from 'node:fs';
import { join, resolve, sep } from 'node:path';
import { describe, expect, it } from 'vitest';

import main from '../i18n/en.json';
import { AI_PLACE_OUTCOMES, AI_PROVIDERS, AI_SENDS, AI_TASK_BLOCKS, AI_TASK_KINDS } from './enums';
import { AI_FAILURES } from './failures';
import en from './i18n/en.json';
import id from './i18n/id.json';
import { aiMessages } from './i18n';
import { DEFAULT_LOCALE, LOCALE_CODES } from '../i18n/locales';

describe('AI strings', () => {
  it('every registered UI language has its own AI file, with English\'s keys (found by name, alpha-3 job 5)', () => {
    const aiKeys = Object.keys(aiMessages[DEFAULT_LOCALE]).sort();
    expect(aiKeys.length).toBeGreaterThan(0);
    const stems = readdirSync(resolve(__dirname, 'i18n')).filter((f) => /^[a-z]{2,3}\.json$/.test(f)).map((f) => f.slice(0, -5));
    for (const code of LOCALE_CODES) {
      expect(stems, `src/lib/ai/i18n/${code}.json`).toContain(code);
      expect(Object.keys(aiMessages[code]).sort(), `${code} AI keys`).toEqual(aiKeys);
    }
  });

  it('en and id have the same keys, all `ai.*`, none blank', () => {
    expect(Object.keys(id).sort()).toEqual(Object.keys(en).sort());
    for (const [k, v] of [...Object.entries(en), ...Object.entries(id)]) {
      expect(k.startsWith('ai.'), k).toBe(true);
      expect(v.trim(), k).not.toBe('');
    }
  });

  it('no AI key lives in the app-wide files (the plain bundle holds those)', () => {
    expect(Object.keys(main).filter((k) => k.startsWith('ai.'))).toEqual([]);
  });

  it('placeholders match English in every registered language', () => {
    const vars = (s: string) => [...s.matchAll(/\{(\w+)\}/g)].map((m) => m[1]).sort();
    for (const code of LOCALE_CODES)
      for (const k of Object.keys(en) as (keyof typeof en)[]) expect(vars(aiMessages[code][k]), `${code} ${k}`).toEqual(vars(en[k]));
  });

  it('every ta() key literal is in the AI en.json, and nothing outside src/lib/ai uses ta()', () => {
    const src = resolve(__dirname, '../..');
    const files = (dir: string): string[] =>
      readdirSync(dir).flatMap((name) => {
        const path = join(dir, name);
        if (statSync(path).isDirectory()) return name === 'types' ? [] : files(path);
        return /\.(ts|svelte)$/.test(name) && !name.endsWith('.test.ts') ? [path] : [];
      });
    const missing: string[] = [];
    const outside: string[] = [];
    for (const file of files(src)) {
      const text = readFileSync(file, 'utf8');
      for (const m of text.matchAll(/\bta\(\s*(['"])([\w.-]+)\1/g)) {
        if (!(m[2] in en)) missing.push(`${file.slice(src.length + 1)}: ${m[2]}`);
        if (!file.startsWith(join(src, 'lib', 'ai') + sep)) outside.push(file);
      }
      for (const m of text.matchAll(/\bt\(\s*(['"])(ai\.[\w.-]+)\1/g)) missing.push(`${file.slice(src.length + 1)}: t(${m[2]})`);
    }
    expect(missing).toEqual([]);
    expect(outside).toEqual([]);
  });

  it('every failure, send and provider has its string (M9a #28)', () => {
    const keys = [...AI_FAILURES.map((f) => `ai.failure.${f}`), ...AI_SENDS.map((s) => `ai.send.${s}`), ...AI_PROVIDERS.map((p) => `ai.provider.${p}`)];
    expect(keys.filter((k) => !(k in en))).toEqual([]);
    const known = new Set(keys);
    expect(Object.keys(en).filter((k) => /^ai\.(failure|send|provider)\./.test(k) && !known.has(k))).toEqual([]);
  });

  it('the names of DoD #28, in both languages', () => {
    const names: [string, string, string][] = [
      ['ai.memory.title', 'Story memory', 'Memori cerita'],
      ['ai.memory.build', 'Build story memory…', 'Buat memori cerita…'],
      ['ai.key.add', 'Add key', 'Tambah API key'],
      ['ai.state.keySaved', 'Key saved', 'API key tersimpan'],
      ['ai.key.remove', 'Remove key', 'Hapus API key'],
      ['ai.test', 'Test connection', 'Uji koneksi'],
      ['ai.state.unavailable', 'Not available yet', 'Belum tersedia'],
      ['ai.consent.allow', 'Allow for this project', 'Izinkan untuk proyek ini'],
      ['ai.consent.cancel', 'Not now', 'Nanti dulu'],
      ['ai.memory.keepFresh', 'Refresh after I edit', 'Perbarui setelah diedit'],
      ['ai.chatgpt.continue', 'Continue with ChatGPT', 'Continue with ChatGPT'],
      ['ai.chatgpt.disclosure', 'Eligible usage in this app uses your ChatGPT plan. Manage usage in your ChatGPT settings.', id['ai.chatgpt.disclosure']],
      ['ai.settings.hint', "Nothing is sent until you click. Keys stay in your system's keychain.", id['ai.settings.hint']],
    ];
    for (const [k, e, i] of names) {
      expect(en[k as keyof typeof en], k).toBe(e);
      expect(id[k as keyof typeof id], k).toBe(i);
    }
  });

  it('M9b #31: a name per task kind, and the names of the DoD in both languages', () => {
    for (const kind of AI_TASK_KINDS) expect(`ai.task.${kind}` in en, kind).toBe(true);
    const names: [string, string, string][] = [
      ['ai.task.edit', 'Suggest edits', 'Sarankan suntingan'],
      ['ai.task.feedback', 'Feedback', 'Masukan'],
      ['ai.task.continuity', 'Check continuity', 'Periksa kesinambungan'],
      ['ai.task.ask', 'Ask your manuscript', 'Tanya naskahmu'],
      ['ai.note.label', 'AI note', 'Catatan AI'],
    ];
    for (const [k, e, i] of names) {
      expect(en[k as keyof typeof en], k).toBe(e);
      expect(id[k as keyof typeof id], k).toBe(i);
    }
  });

  it('M9b #31: the app-wide files gain only the neutral History labels (no compile frame: the check gives its whole text)', () => {
    expect(main['history.reason.before_apply' as keyof typeof main]).toBe('before applying changes');
    expect(main['history.kind.apply' as keyof typeof main]).toBe('Applied changes');
    const words = /\b(ai|AI)\b/;
    const REPORT = ['report.privacy', 'report.noAi'];
    expect(Object.entries(main).filter(([k, v]) => words.test(v) && !REPORT.includes(k)).map(([k]) => k)).toEqual([]);
  });

  it('M9b: every outcome and every block reason has its string', () => {
    for (const o of AI_PLACE_OUTCOMES) expect(`ai.outcome.${o}` in en, o).toBe(true);
    for (const r of AI_TASK_BLOCKS) expect(`ai.reason.${r}` in en, r).toBe(true);
  });
});
