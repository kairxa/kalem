import type { Page } from '@playwright/test';

import { BOARD_PART, PERF_DOC_TITLE } from '../../src/dev/mock-backend';
import { expect, test } from '../fixtures';
import { appCalls, diffLines, diskFile, ipcMark, mock, nodeIn, waitForIpc } from '../helpers/ipc';
import { t } from '../helpers/i18n';
import { pickOption } from '../helpers/select';
import { openSample, openScene, showView, ui } from '../helpers/ui';

const CH1 = 'Chapter 1: The Last Ferry';
const CH2 = 'Bab 2: Surat Garam';
const BINDER_ORDER = ['Platform at Dusk', 'Toko Alat Tulis Kisaragi', 'Lanterns on the Water', 'Cap Pos', 'Kai Returns'];

async function partOutline(page: Page, scene = 'Lanterns on the Water') {
  await openSample(page);
  await openScene(page, scene);
  return showView(page, 'outliner');
}

const rowTitles = (page: Page) =>
  ui(page).rows.evaluateAll((rows) => rows.map((r) => r.querySelector('[data-col="title"]')?.textContent?.trim() ?? ''));
const headCols = (page: Page) => ui(page).heads.evaluateAll((hs) => hs.map((h) => h.getAttribute('data-col')));
const idOf = async (page: Page, title: string) => (await mock.findId(page, title))!;

async function toggleColumn(page: Page, col: string) {
  const u = ui(page);
  if (!(await u.columnsMenu.isVisible())) await u.columnsButton.click();
  await u.columnItem(col).click();
}

test.describe('the grid (DoD 11)', () => {
  test('scenes in binder order with a group row per folder; default columns', async ({ page }) => {
    const u = await partOutline(page);
    const tree = await mock.tree(page);
    await expect(u.outlinerGrid).toHaveAttribute('role', 'grid');
    await expect(u.outliner).toHaveAttribute('data-scope', `folder:${nodeIn(tree, 'Part One: Low Tide').id}`);
    expect(await rowTitles(page)).toEqual(BINDER_ORDER);
    await expect(u.groups).toHaveCount(2);
    await expect(u.groups.nth(0)).toHaveAttribute('data-folder-id', nodeIn(tree, CH1).id);
    await expect(u.groups.nth(0)).toContainText(CH1);
    await expect(u.groups.nth(0)).toContainText('3 scenes');
    await expect(u.groups.nth(1)).toContainText(CH2);
    expect(await headCols(page)).toEqual(['title', 'status', 'label', 'meta.pov', 'words', 'synopsis']);
    const id = await idOf(page, 'Cap Pos');
    await expect(u.cell(id, 'meta.pov')).toHaveText('Kai');
    await expect(u.cell(id, 'synopsis')).toContainText('Kai menerima surat');
    await expect(u.cell(id, 'words')).toContainText(String(nodeIn(tree, 'Cap Pos').counts.words));
    await expect(u.row(id)).toHaveAccessibleName(/Cap Pos/);
  });

  test('the column menu shows and hides columns (title stays); the choice survives a reload', async ({ page }) => {
    const u = await partOutline(page);
    await u.columnsButton.click();
    await expect(u.columnsMenu).toBeVisible();
    await expect(u.columnItem('title')).toHaveAttribute('aria-disabled', 'true');
    await expect(u.columnItem('meta.pov')).toHaveAttribute('aria-checked', 'true');
    await expect(u.columnItem('keywords')).toHaveAttribute('aria-checked', 'false');
    expect(await u.columnsMenu.getByRole('menuitemcheckbox').evaluateAll((is) => is.map((i) => i.getAttribute('data-col')))).toEqual([
      'title', 'status', 'label', 'meta.pov', 'meta.story_date', 'meta.story_sort', 'meta.location', 'meta.plotlines',
      'meta.mood', 'meta.tension', 'meta.revised_on', 'words', 'keywords', 'synopsis',
    ]);
    await toggleColumn(page, 'keywords');
    await toggleColumn(page, 'label');
    await toggleColumn(page, 'meta.mood');
    await page.keyboard.press('Escape');
    await expect(u.columnsMenu).toBeHidden();
    const want = ['title', 'status', 'meta.pov', 'meta.mood', 'words', 'keywords', 'synopsis'];
    expect(await headCols(page)).toEqual(want);
    const pid = await mock.projectId(page);
    await expect.poll(async () => ((await mock.store(page)).outlinerColumns as Record<string, string[]>)?.[pid]).toEqual(want);

    await page.reload();
    await partOutline(page);
    expect(await headCols(page)).toEqual(want);
  });
});

test.describe('sorting is for viewing only (DoD 12)', () => {
  test('a header click cycles ascending → descending → binder order; flat while sorted', async ({ page }) => {
    const u = await partOutline(page);
    const before = await mock.disk(page);
    const mark = await ipcMark(page);
    const sortBy = (col: string) => u.head(col).getByTestId('outliner-sort').click();

    await sortBy('title');
    await expect(u.head('title')).toHaveAttribute('aria-sort', 'ascending');
    expect(await rowTitles(page)).toEqual([...BINDER_ORDER].sort((a, b) => a.localeCompare(b)));
    await expect(u.groups).toHaveCount(0);
    await sortBy('title');
    await expect(u.head('title')).toHaveAttribute('aria-sort', 'descending');
    expect(await rowTitles(page)).toEqual([...BINDER_ORDER].sort((a, b) => b.localeCompare(a)));
    await sortBy('title');
    await expect(u.head('title')).not.toHaveAttribute('aria-sort', /ascending|descending/);
    expect(await rowTitles(page)).toEqual(BINDER_ORDER);
    await expect(u.groups).toHaveCount(2);

    await sortBy('words');
    expect(await rowTitles(page)).toEqual(['Kai Returns', 'Cap Pos', 'Toko Alat Tulis Kisaragi', 'Lanterns on the Water', 'Platform at Dusk']);
    await toggleColumn(page, 'keywords');
    await page.keyboard.press('Escape');
    await sortBy('keywords');
    expect((await rowTitles(page)).at(-1)).toBe('Kai Returns');
    await sortBy('keywords');
    await expect(u.head('keywords')).toHaveAttribute('aria-sort', 'descending');
    expect((await rowTitles(page)).at(-1)).toBe('Kai Returns');

    const cmds = (await appCalls(page, mark)).map((c) => c.cmd);
    expect(cmds).not.toContain('node_move');
    const after = await mock.disk(page);
    for (const path of Object.keys(before).filter((p) => p.endsWith('_folder.yaml'))) expect(after[path], path).toBe(before[path]);
  });
});

test.describe('inline editing (DoD 13)', () => {
  async function editCell(page: Page, title: string, col: string, act: () => Promise<unknown>, cmd = 'doc_set_meta', renamed?: string) {
    const u = ui(page);
    const id = await idOf(page, title);
    const file = `/${title}.md`;
    const before = (await diskFile(page, file))!;
    const mark = await ipcMark(page);
    await u.cell(id, col).click();
    await expect(u.cell(id, col)).toHaveAttribute('data-active', 'true');
    await page.keyboard.press('Enter');
    await expect(u.cell(id, col).getByTestId('outliner-editor')).toBeVisible();
    await act();
    const call = await waitForIpc(page, cmd, { since: mark });
    const afterFile = renamed ? `/${renamed}.md` : file;
    await expect.poll(async () => {
      const after = await diskFile(page, afterFile);
      return after !== undefined && after !== before;
    }).toBe(true);
    if (renamed) expect(await diskFile(page, file)).toBeUndefined();
    expect((await appCalls(page, mark)).map((c) => c.cmd)).not.toContain('binder_tree');
    return { id, call, diff: diffLines(before, (await diskFile(page, afterFile))!) };
  }
  const editorInput = (page: Page) => ui(page).outlinerEditor.locator('input, textarea, select, [role="combobox"]').first();

  test('title renames the scene file; synopsis and POV change only their metadata', async ({ page }) => {
    await partOutline(page);
    let r = await editCell(page, 'Cap Pos', 'title', async () => {
      await editorInput(page).fill('Cap Pos Jakarta');
      await page.keyboard.press('Enter');
    }, 'node_rename', 'Cap Pos Jakarta');
    expect(r.call.args).toEqual({ id: r.id, title: 'Cap Pos Jakarta' });
    expect(r.diff).toEqual({ removed: ['title: "Cap Pos"'], added: ['title: "Cap Pos Jakarta"'] });

    r = await editCell(page, 'Kai Returns', 'synopsis', async () => {
      await editorInput(page).fill('Kai kembali ke pelabuhan.');
      await page.keyboard.press('Enter');
    });
    expect(r.call.args).toEqual({ id: r.id, patch: { synopsis: 'Kai kembali ke pelabuhan.' } });
    expect(r.diff).toEqual({
      removed: ['synopsis: "Kai comes back to Shiomi and goes straight to the harbour."'],
      added: ['synopsis: "Kai kembali ke pelabuhan."'],
    });

    r = await editCell(page, 'Kai Returns', 'meta.pov', async () => {
      await editorInput(page).fill('Sumi');
      await page.keyboard.press('Tab');
    });
    expect(r.call.args).toEqual({ id: r.id, patch: { meta: { pov: 'Sumi' } } });
    expect(r.diff).toEqual({ removed: ['  pov: "Kai"'], added: ['  pov: "Sumi"'] });
    await expect(ui(page).cell(r.id, 'words')).toHaveAttribute('data-active', 'true');
    await expect(ui(page).cell(r.id, 'meta.pov')).toHaveText('Sumi');
  });

  test('Esc cancels; arrows move the active cell', async ({ page }) => {
    const u = await partOutline(page);
    const id = await idOf(page, 'Platform at Dusk');
    const mark = await ipcMark(page);
    await u.cell(id, 'meta.pov').dblclick();
    await expect(u.outlinerEditor).toBeVisible();
    await editorInput(page).fill('Siapa');
    await page.keyboard.press('Escape');
    await expect(u.outlinerEditor).toHaveCount(0);
    await expect(u.cell(id, 'meta.pov')).toHaveText('Mara');
    expect((await appCalls(page, mark)).map((c) => c.cmd)).not.toContain('doc_set_meta');
    await expect(u.cell(id, 'meta.pov')).toHaveAttribute('data-active', 'true');
    await page.keyboard.press('ArrowDown');
    await expect(u.cell(await idOf(page, 'Toko Alat Tulis Kisaragi'), 'meta.pov')).toHaveAttribute('data-active', 'true');
    await page.keyboard.press('ArrowLeft');
    await expect(u.cell(await idOf(page, 'Toko Alat Tulis Kisaragi'), 'label')).toHaveAttribute('data-active', 'true');
    await page.keyboard.press('F2');
    await expect(page.getByRole('menu', { name: 'Label' }).first()).toBeVisible();
    await page.keyboard.press('Escape');
  });

  test('number, date and choice cells use the Inspector controls; status uses the tag menu', async ({ page }) => {
    const u = await partOutline(page);
    for (const col of ['meta.mood', 'meta.tension', 'meta.revised_on']) await toggleColumn(page, col);
    await page.keyboard.press('Escape');

    let r = await editCell(page, 'Platform at Dusk', 'meta.tension', async () => {
      await editorInput(page).fill('dua');
      await page.keyboard.press('Enter');
      await expect(editorInput(page)).toHaveAttribute('aria-invalid', 'true');
      await editorInput(page).fill('7');
      await page.keyboard.press('Enter');
    });
    expect(r.call.args).toMatchObject({ patch: { meta: { tension: 7 } } });
    expect(r.diff).toEqual({ removed: ['  tension: 3'], added: ['  tension: 7'] });

    r = await editCell(page, 'Platform at Dusk', 'meta.revised_on', async () => {
      await editorInput(page).fill('2026-12-24');
      await page.keyboard.press('Enter');
    });
    expect(r.call.args).toMatchObject({ patch: { meta: { revised_on: '2026-12-24' } } });

    r = await editCell(page, 'Cap Pos', 'meta.mood', () => pickOption(page, editorInput(page), 'Tenang'));
    expect(r.call.args).toMatchObject({ patch: { meta: { mood: 'Tenang' } } });
    expect(r.diff).toEqual({ removed: ['  mood: "Tegang"'], added: ['  mood: "Tenang"'] });

    const id = await idOf(page, 'Kai Returns');
    const before = (await diskFile(page, '/Kai Returns.md'))!;
    const mark = await ipcMark(page);
    await u.cell(id, 'status').click();
    await page.keyboard.press('Enter');
    await page.getByRole('menuitemradio', { name: 'Revised' }).click();
    const set = await waitForIpc(page, 'doc_set_meta', { since: mark });
    expect(set.args).toEqual({ id, patch: { status: 'revised' } });
    await expect.poll(async () => diffLines(before, (await diskFile(page, '/Kai Returns.md'))!)).toEqual({
      removed: ['status: todo'],
      added: ['status: revised'],
    });
    for (const c of (await appCalls(page)).filter((x) => x.cmd === 'doc_set_meta')) {
      const patch = (c.args as { patch: Record<string, unknown> }).patch;
      const keys = Object.keys(patch).flatMap((k) => (k === 'meta' ? Object.keys(patch.meta as object) : [k]));
      expect(keys, JSON.stringify(patch)).toHaveLength(1);
    }
  });

  test.describe('a choice cell by keyboard (mood)', () => {
    async function moodCell(page: Page, title: string) {
      const u = await partOutline(page);
      await toggleColumn(page, 'meta.mood');
      await page.keyboard.press('Escape');
      const id = await idOf(page, title);
      const file = `/${title}.md`;
      const before = (await diskFile(page, file))!;
      await u.cell(id, 'meta.mood').click();
      await expect(u.cell(id, 'meta.mood')).toHaveAttribute('data-active', 'true');
      const mark = await ipcMark(page);
      await page.keyboard.press('Enter');
      const trigger = u.cell(id, 'meta.mood').getByTestId('outliner-editor').locator('[role="combobox"]');
      await expect(trigger).toBeFocused();
      const writes = async () => (await appCalls(page, mark)).filter((c) => c.cmd === 'doc_set_meta');
      return { u, id, file, before, trigger, mark, writes };
    }

    test('Esc closes only the open list; a second Esc ends the edit with no write and the old value', async ({ page }) => {
      const { u, id, file, before, trigger, writes } = await moodCell(page, 'Cap Pos');
      await expect(trigger).toHaveAttribute('data-value', 'Tegang');
      await page.keyboard.press('Space');
      await expect(trigger).toHaveAttribute('aria-expanded', 'true');
      await page.keyboard.press('ArrowUp');
      await page.keyboard.press('Escape');
      await expect(trigger).toHaveAttribute('aria-expanded', 'false');
      await expect(u.outlinerEditor, 'the first Esc only closes the list').toBeVisible();
      await expect(trigger).toBeFocused();
      await page.keyboard.press('Escape');
      await expect(u.outlinerEditor).toHaveCount(0);
      await expect(u.cell(id, 'meta.mood')).toHaveText('Tegang');
      await expect(u.cell(id, 'meta.mood')).toHaveAttribute('data-active', 'true');
      await page.waitForTimeout(300);
      expect(await writes(), 'Esc writes nothing').toEqual([]);
      expect(await diskFile(page, file)).toBe(before);
    });

    test('a closed list: Enter ends the edit with no write when nothing changed', async ({ page }) => {
      const { u, id, writes } = await moodCell(page, 'Cap Pos');
      await page.keyboard.press('Enter');
      await expect(u.outlinerEditor).toHaveCount(0);
      await expect(u.cell(id, 'meta.mood')).toHaveText('Tegang');
      await page.waitForTimeout(300);
      expect(await writes()).toEqual([]);
    });

    test('open, ArrowDown, Enter chooses and commits once (one key, one changed line); Enter ends the edit', async ({ page }) => {
      const { u, id, file, before, trigger, writes, mark } = await moodCell(page, 'Cap Pos');
      await page.keyboard.press('Space');
      await expect(trigger).toHaveAttribute('aria-expanded', 'true');
      await page.keyboard.press('ArrowDown');
      await page.keyboard.press('Enter');
      const call = await waitForIpc(page, 'doc_set_meta', { since: mark });
      expect(call.args).toEqual({ id, patch: { meta: { mood: 'Sendu' } } });
      await expect.poll(async () => diffLines(before, (await diskFile(page, file))!)).toEqual({ removed: ['  mood: "Tegang"'], added: ['  mood: "Sendu"'] });
      if (await u.outlinerEditor.count()) await page.keyboard.press('Enter');
      await expect(u.outlinerEditor).toHaveCount(0);
      await expect(u.cell(id, 'meta.mood')).toHaveText('Sendu');
      await page.waitForTimeout(300);
      expect(await writes(), 'one write').toHaveLength(1);
    });

    test('open, ArrowUp, Tab takes the active option, commits once and moves to the next cell', async ({ page }) => {
      const { u, id, file, before, trigger, writes, mark } = await moodCell(page, 'Cap Pos');
      await page.keyboard.press('Space');
      await expect(trigger).toHaveAttribute('aria-expanded', 'true');
      await page.keyboard.press('ArrowUp');
      await page.keyboard.press('Tab');
      const call = await waitForIpc(page, 'doc_set_meta', { since: mark });
      expect(call.args).toEqual({ id, patch: { meta: { mood: 'Tenang' } } });
      await expect.poll(async () => diffLines(before, (await diskFile(page, file))!)).toEqual({ removed: ['  mood: "Tegang"'], added: ['  mood: "Tenang"'] });
      await expect(u.outlinerEditor).toHaveCount(0);
      await expect(u.cell(id, 'meta.mood')).toHaveText('Tenang');
      const next = await u.cell(id, 'meta.mood').evaluate((el) => (el.nextElementSibling as HTMLElement | null)?.dataset.col ?? null);
      expect(next, 'a cell after mood').not.toBeNull();
      await expect(u.cell(id, next!)).toHaveAttribute('data-active', 'true');
      await expect(u.cell(id, 'meta.mood')).not.toHaveAttribute('data-active', 'true');
      await page.waitForTimeout(300);
      expect(await writes(), 'one write').toHaveLength(1);
    });
  });

  test('Ctrl+Enter on a row opens the scene in Write', async ({ page }) => {
    const u = await partOutline(page);
    await u.cell(await idOf(page, 'Cap Pos'), 'synopsis').click();
    await page.keyboard.press('Control+Enter');
    await expect(u.app).toHaveAttribute('data-view', 'write');
    await expect(u.sceneTitle).toHaveText('Cap Pos');
  });

  test('"New field…" defines a field through fields_set and shows its column', async ({ page }) => {
    const u = await partOutline(page);
    await u.columnsButton.click();
    await u.fieldNew.click();
    await expect(u.fieldForm).toBeVisible();
    await u.fieldFormName.fill('Mood');
    await u.fieldFormSave.click();
    await expect(u.fieldFormError).toBeVisible();
    await u.fieldFormName.fill('Cuaca Hari');
    await pickOption(page, u.fieldFormType, 'choice');
    await u.fieldFormOptions.fill('Cerah, Hujan');
    const before = (await mock.disk(page))['kalem.yaml'];
    const mark = await ipcMark(page);
    await u.fieldFormSave.click();
    const call = await waitForIpc(page, 'fields_set', { since: mark });
    const fields = (call.args as { fields: { key: string }[] }).fields;
    expect(fields.at(-1)).toMatchObject({ key: 'cuaca_hari', name: 'Cuaca Hari', type: 'choice', options: ['Cerah', 'Hujan'] });
    expect(fields.map((f) => f.key).slice(0, -1)).toEqual(['pov', 'story_date', 'story_sort', 'location', 'plotlines', 'mood', 'tension', 'revised_on']);
    await expect(u.fieldForm).toBeHidden();
    await expect(u.head('meta.cuaca_hari')).toBeVisible();
    expect(diffLines(before, (await mock.disk(page))['kalem.yaml'])).toEqual({
      removed: [],
      added: ['  cuaca_hari: { type: choice, name: Cuaca Hari, options: [Cerah, Hujan] }'],
    });
  });
});

test.describe('editing ends cleanly (review fixes)', () => {
  test('a click outside the editor commits and ends the edit; the next click only moves the active cell', async ({ page }) => {
    const u = await partOutline(page);
    const id = await idOf(page, 'Platform at Dusk');
    const other = await idOf(page, 'Cap Pos');
    await u.cell(id, 'meta.pov').dblclick();
    await expect(u.outlinerEditor).toBeVisible();
    await page.keyboard.type(' Sr.');
    const mark = await ipcMark(page);
    await u.boardTitle.click();
    await expect(u.outlinerEditor).toHaveCount(0);
    const set = await waitForIpc(page, 'doc_set_meta', { since: mark });
    expect(set.args).toEqual({ id, patch: { meta: { pov: 'Mara Sr.' } } });
    await u.cell(other, 'status').click();
    await expect(u.cell(other, 'status')).toHaveAttribute('data-active', 'true');
    await expect(u.cell(other, 'status')).toBeFocused();
    await expect(page.getByTestId('outliner-tag-menu')).toHaveCount(0);
    await expect(u.outlinerEditor).toHaveCount(0);
    await u.cell(other, 'words').dblclick();
    await expect(u.outlinerEditor).toHaveCount(0);
    await expect(page.locator('[data-testid="outliner-cell"][tabindex="0"]')).toHaveCount(1);
    await u.cell(other, 'synopsis').click();
    await page.keyboard.press('Enter');
    await expect(u.outlinerEditor).toBeVisible();
    await u.boardTitle.click();
    await expect(u.outlinerEditor).toHaveCount(0);
  });

  test('the app shortcuts work while a cell is being edited (Ctrl+1 keeps the typed title)', async ({ page }) => {
    const u = await partOutline(page);
    const id = await idOf(page, 'Cap Pos');
    await u.cell(id, 'title').click();
    await page.keyboard.press('Enter');
    await expect(u.outlinerEditor).toBeVisible();
    await page.keyboard.press('End');
    await page.keyboard.type(' Jakarta');
    const mark = await ipcMark(page);
    await page.keyboard.press('Control+1');
    await expect(u.app).toHaveAttribute('data-view', 'write');
    const call = await waitForIpc(page, 'node_rename', { since: mark });
    expect(call.args).toEqual({ id, title: 'Cap Pos Jakarta' });
  });
});

test.describe('a long outline scrolls under its header (review fixes)', () => {
  test.use({ mockConfig: { seed: 'board' } });

  test('the sticky header sits at the top edge and keyboard scrolling keeps the active row below it', async ({ page }) => {
    const u = await openSample(page);
    await u.node(BOARD_PART).scrollIntoViewIfNeeded();
    await openScene(page, 'Card 1.1');
    await showView(page, 'outliner');
    const first = u.rows.first().locator('[data-col="title"]');
    await first.click();
    for (let i = 0; i < 40; i++) await page.keyboard.press('ArrowDown');
    for (let i = 0; i < 15; i++) await page.keyboard.press('ArrowUp');
    await page.waitForTimeout(150);
    const m = await page.evaluate(() => {
      const box = (el: Element | null) => el!.getBoundingClientRect();
      const scroller = box(document.querySelector('[data-testid="outliner"]'));
      const th = box(document.querySelector('[data-testid="outliner-head"]'));
      const active = box(document.querySelector('[data-testid="outliner-cell"][data-active="true"]'));
      return { scrollerTop: scroller.top, thTop: th.top, thBottom: th.bottom, activeTop: active.top, scrolled: document.querySelector('[data-testid="outliner"]')!.scrollTop };
    });
    expect(m.scrolled, 'the outline scrolled').toBeGreaterThan(200);
    expect(Math.abs(m.thTop - m.scrollerTop), JSON.stringify(m)).toBeLessThan(1.5);
    expect(m.activeTop, JSON.stringify(m)).toBeGreaterThanOrEqual(m.thBottom - 1);
  });
});

test.describe('Bahasa Indonesia (DoD 19)', () => {
  test.use({ locale: 'id-ID', mockConfig: { seed: 'perf' } });

  test('outliner strings and 1.840-style grouping', async ({ page }) => {
    await openSample(page);
    const u = await openScene(page, 'Cap Pos');
    await showView(page, 'outliner');
    await expect(u.boardSwitch('outliner')).toHaveAttribute('aria-current', 'page');
    await expect(u.boardSwitch('outliner')).toContainText('Kerangka');
    const id = await idOf(page, PERF_DOC_TITLE);
    await expect(u.cell(id, 'words')).toContainText(/\d{1,3}\.\d{3}/);
    await showView(page, 'corkboard');
    await expect(u.card(PERF_DOC_TITLE).getByTestId('card-count')).toContainText(/\d{1,3}\.\d{3}/);
  });
});

test.describe('the Beat column (M7a #16)', () => {
  test.use({ mockConfig: { seed: 'plot' } });

  const NAME = (id: string) => t('en', `beat.save-the-cat.${id}`);

  test('the column menu offers Beat; cells show names; sorting follows the template\'s order', async ({ page }) => {
    const u = await partOutline(page);
    await toggleColumn(page, 'meta.beat');
    await page.keyboard.press('Escape');
    await expect(u.head('meta.beat')).toBeVisible();
    const cell = async (title: string) => u.cell(await idOf(page, title), 'meta.beat');
    await expect(await cell('Platform at Dusk')).toHaveText(NAME('opening-image'));
    await expect(await cell('Lanterns on the Water')).toHaveText(NAME('catalyst'));
    await expect(await cell('Cap Pos')).toHaveText(NAME('midpoint'));
    await expect(await cell('Kai Returns')).toHaveText(NAME('break-into-three'));
    await u.head('meta.beat').getByTestId('outliner-sort').click();
    await expect(u.head('meta.beat')).toHaveAttribute('aria-sort', 'ascending');
    const withBeat = (await rowTitles(page)).filter((x) => ['Platform at Dusk', 'Lanterns on the Water', 'Cap Pos', 'Kai Returns'].includes(x));
    expect(withBeat).toEqual(['Platform at Dusk', 'Lanterns on the Water', 'Cap Pos', 'Kai Returns']);
    const names = ['opening-image', 'catalyst', 'midpoint', 'break-into-three'].map(NAME);
    expect([...names].sort((a, b) => a.localeCompare(b))).not.toEqual(names);
  });
});

test.describe('without a structure (seed mockup) the Outliner has no Beat column (M7a #16)', () => {
  test.use({ mockConfig: { seed: 'mockup' } });
  test('the column menu lists no Beat', async ({ page }) => {
    const u = await partOutline(page);
    await u.columnsButton.click();
    await expect(u.columnItem('meta.pov')).toBeVisible();
    await expect(u.columnItem('meta.beat')).toHaveCount(0);
  });
});
