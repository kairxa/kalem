import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { clearMocks } from '@tauri-apps/api/mocks';
import { setLocale } from '../i18n';
import { TestBackend } from '../test/mock-adapter';
import type { Version } from '../ipc/types/Version';
import { binder } from './binder.svelte';
import { editorSession } from './editorSession.svelte';
import { history } from './history.svelte';
import { project } from './project.svelte';
import { addedText, clip, DIALOG_EXTS, iconOf, MAX_ADD_BYTES, research, retryable, tagOf, urlOf } from './research.svelte';
import { ui } from './ui.svelte';

let backend: TestBackend;
const settle = async () => {
  for (let i = 0; i < 20; i++) await Promise.resolve();
};
const paths = () => research.items.map((i) => i.path);

beforeEach(async () => {
  vi.spyOn(console, 'debug').mockImplementation(() => {});
  backend = new TestBackend().install();
  backend.addResearch('research/Shiomi map.png', { bytes: 240_000 });
  backend.addResearch('research/Ferry timetable 1989.pdf', { bytes: 52_000 });
  backend.addResearch('research/Lantern festival notes.md', { id: 'note0001', title: 'Lantern festival notes' }, 'Paper lanterns.\n');
  backend.addResearch('research/Toro nagashi.md', { id: 'clip0001', title: 'Tōrō nagashi: floating lanterns', source: 'https://example.org/obon/toro-nagashi', fetched: '2026-10-20T19:04:00+07:00' }, 'Lanterns.\n');
  backend.addResearch('research/Interview.docx', { bytes: 12_000 });
  ui.reset();
  await project.open('/home/me/lantern');
  await settle();
});

afterEach(() => {
  editorSession.reset();
  research.reset();
  binder.reset();
  history.reset();
  project.info = null;
  clearMocks();
  vi.restoreAllMocks();
  setLocale('en');
});

describe('the listing (DoD M6b #14)', () => {
  it('loads on project open, in research_list order', () => {
    expect(backend.callsOf('research_list')).toHaveLength(1);
    expect(paths()).toEqual([
      'research/Ferry timetable 1989.pdf',
      'research/Interview.docx',
      'research/Lantern festival notes.md',
      'research/Shiomi map.png',
      'research/Toro nagashi.md',
    ]);
  });

  it('a row’s glyph and tag: a note, a clip’s link, a PDF’s page, a picture; files show their extension', () => {
    const by = (p: string) => research.find(p)!;
    expect(iconOf(by('research/Lantern festival notes.md'))).toBe('note');
    expect(iconOf(by('research/Toro nagashi.md'))).toBe('link');
    expect(iconOf(by('research/Ferry timetable 1989.pdf'))).toBe('doc');
    expect(iconOf(by('research/Shiomi map.png'))).toBe('image');
    expect(iconOf(by('research/Interview.docx'))).toBe('doc');
    expect(tagOf(by('research/Ferry timetable 1989.pdf'))).toBe('PDF');
    expect(tagOf(by('research/Interview.docx'))).toBe('DOCX');
    expect(tagOf(by('research/Lantern festival notes.md'))).toBeNull();
  });

  it('a note opens on the Write desk (doc_read with its id); a file in the Research view', async () => {
    await research.open(research.note('note0001')!, { focus: false });
    expect(ui.view).toBe('write');
    expect(editorSession.activeId).toBe('note0001');
    expect(backend.callsOf('doc_read').at(-1)).toEqual({ id: 'note0001' });
    await research.open(research.find('research/Ferry timetable 1989.pdf')!);
    expect(ui.view).toBe('research');
    expect(research.current).toBe('research/Ferry timetable 1989.pdf');
    expect(research.currentItem?.kind).toBe('pdf');
  });

  it('RESEARCH_CHANGED: rows follow; an open file that went leaves the empty desk', async () => {
    await research.open(research.find('research/Shiomi map.png')!);
    const listing = backend.listing();
    research.replace(listing.items.filter((i) => i.path !== 'research/Shiomi map.png'));
    expect(paths()).not.toContain('research/Shiomi map.png');
    expect(research.current).toBeNull();
  });

  it('RESEARCH_CHANGED: an open clean note that went closes', async () => {
    await research.open(research.note('note0001')!, { focus: false });
    research.replace(backend.listing().items.filter((i) => i.id !== 'note0001'));
    expect(editorSession.activeId).toBeNull();
    expect(editorSession.isOpen('note0001')).toBe(false);
  });
});

describe('adding (DoD M6b #15)', () => {
  it('Add files…: the dialog (multiple, the filter), one research_import, the first new row takes the keys, a toast', async () => {
    backend.hostResearchFile('/home/me/a.pdf', new TextEncoder().encode('%PDF-1.4 x'));
    backend.hostResearchFile('/home/me/b.png', new Uint8Array([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0, 0, 0, 13, 0x49, 0x48, 0x44, 0x52, 0, 0, 0, 1, 0, 0, 0, 1]));
    backend.hostResearchFile('/home/me/c.docx', new Uint8Array([1, 2, 3]));
    backend.openAnswers.push(['/home/me/a.pdf', '/home/me/b.png', '/home/me/c.docx']);
    await research.addFiles();
    const options = backend.callsOf('plugin:dialog|open')[0].options as { multiple: boolean; filters: { extensions: string[] }[] };
    expect(options.multiple).toBe(true);
    expect(options.filters[0].extensions).toEqual(DIALOG_EXTS);
    expect(DIALOG_EXTS).toEqual(['pdf', 'png', 'jpg', 'jpeg', 'gif', 'webp', 'md', 'markdown', 'txt']);
    expect(backend.callsOf('research_import')).toEqual([{ paths: ['/home/me/a.pdf', '/home/me/b.png', '/home/me/c.docx'] }]);
    expect(paths()).toContain('research/a.pdf');
    expect(research.focus?.path).toBe('research/a.pdf');
    expect(ui.toasts.at(-1)?.text).toBe('2 added to Research 1 skipped: Kalem takes PDFs, pictures, and notes only.');
  });

  it('a cancelled dialog sends nothing', async () => {
    backend.openAnswers.push(null);
    await research.addFiles();
    expect(backend.callsOf('research_import')).toHaveLength(0);
  });

  it('a drop: one research_add per file, in order; over 100 MB refused without reading it', async () => {
    const big = new File(['x'], 'huge.pdf');
    Object.defineProperty(big, 'size', { value: MAX_ADD_BYTES + 1 });
    const read = vi.spyOn(big, 'arrayBuffer');
    const files = [new File(['%PDF-1.4 one'], 'one.pdf'), big, new File(['Notes\n'], 'two.md')];
    await research.drop(files);
    expect(read).not.toHaveBeenCalled();
    expect(backend.callsOf('research_add').map((a) => a.name)).toEqual(['one.pdf', 'two.md']);
    expect(atob(backend.callsOf('research_add')[0].data as string)).toBe('%PDF-1.4 one');
    expect(paths()).toEqual(expect.arrayContaining(['research/one.pdf', 'research/two.md']));
    expect(ui.toasts.at(-1)?.text).toBe('2 added to Research 1 skipped: it\'s over 100 MB.');
  });

  it('review fix: a project switch during a drop stops it; later files never go to the other project', async () => {
    const second = new File(['%PDF-1.4 two'], 'two.pdf');
    vi.spyOn(second, 'arrayBuffer').mockImplementation(async () => {
      research.reset();
      return new TextEncoder().encode('%PDF-1.4 two').buffer as ArrayBuffer;
    });
    await research.drop([new File(['%PDF-1.4 one'], 'one.pdf'), second, new File(['Notes\n'], 'three.md')]);
    expect(backend.callsOf('research_add').map((a) => a.name)).toEqual(['one.pdf']);
    expect(research.items).toEqual([]);
    expect(ui.toasts.filter((t) => t.text.includes('added to Research'))).toHaveLength(0);
  });

  it('refuses research_add when the originating project instance is no longer open', async () => {
    const staleInstance = 'stale-project-instance';
    await research.drop([new File(['%PDF-1.4 stray'], 'stray.pdf')], staleInstance);
    expect(paths()).not.toContain('research/stray.pdf');
    expect(ui.toasts.filter((t) => t.text.includes('added to Research'))).toHaveLength(0);
  });

  it('a large file: History won’t keep it', () => {
    const text = addedText({ added: [{ path: 'research/Atlas.pdf', kind: 'pdf', title: 'Atlas', id: null, bytes: 21_000_000, large: true, source: null, fetched: null }], skipped: [] });
    expect(text).toBe("1 added to Research History won't keep Atlas.pdf: it's over 20 MB.");
  });

  it('refusal reasons are translated', () => {
    setLocale('id');
    expect(addedText({ added: [], skipped: [{ name: 'x.heic', reason: 'unsupported' }] })).toBe('1 dilewati: Kalem hanya menerima PDF, gambar, dan catatan.');
  });

  it('New note: "Untitled note", opened on the desk with its row in rename', async () => {
    await research.newNote();
    expect(backend.callsOf('research_note_create')).toEqual([{ title: 'Untitled note' }]);
    const id = editorSession.activeId!;
    expect(research.note(id)?.title).toBe('Untitled note');
    expect(ui.view).toBe('write');
    expect(research.renamingId).toBe(id);
  });

  it('New note in Indonesian: "Catatan tanpa judul"', async () => {
    setLocale('id');
    await research.newNote();
    expect(backend.callsOf('research_note_create')).toEqual([{ title: 'Catatan tanpa judul' }]);
  });
});

describe('renaming and removing (DoD M6b #14)', () => {
  it('a note renames through node_rename; the desk title follows', async () => {
    await research.open(research.note('note0001')!, { focus: false });
    await research.rename('note0001', 'Obon notes');
    expect(backend.callsOf('node_rename')).toEqual([{ id: 'note0001', title: 'Obon notes' }]);
    expect(research.note('note0001')?.title).toBe('Obon notes');
    expect(editorSession.active?.title).toBe('Obon notes');
  });

  it('Remove…: the confirm sheet names it and History’s checkpoint; OK removes it', async () => {
    const item = research.find('research/Shiomi map.png')!;
    await research.confirmRemove(item);
    expect(ui.confirm?.title).toBe('Remove “Shiomi map” from Research?');
    expect(ui.confirm?.note).toContain('Before removing from Research');
    await ui.confirm!.run();
    expect(backend.callsOf('research_remove')).toEqual([{ path: 'research/Shiomi map.png' }]);
    expect(paths()).not.toContain('research/Shiomi map.png');
    expect((await backend.call<Version[]>('history_list', { id: null }))[0]).toMatchObject({ reason: 'before_research_remove' });
  });

  it("with History off it can't be undone; over 20 MB it says where it goes", async () => {
    backend.historyEnabled = false;
    await research.confirmRemove(research.find('research/Shiomi map.png')!);
    expect(ui.confirm?.note).toBe("This can't be undone.");
    backend.historyEnabled = true;
    await research.confirmRemove({ ...research.find('research/Shiomi map.png')!, large: true });
    expect(ui.confirm?.note).toContain('.kalem/kept');
  });

  it('an open note that is removed closes cleanly: flushed first, no doc_write after', async () => {
    await research.open(research.note('note0001')!, { focus: false });
    const view = editorSession.stateOf('note0001');
    expect(view).toBeTruthy();
    editorSession.markDirty('note0001');
    await research.remove(research.note('note0001')!);
    const cmds = backend.calls.map((c) => c.cmd);
    const removedAt = cmds.lastIndexOf('research_remove');
    expect(cmds.slice(removedAt + 1)).not.toContain('doc_write');
    expect(editorSession.activeId).toBeNull();
    expect(editorSession.isOpen('note0001')).toBe(false);
  });
});

describe('web clips (DoD M6b #21, the store)', () => {
  it('urlOf: a single http(s) address, else nothing', () => {
    expect(urlOf('https://example.org/obon')).toBe('https://example.org/obon');
    expect(urlOf('  http://x.y/a?b=c  \n')).toBe('http://x.y/a?b=c');
    expect(urlOf('# a comment\r\nhttps://example.org/a')).toBe('https://example.org/a');
    expect(urlOf('see https://example.org')).toBeNull();
    expect(urlOf('ftp://example.org')).toBeNull();
    expect(urlOf('https://a.b\nhttps://c.d')).toBeNull();
    expect(urlOf('')).toBeNull();
  });

  it('run: one web_clip(url, images, job); saved: the sheet closes, a toast, the note opens', async () => {
    backend.mock.webPage('https://example.org/obon', { markdown: 'Text.\n' });
    clip.show('https://example.org/obon');
    await clip.run();
    expect(backend.callsOf('web_clip')).toEqual([{ url: 'https://example.org/obon', images: true, job: expect.any(Number) }]);
    expect(clip.open).toBe(false);
    expect(ui.toasts.at(-1)?.text).toBe('Clipped “example.org”');
    expect(ui.view).toBe('write');
    expect(research.note(editorSession.activeId)?.source).toBe('https://example.org/obon');
  });

  it('pictures saved and skipped go in the toast', async () => {
    const png = 'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==';
    backend.mock.webPage('https://example.org/obon', {
      title: 'Tōrō nagashi',
      markdown: '![a](https://example.org/a.png)\n![b](https://example.org/b.png)\n![c](https://example.org/c.png)\n',
      images: [
        { src: 'https://example.org/a.png', b64: png },
        { src: 'https://example.org/b.png', b64: png },
        { src: 'https://example.org/c.png', b64: null },
      ],
    });
    clip.show('https://example.org/obon', true);
    await settle();
    expect(ui.toasts.at(-1)?.text).toBe('Clipped “Tōrō nagashi” · Pictures saved: 2 · Pictures left as links: 1');
  });

  it('a PDF answer opens the Research view on it', async () => {
    backend.mock.webPage('https://example.org/timetable.pdf', { type: 'application/pdf', b64: btoa('%PDF-1.4 x') });
    clip.show('https://example.org/timetable.pdf');
    await clip.run();
    expect(ui.view).toBe('research');
    expect(research.current).toBe('research/timetable.pdf');
    expect(ui.toasts.at(-1)?.text).toBe('Saved “timetable.pdf” to Research');
  });

  for (const reason of ['offline', 'timeout', 'tls', 'http', 'too_large', 'unsupported', 'redirect', 'no_article'] as const) {
    it(`a ${reason} failure: the reason, and the fallback with the host as the title`, async () => {
      backend.mock.webPage('https://example.org/obon', { failure: reason, detail: reason === 'http' ? '404' : null });
      clip.show('https://example.org/obon');
      await clip.run();
      expect(clip.open).toBe(true);
      expect(clip.error).toEqual({ reason, detail: reason === 'http' ? '404' : null });
      expect(clip.fallback).toBe(true);
      expect(clip.title).toBe('example.org');
    });
  }

  it('bad_url: the reason, no fallback', async () => {
    clip.show('https://user:pw@example.org');
    await clip.run();
    expect(clip.error?.reason).toBe('bad_url');
    expect(clip.fallback).toBe(false);
  });

  it('the fallback saves the pasted text with web_clip_text; the note opens', async () => {
    clip.show('https://example.org/obon');
    await clip.run();
    clip.text = 'Line one\r\n\r\nLine two';
    await clip.saveText();
    expect(backend.callsOf('web_clip_text')).toEqual([{ url: 'https://example.org/obon', title: 'example.org', text: 'Line one\r\n\r\nLine two' }]);
    expect(clip.open).toBe(false);
    expect(research.note(editorSession.activeId)?.title).toBe('example.org');
  });

  it('"Paste the text instead" goes to the fallback without fetching', async () => {
    clip.show('https://example.org/obon');
    clip.offline();
    expect(clip.fallback).toBe(true);
    expect(clip.title).toBe('example.org');
    expect(backend.callsOf('web_clip')).toHaveLength(0);
  });

  it('cancel: web_clip_cancel(job), back to the form, nothing new in Research', async () => {
    let release!: () => void;
    backend.clipGate = new Promise((r) => (release = r));
    backend.mock.webPage('https://example.org/obon', { markdown: 'Text.\n' });
    const before = research.items.length;
    clip.show('https://example.org/obon');
    const running = clip.run();
    await settle();
    expect(clip.running).toBe(true);
    await clip.cancel();
    const job = backend.callsOf('web_clip')[0].job;
    expect(backend.callsOf('web_clip_cancel')).toEqual([{ job }]);
    release();
    await running;
    expect(clip.running).toBe(false);
    expect(clip.error).toBeNull();
    expect(clip.fallback).toBe(false);
    expect(clip.open).toBe(true);
    expect(research.items).toHaveLength(before);
  });

  it('review fix: a clip let go for a new address that still saved is listed (quietly, not opened)', async () => {
    let release!: () => void;
    backend.clipGate = new Promise((r) => (release = r));
    let releaseCancel!: () => void;
    backend.holds.set('web_clip_cancel', new Promise((r) => (releaseCancel = r)));
    backend.mock.webPage('https://example.org/obon', { markdown: 'Text.\n' });
    clip.show('https://example.org/obon', true);
    await settle();
    expect(clip.running).toBe(true);
    clip.show('https://example.net/other');
    const lists = backend.callsOf('research_list').length;
    backend.clipGate = null;
    release();
    for (let i = 0; i < 50 && !backend.listing().items.some((i) => i.path === 'research/example.org.md'); i++) await Promise.resolve();
    releaseCancel();
    backend.holds.delete('web_clip_cancel');
    await settle();
    expect(backend.callsOf('research_list')).toHaveLength(lists + 1);
    expect(paths()).toContain('research/example.org.md');
    expect(clip.open).toBe(true);
    expect(clip.url).toBe('https://example.net/other');
    expect(ui.toasts.some((t) => t.text.startsWith('Clipped'))).toBe(false);
    expect(editorSession.activeId).toBeNull();
  });

  it('review fix: closed with pasted text waiting, the sheet comes back with it; a new address starts afresh', async () => {
    clip.show('https://example.org/obon');
    await clip.run();
    clip.title = 'Obon';
    clip.text = 'Half pasted…';
    clip.close();
    clip.show();
    expect(clip).toMatchObject({ open: true, url: 'https://example.org/obon', fallback: true, title: 'Obon', text: 'Half pasted…' });
    expect(clip.error?.reason).toBe('offline');
    clip.close();
    clip.show('https://example.net/other');
    expect(clip).toMatchObject({ url: 'https://example.net/other', fallback: false, title: '', text: '', error: null });
  });

  it('review fix: "Try again" only for a passing failure (offline, timeout, a 5xx)', () => {
    expect(retryable({ reason: 'offline', detail: null })).toBe(true);
    expect(retryable({ reason: 'timeout', detail: null })).toBe(true);
    expect(retryable({ reason: 'http', detail: '503' })).toBe(true);
    expect(retryable({ reason: 'http', detail: '404' })).toBe(false);
    for (const reason of ['tls', 'too_large', 'unsupported', 'redirect', 'no_article', 'bad_url'] as const) expect(retryable({ reason, detail: null })).toBe(false);
    expect(retryable(null)).toBe(false);
  });

  it('Clip waits for an http(s) address', async () => {
    clip.show('example.org');
    await clip.run();
    expect(backend.callsOf('web_clip')).toHaveLength(0);
  });
});
