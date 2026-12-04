import { describe, expect, it } from 'vitest';

import contract from '../../src-tauri/tests/fixtures/contract/assets.json';
import { REFUSALS, assetFileName, resolveAsset, type RefusalCode } from '../lib/assets';
import type { AssetAdded } from '../lib/ipc/types/AssetAdded';
import type { AssetInfo } from '../lib/ipc/types/AssetInfo';
import type { ProjectSnapshot } from '../lib/ipc/types/ProjectSnapshot';
import { ASSETS_CHANGED } from '../lib/ipc/types/events';
import { ILLUSTRATED_CAPTION, LANTERNS_ASSET, MISSING_ASSET, MockBackend, SAMPLE_ROOT, type SeedName } from './mock-backend';
import { defaultPreset } from './mock-compile';
import { decodeBase64, encodeBase64, hash12, jpegSof, sniff } from './mock-assets';
import { MOCK_IMAGES, type MockImageKey } from './mock-images';

function setup(seed: SeedName = 'sample') {
  const events: [string, unknown][] = [];
  const b = new MockBackend((e, p) => events.push([e, p]), { seed, tzOffsetMin: 420 });
  const call = <T>(cmd: string, args: Record<string, unknown> = {}) => b.handle(cmd, args) as Promise<T>;
  return { b, call, events };
}

async function opened(seed: SeedName = 'sample') {
  const s = setup(seed);
  const snap = await s.call<ProjectSnapshot>('project_open', { path: SAMPLE_ROOT });
  s.events.length = 0;
  return { ...s, snap };
}

const img = (k: MockImageKey) => MOCK_IMAGES[k].b64;
const bytesOf = (k: MockImageKey) => decodeBase64(img(k))!;

describe('mock assets: the test images', () => {
  it.each(['lanterns', 'small', 'wide', 'tall', 'alpha', 'photo', 'tiny', 'plain'] as const)('%s: the header says the size and format the script wrote', (k) => {
    const s = sniff(bytesOf(k));
    expect(s).toMatchObject({ format: MOCK_IMAGES[k].format, width: MOCK_IMAGES[k].width, height: MOCK_IMAGES[k].height });
  });

  it.each(['drawing', 'notAnImage', 'empty', 'notes'] as const)('%s: is not a raster image', (k) => {
    expect(sniff(bytesOf(k))).toBeNull();
  });
});

describe('mock assets: asset_add', () => {
  it('names the file <slug>-<hash12>.<ext> and reports a kept PNG as it is', async () => {
    const { call, b } = await opened();
    const r = await call<AssetAdded>('asset_add', { name: 'Lantern Festival.PNG', data: img('lanterns') });
    const hash = hash12(bytesOf('lanterns'));
    expect(r.asset.path).toBe(`_assets/lantern-festival-${hash}.png`);
    expect(r.asset.path).toMatch(/^_assets\/[a-z0-9-]+-[0-9a-f]{12}\.(png|jpg|gif)$/);
    expect(r.asset.path).toBe(`_assets/${assetFileName('Lantern Festival.PNG', hash, 'png')}`);
    expect(r).toMatchObject({ deduped: false, converted: false, large: false });
    expect(r.asset).toMatchObject({ width: 1600, height: 900, format: 'png', refs: 0, bytes: bytesOf('lanterns').length });
    expect(b.assetList().map((a) => a.path)).toEqual([r.asset.path]);
  });

  it('gives the same bytes under another name the same file, deduped, writing nothing', async () => {
    const { call, b } = await opened();
    const first = await call<AssetAdded>('asset_add', { name: 'Lantern Festival.PNG', data: img('lanterns') });
    const again = await call<AssetAdded>('asset_add', { name: 'other.png', data: img('lanterns') });
    expect(again.asset.path).toBe(first.asset.path);
    expect(again).toMatchObject({ deduped: true, converted: false });
    expect(b.assetList()).toHaveLength(1);
  });

  it('keeps a 2400x1200 PNG as it is (long edge under 4096)', async () => {
    const { call } = await opened();
    const r = await call<AssetAdded>('asset_add', { name: 'wide.png', data: img('wide') });
    expect(r).toMatchObject({ converted: false });
    expect(r.asset).toMatchObject({ width: 2400, height: 1200, format: 'png' });
  });

  it('converts a JPEG whose long edge is over 4096 to a jpg at 3200 on the long edge, keeping the aspect', async () => {
    const { call } = await opened();
    const patched = bytesOf('photo').slice();
    const at = jpegSof(patched);
    expect(at).toBeGreaterThan(0);
    patched.set([5000 >> 8, 5000 & 255], at + 2);
    patched.set([3000 >> 8, 3000 & 255], at);
    expect(sniff(patched)).toMatchObject({ width: 5000, height: 3000 });
    const r = await call<AssetAdded>('asset_add', { name: 'photo.jpg', data: encodeBase64(patched) });
    expect(r.converted).toBe(true);
    expect(r.asset).toMatchObject({ format: 'jpg', width: 3200, height: 1920 });
    expect(r.asset.path).toMatch(/\.jpg$/);
  });

  it('keeps the small JPEG as it is: jpg, never upscaled', async () => {
    const { call } = await opened();
    const r = await call<AssetAdded>('asset_add', { name: 'photo.jpg', data: img('photo') });
    expect(r).toMatchObject({ converted: false });
    expect(r.asset).toMatchObject({ format: 'jpg', width: 8, height: 8 });
  });

  const byFile = (file: string) => (Object.keys(MOCK_IMAGES) as MockImageKey[]).find((k) => MOCK_IMAGES[k].file === file)!;
  it.each(contract.prepare.map((c) => [c.fixture, c] as const))('%s: keeps or converts as contract prepare says', async (fixture, c) => {
    const { call } = await opened();
    const r = await call<AssetAdded>('asset_add', { name: fixture, data: img(byFile(fixture)) });
    expect(r.converted, c.why).toBe(c.converted);
    expect(r.asset).toMatchObject({ format: c.ext, width: c.width, height: c.height });
    expect(r.asset.path.endsWith(`.${c.ext}`)).toBe(true);
  });

  it('a WebP or TIFF with alpha goes to png, without it to jpg (Rust: PNG when it has alpha or came as PNG/GIF/BMP)', async () => {
    const { call } = await opened();
    const tiny = bytesOf('tiny');
    expect([...tiny.subarray(12, 16)].map((x) => String.fromCharCode(x)).join('')).toBe('VP8X');
    const withAlpha = tiny.slice();
    withAlpha[20] |= 0x10;
    const w = await call<AssetAdded>('asset_add', { name: 'a.webp', data: encodeBase64(withAlpha) });
    expect(w.asset).toMatchObject({ format: 'png' });
    const tiff = (extra: boolean) => {
      const tags: [number, number, number][] = [[256, 3, 4], [257, 3, 3], ...(extra ? ([[338, 3, 2]] as [number, number, number][]) : [])];
      const b = new Uint8Array(8 + 2 + tags.length * 12 + 4 + 16);
      b.set([0x49, 0x49, 0x2a, 0, 8, 0, 0, 0]);
      b[8] = tags.length;
      tags.forEach(([tag, type, val], i) => {
        const at = 10 + i * 12;
        b[at] = tag & 0xff;
        b[at + 1] = tag >> 8;
        b[at + 2] = type;
        b[at + 4] = 1;
        b[at + 8] = val;
      });
      return b;
    };
    expect((await call<AssetAdded>('asset_add', { name: 'flat.tif', data: encodeBase64(tiff(false)) })).asset).toMatchObject({ format: 'jpg', width: 4, height: 3 });
    expect((await call<AssetAdded>('asset_add', { name: 'alpha.tif', data: encodeBase64(tiff(true)) })).asset).toMatchObject({ format: 'png', width: 4, height: 3 });
  });

  it.each(contract.refusals.fixtures.map((c) => [c.fixture, c.code] as const))('%s is refused with Rust\'s message for %s', async (fixture, code) => {
    const { call } = await opened();
    await expect(call('asset_add', { name: fixture, data: img(byFile(fixture)) })).rejects.toMatchObject({ kind: 'invalid', message: REFUSALS[code as RefusalCode] });
  });

  it.each([
    ['an SVG', 'drawing.svg', () => img('drawing')],
    ['text named .png', 'not-an-image.png', () => img('notAnImage')],
    ['an empty file', 'empty.png', () => img('empty')],
    ['broken base64', 'x.png', () => 'not base64!!'],
  ])('refuses %s as invalid and writes nothing', async (_what, name, data) => {
    const { call, b } = await opened();
    await expect(call('asset_add', { name, data: data() })).rejects.toMatchObject({ kind: 'invalid' });
    expect(b.assetList()).toEqual([]);
  });

  it('refuses a payload over 50 MB even when it starts with the PNG magic', { timeout: 60_000 }, async () => {
    const { call, b } = await opened();
    const big = new Uint8Array(50 * 1024 * 1024 + 1);
    big.set(bytesOf('lanterns').subarray(0, 24));
    await expect(call('asset_add', { name: 'big.png', data: encodeBase64(big) })).rejects.toMatchObject({ kind: 'invalid' });
    expect(b.assetList()).toEqual([]);
  });

  it('rejects wrong argument types like Tauri does', async () => {
    const { call } = await opened();
    await expect(call('asset_add', { name: 'x.png' })).rejects.toMatch(/invalid args/);
  });

  it('needs an open project', async () => {
    const { call } = setup();
    await expect(call('asset_add', { name: 'x.png', data: img('small') })).rejects.toMatchObject({ kind: 'no_project' });
  });
});

describe('mock assets: asset_import', () => {
  it('says not_found for a path that is not on the host, then reads it once hostFile has put it there', async () => {
    const { call, b } = await opened();
    await expect(call('asset_import', { path: '/host/x.png' })).rejects.toMatchObject({ kind: 'not_found' });
    b.hostFile('/host/x.png', MOCK_IMAGES.small);
    const r = await call<AssetAdded>('asset_import', { path: '/host/x.png' });
    expect(r.asset.path).toMatch(/^_assets\/x-[0-9a-f]{12}\.png$/);
    expect(r).toMatchObject({ deduped: false, converted: false, large: false });
  });

  it('flags large only for a host file flagged large', async () => {
    const { call, b } = await opened();
    b.hostFile('/host/big.png', { ...MOCK_IMAGES.wide, large: true });
    expect((await call<AssetAdded>('asset_import', { path: '/host/big.png' })).large).toBe(true);
  });

  it('refuses a relative path and an unusable file', async () => {
    const { call, b } = await opened();
    await expect(call('asset_import', { path: 'x.png' })).rejects.toMatchObject({ kind: 'invalid' });
    b.hostFile('/host/drawing.svg', MOCK_IMAGES.drawing);
    await expect(call('asset_import', { path: '/host/drawing.svg' })).rejects.toMatchObject({ kind: 'invalid' });
  });
});

describe('mock assets: list, refs and events', () => {
  it('lists the lanterns image of seed illustrated with one reference', async () => {
    const { call } = await opened('illustrated');
    const list = await call<AssetInfo[]>('assets_list');
    expect(list).toEqual([{ path: LANTERNS_ASSET, bytes: bytesOf('lanterns').length, width: 1600, height: 900, format: 'png', refs: 1 }]);
    expect(LANTERNS_ASSET).toMatch(/^_assets\/lanterns-[0-9a-f]{12}\.png$/);
  });

  it('puts the two image lines in "Lanterns on the Water": one after paragraph 2, one for a missing file after paragraph 6', async () => {
    const { b } = await opened('illustrated');
    const body = b.open!.nodes.get(b.findId('Lanterns on the Water')!)!.body;
    const paras = body.split('\n\n');
    expect(paras).toHaveLength(11);
    expect(paras[2]).toBe(`![${ILLUSTRATED_CAPTION}](../../../${LANTERNS_ASSET})`);
    expect(paras[7]).toBe(`![](../../../${MISSING_ASSET})`);
    expect(MISSING_ASSET in (b.open!.assets ?? {})).toBe(false);
  });

  it('counts a reference per doc, counts down when the line goes, and lists nothing for a missing file', async () => {
    const { call, b } = await opened('illustrated');
    const id = b.findId('Lanterns on the Water')!;
    const read = await call<{ body: string; hash: string }>('doc_read', { id });
    const without = read.body.split('\n\n').filter((p) => !p.includes(LANTERNS_ASSET)).join('\n\n');
    await call('doc_write', { id, body: without, baseHash: read.hash });
    expect((await call<AssetInfo[]>('assets_list'))[0].refs).toBe(0);
  });

  it('counts a second doc that references the image', async () => {
    const { call, b } = await opened('illustrated');
    const id = b.findId('Platform at Dusk')!;
    const read = await call<{ body: string; hash: string }>('doc_read', { id });
    await call('doc_write', { id, body: `${read.body}\n![](../../../${LANTERNS_ASSET})\n`, baseHash: read.hash });
    expect((await call<AssetInfo[]>('assets_list'))[0].refs).toBe(2);
  });

  it('counts the references of trashed docs too', async () => {
    const { call, b } = await opened('illustrated');
    await call('node_trash', { id: b.findId('Lanterns on the Water')! });
    expect((await call<AssetInfo[]>('assets_list'))[0].refs).toBe(1);
  });

  it('sorts the list by path', async () => {
    const { call } = await opened();
    for (const [name, k] of [['b.png', 'small'], ['a.png', 'wide'], ['c.png', 'alpha']] as const) await call('asset_add', { name, data: img(k) });
    const paths = (await call<AssetInfo[]>('assets_list')).map((a) => a.path);
    expect(paths.map((p) => p.slice(8, 9))).toEqual(['a', 'b', 'c']);
  });

  it('sends ASSETS_CHANGED with the whole list for an external add and for an external remove', async () => {
    const { b, events } = await opened('illustrated');
    b.externalAsset(MISSING_ASSET, MOCK_IMAGES.small);
    const added = events.filter(([e]) => e === ASSETS_CHANGED);
    expect(added).toHaveLength(1);
    expect((added[0][1] as AssetInfo[]).map((a) => [a.path, a.refs])).toEqual([[MISSING_ASSET, 1], [LANTERNS_ASSET, 1]]);
    b.externalAsset(MISSING_ASSET, null);
    const last = events.filter(([e]) => e === ASSETS_CHANGED).at(-1)![1] as AssetInfo[];
    expect(last.map((a) => a.path)).toEqual([LANTERNS_ASSET]);
  });

  it('sends nothing for asset_add', async () => {
    const { call, events } = await opened();
    await call('asset_add', { name: 'x.png', data: img('small') });
    expect(events.filter(([e]) => e === ASSETS_CHANGED)).toEqual([]);
  });

  it('keeps the images out of the text disk', async () => {
    const { call, b } = await opened('illustrated');
    await call('asset_add', { name: 'x.png', data: img('small') });
    expect(Object.keys(b.disk()).filter((k) => k.startsWith('_assets'))).toEqual([]);
  });

  it('resolves the seeded references with the shared path rules', async () => {
    const { b } = await opened('illustrated');
    const n = b.open!.nodes.get(b.findId('Lanterns on the Water')!)!;
    const docPath = b.tree(b.open!).manuscript.children[0].children[0].children[2].path;
    expect(docPath.split('/')).toHaveLength(4);
    expect(n.body).toContain(`](../../../${LANTERNS_ASSET})`);
    expect(resolveAsset(docPath, `../../../${LANTERNS_ASSET}`)).toBe(LANTERNS_ASSET);
  });
});

describe('mock assets: hold', () => {
  it('holds the next asset_add until released and answers it then', async () => {
    const { call, b } = await opened();
    b.holdAsset(true);
    let done = false;
    const p = call<AssetAdded>('asset_add', { name: 'x.png', data: img('small') }).then((r) => ((done = true), r));
    await new Promise((r) => setTimeout(r, 20));
    expect(done).toBe(false);
    expect(b.assetList()).toEqual([]);
    b.holdAsset(false);
    expect((await p).asset.path).toMatch(/^_assets\/x-/);
    expect(b.assetList()).toHaveLength(1);
  });
});

describe('mock assets: compile', () => {
  const out = '/home/writer/out';
  const compile = (call: <T>(c: string, a?: Record<string, unknown>) => Promise<T>, format: 'md' | 'pdf' | 'docx') =>
    call<import('../lib/ipc/types/CompileResult').CompileResult>('compile', { preset: defaultPreset(format), path: `${out}/book.${format}` });

  it('counts only the image it could not include: the missing file, once', async () => {
    const { call } = await opened('illustrated');
    const r = await compile(call, 'pdf');
    expect(r.warnings.filter((w) => w.kind === 'images_skipped')).toEqual([{ kind: 'images_skipped', count: 1 }]);
    expect(r.files).toBe(1);
  });

  it('gives a Markdown compile 1 + the distinct used images, and no warning when every image is there', async () => {
    const { call, b } = await opened('illustrated');
    b.externalAsset(MISSING_ASSET, MOCK_IMAGES.small);
    const r = await compile(call, 'md');
    expect(r.warnings).toEqual([]);
    expect(r.files).toBe(3);
  });

  it('warns for no image at all when the manuscript has none', async () => {
    const { call } = await opened();
    const r = await compile(call, 'docx');
    expect(r.warnings.some((w) => w.kind === 'images_skipped')).toBe(false);
    expect(r.files).toBe(1);
  });

  it('counts an outside path and a remote URL as left out', async () => {
    const { call, b } = await opened();
    const id = b.findId('Platform at Dusk')!;
    const read = await call<{ body: string; hash: string }>('doc_read', { id });
    await call('doc_write', { id, body: `${read.body}\n![](https://example.com/x.png)\n\n![](/etc/x.png)\n\n![](../../../../outside.png)\n`, baseHash: read.hash });
    const r = await compile(call, 'pdf');
    expect(r.warnings.filter((w) => w.kind === 'images_skipped')).toEqual([{ kind: 'images_skipped', count: 3 }]);
  });
});
