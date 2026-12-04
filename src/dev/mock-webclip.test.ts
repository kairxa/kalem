import { describe, expect, it } from 'vitest';

import type { ClipFailure } from '../lib/ipc/types/ClipFailure';
import type { ProjectSnapshot } from '../lib/ipc/types/ProjectSnapshot';
import type { WebClipResult } from '../lib/ipc/types/WebClipResult';
import { MOCK_IMAGES } from './mock-images';
import { MockBackend, SAMPLE_ROOT, type SeedName } from './mock-backend';
import { FERRY_PDF } from './mock-research-files';
import { MOCK_RESOURCES } from './mock-resources';
import { clipUrl } from './mock-webclip';

function setup(seed: SeedName = 'research') {
  const b = new MockBackend(() => {}, { seed, tzOffsetMin: 420 }, { resources: MOCK_RESOURCES });
  const call = <T>(cmd: string, args: Record<string, unknown> = {}) => b.handle(cmd, args) as Promise<T>;
  return { b, call };
}
async function opened(seed: SeedName = 'research') {
  const s = setup(seed);
  await s.call<ProjectSnapshot>('project_open', { path: SAMPLE_ROOT });
  return s;
}
const clip = (call: ReturnType<typeof setup>['call'], url: string, images = true, job = 1) => call<WebClipResult>('web_clip', { url, images, job });
const saved = (r: WebClipResult) => {
  if (r.kind !== 'saved') throw new Error(`not saved: ${JSON.stringify(r)}`);
  return r;
};
const ARTICLE = 'https://example.org/obon';
const TEXT = 'Floating lanterns carry a name each.\n\nThe water fills with small flames by nightfall.\n';

describe('mock web clips: the URL rules', () => {
  it.each([
    ['', 'bad_url'],
    ['example.org', 'bad_url'],
    ['ftp://x', 'bad_url'],
    ['not a url', 'bad_url'],
    ['http://user:pw@host/', 'bad_url'],
    ['https://', 'bad_url'],
  ])('%j is %s without consulting the table', async (url, reason) => {
    const { b, call } = await opened();
    b.webPage(url, { markdown: TEXT });
    expect(await clip(call, url)).toEqual({ kind: 'failed', reason, detail: null });
  });

  it('trims the address and drops the fragment', () => {
    expect(clipUrl('  https://example.org/obon#top ')).toEqual({ url: 'https://example.org/obon', host: 'example.org' });
  });

  it('an address that is not in the table is offline', async () => {
    const { call } = await opened();
    expect(await clip(call, 'https://example.org/none')).toEqual({ kind: 'failed', reason: 'offline', detail: null });
  });

  it.each(['timeout', 'tls', 'http', 'too_large', 'unsupported', 'redirect', 'no_article', 'offline'] as ClipFailure[])('answers the table’s %s failure with its detail', async (reason) => {
    const { b, call } = await opened();
    b.webPage(ARTICLE, { failure: reason, detail: reason === 'http' ? '404' : null });
    expect(await clip(call, ARTICLE)).toEqual({ kind: 'failed', reason, detail: reason === 'http' ? '404' : null });
    expect(Object.keys(b.disk()).filter((k) => k.startsWith('research/')).length).toBe(2);
  });
});

describe('mock web clips: an article', () => {
  it('saves research/<title>.md with id, title, source, fetched, byline, site in that order', async () => {
    const { b, call } = await opened('mockup');
    b.webPage(ARTICLE, { title: 'Tōrō nagashi: floating lanterns', markdown: TEXT, byline: 'A. Writer', site: 'Example', finalUrl: 'https://example.org/obon/final' });
    const r = saved(await clip(call, ARTICLE));
    expect(r.item).toMatchObject({ kind: 'note', title: 'Tōrō nagashi: floating lanterns', path: 'research/Tōrō nagashi floating lanterns.md', source: 'https://example.org/obon/final' });
    expect(r.listing.items).toHaveLength(1);
    expect(b.disk()[r.item.path]).toBe(
      `---\nid: ${r.item.id}\ntitle: "Tōrō nagashi: floating lanterns"\nsource: https://example.org/obon/final\nfetched: ${r.item.fetched}\nbyline: A. Writer\nsite: Example\n---\n${TEXT}`,
    );
    expect(r.item.fetched).toMatch(/^2026-10-22T\d\d:\d\d:\d\d\+07:00$/);
  });

  it('leaves out byline and site when the page has none; the title falls back to the host', async () => {
    const { b, call } = await opened('mockup');
    b.webPage(ARTICLE, { markdown: TEXT });
    const r = saved(await clip(call, ARTICLE));
    expect(r.item.title).toBe('example.org');
    expect(b.disk()[r.item.path]).toBe(`---\nid: ${r.item.id}\ntitle: example.org\nsource: ${ARTICLE}\nfetched: ${r.item.fetched}\n---\n${TEXT}`);
  });

  it('saves the pictures through _assets and links them as ../_assets/<file>', async () => {
    const { b, call } = await opened('mockup');
    const md = `Intro.\n\n![One](https://example.org/a.png)\n\n![Two](https://example.org/b.png)\n\n![Gone](https://example.org/c.png)\n`;
    b.webPage(ARTICLE, {
      title: 'Pictures',
      markdown: md,
      images: [
        { src: 'https://example.org/a.png', b64: MOCK_IMAGES.small.b64 },
        { src: 'https://example.org/b.png', b64: MOCK_IMAGES.wide.b64 },
        { src: 'https://example.org/c.png', b64: null },
      ],
    });
    const r = saved(await clip(call, ARTICLE));
    expect(r).toMatchObject({ images: 2, images_skipped: 1 });
    const text = b.disk()[r.item.path];
    expect(text).toMatch(/!\[One\]\(\.\.\/_assets\/a-[0-9a-f]{12}\.png\)/);
    expect(text).toMatch(/!\[Two\]\(\.\.\/_assets\/b-[0-9a-f]{12}\.png\)/);
    expect(text).toContain('![Gone](https://example.org/c.png)');
    expect(b.assetList()).toHaveLength(2);
  });

  it('with images off fetches none and counts none', async () => {
    const { b, call } = await opened('mockup');
    b.webPage(ARTICLE, { title: 'No pictures', markdown: '![One](https://example.org/a.png)\n', images: [{ src: 'https://example.org/a.png', b64: MOCK_IMAGES.small.b64 }] });
    const r = saved(await clip(call, ARTICLE, false));
    expect(r).toMatchObject({ images: 0, images_skipped: 0 });
    expect(b.assetList()).toEqual([]);
    expect(b.disk()[r.item.path]).toContain('![One](https://example.org/a.png)');
  });

  it('names a second clip of the same title -2', async () => {
    const { b, call } = await opened('mockup');
    b.webPage(ARTICLE, { title: 'Same', markdown: TEXT });
    saved(await clip(call, ARTICLE));
    expect(saved(await clip(call, ARTICLE)).item.path).toBe('research/Same-2.md');
  });
});

describe('mock web clips: other content types', () => {
  it('a PDF answer is a research PDF named from the URL', async () => {
    const { b, call } = await opened('mockup');
    b.webPage('https://example.org/files/Ferry%20Times.pdf', { type: 'application/pdf', b64: FERRY_PDF });
    const r = saved(await clip(call, 'https://example.org/files/Ferry%20Times.pdf'));
    expect(r.item).toMatchObject({ kind: 'pdf', path: 'research/Ferry Times.pdf' });
    expect(b.researchData(r.item.path)!.b64).toBe(FERRY_PDF);
  });

  it('a PDF that is not one is unsupported (the type as detail)', async () => {
    const { b, call } = await opened('mockup');
    b.webPage('https://example.org/a.pdf', { type: 'application/pdf', b64: 'aGVsbG8=' });
    expect(await clip(call, 'https://example.org/a.pdf')).toEqual({ kind: 'failed', reason: 'unsupported', detail: 'application/pdf' });
  });

  it('an image answer is an image item; text/plain a note; anything else unsupported', async () => {
    const { b, call } = await opened('mockup');
    b.webPage('https://example.org/map.png', { type: 'image/png', b64: MOCK_IMAGES.small.b64 });
    expect(saved(await clip(call, 'https://example.org/map.png')).item).toMatchObject({ kind: 'image', path: 'research/map.png' });
    b.webPage('https://example.org/notes.txt', { type: 'text/plain', title: 'Plain', markdown: 'Just text.' });
    const t = saved(await clip(call, 'https://example.org/notes.txt'));
    expect(t.item.kind).toBe('note');
    expect(b.disk()[t.item.path]).toContain('Just text.\n');
    b.webPage('https://example.org/a.zip', { type: 'application/zip' });
    expect(await clip(call, 'https://example.org/a.zip')).toEqual({ kind: 'failed', reason: 'unsupported', detail: 'application/zip' });
  });
});

describe('mock web clips: cancelling', () => {
  it('a held clip that is cancelled answers cancelled at once and writes nothing, even when released later', async () => {
    const { b, call } = await opened('mockup');
    b.webPage(ARTICLE, { title: 'Held', markdown: TEXT });
    b.holdClip(true);
    const pending = clip(call, ARTICLE, true, 7);
    await new Promise((r) => setTimeout(r, 5));
    expect(await call('web_clip_cancel', { job: 7 })).toBeNull();
    expect(await pending, 'answered before the release').toEqual({ kind: 'failed', reason: 'cancelled', detail: null });
    b.holdClip(false);
    expect(b.researchListing().items).toEqual([]);
    expect(b.webClips()).toEqual([{ url: ARTICLE, images: true, job: 7, cancelled: true }]);
  });

  it('a held clip that is not cancelled saves when released', async () => {
    const { b, call } = await opened('mockup');
    b.webPage(ARTICLE, { title: 'Held', markdown: TEXT });
    b.holdClip(true);
    const pending = clip(call, ARTICLE, true, 8);
    await new Promise((r) => setTimeout(r, 5));
    expect(b.researchListing().items).toEqual([]);
    b.holdClip(false);
    expect(saved(await pending).item.title).toBe('Held');
  });

  it('cancelling an unknown job is nothing', async () => {
    const { call } = await opened('mockup');
    expect(await call('web_clip_cancel', { job: 99 })).toBeNull();
  });
});

describe('mock web clips: web_clip_text', () => {
  it('saves the text as a note with source and fetched, CRLF as LF, one final newline', async () => {
    const { b, call } = await opened('mockup');
    const r = saved(await call<WebClipResult>('web_clip_text', { url: 'https://example.org/a', title: '', text: 'Line one\r\n\r\nLine two' }));
    expect(r.item).toMatchObject({ title: 'example.org', path: 'research/example.org.md', source: 'https://example.org/a' });
    expect(b.disk()['research/example.org.md']).toBe(`---\nid: ${r.item.id}\ntitle: example.org\nsource: https://example.org/a\nfetched: ${r.item.fetched}\n---\nLine one\n\nLine two\n`);
  });

  it('with no address writes no source line, and the title falls back to "Web clip"', async () => {
    const { b, call } = await opened('mockup');
    const r = saved(await call<WebClipResult>('web_clip_text', { url: '', title: 'Notes', text: 'x' }));
    expect(b.disk()['research/Notes.md']).toBe(`---\nid: ${r.item.id}\ntitle: Notes\nfetched: ${r.item.fetched}\n---\nx\n`);
    const w = saved(await call<WebClipResult>('web_clip_text', { url: '', title: ' ', text: 'y' }));
    expect(w.item.title).toBe('Web clip');
  });

  it('blank text is invalid; a bad address is a bad_url answer', async () => {
    const { call } = await opened('mockup');
    await expect(call('web_clip_text', { url: '', title: 'Notes', text: '  \n ' })).rejects.toMatchObject({ kind: 'invalid' });
    expect(await call('web_clip_text', { url: 'ftp://x', title: 'Notes', text: 'x' })).toEqual({ kind: 'failed', reason: 'bad_url', detail: null });
  });
});
