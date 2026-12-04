import { MOCK_IMAGES } from '../../src/dev/mock-images';
import { expect, test } from '../fixtures';

test.beforeEach(async ({ page }) => {
  await page.goto('/');
  await page.waitForFunction(() => !!window.__kalemMock);
});

test('every wrapper round-trips through mockIPC', async ({ page, guard }) => {
  guard.allow(/not found: zzzzzzzz|no project is open/);
  const out = await page.evaluate(async () => {
    const { ipc } = window.__kalemMock!.app;
    const m = window.__kalemMock!;
    const recents = await ipc.recentProjects();
    const snap = await ipc.projectOpen(recents[0].path);
    const root = snap.tree.manuscript.id;
    const created = await ipc.nodeCreate(root, 'doc', 'Adegan Baru');
    await ipc.nodeRename(created.id, 'Adegan Baru: Pagi');
    await ipc.nodeRenameFile(created.id);
    await ipc.nodeMove(created.id, root, 0);
    const doc = await ipc.docRead(created.id);
    const w1 = await ipc.docWrite(created.id, 'Halo dunia.\n', doc.hash);
    const meta = await ipc.docSetMeta(created.id, { status: 'draft' });
    await ipc.nodeTrash(created.id);
    const tree = await ipc.nodeRestore(created.id);
    const err = await ipc.docRead('zzzzzzzz').catch((e: { kind: string; cmd: string }) => ({ kind: e.kind, cmd: e.cmd }));
    const disk = m.disk();
    await ipc.binderTree();
    await ipc.projectClose();
    const closed = await ipc.binderTree().catch((e: { kind: string }) => e.kind);
    return {
      recents: recents.length,
      first: tree.manuscript.children.at(-1)!.title,
      w1: w1.kind,
      status: meta.status,
      err,
      onDisk: Object.entries(disk).find(([p]) => p.endsWith('Adegan Baru Pagi.md'))?.[1],
      closed,
    };
  });
  expect(out).toMatchObject({
    recents: 1,
    first: 'Adegan Baru: Pagi',
    w1: 'written',
    status: 'draft',
    err: { kind: 'not_found', cmd: 'doc_read' },
    closed: 'no_project',
  });
  expect(out.onDisk).toMatch(/^---\nid: \w{8}\ntitle: "Adegan Baru: Pagi"\n/);
  expect(out.onDisk).toMatch(/Halo dunia\.\n$/);
});

test('busy, conflict and failNext injection', async ({ page, guard }) => {
  guard.allow(/disk on fire/);
  const out = await page.evaluate(async () => {
    const { ipc } = window.__kalemMock!.app;
    const m = window.__kalemMock!;
    await ipc.projectOpen((await ipc.recentProjects())[0].path);
    const id = m.findId('Cap Pos')!;
    const { hash } = await ipc.docRead(id);
    m.busy(1);
    const busy = await ipc.docWrite(id, 'a', hash);
    m.conflictNext();
    const conflict = await ipc.docWrite(id, 'a', hash);
    const keepMine = conflict.kind === 'conflict' ? await ipc.docWrite(id, 'a', conflict.theirs_hash) : null;
    m.failNext('binder_tree', 'io', 'disk on fire');
    const failed = await ipc.binderTree().catch((e: { kind: string; message: string }) => [e.kind, e.message]);
    return { busy: busy.kind, conflict, keepMine: keepMine?.kind, failed };
  });
  expect(out.busy).toBe('busy');
  expect(out.conflict).toMatchObject({ kind: 'conflict', saved_to: expect.stringMatching(/^\.kalem\/conflicts\//) });
  expect(out.keepMine).toBe('written');
  expect(out.failed).toEqual(['io', 'binder_tree: disk on fire']);
});

test('ExternalChange and ProjectReloaded reach listeners and the IPC log', async ({ page }) => {
  const got = await page.evaluate(async () => {
    const { ipc, onExternalChange, onProjectReloaded } = window.__kalemMock!.app;
    const m = window.__kalemMock!;
    await ipc.projectOpen((await ipc.recentProjects())[0].path);
    const seen: unknown[] = [];
    await onExternalChange((c) => seen.push(c));
    await onProjectReloaded((s) => seen.push({ reloaded: s.project.title }));
    const id = m.findId('Cap Pos')!;
    m.externalEdit(id, 'Diubah di ponsel.\n');
    m.backend.externalProjectChange({ title: 'Judul Baru' });
    await new Promise((r) => setTimeout(r, 50));
    return { seen, logged: window.__kalemIpcLog!.filter((e) => e.type === 'event').length };
  });
  expect(got.seen).toEqual([
    { kind: 'doc_modified', id: expect.any(String), hash: expect.any(String) },
    { kind: 'tree_changed' },
    { reloaded: 'Judul Baru' },
  ]);
  expect(got.logged).toBeGreaterThanOrEqual(2);
});

test('plugin stubs: dialog, store, unknown command', async ({ page }) => {
  const out = await page.evaluate(async () => {
    const invoke = (cmd: string, args?: object) => window.__TAURI_INTERNALS__.invoke(cmd, args);
    window.__kalemMock!.dialog('/tmp/elsewhere');
    const picked = [
      await invoke('plugin:dialog|open', { options: { directory: true } }),
      await invoke('plugin:dialog|open', { options: { directory: true } }),
    ];
    window.__kalemMock!.confirm(false);
    const answer = await invoke('plugin:dialog|message', { message: 'Sure?', buttons: 'YesNo' });
    const rid = await invoke('plugin:store|load', { path: 'settings.json' });
    await invoke('plugin:store|set', { rid, key: 'theme', value: 'dark' });
    const theme = await invoke('plugin:store|get', { rid, key: 'theme' });
    const missing = await invoke('plugin:store|get', { rid, key: 'nope' });
    const unknown = await invoke('no_such_command').catch((e: unknown) => String(e));
    return { picked, answer, theme, missing, unknown };
  });
  expect(out.picked[0]).toBe('/tmp/elsewhere');
  expect(out.picked[1]).toContain('Kapal Lentera');
  expect(out).toMatchObject({
    answer: 'No',
    theme: ['dark', true],
    missing: [null, false],
    unknown: 'command no_such_command not found',
  });
});

test('window plugin: fullscreen, maximise and resize drags change the fake window and are logged', async ({ page }) => {
  const out = await page.evaluate(async () => {
    const invoke = (cmd: string, args?: object) => window.__TAURI_INTERNALS__.invoke(cmd, args);
    const since = window.__kalemMock!.windowCalls().length;
    let resizes = 0;
    const handler = window.__TAURI_INTERNALS__.transformCallback(() => resizes++);
    await invoke('plugin:event|listen', { event: 'tauri://resize', target: { kind: 'Any' }, handler });
    await invoke('plugin:window|set_fullscreen', { label: 'main', value: true });
    const full = await invoke('plugin:window|is_fullscreen', { label: 'main' });
    await invoke('plugin:window|toggle_maximize', { label: 'main' });
    const max = await invoke('plugin:window|is_maximized', { label: 'main' });
    await invoke('plugin:window|start_resize_dragging', { label: 'main', value: 'SouthEast' });
    window.__kalemMock!.setWindow({ maximized: false });
    await new Promise((r) => setTimeout(r, 20));
    return {
      full,
      max,
      state: window.__kalemMock!.window(),
      calls: window.__kalemMock!.windowCalls().slice(since).map((c) => c.cmd),
      logged: window.__kalemIpcLog!.filter((e) => e.cmd.startsWith('plugin:window|')).map((e) => e.cmd),
      resizes,
    };
  });
  expect(out).toMatchObject({ full: true, max: true, state: { fullscreen: true, maximized: false, minimized: false } });
  expect(out.calls.filter((c) => c !== 'is_maximized')).toEqual(['set_fullscreen', 'is_fullscreen', 'toggle_maximize', 'start_resize_dragging']);
  expect(out.calls).toContain('is_maximized');
  expect(out.logged).toContain('plugin:window|set_fullscreen');
  expect(out.logged).toContain('plugin:window|start_resize_dragging');
  expect(out.resizes).toBe(3);
});

test('the mock disk and plugin stores survive a reload; reset() starts over', async ({ page }) => {
  await page.evaluate(async () => {
    const { ipc } = window.__kalemMock!.app;
    await ipc.projectOpen((await ipc.recentProjects())[0].path);
    await ipc.targetsSet({ project: 4242, session: null, unit: 'chars' });
    const invoke = (cmd: string, args?: object) => window.__TAURI_INTERNALS__.invoke(cmd, args);
    const rid = await invoke('plugin:store|load', { path: 'settings.json' });
    await invoke('plugin:store|set', { rid, key: 'theme', value: 'light' });
  });
  await page.reload();
  await page.waitForFunction(() => !!window.__kalemMock);
  const after = await page.evaluate(() => ({
    yaml: window.__kalemMock!.disk()['kalem.yaml'],
    store: window.__kalemMock!.store('settings.json'),
  }));
  expect(after.yaml).toContain('targets: {project: 4242, session: null, unit: chars}');
  expect(after.store).toMatchObject({ theme: 'light' });
  await page.evaluate(() => window.__kalemMock!.reset());
  await page.reload();
  await page.waitForFunction(() => !!window.__kalemMock);
  expect(await page.evaluate(() => window.__kalemMock!.disk()['kalem.yaml'])).toContain('targets: {project: 2000, session: 1000');
  expect(await page.evaluate(() => window.__kalemMock!.store('settings.json'))).toEqual({});
});

test.describe('preset settings', () => {
  test.use({ mockConfig: { settings: { theme: 'light', sessionMode: 'midnight' } } });
  test('mockConfig.settings seeds the settings store', async ({ page }) => {
    const store = await page.evaluate(() => window.__kalemMock!.store('settings.json'));
    expect(store).toMatchObject({ theme: 'light', sessionMode: 'midnight' });
  });
});

test('targets_set and session_status round-trip through the wrappers', async ({ page, guard }) => {
  guard.allow(/a target must be greater than 0/);
  const out = await page.evaluate(async () => {
    const { ipc } = window.__kalemMock!.app;
    await ipc.projectOpen((await ipc.recentProjects())[0].path);
    const info = await ipc.targetsSet({ project: 3000, session: 500, unit: 'words' });
    const zero = await ipc.targetsSet({ project: 0, session: 500, unit: 'words' }).catch((e: { kind: string }) => e.kind);
    const today = await ipc.sessionStatus('midnight');
    const opened = await ipc.sessionStatus('app_opened');
    return { targets: info.targets, zero, today, opened };
  });
  expect(out.targets).toEqual({ project: 3000, session: 500, unit: 'words' });
  expect(out.zero).toBe('invalid');
  expect(out.today).toMatchObject({ mode: 'midnight', since: '2026-10-22T00:00:00+07:00', session: { words: 216 } });
  expect(out.opened).toMatchObject({ mode: 'app_opened', since: '2026-10-22T21:14:00+07:00', session: { words: 0, chars: 0 } });
});

test('M2: collections, fields and COLLECTIONS_CHANGED round-trip through the wrappers', async ({ page, guard }) => {
  guard.allow(/collection_preview rejected: .*invalid/);
  const out = await page.evaluate(async () => {
    const { ipc, onCollectionsChanged } = window.__kalemMock!.app;
    const m = window.__kalemMock!;
    const snap = await ipc.projectOpen((await ipc.recentProjects())[0].path);
    const listed = await ipc.collectionsList();
    const saved = await ipc.collectionSave({ id: '', name: 'Uji', kind: 'manual', color: 'ai', items: [], query: null });
    const evalKai = await ipc.collectionEval('kaiscene');
    const preview = await ipc.collectionPreview({ text: null, regex: false, case: false, scope: [], filters: { status: ['draft'] } });
    const bad = await ipc
      .collectionPreview({ text: '(', regex: true, case: false, scope: [], filters: {} })
      .catch((e: { kind: string }) => e.kind);
    const afterDelete = await ipc.collectionDelete(saved.id);
    const info = await ipc.fieldsSet([...snap.project.fields, { key: 'cuaca', name: 'Cuaca', type: 'text', options: [], reserved: false }]);
    const got: unknown[] = [];
    const un = await onCollectionsChanged((list) => got.push(list));
    m.externalCollectionsEdit(null);
    await new Promise((r) => setTimeout(r, 50));
    un();
    return {
      listed: listed.map((c) => c.id),
      saved: saved.collections.length,
      evalKai: evalKai.length,
      preview: preview.length,
      bad,
      afterDelete: afterDelete.length,
      fields: info.fields.at(-1)?.key,
      yaml: m.disk()['kalem.yaml'].includes('  cuaca: { type: text, name: Cuaca }\n'),
      event: got,
    };
  });
  expect(out).toEqual({
    listed: ['needsrev', 'kaiscene'],
    saved: 3,
    evalKai: 2,
    preview: 2,
    bad: 'invalid',
    afterDelete: 2,
    fields: 'cuaca',
    yaml: true,
    event: [[]],
  });
});

test('M4: Codex, mentions, templates and names round-trip through the wrappers; events reach listeners', async ({ page }) => {
  const out = await page.evaluate(async () => {
    const { ipc, onCodexChanged, onMentionsUpdated } = window.__kalemMock!.app;
    const m = window.__kalemMock!;
    const info = await ipc.namesInfo();
    const names = await ipc.namesGenerate({ cultures: ['ja'], gender: 'any', commonness: 'any', count: 5, mix: false, seed: 1, fixed: null });
    await ipc.projectOpen((await ipc.recentProjects())[0].path);
    const list = await ipc.codexList();
    const patterns = await ipc.codexPatterns();
    const kai = await ipc.mentions('kaiasano');
    const templates = await ipc.templatesList();
    const codexEvents: unknown[] = [];
    const mentionEvents: unknown[] = [];
    const un1 = await onCodexChanged((l) => codexEvents.push(l.length));
    const un2 = await onMentionsUpdated((p) => mentionEvents.push(p.entries));
    const made = await ipc.codexCreate('character', null, 'Clerk', [{ text: 'clerk', case: 'auto', disabled: false }], null);
    const set = await ipc.codexSet(made.id, { summary: 'Sells tickets.' });
    const fromName = await ipc.codexFromName(names[0]);
    const saved = await ipc.templateSave('kaiasano', 'Sailor');
    const short = await ipc.namesShortlistSet([names[0], names[1]]);
    const shortBack = await ipc.namesShortlist();
    m.externalCodexEdit('codex/items/Rope.md', '---\ntitle: Rope\n---\n');
    await new Promise((r) => setTimeout(r, 50));
    un1();
    un2();
    return {
      cultures: info.cultures.length > 0,
      names: names.length,
      list: list.length,
      patterns: patterns.length > list.length,
      kai: kai.map((x) => x.title),
      templates: templates.map((t) => t.id),
      created: made.entries.some((e) => e.title === 'Clerk'),
      summary: set.summary,
      fromName: fromName.entries.length,
      saved: saved.some((t) => t.id === 'templates/Sailor.md'),
      short: short.length,
      shortBack: shortBack.map((n) => n.display),
      shortFile: m.disk()['.kalem/names-shortlist.yaml'].split('\n').length - 1,
      codex: m.codex().length,
      codexEvents,
      mentionEvents,
    };
  });
  expect(out).toMatchObject({
    cultures: true,
    names: 5,
    list: 7,
    patterns: true,
    kai: ['Platform at Dusk', 'Lanterns on the Water', 'Cap Pos'],
    templates: ['builtin:character', 'builtin:place', 'builtin:item', 'builtin:lore'] ,
    created: true,
    summary: 'Sells tickets.',
    fromName: 9,
    saved: true,
    short: 2,
    shortFile: 2,
    codex: 10,
    codexEvents: [10],
  });
  expect(out.mentionEvents[0]).toEqual([expect.any(String)]);
});

test('M5a: compile round-trips through the wrappers; the save dialog answers its default path and is logged; hold/release; progress reaches listeners', async ({ page, guard }) => {
  guard.allow(/compile_reveal rejected/);
  const out = await page.evaluate(async () => {
    const { ipc, onCompileProgress } = window.__kalemMock!.app;
    const m = window.__kalemMock!;
    const invoke = (cmd: string, args?: object) => window.__TAURI_INTERNALS__.invoke(cmd, args);
    await ipc.projectOpen((await ipc.recentProjects())[0].path);
    const cfg = await ipc.compileConfig();
    cfg.last = 'epub';
    cfg.author = 'Ayu';
    const saved = await ipc.compileConfigSet(cfg);
    const yaml = m.disk()['kalem.yaml'];
    const suggested = await invoke('plugin:dialog|save', { options: { defaultPath: '/o/Book.epub', filters: [{ name: 'EPUB', extensions: ['epub'] }] } });
    m.dialog('/o/other.epub');
    const queued = await invoke('plugin:dialog|save', { options: { defaultPath: '/o/Book.epub' } });
    m.dialog(null);
    const cancelled = await invoke('plugin:dialog|save', { options: { defaultPath: '/o/Book.epub' } });
    const logged = (window.__kalemIpcLog ?? []).filter((e) => e.cmd === 'plugin:dialog|save').map((e) => e.args);
    const seen: string[] = [];
    const un = await onCompileProgress((p) => seen.push(`${p.stage}:${p.job}`));
    m.holdCompile();
    let finished = false;
    const run = ipc.compile(saved.presets[3], '/o/Book.epub').then((r) => ((finished = true), r));
    await new Promise((r) => setTimeout(r, 150));
    const heldWhile = { finished, stages: [...new Set(seen.map((s) => s.split(':')[0]))] };
    m.releaseCompile();
    const result = await run;
    await new Promise((r) => setTimeout(r, 50));
    un();
    const reveal = await ipc.compileReveal('/o/Book.epub');
    const revealMissing = await ipc.compileReveal('/o/none.epub').catch((e: { kind: string }) => e.kind);
    return { saved, yaml, suggested, queued, cancelled, logged, heldWhile, result, seen, compiled: m.compiled().map((c) => c.path), revealed: m.revealed(), reveal, revealMissing };
  });
  expect(out.saved.author).toBe('Ayu');
  expect(out.saved.last).toBe('epub');
  expect(out.yaml).toContain('author: Ayu\n');
  expect(out.yaml).toContain('  last: epub\n');
  expect([out.suggested, out.queued, out.cancelled]).toEqual(['/o/Book.epub', '/o/other.epub', null]);
  expect(out.logged).toHaveLength(3);
  expect(out.logged[0]).toMatchObject({ options: { defaultPath: '/o/Book.epub', filters: [{ extensions: ['epub'] }] } });
  expect(out.heldWhile).toEqual({ finished: false, stages: ['reading'] });
  expect(out.result).toMatchObject({ path: '/o/Book.epub', format: 'epub', pages: null });
  expect(out.seen.at(-2)).toMatch(/^writing:/);
  expect(out.seen.at(-1)).toMatch(/^done:/);
  expect(out.compiled).toEqual(['/o/Book.epub']);
  expect(out.revealed).toEqual(['/o/Book.epub']);
  expect(out.reveal).toBeNull();
  expect(out.revealMissing).toBe('not_found');
});

test('M5b: assets, trash and import round-trip through the wrappers; convertFileSrc answers data: URLs and is logged; ASSETS_CHANGED and IMPORT_PROGRESS reach listeners', async ({ page, guard }) => {
  guard.allow(/trash_delete rejected/);
  const out = await page.evaluate(async (b64: string) => {
    const { ipc, onAssetsChanged, onImportProgress } = window.__kalemMock!.app;
    const m = window.__kalemMock!;
    const recents = await ipc.recentProjects();
    await ipc.projectOpen(recents[0].path);
    const none = await ipc.assetsList();
    const added = await ipc.assetAdd('Small One.png', b64);
    const again = await ipc.assetAdd('other.png', b64);
    const listed = await ipc.assetsList();
    const changed: string[][] = [];
    const offA = await onAssetsChanged((list) => changed.push(list.map((a) => a.path)));
    m.externalAsset('_assets/extra-000000000000.png', { b64 });
    await new Promise((r) => setTimeout(r, 50));
    const src = (window as unknown as { __TAURI_INTERNALS__: { convertFileSrc: (p: string, protocol?: string) => string } }).__TAURI_INTERNALS__.convertFileSrc(added.asset.path, 'kalem-asset');
    const calls = m.assetSrcCalls();
    const gone = await ipc.trashDelete(m.findId('Cap Pos')!).catch((e: { kind: string }) => e.kind);
    const tree = await ipc.binderTree();
    const emptied = await ipc.trashEmpty();
    const progress: string[] = [];
    const offP = await onImportProgress((p) => progress.push(`${p.stage}:${p.job}`));
    const imported = await ipc.importProject('markdown', '/mock/sources/Hujan', '/mock/new/Hujan', 'en');
    await new Promise((r) => setTimeout(r, 50));
    offA();
    offP();
    return {
      none, added: [added.asset.path, added.deduped], again: [again.asset.path, again.deduped], listed: listed.map((a) => a.path), changed,
      src: src.slice(0, 22), calls, gone, trash: tree.trash.length, emptied: emptied.removed.length, progressFirst: progress[0], progressLast: progress.at(-1),
      imported: [imported.snapshot.project.title, imported.report.docs, imported.snapshot.project.root], disk: Object.keys(m.disk()).filter((p) => p === '.kalem/import-report.md'),
    };
  }, MOCK_IMAGES.small.b64);
  expect(out.none).toEqual([]);
  expect(out.added[1]).toBe(false);
  expect(out.added[0]).toMatch(/^_assets\/small-one-[0-9a-f]{12}\.png$/);
  expect(out.again).toEqual([out.added[0], true]);
  expect(out.listed).toEqual([out.added[0]]);
  expect(out.changed).toEqual([['_assets/extra-000000000000.png', out.added[0]]]);
  expect(out.src).toBe('data:image/png;base64,');
  expect(out.calls).toEqual([out.added[0]]);
  expect(out.gone).toBe('invalid');
  expect(out.emptied).toBe(1);
  expect(out.progressFirst).toBe('reading:1');
  expect(out.progressLast).toBe('done:1');
  expect(out.imported).toEqual(['Hujan', 5, '/mock/new/Hujan']);
  expect(out.disk).toEqual(['.kalem/import-report.md']);
});

test.describe('P2: themes folder and window material', () => {
  test.use({ mockConfig: { themeFiles: [{ file: 'b.json', text: '{"id":"b"}' }, { file: 'A.json', text: '﻿{"id":"a"}' }], vibrancy: 'mica' } });

  test('themes_list, theme_import and theme_remove round-trip through the wrappers; the folder survives a reload; reset() brings back the configured files', async ({ page, guard }) => {
    guard.allow(/theme_import|not_json_ext|theme_remove|not_found/);
    const out = await page.evaluate(async () => {
      const { ipc } = window.__kalemMock!.app;
      const m = window.__kalemMock!;
      const list = await ipc.themesList();
      m.hostThemeFile('/host/My Theme.json', '{"id":"mine"}');
      const imported = await ipc.themeImport('/host/My Theme.json');
      const refused = await ipc.themeImport('relative.json').catch((e: { kind: string; message: string }) => ({ kind: e.kind, message: e.message }));
      return { list, imported, refused, dir: m.themeDir().map((f) => f.file) };
    });
    expect(out.list.dir).toBe('/mock/config/themes');
    expect(out.list.files.map((f) => f.file)).toEqual(['A.json', 'b.json']);
    expect(out.list.files[0]).toMatchObject({ text: '{"id":"a"}', error: null });
    expect(out.imported).toMatchObject({ file: 'my-theme.json', text: '{"id":"mine"}', error: null });
    expect(out.refused).toMatchObject({ kind: 'invalid' });
    await page.reload();
    await page.waitForFunction(() => !!window.__kalemMock);
    expect(await page.evaluate(() => window.__kalemMock!.themeDir().map((f) => f.file).sort())).toEqual(['A.json', 'b.json', 'my-theme.json']);
    const removed = await page.evaluate(async () => (await window.__kalemMock!.app.ipc.themeRemove('b.json')).files.map((f) => f.file));
    expect(removed).toEqual(['A.json', 'my-theme.json']);
    await page.evaluate(() => window.__kalemMock!.reset());
    expect(await page.evaluate(() => window.__kalemMock!.themeDir().map((f) => f.file).sort())).toEqual(['A.json', 'b.json']);
  });

  test('window_vibrancy_set follows the configured mode and the control changes it', async ({ page }) => {
    const calls = await page.evaluate(async () => {
      const { ipc } = window.__kalemMock!.app;
      const m = window.__kalemMock!;
      const a = await ipc.windowVibrancySet('mica', true);
      m.vibrancy('none');
      const b = await ipc.windowVibrancySet('mica', true);
      m.vibrancy('transparency_off');
      const c = await ipc.windowVibrancySet('mica', false);
      const d = await ipc.windowVibrancySet('none', false);
      return [a, b, c, d];
    });
    expect(calls).toEqual([
      { applied: 'mica', reason: null },
      { applied: 'none', reason: 'unsupported' },
      { applied: 'none', reason: 'transparency_off' },
      { applied: 'none', reason: null },
    ]);
  });

  test('the fake desktop shows only while <html data-glass="on">', async ({ page }) => {
    const shown = () => page.evaluate(() => getComputedStyle(document.getElementById('mock-desktop')!).display);
    expect(await shown()).toBe('none');
    await page.evaluate(() => (document.documentElement.dataset.glass = 'on'));
    expect(await shown()).toBe('block');
    await page.evaluate(() => (document.documentElement.dataset.glass = 'off'));
    expect(await shown()).toBe('none');
    expect(await page.locator('#mock-desktop').getAttribute('aria-hidden')).toBe('true');
    expect(await page.evaluate(() => getComputedStyle(document.getElementById('mock-desktop')!).pointerEvents)).toBe('none');
  });
});

test('M9a: in the plain flavour __kalemMock.ai is undefined and an AI command is "not found"', async ({ page }) => {
  expect(await page.evaluate(() => window.__kalemMock!.ai)).toBeUndefined();
  const message = await page.evaluate(() =>
    (window as unknown as { __TAURI_INTERNALS__: { invoke(cmd: string): Promise<unknown> } }).__TAURI_INTERNALS__.invoke('ai_overview').then(
      () => 'resolved',
      (e: unknown) => String(e),
    ),
  );
  expect(message).toContain('command ai_overview not found');
});

test('M9b: in the plain flavour every assist-task command is "not found"', async ({ page }) => {
  const names = ['ai_task_estimate', 'ai_task_run', 'ai_task_cancel', 'ai_place', 'ai_resolve', 'ai_commit', 'ai_unmark', 'ai_codex_candidates', 'ai_codex_dismiss'];
  const messages = await page.evaluate(
    (list) =>
      Promise.all(
        list.map((cmd) =>
          (window as unknown as { __TAURI_INTERNALS__: { invoke(cmd: string): Promise<unknown> } }).__TAURI_INTERNALS__.invoke(cmd).then(
            () => `${cmd}: resolved`,
            (e: unknown) => String(e),
          ),
        ),
      ),
    names,
  );
  expect(messages).toEqual(names.map((n) => `command ${n} not found`));
});
