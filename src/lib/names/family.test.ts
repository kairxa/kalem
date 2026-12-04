import { afterEach, describe, expect, it } from 'vitest';
import rulesData from '../../../src-tauri/resources/family.v1.json';
import { setLocale } from '../i18n';
import type { CodexEntry, CultureInfo, EntryName } from '../ipc';
import { entryRelations, nameCulture, noControls, personFromEntry, relationText, ruleControls, type RulesBlock } from './family';

const culture = (code: string, order: CultureInfo['order'], families: number): CultureInfo => ({ code, name: code, order, families, given: 10, family: 10, single: 0, macrons: false });
const CULTURES = [culture('en', 'given-family', 1), culture('es', 'given-family', 2), culture('ja', 'family-given', 1), culture('jv', 'single', 0), culture('ar', 'given-family', 1)];
const name = (n: Partial<EntryName> & { culture: string }): EntryName => ({ given: null, family: null, single: null, patronym: null, native: null, ...n });
const entry = (title: string, n: EntryName | null = null, extra: Partial<CodexEntry> = {}): CodexEntry => ({
  id: 'x',
  kind: 'character',
  title,
  aliases: [],
  summary: null,
  tint: null,
  meta: {},
  path: '',
  link: true,
  family: [],
  name: n,
  ...extra,
});
const parts = (e: CodexEntry, culture: string | null = null) => personFromEntry(e, culture, CULTURES).parts.map((p) => [p.kind, p.text, p.culture]);
const blocks = rulesData.cultures as Record<string, RulesBlock>;

afterEach(() => setLocale('en'));

describe('personFromEntry', () => {
  it('without name: the last word is the family part (English by default)', () => {
    const p = personFromEntry(entry('Mara Kisaragi'), null, CULTURES);
    expect(p.parts.map((x) => [x.kind, x.text])).toEqual([
      ['given', 'Mara'],
      ['family', 'Kisaragi'],
    ]);
    expect(p.display).toBe('Mara Kisaragi');
    expect(p.culture).toBe('en');
    expect(p.gender).toBe('u');
    expect(nameCulture(p)).toBe('en');
  });

  it('a one-word title is a given part (a single name in a single-name culture)', () => {
    expect(parts(entry('Tokio'))).toEqual([['given', 'Tokio', 'en']]);
    expect(parts(entry('Sutrisno'), 'jv')).toEqual([['single', 'Sutrisno', 'jv']]);
    expect(personFromEntry(entry('Sutrisno'), 'jv', CULTURES).order).toBe('single');
  });

  it('several given words keep together before the family part', () => {
    expect(parts(entry('Mary Ann Smith'))).toEqual([
      ['given', 'Mary Ann', 'en'],
      ['family', 'Smith', 'en'],
    ]);
  });

  it('in a family-given culture the parts follow its order', () => {
    const p = personFromEntry(entry('Yuki Sato'), 'ja', CULTURES);
    expect(p.parts.map((x) => x.kind)).toEqual(['family', 'given']);
    expect(p.display).toBe('Sato Yuki');
  });

  it('from name: its parts; a two-word family in a culture with two family parts is two parts', () => {
    const e = entry('Lucía García López', name({ culture: 'es', given: 'Lucía', family: 'García López' }));
    expect(parts(e)).toEqual([
      ['given', 'Lucía', 'es'],
      ['family', 'García', 'es'],
      ['family', 'López', 'es'],
    ]);
    expect(parts(entry('Ann Lee Smith', name({ culture: 'en', given: 'Ann', family: 'Lee Smith' })))).toEqual([
      ['given', 'Ann', 'en'],
      ['family', 'Lee Smith', 'en'],
    ]);
  });

  it('from name: a patronym right after the given part; a mixed culture splits given and family', () => {
    const ar = entry('Ali bin Omar Haddad', name({ culture: 'ar', given: 'Ali', patronym: 'bin Omar', family: 'Haddad' }));
    expect(parts(ar)).toEqual([
      ['given', 'Ali', 'ar'],
      ['patronym', 'bin Omar', 'ar'],
      ['family', 'Haddad', 'ar'],
    ]);
    const mixed = personFromEntry(entry('Budi Sato', name({ culture: 'id+ja', given: 'Budi', family: 'Sato' })), null, CULTURES);
    expect(mixed.culture).toBe('id+ja');
    expect(mixed.parts.map((x) => [x.kind, x.culture])).toEqual([
      ['family', 'ja'],
      ['given', 'id'],
    ]);
    expect(nameCulture(mixed)).toBe('ja');
  });

  it('a native script split by spaces goes to its parts; one joined CJK string stays whole', () => {
    expect(personFromEntry(entry('Maria Lopez', name({ culture: 'en', given: 'Maria', family: 'Lopez', native: 'Ma Lo' })), null, CULTURES).parts.map((p) => p.native)).toEqual(['Ma', 'Lo']);
    expect(personFromEntry(entry('Sato Yuki', name({ culture: 'ja', given: 'Yuki', family: 'Sato', native: '佐藤悠希' })), null, CULTURES).parts.map((p) => p.native)).toEqual([null, null]);
  });

  it('the culture picked wins over the entry name\'s', () => {
    expect(personFromEntry(entry('Mara Kisaragi', name({ culture: 'ja', given: 'Mara', family: 'Kisaragi' })), 'en', CULTURES).culture).toBe('en');
  });
});

describe('relations', () => {
  it('relation text in English and Indonesian', () => {
    expect(relationText('mother', 'Mara Kisaragi')).toBe("Mara Kisaragi's mother");
    expect(relationText('grandchild', 'Sumi')).toBe("Sumi's grandchild");
    setLocale('id');
    expect(relationText('mother', 'Mara')).toBe('ibu Mara');
    expect(relationText('sibling', 'Kai')).toBe('saudara Kai');
  });

  it('only links to live entries show, in file order', () => {
    const live = new Map([
      ['a', entry('Mara Kisaragi', null, { id: 'a' })],
      ['b', entry('Kai Asano', null, { id: 'b' })],
    ]);
    const e = entry('Sumi', null, {
      family: [
        { relation: 'mother', of: 'gone' },
        { relation: 'grandparent', of: 'a' },
        { relation: 'mother', of: 'b' },
      ],
    });
    expect(entryRelations(e, (id) => live.get(id) ?? null).map((r) => [r.relation, r.other.id])).toEqual([
      ['grandparent', 'a'],
      ['mother', 'b'],
    ]);
  });
});

describe('ruleControls (the rules strip)', () => {
  const shown = (...cultures: string[]) => {
    const c = ruleControls(blocks, cultures);
    return [c.keepSurname && 'keep', c.reading && 'reading', c.birthOrder && 'birth', c.generation && 'generation', c.nasab && 'nasab', ...c.lines].filter(Boolean);
  };
  it('per culture: es none, en keep surname, ja three, ko/zh generation, ar nasab, id line with clan, jv/su line without', () => {
    expect(shown('es')).toEqual([]);
    expect(noControls(ruleControls(blocks, ['es']))).toBe(true);
    expect(shown('en')).toEqual(['keep']);
    expect(shown('ja')).toEqual(['keep', 'reading', 'birth']);
    expect(shown('ko')).toEqual(['generation']);
    expect(shown('zh')).toEqual(['generation']);
    expect(shown('ar')).toEqual(['nasab']);
    expect(shown('id')).toEqual(['clan', 'patronym']);
    expect(shown('jv')).toEqual(['patronym']);
    expect(shown('su')).toEqual(['patronym']);
    expect(shown('xx')).toEqual([]);
  });
  it('a mixed family shows what either culture knows', () => {
    expect(shown('id', 'ja')).toEqual(['keep', 'reading', 'birth', 'clan', 'patronym']);
  });
});
