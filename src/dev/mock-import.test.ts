import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';

import contract from '../../src-tauri/tests/fixtures/contract/import.json';
import type { BinderTree } from '../lib/ipc/types/BinderTree';
import type { ImportProgress } from '../lib/ipc/types/ImportProgress';
import type { ImportResult } from '../lib/ipc/types/ImportResult';
import type { ProjectSnapshot } from '../lib/ipc/types/ProjectSnapshot';
import type { RecentProject } from '../lib/ipc/types/RecentProject';
import { IMPORT_PROGRESS } from '../lib/ipc/types/events';
import { MockBackend, SAMPLE_ROOT } from './mock-backend';
import { assertOutline, FEATURE_NAMES, MOCK_MD_SOURCE, MOCK_SCRIV_SOURCE, outlineNodes, outlineProblems, type ImportContract } from './mock-import';
import en from '../lib/i18n/en.json';
import idJson from '../lib/i18n/id.json';
import { refsOf, sniff, decodeBase64 } from './mock-assets';

const outlines = contract as unknown as ImportContract;

function setup() {
  const events: [string, unknown][] = [];
  const b = new MockBackend((e, p) => events.push([e, p]), { seed: 'sample', tzOffsetMin: 420 }, { imports: outlines });
  const call = <T>(cmd: string, args: Record<string, unknown> = {}) => b.handle(cmd, args) as Promise<T>;
  const run = (kind: 'scrivener' | 'markdown', source: string, dest: string, lang = 'en') => call<ImportResult>('import_project', { kind, source, dest, lang });
  return { b, call, run, events };
}

const progress = (events: [string, unknown][]) => events.filter(([e]) => e === IMPORT_PROGRESS).map(([, p]) => p as ImportProgress);

describe('mock import: the Scrivener fixture', () => {
  it('builds the outline of import.json', async () => {
    const { run } = setup();
    const r = await run('scrivener', MOCK_SCRIV_SOURCE, '/mock/new/Bintang');
    assertOutline(r.snapshot.tree, outlines.scrivener);
    expect(r.snapshot.project.title).toBe('Bintang');
    expect(r.snapshot.project.root).toBe('/mock/new/Bintang');
  });

  it('reports the counts and one issue per issue kind of import.json', async () => {
    const { run } = setup();
    const { report } = (await run('scrivener', MOCK_SCRIV_SOURCE, '/mock/new/Bintang')) as ImportResult;
    const want = outlines.scrivener.report;
    expect(report).toMatchObject({ kind: 'scrivener', source: MOCK_SCRIV_SOURCE, title: 'Bintang', docs: want.docs, folders: want.folders, images: want.images, trashed: want.trashed, research_files: want.research_files, saved_to: '.kalem/import-report.md' });
    expect([...new Set(report.issues.map((i) => i.kind))].sort()).toEqual(want.issue_kinds);
    expect(report.issues).toEqual(want.issues);
  });

  it('puts the kalem.yaml labels and statuses of import.json in order', async () => {
    const { run } = setup();
    const r = await run('scrivener', MOCK_SCRIV_SOURCE, '/mock/new/Bintang');
    expect(r.snapshot.project.labels.map((l) => l.id)).toEqual(outlines.scrivener.labels);
    expect(r.snapshot.project.statuses.map((l) => l.id)).toEqual(outlines.scrivener.statuses);
  });

  it("the saved report is Rust's text, line for line (the insta snapshots of core/tests/import.rs)", async () => {
    const snapReport = (name: string) => {
      const snap = readFileSync(`crates/kalem-core/src/tests/snapshots/kalem_core__tests__import__${name}.snap`, 'utf8')
      const at = snap.indexOf('==== .kalem/import-report.md\n');
      expect(at, `${name}: the report in the snapshot`).toBeGreaterThan(0);
      const body = snap.slice(at + '==== .kalem/import-report.md\n'.length);
      return body.slice(0, body.indexOf('\n==== ')).trimEnd();
    };
    const sc = setup();
    await sc.run('scrivener', MOCK_SCRIV_SOURCE, '/mock/new/Bintang', 'en');
    expect(sc.b.disk()['.kalem/import-report.md'].replace(MOCK_SCRIV_SOURCE, '<source>').trimEnd()).toBe(snapReport('import_scrivener'));
    const md = setup();
    await md.run('markdown', MOCK_MD_SOURCE, '/mock/new/Hujan', 'id');
    expect(md.b.disk()['.kalem/import-report.md'].replace(MOCK_MD_SOURCE, '<source>').trimEnd()).toBe(snapReport('import_markdown'));
  });

  it('writes .kalem/import-report.md on the disk, in the UI language', async () => {
    const en = setup();
    await en.run('scrivener', MOCK_SCRIV_SOURCE, '/mock/new/Bintang', 'en');
    expect(en.b.disk()['.kalem/import-report.md']).toContain('Import report');
    const id = setup();
    await id.run('scrivener', MOCK_SCRIV_SOURCE, '/mock/new/Bintang', 'id');
    expect(id.b.disk()['.kalem/import-report.md']).toContain('Laporan impor');
    expect(id.b.disk()['.kalem/import-report.md']).not.toContain('Import report');
  });

  it('fills every body_contains snippet, the image path with a real asset at the right depth', async () => {
    const { run, b } = setup();
    const r = await run('scrivener', MOCK_SCRIV_SOURCE, '/mock/new/Bintang');
    const node = r.snapshot.tree.manuscript.children[0].children[0].children[0];
    expect(node.title).toBe('Platform');
    const body = b.open!.nodes.get(node.id)!.body;
    const first = outlines.scrivener.manuscript[0].children![0].children![0];
    for (const s of first.body_contains!) expect(body).toContain(s.includes('_assets/') ? '![](../../../_assets/rain-' : s);
    const refs = refsOf(node.path, body);
    expect(refs).toHaveLength(1);
    const assets = b.assetList();
    expect(assets.map((a) => a.path)).toEqual(refs);
    expect(assets[0]).toMatchObject({ width: 1600, height: 900, refs: 1 });
    expect(sniff(decodeBase64(b.open!.assets![refs[0]].b64)!)).toMatchObject({ format: 'png' });
  });

  it('puts the trash nodes in the trash, remembering the manuscript root', async () => {
    const { run } = setup();
    const r = await run('scrivener', MOCK_SCRIV_SOURCE, '/mock/new/Bintang');
    expect(r.snapshot.tree.trash.map((t) => [t.title, t.trashed_from])).toEqual([['Old opening', r.snapshot.tree.manuscript.id]]);
  });
});

describe('mock import: the Markdown folder', () => {
  it('builds the outline, counts and issues of import.json', async () => {
    const { run, b } = setup();
    const r = await run('markdown', MOCK_MD_SOURCE, '/mock/new/Hujan');
    assertOutline(r.snapshot.tree, outlines.markdown);
    const want = outlines.markdown.report;
    expect(r.report).toMatchObject({ kind: 'markdown', docs: want.docs, folders: want.folders, images: want.images, trashed: 0 });
    expect([...new Set(r.report.issues.map((i) => i.kind))].sort()).toEqual(want.issue_kinds);
    expect(r.report.issues).toEqual(want.issues);
    expect(b.disk()['.kalem/import-report.md']).toBeDefined();
    const siang = r.snapshot.tree.manuscript.children[1].children[0];
    expect(b.open!.nodes.get(siang.id)!.body).toContain('![Hujan siang](../../_assets/rain-');
  });

  it('keeps the default labels and statuses (import.json lists none)', async () => {
    const { run } = setup();
    const r = await run('markdown', MOCK_MD_SOURCE, '/mock/new/Hujan');
    expect(r.snapshot.project.statuses.map((s) => s.id)).toContain('draft');
  });
});

describe('mock import: errors', () => {
  it('says not_found for an unknown source', async () => {
    const { run } = setup();
    await expect(run('scrivener', '/mock/sources/Nowhere.scriv', '/mock/new/X')).rejects.toMatchObject({ kind: 'not_found' });
  });

  it('says already_exists for a destination that holds a project', async () => {
    const { run } = setup();
    await expect(run('scrivener', MOCK_SCRIV_SOURCE, SAMPLE_ROOT)).rejects.toMatchObject({ kind: 'already_exists' });
  });

  it('says invalid for a destination inside the source, containing it, or relative', async () => {
    const { run } = setup();
    await expect(run('scrivener', MOCK_SCRIV_SOURCE, `${MOCK_SCRIV_SOURCE}/inside`)).rejects.toMatchObject({ kind: 'invalid' });
    await expect(run('scrivener', MOCK_SCRIV_SOURCE, '/mock/sources')).rejects.toMatchObject({ kind: 'invalid' });
    await expect(run('scrivener', MOCK_SCRIV_SOURCE, 'relative/Bintang')).rejects.toMatchObject({ kind: 'invalid' });
  });

  it('says invalid for a kind that does not fit the source', async () => {
    const { run } = setup();
    await expect(run('markdown', MOCK_SCRIV_SOURCE, '/mock/new/X')).rejects.toMatchObject({ kind: 'invalid' });
  });

  it('leaves the open project open and the recents alone when it fails', async () => {
    const { run, call } = setup();
    await call('project_open', { path: SAMPLE_ROOT });
    await expect(run('scrivener', '/mock/sources/Nowhere.scriv', '/mock/new/X')).rejects.toBeDefined();
    expect((await call<BinderTree>('binder_tree')).manuscript.children[0].title).toBe('Part One: Low Tide');
    expect((await call<RecentProject[]>('recent_projects')).map((r) => r.path)).toEqual([SAMPLE_ROOT]);
  });
});

describe('mock import: progress and the open project', () => {
  it('sends reading 0..N in order, one writing, one done, all with the same job and total', async () => {
    const { run, events } = setup();
    await run('scrivener', MOCK_SCRIV_SOURCE, '/mock/new/Bintang');
    const n = outlineNodes(outlines.scrivener);
    expect(n).toBe(outlines.scrivener.report.docs + outlines.scrivener.report.folders);
    const p = progress(events);
    expect(p.map((x) => `${x.stage}:${x.done}`)).toEqual([...Array.from({ length: n + 1 }, (_, i) => `reading:${i}`), `writing:${n}`, `done:${n}`]);
    expect(new Set(p.map((x) => x.job))).toEqual(new Set([1]));
    expect(new Set(p.map((x) => x.total))).toEqual(new Set([n]));
  });

  it('counts the job up per call', async () => {
    const { run, events } = setup();
    await run('scrivener', MOCK_SCRIV_SOURCE, '/mock/new/Bintang');
    await run('markdown', MOCK_MD_SOURCE, '/mock/new/Hujan');
    const jobs = [...new Set(progress(events).map((x) => x.job))];
    expect(jobs).toEqual([1, 2]);
  });

  it('closes the open project, opens the new one and lists it first in the recents', async () => {
    const { run, call, b } = setup();
    await call<ProjectSnapshot>('project_open', { path: SAMPLE_ROOT });
    await run('markdown', MOCK_MD_SOURCE, '/mock/new/Hujan');
    expect(b.open!.root).toBe('/mock/new/Hujan');
    expect((await call<RecentProject[]>('recent_projects')).map((r) => r.path)).toEqual(['/mock/new/Hujan', SAMPLE_ROOT]);
    assertOutline(await call<BinderTree>('binder_tree'), outlines.markdown);
  });

  it('records every call for imported()', async () => {
    const { run, b } = setup();
    await run('scrivener', MOCK_SCRIV_SOURCE, '/mock/new/Bintang', 'id');
    expect(b.imported()).toMatchObject([{ kind: 'scrivener', source: MOCK_SCRIV_SOURCE, dest: '/mock/new/Bintang', lang: 'id' }]);
  });

  it('holds after "reading n" until released', async () => {
    const { run, b, events } = setup();
    b.holdImport(true, 1);
    let done = false;
    const p = run('scrivener', MOCK_SCRIV_SOURCE, '/mock/new/Bintang').then((r) => ((done = true), r));
    await new Promise((r) => setTimeout(r, 50));
    expect(done).toBe(false);
    expect(progress(events).map((x) => `${x.stage}:${x.done}`)).toEqual(['reading:0', 'reading:1']);
    b.holdImport(false);
    await p;
    expect(progress(events).at(-1)).toMatchObject({ stage: 'done' });
  });
});

describe('mock import: the outline checker', () => {
  it('names what differs', async () => {
    const { run } = setup();
    const r = await run('scrivener', MOCK_SCRIV_SOURCE, '/mock/new/Bintang');
    const tree = structuredClone(r.snapshot.tree);
    tree.manuscript.children[0].children[0].children[0].status = 'done';
    tree.trash = [];
    const problems = outlineProblems(tree, outlines.scrivener);
    expect(problems.some((p) => p.includes('status'))).toBe(true);
    expect(problems.some((p) => p.startsWith('trash'))).toBe(true);
    expect(() => assertOutline(tree, outlines.scrivener)).toThrow(/outline mismatch/);
  });
});

describe('import: the unsupported feature names (parity)', () => {
  const features = (contract as unknown as { features: { code: string; en: string; id: string }[] }).features;
  const i18n = (dict: Record<string, string>) =>
    Object.fromEntries(Object.entries(dict).filter(([k]) => k.startsWith('import.feature.')).map(([k, v]) => [k.slice('import.feature.'.length), v]));

  it('has fourteen features in the contract', () => {
    expect(features.map((f) => f.code)).toEqual([
      'custom_metadata',
      'custom_metadata_partial',
      'project_targets',
      'session_target_unit',
      'collections',
      'saved_search_collections',
      'snapshots',
      'bookmarks',
      'tables',
      'headers_footers',
      'text_boxes_or_objects',
      'underline_as_italic',
      'resolved_comments',
      'no_headings',
    ]);
  });

  it("the mock's FEATURE_NAMES are the contract's", () => {
    expect(FEATURE_NAMES).toEqual(Object.fromEntries(features.map((f) => [f.code, { en: f.en, id: f.id }])));
  });

  it('import.feature.<code> in en.json and id.json say the same, for exactly these codes', () => {
    expect(i18n(en as Record<string, string>)).toEqual(Object.fromEntries(features.map((f) => [f.code, f.en])));
    expect(i18n(idJson as Record<string, string>)).toEqual(Object.fromEntries(features.map((f) => [f.code, f.id])));
  });
});
