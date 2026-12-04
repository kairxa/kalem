import { describe, expect, it } from 'vitest';

import type { ReplaceResult } from '../lib/ipc/types/ReplaceResult';
import type { SearchQuery } from '../lib/ipc/types/SearchQuery';
import type { SearchResults } from '../lib/ipc/types/SearchResults';
import fixture from '../../src-tauri/tests/fixtures/contract/search.json';
import { MockBackend, SAMPLE_ROOT } from './mock-backend';
import { expand } from './mock-search';

const ROOT = '/home/writer/kalem-projects/Search fixture';

async function project() {
  const b = new MockBackend(() => {}, { seed: 'empty', tzOffsetMin: 420 });
  b.seedSearchFixture(fixture, ROOT);
  await b.handle('project_open', { path: ROOT });
  const call = <T>(cmd: string, args: Record<string, unknown> = {}) => b.handle(cmd, args) as Promise<T>;
  const doc = (id: string) => call<{ meta: { title: string; synopsis: string | null }; body: string }>('doc_read', { id });
  return { b, call, doc };
}

const strip = (r: SearchResults) => ({ ...r, docs: r.docs.map(({ path: _path, ...d }) => d) });

describe('mock search: contract cases (search.json › search)', () => {
  for (const c of fixture.search) {
    it(c.name, async () => {
      const { call } = await project();
      const r = await call<SearchResults>('search', { query: c.query });
      expect(strip(r)).toEqual(c.expect);
      const p = await call<SearchResults>('replace_preview', { query: c.query, replacement: 'X' });
      expect(p.total).toBe(r.total);
      for (const d of p.docs) for (const h of d.hits) expect(h.replacement).toBe('X');
    });
  }
});

describe('mock search: contract errors (search.json › errors)', () => {
  for (const c of fixture.errors) {
    it(c.name, async () => {
      const { call } = await project();
      await expect(call('search', { query: c.query })).rejects.toMatchObject({ kind: c.error });
      expect(typeof (await call('regex_check', { pattern: c.query.text }))).toBe('string');
    });
  }
  it('regex_check is null for a valid pattern and needs no project', async () => {
    const b = new MockBackend(() => {}, { seed: 'empty' });
    expect(await b.handle('regex_check', { pattern: 'tinta(-nya)?' })).toBeNull();
    expect(await b.handle('regex_check', { pattern: '(' })).toEqual(expect.any(String));
  });
});

describe('mock search: contract replaces (search.json › replace)', () => {
  for (const c of fixture.replace) {
    it(c.name, async () => {
      const { call, doc, b } = await project();
      const ids = fixture.docs.map((d) => d.id);
      const before = Object.fromEntries(await Promise.all(ids.map(async (id) => [id, await doc(id)] as const)));
      const diskBefore = b.disk();
      const r = await call<ReplaceResult>('replace_apply', { query: c.query, replacement: c.replacement, hits: c.hits });
      expect(r.replaced).toBe(c.expect.replaced);
      expect(r.skipped).toBe(c.expect.skipped);
      const want = c.expect.docs as unknown as Record<string, { title: string; synopsis: string | null; body: string }>;
      for (const id of ids) {
        const now = await doc(id);
        if (want[id]) {
          expect({ title: now.meta.title, synopsis: now.meta.synopsis, body: now.body }).toEqual(want[id]);
        } else expect(now).toEqual(before[id]);
      }
      expect(Object.keys(b.disk()).filter((k) => k.endsWith('.md')).sort()).toEqual(
        Object.keys(diskBefore).filter((k) => k.endsWith('.md')).sort(),
      );
      const bodyChanged = ids.filter((id) => want[id] && want[id].body !== before[id].body);
      expect(r.changed.map((c) => c.id).sort()).toEqual(bodyChanged.sort());
    });
  }

  it('a title or synopsis replace changes exactly that frontmatter line', async () => {
    const { call, b } = await project();
    const file = () => Object.entries(b.disk()).find(([k]) => k.endsWith('Platform at Dusk.md'))![1];
    const before = file().split('\n');
    const q: SearchQuery = { text: 'last', regex: false, case: false, whole_word: true, fields: ['synopsis'], scope: { kind: 'manuscript' } };
    await call('replace_apply', { query: q, replacement: 'final', hits: null });
    const after = file().split('\n');
    const changed = after.filter((l, i) => l !== before[i]);
    expect(changed).toEqual(['synopsis: "Mara waits for the final ferry."']);
  });

  it('nothing to replace: no writes, no checkpoint, no version', async () => {
    const { call, b } = await project();
    const disk = b.disk();
    const q: SearchQuery = { text: 'zebra', regex: false, case: false, whole_word: false, fields: [], scope: { kind: 'manuscript' } };
    const r = await call<ReplaceResult>('replace_apply', { query: q, replacement: 'x', hits: null });
    expect(r).toMatchObject({ replaced: 0, checkpoint: null, version: null, changed: [] });
    expect(b.disk()).toEqual(disk);
  });

  it('unknown scope ids are not_found; the sample works too', async () => {
    const { call } = await project();
    const q = (scope: SearchQuery['scope']): SearchQuery => ({ text: 'a', regex: false, case: false, whole_word: false, fields: [], scope });
    await expect(call('search', { query: q({ kind: 'folders', ids: ['nope'] }) })).rejects.toMatchObject({ kind: 'not_found' });
    await expect(call('search', { query: q({ kind: 'collection', id: 'nope' }) })).rejects.toMatchObject({ kind: 'not_found' });
    const s = new MockBackend(() => {}, { tzOffsetMin: 420 });
    await s.handle('project_open', { path: SAMPLE_ROOT });
    const r = (await s.handle('search', { query: q({ kind: 'manuscript' }) })) as SearchResults;
    expect(r.total).toBeGreaterThan(50);
  });

  it('caps at 1000 hits', async () => {
    const { call } = await project();
    const q: SearchQuery = { text: '.', regex: true, case: false, whole_word: false, fields: [], scope: { kind: 'manuscript' } };
    const r = await call<SearchResults>('search', { query: q });
    expect(r.total).toBeLessThan(1000);
    const big = new MockBackend(() => {}, { seed: 'perf', tzOffsetMin: 420 });
    await big.handle('project_open', { path: SAMPLE_ROOT });
    const all = (await big.handle('search', { query: q })) as SearchResults;
    expect(all.total).toBe(1000);
    expect(all.truncated).toBe(true);
  });
});

describe('mock search: Captures::expand', () => {
  const m = /(?<w>t)(i)nta/u.exec('tinta')!;
  it.each([
    ['$1', 't'],
    ['${1}x', 'tx'],
    ['$w$2', 'ti'],
    ['${w}!', 't!'],
    ['$1a', ''],
    ['$$1', '$1'],
    ['$', '$'],
    ['a$-b', 'a$-b'],
    ['$9', ''],
    ['${nope', '${nope'],
  ])('%s → %s', (rep, out) => expect(expand(m, rep)).toBe(out));
});
