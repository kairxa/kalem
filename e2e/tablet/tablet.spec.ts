import { expect, test } from '../fixtures';
import { axe } from '../helpers/axe';
import { mock } from '../helpers/ipc';
import { openMobileContents, openMobileSample, openMobileScene, openMobileView } from '../helpers/mobile';
import { childTitles, selectText } from '../helpers/ui';

test.describe('Android tablet layouts', () => {
  test('portrait tablet renders 5-view bottom spine, sheets, under-line Codex card, and full History with snapshots', async ({ page }, testInfo) => {
    test.skip(testInfo.project.name !== 'tablet', 'portrait tablet project only');
    const u = await openMobileSample(page);
    await expect(page.locator('html')).toHaveAttribute('data-platform', 'android');
    await expect(page.locator('html')).toHaveAttribute('data-mobile-form', 'tablet');
    await expect(page.getByTestId('titlebar')).toHaveCount(0);
    await expect(page.getByTestId('tablet-spine-views')).toBeVisible();

    for (const view of ['write', 'board', 'plot', 'codex', 'history']) {
      await expect(page.getByTestId(`view-tab-${view}`)).toBeVisible();
    }
    expect(await axe(page, '[data-testid="mobile-spine"]'), 'tablet portrait spine axe (unique landmarks)').toEqual([]);

    await openMobileScene(page, 'Platform at Dusk');
    const mention = page.locator('[data-testid="editor-host"] .cm-codex-mention').first();
    await expect(mention).toBeVisible();
    await mention.tap();
    const card = page.getByTestId('mobile-codex-card');
    await expect(card).toBeVisible();
    await page.waitForTimeout(900);
    await expect(card).toBeVisible();
    await expect(page.getByTestId('codex-hover')).toHaveCount(0);
    await expect(card).toHaveAttribute('data-placement', 'under-line');
    await page.getByTestId('mobile-codex-close').tap();

    await page.getByTestId('mobile-margin-toggle').tap();
    await expect(page.getByTestId('mobile-margin-sheet')).toBeVisible();
    await expect(page.getByTestId('notes-inline-toggle')).toBeVisible();
    await page.getByTestId('mobile-margin-close').tap();

    await openMobileView(page, 'names');
    await expect(page.getByTestId('names-view')).toBeVisible();

    await openMobileView(page, 'plan');
    await expect(page.getByTestId('plan-view')).toBeVisible();

    await page.getByTestId('view-tab-history').tap();
    await expect(page.getByTestId('history-view')).toBeVisible();
    await expect(page.getByTestId('tablet-history-readonly')).toHaveCount(0);
    await expect(page.getByTestId('snapshot-take')).toBeVisible();
    await expect(page.getByTestId('history-tab-conflicts')).toBeVisible();
    await page.getByTestId('snapshot-take').tap();
    await expect(page.getByTestId('snapshot-sheet')).toBeVisible();
    await page.getByTestId('snapshot-title').fill('Tablet portrait check');
    await page.getByTestId('snapshot-save').tap();
    await expect(page.getByTestId('snapshot-sheet')).toBeHidden();
    await expect(page.getByTestId('version-row').filter({ hasText: 'Tablet portrait check' }).first()).toBeVisible();

    await openMobileView(page, 'outliner');
    await expect(page.getByTestId('mobile-not-yet')).toHaveCount(0);
    await expect(page.getByTestId('outliner')).toBeVisible();
    await expect(page.getByTestId('outliner-mobile-list')).toBeVisible();
    await expect(page.getByTestId('outliner-grid')).toHaveCount(0);
    const outlinerOverflow = await page.evaluate(() => {
      const el = document.querySelector<HTMLElement>('[data-testid="outliner"]');
      return {
        doc: document.documentElement.scrollWidth - window.innerWidth,
        view: el ? el.scrollWidth - el.clientWidth : 0,
      };
    });
    expect(outlinerOverflow.doc).toBeLessThanOrEqual(1);
    expect(outlinerOverflow.view).toBeLessThanOrEqual(1);

    await openMobileView(page, 'corkboard');
    await expect(u.corkboard).toBeVisible();
    await expect(page.locator('[data-testid="card"] [data-sortable-handle]').first()).toBeVisible();
    await u.card('Platform at Dusk').getByTestId('card-title').tap();
    await expect(u.sceneTitle).toHaveText('Platform at Dusk');
    await expect(u.editor).toBeVisible();
  });

  test.describe('portrait tablet Research files', () => {
    test.use({ mockConfig: { seed: 'research' } });

    test('portrait tablet opens Research PDF and image natively without horizontal overflow', async ({ page }, testInfo) => {
      test.skip(testInfo.project.name !== 'tablet', 'portrait tablet project only');
      await openMobileSample(page);
      await openMobileContents(page);
      await page.getByTestId('research-row').filter({ hasText: 'Ferry timetable 1989' }).tap();
      await expect(page.getByTestId('mobile-not-yet')).toHaveCount(0);
      await expect(page.getByTestId('research-view')).toBeVisible();
      await expect(page.getByTestId('research-pdf')).toBeVisible();
      await expect(page.locator('[data-testid="research-pdf-page"][data-rendered="true"]').first()).toBeVisible();
      const pdfOverflow = await page.evaluate(() => ({
        doc: document.documentElement.scrollWidth - window.innerWidth,
        pdf: (() => {
          const el = document.querySelector<HTMLElement>('[data-testid="research-pdf"]');
          return el ? el.scrollWidth - el.clientWidth : 0;
        })(),
      }));
      expect(pdfOverflow.doc).toBeLessThanOrEqual(1);
      expect(pdfOverflow.pdf).toBeLessThanOrEqual(1);

      await openMobileContents(page);
      await page.getByTestId('research-row').filter({ hasText: 'Shiomi map' }).tap();
      await expect(page.getByTestId('research-image')).toBeVisible();
      const imgOverflow = await page.evaluate(() => document.documentElement.scrollWidth - window.innerWidth);
      expect(imgOverflow).toBeLessThanOrEqual(1);
    });

    test('portrait tablet non-Write views extend down to the top edge of the bottom spine without double-inset clipping', async ({ page }, testInfo) => {
      test.skip(testInfo.project.name !== 'tablet', 'portrait tablet project only');
      await openMobileSample(page);
      await page.evaluate(() => {
        document.documentElement.style.setProperty('--safe-bottom', '20px');
      });

      const assertReachesSpine = async (testid: string) => {
        const view = page.getByTestId(testid);
        await expect(view).toBeVisible();
        const metrics = await page.evaluate((id) => {
          const el = document.querySelector<HTMLElement>(`[data-testid="${id}"]`)!.getBoundingClientRect();
          const desk = document.querySelector<HTMLElement>('main.desk')!.getBoundingClientRect();
          const spine = document.querySelector<HTMLElement>('[data-testid="mobile-spine"]')!.getBoundingClientRect();
          return { viewBottom: el.bottom, deskBottom: desk.bottom, spineTop: spine.top };
        }, testid);
        expect(Math.abs(metrics.viewBottom - metrics.spineTop), `${testid} bottom meets mobile-spine top`).toBeLessThanOrEqual(2);
        expect(Math.abs(metrics.viewBottom - metrics.deskBottom), `${testid} bottom matches main.desk bottom`).toBeLessThanOrEqual(1);
      };

      for (const [tab, testid] of [
        ['corkboard', 'corkboard'],
        ['outliner', 'outliner'],
        ['plot', 'plot-view'],
        ['names', 'names-view'],
        ['plan', 'plan-view'],
        ['history', 'history-view'],
      ] as const) {
        await openMobileView(page, tab);
        await assertReachesSpine(testid);
      }

      await openMobileContents(page);
      await page.getByTestId('codex-browse').tap();
      await assertReachesSpine('codex-view');

      await openMobileContents(page);
      await page.getByTestId('research-row').first().tap();
      await assertReachesSpine('research-view');
    });
  });

  test('portrait tablet touch drag handle reorders scenes in Contents', async ({ page }, testInfo) => {
    test.skip(testInfo.project.name !== 'tablet', 'portrait tablet project only');
    await openMobileSample(page);
    await openMobileContents(page);
    const before = await childTitles(page, 'Chapter 1: The Last Ferry');
    expect(before.length).toBeGreaterThanOrEqual(2);

    const firstHandle = page.getByRole('treeitem').filter({ hasText: before[0] }).locator('[data-sortable-handle]');
    const secondRow = page.getByRole('treeitem').filter({ hasText: before[1] });
    const a = (await firstHandle.boundingBox())!;
    const b = (await secondRow.boundingBox())!;

    await page.mouse.move(a.x + a.width / 2, a.y + a.height / 2);
    await page.mouse.down();
    await page.mouse.move(b.x + b.width / 2, b.y + b.height - 2, { steps: 10 });
    await page.mouse.up();

    await expect.poll(() => childTitles(page, 'Chapter 1: The Last Ferry')).not.toEqual(before);
  });

  test('landscape tablet renders near-desktop desk without window buttons and adapts on DeX resize', async ({ page }, testInfo) => {
    test.skip(testInfo.project.name !== 'tablet-landscape', 'landscape tablet project only');
    const u = await openMobileSample(page);
    await expect(page.locator('html')).toHaveAttribute('data-platform', 'android');
    await expect(page.locator('html')).toHaveAttribute('data-mobile-form', 'tablet-land');
    await expect(page.getByTestId('titlebar')).toBeVisible();
    await expect(page.getByTestId('window-close')).toHaveCount(0);
    await expect(page.getByTestId('mobile-spine')).toHaveCount(0);
    await expect(u.tree).toBeVisible();

    await u.node('Platform at Dusk').tap();
    await expect(u.sceneTitle).toHaveText('Platform at Dusk');

    await selectText(page, 'Rain');
    const bubble = page.getByTestId('format-bubble');
    await expect(bubble).toBeVisible();
    await expect(bubble).toHaveClass(/below/);
    const bubbleBox = await bubble.boundingBox();
    const deskBox = await page.getByTestId('write-view').boundingBox();
    expect(bubbleBox).not.toBeNull();
    expect(deskBox).not.toBeNull();
    expect(bubbleBox!.x).toBeGreaterThanOrEqual(deskBox!.x);
    await expect(page.getByTestId('format-hint')).toHaveCount(0);
    const boldBox = await page.getByTestId('format-bold').boundingBox();
    expect(boldBox).not.toBeNull();
    expect(boldBox!.width).toBeGreaterThanOrEqual(44);
    expect(boldBox!.height).toBeGreaterThanOrEqual(44);
    await page.keyboard.press('Escape');
    await page.keyboard.press('ArrowRight');

    await page.keyboard.press('Control+2');
    await expect(u.corkboard).toBeVisible();
    await page.keyboard.press('Control+1');
    await expect(u.editor).toBeVisible();

    await page.keyboard.press('Control+.');
    await expect(u.app).toHaveAttribute('data-focus', 'true');
    await page.keyboard.press('Escape');
    await expect(u.app).toHaveAttribute('data-focus', 'false');

    await page.setViewportSize({ width: 825, height: 1318 });
    await expect(page.locator('html')).toHaveAttribute('data-mobile-form', 'tablet');
    await expect(page.getByTestId('mobile-spine')).toBeVisible();
    await expect(u.sceneTitle).toHaveText('Platform at Dusk');

    await page.setViewportSize({ width: 1318, height: 825 });
    await expect(page.locator('html')).toHaveAttribute('data-mobile-form', 'tablet-land');
    await expect(page.getByTestId('titlebar')).toBeVisible();
    await expect(u.sceneTitle).toHaveText('Platform at Dusk');
  });

  test.describe('Narrow tablet Indonesian spine with Sync (600px)', () => {
    test.use({ mockConfig: { capabilities: { sync: true }, settings: { locale: 'id' }, sync: { book: 'synced', account: 'trial' } } });

    test('keeps Saved and Sync uncollapsed beside the horizontally scrollable view tabs at 600px', async ({ page }, testInfo) => {
      test.skip(testInfo.project.name !== 'tablet', 'portrait tablet project only');
      await page.setViewportSize({ width: 600, height: 960 });
      await openMobileSample(page);
      await openMobileScene(page, 'Platform at Dusk');
      await expect(page.locator('html')).toHaveAttribute('data-mobile-form', 'tablet');

      const spine = page.getByTestId('mobile-spine');
      const save = spine.getByTestId('save-state');
      const sync = spine.getByTestId('sync-state');
      const focus = spine.getByTestId('focus-toggle');
      await expect(save).toBeVisible();
      await expect(sync).toBeVisible();

      const saveBox = (await save.boundingBox())!;
      const syncBox = (await sync.boundingBox())!;
      const focusBox = (await focus.boundingBox())!;
      expect(saveBox.width).toBeGreaterThan(24);
      expect(syncBox.width).toBeGreaterThan(36);
      expect(saveBox.x + saveBox.width).toBeLessThanOrEqual(focusBox.x + 1);
      expect(syncBox.x + syncBox.width).toBeLessThanOrEqual(focusBox.x + 1);
      expect(focusBox.x + focusBox.width).toBeLessThanOrEqual(600);

      await openMobileView(page, 'outliner');
      await expect(page.getByTestId('mobile-not-yet')).toHaveCount(0);
      await expect(page.getByTestId('outliner-mobile-list')).toBeVisible();
      const narrowOverflow = await page.evaluate(() => {
        const el = document.querySelector<HTMLElement>('[data-testid="outliner"]');
        return {
          doc: document.documentElement.scrollWidth - window.innerWidth,
          view: el ? el.scrollWidth - el.clientWidth : 0,
        };
      });
      expect(narrowOverflow.doc).toBeLessThanOrEqual(1);
      expect(narrowOverflow.view).toBeLessThanOrEqual(1);
    });
  });

  test.describe('tablet Timeline and Plot touch targets', () => {
    test.use({ mockConfig: { seed: 'timeline' } });

    test('tablet Timeline horizon controls and Plot Grid menu buttons meet 44x44 touch targets without pin overlap', async ({ page }, testInfo) => {
      test.skip(testInfo.project.name !== 'tablet', 'portrait tablet project only');
      await openMobileSample(page);

      await page.getByTestId('view-tab-plot').tap();
      await expect(page.getByTestId('plot-view')).toBeVisible();
      for (const id of ['plot-column-menu', 'plot-row-menu']) {
        const btn = page.getByTestId(id).first();
        await expect(btn).toBeVisible();
        const box = await btn.boundingBox();
        expect(box, `${id} bounding box`).not.toBeNull();
        expect(box!.width, `${id} width >= 44`).toBeGreaterThanOrEqual(44);
        expect(box!.height, `${id} height >= 44`).toBeGreaterThanOrEqual(44);
      }

      await openMobileView(page, 'timeline');
      await expect(page.getByTestId('timeline-view')).toBeVisible();
      await expect(page.getByTestId('timeline-horizon')).toBeVisible();
      for (const id of ['timeline-era-all', 'timeline-era']) {
        const btn = page.getByTestId(id).first();
        await expect(btn).toBeVisible();
        const box = await btn.boundingBox();
        expect(box, `${id} bounding box`).not.toBeNull();
        expect(box!.width, `${id} width >= 44`).toBeGreaterThanOrEqual(44);
        expect(box!.height, `${id} height >= 44`).toBeGreaterThanOrEqual(44);
      }

      const pins = page.getByTestId('timeline-pin');
      const pinCount = await pins.count();
      expect(pinCount).toBeGreaterThan(1);
      const boxes: { x: number; width: number }[] = [];
      for (let i = 0; i < pinCount; i++) {
        const pin = pins.nth(i);
        await expect(pin).toBeVisible();
        const box = await pin.boundingBox();
        expect(box, `timeline-pin[${i}] bounding box`).not.toBeNull();
        expect(box!.width, `timeline-pin[${i}] width >= 44`).toBeGreaterThanOrEqual(44);
        expect(box!.height, `timeline-pin[${i}] height >= 44`).toBeGreaterThanOrEqual(44);
        boxes.push({ x: box!.x, width: box!.width });
      }
      boxes.sort((a, b) => a.x - b.x);
      for (let i = 1; i < boxes.length; i++) {
        expect(boxes[i].x, `timeline-pin[${i}] does not overlap previous pin`).toBeGreaterThanOrEqual(boxes[i - 1].x + boxes[i - 1].width - 0.5);
      }

      const closeMargin = async () => {
        const closeBtn = page.getByTestId('timeline-margin-close');
        if (await closeBtn.isVisible().catch(() => false)) {
          await closeBtn.tap();
          await expect(closeBtn).toBeHidden();
        }
      };

      let sawSingle = false;
      let sawGrouped = false;
      for (let i = 0; i < pinCount; i++) {
        await closeMargin();
        const pin = pins.nth(i);
        const id = await pin.getAttribute('data-id');
        if (id) {
          sawSingle = true;
          await pin.tap();
          await expect(page.locator(`[data-testid="timeline-slip"][data-id="${id}"]`)).toHaveClass(/\bsel\b/);
        } else {
          sawGrouped = true;
          await pin.tap();
          const picker = page.getByTestId('timeline-pin-picker');
          await expect(picker).toBeVisible();
          const options = picker.getByTestId('timeline-pin-option');
          const optCount = await options.count();
          expect(optCount).toBeGreaterThan(1);
          const ids: string[] = [];
          for (let j = 0; j < optCount; j++) {
            const optBox = await options.nth(j).boundingBox();
            expect(optBox, `timeline-pin-option[${j}] bounding box`).not.toBeNull();
            expect(optBox!.height, `timeline-pin-option[${j}] height >= 44`).toBeGreaterThanOrEqual(44);
            ids.push((await options.nth(j).getAttribute('data-id'))!);
          }
          for (let j = 0; j < ids.length; j++) {
            if (j > 0) {
              await closeMargin();
              await pin.tap();
              await expect(picker).toBeVisible();
            }
            await picker.locator(`[data-testid="timeline-pin-option"][data-id="${ids[j]}"]`).tap();
            await expect(picker).toHaveCount(0);
            await expect(page.locator(`[data-testid="timeline-slip"][data-id="${ids[j]}"]`)).toHaveClass(/\bsel\b/);
          }
        }
      }
      expect(sawSingle, 'exercised at least one single Horizon pin').toBe(true);
      expect(sawGrouped, 'exercised at least one grouped Horizon pin cluster').toBe(true);

      for (const [title, when] of [
        ['Harbour Storm', '1 Sep 1988'],
        ['Ferry Refit', '1 Sep 1991'],
        ['Dry Dock', '1 Sep 1993'],
      ] as const) {
        await closeMargin();
        await page.getByTestId('timeline-add-toggle').tap();
        await expect(page.getByTestId('timeline-add-drawer')).toBeVisible();
        await page.getByTestId('timeline-add-title').fill(title);
        await page.getByTestId('timeline-add-when').fill(when);
        await page.getByTestId('timeline-add-save').tap();
        await expect(page.getByTestId('timeline-add-drawer')).toHaveCount(0);
      }
      await closeMargin();

      const wideGroup = page.locator('[data-testid="timeline-pin"][data-group]').first();
      await expect(wideGroup).toBeVisible();
      const wideGroupId = (await wideGroup.getAttribute('data-group'))!;
      const wideBox = (await wideGroup.boundingBox())!;
      expect(wideBox.width, 'chained group widens to cover outer dots').toBeGreaterThan(44);

      const memberDots = page.locator(`.m-pin-dot[data-group="${wideGroupId}"]`);
      const dotBoxes = await memberDots.evaluateAll((els) =>
        els.map((el) => {
          const r = el.getBoundingClientRect();
          return { cx: r.left + r.width / 2, cy: r.top + r.height / 2 };
        }),
      );
      dotBoxes.sort((a, b) => a.cx - b.cx);
      expect(dotBoxes.length).toBeGreaterThan(2);
      expect(dotBoxes.at(-1)!.cx - dotBoxes[0].cx, 'outer dots sit farther apart than a single 44px button').toBeGreaterThan(44);

      const picker = page.getByTestId('timeline-pin-picker');
      for (const dot of [dotBoxes[0], dotBoxes.at(-1)!]) {
        await page.touchscreen.tap(dot.cx, dot.cy);
        await expect(picker).toBeVisible();
        await page.keyboard.press('Escape');
        await expect(picker).toHaveCount(0);
      }

      const lastEra = page.getByTestId('timeline-era').last();
      await lastEra.focus();
      let reachedGroup = false;
      for (let step = 0; step < 12; step++) {
        await page.keyboard.press('Tab');
        const activeGroup = await page.evaluate(() => document.activeElement?.getAttribute('data-group') ?? null);
        if (activeGroup === wideGroupId) {
          reachedGroup = true;
          break;
        }
      }
      expect(reachedGroup, 'Tab reaches the grouped Horizon trigger').toBe(true);
      await expect(wideGroup).toBeFocused();

      const selectedBefore = await page.evaluate(() => document.querySelector('[data-testid="timeline-slip"].sel')?.getAttribute('data-id') ?? null);
      await page.keyboard.press('Enter');
      await expect(picker).toBeVisible();
      await expect.poll(() => page.evaluate(() => document.activeElement?.getAttribute('role'))).toBe('menuitem');

      await page.keyboard.press('ArrowRight');
      await expect(picker).toBeVisible();
      const selectedAfterRight = await page.evaluate(() => document.querySelector('[data-testid="timeline-slip"].sel')?.getAttribute('data-id') ?? null);
      expect(selectedAfterRight).toBe(selectedBefore);

      await page.keyboard.press('Escape');
      await expect(picker).toHaveCount(0);
      await expect(wideGroup).toBeFocused();
    });
  });

  test('1180x820 landscape tablet unlocks tablet-land shell with docked right Margin, Codex Margin fields, and Comic Studio', async ({ page }, testInfo) => {
    test.skip(testInfo.project.name !== 'tablet-landscape', 'landscape tablet project only');
    await page.setViewportSize({ width: 1180, height: 820 });
    const u = await openMobileSample(page);
    await expect(page.locator('html')).toHaveAttribute('data-mobile-form', 'tablet-land');
    await openMobileScene(page, 'Platform at Dusk');

    const writeMetrics = await page.evaluate(() => {
      const margin = document.querySelector<HTMLElement>('.write .margin');
      const textcol = document.querySelector<HTMLElement>('.write .textcol');
      return {
        marginDisplay: margin ? getComputedStyle(margin).display : 'none',
        marginW: margin ? Math.round(margin.getBoundingClientRect().width) : 0,
        textW: textcol ? Math.round(textcol.getBoundingClientRect().width) : 0,
      };
    });
    expect(writeMetrics.marginDisplay).not.toBe('none');
    expect(writeMetrics.marginW, '1180x820 docked desktop Margin width').toBeGreaterThanOrEqual(200);
    expect(writeMetrics.textW, '1180x820 prose column width').toBeGreaterThanOrEqual(420);

    await page.getByTestId('focus-toggle').click();
    await expect(page.locator('.settling')).toHaveCount(0);
    const focusState = await page.evaluate(() => {
      const margin = document.querySelector<HTMLElement>('.write .margin');
      const meter = document.querySelector<HTMLElement>('.write .meter-slot');
      const textcol = document.querySelector<HTMLElement>('.write .textcol');
      return {
        marginDisplay: margin ? getComputedStyle(margin).display : 'none',
        meterDisplay: meter ? getComputedStyle(meter).display : 'none',
        textW: textcol ? Math.round(textcol.getBoundingClientRect().width) : 0,
      };
    });
    expect(focusState.marginDisplay, '1180x820 Focus hides right Margin').toBe('none');
    expect(focusState.meterDisplay, '1180x820 Focus hides target meter').toBe('none');
    expect(focusState.textW, '1180x820 Focus keeps centered Focus column width').toBeGreaterThanOrEqual(580);
    await page.keyboard.press('Escape');
    await expect(page.locator('.settling')).toHaveCount(0);

    await page.getByTestId('spine-codex').click();
    await expect(page.getByTestId('codex-view')).toBeVisible();
    await page.getByTestId('codex-view').getByTestId('cast-card').first().click();
    await expect(page.locator('.write .margin')).toBeVisible();
    await expect(page.locator('.phone-entry-details')).toHaveCount(0);
    const codexMarginW = await page.evaluate(() => Math.round(document.querySelector('.write .margin')!.getBoundingClientRect().width));
    expect(codexMarginW, 'Codex entry fields render in right Margin at 1180x820').toBeGreaterThanOrEqual(200);

    await page.setViewportSize({ width: 1200, height: 1600 });
    await expect(page.locator('html')).toHaveAttribute('data-mobile-form', 'tablet');
    await expect(page.locator('.phone-entry-details')).toBeVisible();
    await page.setViewportSize({ width: 1180, height: 820 });
    await expect(page.locator('html')).toHaveAttribute('data-mobile-form', 'tablet-land');

    await u.projectMenuOpen.click();
    await u.projectClose.click();
    await expect(u.welcome).toBeVisible();
    await page.getByTestId('welcome-template-comic').click();
    await u.welcomeTitle.fill('Tablet Studio 1180');
    await mock.dialog(page, '/home/writer/kalem-projects');
    await u.welcomeCreate.click();
    await u.node('Chapter 1').click();
    await expect(page.getByTestId('storyboard-board')).toBeVisible();
    await expect(page.locator('.sb-surface h1.visually-hidden')).toHaveCount(1);
  });
});
