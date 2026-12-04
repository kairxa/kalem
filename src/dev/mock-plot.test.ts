import { describe, expect, it } from 'vitest';

import type { BinderNode } from '../lib/ipc/types/BinderNode';
import type { BinderTree } from '../lib/ipc/types/BinderTree';
import type { CreatedNode } from '../lib/ipc/types/CreatedNode';
import type { PlotlineDef } from '../lib/ipc/types/PlotlineDef';
import type { ProjectInfo } from '../lib/ipc/types/ProjectInfo';
import type { ProjectSnapshot } from '../lib/ipc/types/ProjectSnapshot';
import { PROJECT_RELOADED } from '../lib/ipc/types/events';
import plot from '../../src-tauri/tests/fixtures/contract/plot.json';
import {
  MockBackend,
  PLOT_CHAPTER_ONE_SYNOPSIS,
  PLOT_EMPTY_ROOT,
  PLOT_EMPTY_TITLE,
  PLOT_LOGLINE,
  PLOT_PART_ONE_SYNOPSIS,
  PLOT_PLACEHOLDER,
  PLOT_STORY,
  PLOT_STUB,
  SAMPLE_ROOT,
  type SeedName,
} from './mock-backend';
import { MOCK_RESOURCES } from './mock-resources';

const ROOT = '/tmp/plot-fixture';
const NEW_ID = /^[a-z2-7]{8}$/;

interface Boot {
  b: MockBackend;
  call: <T>(cmd: string, args?: Record<string, unknown>) => Promise<T>;
  events: [string, unknown][];
}

function boot(seed: SeedName | 'empty' = 'empty'): Boot {
  const events: [string, unknown][] = [];
  const b = new MockBackend((e, p) => events.push([e, p]), { seed, tzOffsetMin: 420 }, { resources: MOCK_RESOURCES });
  const call = <T>(cmd: string, args: Record<string, unknown> = {}) => b.handle(cmd, args) as Promise<T>;
  return { b, call, events };
}

async function fromYaml(yaml: string, folders: string[] = [], extra: Record<string, string> = {}): Promise<Boot> {
  const s = boot();
  const files: Record<string, string> = { 'kalem.yaml': yaml, ...extra };
  for (const id of folders) {
    if (id === 'r00tr00t') files['manuscript/_folder.yaml'] = `id: ${id}\ntitle: Manuscript\norder: []\n`;
    else files[`manuscript/F ${id}/_folder.yaml`] = `id: ${id}\ntitle: F ${id}\norder: []\n`;
  }
  s.b.loadFiles(ROOT, files);
  await s.call('project_open', { path: ROOT });
  s.events.length = 0;
  return s;
}

const yamlOf = (b: MockBackend) => b.disk()['kalem.yaml'];
const infoOf = (b: MockBackend): ProjectInfo => b.snapshot(b.open!).project;
const rejected = (p: Promise<unknown>) => p.then(() => null, (e: { kind?: string }) => e?.kind ?? String(e));

function matchNew(expected: string, got: string): string[] | null {
  const re = new RegExp(`^${expected.replace(/[.*+?^${}()|[\]\\]/g, '\\$&').replace(/<new>/g, '([a-z2-7]{8})')}$`);
  const m = re.exec(got);
  return m ? m.slice(1) : null;
}

describe('mock plot: plot.json › config', () => {
  for (const c of plot.config) {
    it(`reads: ${c.name}`, async () => {
      const { b } = await fromYaml(c.yaml);
      const info = infoOf(b);
      const e = c.expect as Record<string, unknown>;
      expect(info.plotlines).toEqual(e.plotlines);
      expect(info.logline).toEqual(e.logline);
      expect(info.synopsis).toEqual(e.synopsis);
      expect(info.plot).toEqual(e.plot);
      const beat = info.fields.find((f) => f.key === 'beat');
      expect(beat ?? null).toEqual(e.beat_field);
      if (e.beat_field) expect(info.fields[info.fields.length - 1]).toEqual(e.beat_field);
      if (e.field_keys) expect(info.fields.map((f) => f.key)).toEqual(e.field_keys);
    });
  }

  it('the new project golden: no plot keys in the file', async () => {
    const { b, call } = boot('empty');
    await call('project_create', { path: '/tmp/new-golden', title: 'Hoshizora' });
    expect(yamlOf(b)).not.toMatch(/^(plot|plotlines|logline|synopsis):/m);
  });

  it('an external kalem.yaml edit re-reads logline, plotlines and plot and sends PROJECT_RELOADED', async () => {
    const { b, events } = await fromYaml('format: 1\nid: p3x8c1qe\ntitle: X\n');
    b.externalProjectFile('format: 1\nid: p3x8c1qe\ntitle: X\nlogline: New line\nplotlines:\n  - { id: a, name: A }\nplot:\n  structure: three-act\n');
    const [name, snap] = events[events.length - 1] as [string, ProjectSnapshot];
    expect(name).toBe(PROJECT_RELOADED);
    expect(snap.project.logline).toBe('New line');
    expect(snap.project.plotlines).toEqual([{ id: 'a', name: 'A' }]);
    expect(snap.project.plot.structure?.template).toBe('three-act');
    expect(yamlOf(b)).toContain('plot:\n  structure: three-act\n');
  });
});

describe('mock plot: plot.json › plotlines_set', () => {
  for (const c of plot.plotlines_set) {
    it(c.name, async () => {
      const { b, call, events } = await fromYaml(c.before);
      const run = call<ProjectInfo>('plotlines_set', { plotlines: c.input });
      if ('error' in c) {
        expect(await rejected(run)).toBe(c.error);
        expect(yamlOf(b)).toBe(c.before);
        return;
      }
      const info = await run;
      expect(yamlOf(b)).toBe(c.after);
      expect(info.plotlines.map((p) => p.id)).toEqual((c.input as PlotlineDef[]).map((p) => p.id));
      expect(events.filter(([e]) => e === PROJECT_RELOADED)).toEqual([]);
    });
  }

  it('add then remove gives the bytes back', async () => {
    const before = 'format: 1\nid: p3x8c1qe\ntitle: X\nstatuses: [todo, draft]\nfields:\n  mood: { type: text }\n';
    const { b, call } = await fromYaml(before);
    await call('plotlines_set', { plotlines: [{ id: 'main', name: 'Main plot' }] });
    expect(yamlOf(b)).not.toBe(before);
    await call('plotlines_set', { plotlines: [] });
    expect(yamlOf(b)).toBe(before);
  });
});

describe('mock plot: plot.json › plot_set', () => {
  for (const c of plot.plot_set) {
    it(c.name, async () => {
      const { b, call, events } = await fromYaml(c.before, c.folders);
      const run = call<ProjectInfo>('plot_set', { plot: c.input });
      if ('error' in c) {
        expect(await rejected(run)).toBe(c.error);
        expect(yamlOf(b)).toBe(c.before);
        return;
      }
      await run;
      const ids = matchNew(c.after, yamlOf(b));
      expect(ids, `got:\n${yamlOf(b)}`).not.toBeNull();
      expect(new Set(ids).size).toBe(ids!.length);
      expect(events.filter(([e]) => e === PROJECT_RELOADED)).toEqual([]);
    });
  }

  it('choose then clear gives the bytes back, and a built-in template writes no beats', async () => {
    const before = 'format: 1\nid: p3x8c1qe\ntitle: X\nfields:\n  mood: { type: text }\n';
    const { b, call } = await fromYaml(before);
    await call('plot_set', { plot: { structure: { template: 'heros-journey', beats: [] }, columns: [] } });
    expect(yamlOf(b)).toBe(`${before}plot:\n  structure: heros-journey\n`);
    await call('plot_set', { plot: { structure: null, columns: [] } });
    expect(yamlOf(b)).toBe(before);
  });

  it('whole numbers are written without a decimal point and fractions as typed', async () => {
    const { b, call } = await fromYaml('format: 1\nid: p3x8c1qe\ntitle: X\n');
    const beats = [{ id: 'a', name: 'A', at: 0, end: 10 }, { id: 'b', name: 'B', at: 62.5, end: null }];
    await call('plot_set', { plot: { structure: { template: 'custom', beats }, columns: [] } });
    expect(yamlOf(b)).toContain('    - { id: a, name: A, at: 0, end: 10 }\n    - { id: b, name: B, at: 62.5 }\n');
  });

  it('a pure-unknown plot: entry survives an empty config (nothing of ours left, theirs stay)', async () => {
    const before = 'format: 1\nid: p3x8c1qe\ntitle: X\nplot:\n  snowflake: { step: 2 }\n';
    const { b, call } = await fromYaml(before);
    await call('plot_set', { plot: { structure: { template: 'seven-point', beats: [] }, columns: [] } });
    expect(yamlOf(b)).toBe('format: 1\nid: p3x8c1qe\ntitle: X\nplot:\n  structure: seven-point\n  snowflake: { step: 2 }\n');
    await call('plot_set', { plot: { structure: null, columns: [] } });
    expect(yamlOf(b)).toBe(before);
  });

  it('CRLF stays CRLF', async () => {
    const { b, call } = await fromYaml('format: 1\r\nid: p3x8c1qe\r\ntitle: X\r\n');
    await call('plot_set', { plot: { structure: { template: 'three-act', beats: [] }, columns: [] } });
    expect(yamlOf(b)).toBe('format: 1\r\nid: p3x8c1qe\r\ntitle: X\r\nplot:\r\n  structure: three-act\r\n');
  });
});

describe('mock plot: plot.json › fields_set', () => {
  for (const c of plot.fields_set) {
    it(c.name, async () => {
      const { b, call } = await fromYaml(c.before);
      const info = infoOf(b);
      const input = c.input_keys.map((key) => {
        const have = info.fields.find((f) => f.key === key);
        return have ?? { key, name: null, type: 'text' as const, options: [], reserved: false };
      });
      await call('fields_set', { fields: input });
      expect(yamlOf(b)).toBe(c.after);
    });
  }

  it('without a structure a user field named beat is an ordinary field', async () => {
    const { b, call } = await fromYaml('format: 1\nid: p3x8c1qe\ntitle: X\n');
    const info = infoOf(b);
    await call('fields_set', { fields: [...info.fields, { key: 'beat', name: null, type: 'text', options: [], reserved: false }] });
    expect(yamlOf(b)).toContain('  beat: { type: text }');
    expect(infoOf(b).fields.map((f) => f.key)).toContain('beat');
  });

  it('while a structure is set the file keeps its own beat line as written', async () => {
    const before = 'format: 1\nid: p3x8c1qe\ntitle: X\nfields:\n  beat: { type: text, name: My beat }\nplot:\n  structure: seven-point\n';
    const { b, call } = await fromYaml(before);
    const info = infoOf(b);
    await call('fields_set', { fields: [...info.fields, { key: 'mood', name: null, type: 'text', options: [], reserved: false }] });
    expect(yamlOf(b)).toContain('  beat: { type: text, name: My beat }\n');
    expect(yamlOf(b)).toContain('  mood: { type: text }\n');
  });
});

describe('mock plot: plot.json › node_create_meta', () => {
  for (const c of plot.node_create_meta) {
    it(c.name, async () => {
      const { b, call } = await fromYaml('format: 1\nid: p3x8c1qe\ntitle: X\n', ['r00tr00t']);
      const before = Object.keys(b.disk()).sort();
      const args: Record<string, unknown> = { parent: 'r00tr00t', kind: c.kind, title: c.title, index: null };
      if (c.meta !== null) args.meta = c.meta;
      const run = call<CreatedNode>('node_create', args);
      if ('error' in c) {
        expect(await rejected(run)).toBe(c.error);
        expect(Object.keys(b.disk()).sort()).toEqual(before);
        return;
      }
      const { id } = await run;
      expect(id).toMatch(NEW_ID);
      const disk = b.disk();
      const made = Object.keys(disk).filter((k) => !before.includes(k));
      expect(made, 'exactly one new file').toHaveLength(1);
      expect(disk[made[0]]).toBe((c.file as string).replace(/<new>/g, id));
    });
  }
});

describe('mock plot: plot.json › book_set', () => {
  for (const c of plot.book_set) {
    it(c.name, async () => {
      const { b, call, events } = await fromYaml(c.before);
      const run = call<ProjectInfo>('book_set', { patch: c.input });
      if ('error' in c) {
        expect(await rejected(run)).toBe(c.error);
        expect(yamlOf(b)).toBe(c.before);
        return;
      }
      const info = await run;
      expect(yamlOf(b)).toBe(c.after);
      const e = c.expect as { logline: string | null; synopsis: string | null };
      expect([info.logline, info.synopsis]).toEqual([e.logline, e.synopsis]);
      expect([infoOf(b).logline, infoOf(b).synopsis]).toEqual([e.logline, e.synopsis]);
      expect(events.filter(([n]) => n === PROJECT_RELOADED)).toEqual([]);
    });
  }

  it('set then clear gives the bytes back, and a repeated value writes nothing', async () => {
    const before = 'format: 1\nid: p3x8c1qe\ntitle: X\nlang: en\n';
    const { b, call } = await fromYaml(before);
    await call('book_set', { patch: { logline: 'A ferry.' } });
    const once = yamlOf(b);
    await call('book_set', { patch: { logline: 'A ferry.' } });
    expect(yamlOf(b)).toBe(once);
    await call('book_set', { patch: { logline: null } });
    expect(yamlOf(b)).toBe(before);
  });

  it('a block-scalar synopsis is one line afterwards and a following logline edit leaves it alone', async () => {
    const { b, call } = await fromYaml('format: 1\nid: p3x8c1qe\ntitle: X\nsynopsis: |\n  One.\n  Two.\nlang: en\n');
    await call('book_set', { patch: { logline: 'Hook.' } });
    expect(yamlOf(b)).toBe('format: 1\nid: p3x8c1qe\ntitle: X\nlogline: Hook.\nsynopsis: |\n  One.\n  Two.\nlang: en\n');
  });
});

describe('mock plot: the beat field and collection filter', () => {
  it('meta.beat works as a smart filter, in binder order', async () => {
    const { call } = boot('plot');
    await call('project_open', { path: SAMPLE_ROOT });
    const ids = await call<string[]>('collection_preview', { query: { text: null, regex: false, case: false, scope: [], filters: { 'meta.beat': ['midpoint', 'catalyst'] } } });
    const tree = await call<BinderTree>('binder_tree');
    const titles = ids.map((id) => find(tree.manuscript, (n) => n.id === id)!.title);
    expect(titles).toEqual(['Lanterns on the Water', 'Cap Pos']);
  });

  it('choosing a structure appends the derived beat field and clearing it takes it away', async () => {
    const { call } = await fromYaml('format: 1\nid: p3x8c1qe\ntitle: X\n');
    const info = await call<ProjectInfo>('plot_set', { plot: { structure: { template: 'three-act', beats: [] }, columns: [] } });
    expect(info.fields[info.fields.length - 1]).toMatchObject({ key: 'beat', type: 'choice', reserved: true });
    expect(info.fields[info.fields.length - 1].options).toHaveLength(7);
    const cleared = await call<ProjectInfo>('plot_set', { plot: { structure: null, columns: [] } });
    expect(cleared.fields.some((f) => f.key === 'beat')).toBe(false);
  });
});

describe('mock plot: plotWrites log and a placeholder created from the plot-empty seed', () => {
  it('records every plotlines_set / plot_set with the file it left', async () => {
    const { b, call } = boot('plot-empty');
    await call('project_open', { path: PLOT_EMPTY_ROOT });
    await call('plotlines_set', { plotlines: [{ id: 'main', name: 'Main plot' }] });
    const rootId = (await call<BinderTree>('binder_tree')).manuscript.id;
    await call('plot_set', { plot: { structure: null, columns: [{ id: '', title: 'Chapter 1', parent: rootId, after: null }] } });
    expect(b.plotLog.map((w) => w.cmd)).toEqual(['plotlines_set', 'plot_set']);
    expect(b.plotLog[1].kalemYaml).toContain(`plot:\n  columns:\n    - { id: `);
    expect(b.plotLog[1].kalemYaml).toBe(yamlOf(b));
  });
});

function find(n: BinderNode, test: (n: BinderNode) => boolean): BinderNode | undefined {
  return test(n) ? n : n.children.map((c) => find(c, test)).find(Boolean);
}

describe('mock seeds (DoD: Mock seeds)', () => {
  it('plot-empty: an open-able project "Hoshizora" with an empty manuscript, no plot keys, in Recent', async () => {
    const { b, call } = boot('plot-empty');
    expect(await call<{ path: string; title: string }[]>('recent_projects')).toEqual([expect.objectContaining({ path: PLOT_EMPTY_ROOT, title: PLOT_EMPTY_TITLE })]);
    const snap = await call<ProjectSnapshot>('project_open', { path: PLOT_EMPTY_ROOT });
    expect(snap.tree.manuscript.children).toEqual([]);
    expect(snap.project.plotlines).toEqual([]);
    expect(snap.project.plot).toEqual({ structure: null, columns: [] });
    const y = yamlOf(b);
    expect(y).toMatch(/^statuses: \[todo, draft, revised, done\]\n$/m);
    expect(y).not.toMatch(/^(plot|plotlines|logline|synopsis):/m);
  });

  it('mockup, sample and series do not know the plot keys', async () => {
    for (const seed of ['sample', 'mockup', 'series'] as const) {
      const { b, call } = boot(seed);
      const snap = await call<ProjectSnapshot>('project_open', { path: SAMPLE_ROOT });
      expect(snap.project.plot, seed).toEqual({ structure: null, columns: [] });
      expect(snap.project.logline, seed).toBeNull();
      expect(yamlOf(b), seed).not.toMatch(/^(plot|logline|synopsis):/m);
      expect(snap.project.fields.some((f) => f.key === 'beat'), seed).toBe(false);
    }
    const { call } = boot('sample');
    expect((await call<ProjectSnapshot>('project_open', { path: SAMPLE_ROOT })).project.plotlines.map((p) => p.id)).toEqual(['main', 'kai-letters']);
  });

  it('plot: logline, synopsis, three plotlines, save-the-cat and the Chapter 3 placeholder under Part Two', async () => {
    const { b, call } = boot('plot');
    const snap = await call<ProjectSnapshot>('project_open', { path: SAMPLE_ROOT });
    const p = snap.project;
    expect(p.logline).toBe(PLOT_LOGLINE);
    expect(p.synopsis).toMatch(/Mara comes home/);
    expect(p.plotlines.map((x) => x.id)).toEqual(['main', 'kai-letters', 'harbour']);
    expect(p.plot.structure?.template).toBe('save-the-cat');
    expect(p.plot.structure?.beats).toHaveLength(15);
    const part2 = find(snap.tree.manuscript, (n) => n.title === 'Part Two: Undertow')!;
    expect(p.plot.columns).toEqual([{ id: PLOT_PLACEHOLDER, title: 'Chapter 3', parent: part2.id, after: null }]);
    expect(p.fields[p.fields.length - 1]).toMatchObject({ key: 'beat', type: 'choice' });
    expect(yamlOf(b)).toContain(`plot:\n  structure: save-the-cat\n  columns:\n    - { id: ph3chapr, title: Chapter 3, parent: ${part2.id} }\n`);
    expect(yamlOf(b)).toMatch(/^plotlines:\n  - \{ id: main, name: Main plot \}\n  - \{ id: kai-letters, name: "Kai's letters" \}\n  - \{ id: harbour, name: The harbour \}\n/m);
  });

  it('plot: the scenes carry the plan (the oracle of plot.spec.ts, from the tree)', async () => {
    const { call } = boot('plot');
    const snap = await call<ProjectSnapshot>('project_open', { path: SAMPLE_ROOT });
    const n = (title: string) => find(snap.tree.manuscript, (x) => x.title === title)!;
    expect(n('Part One: Low Tide').synopsis).toBe(PLOT_PART_ONE_SYNOPSIS);
    expect(n('Chapter 1: The Last Ferry').synopsis).toBe(PLOT_CHAPTER_ONE_SYNOPSIS);
    expect(n('Platform at Dusk').meta).toMatchObject({ plotlines: ['main'], story_sort: PLOT_STORY.platform, beat: 'opening-image' });
    expect(n('Toko Alat Tulis Kisaragi').meta.plotlines).toEqual(['main', 'harbour']);
    expect(n('Lanterns on the Water').meta).toMatchObject({ plotlines: ['main'], story_sort: PLOT_STORY.lanterns, beat: 'catalyst', story_date: '1989-08-14' });
    expect(n('Cap Pos').meta).toMatchObject({ plotlines: ['kai-letters'], story_sort: PLOT_STORY.capPos, beat: 'midpoint' });
    expect(n('Kai Returns').meta).toMatchObject({ story_sort: PLOT_STORY.kai, beat: 'break-into-three' });
    expect(n('Kai Returns').meta.plotlines).toBeUndefined();
    const stub = n(PLOT_STUB);
    expect(stub).toMatchObject({ status: 'idea', counts: { words: 0, chars: 0 }, meta: { plotlines: ['kai-letters'] } });
    const bab2 = n('Bab 2: Surat Garam');
    expect(bab2.children.map((c) => c.title)).toEqual(['Cap Pos', 'Kai Returns', PLOT_STUB]);
    expect(PLOT_STORY.platform).toBe('1989-08-14T18');
  });

  it('plot-series: three plotlines by i mod 3, a story key on every other scene, 15 beats, three placeholders at the end', async () => {
    const { call } = boot('plot-series');
    const snap = await call<ProjectSnapshot>('project_open', { path: SAMPLE_ROOT });
    const p = snap.project;
    expect(p.plotlines.map((x) => x.id)).toEqual(['main', 'kai-letters', 'harbour']);
    expect(p.logline).toBe(PLOT_LOGLINE);
    const scenes: BinderNode[] = [];
    const walk = (n: BinderNode) => (n.kind === 'doc' ? scenes.push(n) : n.children.forEach(walk));
    const part = find(snap.tree.manuscript, (n) => n.title.startsWith('Part Four'))!;
    walk(part);
    expect(scenes.length).toBeGreaterThan(1900);
    expect(scenes.filter((s) => typeof s.meta.beat === 'string')).toHaveLength(15);
    expect(new Set(scenes.map((s) => s.meta.beat).filter(Boolean)).size).toBe(15);
    expect(scenes.filter((s) => s.meta.story_sort).length).toBeGreaterThan(900);
    expect(scenes.some((s) => (s.meta.plotlines as string[]).length === 2)).toBe(true);
    expect(p.plot.columns.map((c) => c.id)).toEqual(['phserie1', 'phserie2', 'phserie3']);
    expect(p.plot.columns.every((c) => c.parent === part.id)).toBe(true);
    expect(part.children.every((c) => c.synopsis)).toBe(true);
  });
});

describe('mock plot: story keys sort numerically (S2 before S10) through an external edit', () => {
  it('an external meta edit keeps the key as written', async () => {
    const { b, call } = boot('plot');
    await call('project_open', { path: SAMPLE_ROOT });
    b.externalMetaEdit(b.findId(PLOT_STUB)!, { meta: { story_sort: 'S10' } });
    b.externalMetaEdit(b.findId('Kai Returns')!, { meta: { story_sort: 'S2' } });
    const tree = await call<BinderTree>('binder_tree');
    const keys = ['Letters in the Tide', 'Kai Returns'].map((t) => find(tree.manuscript, (n) => n.title === t)!.meta.story_sort);
    expect(keys).toEqual(['S10', 'S2']);
  });
});

describe('mock plot: node_create takes a patch in the same call', () => {
  it('a patch on the sample seed: the new scene is in the tree with it, one call', async () => {
    const { b, call } = boot('sample');
    await call('project_open', { path: SAMPLE_ROOT });
    const ch = b.findId('Bab 2: Surat Garam')!;
    const { id, tree } = await call<CreatedNode>('node_create', { parent: ch, kind: 'doc', title: 'Stub', index: null, meta: { status: 'idea', meta: { plotlines: ['main'] } } });
    const n = find(tree.manuscript, (x) => x.id === id)!;
    expect(n).toMatchObject({ status: 'idea', meta: { plotlines: ['main'] } });
  });
});
