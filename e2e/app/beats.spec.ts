import type { Page } from '@playwright/test';

import { expect, test } from '../fixtures';
import { axe } from '../helpers/axe';
import { t } from '../helpers/i18n';
import { appCalls, callsSince, diffLines, ipcMark, mock, nodeIn, waitForIpc } from '../helpers/ipc';
import { builtinTemplate, chapterOf, expectedBeats, manuscriptFiles, openPlot, percentRe, plotBlock, plotInfo, tid, kalemYaml } from '../helpers/plot';
import { optionsOf, pickOption, selectedValue } from '../helpers/select';
import { openDetails, openScene, openSample, openSettings, ui } from '../helpers/ui';

test.use({ mockConfig: { seed: 'plot', settings: { hintsSeen: ['bubble'] } } });

const STC = builtinTemplate('save-the-cat');

async function plot(page: Page) {
  const u = await openSample(page);
  await openPlot(page);
  return u;
}

test.describe('the structure select', () => {
  test('offers None, Three-Act, Save the Cat, Hero\'s Journey, 7-Point and Custom', async ({ page }) => {
    await plot(page);
    expect((await optionsOf(page, 'plot-structure')).map((o) => o.value)).toEqual(['none', 'three-act', 'save-the-cat', 'heros-journey', 'seven-point', 'custom']);
    expect(await selectedValue(page, 'plot-structure')).toBe('save-the-cat');
  });

  test('Three-Act changes exactly one line of kalem.yaml and never writes a scene', async ({ page }) => {
    await plot(page);
    const yaml = await kalemYaml(page);
    const files = await manuscriptFiles(page);
    await pickOption(page, 'plot-structure', 'three-act');
    await expect.poll(async () => diffLines(yaml, await kalemYaml(page))).toEqual({ removed: ['  structure: save-the-cat'], added: ['  structure: three-act'] });
    expect(await manuscriptFiles(page)).toEqual(files);
    expect((await plotInfo(page)).plot.structure?.beats.map((b) => b.id)).toEqual(builtinTemplate('three-act').map((b) => b.id));
  });

  test('None keeps only the placeholder column line; removing it too leaves no plot: at all', async ({ page }) => {
    await plot(page);
    const files = await manuscriptFiles(page);
    const part2 = nodeIn(await mock.tree(page), 'Part Two: Undertow').id;
    await pickOption(page, 'plot-structure', 'none');
    await expect.poll(async () => plotBlock(await kalemYaml(page))).toBe(`plot:\n  columns:\n    - { id: ph3chapr, title: Chapter 3, parent: ${part2} }\n`);
    await expect(tid(page, 'plot-beats')).toHaveCount(0);
    await expect(tid(page, 'plot-margin')).toHaveAttribute('data-mode', 'overview');
    await expect(tid(page, 'plot-ledger')).toHaveCount(0);
    await page.locator('[data-testid="plot-column"][data-column="ph:ph3chapr"]').getByTestId('plot-column-menu').click();
    await tid(page, 'plot-column-actions-remove').click();
    await expect.poll(async () => (await kalemYaml(page)).includes('plot:')).toBe(false);
    expect(await manuscriptFiles(page)).toEqual(files);
  });
});

test.describe('the beats row', () => {
  for (const [name, locale, unit] of [['English', 'en-US', 'words'], ['Indonesian', 'id-ID', 'words'], ['English in characters', 'en-US', 'chars']] as const) {
    test.describe(name, () => {
      test.use({ mockConfig: { seed: 'plot', settings: { hintsSeen: ['bubble'], ...(locale === 'id-ID' ? { locale: 'id' } : {}) } } });

      test('every beat equals the independent formula; placed ones sit in the column of their first scene, unplaced ones stay open in the ledger', async ({ page }) => {
        const u = await plot(page);
        if (unit === 'chars') {
          await openSettings(page);
          await u.choice('unit', 'chars').check();
          await page.keyboard.press('Escape');
          await openPlot(page);
        }
        const info = await plotInfo(page);
        const tree = await mock.tree(page);
        const want = expectedBeats(tree, info.plot, unit);
        expect(want).toHaveLength(15);
        const beats = tid(page, 'plot-beats');
        await expect(beats).toHaveAttribute('data-template', 'save-the-cat');
        const placed = want.filter((b) => b.actual !== null);
        expect(placed.map((b) => b.id).sort()).toEqual(['break-into-three', 'catalyst', 'midpoint', 'opening-image']);
        for (const b of want) {
          const el = page.locator(`[data-testid="plot-beat"][data-beat="${b.id}"]`);
          await expect(el, b.id).toHaveCount(1);
          expect(Number(await el.getAttribute('data-expected')), `${b.id} expected`).toBeCloseTo(b.expected, 3);
          if (b.actual === null) {
            await expect(el).toHaveAttribute('data-actual', '');
            await expect(el).toHaveAttribute('data-placed', 'false');
            await expect(el.getByTestId('plot-beat-clear')).toHaveCount(0);
            continue;
          }
          expect(Number(await el.getAttribute('data-actual')), `${b.id} actual`).toBeCloseTo(b.actual, 3);
          expect(Number(await el.getAttribute('data-actual-end')), `${b.id} actual end`).toBeCloseTo(b.actualEnd!, 3);
          await expect(el).toHaveAttribute('data-column', chapterOf(tree, b.scenes[0])!);
          const pct = percentRe(locale, b.actual);
          await expect(el).toHaveAttribute('data-placed', 'true');
          await expect(el).toContainText(pct);
          await expect(el.getByTestId('plot-beat-row')).toHaveAccessibleName(pct);
        }
        const ruler = (await tid(page, 'plot-beat-ruler').boundingBox())!;
        for (const b of want) {
          const target = page.locator(`[data-testid="plot-beat-target"][data-beat="${b.id}"]`);
          const box = (await target.boundingBox())!;
          const at = Number(await target.getAttribute('data-at'));
          expect(at).toBeCloseTo(b.expectedEnd === null ? b.expected : (b.expected + Math.max(b.expected, b.expectedEnd)) / 2, 3);
          expect(Math.abs(box.x + box.width / 2 - (ruler.x + at * ruler.width)), `${b.id} tick`).toBeLessThanOrEqual(1);
        }
        for (const b of placed) await expect(page.locator(`[data-testid="plot-beat-actual"][data-beat="${b.id}"]`)).toHaveCount(1);
      });
    });
  }

  test('the midpoint lands at its scene\'s start, not at 50 % (the M7 exit test, on the grid)', async ({ page }) => {
    await plot(page);
    const info = await plotInfo(page);
    const want = expectedBeats(await mock.tree(page), info.plot, 'words').find((b) => b.id === 'midpoint')!;
    expect(want.actual).not.toBeNull();
    expect(Math.abs(want.actual! - 0.5)).toBeGreaterThan(0.01);
    const el = page.locator('[data-testid="plot-beat"][data-beat="midpoint"]');
    expect(Number(await el.getAttribute('data-actual'))).toBeCloseTo(want.actual!, 3);
    expect(Number(await el.getAttribute('data-expected'))).toBeCloseTo(0.5, 3);
  });

  test('setting Toko\'s beat in Details moves its chip at once with no IPC but doc_set_meta', async ({ page }) => {
    const u = await plot(page);
    await openScene(page, 'Toko Alat Tulis Kisaragi');
    await openDetails(page);
    const mark = await ipcMark(page);
    await pickOption(page, u.fieldInput('beat'), { label: t('en', 'beat.save-the-cat.theme-stated') });
    await waitForIpc(page, 'doc_set_meta', { since: mark });
    await openPlot(page);
    const chip = page.locator('[data-testid="plot-beat"][data-beat="theme-stated"]');
    const tree = await mock.tree(page);
    await expect(chip).toHaveAttribute('data-column', nodeIn(tree, 'Chapter 1: The Last Ferry').id);
    await expect(chip).toHaveAttribute('data-actual', /^0\.\d{3}$/);
    const cmds = (await appCalls(page, mark)).map((c) => c.cmd);
    expect(cmds).not.toContain('binder_tree');
    expect(cmds.filter((c) => !['doc_set_meta', 'doc_read'].includes(c))).toEqual([]);
  });

  test('typing in a scene changes the counts, and after the autosave the numbers move', async ({ page }) => {
    test.slow();
    const u = await plot(page);
    const info = await plotInfo(page);
    const before = Number(await page.locator('[data-testid="plot-beat"][data-beat="midpoint"]').getAttribute('data-actual'));
    await openScene(page, 'Platform at Dusk');
    await u.editor.click();
    await page.keyboard.press('Control+Home');
    const mark = await ipcMark(page);
    await page.keyboard.type('One more line before everything, to shift the rest. '.repeat(6));
    await waitForIpc(page, 'doc_write', { since: mark });
    await openPlot(page);
    const shown = async () => Number(await page.locator('[data-testid="plot-beat"][data-beat="midpoint"]').getAttribute('data-actual'));
    const want = async () => expectedBeats(await mock.tree(page), info.plot, 'words').find((b) => b.id === 'midpoint')!.actual!;
    await expect.poll(async () => {
      const [got, w] = [await shown(), await want()];
      return { moved: Math.abs(got - before) >= 0.0005, matches: Math.abs(got - w) < 0.0005, got, want: w };
    }).toMatchObject({ moved: true, matches: true });
  });

  test('the ruler shows while a structure is set; Synopses is kept in settings.json and after a reload', async ({ page }) => {
    test.slow();
    await plot(page);
    await expect(tid(page, 'plot-beats')).toBeVisible();
    await expect(tid(page, 'plot-synopses')).toHaveAttribute('aria-pressed', 'false');
    await tid(page, 'plot-synopses').click();
    await expect(tid(page, 'plot-synopses')).toHaveAttribute('aria-pressed', 'true');
    await expect.poll(async () => (await mock.store(page)).plotSynopses).toBe(true);
    await page.reload();
    await openSample(page);
    await openPlot(page);
    await expect(tid(page, 'plot-synopses')).toHaveAttribute('aria-pressed', 'true');
    await expect(tid(page, 'plot-beats')).toBeVisible();
    await tid(page, 'plot-synopses').click();
    await expect.poll(async () => (await mock.store(page)).plotSynopses).toBe(false);
  });

  test('axe on the beats row, in dark', async ({ page }) => {
    await plot(page);
    expect(await axe(page, '[data-testid=plot-view]')).toEqual([]);
  });
});

test.describe('the custom structure sheet', () => {
  async function openSheet(page: Page) {
    await plot(page);
    const mark = await ipcMark(page);
    await pickOption(page, 'plot-structure', 'custom');
    await expect(tid(page, 'structure-sheet')).toBeVisible();
    return mark;
  }

  test('opens with focus inside and a row for each of Save the Cat\'s 15 beats', async ({ page }) => {
    await openSheet(page);
    expect(await page.evaluate(() => !!document.activeElement?.closest('[data-testid="structure-sheet"]'))).toBe(true);
    await expect(tid(page, 'structure-row')).toHaveCount(15);
    const names = await tid(page, 'structure-name').evaluateAll((els) => els.map((e) => (e as HTMLInputElement).value));
    expect(names).toEqual(STC.map((b) => t('en', `beat.save-the-cat.${b.id}`)));
  });

  test('add "The twist" at 62.5 to 70 and Save: the exact custom beats are written', async ({ page }) => {
    await openSheet(page);
    await tid(page, 'structure-add').click();
    await expect(tid(page, 'structure-row')).toHaveCount(16);
    const row = tid(page, 'structure-row').last();
    await expect(row.getByTestId('structure-name')).toBeFocused();
    await page.keyboard.type('The twist');
    await row.getByTestId('structure-at').click({ clickCount: 3 });
    await page.keyboard.type('62.5');
    await row.getByTestId('structure-end').click({ clickCount: 3 });
    await page.keyboard.type('70');
    const mark = await ipcMark(page);
    await tid(page, 'structure-save').click();
    await waitForIpc(page, 'plot_set', { since: mark });
    await expect(tid(page, 'structure-sheet')).toBeHidden();
    const yaml = await kalemYaml(page);
    expect(yaml).toContain('  structure: custom\n  beats:\n');
    expect(yaml).toContain('    - { id: the-twist, name: The twist, at: 62.5, end: 70 }\n');
    expect([...yaml.matchAll(/^ {4}- \{ id: [a-z0-9-]+, name: /gm)]).toHaveLength(16);
    expect(await selectedValue(page, 'plot-structure')).toBe('custom');
    expect(await callsSince(page, 'doc_set_meta', mark)).toHaveLength(0);
  });

  for (const [what, fill] of [
    ['a blank name', async (page: Page) => {
      await tid(page, 'structure-add').click();
    }],
    ['a position of 140', async (page: Page) => {
      await tid(page, 'structure-add').click();
      await page.keyboard.type('Too late');
      const row = tid(page, 'structure-row').last();
      await row.getByTestId('structure-at').click({ clickCount: 3 });
      await page.keyboard.type('140');
    }],
    ['an end before its start', async (page: Page) => {
      await tid(page, 'structure-add').click();
      await page.keyboard.type('Backwards');
      const row = tid(page, 'structure-row').last();
      await row.getByTestId('structure-at').click({ clickCount: 3 });
      await page.keyboard.type('50');
      await row.getByTestId('structure-end').click({ clickCount: 3 });
      await page.keyboard.type('40');
    }],
  ] as const) {
    test(`${what} shows an error and Save writes nothing`, async ({ page }) => {
      const mark = await openSheet(page);
      await fill(page);
      await tid(page, 'structure-save').click();
      await expect(tid(page, 'structure-error')).toBeVisible();
      await expect(tid(page, 'structure-sheet')).toBeVisible();
      expect(await callsSince(page, 'plot_set', mark)).toHaveLength(0);
    });
  }

  test('axe is clean on the sheet with an error', async ({ page }) => {
    await openSheet(page);
    await tid(page, 'structure-add').click();
    await tid(page, 'structure-save').click();
    await expect(tid(page, 'structure-error')).toBeVisible();
    expect(await axe(page, '[data-testid=structure-sheet]')).toEqual([]);
  });

  test('custom beats survive a switch to another template: Custom… brings them back, the same bytes (review fix)', async ({ page }) => {
    await openSheet(page);
    const first = tid(page, 'structure-name').first();
    await first.fill('The hook');
    await tid(page, 'structure-save').click();
    await expect(tid(page, 'structure-sheet')).toBeHidden();
    await expect.poll(async () => kalemYaml(page)).toContain('    - { id: opening-image, name: The hook, at: 0, end: 1 }\n');
    const custom = await kalemYaml(page);
    for (const v of ['three-act', 'none']) {
      await pickOption(page, 'plot-structure', v);
      await expect.poll(async () => kalemYaml(page)).not.toContain('structure: custom');
      expect(await kalemYaml(page)).toContain('    - { id: opening-image, name: The hook, at: 0, end: 1 }\n');
    }
    await pickOption(page, 'plot-structure', 'custom');
    await expect(tid(page, 'structure-sheet')).toBeVisible();
    await expect(tid(page, 'structure-name').first()).toHaveValue('The hook');
    expect(await selectedValue(page, 'structure-from')).toBe('custom');
    await tid(page, 'structure-save').click();
    await expect(tid(page, 'structure-sheet')).toBeHidden();
    await expect.poll(async () => kalemYaml(page)).toBe(custom);
  });

  test('"Start from" over rows already edited asks first: Keep leaves them, Replace refills (review fix)', async ({ page }) => {
    const mark = await openSheet(page);
    await tid(page, 'structure-name').first().fill('Mine');
    await pickOption(page, 'structure-from', 'three-act');
    await expect(tid(page, 'structure-replace')).toBeVisible();
    await expect(tid(page, 'structure-row')).toHaveCount(15);
    await tid(page, 'structure-replace-cancel').click();
    await expect(tid(page, 'structure-replace')).toHaveCount(0);
    await expect(tid(page, 'structure-name').first()).toHaveValue('Mine');
    await expect(tid(page, 'structure-from')).toBeFocused();
    await pickOption(page, 'structure-from', 'three-act');
    await tid(page, 'structure-replace-ok').click();
    await expect(tid(page, 'structure-row')).toHaveCount(builtinTemplate('three-act').length);
    expect(await selectedValue(page, 'structure-from')).toBe('three-act');
    await pickOption(page, 'structure-from', 'seven-point');
    await expect(tid(page, 'structure-replace')).toHaveCount(0);
    await expect(tid(page, 'structure-row')).toHaveCount(builtinTemplate('seven-point').length);
    expect(await callsSince(page, 'plot_set', mark)).toHaveLength(0);
  });

  test('Escape closes the sheet with no write and the focus on the select', async ({ page }) => {
    const mark = await openSheet(page);
    await page.keyboard.press('Escape');
    await expect(tid(page, 'structure-sheet')).toBeHidden();
    await expect(tid(page, 'plot-structure')).toBeFocused();
    expect(await callsSince(page, 'plot_set', mark)).toHaveLength(0);
  });
});

test.describe('light', () => {
  test.use({ colorScheme: 'light', mockConfig: { seed: 'plot', settings: { theme: 'light', hintsSeen: ['bubble'] } } });
  test('axe on the beats row and the sheet with an error, in light', async ({ page }) => {
    await plot(page);
    expect(await axe(page, '[data-testid=plot-view]')).toEqual([]);
    await pickOption(page, 'plot-structure', 'custom');
    await tid(page, 'structure-add').click();
    await tid(page, 'structure-save').click();
    await expect(tid(page, 'structure-error')).toBeVisible();
    expect(await axe(page, '[data-testid=structure-sheet]')).toEqual([]);
  });
});

test.describe('a structure removed while the beat chip menu is open', () => {
  test('the menu closes and the chip goes without an error', async ({ page }) => {
    await openSample(page);
    await openScene(page, 'Lanterns on the Water');
    await page.getByTestId('beat-chip').click();
    await expect(page.getByTestId('beat-menu')).toBeVisible();
    const yaml = await kalemYaml(page);
    await mock.externalProjectFile(page, yaml.replace('  structure: save-the-cat\n', ''));
    await expect(page.getByTestId('beat-chip')).toHaveCount(0);
    await expect(page.getByTestId('beat-menu')).toHaveCount(0);
    await expect(ui(page).sceneTitle).toHaveText('Lanterns on the Water');
  });
});

test('#49 (was alpha.2 U19): every beat is one ledger row; an open one arms on click and Escape disarms it', async ({ page }) => {
  await openSample(page);
  await openPlot(page);
  await expect(page.locator('[data-testid="plot-ledger"] [data-testid="plot-beat"]')).toHaveCount(STC.length);
  const open = page.locator('[data-testid="plot-beat"][data-placed="false"]').first();
  await open.getByTestId('plot-beat-row').click();
  await expect(tid(page, 'plot-arm')).toBeVisible();
  await expect(page.locator('[data-grid-sheet]')).toHaveClass(/\barming\b/);
  await page.keyboard.press('Escape');
  await expect(tid(page, 'plot-arm')).toHaveCount(0);
});
