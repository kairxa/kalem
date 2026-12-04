import { describe, expect, it } from 'vitest';

import mentionsFx from '../../src-tauri/tests/fixtures/contract/mentions.json';
import namesFx from '../../src-tauri/tests/fixtures/contract/names.json';
import contract from '../../src-tauri/tests/fixtures/contract/collections.json';
import type { BinderTree } from '../lib/ipc/types/BinderTree';
import type { CodexCreated } from '../lib/ipc/types/CodexCreated';
import type { CodexEntry } from '../lib/ipc/types/CodexEntry';
import type { CodexPattern } from '../lib/ipc/types/CodexPattern';
import type { CreatedNode } from '../lib/ipc/types/CreatedNode';
import type { DocRead } from '../lib/ipc/types/DocRead';
import type { GeneratedName } from '../lib/ipc/types/GeneratedName';
import type { Mention } from '../lib/ipc/types/Mention';
import type { NameFilter } from '../lib/ipc/types/NameFilter';
import type { NamesInfo } from '../lib/ipc/types/NamesInfo';
import type { SessionStatus } from '../lib/ipc/types/SessionStatus';
import type { TemplateInfo } from '../lib/ipc/types/TemplateInfo';
import type { WriteResult } from '../lib/ipc/types/WriteResult';
import { CODEX_CHANGED, EXTERNAL_CHANGE, MENTIONS_UPDATED } from '../lib/ipc/types/events';
import {
  MockBackend,
  PERF_CODEX_SIZE,
  PERF_DOC_TITLE,
  SAMPLE_CODEX,
  SAMPLE_ROOT,
  SHORTLIST,
  STATS_CSV,
  type SeedName,
} from './mock-backend';
import { aliasValue, flowValue, plain } from './mock-codex';
import { commonnessSlice, generateNames, readShortlist, renderShortlist, type NamesData } from './mock-names';
import { MOCK_RESOURCES } from './mock-resources';

const TZ = 7 * 60;

function setup(seed: SeedName = 'sample') {
  const events: [string, unknown][] = [];
  const b = new MockBackend((e, p) => events.push([e, p]), { seed, tzOffsetMin: TZ }, { contract, resources: MOCK_RESOURCES });
  const call = <T>(cmd: string, args: Record<string, unknown> = {}) => b.handle(cmd, args) as Promise<T>;
  return { b, call, events };
}

async function sample(seed: SeedName = 'sample') {
  const s = setup(seed);
  await s.call('project_open', { path: SAMPLE_ROOT });
  s.events.length = 0;
  return s;
}

async function blankProject(lang = 'en') {
  const s = setup('empty');
  await s.call('project_create', { path: '/tmp/m4', title: 'M4' });
  if (lang !== 'en') s.b.open!.info.lang = lang;
  s.events.length = 0;
  return s;
}

const id = (b: MockBackend, title: string) => b.findId(title)!;
const fileOf = (b: MockBackend, suffix: string) => Object.entries(b.disk()).find(([p]) => p.endsWith(suffix))?.[1];
const changedLines = (a: string, b: string) => {
  const x = a.split('\n');
  const y = b.split('\n');
  return { removed: x.filter((l) => !y.includes(l)), added: y.filter((l) => !x.includes(l)) };
};
const named = (events: [string, unknown][], name: string) => events.filter(([e]) => e === name).map(([, p]) => p);

describe('M4 mock: YAML scalars as serde-saphyr writes them', () => {
  it('keeps names plain in any script and quotes what would read back differently', () => {
    expect(plain('Satō Yūki')).toBe('Satō Yūki');
    expect(plain('Tokio')).toBe('Tokio');
    expect(plain('yes')).toBe('"yes"');
    expect(plain('34')).toBe('"34"');
    expect(plain('a: b')).toBe('"a: b"');
    expect(plain('')).toBe('""');
    expect(plain('Kai, by the sea', true)).toBe('"Kai, by the sea"');
    expect(flowValue([aliasValue({ text: 'Mara', case: 'auto', disabled: false }), aliasValue({ text: 'Kisaragi', case: 'sensitive', disabled: false }), aliasValue({ text: 'Lamp', case: 'auto', disabled: true })])).toBe(
      '[Mara, { text: Kisaragi, case: sensitive }, { text: Lamp, disabled: true }]',
    );
  });
});

describe('M4 mock: mentions.json (the mock builds codex_patterns from the same entries)', () => {
  type FxEntry = { id: string; kind: string; title: string; aliases: unknown[]; link?: boolean };
  async function fixtureProject(entries: FxEntry[] = mentionsFx.entries as FxEntry[]) {
    const s = await blankProject();
    for (const e of entries) {
      const aliases = flowValue(e.aliases.map((a) => aliasValue(a as never)));
      const dir = e.kind === 'lore' ? 'lore' : `${e.kind}s`;
      const link = e.link === false ? 'link: false\n' : '';
      s.b.externalCodexEdit(`codex/${dir}/${e.title}.md`, `---\nid: ${e.id}\ntitle: ${plain(e.title)}\nkind: ${e.kind}\naliases: ${aliases}\n${link}---\n`);
    }
    return s;
  }

  it('codex_patterns equals the fixture patterns exactly, order included', async () => {
    const { call } = await fixtureProject();
    expect(await call<CodexPattern[]>('codex_patterns')).toEqual(mentionsFx.patterns);
  });

  type MentionCase = { name: string; text: string; expect: { start: number; end: number; entry: string }[] };
  async function runCases(cases: MentionCase[], entries: FxEntry[] = mentionsFx.entries as FxEntry[]) {
    const { b, call } = await fixtureProject(entries);
    for (const c of cases) {
      const scene = b.externalAdd(b.rootId, `case ${c.name}`, c.text);
      for (const e of entries) {
        const want = c.expect.filter((m) => m.entry === e.id);
        const got = (await call<Mention[]>('mentions', { entryId: e.id })).find((m) => m.doc === scene);
        if (!want.length) expect(got, `${c.name} / ${e.id}`).toBeUndefined();
        else expect(got, `${c.name} / ${e.id}`).toMatchObject({ count: want.length, first_start: want[0].start, first_end: want[0].end });
      }
      b.externalRemove(scene);
    }
  }

  it('every case: mentions() counts and first offsets per entry equal the expected matches', async () => {
    await runCases(mentionsFx.cases as MentionCase[]);
  });

  const unlinked = (mentionsFx as { unlinked?: { entries: FxEntry[]; cases: MentionCase[]; patterns?: unknown[] } }).unlinked;
  (unlinked ? it : it.skip)('unlinked: an entry with link: false makes no pattern and no mention (mentions.json > unlinked)', async () => {
    expect(unlinked!.entries.some((e) => e.link === false)).toBe(true);
    const { call } = await fixtureProject(unlinked!.entries);
    const patterns = await call<CodexPattern[]>('codex_patterns');
    for (const e of unlinked!.entries.filter((x) => x.link === false)) expect(patterns.filter((p) => p.entry_id === e.id)).toEqual([]);
    if (unlinked!.patterns) expect(patterns).toEqual(unlinked!.patterns);
    await runCases(unlinked!.cases, unlinked!.entries);
  });

  const critic = (mentionsFx as { critic?: MentionCase[] }).critic;
  (critic ? it : it.skip)('critic: mentions leave out comments, deletions and old sides (mentions.json > critic)', async () => {
    expect(critic!.length).toBeGreaterThanOrEqual(8);
    await runCases(critic!);
  });
});

describe('M4 mock: names.json (properties; exact names may differ from Rust)', () => {
  const data = namesFx.data as unknown as NamesData;
  const MACRON = /[āēīōūĀĒĪŌŪ]/;
  const inList = (culture: string, kind: string, t: string) =>
    ((data.cultures[culture] as unknown as Record<string, { t: string }[]>)[kind] ?? []).some((x) => x.t === t);

  for (const c of namesFx.cases) {
    it(c.name, () => {
      const f = c.filter as NameFilter;
      const got = generateNames(data, f);
      const ex = c.expect as Record<string, unknown>;
      expect(new Set(got.map((g) => g.display)).size).toBe(got.length);
      for (const g of got) {
        expect(g.display).toBe(g.parts.map((p) => p.text).join(' '));
        for (const p of g.parts) {
          const fixed = (p.kind === 'family' && f.fixed?.family?.text === p.text) || (p.kind === 'given' && f.fixed?.given?.text === p.text);
          if (!fixed) expect(inList(p.culture, p.kind, p.text), `${p.culture}/${p.kind}/${p.text}`).toBe(true);
        }
      }
      expect(generateNames(data, f)).toEqual(got);
      if (got.length >= 10) expect(generateNames(data, { ...f, seed: (f.seed ?? 0) + 1 })).not.toEqual(got);
      if ('count' in ex) expect(got.length).toBe(ex.count);
      if ('name_culture' in ex) for (const g of got) expect(g.culture).toBe(ex.name_culture);
      if ('order' in ex) for (const g of got) expect(g.order).toBe(ex.order);
      if ('parts' in ex) for (const g of got) expect(g.parts.map((p) => p.kind)).toEqual(ex.parts);
      if ('part_cultures' in ex) for (const g of got) for (const p of g.parts) expect(ex.part_cultures).toContain(p.culture);
      if ('gender_in' in ex) for (const g of got) expect(ex.gender_in).toContain(g.gender);
      if (ex.some_macron) expect(got.some((g) => MACRON.test(g.display))).toBe(true);
      if (ex.families_differ) for (const g of got) {
        const fam = g.parts.filter((p) => p.kind === 'family');
        expect(fam[0].text).not.toBe(fam[1].text);
      }
      for (const [key, which] of [['common_only', 'common'], ['rare_only', 'rare']] as const) {
        if (!ex[key]) continue;
        for (const g of got) for (const p of g.parts) {
          const list = (data.cultures[p.culture] as unknown as Record<string, { t: string; w?: number }[]>)[p.kind];
          expect(commonnessSlice(list, which).map((x) => x.t), `${p.kind} ${p.text}`).toContain(p.text);
        }
      }
      if (ex.mixed) for (const g of got) {
        const giv = g.parts.find((p) => p.kind === 'given')!;
        const fam = g.parts.find((p) => p.kind === 'family')!;
        expect(giv.culture).not.toBe(fam.culture);
        expect(g.culture).toBe(`${giv.culture}+${fam.culture}`);
      }
      if ('fixed_family' in ex) for (const g of got) expect(g.parts.find((p) => p.kind === 'family')!.text).toBe(ex.fixed_family);
      if ('fixed_given' in ex) for (const g of got) expect(g.parts.find((p) => p.kind === 'given')!.text).toBe(ex.fixed_given);
    });
  }

  for (const e of namesFx.errors) {
    it(`error: ${e.name}`, () => {
      expect(() => generateNames(data, e.filter as NameFilter)).toThrow(expect.objectContaining({ kind: e.kind }));
    });
  }

  it('names_info and names_generate need no project; the real dataset lists every culture', async () => {
    const { call } = setup('empty');
    const info = await call<NamesInfo>('names_info');
    expect(info.version).toBe(1);
    expect(info.cultures.map((c) => c.code)).toEqual([...info.cultures.map((c) => c.code)].sort());
    expect(info.sources.length).toBeGreaterThan(0);
    const ja = await call<GeneratedName[]>('names_generate', { filter: { cultures: ['ja'], gender: 'any', commonness: 'any', count: 20, mix: false, seed: 1, fixed: null } });
    expect(new Set(ja.map((g) => g.display)).size).toBe(ja.length);
    expect(ja.some((g) => MACRON.test(g.display))).toBe(true);
    await expect(call('names_generate', { filter: { cultures: ['xx'], gender: 'any', commonness: 'any', count: 5, mix: false, seed: 1, fixed: null } })).rejects.toMatchObject({ kind: 'invalid' });
  });
});

describe('M4 mock: the sample Codex', () => {
  it('codex_list: the mockup cast, sorted by kind then title', async () => {
    const { call } = await sample();
    const list = await call<CodexEntry[]>('codex_list');
    expect(list.map((e) => e.title)).toEqual(['Kai Asano', 'Mara Kisaragi', 'Sumi Kisaragi', 'Tokio', 'Kisaragi Stationery', 'Shiomi Harbour', 'The Brass Lantern']);
    expect(list.find((e) => e.title === 'Tokio')).toMatchObject({ kind: 'character', path: 'codex/characters/Tokio.md', aliases: [{ text: 'the ferryman', case: 'auto', disabled: false }] });
    expect(list.every((e) => e.summary)).toBe(true);
    expect(list.length).toBe(SAMPLE_CODEX.length);
  });

  it('entries are files under codex/<kind>s/, no _folder.yaml there, no templates/ yet', async () => {
    const { b } = await sample();
    const paths = Object.keys(b.disk());
    expect(paths.filter((p) => p.startsWith('codex/')).sort()).toEqual([
      'codex/characters/Kai Asano.md',
      'codex/characters/Mara Kisaragi.md',
      'codex/characters/Sumi Kisaragi.md',
      'codex/characters/Tokio.md',
      'codex/items/The Brass Lantern.md',
      'codex/places/Kisaragi Stationery.md',
      'codex/places/Shiomi Harbour.md',
    ]);
    expect(paths.some((p) => p.startsWith('templates/'))).toBe(false);
    expect(fileOf(b, 'Mara Kisaragi.md')).toBe(
      '---\nid: maraksrg\ntitle: Mara Kisaragi\nkind: character\naliases: [Mara, { text: Kisaragi, case: sensitive, disabled: true }]\n' +
        'summary: Sumi’s granddaughter. Back in Shiomi for the first time in eleven years.\n' +
        'meta:\n  age: "34"\n  occupation: Illustrator\n  origin: Shiomi\n  role: Protagonist\n---\n' +
        SAMPLE_CODEX[0].body,
    );
  });

  it('mentions: manuscript docs in binder order with counts and the first UTF-16 range', async () => {
    const { b, call } = await sample();
    const kai = await call<Mention[]>('mentions', { entryId: 'kaiasano' });
    expect(kai.map((m) => m.title)).toEqual(['Platform at Dusk', 'Lanterns on the Water', 'Cap Pos']);
    const platform = b.open!.nodes.get(id(b, 'Platform at Dusk'))!.body;
    expect(platform.slice(kai[0].first_start, kai[0].first_end)).toBe('Kai');
    const lantern = await call<Mention[]>('mentions', { entryId: 'brasslnt' });
    expect(lantern.map((m) => m.title)).toEqual(['Cap Pos']);
    await expect(call('mentions', { entryId: 'nope' })).rejects.toMatchObject({ kind: 'not_found' });
    await expect(call('mentions', { entryId: id(b, 'Cap Pos') })).rejects.toMatchObject({ kind: 'not_found' });
  });

  it('a new project is still M3 byte for byte (no codex/, templates/ or shortlist)', async () => {
    const { b } = await blankProject();
    expect(Object.keys(b.disk()).filter((p) => /^(codex|templates)\/|names-shortlist/.test(p))).toEqual([]);
  });
});

describe('M4 mock: entries are docs, safely', () => {
  it('doc_read / doc_write work on an entry; no stats row; session and manuscript totals unchanged', async () => {
    const { b, call } = await sample();
    const before = await call<SessionStatus>('session_status', { mode: 'app_opened' });
    const r = await call<DocRead>('doc_read', { id: 'kaiasano' });
    const w = await call<WriteResult>('doc_write', { id: 'kaiasano', body: r.body + '\nMore notes about Kai.\n', baseHash: r.hash });
    expect(w.kind).toBe('written');
    const after = await call<SessionStatus>('session_status', { mode: 'app_opened' });
    expect(after).toEqual(before);
    b.advanceClock(5 * 60_000);
    await call('project_close');
    expect(b.disk()[STATS_CSV]?.includes('kaiasano') ?? false).toBe(false);
  });

  it('node_rename changes one title line; node_rename_file renames inside the kind folder', async () => {
    const { b, call } = await sample();
    const old = fileOf(b, 'codex/characters/Tokio.md')!;
    await call('node_rename', { id: 'tokiofry', title: 'Tokio Hara' });
    const now = fileOf(b, 'codex/characters/Tokio.md')!;
    expect(changedLines(old, now)).toEqual({ removed: ['title: Tokio'], added: ['title: Tokio Hara'] });
    await call('node_rename_file', { id: 'tokiofry' });
    expect(b.disk()['codex/characters/Tokio Hara.md']).toBe(now);
  });

  it('node_trash → trash/ with trashed_from codex-<kind>, in BinderTree.trash; node_restore puts it back', async () => {
    const { b, call } = await sample();
    const tree = await call<BinderTree>('node_trash', { id: 'brasslnt' });
    const t = tree.trash.find((n) => n.id === 'brasslnt')!;
    expect(t).toMatchObject({ trashed_from: 'codex-item', path: 'trash/The Brass Lantern.md' });
    expect(b.disk()['codex/items/The Brass Lantern.md']).toBeUndefined();
    expect((await call<CodexEntry[]>('codex_list')).some((e) => e.id === 'brasslnt')).toBe(false);
    await call('node_restore', { id: 'brasslnt' });
    expect(b.disk()['codex/items/The Brass Lantern.md']).toContain('id: brasslnt');
    expect(b.disk()['codex/items/The Brass Lantern.md']).not.toContain('trashed_from');
  });

  it('node_create and node_move refuse entries; codex_set refuses a scene', async () => {
    const { b, call } = await sample();
    await expect(call('node_create', { parent: 'kaiasano', kind: 'doc', title: 'x', index: null, template: null })).rejects.toMatchObject({ kind: 'invalid' });
    await expect(call('node_move', { id: 'kaiasano', parent: b.rootId, index: 0 })).rejects.toMatchObject({ kind: 'invalid' });
    await expect(call('codex_set', { id: id(b, 'Cap Pos'), patch: { summary: 'x' } })).rejects.toMatchObject({ kind: 'invalid' });
  });

  it('search, collections and the manuscript never include entries', async () => {
    const { b, call } = await sample();
    const all = await call<string[]>('collection_preview', { query: { text: 'Shiomi', regex: false, case: false, scope: [], filters: {} } });
    expect(all).not.toContain('shiomihb');
    const res = await call<{ docs: { id: string }[] }>('search', { query: { text: 'granddaughter', regex: false, case: false, word: false, fields: ['body'], scope: { kind: 'manuscript' } } });
    expect(res.docs).toEqual([]);
    const tree = b.tree(b.open!);
    expect(JSON.stringify(tree)).not.toContain('kaiasano');
  });
});

describe('M4 mock: codex_create, codex_set, codex_from_name', () => {
  it('first codex_create writes templates/ (the 3 built-ins in the project lang) and an entry from the default template', async () => {
    const { b, call, events } = await sample();
    const made = await call<CodexCreated>('codex_create', { kind: 'character', title: ' Nadia Putri ', aliases: [{ text: 'Nadia', case: 'auto', disabled: false }], template: null });
    const disk = b.disk();
    for (const k of ['character', 'place', 'item']) expect(disk[`templates/${k}.md`]).toBe(MOCK_RESOURCES.templates.en[k as 'item']);
    const file = disk['codex/characters/Nadia Putri.md'];
    expect(file).toBe(
      `---\nid: ${made.id}\ntitle: Nadia Putri\nkind: character\naliases: [Nadia]\nmeta:\n  age: ""\n  occupation: ""\n  origin: ""\n  role: ""\n---\n` +
        MOCK_RESOURCES.templates.en.character!.replace(/^---\n[\s\S]*?\n---\n/, ''),
    );
    expect(made.entries.map((e) => e.title)).toContain('Nadia Putri');
    expect(named(events, CODEX_CHANGED)).toEqual([]);
  });

  it('an Indonesian project gets the id sheets; a title clash gets -2; a template for another kind is invalid', async () => {
    const { b, call } = await blankProject('id');
    await call('codex_create', { kind: 'place', title: 'Pasar', aliases: [], template: null });
    expect(b.disk()['templates/place.md']).toBe(MOCK_RESOURCES.templates.id.place);
    expect(b.disk()['codex/places/Pasar.md']).toContain('era: ""');
    await call('codex_create', { kind: 'place', title: 'Pasar', aliases: [], template: null });
    expect(b.disk()['codex/places/Pasar-2.md']).toContain('title: Pasar');
    await expect(call('codex_create', { kind: 'item', title: 'x', aliases: [], template: 'templates/place.md' })).rejects.toMatchObject({ kind: 'invalid' });
    await expect(call('codex_create', { kind: 'item', title: 'x', aliases: [], template: 'templates/nope.md' })).rejects.toMatchObject({ kind: 'not_found' });
    await expect(call('codex_create', { kind: 'item', title: '  ', aliases: [], template: null })).rejects.toMatchObject({ kind: 'invalid' });
  });

  it('a kind whose template was deleted starts blank', async () => {
    const { b, call } = await blankProject();
    await call('codex_create', { kind: 'item', title: 'Rope', aliases: [], template: null });
    delete b.open!.templates!['item.md'];
    const made = await call<CodexCreated>('codex_create', { kind: 'item', title: 'Cup', aliases: [], template: null });
    expect(b.disk()['codex/items/Cup.md']).toBe(`---\nid: ${made.id}\ntitle: Cup\nkind: item\n---\n`);
  });

  it('codex_set changes one line each (added, changed, removed); kind moves the file, the id stays', async () => {
    const { b, call } = await sample();
    const path = 'codex/characters/Tokio.md';
    let old = b.disk()[path];
    await call('codex_set', { id: 'tokiofry', patch: { tint: 'ai' } });
    expect(changedLines(old, b.disk()[path])).toEqual({ removed: [], added: ['tint: ai'] });
    old = b.disk()[path];
    await call('codex_set', { id: 'tokiofry', patch: { summary: 'Rows at night.' } });
    expect(changedLines(old, b.disk()[path])).toEqual({ removed: ['summary: The ferryman. Remembers every crossing, reliably or not.'], added: ['summary: Rows at night.'] });
    old = b.disk()[path];
    await call('codex_set', { id: 'tokiofry', patch: { aliases: [] } });
    expect(changedLines(old, b.disk()[path])).toEqual({ removed: ['aliases: [the ferryman]'], added: [] });
    await expect(call('codex_set', { id: 'tokiofry', patch: { aliases: [{ text: ' ', case: 'auto', disabled: false }] } })).rejects.toMatchObject({ kind: 'invalid' });
    const e = await call<CodexEntry>('codex_set', { id: 'tokiofry', patch: { kind: 'place' } });
    expect(e).toMatchObject({ id: 'tokiofry', kind: 'place', path: 'codex/places/Tokio.md' });
    expect(b.disk()[path]).toBeUndefined();
    expect(b.disk()['codex/places/Tokio.md']).toContain('kind: place');
  });

  it('doc_set_meta on an entry field changes one meta line', async () => {
    const { b, call } = await sample();
    const path = 'codex/characters/Kai Asano.md';
    const old = b.disk()[path];
    await call('doc_set_meta', { id: 'kaiasano', patch: { meta: { role: 'Deuteragonist' } } });
    expect(changedLines(old, b.disk()[path])).toEqual({ removed: ['  role: ""'], added: ['  role: Deuteragonist'] });
  });

  it('codex_from_name: "Satō Yūki" → aliases [Yūki, Satō], name: kept, linked at once', async () => {
    const { b, call, events } = await sample();
    const scene = b.externalAdd(b.rootId, 'Yuki scene', 'Yuuki waved. Sato Yuki laughed.\n');
    events.length = 0;
    const name: GeneratedName = {
      display: 'Satō Yūki',
      culture: 'ja',
      order: 'family-given',
      gender: 'u',
      parts: [
        { kind: 'family', text: 'Satō', native: '佐藤', culture: 'ja' },
        { kind: 'given', text: 'Yūki', native: '悠希', culture: 'ja' },
      ],
    };
    const made = await call<CodexCreated>('codex_from_name', { name });
    const file = b.disk()['codex/characters/Satō Yūki.md'];
    expect(file).toContain('\ntitle: Satō Yūki\n');
    expect(file).toContain('\naliases: [Yūki, Satō]\n');
    expect(file).toContain('\nname: { culture: ja, given: Yūki, family: Satō, native: 佐藤悠希 }\n');
    const m = await call<Mention[]>('mentions', { entryId: made.id });
    expect(m).toEqual([expect.objectContaining({ doc: scene, count: 2, first_start: 0, first_end: 5 })]);
    expect(named(events, MENTIONS_UPDATED)).toEqual([{ entries: [made.id] }]);
  });
});

describe('M4 mock: the mentions index and its events', () => {
  it('MENTIONS_UPDATED after our own doc_write lists exactly the entries whose counts changed', async () => {
    const { b, call, events } = await sample();
    const cap = id(b, 'Cap Pos');
    const r = await call<DocRead>('doc_read', { id: cap });
    await call('doc_write', { id: cap, body: r.body + '\nMara dan Sumi menunggu.\n', baseHash: r.hash });
    expect(named(events, MENTIONS_UPDATED)).toEqual([{ entries: ['maraksrg', 'sumiksrg'] }]);
    events.length = 0;
    const r2 = await call<DocRead>('doc_read', { id: cap });
    await call('doc_write', { id: cap, body: r2.body + 'Tanpa nama.\n', baseHash: r2.hash });
    expect(named(events, MENTIONS_UPDATED)).toEqual([]);
  });

  it('stays right after trash, restore, an alias change, a new and a deleted entry', async () => {
    const { b, call } = await sample();
    const lanterns = id(b, 'Lanterns on the Water');
    await call('node_trash', { id: lanterns });
    expect((await call<Mention[]>('mentions', { entryId: 'kaiasano' })).map((m) => m.title)).toEqual(['Platform at Dusk', 'Cap Pos']);
    await call('node_restore', { id: lanterns });
    expect((await call<Mention[]>('mentions', { entryId: 'kaiasano' })).map((m) => m.title)).toContain('Lanterns on the Water');
    await call('codex_set', { id: 'kaiasano', patch: { aliases: [] } });
    expect(await call<Mention[]>('mentions', { entryId: 'kaiasano' })).toEqual([]);
    const made = await call<CodexCreated>('codex_create', { kind: 'item', title: 'Timetable', aliases: [{ text: 'timetable', case: 'auto', disabled: false }], template: null });
    expect((await call<Mention[]>('mentions', { entryId: made.id })).map((m) => m.title)).toEqual(['Platform at Dusk']);
  });

  it('CODEX_CHANGED only for external codex/ changes: alias edit, new file, delete; no tree_changed', async () => {
    const { b, call, events } = await sample();
    const path = 'codex/characters/Tokio.md';
    b.externalCodexEdit(path, b.disk()[path].replace('aliases: [the ferryman]', 'aliases: [the ferryman, clerk]'));
    const changed = named(events, CODEX_CHANGED) as CodexEntry[][];
    expect(changed).toHaveLength(1);
    expect(changed[0].find((e) => e.id === 'tokiofry')!.aliases.map((a) => a.text)).toEqual(['the ferryman', 'clerk']);
    expect(named(events, MENTIONS_UPDATED)).toEqual([{ entries: ['tokiofry'] }]);
    expect(named(events, EXTERNAL_CHANGE)).toEqual([{ kind: 'doc_modified', id: 'tokiofry', hash: expect.any(String) }]);
    events.length = 0;
    b.externalCodexEdit('codex/items/Rope.md', '---\nid: ropeline\ntitle: Rope\n---\nA rope.\n');
    expect((named(events, CODEX_CHANGED)[0] as CodexEntry[]).map((e) => e.id)).toContain('ropeline');
    expect(b.disk()['codex/items/Rope.md']).toContain('kind: item');
    events.length = 0;
    b.externalCodexEdit('codex/items/Rope.md', null);
    expect(named(events, EXTERNAL_CHANGE)).toEqual([{ kind: 'doc_removed', id: 'ropeline' }]);
    expect((named(events, CODEX_CHANGED)[0] as CodexEntry[]).map((e) => e.id)).not.toContain('ropeline');
    events.length = 0;
    await call('codex_set', { id: 'tokiofry', patch: { summary: 'x' } });
    await call('codex_create', { kind: 'item', title: 'Net', aliases: [], template: null });
    expect(named(events, CODEX_CHANGED)).toEqual([]);
  });

  it('the smart filter `mentions` (values OR, other keys AND)', async () => {
    const { b, call } = await sample();
    const q = (filters: Record<string, string[]>) => call<string[]>('collection_preview', { query: { text: null, regex: false, case: false, scope: [], filters } });
    expect(await q({ mentions: ['sumiksrg'] })).toEqual([id(b, 'Toko Alat Tulis Kisaragi')]);
    expect(await q({ mentions: ['sumiksrg', 'brasslnt'] })).toEqual([id(b, 'Toko Alat Tulis Kisaragi'), id(b, 'Cap Pos')]);
    expect(await q({ mentions: ['kaiasano'], status: ['draft'] })).toEqual([id(b, 'Lanterns on the Water'), id(b, 'Cap Pos')]);
  });

  it('derived, never written: no file changes because of a mention', async () => {
    const { b, call } = await sample();
    const before = JSON.stringify(Object.entries(b.disk()).filter(([p]) => p.startsWith('manuscript/')));
    await call('codex_create', { kind: 'character', title: 'Clerk', aliases: [{ text: 'clerk', case: 'auto', disabled: false }], template: null });
    await call('mentions', { entryId: 'kaiasano' });
    expect(JSON.stringify(Object.entries(b.disk()).filter(([p]) => p.startsWith('manuscript/')))).toBe(before);
  });

  it('perf seed: 200 entries mentioned ~1,500 times in the 60 KB scene', async () => {
    const { b, call } = await sample('perf');
    const list = await call<CodexEntry[]>('codex_list');
    expect(list).toHaveLength(PERF_CODEX_SIZE);
    const doc = id(b, PERF_DOC_TITLE);
    let total = 0;
    for (const e of list) total += (await call<Mention[]>('mentions', { entryId: e.id })).find((m) => m.doc === doc)?.count ?? 0;
    expect(total).toBeGreaterThan(1300);
    expect(total).toBeLessThan(1800);
  });
});

describe('M4 mock: templates', () => {
  it('templates_list: the built-ins before templates/ exists, then its files sorted by for, title', async () => {
    const { call } = await sample();
    const builtins = await call<TemplateInfo[]>('templates_list');
    expect(builtins.map((t) => [t.id, t.for, t.builtin])).toEqual([
      ['builtin:character', 'character', true],
      ['builtin:place', 'place', true],
      ['builtin:item', 'item', true],
      ['builtin:lore', 'lore', true],
    ]);
    expect(builtins[0]).toMatchObject({ title: 'Character sheet', fields: ['age', 'occupation', 'origin', 'role'], headings: ['Appearance', 'Personality', 'Background', 'Relationships', 'Notes'] });
  });

  it('template_save then node_create(…, template): frontmatter copied minus id/title, {{title}} and {{date}} filled', async () => {
    const { b, call } = await sample();
    const lanterns = id(b, 'Lanterns on the Water');
    const r = await call<DocRead>('doc_read', { id: lanterns });
    await call('doc_write', { id: lanterns, body: '## {{title}}\n\nWritten {{date}}.\n', baseHash: r.hash });
    const list = await call<TemplateInfo[]>('template_save', { from: lanterns, title: 'Night scene' });
    expect(list.map((t) => t.id)).toEqual(['templates/Night scene.md', 'templates/character.md', 'templates/place.md', 'templates/item.md', 'templates/lore.md']);
    const tpl = b.disk()['templates/Night scene.md'];
    expect(tpl.startsWith('---\ntitle: Night scene\ntemplate_for: scene\n')).toBe(true);
    expect(tpl).not.toContain(`id: ${lanterns}`);
    expect(tpl).toContain('synopsis: "Mara counts the lanterns');
    const made = await call<CreatedNode>('node_create', { parent: b.rootId, kind: 'doc', title: 'Harbour Again', index: null, template: 'templates/Night scene.md' });
    const doc = await call<DocRead>('doc_read', { id: made.id });
    expect(doc.body).toBe('## Harbour Again\n\nWritten 2026-10-22.\n');
    expect(doc.meta).toMatchObject({ title: 'Harbour Again', status: 'draft', synopsis: 'Mara counts the lanterns on the harbour and walks toward the ferry horn.' });
    await expect(call('node_create', { parent: b.rootId, kind: 'doc', title: 'x', index: null, template: 'templates/character.md' })).rejects.toMatchObject({ kind: 'invalid' });
    await expect(call('node_create', { parent: b.rootId, kind: 'folder', title: 'x', index: null, template: 'templates/Night scene.md' })).rejects.toMatchObject({ kind: 'invalid' });
    await expect(call('node_create', { parent: b.rootId, kind: 'doc', title: 'x', index: null, template: 'templates/none.md' })).rejects.toMatchObject({ kind: 'not_found' });
    await expect(call('template_save', { from: lanterns, title: ' ' })).rejects.toMatchObject({ kind: 'invalid' });
    await expect(call('template_save', { from: b.rootId, title: 'x' })).rejects.toMatchObject({ kind: 'invalid' });
  });

  it('an entry saved as a template is for its kind and creates entries with its fields', async () => {
    const { b, call } = await sample();
    await call('template_save', { from: 'kaiasano', title: 'Sailor' });
    const t = b.disk()['templates/Sailor.md'];
    expect(t.split('\n').slice(0, 4)).toEqual(['---', 'title: Sailor', 'template_for: character', 'summary: Mara’s childhood friend; left Shiomi in 1978.']);
    const made = await call<CodexCreated>('codex_create', { kind: 'character', title: 'Ren', aliases: [], template: 'templates/Sailor.md' });
    expect(made.entries.find((e) => e.id === made.id)).toMatchObject({ meta: { occupation: 'Ferry mechanic' } });
  });
});

describe('M4 mock: the names shortlist', () => {
  const satō: GeneratedName = {
    display: 'Satō Yūki',
    culture: 'ja',
    order: 'family-given',
    gender: 'u',
    parts: [
      { kind: 'family', text: 'Satō', native: '佐藤', culture: 'ja' },
      { kind: 'given', text: 'Yūki', native: '悠希', culture: 'ja' },
    ],
  };
  const budi: GeneratedName = { display: 'Budi Santoso', culture: 'id', order: 'given-family', gender: 'm', parts: [{ kind: 'given', text: 'Budi', native: null, culture: 'id' }, { kind: 'family', text: 'Santoso', native: null, culture: 'id' }] };

  it('one flow-map line per name; read back; duplicates dropped; [] without the file', async () => {
    const { b, call } = await sample();
    expect(await call('names_shortlist')).toEqual([]);
    const got = await call<GeneratedName[]>('names_shortlist_set', { names: [satō, budi, satō] });
    expect(got).toEqual([satō, budi]);
    expect(b.disk()[SHORTLIST]).toBe(
      '- { display: Satō Yūki, culture: ja, order: family-given, gender: u, parts: [{ kind: family, text: Satō, native: 佐藤, culture: ja }, { kind: given, text: Yūki, native: 悠希, culture: ja }] }\n' +
        '- { display: Budi Santoso, culture: id, order: given-family, gender: m, parts: [{ kind: given, text: Budi, culture: id }, { kind: family, text: Santoso, culture: id }] }\n',
    );
    expect(await call('names_shortlist')).toEqual([satō, budi]);
    expect(readShortlist(renderShortlist([budi]) + 'garbage: [\n')).toEqual([budi]);
  });

  it('review fix: ★ is a toggle on the file as it is now: synced stars and hand-written lines stay', async () => {
    const { b, call } = await sample();
    expect(await call('names_shortlist_toggle', { name: satō, on: true })).toEqual([satō]);
    b.open!.shortlist += renderShortlist([budi]) + '- Mara Kisaragi # my pick\n';
    const text = b.disk()[SHORTLIST];
    const kai: GeneratedName = { ...budi, display: 'Kai Asano', parts: [{ kind: 'given', text: 'Kai', native: null, culture: 'id' }] };
    expect(await call('names_shortlist_toggle', { name: kai, on: true })).toEqual([satō, budi, kai]);
    expect(b.disk()[SHORTLIST]).toBe(text + renderShortlist([kai]));
    expect(await call('names_shortlist_toggle', { name: kai, on: true })).toEqual([satō, budi, kai]);
    expect(await call('names_shortlist_toggle', { name: satō, on: false })).toEqual([budi, kai]);
    expect(b.disk()[SHORTLIST]).toBe(renderShortlist([budi]) + '- Mara Kisaragi # my pick\n' + renderShortlist([kai]));
    await call('names_shortlist_set', { names: [satō] });
    expect(b.disk()[SHORTLIST]).toBe('- Mara Kisaragi # my pick\n' + renderShortlist([satō]));
  });
});

describe('M4 mock: sync copies and history of entries', () => {
  it('a Syncthing copy of an entry goes to .kalem/conflicts/ and is never an entry', async () => {
    const { b, call } = await sample();
    const c = b.conflictCopy('kaiasano', 'syncthing');
    expect(c.path).toBe('codex/characters/Kai Asano.sync-conflict-20261022-101500-ABCDEFG.md');
    const info = b.dropConflict(c.path, c.text);
    expect(info).toMatchObject({ kind: 'doc', doc_id: 'kaiasano', source: 'syncthing' });
    expect((await call<CodexEntry[]>('codex_list')).length).toBe(SAMPLE_CODEX.length);
  });

  it('an id-less entry file is adopted with an id', async () => {
    const { b } = await sample();
    b.dropConflict('codex/places/Pier.md', '---\ntitle: Pier\n---\nWood.\n');
    expect(b.disk()['codex/places/Pier.md']).toMatch(/^---\nid: [a-z2-7]{8}\ntitle: Pier\nkind: place\n---\nWood\.\n$/);
  });

  it('history: a project restore brings back a deleted entry and the templates as they were', async () => {
    const { b, call, events } = await sample();
    const versions = b.historyRaw();
    await call('codex_create', { kind: 'item', title: 'Net', aliases: [], template: null });
    expect(b.disk()['templates/item.md']).toBeDefined();
    events.length = 0;
    await call('history_restore', { id: null, version: versions.at(-1)!.id });
    expect(b.disk()['templates/item.md']).toBeUndefined();
    expect(b.codexList().map((e) => e.title)).not.toContain('Net');
    expect(named(events, CODEX_CHANGED)).toEqual([b.codexList()]);
  });
});

import codexFx from '../../src-tauri/tests/fixtures/contract/codex.json';

describe('M4 mock: codex.json contract table', () => {
  type Files = Record<string, string | null>;
  const ROOT = '/home/writer/kalem-projects/Codex fixture';
  const fx = codexFx as unknown as {
    projects: Record<string, Record<string, string>>;
    list: unknown[];
    patterns: unknown[];
    trash: string[];
    read: { name: string; path: string; text: string; expect: unknown }[];
    create: Case[];
    set: Case[];
    templates: Case[];
    m7b_read?: { name: string; path: string; text: string; expect: unknown }[];
    m7b_create?: Case[];
    m7b_set?: Case[];
    m7b_templates?: Case[];
    m7b_list?: { setup: Files; expect: string[]; patterns_exclude?: string[] };
    mentions: { name: string; entry: string; expect?: unknown[]; error?: string }[];
    sequence: { step: { cmd: string } & Record<string, unknown>; updated: string[]; codex_changed?: boolean; check?: { entry: string; expect: unknown[] } }[];
  };
  interface Case {
    name: string;
    project?: string;
    setup?: Files;
    before?: ({ cmd: string } & Record<string, unknown>)[];
    call: { cmd: string } & Record<string, unknown>;
    expect: { error?: string; entry?: unknown; list?: unknown; files?: Files; patterns_include?: unknown[]; mentions?: unknown[] };
  }

  async function project(key = 'en', setup: Files = {}) {
    const events: [string, unknown][] = [];
    const b = new MockBackend((e, p) => events.push([e, p]), { seed: 'empty', tzOffsetMin: TZ }, { resources: MOCK_RESOURCES });
    const files: Record<string, string> = { ...fx.projects[key] };
    for (const [path, text] of Object.entries(setup)) {
      if (text === null) delete files[path];
      else files[path] = text;
    }
    b.loadFiles(ROOT, files);
    const call = <T>(cmd: string, args: Record<string, unknown> = {}) => b.handle(cmd, args) as Promise<T>;
    await call('project_open', { path: ROOT });
    events.length = 0;
    return { b, call, events };
  }

  const split = (c: { cmd: string } & Record<string, unknown>) => {
    const { cmd, ...args } = c;
    return { cmd, args };
  };
  const withId = <T>(v: T, id: string): T => JSON.parse(JSON.stringify(v).replaceAll('<id>', id));

  it('codex_list, codex_patterns and the trash of the project as opened', async () => {
    const { b, call } = await project();
    expect(await call('codex_list')).toEqual(fx.list);
    expect(await call('codex_patterns')).toEqual(fx.patterns);
    expect(b.tree(b.open!).trash.map((n) => n.id)).toEqual(fx.trash);
    const disk = b.disk();
    expect(Object.keys(disk).filter((p) => p.startsWith('codex/') && p.endsWith('_folder.yaml'))).toEqual([]);
    for (const [path, text] of Object.entries(fx.projects.en)) {
      if (/\.md$/.test(path) && (path.startsWith('codex/characters') || path.startsWith('codex/places') || path.startsWith('codex/items') || path.startsWith('manuscript/') || path.startsWith('trash/'))) {
        expect(disk[path], path).toBe(text);
      }
    }
  });

  for (const c of [...fx.read, ...(fx.m7b_read ?? [])]) {
    it(`read: ${c.name}`, async () => {
      const { call } = await project('en', { [c.path]: c.text });
      const list = await call<CodexEntry[]>('codex_list');
      const id = /^id: (\S+)/m.exec(c.text)![1];
      expect(list.find((e) => e.id === id) ?? null).toEqual(c.expect);
    });
  }

  ([fx.m7b_list].filter(Boolean) as NonNullable<typeof fx.m7b_list>[]).forEach((c) => {
    it(`m7b_list: codex_list order (lore last) and no pattern of an unlinked entry`, async () => {
      const { call } = await project('en', c.setup);
      expect((await call<CodexEntry[]>('codex_list')).map((e) => e.id)).toEqual(c.expect);
      const patterns = await call<CodexPattern[]>('codex_patterns');
      for (const id of c.patterns_exclude ?? []) expect(patterns.filter((x) => x.entry_id === id), id).toEqual([]);
      for (const e of await call<CodexEntry[]>('codex_list')) if (e.link && !(c.patterns_exclude ?? []).includes(e.id)) expect(patterns.some((x) => x.entry_id === e.id), e.id).toBe(true);
    });
  });

  for (const group of ['create', 'set', 'templates', 'm7b_create', 'm7b_set', 'm7b_templates'] as const) {
    for (const c of fx[group] ?? []) {
      it(`${group}: ${c.name}`, async () => {
        const { b, call } = await project(c.project ?? 'en', c.setup ?? {});
        for (const step of c.before ?? []) {
          const { cmd, args } = split(step);
          await call(cmd, args);
        }
        const { cmd, args } = split(c.call);
        const got = await call<Record<string, unknown> | unknown[]>(cmd, args).then(
          (r) => ({ r }),
          (e: { kind?: string }) => ({ error: e.kind ?? String(e) }),
        );
        const disk = () => b.disk();
        if (c.expect.error) {
          expect(got, 'error kind').toEqual({ error: c.expect.error });
          for (const [path, text] of Object.entries(c.expect.files ?? {})) expect(disk()[path] ?? null, path).toBe(text);
          return;
        }
        expect('r' in got, JSON.stringify(got)).toBe(true);
        const r = (got as { r: Record<string, unknown> }).r;
        const id = (typeof r === 'object' && r && 'id' in r ? (r.id as string) : '') || '';
        if (c.expect.entry !== undefined) {
          const entry = cmd === 'codex_set' ? r : (r.entries as CodexEntry[]).find((e) => e.id === id);
          expect(entry).toEqual(withId(c.expect.entry, id));
        }
        if (c.expect.list !== undefined) expect(r).toEqual(c.expect.list);
        for (const [path, text] of Object.entries(withId(c.expect.files ?? {}, id))) expect(disk()[path] ?? null, path).toBe(text);
        if (c.expect.patterns_include) {
          const patterns = await call<CodexPattern[]>('codex_patterns');
          for (const want of withId(c.expect.patterns_include, id)) expect(patterns).toContainEqual(want);
        }
        if (c.expect.mentions) expect(await call('mentions', { entryId: id })).toEqual(withId(c.expect.mentions, id));
      });
    }
  }

  for (const c of fx.mentions) {
    it(`mentions: ${c.name}`, async () => {
      const { call } = await project();
      const got = await call('mentions', { entryId: c.entry }).then(
        (r) => ({ r }),
        (e: { kind: string }) => ({ error: e.kind }),
      );
      expect(got).toEqual(c.error ? { error: c.error } : { r: c.expect });
    });
  }

  it('sequence: MENTIONS_UPDATED after each step carries exactly the entries whose counts changed', async () => {
    const { call, events } = await project();
    for (const [i, s] of fx.sequence.entries()) {
      events.length = 0;
      const { cmd, args } = split(s.step);
      if (cmd === 'doc_write') {
        const r = await call<DocRead>('doc_read', { id: args.id });
        events.length = 0;
        await call(cmd, { ...args, baseHash: r.hash });
      } else await call(cmd, args);
      const updated = events.filter(([e]) => e === MENTIONS_UPDATED).map(([, p]) => (p as { entries: string[] }).entries);
      expect(updated, `step ${i}: ${cmd}`).toEqual(s.updated.length ? [s.updated] : []);
      const changed = events.filter(([e]) => e === CODEX_CHANGED).map(([, p]) => p);
      expect(changed, `step ${i}: ${cmd} CODEX_CHANGED`).toEqual(s.codex_changed ? [await call('codex_list')] : []);
      if (s.check) expect(await call('mentions', { entryId: s.check.entry }), `step ${i} check`).toEqual(s.check.expect);
    }
  });

  it('portrait and portrait_focus round-trip, reject bad paths, and count toward assets_list refs', async () => {
    const { b, call } = await sample();
    const png1x1 = 'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=';
    const added = await call<{ asset: { path: string } }>('asset_add', { name: 'mara.png', data: png1x1 });
    const imgPath = added.asset.path;
    const updated = await call<CodexEntry>('codex_set', {
      id: 'maraksrg',
      patch: { portrait: imgPath, portrait_focus: [0.424, 0.186] },
    });
    expect(updated.portrait).toBe(imgPath);
    expect(updated.portrait_focus).toEqual([0.42, 0.19]);
    expect(b.disk()['codex/characters/Mara Kisaragi.md']).toContain(`portrait: ${imgPath}`);
    expect(b.disk()['codex/characters/Mara Kisaragi.md']).toContain('portrait_focus: [0.42, 0.19]');
    const assetsBefore = await call<{ path: string; refs: number }[]>('assets_list');
    expect(assetsBefore.find((a) => a.path === imgPath)?.refs).toBe(1);
    await expect(call('codex_set', { id: 'maraksrg', patch: { portrait: '../escape.png' } })).rejects.toMatchObject({ kind: 'invalid' });
    await expect(call('codex_set', { id: 'maraksrg', patch: { portrait: 'https://example.com/a.png' } })).rejects.toMatchObject({ kind: 'invalid' });
    const cleared = await call<CodexEntry>('codex_set', { id: 'maraksrg', patch: { portrait: null } });
    expect(cleared.portrait).toBeUndefined();
    expect(cleared.portrait_focus).toBeUndefined();
    const assetsAfter = await call<{ path: string; refs: number }[]>('assets_list');
    expect(assetsAfter.find((a) => a.path === imgPath)?.refs).toBe(0);
  });
});
