import { describe, expect, it, vi } from 'vitest';

import table from '../../src-tauri/tests/fixtures/contract/research.json';
import type { BinderNode } from '../lib/ipc/types/BinderNode';
import type { DocRead } from '../lib/ipc/types/DocRead';
import type { ProjectSnapshot } from '../lib/ipc/types/ProjectSnapshot';
import type { ResearchAdded } from '../lib/ipc/types/ResearchAdded';
import type { ResearchCreated } from '../lib/ipc/types/ResearchCreated';
import type { ResearchListing } from '../lib/ipc/types/ResearchListing';
import type { ResearchRemoved } from '../lib/ipc/types/ResearchRemoved';
import type { SearchResults } from '../lib/ipc/types/SearchResults';
import type { SessionStatus } from '../lib/ipc/types/SessionStatus';
import { EXTERNAL_CHANGE, RESEARCH_CHANGED } from '../lib/ipc/types/events';
import { MOCK_IMAGES } from './mock-images';
import { MockBackend, SAMPLE_ROOT, stemFromTitle, type SeedName } from './mock-backend';
import { decodeBase64, encodeBase64 } from './mock-assets';
import { FERRY_PDF } from './mock-research-files';
import { compareItems, kindOfPath, researchName } from './mock-research';
import { MOCK_RESOURCES } from './mock-resources';

interface Table {
  kinds: { path: string; kind: string }[];
  order: { titles: string[]; want: string[] };
  names: { source: string; existing: string[]; want: string }[];
  refusals: { name: string; bytes: string; want: string }[];
  import_refusals: { name: string; size?: number; path_kind?: 'missing' | 'folder'; want: string }[];
}
const t = table as unknown as Table;

function setup(seed: SeedName = 'research', historyLocation?: 'broken') {
  const events: [string, unknown][] = [];
  const b = new MockBackend((e, p) => events.push([e, p]), { seed, tzOffsetMin: 420, ...(historyLocation ? { historyLocation } : {}) }, { resources: MOCK_RESOURCES });
  const call = <T>(cmd: string, args: Record<string, unknown> = {}) => b.handle(cmd, args) as Promise<T>;
  return { b, call, events };
}
async function opened(seed: SeedName = 'research', historyLocation?: 'broken') {
  const s = setup(seed, historyLocation);
  const snap = await s.call<ProjectSnapshot>('project_open', { path: SAMPLE_ROOT });
  s.events.length = 0;
  return { ...s, snap };
}
const b64 = (s: string) => encodeBase64(new TextEncoder().encode(s));
const list = (call: ReturnType<typeof setup>['call']) => call<ResearchListing>('research_list');
const PNG = MOCK_IMAGES.small.b64;
const find = (n: BinderNode, title: string): BinderNode | undefined => (n.title === title ? n : n.children.map((c) => find(c, title)).find(Boolean));

describe('mock research: the shared table', () => {
  it.each(t.kinds.map((k) => [k.path, k] as const))('kind of %s', (_p, k) => {
    expect(kindOfPath(k.path)).toBe(k.kind);
  });

  it('orders titles naturally, without case or accents, then by path', () => {
    const got = t.order.titles.map((title) => ({ title, path: `research/${title}.md` })).sort(compareItems).map((x) => x.title);
    expect(got).toEqual(t.order.want);
  });

  it.each(t.names.map((n) => [`${n.source} with [${n.existing.join(', ')}]`, n] as const))('names %s', (_n, c) => {
    expect(researchName(c.source, c.existing, stemFromTitle)).toBe(c.want);
  });

  it.each(t.refusals.map((r) => [r.name, r] as const))('refuses %s as %s', async (_n, r) => {
    const { call } = await opened('mockup');
    const out = await call<ResearchAdded>('research_add', { name: r.name, data: r.bytes });
    expect(out.added).toEqual([]);
    expect(out.skipped).toEqual([{ name: r.name, reason: r.want }]);
    expect((await list(call)).items).toEqual([]);
  });
});

describe('mock research: import refusals (research.json › import_refusals)', () => {
  it.each(t.import_refusals.map((r) => [`${r.name} → ${r.want}`, r] as const))('%s', async (_n, r) => {
    const { call, b } = await opened('mockup');
    const path = `/host/${r.name}`;
    if (r.path_kind === 'folder') b.hostResearchFile(path, { dir: true });
    else if (r.path_kind !== 'missing') b.hostResearchFile(path, { bytes: r.size });
    const out = await call<ResearchAdded>('research_import', { paths: [path] });
    expect(out.skipped).toEqual([{ name: r.name, reason: r.want }]);
    expect(out.added).toEqual([]);
    expect(out.listing.items).toEqual([]);
  });

  it('covers every ResearchRefusal between the tables', () => {
    const wants = new Set([...t.refusals.map((r) => r.want), ...t.import_refusals.map((r) => r.want)]);
    expect([...wants].sort()).toEqual(['empty', 'folder', 'not_found', 'too_large', 'unreadable', 'unsupported']);
  });
});

describe('mock research: the listing', () => {
  it('seed mockup has no research folder', async () => {
    const { call, b } = await opened('mockup');
    expect((await list(call)).items).toEqual([]);
    expect(Object.keys(b.disk()).filter((k) => k.startsWith('research/'))).toEqual([]);
  });

  it('seed research lists the five files in title order with their kinds', async () => {
    const { call } = await opened();
    const items = (await list(call)).items;
    expect(items.map((i) => [i.title, i.kind, i.path])).toEqual([
      ['Ferry timetable 1989', 'pdf', 'research/Ferry timetable 1989.pdf'],
      ['Interview', 'other', 'research/Interview.docx'],
      ['Lantern festival notes', 'note', 'research/Lantern festival notes.md'],
      ['Shiomi map', 'image', 'research/Shiomi map.png'],
      ['Tōrō nagashi: floating lanterns', 'note', 'research/Toro nagashi.md'],
    ]);
    expect(items.find((i) => i.kind === 'pdf')!.bytes).toBe(decodeBase64(FERRY_PDF)!.length);
  });

  it('the clip note carries its source and fetch time, and its picture is in _assets', async () => {
    const { call, b } = await opened();
    const clip = (await list(call)).items.find((i) => i.title.startsWith('Tōrō'))!;
    expect(clip).toMatchObject({ source: 'https://example.org/obon/toro-nagashi', fetched: '2026-10-20T19:04:00+07:00', large: false });
    const text = b.disk()['research/Toro nagashi.md'];
    expect(text).toMatch(/^---\nid: rclipoba\ntitle: "?Tōrō nagashi: floating lanterns"?\nsource: https:\/\/example\.org\/obon\/toro-nagashi\nfetched: 2026-10-20T19:04:00\+07:00\n---\n/);
    const picture = /!\[Lanterns at dusk\]\(\.\.\/(_assets\/toro-[0-9a-f]{12}\.png)\)/.exec(text)![1];
    expect(b.assetList().map((a) => a.path)).toContain(picture);
  });

  it('seed revised has the same research folder', async () => {
    const { call } = await opened('revised');
    expect((await list(call)).items).toHaveLength(5);
  });

  it('mock.disk() shows the notes, not the binary files', async () => {
    const { b } = await opened();
    const keys = Object.keys(b.disk()).filter((k) => k.startsWith('research/')).sort();
    expect(keys).toEqual(['research/Lantern festival notes.md', 'research/Toro nagashi.md']);
  });
});

describe('mock research: notes are docs that stay out of everything else', () => {
  it('read, write, rename by id; trash and move are invalid', async () => {
    const { call, b } = await opened();
    const note = (await list(call)).items.find((i) => i.title === 'Lantern festival notes')!;
    const read = await call<DocRead>('doc_read', { id: note.id! });
    expect(read.body).toContain('three nights');
    expect(read.meta.title).toBe('Lantern festival notes');
    const w = await call<{ kind: string }>('doc_write', { id: note.id!, body: 'Rewritten.\n', baseHash: read.hash });
    expect(w.kind).toBe('written');
    expect(b.disk()['research/Lantern festival notes.md']).toMatch(/\n---\nRewritten\.\n$/);
    await call('node_rename', { id: note.id!, title: 'Festival notes' });
    expect((await list(call)).items.find((i) => i.id === note.id)!.title).toBe('Festival notes');
    expect(b.disk()['research/Lantern festival notes.md']).toContain('title: Festival notes');
    await expect(call('node_trash', { id: note.id! })).rejects.toMatchObject({ kind: 'invalid' });
    await expect(call('node_move', { id: note.id!, parent: b.rootId, index: 0 })).rejects.toMatchObject({ kind: 'invalid' });
    await expect(call('node_restore', { id: note.id! })).rejects.toMatchObject({ kind: 'invalid' });
  });

  it('adds nothing to the project counts, session status, search or the binder', async () => {
    const { call, snap } = await opened();
    const before = await call<SessionStatus>('session_status', { mode: 'app_opened' });
    const note = (await list(call)).items.find((i) => i.title === 'Lantern festival notes')!;
    const read = await call<DocRead>('doc_read', { id: note.id! });
    await call('doc_write', { id: note.id!, body: 'Zorbaflux words that exist only in a research note and nowhere else.\n', baseHash: read.hash });
    const after = await call<SessionStatus>('session_status', { mode: 'app_opened' });
    expect(after.project).toEqual(before.project);
    expect(after.session).toEqual(before.session);
    const hits = await call<SearchResults>('search', { query: { text: 'Zorbaflux', regex: false, case: false, whole_word: false, fields: [], scope: { kind: 'manuscript' } } });
    expect(hits.total).toBe(0);
    const scene = find(snap.tree.manuscript, 'Platform at Dusk')!.id;
    const sr = await call<DocRead>('doc_read', { id: scene });
    await call('doc_write', { id: scene, body: `${sr.body}Zorbaflux.\n`, baseHash: sr.hash });
    const found = await call<SearchResults>('search', { query: { text: 'Zorbaflux', regex: false, case: false, whole_word: false, fields: [], scope: { kind: 'manuscript' } } });
    expect(found.total).toBe(1);
    const tree = JSON.stringify(await call('binder_tree'));
    expect(tree).not.toContain(note.id!);
    expect(JSON.stringify(snap.tree)).not.toContain('Lantern festival');
  });

  it('is left out of mentions and Compile', async () => {
    const { call, b } = await opened();
    const note = (await list(call)).items.find((i) => i.title === 'Lantern festival notes')!;
    const read = await call<DocRead>('doc_read', { id: note.id! });
    await call('doc_write', { id: note.id!, body: 'Mara and Kai met on the pier.\n', baseHash: read.hash });
    const mara = b.codexList().find((e) => e.title === 'Mara Kisaragi')!;
    const mentions = await call<{ doc: string }[]>('mentions', { entryId: mara.id });
    expect(mentions.map((m) => m.doc)).not.toContain(note.id);
    expect(b.compileWalk({ kind: 'manuscript' } as never).docs).not.toContain(note.id);
  });

  it('is in History (a checkpoint holds the text)', async () => {
    const { call, b } = await opened();
    const note = (await list(call)).items.find((i) => i.title === 'Lantern festival notes')!;
    const read = await call<DocRead>('doc_read', { id: note.id!, });
    await call('doc_write', { id: note.id!, body: 'Changed.\n', baseHash: read.hash });
    const v = await call<{ id: string }>('history_checkpoint', { reason: 'manual' });
    expect(v.id).toBeTruthy();
    expect(b.historyRaw().at(-1)!.reason).toBe('manual');
    const versions = await call<unknown[]>('history_list', { id: note.id! });
    expect(versions.length).toBeGreaterThan(0);
  });
});

describe('mock research: adding', () => {
  it('copies a PDF and a PNG byte for byte under their §4 names', async () => {
    const { call, b } = await opened('mockup');
    b.hostResearchFile('/home/w/Ferry: 1989?.PDF', { b64: FERRY_PDF });
    b.hostResearchFile('/home/w/Map.PNG', { b64: PNG });
    const out = await call<ResearchAdded>('research_import', { paths: ['/home/w/Ferry: 1989?.PDF', '/home/w/Map.PNG'] });
    expect(out.added.map((i) => i.path)).toEqual(['research/Ferry 1989.pdf', 'research/Map.png']);
    expect(out.skipped).toEqual([]);
    expect(out.listing.items).toHaveLength(2);
    expect(b.researchData('research/Ferry 1989.pdf')).toEqual({ mime: 'application/pdf', b64: FERRY_PDF });
    expect(b.researchData('research/Map.png')!.b64).toBe(PNG);
  });

  it('takes a JPEG, a WebP and a GIF by their magic bytes', async () => {
    const { call } = await opened('mockup');
    const gif = encodeBase64(new Uint8Array([...'GIF89a'].map((c) => c.charCodeAt(0)).concat([1, 0, 1, 0])));
    const out = await call<ResearchAdded>('research_add', { name: 'a.gif', data: gif });
    expect(out.added[0]).toMatchObject({ kind: 'image', path: 'research/a.gif' });
    expect((await call<ResearchAdded>('research_add', { name: 'b.jpg', data: MOCK_IMAGES.photo.b64 })).added[0].path).toBe('research/b.jpg');
    expect((await call<ResearchAdded>('research_add', { name: 'c.webp', data: MOCK_IMAGES.tiny.b64 })).added[0].path).toBe('research/c.webp');
  });

  it('the same bytes again are that item, nothing new', async () => {
    const { call } = await opened('mockup');
    const first = await call<ResearchAdded>('research_add', { name: 'one.png', data: PNG });
    const again = await call<ResearchAdded>('research_add', { name: 'two.png', data: PNG });
    expect(again.added[0].path).toBe(first.added[0].path);
    expect(again.listing.items).toHaveLength(1);
  });

  it('a clash gets -2 and -3', async () => {
    const { call } = await opened('mockup');
    const png = (extra: number) => encodeBase64(new Uint8Array([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0, 0, 0, 13, 0x49, 0x48, 0x44, 0x52, 0, 0, 0, 1, 0, 0, 0, 1, extra]));
    const paths = [];
    for (let i = 0; i < 3; i++) paths.push((await call<ResearchAdded>('research_add', { name: 'map.png', data: png(i) })).added[0].path);
    expect(paths).toEqual(['research/map.png', 'research/map-2.png', 'research/map-3.png']);
  });

  it('a .md with frontmatter keeps it and gets an id; a .txt becomes a note with id and title', async () => {
    const { call, b } = await opened('mockup');
    const md = await call<ResearchAdded>('research_add', { name: 'Field notes.md', data: b64('---\ntitle: Field notes\ntags: [a]\n---\nHello.\n') });
    expect(md.added[0]).toMatchObject({ kind: 'note', title: 'Field notes' });
    expect(md.added[0].id).toMatch(/^[a-z0-9]{8}$/);
    expect(b.disk()['research/Field notes.md']).toBe(`---\nid: ${md.added[0].id}\ntitle: Field notes\ntags: [a]\n---\nHello.\n`);
    const txt = await call<ResearchAdded>('research_add', { name: 'plain notes.txt', data: b64('\ufeffLine one\r\nLine two\r\n') });
    expect(txt.added[0].path).toBe('research/plain notes.md');
    expect(b.disk()['research/plain notes.md']).toBe(`---\r\nid: ${txt.added[0].id}\r\ntitle: plain notes\r\n---\r\nLine one\r\nLine two\r\n`);
  });

  it.each([
    ['report.docx', 'UEsDBA==', 'unsupported'],
    ['pic.svg', b64('<svg xmlns="http://www.w3.org/2000/svg"/>'), 'unsupported'],
    ['photo.heic', 'AAAA', 'unsupported'],
    ['tool.exe', 'TVo=', 'unsupported'],
    ['fake.png', b64('not a png'), 'unreadable'],
    ['fake.pdf', b64('not a pdf'), 'unreadable'],
    ['bad.md', 'gP8=', 'unreadable'],
  ])('refuses %s as %s', async (name, data, reason) => {
    const { call } = await opened('mockup');
    const out = await call<ResearchAdded>('research_add', { name, data });
    expect(out.skipped).toEqual([{ name, reason }]);
  });

  it('research_add with broken base64 is invalid; more than 50 paths is invalid', async () => {
    const { call } = await opened('mockup');
    await expect(call('research_add', { name: 'a.png', data: '!!!' })).rejects.toMatchObject({ kind: 'invalid' });
    await expect(call('research_import', { paths: Array.from({ length: 51 }, (_, i) => `/x/${i}.png`) })).rejects.toMatchObject({ kind: 'invalid' });
  });

  it('import skips a folder, a missing path, an empty file and one over 100 MB (never read), keeping order', async () => {
    const { call, b } = await opened('mockup');
    b.hostResearchFile('/h/dir', { dir: true });
    b.hostResearchFile('/h/empty.pdf', { b64: '' });
    b.hostResearchFile('/h/huge.pdf', { bytes: 100 * 1024 * 1024 + 1 });
    b.hostResearchFile('/h/ok.png', { b64: PNG });
    const out = await call<ResearchAdded>('research_import', { paths: ['/h/dir', '/h/gone.png', '/h/empty.pdf', '/h/huge.pdf', '/h/ok.png'] });
    expect(out.skipped).toEqual([
      { name: 'dir', reason: 'folder' },
      { name: 'gone.png', reason: 'not_found' },
      { name: 'empty.pdf', reason: 'empty' },
      { name: 'huge.pdf', reason: 'too_large' },
    ]);
    expect(out.added.map((i) => i.path)).toEqual(['research/ok.png']);
  });

  it('a file over 20 MB is added and listed large', async () => {
    const { call, b } = await opened('mockup');
    b.hostResearchFile('/h/scan.pdf', { bytes: 21 * 1024 * 1024 });
    const out = await call<ResearchAdded>('research_import', { paths: ['/h/scan.pdf'] });
    expect(out.added[0]).toMatchObject({ large: true, bytes: 21 * 1024 * 1024 });
  });

  it('an empty import does nothing', async () => {
    const { call } = await opened('mockup');
    expect(await call<ResearchAdded>('research_import', { paths: [] })).toMatchObject({ added: [], skipped: [], listing: { items: [] } });
  });

  it('research_note_create writes id and title with an empty body; a blank title is invalid; forbidden characters become a valid name', async () => {
    const { call, b } = await opened('mockup');
    await expect(call('research_note_create', { title: '   ' })).rejects.toMatchObject({ kind: 'invalid' });
    const c = await call<ResearchCreated>('research_note_create', { title: 'What: is *this*?' });
    expect(c.listing.items[0]).toMatchObject({ id: c.id, kind: 'note', title: 'What: is *this*?', path: 'research/What is this.md' });
    expect(b.disk()['research/What is this.md']).toBe(`---\nid: ${c.id}\ntitle: "What: is *this*?"\n---\n`);
    const d = await call<ResearchCreated>('research_note_create', { title: 'What: is *this*?' });
    expect(d.listing.items.map((i) => i.path)).toContain('research/What is this-2.md');
  });
});

describe('mock research: removing', () => {
  it('takes a before_research_remove checkpoint that holds the file, then removes it', async () => {
    const { call, b } = await opened();
    const r = await call<ResearchRemoved>('research_remove', { path: 'research/Ferry timetable 1989.pdf' });
    expect(r.checkpoint).toMatchObject({ kind: 'checkpoint', reason: 'before_research_remove' });
    expect(r.listing.items.map((i) => i.title)).not.toContain('Ferry timetable 1989');
    expect(b.researchData('research/Ferry timetable 1989.pdf')).toBeNull();
    await call('history_restore', { id: null, version: r.checkpoint!.id });
    expect(b.researchData('research/Ferry timetable 1989.pdf')!.b64).toBe(FERRY_PDF);
  });

  it('a removed note leaves the store', async () => {
    const { call } = await opened();
    const note = (await list(call)).items.find((i) => i.title === 'Lantern festival notes')!;
    await call('research_remove', { path: note.path });
    await expect(call('doc_read', { id: note.id! })).rejects.toMatchObject({ kind: 'not_found' });
  });

  it('a file over 20 MB moves to .kalem/kept/<time>/research/<name> and is listed in kept', async () => {
    const { call, b } = await opened();
    b.hostResearchFile('/h/scan.pdf', { bytes: 21 * 1024 * 1024 });
    await call('research_import', { paths: ['/h/scan.pdf'] });
    const r = await call<ResearchRemoved>('research_remove', { path: 'research/scan.pdf' });
    expect(r.kept).toHaveLength(1);
    expect(r.kept[0]).toMatch(/^\.kalem\/kept\/\d{4}-\d\d-\d\d \d\d\.\d\d\.\d\d\/research\/scan\.pdf$/);
  });

  it('with history off the file is removed and the checkpoint is null', async () => {
    const { call } = await opened('research', 'broken');
    const r = await call<ResearchRemoved>('research_remove', { path: 'research/Shiomi map.png' });
    expect(r.checkpoint).toBeNull();
    expect(r.listing.items.map((i) => i.title)).not.toContain('Shiomi map');
  });

  it.each(['../x.pdf', 'manuscript/a.md', 'research/../kalem.yaml', '/research/a.pdf', 'research\\a.pdf', 'C:/research/a.pdf'])('refuses %s as invalid', async (path) => {
    const { call } = await opened();
    await expect(call('research_remove', { path })).rejects.toMatchObject({ kind: 'invalid' });
  });

  it('answers not_found for an unlisted path', async () => {
    const { call } = await opened();
    await expect(call('research_remove', { path: 'research/Nothing.pdf' })).rejects.toMatchObject({ kind: 'not_found' });
  });
});

describe('mock research: another program', () => {
  it('externalResearch adds a file and sends RESEARCH_CHANGED with the listing', async () => {
    const { b, events } = await opened();
    b.externalResearch('research/New.pdf', { b64: FERRY_PDF });
    const sent = events.filter(([e]) => e === RESEARCH_CHANGED);
    expect(sent).toHaveLength(1);
    expect((sent[0][1] as ResearchListing).items.map((i) => i.path)).toContain('research/New.pdf');
  });

  it('a changed note also sends EXTERNAL_CHANGE doc_modified; a removed one doc_removed', async () => {
    const { b, call, events } = await opened();
    const note = (await list(call)).items.find((i) => i.title === 'Lantern festival notes')!;
    b.externalResearch(note.path, { text: `---\nid: ${note.id}\ntitle: Lantern festival notes\n---\nEdited elsewhere.\n` });
    expect(events.some(([e, p]) => e === EXTERNAL_CHANGE && (p as { kind: string; id: string }).kind === 'doc_modified' && (p as { id: string }).id === note.id)).toBe(true);
    expect((await call<DocRead>('doc_read', { id: note.id! })).body).toBe('Edited elsewhere.\n');
    b.externalResearch(note.path, null);
    expect(events.some(([e, p]) => e === EXTERNAL_CHANGE && (p as { kind: string }).kind === 'doc_removed')).toBe(true);
    expect((await list(call)).items.map((i) => i.id)).not.toContain(note.id);
  });

  it('a stand-in of 21 MB is listed large', async () => {
    const { b, call } = await opened();
    b.externalResearch('research/big.pdf', { bytes: 21 * 1024 * 1024 });
    expect((await list(call)).items.find((i) => i.path === 'research/big.pdf')).toMatchObject({ large: true, kind: 'pdf' });
  });

  it('removing a file that is not there throws', async () => {
    const { b } = await opened();
    expect(() => b.externalResearch('research/none.pdf', null)).toThrow();
  });
});

describe('mock research: the project finds nothing in it', () => {
  it('the manuscript tree has no research node', async () => {
    const { snap } = await opened();
    expect(find(snap.tree.manuscript, 'Lantern festival notes')).toBeUndefined();
    expect(vi.isMockFunction(find)).toBe(false);
  });
});
