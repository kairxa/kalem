import { readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { describe, expect, it } from 'vitest';

const root = join(dirname(fileURLToPath(import.meta.url)), '..');
const load = (lang: string): Record<string, string> => JSON.parse(readFileSync(join(root, 'src/lib/i18n', `${lang}.json`), 'utf8'));
const en = load('en');
const id = load('id');
const M7B_KEY = /^(plan\.|family\.|codex\.lore|codex\.link|codex\.filter|codex\.field\.(category|applies_to)$)/;

function union(file: string): string[] {
  const text = readFileSync(join(root, 'src/lib/ipc/types', file), 'utf8');
  return [...text.matchAll(/"([a-z_]+)"/g)].map((m) => m[1]);
}

describe('M7b strings (#24)', () => {
  it('every plan.*, family.*, codex.lore*, codex.link*, codex.filter* and the two lore fields exist in both languages', () => {
    const keys = [...new Set([...Object.keys(en), ...Object.keys(id)].filter((k) => M7B_KEY.test(k)))].sort();
    expect(keys.length, 'the M7b keys').toBeGreaterThan(100);
    expect(keys.filter((k) => !(k in en)), 'missing in en.json').toEqual([]);
    expect(keys.filter((k) => !(k in id)), 'missing in id.json').toEqual([]);
    for (const k of keys) {
      expect(en[k].trim(), `en ${k} is blank`).not.toBe('');
      expect(id[k].trim(), `id ${k} is blank`).not.toBe('');
      const vars = (s: string) => [...s.matchAll(/\{(\w+)\}/g)].map((m) => m[1]).sort();
      expect(vars(id[k]), `${k}: placeholders differ`).toEqual(vars(en[k]));
    }
  });

  it('family.rel.<relation> and family.note.<note> exist for every FamilyRelation and FamilyNote', () => {
    const relations = union('FamilyRelation.ts');
    const notes = union('FamilyNote.ts');
    expect(relations.length).toBe(12);
    expect(notes.length).toBe(6);
    for (const r of relations) for (const d of [en, id]) expect(d[`family.rel.${r}`], `family.rel.${r}`).toBeTruthy();
    for (const n of notes) for (const d of [en, id]) expect(d[`family.note.${n}`], `family.note.${n}`).toBeTruthy();
  });

  it('the named pairs read as the DoD says', () => {
    const pairs: [string, string, string][] = [
      ['plan.title', 'Plan', 'Rencana'],
      ['plan.step.1', 'One sentence', 'Satu kalimat'],
      ['plan.step.2', 'One paragraph', 'Satu paragraf'],
      ['plan.step.3', 'Characters', 'Tokoh'],
      ['plan.step.4', 'One page', 'Satu halaman'],
      ['plan.step.5', 'Character charts', 'Lembar tokoh'],
      ['plan.step.6', 'Scene list', 'Daftar adegan'],
      ['plan.step.7', 'Scene notes', 'Catatan adegan'],
      ['family.button', 'Family…', 'Keluarga…'],
      ['family.createAll', 'Create all', 'Buat semua'],
      ['family.role.father', 'Father', 'Ayah'],
      ['family.role.mother', 'Mother', 'Ibu'],
      ['family.role.sibling', 'Sibling', 'Saudara'],
      ['family.role.spouse', 'Spouse', 'Pasangan'],
      ['family.role.child', 'Child', 'Anak'],
      ['family.role.grandparent', 'Grandparent', 'Kakek-nenek'],
      ['codex.lore', 'Lore', 'Lore'],
      ['codex.link', 'Underline mentions', 'Garis bawahi sebutan'],
    ];
    for (const [key, e, i] of pairs) {
      expect(en[key], `en ${key}`).toBe(e);
      expect(id[key], `id ${key}`).toBe(i);
    }
  });
});
