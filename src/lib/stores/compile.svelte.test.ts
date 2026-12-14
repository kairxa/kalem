import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { emit } from '@tauri-apps/api/event';
import { clearMocks } from '@tauri-apps/api/mocks';
import { setLocale } from '../i18n';
import { KalemError, type BinderTree } from '../ipc';
import { TestBackend, sampleTree } from '../test/mock-adapter';
import { binder } from './binder.svelte';
import { comicDocsInScope, compile, compileErrorText, writeCause, countText, defaultPath, folderOptions, scopeCount, scopeOf, scopeValue, USES, warningText } from './compile.svelte';
import { editorSession } from './editorSession.svelte';
import { project } from './project.svelte';
import { ui } from './ui.svelte';

let backend: TestBackend;
const flush = async () => {
  for (let i = 0; i < 20; i++) await Promise.resolve();
};
const cmds = () => backend.calls.map((c) => c.cmd);

beforeEach(async () => {
  backend = new TestBackend().install();
  ui.reset();
  await project.open('/home/me/lantern');
  await flush();
});

afterEach(() => {
  compile.reset();
  editorSession.reset();
  binder.reset();
  project.info = null;
  ui.reset();
  clearMocks();
  vi.restoreAllMocks();
  setLocale('en');
});

describe('the sheet’s drafts', () => {
  it('opens on last (PDF when null) with that preset; fonts lazily, Libertinus Serif not twice', async () => {
    backend.systemFonts = [
      { family: 'DejaVu Serif', monospace: false },
      { family: 'Libertinus Serif', monospace: false },
    ] as never;
    await compile.load();
    expect(compile.format).toBe('pdf');
    expect(compile.preset).toMatchObject({ format: 'pdf', page: 'a5', running_heads: true });
    await flush();
    expect(compile.fonts).toEqual(['DejaVu Serif']);
    await backend.editCompile((c) => (c.last = 'docx'));
    await compile.load();
    expect(compile.format).toBe('docx');
    expect(compile.preset?.font).toBe('Times New Roman');
  });

  it('keeps each format’s edits until the sheet closes, with no IPC', async () => {
    await compile.load();
    await flush();
    const before = backend.calls.length;
    compile.update({ page: 'trade' });
    compile.setFormat('docx');
    expect(compile.preset?.page).toBe('a4');
    compile.setFormat('pdf');
    expect(compile.preset?.page).toBe('trade');
    expect(backend.calls.length).toBe(before);
    compile.close();
    await compile.load();
    expect(compile.preset?.page).toBe('a5');
  });
});

describe('a run', () => {
  it('flushes, saves the config once (last null → pdf), asks where, then compiles', async () => {
    const order: string[] = [];
    vi.spyOn(editorSession, 'flushAll').mockImplementation(async () => {
      order.push('flush');
      return true;
    });
    await compile.load();
    backend.calls.length = 0;
    expect(await compile.run()).toBe(true);
    order.push(...cmds().filter((c) => ['compile_config_set', 'plugin:dialog|save', 'compile'].includes(c)));
    expect(order).toEqual(['flush', 'compile_config_set', 'plugin:dialog|save', 'compile']);
    expect((await backend.config()).last).toBe('pdf');
    const dialog = backend.callsOf('plugin:dialog|save')[0] as { options: { defaultPath: string; filters: { extensions: string[] }[] } };
    expect(dialog.options.defaultPath).toBe('/home/me/The Lantern Ferry.pdf');
    expect(dialog.options.filters[0].extensions).toEqual(['pdf']);
    expect(backend.compiled).toEqual([{ preset: (await backend.config()).presets[4], path: '/home/me/The Lantern Ferry.pdf' }]);
    expect(ui.compileOpen).toBe(false);
  });

  it('saves the config only when the run’s preset, the author or last changed (another format’s draft stays a draft)', async () => {
    await compile.load();
    await compile.run();
    await compile.load();
    backend.calls.length = 0;
    compile.setFormat('docx');
    compile.update({ page: 'letter' });
    compile.setFormat('pdf');
    await compile.run();
    expect(cmds()).not.toContain('compile_config_set');
    expect((await backend.config()).presets.find((p) => p.format === 'docx')!.page).toBe('a4');
    await compile.load();
    backend.calls.length = 0;
    compile.author = '  Ayu Lestari ';
    await compile.run();
    expect(backend.callsOf('compile_config_set')).toHaveLength(1);
    expect((await backend.config()).author).toBe('Ayu Lestari');
    await compile.load();
    backend.calls.length = 0;
    compile.update({ scope: scopeOf('folder:ch1') });
    await compile.run();
    expect((await backend.config()).presets[4].scope).toEqual({ kind: 'folder', id: 'ch1' });
  });

  it('M6a: comments and suggestions go into the preset, the saved config and the compile', async () => {
    await backend.editCompile((c) => (c.last = 'docx'));
    await compile.load();
    backend.calls.length = 0;
    compile.update({ comments: 'keep', suggestions: 'marked' });
    expect(compile.preset).toMatchObject({ format: 'docx', comments: 'keep', suggestions: 'marked' });
    await compile.run();
    expect(backend.callsOf('compile_config_set')).toHaveLength(1);
    const docx = (await backend.config()).presets.find((p) => p.format === 'docx')!;
    expect(docx).toMatchObject({ comments: 'keep', suggestions: 'marked' });
    expect(backend.compiled.at(-1)!.preset).toMatchObject({ format: 'docx', comments: 'keep', suggestions: 'marked' });
  });

  it('a cancelled dialog compiles nothing and the sheet stays', async () => {
    ui.compileOpen = true;
    await compile.load();
    backend.dialogAnswers = [null];
    expect(await compile.run()).toBe(false);
    expect(cmds()).not.toContain('compile');
    expect(ui.compileOpen).toBe(true);
    expect(compile.running).toBe(false);
    expect(compile.error).toBeNull();
  });

  it('shows its own job’s progress and ignores others', async () => {
    await compile.load();
    let release!: () => void;
    backend.compileGate = new Promise((r) => (release = r));
    const running = compile.run();
    await vi.waitFor(() => expect(compile.progress?.done).toBe(4));
    expect(compile.running).toBe(true);
    expect(compile.progress).toMatchObject({ stage: 'reading', done: 4, total: 4 });
    await emit('kalem://compile-progress', { job: 99, stage: 'reading', done: 0, total: 50 });
    await emit('kalem://compile-progress', { job: 99, stage: 'writing', done: 50, total: 50 });
    await flush();
    expect(compile.progress).toMatchObject({ job: 1, done: 4, total: 4 });
    release();
    expect(await running).toBe(true);
    expect(compile.progress).toBeNull();
    expect(compile.running).toBe(false);
  });

  it('closing and reopening while running preserves running, active format/scope, and progress', async () => {
    await compile.load();
    compile.setFormat('docx');
    compile.update({ scope: { kind: 'folder', id: 'ch1' } });
    let release!: () => void;
    backend.compileGate = new Promise((r) => (release = r));
    const running = compile.run();
    await vi.waitFor(() => expect(compile.progress?.done).toBe(2));
    await emit('kalem://compile-progress', { job: 1, stage: 'writing', done: 2, total: 2 });
    await flush();
    expect(compile.progress).toEqual({ job: 1, stage: 'writing', done: 2, total: 2 });
    expect(compile.activeJob).toEqual({ format: 'docx', scope: { kind: 'folder', id: 'ch1' }, scopeLabel: 'Chapter 1' });
    compile.close();
    expect(compile.running).toBe(true);
    expect(compile.activeJob).toEqual({ format: 'docx', scope: { kind: 'folder', id: 'ch1' }, scopeLabel: 'Chapter 1' });
    expect(compile.progress).toEqual({ job: 1, stage: 'writing', done: 2, total: 2 });
    await compile.load();
    expect(compile.running).toBe(true);
    expect(compile.format).toBe('docx');
    expect(compile.preset?.scope).toEqual({ kind: 'folder', id: 'ch1' });
    expect(compile.activeJob).toEqual({ format: 'docx', scope: { kind: 'folder', id: 'ch1' }, scopeLabel: 'Chapter 1' });
    expect(compile.progress).toEqual({ job: 1, stage: 'writing', done: 2, total: 2 });
    release();
    expect(await running).toBe(true);
    expect(compile.running).toBe(false);
    expect(compile.activeJob).toBeNull();
    expect(compile.progress).toBeNull();
  });

  it('success: a quiet toast with the file name and the warnings in words; Show in folder reveals the file', async () => {
    await compile.load();
    backend.editOnDisk('s1', 'The ferry was late.\n\n![](gone-a.png)\n\n![](gone-b.png)');
    compile.update({ font: 'EB Garamond' });
    await compile.run();
    const toast = ui.toasts.at(-1)!;
    expect(toast.kind).toBe('info');
    expect(toast.text).toBe(
      'Compiled “The Lantern Ferry.pdf” The font “EB Garamond” isn\'t installed here, so Libertinus Serif was used. 2 images couldn\'t be included.',
    );
    expect(toast.action?.label).toBe('Show in folder');
    toast.action!.run();
    await flush();
    expect(backend.revealed).toEqual(['/home/me/The Lantern Ferry.pdf']);
  });

  it('a failure stays in the sheet (no error toast) and the next run works', async () => {
    ui.compileOpen = true;
    await compile.load();
    vi.spyOn(console, 'warn').mockImplementation(() => {});
    backend.compileQueue = [{ kind: 'io', message: 'disk full' }];
    expect(await compile.run()).toBe(false);
    expect(compile.error).toBe("Couldn't save the PDF file: the disk is full. Free some space, then compile again.");
    expect(ui.toasts.filter((x) => x.kind === 'error')).toEqual([]);
    expect(ui.compileOpen).toBe(true);
    expect(compile.running).toBe(false);
    expect(await compile.run()).toBe(true);
    expect(compile.error).toBeNull();
  });

  it('switching projects while a compile is running does not overlay Project A onto Project B or close Project B’s sheet', async () => {
    await compile.load();
    compile.setFormat('docx');
    compile.update({ scope: { kind: 'folder', id: 'ch1' } });
    let release!: () => void;
    backend.compileGate = new Promise((r) => (release = r));
    const running = compile.run();
    await vi.waitFor(() => expect(compile.progress?.done).toBe(2));

    compile.close();
    expect(await project.create('/home/me', 'Harbour')).toBe(true);
    await flush();
    expect(compile.running).toBe(false);
    expect(compile.activeJob).toBeNull();
    expect(compile.progress).toBeNull();

    ui.compileOpen = true;
    await compile.load();
    expect(compile.format).toBe('pdf');
    expect(compile.running).toBe(false);
    expect(compile.activeJob).toBeNull();
    expect(compile.preset?.scope).toEqual({ kind: 'manuscript' });

    await emit('kalem://compile-progress', { job: 1, stage: 'writing', done: 2, total: 2 });
    await flush();
    expect(compile.progress).toBeNull();

    release();
    expect(await running).toBe(true);
    expect(ui.compileOpen).toBe(true);
    expect(compile.running).toBe(false);
  });
});

describe('a scope that is gone, an empty scope, errors in words (M5a review)', () => {
  it('a saved folder that is gone falls back to the whole manuscript, and the sheet says so', async () => {
    await backend.editCompile((cfg) => {
      cfg.presets.find((p) => p.format === 'pdf')!.scope = { kind: 'folder', id: 'gone0001' };
      cfg.presets.find((p) => p.format === 'md')!.scope = { kind: 'folder', id: 'ch1' };
      cfg.presets.find((p) => p.format === 'html')!.scope = { kind: 'collection', id: 'nocoll01' };
    });
    ui.compileOpen = true;
    await compile.load();
    expect(compile.drafts!.pdf.scope).toEqual({ kind: 'manuscript' });
    expect(compile.drafts!.html.scope).toEqual({ kind: 'manuscript' });
    expect(compile.drafts!.md.scope).toEqual({ kind: 'folder', id: 'ch1' });
    expect([...compile.scopeGone].sort()).toEqual(['html', 'pdf']);
    expect(compile.count).toEqual({ docs: 4, excluded: 0 });
    compile.update({ scope: { kind: 'folder', id: 'ch2' } });
    expect(compile.scopeGone).toEqual(['html']);
    const ch2 = binder.tree!.manuscript.children[1];
    binder.tree = { ...binder.tree!, manuscript: { ...binder.tree!.manuscript, children: binder.tree!.manuscript.children.filter((c) => c !== ch2) } };
    compile.fixScopes();
    expect(compile.drafts!.pdf.scope).toEqual({ kind: 'manuscript' });
    expect(compile.scopeGone).toContain('pdf');
  });

  it('a scope with nothing to compile: run() does nothing (no dialog, no compile)', async () => {
    ui.compileOpen = true;
    await compile.load();
    compile.update({ scope: { kind: 'folder', id: 'ch2' } });
    const ch2 = binder.tree!.manuscript.children[1];
    ch2.children[0].compile = false;
    binder.tree = { ...binder.tree! };
    expect(compile.count).toEqual({ docs: 0, excluded: 1 });
    expect(compile.nothing).toBe(true);
    const before = backend.calls.length;
    expect(await compile.run()).toBe(false);
    expect(backend.calls.slice(before).map((c) => c.cmd)).toEqual([]);
  });

  it('alpha.2 (U8): a failed write says which file and, for the usual causes, what to do', () => {
    const err = (kind: 'io' | 'busy', message: string) => new KalemError('compile', kind, message);
    const locked = "Couldn't save the PDF file: the file is open in another app. Close it there, then compile again.";
    expect(compileErrorText(err('busy', 'file is busy (held by another program): C:\\Books\\Novel.pdf'), 'pdf')).toBe(locked);
    expect(compileErrorText(err('io', 'C:\\Books\\Novel.pdf: The process cannot access the file because it is being used by another process. (os error 32)'), 'pdf')).toBe(locked);
    const full = "Couldn't save the DOCX file: the disk is full. Free some space, then compile again.";
    expect(compileErrorText(err('io', '/Volumes/USB/Novel.docx: No space left on device (os error 28)'), 'docx')).toBe(full);
    expect(compileErrorText(err('io', 'D:\\Novel.docx: There is not enough space on the disk. (os error 112)'), 'docx')).toBe(full);
    const denied = "Couldn't save the EPUB file: Kalem can't write to that folder. Choose another one.";
    expect(compileErrorText(err('io', '/Library/Novel.epub: Permission denied (os error 13)'), 'epub')).toBe(denied);
    expect(compileErrorText(err('io', 'C:\\Program Files\\Novel.epub: Access is denied. (os error 5)'), 'epub')).toBe(denied);
    expect(compileErrorText(err('io', '/Volumes/CD/Novel.epub: Read-only file system (os error 30)'), 'epub')).toBe(denied);
    expect(compileErrorText(err('io', 'Input/output error (os error 5x)'), 'md')).toBe("Couldn't save the Markdown file: the file couldn't be written (input/output error (os error 5x)).");
    expect(compileErrorText(err('io', 'The request is not supported. (os error 50)'), 'html')).toContain('the file couldn');
    expect(writeCause('io', 'i/o error at /media/usb/Novel.pdf: Input/output error (os error 5)', false)).toBeNull();
    expect(writeCause('io', 'D:\\Novel.pdf: Akses ditolak. (os error 5)', true)).toBe('compile.errDenied');
    expect(writeCause('io', 'D:\\Novel.pdf: Proses tidak dapat mengakses file karena sedang digunakan oleh proses lain. (os error 32)', true)).toBe('compile.errLocked');
    expect(writeCause('io', 'D:\\Novel.pdf: Ruang disk tidak cukup. (os error 112)', true)).toBe('compile.errDiskFull');
    expect(writeCause('io', 'x (os error 13)', true)).toBeNull();
    setLocale('id');
    expect(compileErrorText(err('io', 'No space left on device (os error 28)'), 'pdf')).toBe('Gagal menyimpan file PDF: disknya penuh. Kosongkan sedikit ruang, lalu kompilasi lagi.');
    setLocale('en');
  });

  it('errors are in the UI language by kind; the backend text stays only as detail', () => {
    const err = (kind: 'invalid' | 'not_found' | 'io' | 'busy', message: string) => new KalemError('compile', kind, message);
    expect(compileErrorText(err('invalid', 'nothing to compile'))).toBe("Couldn't compile: there's nothing to compile here.");
    expect(compileErrorText(err('invalid', "a compiled file can't go inside the project's manuscript/ folder"))).toBe(
      "Couldn't compile: an exported file can't be saved inside the project's internal folders (manuscript, trash, codex, templates, _assets, .kalem, research) or overwrite project config files.",
    );
    expect(compileErrorText(err('not_found', 'no folder fnfawyer'))).toBe("Couldn't compile: the part or collection to compile is gone.");
    expect(compileErrorText(err('io', 'disk full'))).toBe("Couldn't compile: the disk is full. Free some space, then compile again.");
    expect(compileErrorText(err('io', 'the drive went away'))).toBe("Couldn't compile: the file couldn't be written (the drive went away).");
    expect(compileErrorText(err('busy', 'held'))).toBe("Couldn't compile: the file is open in another app. Close it there, then compile again.");
    setLocale('id');
    expect(compileErrorText(err('invalid', 'nothing to compile'))).toBe('Kompilasi gagal: tidak ada yang bisa dikompilasi di sini.');
    expect(compileErrorText(err('not_found', 'no folder fnfawyer'))).not.toContain('fnfawyer');
  });
});

describe('helpers', () => {
  const tree = (): BinderTree => {
    const t = sampleTree();
    const [ch1, ch2, s4] = t.manuscript.children;
    ch1.children[1].compile = false;
    ch2.compile = false;
    s4.doc_type = 'vn';
    return t;
  };

  it('scopeCount: manuscript, a folder (its own flag ignored), a collection (trashed ids not counted)', () => {
    expect(scopeCount(tree(), { kind: 'manuscript' })).toEqual({ docs: 1, excluded: 3 });
    expect(scopeCount(tree(), { kind: 'folder', id: 'ch2' })).toEqual({ docs: 1, excluded: 0 });
    expect(scopeCount(tree(), { kind: 'folder', id: 'ch1' })).toEqual({ docs: 1, excluded: 1 });
    expect(scopeCount(tree(), { kind: 'folder', id: 'gone' })).toBeNull();
    expect(scopeCount(tree(), { kind: 'collection', id: 'c' }, ['s1', 's3', 'trashed'])).toEqual({ docs: 1, excluded: 1 });
    expect(scopeCount(tree(), { kind: 'collection', id: 'c' }, null)).toBeNull();
  });

  it('M6a: comments_skipped is worded as comments (not images), in both languages', () => {
    expect(warningText({ kind: 'comments_skipped', count: 2 })).toBe('2 comments inside footnotes were left out.');
    expect(warningText({ kind: 'images_skipped', count: 2 })).toBe("2 images couldn't be included.");
    setLocale('id');
    expect(warningText({ kind: 'comments_skipped', count: 1 })).toBe('1 komentar di dalam catatan kaki dilewati.');
  });

  it('M6a: only DOCX and Markdown can keep comments; suggestions everywhere', () => {
    expect(['md', 'html', 'docx', 'epub', 'pdf'].filter((f) => USES.comments(f as never))).toEqual(['md', 'docx']);
  });

  it('countText, warningText and scope values', () => {
    expect(countText({ docs: 12, excluded: 2 })).toBe('12 scenes · 2 left out');
    expect(countText({ docs: 3, excluded: 0 })).toBe('3 scenes');
    setLocale('id');
    expect(countText({ docs: 12, excluded: 2 })).toBe('12 adegan · 2 dilewati');
    expect(warningText({ kind: 'images_skipped', count: 1 })).toContain('1 gambar');
    expect(scopeValue({ kind: 'collection', id: 'abc' })).toBe('collection:abc');
    expect(scopeOf('folder:x1')).toEqual({ kind: 'folder', id: 'x1' });
    expect(scopeOf('manuscript')).toEqual({ kind: 'manuscript' });
  });

  it('folderOptions lists every manuscript folder in binder order with its depth', () => {
    const t = sampleTree();
    t.manuscript.children[0].children.push({ ...t.manuscript.children[1], id: 'sub', title: 'Sub', children: [] });
    expect(folderOptions(t).map((f) => [f.id, f.depth])).toEqual([
      ['ch1', 0],
      ['sub', 1],
      ['ch2', 0],
    ]);
  });

  it('comicDocsInScope lists comic docs even with leaf compile:false while respecting folder exclusions', () => {
    const t = sampleTree();
    t.manuscript.children[0].children[0].doc_type = 'comic';
    t.manuscript.children[0].children[0].compile = false;
    t.manuscript.children[1].compile = false;
    t.manuscript.children[1].children[0].doc_type = 'comic';
    t.manuscript.children[1].children[0].compile = false;
    t.manuscript.children[2].doc_type = 'comic';
    t.manuscript.children[2].compile = false;
    expect(comicDocsInScope(t, { kind: 'manuscript' }).map((d) => d.id)).toEqual(['s1', 's4']);
    expect(comicDocsInScope(t, { kind: 'folder', id: 'ch1' }).map((d) => d.id)).toEqual(['s1']);
    expect(comicDocsInScope(t, { kind: 'folder', id: 'ch2' }).map((d) => d.id)).toEqual(['s3']);
    expect(comicDocsInScope(t, { kind: 'collection', id: 'c' }, ['s4', 's3', 's1', 'trashed']).map((d) => d.id)).toEqual(['s4', 's1']);
    expect(comicDocsInScope(t, { kind: 'collection', id: 'c' }, null)).toEqual([]);
  });

  it('defaultPath: the project folder’s parent, its separator kept, the title made a file name', () => {
    expect(defaultPath('/home/me/lantern', 'Kapal Lentera · The Lantern Ferry', 'pdf')).toBe('/home/me/Kapal Lentera · The Lantern Ferry.pdf');
    expect(defaultPath('C:\\Users\\kai\\Novels\\Lantern', 'A: B?', 'docx')).toBe('C:\\Users\\kai\\Novels\\A B.docx');
    expect(defaultPath('/home/me/lantern/', 'T', 'md')).toBe('/home/me/T.md');
  });
});
