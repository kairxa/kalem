import { describe, expect, it } from 'vitest';

import type { FamilyPlan } from '../lib/ipc/types/FamilyPlan';
import type { FamilyRequest } from '../lib/ipc/types/FamilyRequest';
import type { FamilySuggestion } from '../lib/ipc/types/FamilySuggestion';
import type { GeneratedName } from '../lib/ipc/types/GeneratedName';
import type { NamePart } from '../lib/ipc/types/NamePart';
import fx from '../../src-tauri/tests/fixtures/contract/family.json';
import { flowValue } from './mock-front';
import { familyAliases, familyLine, familyLinks, nameLine, readingPrefix, suggestFamily, type FamilyRulesData } from './mock-family';
import type { NamesData } from './mock-names';
import { MOCK_RESOURCES } from './mock-resources';
import { timing } from '../lib/testing/timing';

const data = fx.data as unknown as NamesData;
const rules = fx.rules as unknown as FamilyRulesData;
const NOTES = ['no_generation_match', 'no_reading_match', 'no_birth_order_name', 'no_father', 'no_mother', 'no_family_name'];

type Expect = Record<string, unknown>;
interface SuggestCase {
  name: string;
  request: FamilyRequest;
  expect: Expect;
}

const given = (n: GeneratedName): NamePart => n.parts.find((p) => p.kind === 'given' || p.kind === 'single')!;
const family = (n: GeneratedName): string[] => n.parts.filter((p) => p.kind === 'family').map((p) => p.text);
const patronym = (n: GeneratedName): string | null => n.parts.find((p) => p.kind === 'patronym')?.text ?? null;

function inData(p: NamePart): boolean {
  const c = data.cultures[p.culture];
  if (!c) return false;
  const list = p.kind === 'family' ? c.family : p.kind === 'single' ? c.single : c.given;
  return (list ?? []).some((x) => x.t === p.text);
}

function always(req: FamilyRequest, got: FamilySuggestion, name: string): void {
  const others = [req.person, ...req.members.map((m) => m.name)];
  const seen = new Set<string>();
  got.names.forEach((n, i) => {
    expect(seen.has(n.display), `${name}: candidate ${i} repeats`).toBe(false);
    seen.add(n.display);
    expect(n.display, `${name}: candidate ${i} display`).toBe(n.parts.map((p) => p.text).join(' '));
    for (const o of others) {
      expect(n.display === o.display, `${name}: candidate ${i} is a family name`).toBe(false);
      const og = o.parts.find((p) => p.kind === 'given' || p.kind === 'single');
      if (og) expect(given(n).text === og.text, `${name}: candidate ${i} given taken`).toBe(false);
    }
    n.parts.forEach((p, j) => {
      if (!got.derived.includes(p.kind) && p.kind !== 'patronym') expect(inData(p), `${name}: candidate ${i} part ${j} not in data`).toBe(true);
    });
  });
  const ranks = got.notes.map((x) => NOTES.indexOf(x));
  expect(
    ranks.every((r, i) => i === 0 || ranks[i - 1] < r),
    `${name}: notes order`,
  ).toBe(true);
}

function checkExpect(got: FamilySuggestion, e: Expect, name: string): void {
  const each = (f: (n: GeneratedName, i: number) => void) => got.names.forEach(f);
  if ('count' in e) expect(got.names.length, `${name}: count`).toBe(e.count);
  if ('count_max' in e) {
    expect(got.names.length <= (e.count_max as number), `${name}: count_max`).toBe(true);
    expect(got.names.length > 0, `${name}: some`).toBe(true);
  }
  if ('derived' in e) expect(got.derived, `${name}: derived`).toEqual(e.derived);
  if ('notes' in e) expect(got.notes, `${name}: notes`).toEqual(e.notes);
  if ('culture' in e) each((n, i) => expect(n.culture, `${name}: ${i} culture`).toBe(e.culture));
  if ('order' in e) each((n, i) => expect(n.order, `${name}: ${i} order`).toBe(e.order));
  if ('parts' in e) each((n, i) => expect(n.parts.map((p) => p.kind), `${name}: ${i} parts`).toEqual(e.parts));
  if ('gender_in' in e) each((n, i) => expect((e.gender_in as string[]).includes(n.gender), `${name}: ${i} gender`).toBe(true));
  if ('family_texts' in e) each((n, i) => expect(family(n), `${name}: ${i} family`).toEqual(e.family_texts));
  if ('family_count' in e) each((n, i) => expect(family(n).length, `${name}: ${i} family count`).toBe(e.family_count));
  for (const [k, t] of Object.entries((e.family_at ?? {}) as Record<string, string>)) each((n, i) => expect(family(n)[Number(k)], `${name}: ${i} family ${k}`).toBe(t));
  for (const [k, t] of Object.entries((e.family_not_at ?? {}) as Record<string, string[]>))
    each((n, i) => {
      const f = family(n)[Number(k)];
      expect(f !== undefined && !t.includes(f), `${name}: ${i} family ${k}`).toBe(true);
    });
  if ('family_not' in e) each((n, i) => expect(family(n).some((f) => (e.family_not as string[]).includes(f)), `${name}: ${i} family_not`).toBe(false));
  if ('family_culture' in e) each((n, i) => n.parts.filter((p) => p.kind === 'family').forEach((p) => expect(p.culture, `${name}: ${i} family culture`).toBe(e.family_culture)));
  if ('given_text' in e) each((n, i) => expect(given(n).text, `${name}: ${i} given`).toBe(e.given_text));
  if ('given_in' in e) each((n, i) => expect((e.given_in as string[]).includes(given(n).text), `${name}: ${i} given_in`).toBe(true));
  if ('given_kind' in e) each((n, i) => expect(given(n).kind, `${name}: ${i} given kind`).toBe(e.given_kind));
  if ('given_culture' in e) each((n, i) => expect(given(n).culture, `${name}: ${i} given culture`).toBe(e.given_culture));
  if ('given_native_in' in e) each((n, i) => expect((e.given_native_in as string[]).includes(given(n).native ?? ''), `${name}: ${i} native_in`).toBe(true));
  if ('given_native_prefix' in e) each((n, i) => expect((given(n).native ?? '').startsWith(e.given_native_prefix as string), `${name}: ${i} prefix`).toBe(true));
  if ('given_native_char_at' in e) {
    const { pos, char } = e.given_native_char_at as { pos: number; char: string };
    each((n, i) => {
      const nat = [...(given(n).native ?? '')];
      expect(nat.length === 2 && nat[pos] === char, `${name}: ${i} char_at`).toBe(true);
    });
  }
  if ('patronym' in e) each((n, i) => expect(patronym(n), `${name}: ${i} patronym`).toBe(e.patronym));
  if ('patronym_by_gender' in e) {
    const by = e.patronym_by_gender as { m: string; f: string };
    each((n, i) => expect(patronym(n), `${name}: ${i} patronym by gender`).toBe(n.gender === 'f' ? by.f : by.m));
  }
  if ('no_patronym' in e) each((n, i) => expect(patronym(n), `${name}: ${i} no patronym`).toBe(null));
}

describe('family.json › suggest (the mock)', () => {
  const cases = fx.suggest as unknown as SuggestCase[];
  it('has 30 or more cases', () => expect(cases.length).toBeGreaterThanOrEqual(30));
  for (const c of cases) {
    it(c.name, () => {
      const run = (r: FamilyRequest) => suggestFamily(data, rules, r, () => 0);
      if ('error' in c.expect) {
        let kind: unknown = null;
        try {
          run(c.request);
        } catch (e) {
          kind = (e as { kind?: string }).kind;
        }
        expect(kind, c.name).toBe(c.expect.error);
        return;
      }
      const got = run(c.request);
      always(c.request, got, c.name);
      checkExpect(got, c.expect, c.name);
      expect(run(c.request), `${c.name}: same seed`).toEqual(got);
      if (got.names.length >= 10) expect(run({ ...c.request, seed: (c.request.seed ?? 0) + 1 }).names, `${c.name}: seed + 1`).not.toEqual(got.names);
    });
  }
  it('another seed gives another list (20 candidates)', () => {
    const c = (fx.suggest as unknown as SuggestCase[]).find((x) => x.name.startsWith('en shared: with keep_surname'))!;
    const req: FamilyRequest = { ...c.request, count: 20, gender: 'any' };
    const a = suggestFamily(data, rules, req, () => 0);
    expect(a.names.length).toBeGreaterThanOrEqual(10);
    expect(suggestFamily(data, rules, { ...req, seed: (req.seed ?? 0) + 1 }, () => 0).names).not.toEqual(a.names);
  });
  it('reading prefixes join a small kana to the one before it', () => {
    expect(readingPrefix('はると')).toBe('はる');
    expect(readingPrefix('りょうた')).toBe('りょう');
    expect(readingPrefix('しゅん')).toBe('しゅん');
    expect(readingPrefix('ゆ')).toBe(null);
  });
});

describe('family.json › links (the mock)', () => {
  for (const c of fx.links as unknown as { name: string; plan: FamilyPlan; expect: unknown }[]) {
    it(c.name, () => {
      const ids = [0, ...c.plan.members.map((_, i) => i + 1)].map((i) => `id${i}`);
      expect(familyLinks(c.plan, ids)).toEqual(c.expect);
    });
  }
});

interface CreateCase {
  name: string;
  plan: FamilyPlan;
  expect_ids?: string[];
  expect_files?: Record<string, string>;
  error?: string;
}

describe('family.json › create: the lines the mock writes are the ones Rust writes', () => {
  for (const c of (fx.create as unknown as CreateCase[]).filter((x) => !x.error)) {
    it(c.name, () => {
      const names = [c.plan.person.name, ...c.plan.members.map((m) => m.name)];
      const ids = c.expect_ids!;
      const links = familyLinks(c.plan, ids);
      const aliases = familyAliases(c.plan);
      let checked = 0;
      names.forEach((n, i) => {
        if (i === 0 && c.plan.person.entry !== null) return;
        const text = c.expect_files![`codex/characters/${n.display}.md`];
        expect(text, `${c.name}: file of name ${i}`).toBeDefined();
        const lines = text.split('\n');
        expect(lines, `${c.name}: name ${i} name line`).toContain(nameLine(n));
        expect(lines, `${c.name}: name ${i} family line`).toContain(familyLine(links[i]));
        const al = aliases[i].length ? `aliases: ${flowValue(aliases[i].map((a) => a.text), false)}` : null;
        expect(lines.find((l) => l.startsWith('aliases: ')) ?? null, `${c.name}: name ${i} aliases`).toBe(al);
        checked++;
      });
      expect(checked).toBeGreaterThan(0);
    });
  }
  it('an empty link list writes no line', () => expect(familyLine([])).toBe(''));
});

describe('the rules on the real dataset (DoD #4, the mock half of Rust real_dataset_rules_hold; counts only, never names)', () => {
  const real = MOCK_RESOURCES.names;
  const fam = MOCK_RESOURCES.family!;
  const OFF = { keep_surname: false, generation: 'off', reading: false, birth_order: false, nasab: 'off', line: 'none', child_culture: null } as const;
  const part = (kind: NamePart['kind'], x: { t: string; n?: string }, culture: string): NamePart => ({ kind, text: x.t, native: x.n ?? null, culture });
  const personOf = (code: string, g: { t: string; n?: string; g?: string }, families: { t: string; n?: string }[], gender: GeneratedName['gender'] = 'u'): GeneratedName => {
    const order = real.cultures[code].order;
    const fs = families.map((f) => part('family', f, code));
    const parts = order === 'family-given' ? [...fs, part('given', g, code)] : [part('given', g, code), ...fs];
    return { display: parts.map((p) => p.text).join(' '), culture: code, order, gender, parts };
  };
  const ask = (person: GeneratedName, role: FamilyRequest['role'], rules: Partial<FamilyRequest['rules']>, extra: Partial<FamilyRequest> = {}): FamilySuggestion =>
    suggestFamily(real, fam, { person, members: [], role, side: null, culture: '', gender: 'any', rules: { ...OFF, ...rules }, count: 5, seed: 1, fixed: null, ...extra }, () => 0);

  it('ko, generation "first": 5 of 5 siblings share the first syllable of a given name six others share', () => {
    const ko = real.cultures.ko;
    const two = (n: { n?: string }) => !!n.n && [...n.n].length === 2;
    const first = (n: { n?: string }) => (n.n ? [...n.n][0] : undefined);
    const pick = ko.given!.find((g) => two(g) && ko.given!.filter((o) => two(o) && first(o) === first(g)).length >= 7)!;
    expect(pick, 'a shared first syllable').toBeTruthy();
    const got = ask(personOf('ko', pick, [ko.family![0]]), 'sibling', { generation: 'first' });
    const shared = got.names.filter((n) => first({ n: given(n).native ?? undefined }) === first(pick)).length;
    console.log(`ko generation (mock): ${shared} of ${got.names.length} share the first syllable`);
    expect(got.names.length).toBe(5);
    expect(shared).toBe(5);
    expect(got.notes).toEqual([]);
  });

  it('ja, reading: 5 of 5 siblings share the reading prefix of a given name six others share', () => {
    const ja = real.cultures.ja;
    const prefix = (n: { n?: string }) => (n.n ? readingPrefix(n.n) : null);
    const pick = ja.given!.find((g) => prefix(g) !== null && ja.given!.filter((o) => prefix(o) === prefix(g)).length >= 7)!;
    expect(pick, 'a shared reading prefix').toBeTruthy();
    const got = ask(personOf('ja', pick, [ja.family![0]]), 'sibling', { reading: true });
    const pre = prefix(pick)!;
    const shared = got.names.filter((n) => (given(n).native ?? '').startsWith(pre)).length;
    console.log(`ja reading (mock): ${shared} of ${got.names.length} share the prefix`);
    expect(got.names.length).toBe(5);
    expect(shared).toBe(5);
    expect(got.notes).toEqual([]);
  });

  it('es: 5 of 5 children are [father.f1, mother.f1]', () => {
    const es = real.cultures.es;
    const father = personOf('es', es.given![0], [es.family![0], es.family![1]], 'm');
    const mother = personOf('es', es.given![1], [es.family![2], es.family![3]], 'f');
    const got = ask(father, 'child', {}, { members: [{ role: 'spouse', side: null, name: mother }] });
    const ok = got.names.filter((n) => JSON.stringify(family(n)) === JSON.stringify([es.family![0].t, es.family![2].t])).length;
    console.log(`es child (mock): ${ok} of ${got.names.length} have [father.f1, mother.f1]`);
    expect(got.names.length).toBe(5);
    expect(ok).toBe(5);
  });

  it('ar, nasab "bin": 5 of 5 sons start their patronym with "bin "', () => {
    const ar = real.cultures.ar;
    const son = ar.given!.find((g) => g.g === 'm')!;
    const got = ask(personOf('ar', son, [ar.family![0]]), 'child', { nasab: 'bin' }, { gender: 'm' });
    const ok = got.names.filter((n) => (patronym(n) ?? '').startsWith('bin ')).length;
    console.log(`ar nasab (mock): ${ok} of ${got.names.length} sons start with bin`);
    expect(got.names.length).toBe(5);
    expect(ok).toBe(5);
  });
});

describe('family_suggest on the real dataset (DoD #27)', () => {
  const real = MOCK_RESOURCES.names;
  const fam = MOCK_RESOURCES.family!;
  const ja = real.cultures.ja;
  const g = ja.given![0];
  const f = ja.family![0];
  const person: GeneratedName = {
    display: `${f.t} ${g.t}`,
    culture: 'ja',
    order: 'family-given',
    gender: g.g ?? 'u',
    parts: [
      { kind: 'family', text: f.t, native: f.n ?? null, culture: 'ja' },
      { kind: 'given', text: g.t, native: g.n ?? null, culture: 'ja' },
    ],
  };
  const roles = ['father', 'mother', 'sibling', 'spouse', 'child'] as const;
  const req = (i: number): FamilyRequest => ({
    person,
    members: [],
    role: roles[i % roles.length],
    side: null,
    culture: '',
    gender: i % 2 === 0 ? 'm' : 'f',
    rules: { keep_surname: false, generation: 'off', reading: i % 2 === 0, birth_order: i % 3 === 0, nasab: 'off', line: 'none', child_culture: null },
    count: 5,
    seed: i,
    fixed: null,
  });

  it('100 calls each suggest names', () => {
    for (let i = 0; i < 100; i++) expect(suggestFamily(real, fam, req(i), () => 0).names.length).toBeGreaterThan(0);
  });

  timing('100 calls ≤ 300 ms', () => {
    suggestFamily(real, fam, req(0), () => 1);
    const t0 = performance.now();
    for (let i = 0; i < 100; i++) expect(suggestFamily(real, fam, req(i), () => 0).names.length).toBeGreaterThan(0);
    const ms = performance.now() - t0;
    console.log(`family_suggest (mock): 100 calls in ${ms.toFixed(1)} ms`);
    expect(ms).toBeLessThanOrEqual(300);
  });
});
