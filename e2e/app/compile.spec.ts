import type { Page } from '@playwright/test';

import { MOCK_SYSTEM_FONTS, SAMPLE_ROOT, SAMPLE_TITLE } from '../../src/dev/mock-backend';
import { COMPILE_PROGRESS } from '../../src/lib/ipc/types/events';
import { expect, test } from '../fixtures';
import { appCalls, callsSince, diffLines, diskFile, ipcMark, mock, nodeIn, readIpcLog, waitForIpc } from '../helpers/ipc';
import { axe } from '../helpers/axe';
import { chosenText, optionsOf, pickOption, selectedValue, shownText } from '../helpers/select';
import { compileWalk, folderOrder, openCompile, openRowMenu, openSample, openScene, typeLate, ui } from '../helpers/ui';

const PARENT = SAMPLE_ROOT.slice(0, SAMPLE_ROOT.lastIndexOf('/'));
const PDF_PATH = `${PARENT}/${SAMPLE_TITLE}.pdf`;

const DEFAULT_BLOCK = [
  'compile:',
  '  last: pdf',
  '  md: { scope: { kind: manuscript }, front_matter: true, paragraphs: spaced, page: a5, font: Libertinus Serif, running_heads: false, page_numbers: false }',
  '  html: { scope: { kind: manuscript }, front_matter: true, paragraphs: book, page: a5, font: Libertinus Serif, running_heads: false, page_numbers: false }',
  '  docx: { scope: { kind: manuscript }, front_matter: true, paragraphs: book, page: a4, font: Times New Roman, running_heads: true, page_numbers: true }',
  '  epub: { scope: { kind: manuscript }, front_matter: true, paragraphs: book, page: a5, font: Libertinus Serif, running_heads: false, page_numbers: false }',
  '  pdf: { scope: { kind: manuscript }, front_matter: true, paragraphs: book, page: a5, font: Libertinus Serif, running_heads: true, page_numbers: true }',
];

const kalemYaml = async (page: Page) => (await mock.disk(page))['kalem.yaml'];
const infoToast = (page: Page) => page.locator('[data-testid="toast"][data-kind="info"]');

const countText = (docs: number, excluded: number) => `${docs} scenes${excluded ? ` · ${excluded} left out` : ''}`;

async function collectionCount(page: Page, id: string) {
  const tree = await mock.tree(page);
  const ids = (await page.evaluate((i) => window.__kalemMock!.backend.handle('collection_eval', { id: i }), id)) as string[];
  const flags = new Map<string, { compile: boolean; vn: boolean }>();
  const walk = (n: (typeof tree)['manuscript'], skipped: boolean) => {
    const left = skipped || !n.compile;
    flags.set(n.id, { compile: !left, vn: n.doc_type === 'vn' });
    n.children.forEach((c) => walk(c, left));
  };
  walk(tree.manuscript, false);
  const out = ids.filter((i) => flags.get(i)!.compile && !flags.get(i)!.vn);
  return { docs: out.length, excluded: ids.length - out.length };
}

test.describe('the sheet (#25)', () => {
  test.beforeEach(async ({ page }) => {
    await openSample(page);
  });

  test('opens from the title bar as a dialog with focus inside; Tab stays inside; Esc and the close button return focus to the opener', async ({ page }) => {
    const u = ui(page);
    await expect(u.compile.open).toBeVisible();
    await u.compile.open.click();
    await expect(u.compile.sheet).toBeVisible();
    await expect(u.compile.sheet).toHaveAttribute('role', 'dialog');
    expect(await u.compile.sheet.evaluate((el) => el.contains(document.activeElement))).toBe(true);
    for (let i = 0; i < 30; i++) {
      await page.keyboard.press('Tab');
      expect(await u.compile.sheet.evaluate((el) => el.contains(document.activeElement)), `Tab #${i + 1} left the sheet`).toBe(true);
    }
    await page.keyboard.press('Escape');
    await expect(u.compile.sheet).toBeHidden();
    await expect(u.compile.open).toBeFocused();
    await u.compile.open.click();
    await u.compile.close.click();
    await expect(u.compile.sheet).toBeHidden();
    await expect(u.compile.open).toBeFocused();
  });

  test('the title bar button closes Settings, opens Compile and hides in focus mode', async ({ page }) => {
    const u = ui(page);
    await openScene(page, 'Platform at Dusk');
    await page.keyboard.press('Control+Comma');
    await expect(u.settingsSheet).toBeVisible();
    await expect(u.compile.open).toHaveAttribute('tabindex', '-1');
    await u.compile.open.click();
    await expect(u.settingsSheet).toBeHidden();
    await expect(u.compile.sheet).toBeVisible();
    await page.keyboard.press('Escape');
    await u.editor.click();
    await page.keyboard.press('Control+Period');
    await expect(u.app).toHaveAttribute('data-focus', 'true');
    await expect(u.compile.open).toBeHidden();
  });

  test('opens on the format of config.last (PDF when null) with that format\'s controls; controls a format does not use are not in the DOM', async ({ page }) => {
    const u = await openCompile(page);
    await expect(u.compile.format('pdf')).toBeChecked();
    for (const c of [u.compile.page, u.compile.font, u.compile.runningHeads, u.compile.pageNumbers]) await expect(c).toBeVisible();
    await u.compile.format('md').check();
    for (const c of [u.compile.page, u.compile.font, u.compile.runningHeads, u.compile.pageNumbers]) await expect(c).toHaveCount(0);
    await u.compile.format('html').check();
    await expect(u.compile.font).toBeVisible();
    for (const c of [u.compile.page, u.compile.runningHeads, u.compile.pageNumbers]) await expect(c).toHaveCount(0);
    await u.compile.format('docx').check();
    for (const c of [u.compile.page, u.compile.font, u.compile.runningHeads, u.compile.pageNumbers]) await expect(c).toBeVisible();
    await u.compile.format('epub').check();
    await expect(u.compile.font).toBeVisible();
    for (const c of [u.compile.page, u.compile.runningHeads, u.compile.pageNumbers]) await expect(c).toHaveCount(0);
    for (const c of [u.compile.frontMatter, u.compile.author, u.compile.scope]) await expect(c).toBeVisible();
  });

  test('it opens on the saved last format with that format\'s preset', async ({ page }) => {
    const cfg = await mock.compileConfig(page);
    cfg.last = 'docx';
    cfg.presets.find((p) => p.format === 'docx')!.page = 'letter';
    await mock.compileConfigSet(page, cfg);
    const u = await openCompile(page);
    await expect(u.compile.format('docx')).toBeChecked();
    await expect(u.compile.page).toHaveAttribute('data-value', 'letter');
  });

  test('scope: Whole manuscript, every manuscript folder indented by depth in binder order, every collection', async ({ page }) => {
    const u = await openCompile(page);
    const tree = await mock.tree(page);
    const options = await optionsOf(page, u.compile.scope);
    const collections = ['collection:needsrev', 'collection:kaiscene'];
    const folders = folderOrder(tree);
    expect(options.map((o) => o.value)).toEqual(['manuscript', ...folders.map((f) => `folder:${f.id}`), ...collections]);
    expect(options[0].label).toBe('Whole manuscript');
    const byDepth = new Map<number, number>();
    folders.forEach((f, i) => {
      const lead = options[1 + i].depth;
      expect(options[1 + i].label).toContain(f.title);
      if (byDepth.has(f.depth)) expect(lead, `indent of depth ${f.depth}`).toBe(byDepth.get(f.depth));
      byDepth.set(f.depth, lead);
    });
    const depths = [...byDepth.keys()].sort();
    expect(depths.length).toBeGreaterThan(1);
    for (let i = 1; i < depths.length; i++) expect(byDepth.get(depths[i])!).toBeGreaterThan(byDepth.get(depths[i - 1])!);
  });

  test('the scope count: scenes included and left out, for the manuscript, a folder and a collection', async ({ page }) => {
    await mock.externalMetaEdit(page, (await mock.findId(page, 'Kai Returns'))!, { type: 'vn' });
    const u = await openCompile(page);
    const tree = await mock.tree(page);
    const all = compileWalk(tree);
    expect(all.excluded).toBeGreaterThan(0);
    await expect(u.compile.scopeCount).toHaveText(countText(all.docs.length, all.excluded));
    const ch1 = nodeIn(tree, 'Chapter 1: The Last Ferry');
    await pickOption(page, u.compile.scope, `folder:${ch1.id}`);
    const ch1Docs = ch1.children.filter((c) => c.kind === 'doc');
    const inCh1 = ch1Docs.filter((c) => c.compile && c.doc_type !== 'vn').length;
    await expect(u.compile.scopeCount).toHaveText(countText(inCh1, ch1Docs.length - inCh1));
    for (const id of ['needsrev', 'kaiscene']) {
      await pickOption(page, u.compile.scope, `collection:${id}`);
      const c = await collectionCount(page, id);
      await expect(u.compile.scopeCount).toHaveText(countText(c.docs, c.excluded));
    }
  });

  test('the font list: Libertinus Serif first, then the installed families; a saved family that is not installed shows as itself, marked', async ({ page }) => {
    let u = await openCompile(page);
    const names = async () => (await optionsOf(page, u.compile.font)).map((o) => o.label);
    expect(await names()).toEqual(['Libertinus Serif', ...MOCK_SYSTEM_FONTS.map((f) => f.family)]);
    await page.keyboard.press('Escape');
    const cfg = await mock.compileConfig(page);
    cfg.presets.find((p) => p.format === 'pdf')!.font = 'EB Garamond';
    await mock.compileConfigSet(page, cfg);
    await page.reload();
    await ui(page).recent('Kapal Lentera').click();
    u = await openCompile(page);
    const shown = () => chosenText(page, u.compile.font);
    await expect.poll(shown).toContain('EB Garamond');
    await expect.poll(shown).toMatch(/not installed/i);
  });

  test('switching formats keeps each format\'s edits until the sheet closes, with no IPC', async ({ page }) => {
    const u = await openCompile(page);
    const mark = await ipcMark(page);
    await pickOption(page, u.compile.page, 'trade');
    await u.compile.format('docx').check();
    await expect(u.compile.page).toHaveAttribute('data-value', 'a4');
    await u.compile.format('pdf').check();
    await expect(u.compile.page).toHaveAttribute('data-value', 'trade');
    expect(await appCalls(page, mark)).toEqual([]);
    await page.keyboard.press('Escape');
    await u.compile.open.click();
    await expect(u.compile.page).toHaveAttribute('data-value', 'a5');
  });

  test('the count follows the include flag with no binder_tree', async ({ page }) => {
    const u = ui(page);
    const before = compileWalk(await mock.tree(page));
    await openRowMenu(page, 'Cap Pos');
    const mark = await ipcMark(page);
    await u.compile.menuInclude.click();
    await waitForIpc(page, 'doc_set_meta', { since: mark });
    await openCompile(page);
    await expect(u.compile.scopeCount).toHaveText(countText(before.docs.length - 1, before.excluded + 1));
    expect((await appCalls(page, mark)).map((c) => c.cmd)).not.toContain('binder_tree');
  });
});

test.describe('compiling (#26)', () => {
  test.beforeEach(async ({ page }) => {
    await openSample(page);
    await openScene(page, 'Platform at Dusk');
  });

  test('Compile flushes dirty text first, saves the config once, asks for a path, then compiles', async ({ page }) => {
    const u = await openCompile(page);
    const beforeYaml = await kalemYaml(page);
    const mark = await ipcMark(page);
    await typeLate(page, ' late words');
    await u.compile.run.click();
    await waitForIpc(page, 'compile', { since: mark });
    const log = (await readIpcLog(page)).slice(mark).filter((e) => e.type === 'invoke');
    const at = (cmd: string, match: (e: (typeof log)[number]) => boolean = () => true) => log.findIndex((e) => e.cmd === cmd && match(e));
    const write = at('doc_write', (e) => String((e.args as { body: string }).body).endsWith(' late words'));
    const save = at('compile_config_set');
    const dialog = at('plugin:dialog|save');
    const compile = at('compile');
    expect(write, 'doc_write with the late words').toBeGreaterThanOrEqual(0);
    expect(write).toBeLessThan(compile);
    expect(save, 'compile_config_set').toBeGreaterThanOrEqual(0);
    expect(dialog, 'the save dialog').toBeGreaterThanOrEqual(0);
    expect(save).toBeLessThan(dialog);
    expect(dialog).toBeLessThan(compile);
    expect(diffLines(beforeYaml, await kalemYaml(page))).toEqual({ removed: [], added: DEFAULT_BLOCK });
    expect(await callsSince(page, 'compile_config_set', mark)).toHaveLength(1);
    const opts = (log[dialog].args as { options: { defaultPath: string; filters: { extensions: string[] }[] } }).options;
    expect(opts.defaultPath).toBe(PDF_PATH);
    expect(opts.defaultPath.slice(0, opts.defaultPath.lastIndexOf('/'))).toBe(PARENT);
    expect(opts.filters[0].extensions).toEqual(['pdf']);
    const compiled = await mock.compiled(page);
    expect(compiled).toHaveLength(1);
    expect(compiled[0].path).toBe(PDF_PATH);
    expect(compiled[0].preset.format).toBe('pdf');
    expect(compiled[0].result).toMatchObject({ format: 'pdf', docs: compileWalk(await mock.tree(page)).docs.length });
  });

  test('a second run with nothing changed does not write the config; NEG: a typed author writes exactly one line', async ({ page }) => {
    let u = await openCompile(page);
    await u.compile.run.click();
    await expect(u.compile.sheet).toBeHidden();
    await expect.poll(async () => (await mock.compiled(page)).length).toBe(1);
    const afterFirst = await kalemYaml(page);
    let mark = await ipcMark(page);
    u = await openCompile(page);
    await u.compile.run.click();
    await waitForIpc(page, 'compile', { since: mark });
    expect(await callsSince(page, 'compile_config_set', mark)).toEqual([]);
    expect(await kalemYaml(page)).toBe(afterFirst);
    await expect(u.compile.sheet).toBeHidden();
    mark = await ipcMark(page);
    u = await openCompile(page);
    await u.compile.author.click();
    await expect(u.compile.author).toBeFocused();
    await page.keyboard.type('Ayu Lestari', { delay: 15 });
    await u.compile.run.click();
    await waitForIpc(page, 'compile', { since: mark });
    expect(await callsSince(page, 'compile_config_set', mark)).toHaveLength(1);
    const after = await kalemYaml(page);
    expect(diffLines(afterFirst, after)).toEqual({ removed: [], added: ['author: Ayu Lestari'] });
    const lines = after.split('\n');
    expect(lines[lines.indexOf('author: Ayu Lestari') - 1]).toMatch(/^title: /);
  });

  test('a cancelled save dialog compiles nothing and leaves the sheet open', async ({ page }) => {
    const u = await openCompile(page);
    const mark = await ipcMark(page);
    await mock.dialog(page, null);
    await u.compile.run.click();
    await waitForIpc(page, 'plugin:dialog|save', { since: mark });
    await expect(u.compile.sheet).toBeVisible();
    expect(await callsSince(page, 'compile', mark)).toEqual([]);
    expect(await mock.compiled(page)).toEqual([]);
    await expect(u.compile.run).toBeEnabled();
  });

  test('progress: Reading n of N scenes…, foreign jobs ignored, the run button disabled; released → Writing, the sheet closes, a quiet toast offers Show in folder', async ({ page }) => {
    const u = await openCompile(page);
    const total = compileWalk(await mock.tree(page)).docs.length;
    await mock.holdCompile(page);
    await u.compile.run.click();
    await expect(u.compile.progress).toBeVisible();
    await expect(u.compile.progress).toHaveText(`Reading ${total} of ${total} scenes…`);
    await expect(u.compile.progress).toHaveAttribute('role', 'progressbar');
    await expect(u.compile.progress).toHaveAttribute('aria-valuemax', String(total));
    await expect(u.compile.progress).toHaveAttribute('aria-valuenow', String(total));
    await expect(u.compile.run).toBeDisabled();
    await page.evaluate((name) => window.__kalemMock!.emit(name, { job: 999, stage: 'reading', done: 1, total: 99 }), COMPILE_PROGRESS);
    await expect
      .poll(async () => (await readIpcLog(page)).some((e) => e.type === 'event' && e.cmd === COMPILE_PROGRESS && JSON.stringify(e).includes('"job":999')), {
        message: 'the foreign COMPILE_PROGRESS reached the page',
      })
      .toBe(true);
    await frames(page);
    await expect(u.compile.progress).not.toContainText('99');
    await expect(u.compile.progress).toHaveText(`Reading ${total} of ${total} scenes…`);
    await mock.releaseCompile(page);
    await expect(u.compile.sheet).toBeHidden();
    const toast = infoToast(page);
    await expect(toast).toContainText(`Compiled “${SAMPLE_TITLE}.pdf”`);
    await expect(u.compile.toastAction).toHaveText('Show in folder');
    const mark = await ipcMark(page);
    await u.compile.toastAction.click();
    await waitForIpc(page, 'compile_reveal', { since: mark });
    expect(await mock.revealed(page)).toEqual([PDF_PATH]);
  });

  test('progress words: "Reading 2 of N scenes…" mid-read (aria-valuenow 2), then "Writing the file…"', async ({ page }) => {
    const u = await openCompile(page);
    const total = compileWalk(await mock.tree(page)).docs.length;
    expect(total).toBeGreaterThan(2);
    await mock.holdCompile(page, 2);
    await mock.holdCompile(page, 'writing');
    await u.compile.run.click();
    await expect(u.compile.progress).toHaveText(`Reading 2 of ${total} scenes…`);
    await expect(u.compile.progress).toHaveAttribute('aria-valuenow', '2');
    await expect(u.compile.progress).toHaveAttribute('aria-valuemax', String(total));
    await mock.releaseCompile(page);
    await expect(u.compile.progress).toHaveText('Writing the file…');
    await expect(u.compile.progress).toHaveAttribute('aria-valuetext', 'Writing the file…');
    await expect(u.compile.run).toBeDisabled();
    await mock.releaseCompile(page);
    await expect(u.compile.sheet).toBeHidden();
  });

  test('a saved scope whose folder is gone: the whole manuscript is selected, the sheet says so, and it compiles', async ({ page }) => {
    const cfg = await mock.compileConfig(page);
    cfg.presets.find((p) => p.format === 'pdf')!.scope = { kind: 'folder', id: 'gone0001' };
    cfg.last = 'pdf';
    await mock.compileConfigSet(page, cfg);
    await page.reload();
    await ui(page).recent('Kapal Lentera').click();
    const u = await openCompile(page);
    await expect(u.compile.scope).toHaveAttribute('data-value', 'manuscript');
    await expect(page.getByTestId('compile-scope-gone')).toHaveText('The part or collection this preset used is gone, so the whole manuscript is selected.');
    const total = compileWalk(await mock.tree(page)).docs.length;
    await expect(u.compile.scopeCount).toContainText(`${total} scenes`);
    await expect(u.compile.run).toBeEnabled();
    await u.compile.run.click();
    await expect(u.compile.sheet).toBeHidden();
    const [run] = await mock.compiled(page);
    expect(run.preset.scope).toEqual({ kind: 'manuscript' });
    expect(await kalemYaml(page)).not.toContain('gone0001');
  });

  test('failures are worded in the UI language by kind, never a raw id', async ({ page, guard }) => {
    guard.allow(/compile rejected/);
    const u = await openCompile(page);
    await mock.failNext(page, 'compile', 'not_found', 'no folder fnfawyer');
    await u.compile.run.click();
    await expect(u.compile.error).toHaveText("Couldn't compile: the part or collection to compile is gone.");
    await mock.failNext(page, 'compile', 'invalid', 'nothing to compile');
    await u.compile.run.click();
    await expect(u.compile.error).toHaveText("Couldn't compile: there's nothing to compile here.");
  });

  test('a font that is not installed is compiled with its warning, translated', async ({ page }) => {
    const cfg = await mock.compileConfig(page);
    cfg.presets.find((p) => p.format === 'pdf')!.font = 'EB Garamond';
    await mock.compileConfigSet(page, cfg);
    await page.reload();
    await ui(page).recent('Kapal Lentera').click();
    const u = await openCompile(page);
    await u.compile.run.click();
    await expect(u.compile.sheet).toBeHidden();
    await expect(infoToast(page)).toContainText('The font “EB Garamond” isn\'t installed here, so Libertinus Serif was used.');
  });

  test('a failed compile keeps the sheet open with the message in compile-error, no error toast, and the next run works', async ({ page, guard }) => {
    guard.allow(/compile rejected/);
    const u = await openCompile(page);
    await mock.failNext(page, 'compile', 'io', 'disk full');
    await u.compile.run.click();
    await expect(u.compile.error).toBeVisible();
    await expect(u.compile.error).toHaveAttribute('role', 'alert');
    await expect(u.compile.error).toHaveText("Couldn't save the PDF file: the disk is full. Free some space, then compile again.");
    await expect(page.locator('[data-testid="toast"][data-kind="error"]')).toHaveCount(0);
    await expect(u.compile.sheet).toBeVisible();
    await expect(u.compile.run).toBeEnabled();
    await u.compile.run.click();
    await expect(u.compile.sheet).toBeHidden();
    await expect(infoToast(page)).toContainText('Compiled');
  });

  test('a scope with every scene left out: Compile… waits, with the reason, before any dialog', async ({ page }) => {
    const tree = await mock.tree(page);
    const ch2 = nodeIn(tree, 'Bab 2: Surat Garam');
    for (const c of ch2.children.filter((x) => x.kind === 'doc')) await mock.externalMetaEdit(page, c.id, { compile: false });
    await expect(ui(page).compile.excludedRows.first()).toBeVisible();
    const u = await openCompile(page);
    await pickOption(page, u.compile.scope, `folder:${ch2.id}`);
    await expect(u.compile.scopeCount).toContainText('0 scenes');
    await expect(u.compile.run).toBeDisabled();
    await expect(page.getByTestId('compile-nothing')).toHaveText('Nothing to compile: every scene here is left out.');
    await expect(u.compile.run).toHaveAccessibleDescription('Nothing to compile: every scene here is left out.');
    const mark = await ipcMark(page);
    await u.compile.run.click({ force: true });
    await frames(page);
    expect(await callsSince(page, 'plugin:dialog|save', mark)).toEqual([]);
    await pickOption(page, u.compile.scope, 'manuscript');
    await expect(u.compile.run).toBeEnabled();
    await expect(page.getByTestId('compile-nothing')).toHaveCount(0);
  });
});

test.describe('include in compile (#27)', () => {
  test.beforeEach(async ({ page }) => {
    await openSample(page);
  });

  test('a scene: one doc_set_meta, one added line at the end of its frontmatter, the row greyed and described; again removes it; no binder_tree', async ({ page }) => {
    const u = ui(page);
    const before = (await diskFile(page, '/Cap Pos.md'))!;
    await openRowMenu(page, 'Cap Pos');
    await expect(u.compile.menuInclude).toHaveAttribute('role', 'menuitemcheckbox');
    await expect(u.compile.menuInclude).toHaveAttribute('aria-checked', 'true');
    const mark = await ipcMark(page);
    await u.compile.menuInclude.click();
    const call = await waitForIpc(page, 'doc_set_meta', { since: mark });
    expect(call.args).toMatchObject({ patch: { compile: false } });
    expect(Object.keys((call.args as { patch: object }).patch)).toEqual(['compile']);
    expect(await callsSince(page, 'doc_set_meta', mark)).toHaveLength(1);
    const after = (await diskFile(page, '/Cap Pos.md'))!;
    expect(diffLines(before, after)).toEqual({ removed: [], added: ['compile: false'] });
    const lines = after.split('\n');
    expect(lines[lines.indexOf('---', 1) - 1]).toBe('compile: false');
    const row = u.node('Cap Pos');
    await expect(row).toHaveAttribute('data-compile', 'false');
    await expect(row).toHaveAccessibleDescription(/Not included in compile/);
    const [title, ink3] = await page.evaluate(() => {
      const t = [...document.querySelectorAll('[data-testid="binder-node-title"]')].find((e) => e.textContent?.trim() === 'Cap Pos')!;
      const probe = document.createElement('span');
      probe.style.color = 'var(--ink-3)';
      document.body.append(probe);
      const c = getComputedStyle(probe).color;
      probe.remove();
      return [getComputedStyle(t).color, c];
    });
    expect(title).toBe(ink3);
    expect((await appCalls(page, mark)).map((c) => c.cmd)).not.toContain('binder_tree');
    await openRowMenu(page, 'Cap Pos');
    await expect(u.compile.menuInclude).toHaveAttribute('aria-checked', 'false');
    await u.compile.menuInclude.click();
    await expect(row).not.toHaveAttribute('data-compile', 'false');
    expect((await diskFile(page, '/Cap Pos.md'))!).toBe(before);
    expect((await appCalls(page, mark)).map((c) => c.cmd)).not.toContain('binder_tree');
  });

  test('a folder: its _folder.yaml gains the line, and the whole folder is left out of the count', async ({ page }) => {
    const u = ui(page);
    const key = (disk: Record<string, string>) => Object.keys(disk).find((k) => k.endsWith('Chapter 1 The Last Ferry/_folder.yaml'))!;
    const disk0 = await mock.disk(page);
    const before = disk0[key(disk0)];
    await openRowMenu(page, 'Chapter 1: The Last Ferry');
    await u.compile.menuInclude.click();
    await expect(u.node('Chapter 1: The Last Ferry')).toHaveAttribute('data-compile', 'false');
    const disk1 = await mock.disk(page);
    expect(diffLines(before, disk1[key(disk1)])).toEqual({ removed: [], added: ['compile: false'] });
    expect(disk1[key(disk1)].trimEnd().split('\n').pop()).toBe('compile: false');
  });

  test('scenes in a left-out folder show as left out too, and their item says why and does nothing', async ({ page }) => {
    const u = ui(page);
    await openRowMenu(page, 'Chapter 1: The Last Ferry');
    await u.compile.menuInclude.click();
    await expect(u.node('Chapter 1: The Last Ferry')).toHaveAttribute('data-compile', 'false');
    const child = u.node('Platform at Dusk');
    await expect(child).toHaveAttribute('data-compile', 'folder');
    await expect(child).toHaveAccessibleDescription('Not included in compile: its folder is left out');
    const [title, ink3] = await page.evaluate(() => {
      const t = [...document.querySelectorAll('[data-testid="binder-node-title"]')].find((e) => e.textContent?.trim() === 'Platform at Dusk')!;
      const probe = document.createElement('span');
      probe.style.color = 'var(--ink-3)';
      document.body.append(probe);
      const c = getComputedStyle(probe).color;
      probe.remove();
      return [getComputedStyle(t).color, c];
    });
    expect(title).toBe(ink3);
    const disk = await mock.disk(page);
    await openRowMenu(page, 'Platform at Dusk');
    await expect(u.compile.menuInclude).toHaveAttribute('aria-checked', 'false');
    await expect(u.compile.menuInclude).toHaveAttribute('aria-disabled', 'true');
    await expect(u.compile.menuInclude).toContainText('its folder is left out');
    await expect(u.compile.menuInclude).toBeDisabled();
    const mark = await ipcMark(page);
    await u.compile.menuInclude.click({ force: true });
    await u.compile.menuInclude.focus();
    await page.keyboard.press('Enter');
    await frames(page);
    expect(await callsSince(page, 'doc_set_meta', mark)).toEqual([]);
    expect(await mock.disk(page)).toEqual(disk);
    await page.keyboard.press('Escape');
    await openRowMenu(page, 'Chapter 1: The Last Ferry');
    await u.compile.menuInclude.click();
    await expect(child).not.toHaveAttribute('data-compile');
    await expect(child).not.toHaveAccessibleDescription(/compile/);
  });

  test('not offered on Codex entries or in the trash', async ({ page }) => {
    const u = ui(page);
    await u.codexMenu('Kai Asano').click();
    await expect(page.getByRole('menu').first()).toBeVisible();
    await expect(u.compile.menuInclude).toHaveCount(0);
    await page.keyboard.press('Escape');
    const trashMenu = page.getByRole('button', { name: 'Actions for Old Opening' });
    if (await trashMenu.count()) {
      await trashMenu.click();
      await expect(u.compile.menuInclude).toHaveCount(0);
      await page.keyboard.press('Escape');
    }
    await expect(u.trashNode('Old Opening')).toBeVisible();
    await expect(u.trashNode('Old Opening')).not.toHaveAttribute('data-compile', 'false');
  });
});

test.describe('in Indonesian (#28)', () => {
  test.use({ mockConfig: { settings: { locale: 'id' } } });

  test('Kompilasi, Seluruh naskah, Halaman judul and Tampilkan di folder', async ({ page }) => {
    await openSample(page);
    const u = ui(page);
    await expect(u.compile.open).toHaveAccessibleName('Kompilasi');
    await u.compile.open.click();
    await expect(u.compile.sheet).toBeVisible();
    await expect.poll(() => shownText(page, u.compile.scope)).toBe('Seluruh naskah');
    await expect(u.compile.sheet.locator('label:has([data-testid="compile-front-matter"])')).toContainText('Halaman judul');
    await u.compile.run.click();
    await expect(u.compile.sheet).toBeHidden();
    await expect(u.compile.toastAction).toHaveText('Tampilkan di folder');
  });
});

async function frames(page: Page, n = 3) {
  await page.evaluate(
    (count) =>
      new Promise<void>((resolve) => {
        let left = count;
        const tick = () => (--left <= 0 ? resolve() : requestAnimationFrame(tick));
        requestAnimationFrame(tick);
      }),
    n,
  );
}

test.describe('"not installed" (M5b #23)', () => {
  test.use({ mockConfig: { systemFonts: [] } });

  test('shows for a PDF preset whose font is not installed, not for the same font in a DOCX preset', async ({ page }) => {
    await openSample(page);
    const cfg = await mock.compileConfig(page);
    for (const f of ['docx', 'pdf'] as const) cfg.presets.find((p) => p.format === f)!.font = 'Garamond Premier';
    cfg.last = 'docx';
    await mock.compileConfigSet(page, cfg);
    const u = await openCompile(page);
    await expect(u.compile.format('docx')).toBeChecked();
    const shown = () => chosenText(page, u.compile.font);
    await expect.poll(shown).toContain('Garamond Premier');
    await expect.poll(shown).not.toMatch(/not installed/i);
    await expect(u.compile.sheet).not.toContainText(/not installed/i);
    await u.compile.format('pdf').check();
    await expect.poll(shown).toContain('Garamond Premier');
    await expect.poll(shown).toMatch(/not installed/i);
  });
});

for (const locale of ['en', 'id'] as const) {
  test.describe(`the sheet fits 1440 × 900 (M5b #26, ${locale})`, () => {
    test.use({ viewport: { width: 1440, height: 900 }, mockConfig: { settings: { locale } } });

    for (const format of ['pdf', 'docx'] as const) {
      test(`${format}: nothing scrolls inside the sheet and Page numbers and the Compile button are inside the window`, async ({ page }) => {
        await openSample(page);
        const u = await openCompile(page);
        await u.compile.format(format).check();
        await expect(u.compile.pageNumbers).toBeVisible();
        await expect(u.compile.run).toBeVisible();
        const overflowing = await u.compile.sheet.evaluate((sheet) =>
          [sheet, ...sheet.querySelectorAll('*')]
            .filter((el) => el.scrollHeight > el.clientHeight + 1 && el.clientHeight > 0)
            .map((el) => `${el.tagName.toLowerCase()}[${el.getAttribute('data-testid') ?? el.className}] ${el.scrollHeight} > ${el.clientHeight}`),
        );
        expect(overflowing).toEqual([]);
        for (const loc of [u.compile.pageNumbers, u.compile.run]) {
          const b = (await loc.boundingBox())!;
          expect(b.y, 'top').toBeGreaterThanOrEqual(0);
          expect(b.x, 'left').toBeGreaterThanOrEqual(0);
          expect(b.y + b.height, 'bottom').toBeLessThanOrEqual(900);
          expect(b.x + b.width, 'right').toBeLessThanOrEqual(1440);
        }
      });
    }
  });
}

test.describe('images in a compile (M5b #12)', () => {
  test.use({ mockConfig: { seed: 'illustrated' } });

  test('a PDF of the illustrated sample warns about the one image that is missing; a Markdown compile counts its copies', async ({ page }) => {
    await openSample(page);
    await openScene(page, 'Lanterns on the Water');
    const u = await openCompile(page);
    await u.compile.format('pdf').check();
    await u.compile.run.click();
    await expect(u.compile.sheet).toBeHidden();
    await expect.poll(async () => (await mock.compiled(page)).length).toBe(1);
    const pdf = (await mock.compiled(page))[0].result;
    expect(pdf.warnings.filter((w) => w.kind === 'images_skipped')).toEqual([{ kind: 'images_skipped', count: 1 }]);
    expect(pdf.files).toBe(1);
    await expect(infoToast(page)).toContainText("1 images couldn't be included.");
    await openCompile(page);
    await u.compile.format('md').check();
    await u.compile.run.click();
    await expect.poll(async () => (await mock.compiled(page)).length).toBe(2);
    const md = (await mock.compiled(page))[1].result;
    expect(md.files).toBe(2);
    expect(md.warnings.filter((w) => w.kind === 'images_skipped')).toEqual([{ kind: 'images_skipped', count: 1 }]);
  });
});

test.describe('comments and suggestions (M6a #21)', () => {
  const DOCX_DEFAULT = DEFAULT_BLOCK.find((l) => l.startsWith('  docx: '))!;
  const DOCX_KEPT = DOCX_DEFAULT.replace(/ \}$/, ', comments: keep, suggestions: marked }');
  const FORMATS = ['md', 'html', 'docx', 'epub', 'pdf'] as const;

  test.beforeEach(async ({ page }) => {
    await openSample(page);
  });

  test('Suggestions shows for every format; Comments only for DOCX and Markdown (not in the DOM for the others)', async ({ page }) => {
    const u = await openCompile(page);
    for (const f of FORMATS) {
      await u.compile.format(f).check();
      await expect(u.compile.suggestions, `${f}: suggestions`).toBeVisible();
      if (f === 'md' || f === 'docx') await expect(u.compile.comments, `${f}: comments`).toBeVisible();
      else await expect(u.compile.comments, `${f}: comments`).toHaveCount(0);
    }
  });

  test('the options read as the contract words them, and default to Leave out / Accept all', async ({ page }) => {
    const u = await openCompile(page);
    await u.compile.format('docx').check();
    expect(await selectedValue(page, u.compile.comments)).toBe('drop');
    expect(await selectedValue(page, u.compile.suggestions)).toBe('accept');
    expect((await optionsOf(page, u.compile.comments)).map((o) => [o.value, o.label])).toEqual([['drop', 'Leave out'], ['keep', 'As Word comments']]);
    expect((await optionsOf(page, u.compile.suggestions)).map((o) => [o.value, o.label])).toEqual([['accept', 'Accept all'], ['reject', 'Reject all'], ['marked', 'As tracked changes']]);
    await u.compile.format('md').check();
    expect((await optionsOf(page, u.compile.comments)).map((o) => [o.value, o.label])).toEqual([['drop', 'Leave out'], ['keep', 'Keep as CriticMarkup']]);
    expect((await optionsOf(page, u.compile.suggestions)).map((o) => o.value)).toEqual(['accept', 'reject', 'marked']);
    await u.compile.format('html').check();
    expect((await optionsOf(page, u.compile.suggestions)).find((o) => o.value === 'marked')!.label).toBe('Show as marked changes');
    await u.compile.format('docx').check();
    await pickOption(page, u.compile.suggestions, 'marked');
    expect(await shownText(page, u.compile.suggestions)).toBe('As tracked changes');
  });

  test('the choice is compiled, written as one changed line after page_numbers, and set back to the defaults it leaves the line', async ({ page }) => {
    const u = await openCompile(page);
    await u.compile.format('docx').check();
    await u.compile.run.click();
    await expect(u.compile.sheet).toBeHidden();
    await expect.poll(async () => (await mock.compiled(page)).length).toBe(1);
    const first = await kalemYaml(page);
    expect(first.split('\n')).toContain(DOCX_DEFAULT);
    expect(first).not.toMatch(/comments:|suggestions:/);
    expect((await mock.compiled(page))[0].preset).toMatchObject({ comments: 'drop', suggestions: 'accept' });

    await openCompile(page);
    await expect(u.compile.format('docx')).toBeChecked();
    await pickOption(page, u.compile.comments, 'keep');
    await pickOption(page, u.compile.suggestions, 'marked');
    expect(await shownText(page, u.compile.comments)).toBe('As Word comments');
    await u.compile.run.click();
    await expect.poll(async () => (await mock.compiled(page)).length).toBe(2);
    const last = (await mock.compiled(page))[1];
    expect(last.preset).toMatchObject({ format: 'docx', comments: 'keep', suggestions: 'marked' });
    const second = await kalemYaml(page);
    expect(diffLines(first, second)).toEqual({ removed: [DOCX_DEFAULT], added: [DOCX_KEPT] });
    expect(second.split('\n').find((l) => l.startsWith('  docx: '))).toMatch(/page_numbers: true, comments: keep, suggestions: marked \}$/);
    expect(second.split('\n').filter((l) => /comments:|suggestions:/.test(l))).toHaveLength(1);

    await openCompile(page);
    await expect.poll(() => selectedValue(page, u.compile.comments)).toBe('keep');
    await pickOption(page, u.compile.comments, 'drop');
    await pickOption(page, u.compile.suggestions, 'accept');
    await u.compile.run.click();
    await expect.poll(async () => (await mock.compiled(page)).length).toBe(3);
    expect(await kalemYaml(page)).toBe(first);
  });

  test('a comments_skipped warning is worded in the toast, translated by count', async ({ page }) => {
    await mock.compileWarnings(page, [{ kind: 'comments_skipped', count: 2 }]);
    const u = await openCompile(page);
    await u.compile.format('docx').check();
    await u.compile.run.click();
    await expect(u.compile.sheet).toBeHidden();
    await expect(infoToast(page)).toContainText('2 comments inside footnotes were left out.');
  });

  test('the mock reports a comment inside a footnote itself when DOCX keeps comments', async ({ page }) => {
    const u = ui(page);
    await mock.externalAdd(page, 'Chapter 1: The Last Ferry', 'Noted', 'Rain[^1] fell.\n\n[^1]: See {==this==}{>>ask Mara<<} and {>>that<<}.\n');
    await expect(u.node('Noted')).toBeVisible();
    const c = await openCompile(page);
    await c.compile.format('docx').check();
    await pickOption(page, c.compile.comments, 'keep');
    await c.compile.run.click();
    await expect(c.compile.sheet).toBeHidden();
    await expect(infoToast(page)).toContainText('2 comments inside footnotes were left out.');
  });

  for (const scheme of ['dark', 'light'] as const) {
    test.describe(`axe (${scheme})`, () => {
      test.use({ colorScheme: scheme });
      for (const f of ['docx', 'md'] as const) {
        test(`the sheet on ${f.toUpperCase()} with the new controls`, async ({ page }) => {
          const u = await openCompile(page);
          await u.compile.format(f).check();
          await expect(u.compile.comments).toBeVisible();
          await expect(u.compile.suggestions).toBeVisible();
          expect(await axe(page, '[data-testid="compile-sheet"]')).toEqual([]);
        });
      }
    });
  }

  test.describe('in Indonesian', () => {
    test.use({ mockConfig: { settings: { locale: 'id' } } });
    test('Komentar and Saran with their words', async ({ page }) => {
      const u = await openCompile(page);
      await u.compile.format('docx').check();
      await expect(u.compile.sheet).toContainText('Komentar');
      await expect(u.compile.sheet).toContainText('Saran');
      expect((await optionsOf(page, u.compile.comments)).map((o) => o.label)).toEqual(['Jangan sertakan', 'Sebagai komentar Word']);
      expect((await optionsOf(page, u.compile.suggestions)).map((o) => o.label)).toEqual(['Terima semua', 'Tolak semua', 'Sebagai perubahan terlacak']);
    });
  });
});
