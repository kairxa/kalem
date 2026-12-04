import { describe, expect, it } from 'vitest';

import type { CodexCreated } from '../lib/ipc/types/CodexCreated';
import type { CodexEntry } from '../lib/ipc/types/CodexEntry';
import type { CodexPattern } from '../lib/ipc/types/CodexPattern';
import type { FamilySuggestion } from '../lib/ipc/types/FamilySuggestion';
import type { Mention } from '../lib/ipc/types/Mention';
import type { TemplateInfo } from '../lib/ipc/types/TemplateInfo';
import { CODEX_CHANGED, MENTIONS_UPDATED } from '../lib/ipc/types/events';
import codexFx from '../../src-tauri/tests/fixtures/contract/codex.json';
import { MockBackend, SAMPLE_ROOT } from './mock-backend';
import { MOCK_RESOURCES } from './mock-resources';
import { timing } from '../lib/testing/timing';

const TZ = 7 * 60;

async function sample() {
  const events: [string, unknown][] = [];
  const b = new MockBackend((e, p) => events.push([e, p]), { seed: 'sample', tzOffsetMin: TZ }, { resources: MOCK_RESOURCES });
  const call = <T>(cmd: string, args: Record<string, unknown> = {}) => b.handle(cmd, args) as Promise<T>;
  await call('project_open', { path: SAMPLE_ROOT });
  events.length = 0;
  return { b, call, events };
}

const diffLines = (a: string, b: string) => {
  const x = a.split('\n');
  const y = b.split('\n');
  return { removed: x.filter((l) => !y.includes(l)), added: y.filter((l) => !x.includes(l)) };
};
const R = MOCK_RESOURCES.templates;
const FIX_ROOT = '/home/writer/kalem-projects/Codex fixture';

async function fixture(setup: Record<string, string | null> = {}, lang = 'en') {
  const events: [string, unknown][] = [];
  const b = new MockBackend((e, p) => events.push([e, p]), { seed: 'empty', tzOffsetMin: TZ }, { resources: MOCK_RESOURCES });
  const files: Record<string, string> = { ...(codexFx as unknown as { projects: Record<string, Record<string, string>> }).projects[lang] };
  for (const [path, text] of Object.entries(setup)) {
    if (text === null) delete files[path];
    else files[path] = text;
  }
  b.loadFiles(FIX_ROOT, files);
  const call = <T>(cmd: string, args: Record<string, unknown> = {}) => b.handle(cmd, args) as Promise<T>;
  await call('project_open', { path: FIX_ROOT });
  events.length = 0;
  return { b, call, events };
}

describe('M7b mock: lore on disk', () => {
  it('codex_create lore writes codex/lore/<stem>.md from the lore sheet, never codex/lores', async () => {
    const { b, call } = await sample();
    const r = await call<CodexCreated>('codex_create', { kind: 'lore', title: 'Lantern festival', aliases: [], template: null });
    const disk = b.disk();
    expect(Object.keys(disk).filter((p) => p.startsWith('codex/lore'))).toEqual(['codex/lore/Lantern festival.md']);
    expect(disk['codex/lore/Lantern festival.md']).toMatch(new RegExp(`^---\\nid: ${r.id}\\ntitle: Lantern festival\\nkind: lore\\nmeta:\\n  applies_to: ""\\n  category: ""\\n---\\n## The fact\\n`));
    expect(r.entries.find((e) => e.id === r.id)!.path).toBe('codex/lore/Lantern festival.md');
  });

  it('codex_list puts lore last', async () => {
    const { call } = await sample();
    await call('codex_create', { kind: 'lore', title: 'Aaa first alphabetically', aliases: [], template: null });
    const kinds = (await call<CodexEntry[]>('codex_list')).map((e) => e.kind);
    expect(kinds[kinds.length - 1]).toBe('lore');
    expect(kinds.indexOf('lore')).toBeGreaterThan(kinds.lastIndexOf('item'));
  });

  it('first use writes four sheets byte-identical to the resources (en) and templates_list lists four before that', async () => {
    const { b, call } = await sample();
    expect((await call<TemplateInfo[]>('templates_list')).map((t) => t.id)).toEqual(['builtin:character', 'builtin:place', 'builtin:item', 'builtin:lore']);
    expect(Object.keys(b.disk()).some((p) => p.startsWith('templates/'))).toBe(false);
    await call('codex_create', { kind: 'place', title: 'Pier', aliases: [], template: null });
    const disk = b.disk();
    for (const k of ['character', 'place', 'item', 'lore']) expect(disk[`templates/${k}.md`], k).toBe(R.en[k as 'lore']);
  });

  it('a project whose templates/ has no lore sheet gets templates/lore.md on its first lore entry, once', async () => {
    const { b, call } = await fixture({ 'templates/character.md': R.en.character!, 'templates/place.md': R.en.place! });
    const before = Object.keys(b.disk()).filter((p) => p.startsWith('templates/'));
    expect(before).toEqual(['templates/character.md', 'templates/place.md']);
    await call('codex_create', { kind: 'lore', title: 'One', aliases: [], template: null });
    const after = Object.keys(b.disk()).filter((p) => p.startsWith('templates/'));
    expect(after.filter((p) => !before.includes(p))).toEqual(['templates/lore.md']);
    expect(b.disk()['templates/lore.md']).toBe(R.en.lore);
    await call('codex_create', { kind: 'lore', title: 'Two', aliases: [], template: null });
    expect(Object.keys(b.disk()).filter((p) => p.startsWith('templates/'))).toEqual(after);
  });

  it('the Indonesian project gets the Indonesian lore sheet; a taken lore.md name makes lore-2.md', async () => {
    const { b, call } = await fixture({ 'templates/lore.md': '---\ntitle: Mine\ntemplate_for: place\n---\n' }, 'id');
    await call('codex_create', { kind: 'lore', title: 'Satu', aliases: [], template: null });
    expect(b.disk()['templates/lore-2.md']).toBe(R.id.lore);
    expect(b.disk()['templates/lore.md']).toContain('title: Mine');
  });

  it('trash gives trashed_from: codex-lore and restore re-creates codex/lore', async () => {
    const { b, call } = await sample();
    const { id } = await call<CodexCreated>('codex_create', { kind: 'lore', title: 'Curfew', aliases: [], template: null });
    await call('node_trash', { id });
    const trashed = Object.entries(b.disk()).find(([, t]) => t.includes(`id: ${id}`))!;
    expect(trashed[0].startsWith('trash/')).toBe(true);
    expect(trashed[1]).toContain('trashed_from: codex-lore\n');
    await call('node_restore', { id });
    expect(Object.keys(b.disk())).toContain('codex/lore/Curfew.md');
    expect(b.disk()['codex/lore/Curfew.md']).not.toContain('trashed_from');
  });

  it('codex_set { kind } moves character to lore and back with one kind: line changed', async () => {
    const { b, call } = await sample();
    const id = 'maraksrg';
    const path = (await call<CodexEntry[]>('codex_list')).find((e) => e.id === id)!.path;
    const before = b.disk()[path];
    await call('codex_set', { id, patch: { kind: 'lore' } });
    const moved = b.disk()[`codex/lore/${path.split('/').pop()}`];
    expect(b.disk()[path]).toBeUndefined();
    expect(diffLines(before, moved)).toEqual({ removed: ['kind: character'], added: ['kind: lore'] });
    await call('codex_set', { id, patch: { kind: 'character' } });
    expect(b.disk()[path]).toBe(before);
  });
});

describe('M7b mock: the scripted sequence with lore steps (M4 #2)', () => {
  it('create, kind moves, trash, restore and a rename of lore never write a _folder.yaml under codex/', async () => {
    const { b, call } = await sample();
    const { id } = await call<CodexCreated>('codex_create', { kind: 'lore', title: 'Curfew', aliases: [{ text: 'the curfew', case: 'auto', disabled: false }], template: null });
    const check = () => {
      const disk = Object.keys(b.disk());
      expect(disk.filter((p) => p.startsWith('codex/') && p.endsWith('_folder.yaml'))).toEqual([]);
      expect(disk.filter((p) => p.startsWith('codex/lores'))).toEqual([]);
    };
    check();
    await call('codex_set', { id, patch: { kind: 'item' } });
    check();
    await call('codex_set', { id, patch: { kind: 'lore', link: false } });
    check();
    await call('node_rename', { id, title: 'Curfew bell' });
    check();
    await call('node_trash', { id });
    check();
    await call('node_restore', { id });
    check();
    expect(Object.keys(b.disk()).filter((p) => p.startsWith('codex/lore'))).toEqual(['codex/lore/Curfew.md']);
    expect(b.disk()['codex/lore/Curfew.md']).toContain('kind: lore\naliases: [the curfew]\nlink: false\nmeta:');
  });
});

describe('M7b mock: linking off', () => {
  async function withLore() {
    const s = await sample();
    const scene = s.b.externalAdd(s.b.rootId, 'Festival scene', 'The ferry stopped. Everyone talked about the Lantern festival that night.\n');
    const { id } = await s.call<CodexCreated>('codex_create', { kind: 'lore', title: 'Lantern festival', aliases: [], template: null });
    s.events.length = 0;
    return { ...s, scene, id };
  }

  it('link: false adds exactly one line, link: true removes it, an unchanged value changes nothing', async () => {
    const { b, call, id } = await withLore();
    const path = 'codex/lore/Lantern festival.md';
    const before = b.disk()[path];
    await call('codex_set', { id, patch: { link: false } });
    expect(diffLines(before, b.disk()[path])).toEqual({ removed: [], added: ['link: false'] });
    const off = b.disk()[path];
    await call('codex_set', { id, patch: { link: false } });
    expect(b.disk()[path]).toBe(off);
    await call('codex_set', { id, patch: { link: true } });
    expect(b.disk()[path]).toBe(before);
  });

  it('link goes after tint and before meta', async () => {
    const { b, call, id } = await withLore();
    await call('codex_set', { id, patch: { tint: 'koke', link: false, summary: 'A night.' } });
    expect(b.disk()['codex/lore/Lantern festival.md'].split('\n').slice(1, 8)).toEqual(['id: ' + id, 'title: Lantern festival', 'kind: lore', 'summary: A night.', 'tint: koke', 'link: false', 'meta:']);
  });

  it('an unlinked entry has no pattern, no mentions, and toggling it on sends MENTIONS_UPDATED naming it', async () => {
    const { call, events, scene, id } = await withLore();
    expect((await call<CodexPattern[]>('codex_patterns')).some((p) => p.entry_id === id)).toBe(true);
    expect((await call<Mention[]>('mentions', { entryId: id })).map((m) => m.doc)).toEqual([scene]);
    events.length = 0;
    await call('codex_set', { id, patch: { link: false } });
    expect(events.filter(([e]) => e === MENTIONS_UPDATED).map(([, p]) => p)).toEqual([{ entries: [id] }]);
    expect((await call<CodexPattern[]>('codex_patterns')).filter((p) => p.entry_id === id)).toEqual([]);
    expect(await call('mentions', { entryId: id })).toEqual([]);
    const q = { text: null, regex: false, case: false, scope: [], filters: { mentions: [id] } };
    expect(await call<string[]>('collection_preview', { query: q })).toEqual([]);
    events.length = 0;
    await call('codex_set', { id, patch: { link: true } });
    expect(events.filter(([e]) => e === MENTIONS_UPDATED).map(([, p]) => p)).toEqual([{ entries: [id] }]);
    expect(await call<string[]>('collection_preview', { query: q })).toEqual([scene]);
    expect(events.filter(([e]) => e === CODEX_CHANGED)).toEqual([]);
  });

  it('a hand-written link: false reads as unlinked; link: yes or an odd value reads as linked and is never rewritten', async () => {
    const { b, call } = await fixture({
      'codex/lore/A.md': '---\nid: lorea001\ntitle: Aaa\nkind: lore\nlink: false\n---\n',
      'codex/lore/B.md': '---\nid: loreb001\ntitle: Bbb\nkind: lore\nlink: "no"\n---\n',
    });
    const list = await call<CodexEntry[]>('codex_list');
    expect(list.find((e) => e.id === 'lorea001')!.link).toBe(false);
    expect(list.find((e) => e.id === 'loreb001')!.link).toBe(true);
    await call('codex_set', { id: 'loreb001', patch: { summary: 'x' } });
    expect(b.disk()['codex/lore/B.md']).toContain('link: "no"\n');
  });
});

describe('M7b mock: family and name are read leniently and kept byte for byte', () => {
  const FILE = '---\nid: fam00001\ntitle: Sumi Kisaragi\nkind: character\nfamily:\n  - relation: mother\n    of: m4ta8ke1\n  - { relation: stepmother, of: x }\n  - { relation: child, of: "" }\n  - { relation: mother, of: m4ta8ke1 }\n  - { relation: spouse, of: kai00001 }\nname: { culture: ja, given: Sumi, family: Kisaragi, patronym: Abe, native: 如月澄 }\nmeta:\n  age: "70"\n---\nBody.\n';
  const familyBlock = (t: string) => t.split('\n').slice(t.split('\n').indexOf('family:'), t.split('\n').findIndex((l) => l.startsWith('name:')));

  const withFile = () => fixture({ 'codex/characters/Sumi Kisaragi.md': FILE });

  it('reads a block list: unknown relations and blank of skipped, the first of a repeated pair kept, name with patronym', async () => {
    const { call } = await withFile();
    const e = (await call<CodexEntry[]>('codex_list')).find((x) => x.id === 'fam00001')!;
    expect(e.family).toEqual([
      { relation: 'mother', of: 'm4ta8ke1' },
      { relation: 'spouse', of: 'kai00001' },
    ]);
    expect(e.name).toEqual({ culture: 'ja', given: 'Sumi', family: 'Kisaragi', single: null, patronym: 'Abe', native: '如月澄' });
  });

  it('codex_set, node_rename, doc_set_meta and a kind move leave the family lines as written', async () => {
    const { b, call } = await withFile();
    const path = 'codex/characters/Sumi Kisaragi.md';
    const want = familyBlock(FILE);
    expect(want.length).toBe(7);
    await call('codex_set', { id: 'fam00001', patch: { summary: 'Old.' } });
    expect(familyBlock(b.disk()[path])).toEqual(want);
    await call('doc_set_meta', { id: 'fam00001', patch: { meta: { age: '9' } } });
    expect(familyBlock(b.disk()[path])).toEqual(want);
    await call('node_rename', { id: 'fam00001', title: 'Sumi Abe' });
    const renamed = Object.entries(b.disk()).find(([, t]) => t.includes('id: fam00001'))!;
    expect(familyBlock(renamed[1])).toEqual(want);
    await call('codex_set', { id: 'fam00001', patch: { kind: 'lore' } });
    const moved = Object.entries(b.disk()).find(([, t]) => t.includes('id: fam00001'))!;
    expect(moved[0].startsWith('codex/lore/')).toBe(true);
    expect(familyBlock(moved[1])).toEqual(want);
    expect(moved[1]).toContain('name: { culture: ja, given: Sumi, family: Kisaragi, patronym: Abe, native: 如月澄 }\n');
  });

  it('a CRLF entry stays CRLF through a codex_set', async () => {
    const { b, call } = await fixture({ 'codex/characters/Crlf.md': '---\r\nid: crlf0001\r\ntitle: Crlf\r\nkind: character\r\nfamily: [{ relation: child, of: aaaa1111 }]\r\n---\r\nBody\r\n' });
    await call('codex_set', { id: 'crlf0001', patch: { summary: 'S.' } });
    const t = b.disk()['codex/characters/Crlf.md'];
    expect(t).toContain('summary: S.\r\nfamily: [{ relation: child, of: aaaa1111 }]\r\n');
    expect(t.replaceAll('\r\n', '')).not.toContain('\n');
  });
});

describe('M7b mock seeds (DoD › Mock seeds)', () => {
  async function seeded(seed: 'plan' | 'plan-empty' | 'lore' | 'perf-lore') {
    const b = new MockBackend(() => {}, { seed, tzOffsetMin: TZ }, { resources: MOCK_RESOURCES });
    const call = <T>(cmd: string, args: Record<string, unknown> = {}) => b.handle(cmd, args) as Promise<T>;
    const [recent] = await call<{ path: string }[]>('recent_projects');
    await call('project_open', { path: recent.path });
    return { b, call };
  }

  it('plan: the plot seed with Tokio\'s summary removed and Kai Asano\'s role blank; plan-empty: an empty open project', async () => {
    const { call } = await seeded('plan');
    const list = await call<CodexEntry[]>('codex_list');
    expect(list.find((e) => e.id === 'tokiofry')!.summary).toBeNull();
    expect(list.find((e) => e.id === 'kaiasano')!.meta.role).toBe('');
    expect(list.find((e) => e.id === 'maraksrg')!.summary).toBeTruthy();
    const empty = await seeded('plan-empty');
    expect(await empty.call<CodexEntry[]>('codex_list')).toEqual([]);
    expect(empty.b.snapshot(empty.b.open!).project.logline).toBeNull();
  });

  it('lore: two lore entries, one unlinked, each alias occurring in a sample scene as written, and the four sheets', async () => {
    const { b, call } = await seeded('lore');
    const lore = (await call<CodexEntry[]>('codex_list')).filter((e) => e.kind === 'lore');
    expect(lore.map((e) => [e.id, e.link])).toEqual([['lorefest', true], ['loreferr', false]]);
    const bodies = [...b.open!.nodes.values()].filter((n) => !n.codex && n.kind === 'doc').map((n) => n.body);
    expect(bodies.some((x) => /paper lanterns/i.test(x))).toBe(true);
    expect(bodies.some((x) => x.includes('last ferry'))).toBe(true);
    expect(Object.keys(b.disk()).filter((p) => p.startsWith('templates/')).sort()).toEqual(['templates/character.md', 'templates/item.md', 'templates/lore.md', 'templates/place.md']);
    expect((await call<{ doc: string }[]>('mentions', { entryId: 'loreferr' }))).toEqual([]);
    expect((await call<{ doc: string }[]>('mentions', { entryId: 'lorefest' })).length).toBeGreaterThanOrEqual(1);
  });

  it('perf-lore: 200 + 100 entries, half of the lore unlinked, each linked title about three times in a ~60 KB scene', async () => {
    const { b, call } = await seeded('perf-lore');
    const list = await call<CodexEntry[]>('codex_list');
    expect(list).toHaveLength(300);
    const lore = list.filter((e) => e.kind === 'lore');
    expect(lore).toHaveLength(100);
    expect(lore.filter((e) => e.link)).toHaveLength(50);
    const scene = [...b.open!.nodes.values()].find((n) => n.title === 'Long Draft (60 KB)')!;
    expect(new TextEncoder().encode(b.disk()[Object.keys(b.disk()).find((p) => p.endsWith('/Long Draft (60 KB).md'))!]).length).toBeGreaterThan(58_000);
    for (const e of lore) {
      const n = (scene.body.match(new RegExp(`\\b${e.title}\\b`, 'g')) ?? []).length;
      expect(n, e.title).toBe(3);
    }
    for (const e of lore.filter((x) => !x.link)) expect(await call('mentions', { entryId: e.id })).toEqual([]);
    for (const e of lore.filter((x) => x.link)) expect((await call<{ count: number }[]>('mentions', { entryId: e.id }))[0].count).toBe(3);
  });
});

describe('M7b mock speed (DoD #27)', () => {
  const setup = async () => {
    const b = new MockBackend(() => {}, { seed: 'empty', tzOffsetMin: TZ }, { resources: MOCK_RESOURCES });
    const call = <T>(cmd: string, args: Record<string, unknown> = {}) => b.handle(cmd, args) as Promise<T>;
    const mk = async (culture: string) =>
      (await call<{ display: string; culture: string; order: string; gender: string; parts: unknown[] }[]>('names_generate', { filter: { cultures: [culture], gender: 'any', commonness: 'any', count: 1, seed: 7, fixed: null, mix: false } }))[0];
    const people = [await mk('es'), await mk('ja'), await mk('ko'), await mk('ar'), await mk('id')];
    const rules = { keep_surname: false, generation: 'off', reading: false, birth_order: false, nasab: 'off', line: 'none', child_culture: null };
    const suggest = (i: number) =>
      call<FamilySuggestion>('family_suggest', { request: { person: people[i % people.length], members: [], role: ['father', 'sibling', 'child', 'spouse'][i % 4], side: null, culture: '', gender: 'any', rules, count: 5, seed: i, fixed: null } });
    return { suggest };
  };

  it('family_suggest on the real dataset suggests names for each culture', async () => {
    const { suggest } = await setup();
    for (let i = 0; i < 5; i++) expect((await suggest(i)).names.length, `call ${i}`).toBeGreaterThan(0);
  });

  timing('family_suggest on the real dataset: 100 calls ≤ 300 ms in the mock (printed)', async () => {
    const { suggest } = await setup();
    const t0 = performance.now();
    for (let i = 0; i < 100; i++) await suggest(i);
    const ms = performance.now() - t0;
    console.log(`mock family_suggest: 100 calls on the real dataset in ${ms.toFixed(0)} ms (budget 300)`);
    expect(ms).toBeLessThanOrEqual(300);
  });
});
