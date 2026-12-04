import { readdirSync, readFileSync, statSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { afterEach, describe, expect, it } from 'vitest';
import { detectLocale, getLocale, intlTag, messages, setLocale, t } from './index';
import { DEFAULT_LOCALE, isLocale, LOCALES, LOCALE_CODES } from './locales';
import type { FamilyNote, FamilyRelation } from '../ipc';
import { NOTES, RELATIONS } from '../names/family';
import { UPDATE_FAILURES } from '../update/failures';

afterEach(() => setLocale('en'));

describe('i18n', () => {
  it('has the same keys in every registered locale', () => {
    const want = Object.keys(messages[DEFAULT_LOCALE]).sort();
    for (const code of LOCALE_CODES) expect(Object.keys(messages[code]).sort(), code).toEqual(want);
  });

  it('the registry is complete: one entry per JSON file (UI and AI), each with its formats and a picker label', () => {
    const stems = (dir: string) =>
      readdirSync(dir)
        .filter((f) => /^[a-z]{2,3}\.json$/.test(f))
        .map((f) => f.slice(0, -5))
        .sort();
    expect([...LOCALE_CODES].sort()).toEqual(stems(__dirname));
    expect([...LOCALE_CODES].sort(), 'src/lib/ai/i18n/<code>.json').toEqual(stems(resolve(__dirname, '../ai/i18n')));
    expect([...LOCALE_CODES].sort(), 'src/lib/sync/i18n/<code>.json').toEqual(stems(resolve(__dirname, '../sync/i18n')));
    for (const code of LOCALE_CODES) {
      const def = LOCALES[code];
      expect(def.code, code).toBe(code);
      expect(def.nativeName.trim(), code).not.toBe('');
      expect(Intl.DateTimeFormat.supportedLocalesOf([def.intl]), `${code} ${def.intl}`).toEqual([def.intl]);
      expect(def.weekStart, code).toBeGreaterThanOrEqual(0);
      expect(def.weekStart, code).toBeLessThanOrEqual(6);
      expect(messages[DEFAULT_LOCALE][def.settingsKey], code).toBeTruthy();
    }
  });

  it('dates and numbers follow the registry (English as en-GB, whose numbers are en-US\'s; Indonesian as id-ID)', () => {
    expect(LOCALES.en.intl).toBe('en-GB');
    expect(LOCALES.id.intl).toBe('id-ID');
    setLocale('en');
    expect(intlTag()).toBe('en-GB');
    for (const n of [0, 1840, 1234.5678, -38000.25, 1e6]) expect(new Intl.NumberFormat('en-GB').format(n)).toBe(new Intl.NumberFormat('en-US').format(n));
    setLocale('id');
    expect(intlTag()).toBe('id-ID');
  });

  it('placeholders match English in every registered language', () => {
    const vars = (s: string) => [...s.matchAll(/\{(\w+)\}/g)].map((m) => m[1]).sort();
    const en = messages[DEFAULT_LOCALE];
    for (const code of LOCALE_CODES)
      for (const k of Object.keys(en) as (keyof typeof en)[]) expect(vars(messages[code][k]), `${code} ${k}`).toEqual(vars(en[k]));
  });

  it('has no empty strings', () => {
    for (const table of Object.values(messages)) {
      for (const value of Object.values(table)) expect(value.trim()).not.toBe('');
    }
  });

  it('interpolates vars and switches locale', () => {
    expect(t('binder.actions', { title: 'Rooftop' })).toBe('Actions for Rooftop');
    setLocale('id');
    expect(t('binder.actions', { title: 'Atap' })).toBe('Tindakan untuk Atap');
  });

  it('never says git (M3 DoD #20): no git word in any string', () => {
    const words = /\b(git|commit|commits|committed|repository|repo|branch|checkout|hash)\b/i;
    const caps = /\b(HEAD|SHA)\b/;
    const offenders: string[] = [];
    for (const [locale, table] of Object.entries(messages)) {
      for (const [key, value] of Object.entries(table)) if (words.test(value) || caps.test(value)) offenders.push(`${locale} ${key}: ${value}`);
    }
    expect(offenders).toEqual([]);
    expect(words.test('Saved the commit')).toBe(true);
    expect(caps.test('detached HEAD')).toBe(true);
    expect(words.test('Hashtags and branches')).toBe(false);
  });

  it('M3 names the DoD lists', () => {
    const pairs: [string, string, string][] = [
      ['view.history', 'History', 'Riwayat'],
      ['snapshot.title', 'Snapshot', 'Snapshot'],
      ['history.checkpoint', 'Checkpoint', 'Titik simpan'],
      ['compare.title', 'Compare', 'Bandingkan'],
      ['history.restoreConfirm', 'Restore', 'Pulihkan'],
      ['history.tabWriting', 'Writing', 'Tulisan'],
      ['search.title', 'Search', 'Pencarian'],
      ['search.replaceOne', 'Replace', 'Ganti'],
      ['history.tabConflicts', 'Conflicts', 'Konflik'],
      ['conflict.keepMine', 'Keep mine', 'Pakai versiku'],
      ['conflict.takeTheirs', 'Take theirs', 'Pakai versi lain'],
    ];
    for (const [key, en, id] of pairs) {
      expect(messages.en[key as keyof typeof messages.en], key).toBe(en);
      expect(messages.id[key as keyof typeof messages.id], key).toBe(id);
    }
  });

  it('M4 names the DoD lists (#25)', () => {
    const pairs: [string, string, string][] = [
      ['codex.title', 'Codex', 'Kodeks'],
      ['codex.characters', 'Characters', 'Tokoh'],
      ['codex.places', 'Places', 'Tempat'],
      ['codex.items', 'Items', 'Benda'],
      ['codex.aliases', 'Aliases', 'Alias'],
      ['codex.summary', 'Summary', 'Ringkasan'],
      ['codex.appearsIn', 'Appears in', 'Muncul di'],
      ['codex.create', 'Create Codex entry', 'Buat entri Kodeks'],
      ['codex.namesOpen', 'Name generator', 'Pembuat nama'],
      ['names.title', 'Names', 'Nama'],
      ['names.shortlist', 'Shortlist', 'Daftar pilihan'],
      ['template.title', 'Template', 'Template'],
      ['codex.saveTemplate', 'Save as template', 'Simpan sebagai template'],
      ['settings.sources', 'Sources', 'Sumber'],
    ];
    for (const [key, en, id] of pairs) {
      expect(messages.en[key as keyof typeof messages.en], key).toBe(en);
      expect(messages.id[key as keyof typeof messages.id], key).toBe(id);
    }
    for (const key of ['age', 'occupation', 'origin', 'role', 'era', 'region', 'setting', 'owner']) {
      expect(messages.en[`codex.field.${key}` as keyof typeof messages.en], key).toBeTruthy();
      expect(messages.id[`codex.field.${key}` as keyof typeof messages.id], key).toBeTruthy();
    }
  });

  it('M7b names the DoD lists (#24)', () => {
    const pairs: [string, string, string][] = [
      ['plan.title', 'Plan', 'Rencana'],
      ['plan.step.1', 'One sentence', 'Satu kalimat'],
      ['plan.step.2', 'One paragraph', 'Satu paragraf'],
      ['plan.step.3', 'Characters', 'Tokoh'],
      ['plan.step.4', 'One page', 'Satu halaman'],
      ['plan.step.5', 'Character charts', 'Lembar tokoh'],
      ['plan.step.6', 'Scene list', 'Daftar adegan'],
      ['plan.step.7', 'Scene notes', 'Catatan adegan'],
      ['plan.addScene', 'Add a scene', 'Tambah adegan'],
      ['family.button', 'Family…', 'Keluarga…'],
      ['family.createAll', 'Create all', 'Buat semua'],
      ['family.role.father', 'Father', 'Ayah'],
      ['family.role.mother', 'Mother', 'Ibu'],
      ['family.role.sibling', 'Sibling', 'Saudara'],
      ['family.role.spouse', 'Spouse', 'Pasangan'],
      ['family.role.child', 'Child', 'Anak'],
      ['family.role.grandparent', 'Grandparent', 'Kakek-nenek'],
      ['codex.lore', 'Lore', 'Lore'],
      ['codex.kind.lore', 'Lore', 'Lore'],
      ['codex.link', 'Underline mentions', 'Garis bawahi sebutan'],
    ];
    for (const [key, en, id] of pairs) {
      expect(messages.en[key as keyof typeof messages.en], key).toBe(en);
      expect(messages.id[key as keyof typeof messages.id], key).toBe(id);
    }
    for (const key of ['codex.field.category', 'codex.field.applies_to', 'codex.linkOff', 'codex.filter', 'codex.filterAll', 'codex.newLore']) {
      expect(messages.en[key as keyof typeof messages.en], key).toBeTruthy();
      expect(messages.id[key as keyof typeof messages.id], key).toBeTruthy();
    }
  });

  it('every FamilyRelation and FamilyNote has its words in both locales (#24)', () => {
    for (const r of RELATIONS) {
      expect(messages.en[`family.rel.${r}` as keyof typeof messages.en], r).toBeTruthy();
      expect(messages.id[`family.rel.${r}` as keyof typeof messages.id], r).toBeTruthy();
    }
    for (const n of NOTES) {
      expect(messages.en[`family.note.${n}` as keyof typeof messages.en], n).toBeTruthy();
      expect(messages.id[`family.note.${n}` as keyof typeof messages.id], n).toBeTruthy();
    }
    const relations: Record<FamilyRelation, true> = { father: true, mother: true, parent: true, child: true, sibling: true, spouse: true, grandparent: true, grandchild: true, cousin: true, aunt: true, uncle: true, nibling: true };
    const notes: Record<FamilyNote, true> = { no_generation_match: true, no_reading_match: true, no_birth_order_name: true, no_father: true, no_mother: true, no_family_name: true };
    expect([...RELATIONS].sort()).toEqual(Object.keys(relations).sort());
    expect([...NOTES].sort()).toEqual(Object.keys(notes).sort());
    for (let i = 1; i <= 7; i++) {
      for (const k of ['plan.step', 'plan.hint']) {
        expect(messages.en[`${k}.${i}` as keyof typeof messages.en]).toBeTruthy();
        expect(messages.id[`${k}.${i}` as keyof typeof messages.id]).toBeTruthy();
      }
    }
  });

  it('every culture of the bundled name lists has a name in both locales (#25)', () => {
    const dataset = JSON.parse(readFileSync(resolve(__dirname, '../../../src-tauri/resources/names.v1.json'), 'utf8')) as { cultures: Record<string, unknown> };
    const codes = [...new Set([...Object.keys(dataset.cultures), 'en', 'id', 'jv', 'su', 'ja', 'zh', 'ko', 'es', 'ar'])];
    for (const code of codes) {
      expect(messages.en[`names.culture.${code}` as keyof typeof messages.en], code).toBeTruthy();
      expect(messages.id[`names.culture.${code}` as keyof typeof messages.id], code).toBeTruthy();
    }
  });

  it('M10 every UpdateFailure has its status line, plus the other update strings (#21)', () => {
    for (const locale of LOCALE_CODES) {
      const m = messages[locale] as Record<string, string>;
      for (const f of UPDATE_FAILURES) expect(m[`update.status.${f}`], `${locale} update.status.${f}`).toBeTruthy();
      for (const k of ['update.status.disabled', 'update.restartRefused', 'update.unfinishedToast', 'alpha.pill']) expect(m[k], `${locale} ${k}`).toBeTruthy();
      for (const code of LOCALE_CODES) {
        const label = (JSON.parse(readFileSync(resolve(__dirname, `../ai/i18n/${code}.json`), 'utf8')) as Record<string, string>)['ai.about.withAi'];
        expect(label, `${code} ai.about.withAi`).toBeTruthy();
        expect(Object.values(m), `${locale} holds ${code}'s "${label}"`).not.toContain(label);
      }
    }
  });

  it('detects Indonesian from the OS language', () => {
    expect(detectLocale('id-ID')).toBe('id');
    expect(detectLocale('en-GB')).toBe('en');
    expect(detectLocale('ID')).toBe('id');
    expect(detectLocale('id_ID')).toBe('id');
    expect(detectLocale('ido')).toBe('en');
    expect(detectLocale('fr-FR')).toBe('en');
    expect(detectLocale('')).toBe('en');
  });

  it('isLocale takes the registered codes only, never an inherited name', () => {
    for (const c of LOCALE_CODES) expect(isLocale(c), c).toBe(true);
    for (const v of ['constructor', 'toString', '__proto__', 'hasOwnProperty', 'auto', 'EN', 'fr', '', 1, null, undefined]) expect(isLocale(v), String(v)).toBe(false);
  });
});

describe('i18n keys used in src/', () => {
  const src = resolve(__dirname, '../..');
  const files = (dir: string): string[] =>
    readdirSync(dir).flatMap((name) => {
      const path = join(dir, name);
      if (statSync(path).isDirectory()) return name === 'types' ? [] : files(path);
      return /\.(ts|svelte)$/.test(name) && !name.endsWith('.test.ts') ? [path] : [];
    });

  it('every t() key literal is in en.json', () => {
    const missing: string[] = [];
    let seen = 0;
    for (const file of files(src)) {
      for (const m of readFileSync(file, 'utf8').matchAll(/\bt\(\s*(['"])([\w.-]+)\1/g)) {
        seen++;
        if (!(m[2] in messages.en)) missing.push(`${file.slice(src.length + 1)}: ${m[2]}`);
      }
    }
    expect(seen).toBeGreaterThan(50);
    expect(missing).toEqual([]);
  });

  it('setLocale switches t() and the document language', () => {
    setLocale('id');
    expect(getLocale()).toBe('id');
    expect(t('binder.contents')).toBe('Daftar Isi');
    expect(document.documentElement.lang).toBe('id');
  });
});
