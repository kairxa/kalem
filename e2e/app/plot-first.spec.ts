import type { Page } from '@playwright/test';

import { expect, test } from '../fixtures';
import { axe } from '../helpers/axe';
import { t } from '../helpers/i18n';
import { appCalls, callsSince, diffLines, ipcMark, mock, waitForIpc } from '../helpers/ipc';
import { addColumn, addPlotline, card, cell, columnHeader, diskText, openPlot, openPlotEmpty, plotBlock, rootId, tid, typeStub, kalemYaml } from '../helpers/plot';
import { createScene, showView } from '../helpers/ui';

test.use({ mockConfig: { seed: 'plot-empty', settings: { hintsSeen: ['bubble'] } } });

const STATUSES = 'statuses: [todo, draft, revised, done]\n';
const ID = /^[a-z2-7]{8}$/;

function placeholders(yaml: string) {
  return [...plotBlock(yaml).matchAll(/^ {4}- \{ id: (\w+), (?:title: ("[^"]*"|[^,]+), )?parent: (\w+)(?:, after: (\w+))? \}$/gm)].map((m) => ({
    id: m[1],
    title: m[2]?.replace(/^"|"$/g, '') ?? null,
    parent: m[3],
    after: m[4] ?? null,
  }));
}

test.describe('the exit test', () => {
  test('from an empty project: plotlines, columns, a stub in a cell, then the same card filled in', async ({ page }) => {
    const u = await openPlotEmpty(page);
    await openPlot(page);
    await expect(tid(page, 'plot-empty')).toBeVisible();
    const root = await rootId(page);

    const y0 = await kalemYaml(page);
    expect(y0).toContain(STATUSES);
    await addPlotline(page, 'Main plot');
    await addPlotline(page, "Kai's letters");
    const y1 = await kalemYaml(page);
    expect(y1).toContain(`${STATUSES}plotlines:\n  - { id: main, name: Main plot }\n  - { id: kai-letters, name: "Kai's letters" }\n`);
    expect(diffLines(y0, y1)).toEqual({ removed: [], added: ['plotlines:', '  - { id: main, name: Main plot }', '  - { id: kai-letters, name: "Kai\'s letters" }'] });

    for (let i = 0; i < 3; i++) await addColumn(page);
    const y2 = await kalemYaml(page);
    const m = new RegExp(
      `^plot:\\n  columns:\\n    - \\{ id: (\\w{8}), title: Chapter 1, parent: ${root} \\}\\n    - \\{ id: (\\w{8}), title: Chapter 2, parent: ${root}, after: \\1 \\}\\n    - \\{ id: (\\w{8}), title: Chapter 3, parent: ${root}, after: \\2 \\}\\n`,
      'm',
    ).exec(y2);
    expect(m, y2).not.toBeNull();
    const [, a, b, c] = m!;
    for (const id of [a, b, c]) expect(id).toMatch(ID);
    expect(new Set([a, b, c]).size).toBe(3);

    await columnHeader(page, 'Chapter 2').focus();
    await page.keyboard.press('F2');
    await expect(tid(page, 'plot-column-rename')).toBeFocused();
    await page.keyboard.press('Control+a');
    await page.keyboard.type('The Letter');
    await page.keyboard.press('Enter');
    await expect(columnHeader(page, 'The Letter')).toBeVisible();
    const y3 = await kalemYaml(page);
    const d3 = diffLines(y2, y3);
    expect(d3.removed).toEqual([`    - { id: ${b}, title: Chapter 2, parent: ${root}, after: ${a} }`]);
    expect(d3.added).toEqual([`    - { id: ${b}, title: The Letter, parent: ${root}, after: ${a} }`]);

    await columnHeader(page, 'Chapter 3').getByTestId('plot-column-menu').click();
    await tid(page, 'plot-column-actions-left').click();
    await expect.poll(async () => placeholders(await kalemYaml(page)).find((p) => p.id === c)?.after).toBe(a);
    const moved = placeholders(await kalemYaml(page));
    expect(moved.find((p) => p.id === a)?.after).toBeNull();
    expect(moved.find((p) => p.id === b)?.after).toBe(c);

    await columnHeader(page, 'Chapter 3').getByTestId('plot-column-menu').click();
    await tid(page, 'plot-column-actions-remove').click();
    await expect.poll(async () => placeholders(await kalemYaml(page)).length).toBe(2);
    expect(placeholders(await kalemYaml(page)).find((p) => p.id === b)).toMatchObject({ after: a, title: 'The Letter' });

    const mark = await ipcMark(page);
    await (await cell(page, 'Chapter 1', 'main')).focus();
    await typeStub(page, 'Mara finds the letter');
    const folder = await waitForIpc(page, 'node_create', { since: mark, match: (e) => (e.args as { kind: string }).kind === 'folder' });
    const scene = await waitForIpc(page, 'node_create', { since: mark, match: (e) => (e.args as { kind: string }).kind === 'doc' });
    const folderId = (folder.result as { id: string }).id;
    const sceneId = (scene.result as { id: string }).id;
    expect((scene.args as { meta: unknown }).meta).toEqual({ status: 'idea', meta: { plotlines: ['main'] } });
    expect((folder.args as Record<string, unknown>).meta ?? null).toBeNull();
    await expect
      .poll(async () => (await mock.disk(page))['manuscript/Chapter 1/Mara finds the letter.md'], { timeout: 2_000 })
      .toBe(`---\nid: ${sceneId}\ntitle: Mara finds the letter\nstatus: idea\nmeta:\n  plotlines: [main]\n---\n`);
    expect(await diskText(page, 'manuscript/Chapter 1/_folder.yaml')).toMatch(new RegExp(`^order: \\[${sceneId}\\]$`, 'm'));
    expect(placeholders(await kalemYaml(page))).toEqual([{ id: b, title: 'The Letter', parent: root, after: folderId }]);
    await expect(u.node('Chapter 1')).toBeVisible();
    await expect(u.node('Mara finds the letter')).toBeVisible();
    const stub = card(page, 'Mara finds the letter');
    await expect(stub).toBeFocused();
    await expect(stub).toHaveAttribute('data-id', sceneId);
    await expect(stub).toHaveAttribute('data-stub', 'true');

    await (await cell(page, 'Chapter 1', 'kai-letters')).focus();
    await typeStub(page, 'Kai reads the stamp');
    await expect(card(page, 'Kai reads the stamp')).toBeFocused();
    const secondId = (await mock.findId(page, 'Kai reads the stamp'))!;
    expect(await diskText(page, 'manuscript/Chapter 1/_folder.yaml')).toMatch(new RegExp(`^order: \\[${sceneId}, ${secondId}\\]$`, 'm'));

    await card(page, 'Mara finds the letter').focus();
    await page.keyboard.press('Enter');
    await expect(card(page, 'Mara finds the letter')).toHaveAttribute('aria-current', 'true');
    await page.keyboard.press('Enter');
    await expect(u.sceneTitle).toHaveText('Mara finds the letter');
    await u.editor.click();
    const mark2 = await ipcMark(page);
    await page.keyboard.type('She reads it twice.');
    await waitForIpc(page, 'doc_write', { since: mark2 });
    await page.keyboard.press('Control+5');
    const filled = card(page, 'Mara finds the letter');
    await expect(filled).toHaveAttribute('data-id', sceneId);
    await expect(filled).toHaveAttribute('data-stub', 'false');
    await expect(filled.getByTestId('plot-card-count')).toContainText('4');
    await showView(page, 'corkboard');
    await expect.poll(async () => (await u.cards.allInnerTexts()).join('|')).toMatch(/Mara finds the letter[\s\S]*Kai reads the stamp/);
    await showView(page, 'outliner');
    await expect(u.rows.filter({ hasText: 'Mara finds the letter' })).toHaveCount(1);
    await expect(u.rows.filter({ hasText: 'Kai reads the stamp' })).toHaveCount(1);
  });
});

test.describe('the cell input', () => {
  async function planned(page: Page) {
    const u = await openPlotEmpty(page);
    await openPlot(page);
    await addPlotline(page, 'Main plot');
    await addColumn(page);
    return u;
  }

  test('Escape in the input and an empty Enter send nothing', async ({ page }) => {
    await planned(page);
    const mark = await ipcMark(page);
    const target = await cell(page, 'Chapter 1', 'main');
    await target.focus();
    await page.keyboard.press('x');
    await expect(tid(page, 'plot-cell-input')).toHaveValue('x');
    await page.keyboard.press('Escape');
    await expect(tid(page, 'plot-cell-input')).toBeHidden();
    await expect(target).toBeFocused();
    await page.keyboard.press('Enter');
    await expect(tid(page, 'plot-cell-input')).toBeFocused();
    await page.keyboard.press('Enter');
    expect((await appCalls(page, mark)).map((x) => x.cmd).filter((x) => x === 'node_create')).toEqual([]);
  });

  test('an Enter during IME composition never commits', async ({ page }) => {
    await planned(page);
    const mark = await ipcMark(page);
    await (await cell(page, 'Chapter 1', 'main')).focus();
    await page.keyboard.type('Mara');
    const input = tid(page, 'plot-cell-input');
    await input.evaluate((el) => el.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', isComposing: true, bubbles: true, cancelable: true })));
    await expect(input).toBeVisible();
    await expect(input).toHaveValue('Mara');
    expect(await callsSince(page, 'node_create', mark)).toHaveLength(0);
  });

  test('a 300-character paste is cut to 200 and has no line break', async ({ page, context }) => {
    await context.grantPermissions(['clipboard-read', 'clipboard-write']);
    await planned(page);
    const text = `${'a'.repeat(100)}\n${'b'.repeat(200)}`;
    expect(text).toHaveLength(301);
    await page.evaluate((s) => navigator.clipboard.writeText(s), text);
    await (await cell(page, 'Chapter 1', 'main')).focus();
    await page.keyboard.press('Enter');
    await expect(tid(page, 'plot-cell-input')).toBeFocused();
    await page.keyboard.press('Control+v');
    await page.keyboard.press('Enter');
    const title = tid(page, 'plot-card-title').first();
    await expect(title).toHaveText(/^[ab ]{200}$/);
    const made = (await callsSince(page, 'node_create', 0)).find((e) => (e.args as { kind: string }).kind === 'doc')!;
    const sent = (made.args as { title: string }).title;
    expect(sent).toHaveLength(200);
    expect(sent).not.toMatch(/[\r\n]/);
  });

  test('with 200 ms latency, two stubs typed back to back in one chapter both land, in order', async ({ page }) => {
    await planned(page);
    await addPlotline(page, "Kai's letters");
    await (await cell(page, 'Chapter 1', 'main')).focus();
    await typeStub(page, 'First stub');
    await expect(card(page, 'First stub')).toBeFocused();
    await mock.latency(page, 200);
    await (await cell(page, 'Chapter 1', 'kai-letters')).focus();
    await typeStub(page, 'Second stub');
    await (await cell(page, 'Chapter 1', 'main')).getByTestId('plot-cell-add').click();
    await expect(tid(page, 'plot-cell-input')).toBeFocused();
    await page.keyboard.type('Third stub');
    await page.keyboard.press('Enter');
    const orderIds = async () => ((await diskText(page, 'manuscript/Chapter 1/_folder.yaml')).match(/^order: \[(.*)\]$/m)?.[1] ?? '').split(', ').filter(Boolean);
    await expect.poll(async () => (await orderIds()).length, { timeout: 5_000 }).toBe(3);
    const order = await orderIds();
    const ids = await Promise.all(['First stub', 'Second stub', 'Third stub'].map((s) => mock.findId(page, s)));
    expect(order).toEqual(ids);
  });

  test('with 120 ms latency, titles typed straight after Enter in a planned column all land whole (review fix)', async ({ page }) => {
    await planned(page);
    await mock.latency(page, 120);
    const TITLES = ['One', 'Two stubs typed on', 'Three'];
    await (await cell(page, 'Chapter 1', 'main')).focus();
    for (const title of TITLES) {
      await page.keyboard.type(title, { delay: 30 });
      await page.keyboard.press('Enter');
    }
    const orderIds = async () => ((await diskText(page, 'manuscript/Chapter 1/_folder.yaml').catch(() => '')).match(/^order: \[(.*)\]$/m)?.[1] ?? '').split(', ').filter(Boolean);
    await expect.poll(async () => (await orderIds()).length, { timeout: 5_000 }).toBe(3);
    const ids = await Promise.all(TITLES.map((x) => mock.findId(page, x)));
    expect(ids.every(Boolean), JSON.stringify(ids)).toBe(true);
    expect(await orderIds()).toEqual(ids);
    expect(await tid(page, 'plot-card-title').allInnerTexts()).toEqual(TITLES);
    expect(Object.keys(await mock.disk(page)).filter((p) => p.endsWith('_folder.yaml') && p !== 'manuscript/_folder.yaml')).toEqual(['manuscript/Chapter 1/_folder.yaml']);
  });

  test('once the new stub has the focus, a letter is a shortcut, the cell\'s + plans the next one, and its Enter does not open a scene (review fix, #49)', async ({ page }) => {
    const u = await planned(page);
    await (await cell(page, 'Chapter 1', 'main')).focus();
    await typeStub(page, 'The ferry');
    await expect(card(page, 'The ferry')).toBeFocused();
    await page.keyboard.press('s');
    await expect(tid(page, 'plot-cell-input')).toHaveCount(0);
    await expect(tid(page, 'plot-synopses')).toHaveAttribute('aria-pressed', 'true');
    await (await cell(page, 'Chapter 1', 'main')).getByTestId('plot-cell-add').click();
    await expect(tid(page, 'plot-cell-input')).toBeFocused();
    await page.keyboard.type('Second');
    await expect(tid(page, 'plot-cell-input')).toHaveValue('Second');
    await page.keyboard.press('Enter');
    await expect(card(page, 'Second')).toBeVisible();
    await expect(u.app).toHaveAttribute('data-view', 'plot');
    expect(await tid(page, 'plot-card-title').allInnerTexts()).toEqual(['The ferry', 'Second']);
  });

  test('the window losing the focus (Alt+Tab) keeps the cell input and the new plotline box open, nothing written (review fix)', async ({ page }) => {
    await planned(page);
    const mark = await ipcMark(page);
    const windowBlur = () =>
      page.evaluate(() => {
        const was = document.hasFocus;
        document.hasFocus = () => false;
        (document.activeElement as HTMLElement | null)?.blur();
        document.hasFocus = was;
      });
    await (await cell(page, 'Chapter 1', 'main')).focus();
    await page.keyboard.type('Mara meets the ferr');
    await windowBlur();
    const input = tid(page, 'plot-cell-input');
    await expect(input).toHaveValue('Mara meets the ferr');
    await input.focus();
    await page.keyboard.type('y');
    await page.keyboard.press('Enter');
    await expect(card(page, 'Mara meets the ferry')).toBeVisible();
    const made = (await callsSince(page, 'node_create', mark)).filter((e) => (e.args as { kind: string }).kind === 'doc').map((e) => (e.args as { title: string }).title);
    expect(made).toEqual(['Mara meets the ferry']);

    const before = (await mock.plotWrites(page)).length;
    await tid(page, 'plot-add-plotline').click();
    await page.keyboard.type('Kai');
    await windowBlur();
    const box = tid(page, 'plot-row-rename');
    await expect(box).toHaveValue('Kai');
    expect((await mock.plotWrites(page)).length).toBe(before);
    await box.focus();
    await page.keyboard.type("'s letters");
    await page.keyboard.press('Enter');
    await expect.poll(async () => kalemYaml(page)).toContain(`  - { id: kai-letters, name: "Kai's letters" }`);
  });

  test('a title with a colon and quotes is quoted in the file', async ({ page }) => {
    await planned(page);
    await (await cell(page, 'Chapter 1', 'main')).focus();
    await typeStub(page, 'Kai: "the letter"');
    await expect(card(page, 'Kai: "the letter"')).toBeVisible();
    const disk = await mock.disk(page);
    const file = Object.entries(disk).find(([p]) => p.startsWith('manuscript/Chapter 1/') && p.endsWith('.md'))!;
    expect(file[1]).toContain('title: "Kai: \\"the letter\\""\n');
  });

  test('a main-board scene made in Contents has no meta, but the grid\'s stub has exactly the stub patch (#5)', async ({ page }) => {
    await planned(page);
    const markA = await ipcMark(page);
    await (await cell(page, 'Chapter 1', 'main')).focus();
    await typeStub(page, 'Stub');
    await waitForIpc(page, 'node_create', { since: markA, match: (e) => (e.args as { kind: string }).kind === 'doc' });
    const stubCall = (await callsSince(page, 'node_create', markA)).find((e) => (e.args as { kind: string }).kind === 'doc')!;
    expect((stubCall.args as { meta: unknown }).meta).toEqual({ status: 'idea', meta: { plotlines: ['main'] } });
    await showView(page, 'write');
    const markB = await ipcMark(page);
    await createScene(page, 'New scene by hand');
    const hand = (await callsSince(page, 'node_create', markB))[0];
    expect(Object.keys(hand.args as object)).not.toContain('meta');
  });
});

test.describe('axe on the grid-first states', () => {
  for (const scheme of ['dark', 'light'] as const) {
    test.describe(scheme, () => {
      test.use({ colorScheme: scheme, mockConfig: { seed: 'plot-empty', settings: { theme: scheme, hintsSeen: ['bubble'] } } });

      test(`${scheme}: the empty hint, then planned rows and columns with a cell input open`, async ({ page }) => {
        await openPlotEmpty(page);
        await openPlot(page);
        expect(await axe(page, '[data-testid=plot-view]'), 'plot-empty').toEqual([]);
        expect(await axe(page, '[data-testid=binder-tree]'), 'empty Contents').toEqual([]);
        await addPlotline(page, 'Main plot');
        await addColumn(page);
        await (await cell(page, 'Chapter 1', 'main')).focus();
        await page.keyboard.press('Enter');
        await expect(tid(page, 'plot-cell-input')).toBeVisible();
        expect(await axe(page, '[data-testid=plot-view]'), 'planned').toEqual([]);
      });
    });
  }
});

test.describe('Indonesian', () => {
  test.use({ mockConfig: { seed: 'plot-empty', settings: { locale: 'id', hintsSeen: ['bubble'] } } });

  test('the add button, a new column and a stub card speak Indonesian', async ({ page }) => {
    await openPlotEmpty(page);
    await openPlot(page);
    await expect(tid(page, 'plot-add-plotline')).toContainText(t('id', 'plot.addPlotline'));
    await expect(tid(page, 'plot-add-plotline')).toHaveAccessibleName('Tambah jalur cerita');
    await addPlotline(page, 'Alur utama');
    await addColumn(page);
    await expect(columnHeader(page, 'Bab 1')).toBeVisible();
    await (await cell(page, 'Bab 1', 'utama')).focus();
    await typeStub(page, 'Mara menemukan surat');
    const stub = card(page, 'Mara menemukan surat');
    await expect(stub).toHaveAttribute('data-stub', 'true');
    await expect(stub.getByTestId('plot-card-status')).toHaveText('Ide');
    await expect(stub).toContainText(t('id', 'plot.stub'));
  });
});
