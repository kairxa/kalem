import type { Locator, Page } from '@playwright/test';

import { expect, test } from '../fixtures';
import { axe } from '../helpers/axe';
import { t } from '../helpers/i18n';
import { appCalls, callsSince, diffLines, ipcMark, mock, nodeIn, waitForIpc } from '../helpers/ipc';
import { card, cardTitles, cell, cellByKey, column, columnHeader, columns, dragCard, diskText, gridCards, manuscriptFiles, openPlot, orderLine, plotBlock, rootId, rows, tid, kalemYaml, WRITE_COMMANDS } from '../helpers/plot';
import { optionsOf, pickOption } from '../helpers/select';
import { createScene, digits, frames, openDetails, openEntry, openScene, openSample, openSettings, pointerDrag, showView, ui } from '../helpers/ui';

test.use({ mockConfig: { seed: 'plot', settings: { hintsSeen: ['bubble'] } }, viewport: { width: 1440, height: 1500 } });

const CH1 = 'Chapter 1: The Last Ferry';
const BAB2 = 'Bab 2: Surat Garam';
const CH3 = 'Chapter 3';
const SEED = { mockConfig: { seed: 'plot' as const, settings: { hintsSeen: ['bubble'] } } };

const COLUMNS = [
  { title: CH1, kicker: 'Part One: Low Tide', kind: 'chapter' },
  { title: BAB2, kicker: 'Part One: Low Tide', kind: 'chapter' },
  { title: CH3, kicker: 'Part Two: Undertow', kind: 'placeholder' },
];
const ROWS = [
  { plotline: 'main', title: 'Main plot' },
  { plotline: 'kai-letters', title: "Kai's letters" },
  { plotline: 'harbour', title: 'The harbour' },
  { plotline: '', title: 'No plotline' },
];
const CELLS: Record<string, Record<string, string[]>> = {
  [CH1]: {
    main: ['Platform at Dusk', 'Toko Alat Tulis Kisaragi', 'Lanterns on the Water'],
    harbour: ['Toko Alat Tulis Kisaragi'],
  },
  [BAB2]: {
    'kai-letters': ['Cap Pos', 'Letters in the Tide'],
    '': ['Kai Returns'],
  },
  [CH3]: {},
};
const STORY = [
  { key: 'sort:1989-08-14T18', header: '14 Aug 1989, dusk', cells: { main: ['Platform at Dusk'] } },
  { key: 'sort:1989-08-14T21', header: '14 Aug 1989',
    cells: { main: ['Lanterns on the Water'], 'kai-letters': ['Cap Pos'] } },
  { key: 'sort:1989-08-15T06', header: '15 Aug 1989, 06:00', cells: { '': ['Kai Returns'] } },
  { key: 'unsorted', header: t('en', 'plot.unsorted'), cells: { main: ['Toko Alat Tulis Kisaragi'], harbour: ['Toko Alat Tulis Kisaragi'], 'kai-letters': ['Letters in the Tide'] } },
];

async function plot(page: Page) {
  const u = await openSample(page);
  await openPlot(page);
  return u;
}

async function fresh(page: Page) {
  await mock.reset(page, SEED.mockConfig);
  await page.reload();
  return plot(page);
}

const unquote = (line: string) => line.replace(/^(\w+: )"(.*)"$/, '$1$2');

async function pickGroup(page: Page, group: 'plotlines' | 'beat', id: string): Promise<void> {
  const item = tid(page, `plot-card-menu-${group}-${id}`);
  if (!(await item.isVisible())) await tid(page, `plot-card-menu-${group}`).click();
  await item.click();
}

const active = (page: Page) =>
  page.evaluate(() => {
    const e = document.activeElement as HTMLElement | null;
    return { tid: e?.dataset.testid ?? '', id: e?.dataset.id ?? '', column: e?.dataset.column ?? '', plotline: e?.dataset.plotline ?? '' };
  });

const noWrites = async (page: Page, mark: number) => (await appCalls(page, mark)).map((c) => c.cmd).filter((c) => WRITE_COMMANDS.includes(c));

const plotlineIds = (yaml: string) => [...yaml.matchAll(/^ {2}- \{ id: ([^,} ]+)/gm)].map((m) => m[1]);

function placeholders(yaml: string) {
  return [...plotBlock(yaml).matchAll(/^ {4}- \{ id: (\w+), (?:title: ("[^"]*"|[^,]+), )?parent: (\w+)(?:, after: (\w+))? \}$/gm)].map((m) => ({
    id: m[1],
    title: m[2]?.replace(/^"|"$/g, '') ?? null,
    parent: m[3],
    after: m[4] ?? null,
  }));
}

test.describe('the view (#8)', () => {
  test('Ctrl+5 and the tab open the Plot view; the grid shows the whole manuscript', async ({ page }) => {
    const u = await openSample(page);
    await page.keyboard.press('Control+5');
    await expect(u.spineRoom('plot')).toHaveAttribute('aria-current', 'page');
    await expect(u.app).toHaveAttribute('data-view', 'plot');
    await expect(tid(page, 'plot-view')).toHaveAttribute('data-order', 'manuscript');
    await u.spineRoom('write').click();
    await expect(u.app).toHaveAttribute('data-view', 'write');
    await u.spineRoom('plot').click();
    await expect(u.app).toHaveAttribute('data-view', 'plot');
    await expect(tid(page, 'plot-grid')).toBeVisible();
    await page.keyboard.press('Control+Backslash');
    await expect(u.contentsToggle).toHaveAttribute('aria-expanded', 'false');
    await expect(u.spineRoom('plot')).toHaveAttribute('aria-current', 'page');
    await page.keyboard.press('Control+Backslash');
    await u.spineTile('codex').click();
    await openEntry(page, 'Tokio');
    await page.keyboard.press('Control+5');
    await page.keyboard.press('Control+Backslash');
    await expect(u.contentsToggle).toHaveAttribute('aria-expanded', 'false');
    await expect(u.spineRoom('plot')).toHaveAttribute('aria-current', 'page');
  });

  test('Ctrl+1 and back keeps the editor\'s undo (M2 #14)', async ({ page }) => {
    const u = await openSample(page);
    await openScene(page, 'Kai Returns');
    await u.editor.click();
    await page.keyboard.type('Kai pulang.');
    await expect(u.editor).toContainText('Kai pulang.');
    await openPlot(page);
    await expect(page.locator('[data-testid="editor-host"] .cm-content')).toHaveCount(1);
    await showView(page, 'write');
    await u.editor.click();
    await page.keyboard.press('Control+z');
    await expect(u.editor).not.toContainText('Kai pulang.');
  });

  test('headers, rows and every cell\'s cards equal the seed\'s table', async ({ page }) => {
    await plot(page);
    expect((await columns(page)).map(({ title, kicker, kind }) => ({ title, kicker, kind }))).toEqual(
      COLUMNS.map(({ title, kicker, kind }) => ({ title, kicker, kind })),
    );
    expect(await rows(page)).toEqual(ROWS);
    for (const col of COLUMNS) {
      for (const row of ROWS) {
        const c = await cell(page, col.title, row.plotline);
        const want = CELLS[col.title][row.plotline] ?? [];
        expect(await cardTitles(c), `${col.title} × ${row.title}`).toEqual(want);
        await expect(c).toHaveAttribute('data-empty', want.length ? 'false' : 'true');
      }
    }
    await expect(card(page, 'Toko Alat Tulis Kisaragi')).toHaveCount(2);
    await expect(card(page, 'Toko Alat Tulis Kisaragi', 'main')).toHaveCount(1);
    await expect(card(page, 'Toko Alat Tulis Kisaragi', 'harbour')).toHaveCount(1);
  });

  test('the placeholder column sits under Part Two\'s kicker with its own key', async ({ page }) => {
    await plot(page);
    const header = columnHeader(page, CH3);
    await expect(header).toHaveAttribute('data-kind', 'placeholder');
    await expect(header).toHaveAttribute('data-column', 'ph:ph3chapr');
    await expect(header.getByTestId('plot-column-kicker')).toHaveText('Part Two: Undertow');
    const tree = await mock.tree(page);
    await expect(columnHeader(page, CH1)).toHaveAttribute('data-folder', nodeIn(tree, CH1).id);
  });

  test('the stub is a dashed "Not written yet" card with the status Idea', async ({ page }) => {
    await plot(page);
    const stub = card(page, 'Letters in the Tide');
    await expect(stub).toHaveAttribute('data-stub', 'true');
    await expect(stub).toHaveAttribute('data-status', 'idea');
    await expect(stub).toContainText(t('en', 'plot.stub'));
    await expect(stub.getByTestId('plot-card-status')).toHaveText('Idea');
    await expect(card(page, 'Cap Pos')).toHaveAttribute('data-stub', 'false');
  });

  test('the unit toggle changes the counts with no read of the manuscript', async ({ page }) => {
    const u = await plot(page);
    const count = () => card(page, 'Cap Pos').getByTestId('plot-card-count').innerText();
    const words = await count();
    expect(digits(words)).toBeGreaterThan(0);
    await openSettings(page);
    const mark = await ipcMark(page);
    await u.choice('unit', 'chars').check();
    await expect.poll(count).not.toBe(words);
    expect(await count()).toMatch(/char/i);
    expect(digits(await count())).toBeGreaterThan(digits(words));
    const cmds = (await appCalls(page, mark)).map((c) => c.cmd);
    expect(cmds).not.toContain('binder_tree');
    expect(cmds).not.toContain('doc_read');
    expect(cmds.every((c) => c === 'targets_set')).toBe(true);
  });

  test('Enter on a card inspects it, Enter again opens it in Write; Ctrl+5 comes back with the focus on that card', async ({ page }) => {
    const u = await plot(page);
    const cap = card(page, 'Cap Pos');
    await cap.focus();
    await page.keyboard.press('Enter');
    await expect(cap).toHaveAttribute('aria-current', 'true');
    await expect(tid(page, 'plot-inspector')).toBeVisible();
    await expect(u.app).toHaveAttribute('data-view', 'plot');
    await page.keyboard.press('Enter');
    await expect(u.app).toHaveAttribute('data-view', 'write');
    await expect(u.sceneTitle).toHaveText('Cap Pos');
    await page.keyboard.press('Control+5');
    await expect(tid(page, 'plot-grid')).toBeVisible();
    await expect(card(page, 'Cap Pos')).toBeFocused();
  });

  test('a double-click on a card opens it in Write', async ({ page }) => {
    const u = await plot(page);
    await card(page, 'Kai Returns').dblclick();
    await expect(u.app).toHaveAttribute('data-view', 'write');
    await expect(u.sceneTitle).toHaveText('Kai Returns');
  });

  test('opening the view reads neither a scene nor the tree', async ({ page }) => {
    await openSample(page);
    const mark = await ipcMark(page);
    await openPlot(page);
    await expect(card(page, 'Cap Pos')).toBeVisible();
    const cmds = (await appCalls(page, mark)).map((c) => c.cmd);
    expect(cmds).not.toContain('doc_read');
    expect(cmds).not.toContain('binder_tree');
  });

  test('axe is clean on the view', async ({ page }) => {
    await plot(page);
    expect(await axe(page, '[data-testid=plot-view]')).toEqual([]);
  });

  test.describe('light', () => {
    test.use({ colorScheme: 'light', mockConfig: { seed: 'plot', settings: { theme: 'light', hintsSeen: ['bubble'] } } });
    test('axe is clean on the view in light', async ({ page }) => {
      await plot(page);
      expect(await axe(page, '[data-testid=plot-view]')).toEqual([]);
    });
  });
});

test.describe('the pointer (alpha.4)', () => {
  test('right after opening and after a resize the sheet takes the pointer; a scroll still lifts it for a moment', async ({ page }) => {
    await openSample(page);
    await openPlot(page);
    const scroll = tid(page, 'plot-scroll');
    const blocked = () => scroll.evaluate((el) => el.classList.contains('scrolling'));
    expect(await blocked(), 'right after opening').toBe(false);
    await page.setViewportSize({ width: 680, height: 1500 });
    await frames(page, 2);
    expect(await blocked(), 'right after a resize').toBe(false);
    await expect(scroll).toHaveAttribute('data-overflow', 'true');
    await scroll.evaluate((el) => {
      const w = window as unknown as { __sawScrolling?: boolean };
      w.__sawScrolling = false;
      new MutationObserver(() => (w.__sawScrolling ||= el.classList.contains('scrolling'))).observe(el, { attributes: true, attributeFilter: ['class'] });
      el.scrollBy(60, 0);
    });
    await expect.poll(() => page.evaluate(() => (window as unknown as { __sawScrolling?: boolean }).__sawScrolling)).toBe(true);
    await expect.poll(blocked).toBe(false);
  });
});

test.describe('moves (#10)', () => {
  const files = (page: Page) => manuscriptFiles(page);

  test('dragging Cap Pos before Lanterns leaves the binder drag\'s two _folder.yaml files and file move', async ({ page }) => {
    await plot(page);
    const lanterns = card(page, 'Lanterns on the Water', 'main');
    await dragCard(page, card(page, 'Cap Pos'), await cell(page, CH1, 'main'), { before: lanterns });
    await waitForIpc(page, 'node_move');
    await expect(card(page, 'Cap Pos', 'main')).toBeVisible();
    const grid = await files(page);

    const u = await fresh(page);
    await showView(page, 'write');
    await pointerDrag(page, u.node('Cap Pos'), u.node('Lanterns on the Water'), 0.2);
    await waitForIpc(page, 'node_move');
    const binder = await files(page);

    expect(Object.keys(grid).sort()).toEqual(Object.keys(binder).sort());
    for (const path of Object.keys(binder).filter((p) => p.endsWith('_folder.yaml'))) expect(grid[path], path).toBe(binder[path]);
  });

  test('Platform at Dusk to Kai\'s letters: plotlines [main] becomes [kai-letters], nothing else', async ({ page }) => {
    await plot(page);
    const before = await diskText(page, 'Platform at Dusk.md');
    const mark = await ipcMark(page);
    await dragCard(page, card(page, 'Platform at Dusk'), await cell(page, CH1, 'kai-letters'));
    await waitForIpc(page, 'doc_set_meta', { since: mark });
    const after = await diskText(page, 'Platform at Dusk.md');
    expect(diffLines(before, after)).toEqual({ removed: ['  plotlines: [main]'], added: ['  plotlines: [kai-letters]'] });
    expect(await callsSince(page, 'node_move', mark)).toHaveLength(0);
    await expect(card(page, 'Platform at Dusk', 'kai-letters')).toBeVisible();
    await expect(card(page, 'Platform at Dusk', 'main')).toHaveCount(0);
  });

  test('with Shift the row is added: [main, kai-letters]', async ({ page }) => {
    await plot(page);
    const before = await diskText(page, 'Platform at Dusk.md');
    const mark = await ipcMark(page);
    const target = await cell(page, CH1, 'kai-letters');
    await dragCard(page, card(page, 'Platform at Dusk'), target, { shift: true, release: false });
    await expect(target).toHaveAttribute('data-drop-mode', 'add');
    await page.mouse.up();
    await page.keyboard.up('Shift');
    await waitForIpc(page, 'doc_set_meta', { since: mark });
    expect(diffLines(before, await diskText(page, 'Platform at Dusk.md'))).toEqual({ removed: ['  plotlines: [main]'], added: ['  plotlines: [main, kai-letters]'] });
    await expect(card(page, 'Platform at Dusk')).toHaveCount(2);
  });

  test('onto No plotline the plotlines line goes', async ({ page }) => {
    await plot(page);
    const before = await diskText(page, 'Platform at Dusk.md');
    const mark = await ipcMark(page);
    await dragCard(page, card(page, 'Platform at Dusk'), await cell(page, CH1, ''));
    await waitForIpc(page, 'doc_set_meta', { since: mark });
    expect(diffLines(before, await diskText(page, 'Platform at Dusk.md'))).toEqual({ removed: ['  plotlines: [main]'], added: [] });
    await expect(card(page, 'Platform at Dusk', '')).toBeVisible();
  });

  test('a scene in two rows: dragging the echo in the harbour row replaces only harbour', async ({ page }) => {
    await plot(page);
    const before = await diskText(page, 'Toko Alat Tulis Kisaragi.md');
    const mark = await ipcMark(page);
    await dragCard(page, card(page, 'Toko Alat Tulis Kisaragi', 'harbour'), await cell(page, CH1, 'kai-letters'));
    await waitForIpc(page, 'doc_set_meta', { since: mark });
    const diff = diffLines(before, await diskText(page, 'Toko Alat Tulis Kisaragi.md'));
    expect(diff).toEqual({ removed: ['  plotlines: [main, harbour]'], added: ['  plotlines: [main, kai-letters]'] });
  });

  test('a diagonal drag moves the scene and changes its plotline', async ({ page }) => {
    await plot(page);
    const mark = await ipcMark(page);
    await dragCard(page, card(page, 'Platform at Dusk'), await cell(page, BAB2, 'kai-letters'));
    await waitForIpc(page, 'doc_set_meta', { since: mark });
    expect(await callsSince(page, 'node_move', mark)).toHaveLength(1);
    expect(await callsSince(page, 'doc_set_meta', mark)).toHaveLength(1);
    expect(diffLines('', await diskText(page, 'Platform at Dusk.md')).added).toContain('  plotlines: [kai-letters]');
    expect(await cardTitles(await cell(page, BAB2, 'kai-letters'))).toContain('Platform at Dusk');
  });

  test('Escape mid-drag and a drop outside the grid send nothing', async ({ page }) => {
    await plot(page);
    const mark = await ipcMark(page);
    const target = await cell(page, BAB2, 'kai-letters');
    await dragCard(page, card(page, 'Platform at Dusk'), target, { release: false });
    await expect(card(page, 'Platform at Dusk')).toHaveAttribute('data-dragging', 'true');
    await page.keyboard.press('Escape');
    await page.mouse.up();
    await expect(card(page, 'Platform at Dusk')).not.toHaveAttribute('data-dragging', 'true');
    expect(await noWrites(page, mark)).toEqual([]);
    await dragCard(page, card(page, 'Platform at Dusk'), target, { release: false });
    await page.mouse.move(4, 300, { steps: 8 });
    await page.mouse.up();
    expect(await noWrites(page, mark)).toEqual([]);
    expect(await cardTitles(await cell(page, CH1, 'main'))).toEqual(CELLS[CH1].main);
  });

  test.describe('scrolled sideways (680 px wide, where the chapters overflow)', () => {
    test.use({ viewport: { width: 680, height: 1500 } });
    test('a release over a row header (cells scrolled under it) drops nothing; the bar is never drawn over it (review fix)', async ({ page }) => {
      const u = await plot(page);
      if ((await u.contentsToggle.getAttribute('aria-expanded')) === 'true') await page.keyboard.press('Control+Backslash');
      await expect(u.contentsToggle).toHaveAttribute('aria-expanded', 'false');
      await expect(tid(page, 'plot-scroll')).toHaveAttribute('data-overflow', 'true');
      await tid(page, 'plot-scroll').evaluate((el) => (el.scrollLeft = 240));
      await expect(tid(page, 'plot-scroll')).not.toHaveClass(/scrolling/);
      const mark = await ipcMark(page);
      const header = page.locator('[data-testid="plot-row"][data-plotline="main"] [data-testid="plot-row-header"]');
      const h = (await header.boundingBox())!;
      const c = (await card(page, 'Cap Pos').boundingBox())!;
      await page.mouse.move(c.x + c.width / 2, c.y + 20);
      await page.mouse.down();
      await page.mouse.move(c.x + c.width / 2 - 10, c.y + 26, { steps: 3 });
      await page.mouse.move(h.x + h.width - 12, h.y + h.height / 2, { steps: 4 });
      const under = await page.evaluate(([x, y]) => {
        const sc = document.querySelector<HTMLElement>('[data-testid="plot-scroll"]')!;
        const cells = [...document.querySelectorAll<HTMLElement>('[data-testid="plot-cell"]')];
        return { scrollLeft: sc.scrollLeft, hidden: cells.filter((el) => { const r = el.getBoundingClientRect(); return x >= r.left && x < r.right && y >= r.top && y < r.bottom; }).map((el) => el.dataset.column) };
      }, [h.x + h.width - 12, h.y + h.height / 2] as const);
      expect(under.hidden.length, `a cell is under the header (scrollLeft ${under.scrollLeft})`).toBe(1);
      await expect(page.locator('[data-testid="plot-cell"][data-drop="true"]')).toHaveCount(0);
      const bar = tid(page, 'plot-drop-indicator');
      if (await bar.isVisible()) expect((await bar.boundingBox())!.x, 'the bar starts right of the row headers').toBeGreaterThanOrEqual(h.x + h.width - 1);
      await page.mouse.up();
      await page.waitForTimeout(150);
      expect(await noWrites(page, mark)).toEqual([]);
    });
  });

  test('a drop on its own spot sends nothing', async ({ page }) => {
    await plot(page);
    const mark = await ipcMark(page);
    const own = await cell(page, CH1, 'main');
    const last = card(page, 'Lanterns on the Water', 'main');
    await dragCard(page, last, own);
    expect(await noWrites(page, mark)).toEqual([]);
  });

  test('a drop onto the placeholder column makes Chapter 3 in Part Two, moves the scene in and removes the placeholder', async ({ page }) => {
    await page.setViewportSize({ width: 1900, height: 1500 });
    await plot(page);
    const tree = await mock.tree(page);
    const part2 = nodeIn(tree, 'Part Two: Undertow').id;
    const mark = await ipcMark(page);
    await dragCard(page, card(page, 'Platform at Dusk'), await cellByKey(page, 'ph:ph3chapr', 'main'));
    await expect.poll(async () => (await kalemYaml(page)).includes('ph3chapr')).toBe(false);
    const created = await callsSince(page, 'node_create', mark);
    expect(created).toHaveLength(1);
    expect(created[0].args).toMatchObject({ parent: part2, kind: 'folder', title: CH3 });
    const moves = await callsSince(page, 'node_move', mark);
    expect(moves).toHaveLength(1);
    expect(moves[0].args).toMatchObject({ id: nodeIn(tree, 'Platform at Dusk').id });
    expect((await columns(page)).map((c) => c.title)).toEqual([CH1, BAB2, CH3]);
    await expect(columnHeader(page, CH3)).toHaveAttribute('data-kind', 'chapter');
    await expect(card(page, 'Platform at Dusk', 'main')).toBeVisible();
  });

  const KEYS: { name: string; key: string; check: (page: Page, before: Record<string, string>) => Promise<void> }[] = [
    {
      name: 'Alt+ArrowRight moves the scene to the end of the next chapter',
      key: 'Alt+ArrowRight',
      check: async (page) => {
        const tree = await mock.tree(page);
        const bab2 = nodeIn(tree, BAB2);
        expect(bab2.children.map((c) => c.title)).toEqual(['Cap Pos', 'Kai Returns', 'Letters in the Tide', 'Platform at Dusk']);
        expect(await orderLine(page, 'Bab 2 Surat Garam/_folder.yaml')).toBe(`order: [${bab2.children.map((c) => c.id).join(', ')}]`);
      },
    },
    {
      name: 'Alt+ArrowDown replaces the row with the next one',
      key: 'Alt+ArrowDown',
      check: async (page, before) => {
        expect(diffLines(before['Platform at Dusk.md'], await diskText(page, 'Platform at Dusk.md'))).toEqual({ removed: ['  plotlines: [main]'], added: ['  plotlines: [kai-letters]'] });
      },
    },
    {
      name: 'Alt+Shift+ArrowDown adds the next row',
      key: 'Alt+Shift+ArrowDown',
      check: async (page, before) => {
        expect(diffLines(before['Platform at Dusk.md'], await diskText(page, 'Platform at Dusk.md'))).toEqual({ removed: ['  plotlines: [main]'], added: ['  plotlines: [main, kai-letters]'] });
      },
    },
  ];
  for (const k of KEYS) {
    test(k.name, async ({ page }) => {
      await plot(page);
      const before = { 'Platform at Dusk.md': await diskText(page, 'Platform at Dusk.md') };
      const mark = await ipcMark(page);
      const c = card(page, 'Platform at Dusk', 'main');
      await c.focus();
      await page.keyboard.press(k.key);
      await expect.poll(async () => (await noWrites(page, mark)).length).toBeGreaterThan(0);
      await k.check(page, before);
      const a = await active(page);
      expect(a.tid).toBe('plot-card');
      expect(a.id).toBe(nodeIn(await mock.tree(page), 'Platform at Dusk').id);
      await expect(tid(page, 'plot-announce')).toContainText('Platform at Dusk');
    });
  }

  test('Alt+ArrowUp from the kai row goes back up and Alt+ArrowLeft goes to the end of the previous chapter', async ({ page }) => {
    await plot(page);
    const c = card(page, 'Cap Pos');
    await c.focus();
    await page.keyboard.press('Alt+ArrowLeft');
    await expect.poll(async () => nodeIn(await mock.tree(page), CH1).children.map((x) => x.title)).toEqual(['Platform at Dusk', 'Toko Alat Tulis Kisaragi', 'Lanterns on the Water', 'Cap Pos']);
    expect((await active(page)).id).toBe((await mock.findId(page, 'Cap Pos'))!);
    await page.keyboard.press('Alt+ArrowUp');
    await expect.poll(async () => diffLines('', await diskText(page, 'Cap Pos.md')).added.find((l) => l.startsWith('  plotlines:'))).toBe('  plotlines: [main]');
  });

  for (const [key, binderKey] of [['Alt+PageDown', 'Alt+ArrowDown'], ['Alt+PageUp', 'Alt+ArrowUp']] as const) {
    test(`${key} on a card leaves the _folder.yaml the binder's ${binderKey} leaves`, async ({ page }) => {
      await plot(page);
      const title = key === 'Alt+PageDown' ? 'Platform at Dusk' : 'Lanterns on the Water';
      await card(page, title, 'main').focus();
      await page.keyboard.press(key);
      await waitForIpc(page, 'node_move');
      const grid = await manuscriptFiles(page);
      expect((await active(page)).id).toBe((await mock.findId(page, title))!);
      const u = await fresh(page);
      await showView(page, 'write');
      await u.node(title).press(binderKey);
      await waitForIpc(page, 'node_move');
      const binder = await manuscriptFiles(page);
      for (const path of Object.keys(binder).filter((p) => p.endsWith('_folder.yaml'))) expect(grid[path], path).toBe(binder[path]);
    });
  }

  test('story order: Alt+ArrowRight writes the next column\'s story_sort; into Unsorted the line goes', async ({ page }) => {
    await plot(page);
    await tid(page, 'plot-order-story').click();
    await expect(tid(page, 'plot-view')).toHaveAttribute('data-order', 'story');
    const before = await diskText(page, 'Platform at Dusk.md');
    await card(page, 'Platform at Dusk').focus();
    await page.keyboard.press('Alt+ArrowRight');
    await expect.poll(async () => diffLines(before, await diskText(page, 'Platform at Dusk.md')).added.join('|')).toMatch(/^ {2}story_sort: .*1989-08-14T21/);
    const kaiBefore = await diskText(page, 'Kai Returns.md');
    await card(page, 'Kai Returns').focus();
    await page.keyboard.press('Alt+ArrowRight');
    await expect.poll(async () => diffLines(kaiBefore, await diskText(page, 'Kai Returns.md'))).toEqual({ removed: [expect.stringMatching(/^ {2}story_sort: /)], added: [] });
    await expect(card(page, 'Kai Returns')).toBeFocused();
  });
});

test.describe('keyboard (#11)', () => {
  test('the grid is one tab stop; Tab from the toolbar lands in it', async ({ page }) => {
    await plot(page);
    await expect(page.locator('[data-testid="plot-grid"] [tabindex="0"]')).toHaveCount(1);
    await expect(page.locator('[data-testid="plot-beat-ruler"] [tabindex="0"]')).toHaveCount(1);
    await tid(page, 'plot-overview-toggle').focus();
    await page.keyboard.press('Tab');
    expect(await page.evaluate(() => !!document.activeElement?.closest('[data-testid="plot-beat-ruler"]'))).toBe(true);
    await page.keyboard.press('Tab');
    expect(await page.evaluate(() => !!document.activeElement?.closest('[data-testid="plot-grid"]'))).toBe(true);
  });

  test('arrows move card by card in a stack and across cells, Home/End along the row, Ctrl+Home/End to the corners', async ({ page }) => {
    await plot(page);
    await card(page, 'Platform at Dusk', 'main').focus();
    const id = async (title: string) => (await mock.findId(page, title))!;
    await page.keyboard.press('ArrowDown');
    expect((await active(page)).id).toBe(await id('Toko Alat Tulis Kisaragi'));
    await page.keyboard.press('ArrowDown');
    expect((await active(page)).id).toBe(await id('Lanterns on the Water'));
    await page.keyboard.press('ArrowUp');
    expect((await active(page)).id).toBe(await id('Toko Alat Tulis Kisaragi'));
    await page.keyboard.press('ArrowRight');
    expect(await active(page)).toMatchObject({ tid: 'plot-cell', column: await column(page, BAB2), plotline: 'main' });
    await page.keyboard.press('ArrowDown');
    expect((await active(page)).id).toBe(await id('Cap Pos'));
    await page.keyboard.press('End');
    expect(await active(page)).toMatchObject({ column: 'ph:ph3chapr', plotline: 'kai-letters' });
    await page.keyboard.press('Home');
    expect(await active(page)).toMatchObject({ column: await column(page, CH1), plotline: 'kai-letters' });
    await page.keyboard.press('Control+End');
    expect(await active(page)).toMatchObject({ column: 'ph:ph3chapr', plotline: '' });
    await page.keyboard.press('Control+Home');
    expect((await active(page)).id).toBe(await id('Platform at Dusk'));
    await expect(page.locator('[data-testid="plot-grid"] [tabindex="0"]')).toHaveCount(1);
  });

  test('a letter on an empty cell opens its input with that letter; Escape closes it with the focus back', async ({ page }) => {
    await plot(page);
    const empty = await cell(page, CH1, 'kai-letters');
    await empty.focus();
    await page.keyboard.press('x');
    const input = tid(page, 'plot-cell-input');
    await expect(input).toBeFocused();
    await expect(input).toHaveValue('x');
    const mark = await ipcMark(page);
    await page.keyboard.press('Escape');
    await expect(input).toBeHidden();
    await expect(empty).toBeFocused();
    expect(await noWrites(page, mark)).toEqual([]);
  });

  test('F2 on a card changes its scene file name and one title line', async ({ page }) => {
    await plot(page);
    const before = await diskText(page, 'Cap Pos.md');
    const mark = await ipcMark(page);
    await card(page, 'Cap Pos').focus();
    await page.keyboard.press('F2');
    const input = tid(page, 'plot-card-rename');
    await expect(input).toBeFocused();
    await page.keyboard.press('Control+a');
    await page.keyboard.type('Cap Pos Dua');
    await page.keyboard.press('Enter');
    await waitForIpc(page, 'node_rename', { since: mark });
    await waitForIpc(page, 'node_rename_file', { since: mark });
    const diff = diffLines(before, await diskText(page, 'Cap Pos Dua.md'));
    expect({ removed: diff.removed.map(unquote), added: diff.added.map(unquote) }).toEqual({ removed: ['title: Cap Pos'], added: ['title: Cap Pos Dua'] });
    await expect(card(page, 'Cap Pos Dua')).toBeFocused();
  });

  test.describe('at 1440 × 900', () => {
    test.use({ viewport: { width: 1440, height: 900 } });
    test('near the window\'s bottom the card menu opens upwards as a whole box, its Plotlines group too (integration fix)', async ({ page }) => {
      await plot(page);
      const inWindow = async () => {
        const box = (await tid(page, 'plot-card-menu').boundingBox())!;
        expect(box.height, 'the menu is a whole box (not pinned top and bottom)').toBeGreaterThan(150);
        expect(box.y).toBeGreaterThanOrEqual(0);
        expect(box.y + box.height).toBeLessThanOrEqual(900);
        const last = (await tid(page, 'plot-card-menu-trash').boundingBox())!;
        expect(last.y + last.height, 'its last item inside the menu').toBeLessThanOrEqual(box.y + box.height);
      };
      await card(page, 'Cap Pos').focus();
      await page.keyboard.press('Shift+F10');
      await expect(tid(page, 'plot-card-menu')).toBeVisible();
      await inWindow();
      await tid(page, 'plot-card-menu-plotlines').click();
      await expect(tid(page, 'plot-card-menu-plotlines-harbour')).toBeVisible();
      await inWindow();
    });
  });

  test.describe('at 1280 × 620 with bottom inspector open and scrolled body', () => {
    test.use({ viewport: { width: 1280, height: 620 } });
    test('expanding the 15-beat Save the Cat submenu escapes scrolled ancestors, writes a new beat, and dismisses when scrolled out without yanking scroll back', async ({ page }) => {
      await plot(page);
      await tid(page, 'plot-structure').click();
      await page.locator('[role="option"][data-value="save-the-cat"]').click();
      expect(await diskText(page, 'Cap Pos.md')).not.toContain('beat: catalyst');
      const cap = card(page, 'Cap Pos');
      await cap.click();
      await expect(cap).toHaveAttribute('aria-current', 'true');
      await expect(tid(page, 'plot-inspector')).toBeVisible();
      await cap.focus();
      const scrollTopBeforeMenu = await page.evaluate(() => {
        const body = document.querySelector<HTMLElement>('[data-testid="plot-view"] > .body');
        if (!body) throw new Error('plot-view > .body missing');
        body.scrollTop = 48;
        return body.scrollTop;
      });
      expect(scrollTopBeforeMenu, 'plot-view > .body is actually scrolled before Shift+F10').toBeGreaterThan(0);

      await page.keyboard.press('Shift+F10');
      await expect(tid(page, 'plot-card-menu')).toBeVisible();
      await tid(page, 'plot-card-menu-beat').click();
      const menuBox = (await tid(page, 'plot-card-menu').boundingBox())!;
      expect(menuBox.y).toBeGreaterThanOrEqual(0);
      expect(menuBox.y + menuBox.height).toBeLessThanOrEqual(620);
      const catalyst = tid(page, 'plot-card-menu-beat-catalyst');
      await expect(catalyst).toBeVisible();
      const hitMenu = await catalyst.evaluate((el) => {
        const r = el.getBoundingClientRect();
        const topEl = document.elementFromPoint(r.left + r.width / 2, r.top + r.height / 2);
        return !!topEl && (topEl === el || el.contains(topEl));
      });
      expect(hitMenu, 'catalyst beat item receives direct pointer hits above header').toBe(true);
      await catalyst.click();
      await expect.poll(async () => await diskText(page, 'Cap Pos.md')).toContain('beat: catalyst');

      await cap.focus();
      await page.keyboard.press('Shift+F10');
      await expect(tid(page, 'plot-card-menu')).toBeVisible();
      await tid(page, 'plot-card-menu-beat').click();
      const scrolledOut = await page.evaluate(() => {
        const body = document.querySelector<HTMLElement>('[data-testid="plot-view"] > .body')!;
        body.scrollTop = body.scrollHeight;
        return body.scrollTop;
      });
      await expect(tid(page, 'plot-card-menu')).toHaveCount(0);
      const scrollAfterClose = await page.evaluate(() => document.querySelector<HTMLElement>('[data-testid="plot-view"] > .body')!.scrollTop);
      expect(scrollAfterClose, 'scroll dismissal preserves user scroll position').toBeGreaterThanOrEqual(scrolledOut - 2);
    });
  });

  test.describe('at 720 × 480 minimum window height', () => {
    test.use({ viewport: { width: 720, height: 480 } });
    test('promoted 15-beat submenu stays within 720×480 bounds and first/last items stay reachable above titlebar', async ({ page }) => {
      await plot(page);
      await tid(page, 'plot-structure').click();
      await page.locator('[role="option"][data-value="save-the-cat"]').click();
      const cap = card(page, 'Cap Pos');
      await cap.focus();
      await page.keyboard.press('Shift+F10');
      await expect(tid(page, 'plot-card-menu')).toBeVisible();
      await tid(page, 'plot-card-menu-beat').click();
      const menu = tid(page, 'plot-card-menu');
      const box = (await menu.boundingBox())!;
      expect(box.x).toBeGreaterThanOrEqual(0);
      expect(box.x + box.width).toBeLessThanOrEqual(720);
      expect(box.y).toBeGreaterThanOrEqual(0);
      expect(box.y + box.height).toBeLessThanOrEqual(480);

      const firstItem = menu.locator('[role^="menuitem"]').first();
      const lastItem = menu.locator('[role^="menuitem"]').last();
      await page.keyboard.press('Home');
      await expect(firstItem).toBeFocused();
      const firstHit = await firstItem.evaluate((el) => {
        const r = el.getBoundingClientRect();
        const topEl = document.elementFromPoint(r.left + r.width / 2, r.top + r.height / 2);
        return !!topEl && (topEl === el || el.contains(topEl));
      });
      expect(firstHit, 'first command receives pointer hits above titlebar in 480px window').toBe(true);

      await page.keyboard.press('End');
      await expect(lastItem).toBeFocused();
      const lastHit = await lastItem.evaluate((el) => {
        const r = el.getBoundingClientRect();
        const topEl = document.elementFromPoint(r.left + r.width / 2, r.top + r.height / 2);
        return !!topEl && (topEl === el || el.contains(topEl));
      });
      expect(lastHit, 'last command receives pointer hits after scrolling to end in 480px window').toBe(true);

      await page.keyboard.press('Escape');
      await expect(menu).toHaveCount(0);

      for (let i = 0; i < 4; i++) await tid(page, 'plot-add-column').click();
      const firstColMenuBtn = tid(page, 'plot-column-menu').first();
      await firstColMenuBtn.click();
      await expect(tid(page, 'plot-column-actions')).toBeVisible();
      const scrolledLeft = await page.evaluate(() => {
        const scroller = document.querySelector<HTMLElement>('[data-testid="plot-view"] .scroll');
        if (!scroller) throw new Error('plot-view .scroll missing');
        scroller.scrollLeft = scroller.scrollWidth;
        return scroller.scrollLeft;
      });
      expect(scrolledLeft, 'grid actually scrolled horizontally').toBeGreaterThan(200);
      await expect(tid(page, 'plot-column-actions')).toHaveCount(0);
      const scrollLeftAfter = await page.evaluate(() => document.querySelector<HTMLElement>('[data-testid="plot-view"] .scroll')!.scrollLeft);
      expect(scrollLeftAfter, 'column menu scroll dismissal preserves horizontal scroll').toBeGreaterThanOrEqual(scrolledLeft - 2);
    });
  });

  test('Shift+F10 opens the card menu: Plotlines and Beat write the lines #10 and #16 name; Escape returns the focus', async ({ page }) => {
    await plot(page);
    const cap = card(page, 'Cap Pos');
    await cap.focus();
    await page.keyboard.press('Shift+F10');
    await expect(tid(page, 'plot-card-menu')).toBeVisible();
    await page.keyboard.press('Escape');
    await expect(tid(page, 'plot-card-menu')).toBeHidden();
    await expect(cap).toBeFocused();

    const before = await diskText(page, 'Cap Pos.md');
    await page.keyboard.press('Shift+F10');
    await pickGroup(page, 'plotlines', 'harbour');
    await expect.poll(async () => diffLines(before, await diskText(page, 'Cap Pos.md'))).toEqual({ removed: ['  plotlines: [kai-letters]'], added: ['  plotlines: [kai-letters, harbour]'] });

    const toko = card(page, 'Toko Alat Tulis Kisaragi', 'main');
    const tokoBefore = await diskText(page, 'Toko Alat Tulis Kisaragi.md');
    await toko.focus();
    await page.keyboard.press('ContextMenu');
    await pickGroup(page, 'beat', 'midpoint');
    await expect.poll(async () => diffLines(tokoBefore, await diskText(page, 'Toko Alat Tulis Kisaragi.md'))).toEqual({ removed: [], added: ['  beat: midpoint'] });
  });

  test('unticking the card\'s own row in its menu: the menu goes and the keys follow the card to its other row (review fix)', async ({ page }) => {
    await plot(page);
    const toko = card(page, 'Toko Alat Tulis Kisaragi', 'main');
    const id = (await toko.getAttribute('data-id'))!;
    await toko.focus();
    await page.keyboard.press('Shift+F10');
    await pickGroup(page, 'plotlines', 'main');
    await expect(card(page, 'Toko Alat Tulis Kisaragi', 'main')).toHaveCount(0);
    await expect(tid(page, 'plot-card-menu')).toHaveCount(0);
    const there = card(page, 'Toko Alat Tulis Kisaragi', 'harbour');
    await expect(there).toBeFocused();
    expect((await active(page)).id).toBe(id);
    await page.keyboard.press('ArrowUp');
    expect((await active(page)).tid).toMatch(/plot-card|plot-cell/);
    await there.focus();
    await page.keyboard.press('Shift+F10');
    await pickGroup(page, 'plotlines', 'main');
    await expect(card(page, 'Toko Alat Tulis Kisaragi', 'main')).toBeVisible();
    await page.keyboard.press('Escape');
    await expect(tid(page, 'plot-card-menu')).toHaveCount(0);
  });

  test('Tab reaches every toolbar control, each row header and each column\'s menu button', async ({ page }) => {
    await plot(page);
    const wanted = ['plot-order-manuscript', 'plot-plan', 'plot-guide-open', 'plot-structure', 'plot-synopses', 'plot-add-plotline', 'plot-add-column'];
    const seen = new Set<string>();
    await tid(page, 'plot-plan').focus();
    for (let i = 0; i < 80; i++) {
      const a = await page.evaluate(() => {
        const e = document.activeElement as HTMLElement;
        const row = e.closest('[data-testid="plot-row"]');
        const col = e.closest('[data-testid="plot-column"]');
        return {
          tid: e.dataset.testid ?? '',
          rowHeader: !!e.closest('[data-testid="plot-row-header"]') && row ? `row:${row.getAttribute('data-plotline')}` : '',
          colMenu: e.dataset.testid === 'plot-column-menu' && col ? `col:${col.getAttribute('data-column')}` : '',
        };
      });
      for (const s of [a.tid, a.rowHeader, a.colMenu]) if (s) seen.add(s);
      await page.keyboard.press('Tab');
    }
    expect(seen.has('plot-order-manuscript') || seen.has('plot-order-story')).toBe(true);
    for (const id of wanted.slice(1)) expect(seen.has(id), id).toBe(true);
    for (const r of ROWS.filter((x) => x.plotline)) expect(seen.has(`row:${r.plotline}`), `row ${r.title}`).toBe(true);
    expect(seen.has('row:'), 'No plotline').toBe(false);
    await expect(page.locator('[data-testid="plot-row"][data-plotline=""] [data-testid="plot-row-menu"]')).toHaveCount(0);
    for (const c of COLUMNS) {
      const key = c.kind === 'placeholder' ? 'ph:ph3chapr' : await column(page, c.title);
      expect(seen.has(`col:${key}`), c.title).toBe(true);
    }
  });
});

test.describe('plotlines and columns (#12)', () => {
  const header = (page: Page, plotline: string): Locator => page.locator(`[data-testid="plot-row"][data-plotline="${plotline}"] [data-testid="plot-row-header"]`);

  test('F2 on a row header renames the plotline: one changed plotlines line', async ({ page }) => {
    await plot(page);
    const before = await kalemYaml(page);
    await header(page, 'main').focus();
    await page.keyboard.press('F2');
    const input = tid(page, 'plot-row-rename');
    await expect(input).toBeFocused();
    await page.keyboard.press('Control+a');
    await page.keyboard.type('Primary');
    await page.keyboard.press('Enter');
    await expect.poll(async () => diffLines(before, await kalemYaml(page))).toEqual({ removed: ['  - { id: main, name: Main plot }'], added: ['  - { id: main, name: Primary }'] });
    await expect(header(page, 'main').getByTestId('plot-row-title')).toHaveText('Primary');
  });

  test('Alt+ArrowDown on a row header swaps two plotlines lines', async ({ page }) => {
    await plot(page);
    await header(page, 'main').focus();
    await page.keyboard.press('Alt+ArrowDown');
    await expect.poll(async () => plotlineIds(await kalemYaml(page))).toEqual(['kai-letters', 'main', 'harbour']);
    expect((await rows(page)).map((r) => r.plotline)).toEqual(['kai-letters', 'main', 'harbour', '']);
  });

  test('Remove… asks first, then takes the line out and leaves every scene file byte for byte', async ({ page }) => {
    const u = await plot(page);
    const filesBefore = await manuscriptFiles(page);
    await header(page, 'kai-letters').getByTestId('plot-row-menu').click();
    await tid(page, 'plot-row-actions-remove').click();
    await expect(u.confirm.sheet).toBeVisible();
    await expect(u.confirm.sheet).toContainText("Kai's letters");
    await tid(page, 'confirm-ok').click();
    await expect.poll(async () => plotlineIds(await kalemYaml(page))).toEqual(['main', 'harbour']);
    expect(await manuscriptFiles(page)).toEqual(filesBefore);
    expect(await cardTitles(await cell(page, BAB2, ''))).toEqual(['Cap Pos', 'Kai Returns', 'Letters in the Tide']);
    await expect(page.locator('[data-testid="plot-row"][data-plotline="kai-letters"]')).toHaveCount(0);
  });

  test('Cancel on the confirm sheet sends nothing', async ({ page }) => {
    const u = await plot(page);
    const mark = await ipcMark(page);
    await header(page, 'kai-letters').getByTestId('plot-row-menu').click();
    await tid(page, 'plot-row-actions-remove').click();
    await expect(u.confirm.sheet).toBeVisible();
    await tid(page, 'confirm-cancel').click();
    await expect(u.confirm.sheet).toBeHidden();
    expect(await noWrites(page, mark)).toEqual([]);
    expect(await mock.plotWrites(page)).toEqual([]);
  });

  test('F2 on a chapter column header renames its folder: only its _folder.yaml title line changes', async ({ page }) => {
    await plot(page);
    const suffix = 'Chapter 1 The Last Ferry/_folder.yaml';
    const before = await diskText(page, suffix);
    const filesBefore = await manuscriptFiles(page);
    await columnHeader(page, CH1).focus();
    await page.keyboard.press('F2');
    await expect(tid(page, 'plot-column-rename')).toBeFocused();
    await page.keyboard.press('Control+a');
    await page.keyboard.type('Chapter One');
    await page.keyboard.press('Enter');
    await expect(columnHeader(page, 'Chapter One')).toBeVisible();
    const diff = diffLines(before, await diskText(page, suffix));
    expect(diff.added.map(unquote)).toEqual(['title: Chapter One']);
    expect(diff.removed).toHaveLength(1);
    const filesAfter = await manuscriptFiles(page);
    expect(Object.keys(filesAfter).filter((p) => filesAfter[p] !== filesBefore[p])).toEqual([`manuscript/Part One Low Tide/${suffix}`]);
  });

  test('every item of the last plotline\'s menu can be clicked (the next row\'s header does not cover it)', async ({ page }) => {
    const u = await plot(page);
    await header(page, 'harbour').getByTestId('plot-row-menu').click();
    await tid(page, 'plot-row-actions-remove').click({ timeout: 3_000 });
    await expect(u.confirm.sheet).toBeVisible();
    await expect(u.confirm.sheet).toContainText('The harbour');
  });

  test('a chapter column\'s Rename (menu) changes only its _folder.yaml title line', async ({ page }) => {
    await plot(page);
    const suffix = 'Chapter 1 The Last Ferry/_folder.yaml';
    const before = await diskText(page, suffix);
    const filesBefore = await manuscriptFiles(page);
    await columnHeader(page, CH1).getByTestId('plot-column-menu').click();
    await tid(page, 'plot-column-actions-rename').click();
    const input = tid(page, 'plot-column-rename');
    await expect(input).toBeFocused();
    await page.keyboard.press('Control+a');
    await page.keyboard.type('Chapter One');
    await page.keyboard.press('Enter');
    await expect(columnHeader(page, 'Chapter One')).toBeVisible();
    const diff = diffLines(before, await diskText(page, suffix));
    expect(diff.added.map(unquote)).toEqual(['title: Chapter One']);
    expect(diff.removed).toHaveLength(1);
    expect(diff.removed[0]).toMatch(/^title: /);
    const filesAfter = await manuscriptFiles(page);
    expect(Object.keys(filesAfter).filter((p) => filesAfter[p] !== filesBefore[p])).toEqual([`manuscript/Part One Low Tide/${suffix}`]);
  });

  test('Open on the corkboard shows that chapter\'s board', async ({ page }) => {
    const u = await plot(page);
    const id = nodeIn(await mock.tree(page), BAB2).id;
    await columnHeader(page, BAB2).getByTestId('plot-column-menu').click();
    await tid(page, 'plot-column-actions-board').click();
    await expect(u.app).toHaveAttribute('data-view', 'corkboard');
    await expect(u.corkboard).toHaveAttribute('data-scope', `folder:${id}`);
  });

  test('a placeholder column\'s menu Rename starts renaming', async ({ page }) => {
    await plot(page);
    await columnHeader(page, CH3).getByTestId('plot-column-menu').click();
    await tid(page, 'plot-column-actions-rename').click();
    await expect(tid(page, 'plot-column-rename')).toBeFocused();
    await page.keyboard.press('Control+a');
    await page.keyboard.type('Epilogue');
    await page.keyboard.press('Enter');
    await expect(columnHeader(page, 'Epilogue')).toBeVisible();
    expect(placeholders(await kalemYaml(page))[0]).toMatchObject({ id: 'ph3chapr', title: 'Epilogue' });
  });

  test('a placeholder whose part went to the trash: the structure, Add column and a stub typed into it all still write (review fix)', async ({ page }) => {
    const u = await plot(page);
    const part2 = nodeIn(await mock.tree(page), 'Part Two: Undertow').id;
    await page.getByRole('treeitem').filter({ hasText: 'Part Two: Undertow' }).first().hover();
    await u.nodeMenu('Part Two: Undertow').click();
    await page.getByTestId('binder-menu-trash').click();
    await waitForIpc(page, 'node_trash');
    await showView(page, 'plot');
    await expect.poll(async () => (await columns(page)).map((c) => c.key).at(-1)).toBe('ph:ph3chapr');
    await pickOption(page, 'plot-structure', 'three-act');
    await expect.poll(async () => plotBlock(await kalemYaml(page))).toContain('  structure: three-act\n');
    expect(plotBlock(await kalemYaml(page))).toContain(`parent: ${part2}`);
    await tid(page, 'plot-add-column').click();
    await expect.poll(async () => (plotBlock(await kalemYaml(page)).match(/^ {4}- \{ id:/gm) ?? []).length).toBe(2);
    const mark = await ipcMark(page);
    await cellByKey(page, 'ph:ph3chapr', 'main').focus();
    await page.keyboard.type('Into the dark');
    await page.keyboard.press('Enter');
    await expect.poll(async () => (await kalemYaml(page)).includes('ph3chapr')).toBe(false);
    const folders = (await callsSince(page, 'node_create', mark)).filter((e) => (e.args as { kind: string }).kind === 'folder');
    expect(folders).toHaveLength(1);
    expect(folders[0].args).toMatchObject({ parent: await rootId(page), title: CH3 });
    await expect(card(page, 'Into the dark', 'main')).toBeVisible();
    await expect(u.toasts.and(page.locator('[data-kind="error"]'))).toHaveCount(0);
  });

  test('a placeholder: Add column, Rename, Move left and Remove are one plot_set each, with the expected lines', async ({ page }) => {
    await plot(page);
    const part2 = nodeIn(await mock.tree(page), 'Part Two: Undertow').id;
    await tid(page, 'plot-add-column').click();
    await expect.poll(async () => placeholders(await kalemYaml(page)).length).toBe(2);
    let writes = await mock.plotWrites(page);
    expect(writes.map((w) => w.cmd)).toEqual(['plot_set']);
    const [first, second] = placeholders(await kalemYaml(page));
    expect(first).toEqual({ id: 'ph3chapr', title: 'Chapter 3', parent: part2, after: null });
    expect(second).toMatchObject({ parent: part2, after: 'ph3chapr' });
    expect(second.title).toMatch(/^Chapter \d+$/);

    await columnHeader(page, second.title!).focus();
    await page.keyboard.press('F2');
    await expect(tid(page, 'plot-column-rename')).toBeFocused();
    await page.keyboard.press('Control+a');
    await page.keyboard.type('Epilogue');
    await page.keyboard.press('Enter');
    await expect.poll(async () => (await mock.plotWrites(page)).length).toBe(writes.length + 1);
    writes = await mock.plotWrites(page);
    expect(diffLines(writes[writes.length - 2].kalemYaml, writes[writes.length - 1].kalemYaml).added).toHaveLength(1);
    expect(placeholders(await kalemYaml(page))[1]).toMatchObject({ id: second.id, title: 'Epilogue' });

    await columnHeader(page, 'Epilogue').getByTestId('plot-column-menu').click();
    await tid(page, 'plot-column-actions-left').click();
    await expect.poll(async () => (await mock.plotWrites(page)).length).toBe(writes.length + 1);
    const moved = placeholders(await kalemYaml(page));
    expect(moved.find((p) => p.id === second.id)).toMatchObject({ after: null });
    expect(moved.find((p) => p.id === 'ph3chapr')).toMatchObject({ after: second.id });
    expect((await columns(page)).map((c) => c.title)).toEqual([CH1, BAB2, 'Epilogue', CH3]);

    writes = await mock.plotWrites(page);
    await columnHeader(page, 'Epilogue').getByTestId('plot-column-menu').click();
    await tid(page, 'plot-column-actions-remove').click();
    await expect.poll(async () => (await mock.plotWrites(page)).length).toBe(writes.length + 1);
    expect(placeholders(await kalemYaml(page))).toEqual([{ id: 'ph3chapr', title: 'Chapter 3', parent: part2, after: null }]);
  });
});

test.describe('order and freshness (#13)', () => {
  test('Story order: columns by story_sort then Unsorted, kept in settings.json and after a reload', async ({ page }) => {
    await plot(page);
    const mark = await ipcMark(page);
    await tid(page, 'plot-order-story').click();
    await expect(tid(page, 'plot-order-story')).toHaveAttribute('aria-checked', 'true');
    await expect(tid(page, 'plot-view')).toHaveAttribute('data-order', 'story');
    expect((await columns(page)).map((c) => ({ key: c.key, title: c.title }))).toEqual(STORY.map((s) => ({ key: s.key, title: s.header })));
    const grid = await gridCards(page);
    for (const s of STORY) expect(grid[s.key], s.key).toEqual(s.cells);
    expect(Object.keys(grid).sort()).toEqual(STORY.map((s) => s.key).sort());
    const cmds = (await appCalls(page, mark)).map((c) => c.cmd);
    expect(cmds).not.toContain('binder_tree');
    expect(cmds).not.toContain('doc_read');
    const pid = await mock.projectId(page);
    await expect.poll(async () => ((await mock.store(page)).plotOrders as Record<string, string> | undefined)?.[pid]).toBe('story');

    await expect(tid(page, 'plot-add-column')).toHaveCount(0);
    await expect(tid(page, 'plot-open-timeline')).toBeVisible();
    await tid(page, 'plot-open-timeline').click();
    await expect(tid(page, 'timeline-view')).toBeVisible();
    await openPlot(page);
    await expect(tid(page, 'plot-view')).toHaveAttribute('data-order', 'story');

    await page.reload();
    await openSample(page);
    await openPlot(page);
    await expect(tid(page, 'plot-view')).toHaveAttribute('data-order', 'story');
    await tid(page, 'plot-order-manuscript').click();
    await expect(tid(page, 'plot-add-column')).toBeVisible();
    await expect(tid(page, 'plot-open-timeline')).toHaveCount(0);
  });

  test('story keys sort numerically: S2 before S10', async ({ page }) => {
    await plot(page);
    const toko = (await mock.findId(page, 'Toko Alat Tulis Kisaragi'))!;
    const stub = (await mock.findId(page, 'Letters in the Tide'))!;
    await mock.externalMetaEdit(page, toko, { meta: { story_sort: 'S10' } });
    await mock.externalMetaEdit(page, stub, { meta: { story_sort: 'S2' } });
    await tid(page, 'plot-order-story').click();
    await expect(tid(page, 'plot-view')).toHaveAttribute('data-order', 'story');
    await expect
      .poll(async () => (await columns(page)).map((c) => c.key))
      .toEqual(['sort:1989-08-14T18', 'sort:1989-08-14T21', 'sort:1989-08-15T06', 'sort:S2', 'sort:S10', 'unsorted']);
  });

  test('freshness: a status, a plotline, a new scene, a trash and a restore show with no binder_tree call', async ({ page }) => {
    const u = await plot(page);
    const mark = await ipcMark(page);
    await openScene(page, 'Cap Pos');
    await expect(u.statusChip).not.toHaveAttribute('data-status', 'revised');
    await u.statusChip.click();
    await page.getByTestId('status-menu-status-revised').or(page.getByRole('menuitemradio', { name: 'Revised' })).first().click();
    await expect(u.statusChip).toHaveAttribute('data-status', 'revised');
    await page.keyboard.press('Control+5');
    await expect(card(page, 'Cap Pos')).toHaveAttribute('data-status', 'revised');
    await pickStatus(page, 'Cap Pos', 'draft');
    await expect(card(page, 'Cap Pos')).toHaveAttribute('data-status', 'draft');
    await openScene(page, 'Cap Pos');
    await openDetails(page);
    await u.plotline('harbour').click();
    await showView(page, 'plot');
    await expect(card(page, 'Cap Pos', 'harbour')).toBeVisible();
    await showView(page, 'write');
    await createScene(page, 'A fresh scene');
    await showView(page, 'plot');
    await expect(card(page, 'A fresh scene')).toBeVisible();
    await card(page, 'Kai Returns').focus();
    await page.keyboard.press('Shift+F10');
    await tid(page, 'plot-card-menu-trash').click();
    await expect(card(page, 'Kai Returns')).toHaveCount(0);
    await u.spineTile('trash').click();
    await u.restore('Kai Returns').click();
    await expect(card(page, 'Kai Returns')).toBeVisible();
    expect((await appCalls(page, mark)).map((c) => c.cmd)).not.toContain('binder_tree');
  });

  test('an outside edit of a scene\'s plotlines moves its card, and the focused card keeps the focus', async ({ page }) => {
    await plot(page);
    const cap = card(page, 'Cap Pos');
    await cap.focus();
    const id = (await mock.findId(page, 'Cap Pos'))!;
    await mock.externalMetaEdit(page, id, { meta: { plotlines: ['harbour'] } });
    await expect(card(page, 'Cap Pos', 'harbour')).toBeVisible();
    await expect(card(page, 'Cap Pos', 'kai-letters')).toHaveCount(0);
    expect((await active(page)).id).toBe(id);
  });

  test('an outside kalem.yaml with a fourth plotline and a second placeholder shows without a reload', async ({ page }) => {
    await plot(page);
    const yaml = await kalemYaml(page);
    const part2 = nodeIn(await mock.tree(page), 'Part Two: Undertow').id;
    const withLine = yaml
      .replace('  - { id: harbour, name: The harbour }\n', '  - { id: harbour, name: The harbour }\n  - { id: weather, name: Weather }\n')
      .replace(`parent: ${part2} }\n`, `parent: ${part2} }\n    - { id: ph4chapr, title: Chapter 4, parent: ${part2}, after: ph3chapr }\n`);
    expect(withLine).not.toBe(yaml);
    const cap = card(page, 'Cap Pos');
    await cap.focus();
    await mock.externalProjectFile(page, withLine);
    await expect(page.locator('[data-testid="plot-row"][data-plotline="weather"]')).toBeVisible();
    await expect(columnHeader(page, 'Chapter 4')).toHaveAttribute('data-kind', 'placeholder');
    await expect(cap).toBeFocused();
  });
});

async function pickStatus(page: Page, title: string, id: string): Promise<void> {
  const u = ui(page);
  await u.node(title).hover();
  await u.nodeMenu(title).click();
  const item = page.getByTestId(`binder-menu-status-${id}`);
  if (!(await item.isVisible())) await page.getByTestId('binder-menu-status').click();
  await item.click();
}

for (const scheme of ['dark', 'light'] as const) {
  test.describe(`axe, ${scheme} (#21)`, () => {
    test.use({ colorScheme: scheme, mockConfig: { seed: 'plot', settings: { hintsSeen: ['bubble'], theme: scheme } }, viewport: { width: 1440, height: 1500 } });

    test(`${scheme}: story order, the card menu with Plotlines open, the remove-plotline confirm`, async ({ page }) => {
      const u = await plot(page);
      await tid(page, 'plot-order-story').click();
      await expect(tid(page, 'plot-view')).toHaveAttribute('data-order', 'story');
      expect(await axe(page, '[data-testid=plot-view]'), 'story order').toEqual([]);
      await tid(page, 'plot-order-manuscript').click();
      await card(page, 'Cap Pos').focus();
      await page.keyboard.press('Shift+F10');
      await tid(page, 'plot-card-menu-plotlines').click();
      await expect(tid(page, 'plot-card-menu-plotlines-harbour')).toBeVisible();
      expect(await axe(page, '[data-testid=plot-card-menu]'), 'card menu').toEqual([]);
      await page.keyboard.press('Escape');
      await page.locator('[data-testid="plot-row"][data-plotline="kai-letters"] [data-testid="plot-row-header"]').getByTestId('plot-row-menu').click();
      await tid(page, 'plot-row-actions-remove').click();
      await expect(u.confirm.sheet).toBeVisible();
      expect(await axe(page, '[data-testid=confirm-sheet]'), 'remove-plotline confirm').toEqual([]);
    });
  });
}

test.describe('Indonesian (#20)', () => {
  test.use({ mockConfig: { seed: 'plot', settings: { hintsSeen: ['bubble'], locale: 'id' } }, viewport: { width: 1440, height: 1500 } });
  test('moves by keys announce in Indonesian; the structure select names its choices in Indonesian', async ({ page }) => {
    await plot(page);
    await card(page, 'Platform at Dusk', 'main').focus();
    await page.keyboard.press('Alt+ArrowDown');
    await expect(tid(page, 'plot-announce')).toHaveText(t('id', 'plot.announce.plotline', { title: 'Platform at Dusk', plotline: "Kai's letters" }));
    await card(page, 'Platform at Dusk', 'kai-letters').focus();
    await page.keyboard.press('Alt+ArrowRight');
    await expect(tid(page, 'plot-announce')).toHaveText(t('id', 'plot.announce.moved', { title: 'Platform at Dusk', column: BAB2 }));
    const labels = (await optionsOf(page, 'plot-structure')).map((o) => o.label);
    for (const k of ['plot.structureNone', 'plot.template.save-the-cat', 'plot.template.heros-journey', 'plot.structureCustom'] as const) expect(labels, k).toContain(t('id', k));
  });
});

test.describe('axe, Indonesian grid (#21)', () => {
  test.use({ mockConfig: { seed: 'plot', settings: { hintsSeen: ['bubble'], locale: 'id' } }, viewport: { width: 1440, height: 1500 } });
  test('the grid in Indonesian has no violations', async ({ page }) => {
    await plot(page);
    await expect(tid(page, 'plot-add-plotline')).toHaveAccessibleName('Tambah jalur cerita');
    expect(await axe(page, '[data-testid=plot-view]')).toEqual([]);
  });
});
