import { describe, expect, it } from 'vitest';

import familyFx from '../../src-tauri/tests/fixtures/contract/family.json';
import type { CodexEntry } from '../lib/ipc/types/CodexEntry';
import type { FamilyCreated } from '../lib/ipc/types/FamilyCreated';
import type { FamilyPlan } from '../lib/ipc/types/FamilyPlan';
import type { GeneratedName } from '../lib/ipc/types/GeneratedName';
import { CODEX_CHANGED, MENTIONS_UPDATED } from '../lib/ipc/types/events';
import { MockBackend } from './mock-backend';
import { appendFamilyLine } from './mock-family-create';
import { MOCK_RESOURCES } from './mock-resources';

const ROOT = '/home/writer/kalem-projects/Family fixture';
const TZ = 7 * 60;

interface Case {
  name: string;
  lang: string;
  templates: boolean;
  files: Record<string, string>;
  plan: FamilyPlan;
  expect_ids?: string[];
  expect_files?: Record<string, string>;
  unchanged?: string[];
  error?: string;
}
const fx = familyFx as unknown as { create_base: Record<string, string>; create: Case[] };

async function project(c: Case) {
  const events: [string, unknown][] = [];
  const b = new MockBackend((e, p) => events.push([e, p]), { seed: 'empty', tzOffsetMin: TZ }, { resources: MOCK_RESOURCES });
  const files: Record<string, string> = {};
  for (const [path, text] of Object.entries(fx.create_base)) files[path] = text.replace('{lang}', c.lang);
  if (c.templates) {
    const sheets = MOCK_RESOURCES.templates[c.lang] ?? MOCK_RESOURCES.templates.en;
    for (const [k, text] of Object.entries(sheets)) files[`templates/${k}.md`] = text!;
  }
  Object.assign(files, c.files);
  b.loadFiles(ROOT, files);
  const call = <T>(cmd: string, args: Record<string, unknown> = {}) => b.handle(cmd, args) as Promise<T>;
  await call('project_open', { path: ROOT });
  events.length = 0;
  return { b, call, events, files };
}

const withIds = <T>(v: T, ids: string[]): T => JSON.parse(JSON.stringify(v).replace(/<id:(\d+)>/g, (_, n) => ids[Number(n)]));

describe('mock family_create: family.json › create', () => {
  for (const c of fx.create) {
    it(c.name, async () => {
      const { b, call, events, files } = await project(c);
      const before = b.disk();
      const run = call<FamilyCreated>('family_create', { plan: c.plan }).then(
        (r) => ({ r }),
        (e: { kind?: string }) => ({ error: e.kind ?? String(e) }),
      );
      const got = await run;
      if (c.error) {
        expect(got).toEqual({ error: c.error });
        expect(b.disk(), 'nothing written').toEqual(before);
        expect(b.familyWrites).toEqual([]);
        return;
      }
      expect('r' in got, JSON.stringify(got)).toBe(true);
      const { ids, entries } = (got as { r: FamilyCreated }).r;
      expect(ids.length).toBe(c.plan.members.length + 1);
      expect(new Set(ids).size).toBe(ids.length);
      expect(ids).toEqual(withIds(c.expect_ids!, ids));
      const disk = b.disk();
      for (const [path, text] of Object.entries(withIds(c.expect_files!, ids))) expect(disk[path], path).toBe(text);
      const named = new Set(Object.keys(c.expect_files!));
      for (const path of Object.keys(disk)) {
        if (path.startsWith('.kalem/') || named.has(path)) continue;
        expect(disk[path], `${path} must be as it was`).toBe(before[path]);
      }
      for (const path of c.unchanged ?? []) expect(disk[path], path).toBe(before[path] ?? files[path]);
      const written = [...b.familyWrites].sort();
      expect(new Set(written).size, `a file written twice: ${written.join(', ')}`).toBe(written.length);
      const changedEntries = Object.keys(c.expect_files!).filter((p) => p.startsWith('codex/')).sort();
      expect(written).toEqual(changedEntries);
      expect(entries).toEqual(await call<CodexEntry[]>('codex_list'));
      expect(events.filter(([e]) => e === CODEX_CHANGED)).toEqual([]);
    });
  }
});

const en = (given: string, family: string, gender: GeneratedName['gender'] = 'u'): GeneratedName => ({
  display: `${given} ${family}`,
  culture: 'en',
  order: 'given-family',
  gender,
  parts: [
    { kind: 'given', text: given, native: null, culture: 'en' },
    { kind: 'family', text: family, native: null, culture: 'en' },
  ],
});

describe('mock family_create: mock-only checks', () => {
  const base = (): Case => ({ name: 'x', lang: 'en', templates: false, files: {}, plan: { person: { name: en('Arlo', 'Ashgrove', 'm'), entry: null }, members: [] } });

  it('MENTIONS_UPDATED names a new entry that a scene already mentions', async () => {
    const c = base();
    c.plan.members = [{ role: 'father', side: null, name: en('Cassian', 'Ashgrove', 'm') }];
    const { b, call, events } = await project(c);
    const scene = b.externalAdd(b.rootId, 'A scene', 'Cassian waited at the pier.\n');
    events.length = 0;
    const r = await call<FamilyCreated>('family_create', { plan: c.plan });
    const updated = events.filter(([e]) => e === MENTIONS_UPDATED).map(([, p]) => (p as { entries: string[] }).entries);
    expect(updated).toEqual([[r.ids[1]]]);
    expect((await call<{ doc: string }[]>('mentions', { entryId: r.ids[1] })).map((m) => m.doc)).toEqual([scene]);
  });

  it('a CRLF entry as the person keeps CRLF after its family line grows', async () => {
    const c = base();
    c.files = { 'codex/characters/Arlo Ashgrove.md': '---\r\nid: arlo0001\r\ntitle: Arlo Ashgrove\r\nkind: character\r\nfamily: [{ relation: sibling, of: old00001 }]\r\n---\r\nBody\r\n' };
    c.plan.person.entry = 'arlo0001';
    c.plan.members = [{ role: 'sibling', side: null, name: en('Emmet', 'Ashgrove', 'm') }];
    const { b, call } = await project(c);
    const r = await call<FamilyCreated>('family_create', { plan: c.plan });
    expect(b.disk()['codex/characters/Arlo Ashgrove.md']).toBe(`---\r\nid: arlo0001\r\ntitle: Arlo Ashgrove\r\nkind: character\r\nfamily: [{ relation: sibling, of: old00001 }, { relation: sibling, of: ${r.ids[1]} }]\r\n---\r\nBody\r\n`);
    expect(b.disk()['codex/characters/Arlo Ashgrove.md'].replaceAll('\r\n', '')).not.toContain('\n');
  });

  it('two Create all calls at once are two whole plans, each with its own consistent links', async () => {
    const c = base();
    c.plan.members = [{ role: 'sibling', side: null, name: en('Emmet', 'Ashgrove', 'm') }];
    const { b, call } = await project(c);
    b.latencyMs = 30;
    const [r1, r2] = await Promise.all([call<FamilyCreated>('family_create', { plan: c.plan }), call<FamilyCreated>('family_create', { plan: c.plan })]);
    const all = r2.entries.filter((e) => e.kind === 'character');
    expect(all.length).toBe(4);
    for (const r of [r1, r2]) {
      const [person, sibling] = r.ids.map((id) => all.find((e) => e.id === id)!);
      expect(person.family).toEqual([{ relation: 'sibling', of: sibling.id }]);
      expect(sibling.family).toEqual([{ relation: 'sibling', of: person.id }]);
    }
  });

  it('a name with a patronym part keeps it in name: and never as an alias', async () => {
    const c = base();
    const ahmad: GeneratedName = {
      display: 'Ahmad bin Yusuf',
      culture: 'ar',
      order: 'given-family',
      gender: 'm',
      parts: [
        { kind: 'given', text: 'Ahmad', native: null, culture: 'ar' },
        { kind: 'patronym', text: 'bin Yusuf', native: null, culture: 'ar' },
      ],
    };
    c.plan = { person: { name: ahmad, entry: null }, members: [{ role: 'sibling', side: null, name: en('Zed', 'Q', 'm') }] };
    const { b, call } = await project(c);
    await call('family_create', { plan: c.plan });
    const file = b.disk()['codex/characters/Ahmad bin Yusuf.md'];
    expect(file).toContain('aliases: [Ahmad]\n');
    expect(file).toContain('name: { culture: ar, given: Ahmad, patronym: bin Yusuf }\n');
  });
});

describe('appendFamilyLine', () => {
  const add = [{ relation: 'child', of: 'b0000001' }];
  it('appends inside the brackets, keeping the line and its comment as written', () => {
    expect(appendFamilyLine('family: [{relation: spouse,of: a0000001}] # mine', add)).toBe('family: [{relation: spouse,of: a0000001}, { relation: child, of: b0000001 }] # mine');
  });
  it('an empty list gets the items alone; a block or a bare key is not a one-line flow list', () => {
    expect(appendFamilyLine('family: []', add)).toBe('family: [{ relation: child, of: b0000001 }]');
    expect(appendFamilyLine('family:', add)).toBeNull();
  });
});
