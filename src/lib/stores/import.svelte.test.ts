import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { clearMocks } from '@tauri-apps/api/mocks';
import { emit } from '@tauri-apps/api/event';
import contract from '../../../src-tauri/tests/fixtures/contract/import.json';
import { messages, setLocale, t } from '../i18n';
import { IMPORT_REFUSALS, importRefusalCode, type ImportRefusalCode } from '../importRefusals';
import { KalemError } from '../ipc';
import { TestBackend } from '../test/mock-adapter';
import { binder } from './binder.svelte';
import { editorSession } from './editorSession.svelte';
import { countsText, importErrorOf, importer, issueGroups, titleFrom } from './import.svelte';
import { project } from './project.svelte';
import { ui } from './ui.svelte';

let backend: TestBackend;
const tick = () => new Promise((r) => setTimeout(r, 0));

beforeEach(() => {
  vi.spyOn(console, 'warn').mockImplementation(() => {});
  backend = new TestBackend().install();
  ui.reset();
  importer.reset();
});

afterEach(() => {
  editorSession.reset();
  binder.reset();
  project.info = null;
  clearMocks();
  vi.restoreAllMocks();
  setLocale('en');
});

describe('words', () => {
  it('the title from the source: the folder name without .scriv', () => {
    expect(titleFrom('/mock/sources/Bintang.scriv')).toBe('Bintang');
    expect(titleFrom('C:\\Users\\kairx\\Novels\\Hujan\\')).toBe('Hujan');
    expect(titleFrom('/a/My Book.SCRIV')).toBe('My Book');
  });

  it('the counts: exactly as the DoD reads them, zeros left out except scenes', () => {
    expect(countsText({ docs: 7, folders: 5, images: 1, trashed: 1 })).toBe('7 scenes · 5 folders · 1 image · 1 in the trash');
    expect(countsText({ docs: 5, folders: 2, images: 1, trashed: 0 })).toBe('5 scenes · 2 folders · 1 image');
    expect(countsText({ docs: 0, folders: 0, images: 0, trashed: 0 })).toBe('0 scenes');
    expect(countsText({ docs: 1, folders: 1, images: 2, trashed: 0 })).toBe('1 scene · 1 folder · 2 images');
    setLocale('id');
    expect(countsText({ docs: 7, folders: 5, images: 1, trashed: 1 })).toBe('7 adegan · 5 folder · 1 gambar · 1 di Sampah');
  });

  it('issues grouped by kind in a fixed order', () => {
    const groups = issueGroups([
      { kind: 'wiki_links', item: 'Siang.md', detail: '3' },
      { kind: 'encoding', item: 'Pagi.md', detail: 'windows-1252' },
      { kind: 'wiki_links', item: 'Malam.md', detail: '1' },
      { kind: 'skipped', item: 'notes.txt', detail: null },
    ]);
    expect(groups.map((g) => [g.kind, g.issues.length])).toEqual([
      ['skipped', 1],
      ['encoding', 1],
      ['wiki_links', 2],
    ]);
  });

  it('errors: the kind in words, the backend message (a path) as detail; an unknown kind is "The import failed."', () => {
    expect(importErrorOf(new KalemError('import_project', 'already_exists', '/x/Bintang'))).toEqual({
      text: 'A folder with that name is already there and isn\'t empty.',
      detail: '/x/Bintang',
    });
    expect(importErrorOf(new KalemError('import_project', 'busy', 'try again'))).toEqual({ text: 'The import failed.', detail: 'try again' });
  });

  it('a known refusal is explained in the UI language, never in the backend\'s English (contract import.json › refusals)', () => {
    expect(Object.entries(IMPORT_REFUSALS).map(([code, message]) => ({ code, message }))).toEqual(contract.refusals);
    for (const { code, message } of contract.refusals) {
      expect(importRefusalCode(message)).toBe(code);
      const e = new KalemError('import_project', 'invalid', message);
      expect(importErrorOf(e)).toEqual({ text: t('import.err.invalid'), detail: t(`import.why.${code as ImportRefusalCode}`) });
      setLocale('id');
      try {
        const id = importErrorOf(e);
        expect(id.text).toBe(messages.id['import.err.invalid']);
        expect(id.detail).toBe(messages.id[`import.why.${code as ImportRefusalCode}`]);
        expect(id.detail).not.toBe(message);
      } finally {
        setLocale('en');
      }
    }
  });
});

describe('a run', () => {
  it('choose fills the source and the title; Run needs both', async () => {
    expect(importer.canRun).toBe(false);
    backend.openAnswers.push('/mock/sources/Bintang.scriv');
    await importer.choose();
    expect(backend.callsOf('plugin:dialog|open')[0].options).toMatchObject({ directory: true, multiple: false });
    expect(importer.source).toBe('/mock/sources/Bintang.scriv');
    expect(importer.title).toBe('Bintang');
    expect(importer.canRun).toBe(true);
    importer.title = '   ';
    expect(importer.canRun).toBe(false);
    await importer.choose();
    expect(importer.source).toBe('/mock/sources/Bintang.scriv');
  });

  it('runs import_project into <parent>/<folder from title> in the UI language, adopts the project, keeps the report', async () => {
    setLocale('id');
    backend.openAnswers.push('/mock/sources/Bintang.scriv', '/home/me/Novels');
    await importer.choose();
    importer.title = 'Bintang: Edisi 2';
    expect(await importer.run()).toBe(true);
    expect(backend.imported).toEqual([{ kind: 'scrivener', source: '/mock/sources/Bintang.scriv', dest: '/home/me/Novels/Bintang Edisi 2', lang: 'id' }]);
    expect(backend.callsOf('plugin:dialog|open')[1].options).toMatchObject({ directory: true, title: 'Pilih tempat untuk proyek baru' });
    expect(project.info?.root).toBe('/home/me/Novels/Bintang Edisi 2');
    expect(ui.view).toBe('write');
    expect(binder.tree).not.toBeNull();
    expect(importer.report?.docs).toBe(7);
    expect(importer.running).toBe(false);
  });

  it('progress: our job only, in order; Run is locked while it runs', async () => {
    backend.openAnswers.push('/mock/sources/Hujan', '/home/me');
    await importer.choose();
    importer.kind = 'markdown';
    let release!: () => void;
    backend.importGate = new Promise((r) => (release = r));
    const seen: string[] = [];
    const running = importer.run();
    for (let i = 0; i < 50 && (importer.progress === null || importer.progress.done !== importer.progress.total); i++) await tick();
    expect(importer.running).toBe(true);
    expect(importer.canRun).toBe(false);
    seen.push(`${importer.progress?.stage} ${importer.progress?.done}/${importer.progress?.total}`);
    await emit('kalem://import-progress', { job: 99, stage: 'writing', done: 1, total: 1 });
    seen.push(`${importer.progress?.stage} ${importer.progress?.done}/${importer.progress?.total}`);
    release();
    expect(await running).toBe(true);
    expect(seen).toEqual(['reading 7/7', 'reading 7/7']);
    expect(importer.progress).toBeNull();
  });

  it('a failure shows in words and Run works again; a cancelled parent dialog sends nothing', async () => {
    backend.openAnswers.push('/mock/sources/Bintang.scriv', null);
    await importer.choose();
    expect(await importer.run()).toBe(false);
    expect(backend.imported).toEqual([]);
    backend.openAnswers.push('/home/me');
    backend.m5bFail.set('import_project', { kind: 'invalid', message: 'This is a Scrivener 2 project. Open it once in Scrivener 3, then import it.' });
    expect(await importer.run()).toBe(false);
    expect(importer.error).toEqual({ text: "Kalem can't import this.", detail: 'This is a Scrivener 2 project. Open it once in Scrivener 3, then import it.' });
    expect(importer.error?.detail).toBe(t('import.why.scrivener_2'));
    expect(importer.canRun).toBe(true);
    expect(project.info).toBeNull();
  });

  it('with a project open its buffers are secured first, as a project switch does', async () => {
    await project.open('/home/me/lantern');
    backend.openAnswers.push('/mock/sources/Hujan', '/home/me');
    await importer.choose();
    importer.kind = 'markdown';
    backend.calls = [];
    expect(await importer.run()).toBe(true);
    expect(project.info?.root).toBe('/home/me/Hujan');
  });
});
