import { expect, test } from '../fixtures';
import { mock, nodeIn } from '../helpers/ipc';
import { openSample, openScene, openSettings, showView } from '../helpers/ui';

const CH1 = 'Chapter 1: The Last Ferry';
const CH2 = 'Bab 2: Surat Garam';

test('the title bar tabs: Write · Corkboard · Outliner · History · Plot with their shortcuts', async ({ page }) => {
  const u = await openSample(page);
  await openScene(page, 'Platform at Dusk');
  await expect(u.viewTabs).toHaveAttribute('role', 'tablist');
  await expect(u.viewTabs.getByRole('tab')).toHaveCount(5);
  await expect(u.viewTab('write')).toHaveAttribute('aria-selected', 'true');
  for (const [view, name, key] of [
    ['write', 'Write', '1'],
    ['corkboard', 'Corkboard', '2'],
    ['outliner', 'Outliner', '3'],
    ['history', 'History', '4'],
    ['plot', 'Plot', '5'],
  ] as const) {
    await expect(u.viewTab(view)).toContainText(name);
    await expect(u.viewTab(view)).toContainText(key);
  }
  await u.viewTab('corkboard').click();
  await expect(u.app).toHaveAttribute('data-view', 'corkboard');
  await expect(u.viewTab('corkboard')).toHaveAttribute('aria-selected', 'true');
  await expect(u.viewTab('write')).toHaveAttribute('aria-selected', 'false');
  await u.viewTab('outliner').click();
  await expect(u.app).toHaveAttribute('data-view', 'outliner');
  await u.viewTab('history').click();
  await expect(u.app).toHaveAttribute('data-view', 'history');
  await expect(u.historyView).toBeVisible();
  await u.viewTab('write').click();
  await expect(u.app).toHaveAttribute('data-view', 'write');
});

test('Ctrl+1/2/3 switch views, also by key code (another keyboard layout)', async ({ page }) => {
  const u = await openSample(page);
  await openScene(page, 'Platform at Dusk');
  await showView(page, 'corkboard');
  await showView(page, 'outliner');
  await showView(page, 'write');
  await page.evaluate(() =>
    document.activeElement!.dispatchEvent(new KeyboardEvent('keydown', { key: 'é', code: 'Digit2', ctrlKey: true, bubbles: true, cancelable: true })),
  );
  await expect(u.app).toHaveAttribute('data-view', 'corkboard');
});

test('alpha.2 U17: every room\'s kicker and title sit at the same height (Ctrl+1–5 never moves them)', async ({ page }) => {
  await openSample(page);
  await openScene(page, 'Platform at Dusk');
  const head = () =>
    page.evaluate(() => {
      const h1 = [...document.querySelectorAll<HTMLElement>('main.desk h1')].find((el) => el.getClientRects().length && !el.closest('[aria-hidden="true"], .hidden'));
      if (!h1) return null;
      const r = h1.getBoundingClientRect();
      const cs = getComputedStyle(h1);
      const kicker = h1.parentElement?.querySelector<HTMLElement>(':scope > [class*="kicker"]');
      return { top: Math.round(r.top), size: cs.fontSize, family: cs.fontFamily, kicker: kicker ? Math.round(kicker.getBoundingClientRect().top) : null };
    });
  const seen: Record<string, unknown> = {};
  for (const view of ['write', 'corkboard', 'outliner', 'history', 'plot'] as const) {
    await showView(page, view);
    await page.waitForTimeout(450);
    seen[view] = await head();
  }
  const write = seen.write as { kicker: number | null } | null;
  expect(write).not.toBeNull();
  expect(write!.kicker).not.toBeNull();
  for (const [view, h] of Object.entries(seen)) expect(h, view).toEqual(write);
});

test('Ctrl+1/2/3 are ignored while Settings is open and in focus mode', async ({ page }) => {
  const u = await openSample(page);
  await openScene(page, 'Platform at Dusk');
  await openSettings(page);
  await page.keyboard.press('Control+2');
  await expect(u.app).toHaveAttribute('data-view', 'write');
  await page.keyboard.press('Escape');
  await expect(u.settingsSheet).toBeHidden();
  await u.editor.click();
  await page.keyboard.press('Control+Period');
  await expect(u.app).toHaveAttribute('data-focus', 'true');
  await page.keyboard.press('Control+3');
  await expect(u.app).toHaveAttribute('data-view', 'write');
  await expect(u.app).toHaveAttribute('data-focus', 'true');
});

test('Ctrl+5 opens the Plot view (also by key code) and is ignored while Settings is open and in focus mode (M7a)', async ({ page }) => {
  const u = await openSample(page);
  await openScene(page, 'Platform at Dusk');
  await page.keyboard.press('Control+5');
  await expect(u.app).toHaveAttribute('data-view', 'plot');
  await expect(u.viewTab('plot')).toHaveAttribute('aria-selected', 'true');
  await showView(page, 'write');
  await page.evaluate(() =>
    document.activeElement!.dispatchEvent(new KeyboardEvent('keydown', { key: '(', code: 'Digit5', ctrlKey: true, bubbles: true, cancelable: true })),
  );
  await expect(u.app).toHaveAttribute('data-view', 'plot');
  await showView(page, 'write');
  await openSettings(page);
  await page.keyboard.press('Control+5');
  await expect(u.app).toHaveAttribute('data-view', 'write');
  await page.keyboard.press('Escape');
  await expect(u.settingsSheet).toBeHidden();
  await u.editor.click();
  await page.keyboard.press('Control+Period');
  await expect(u.app).toHaveAttribute('data-focus', 'true');
  await page.keyboard.press('Control+5');
  await expect(u.app).toHaveAttribute('data-view', 'write');
  await expect(u.app).toHaveAttribute('data-focus', 'true');
});

test('Ctrl+. from a board view enters focus mode on the open scene', async ({ page }) => {
  const u = await openSample(page);
  await openScene(page, 'Cap Pos');
  await showView(page, 'corkboard');
  await page.keyboard.press('Control+Period');
  await expect(u.app).toHaveAttribute('data-focus', 'true');
  await expect(u.app).toHaveAttribute('data-view', 'write');
  await expect(u.editor).toBeVisible();
  await expect(u.editor).toContainText('Surat itu tiba');
});

test('each scope remembers corkboard or outliner, per project on this device, across a reload', async ({ page }) => {
  const u = await openSample(page);
  const tree = await mock.tree(page);
  const [ch1, ch2] = [nodeIn(tree, CH1).id, nodeIn(tree, CH2).id];
  await showView(page, 'corkboard');
  await u.node(CH1).click();
  await expect(u.corkboard).toHaveAttribute('data-scope', `folder:${ch1}`);
  await showView(page, 'outliner');
  await expect(u.outliner).toHaveAttribute('data-scope', `folder:${ch1}`);
  await u.node(CH2).click();
  await showView(page, 'corkboard');
  await expect(u.corkboard).toHaveAttribute('data-scope', `folder:${ch2}`);
  const pid = await mock.projectId(page);
  await expect
    .poll(async () => ((await mock.store(page)).boardViews as Record<string, Record<string, string>>)?.[pid])
    .toMatchObject({ [`folder:${ch1}`]: 'outliner', [`folder:${ch2}`]: 'corkboard' });

  await page.reload();
  await openSample(page);
  await showView(page, 'corkboard');
  await u.node(CH1).click();
  await expect(u.app).toHaveAttribute('data-view', 'outliner');
  await expect(u.outliner).toHaveAttribute('data-scope', `folder:${ch1}`);
  await u.node(CH2).click();
  await expect(u.app).toHaveAttribute('data-view', 'corkboard');
  await expect(u.corkboard).toHaveAttribute('data-scope', `folder:${ch2}`);
});

test('in a board view, a scene in Contents selects and reveals its card or row; Enter opens it', async ({ page }) => {
  const u = await openSample(page);
  await openScene(page, 'Platform at Dusk');
  await showView(page, 'corkboard');
  await u.node('Cap Pos').click();
  await expect(u.app).toHaveAttribute('data-view', 'corkboard');
  await expect(u.card('Cap Pos')).toHaveClass(/\brevealed\b/);
  await expect(u.card('Cap Pos')).toBeInViewport();
  await expect(u.node('Cap Pos')).toBeFocused();
  await page.keyboard.press('Enter');
  await expect(u.app).toHaveAttribute('data-view', 'write');
  await expect(u.sceneTitle).toHaveText('Cap Pos');

  await showView(page, 'outliner');
  const id = (await mock.findId(page, 'Kai Returns'))!;
  await u.node('Kai Returns').click();
  await expect(u.app).toHaveAttribute('data-view', 'outliner');
  await expect(u.row(id)).toHaveAttribute('aria-selected', 'true');
});

test('the editor stays mounted: undo history survives Ctrl+2, Ctrl+1', async ({ page }) => {
  const u = await openSample(page);
  await openScene(page, 'Kai Returns');
  await u.editor.click();
  await page.keyboard.type('Kai pulang.');
  await expect(u.editor).toContainText('Kai pulang.');
  await showView(page, 'corkboard');
  await expect(page.locator('[data-testid="editor-host"] .cm-content')).toHaveCount(1);
  await showView(page, 'write');
  await u.editor.click();
  await page.keyboard.press('Control+z');
  await expect(u.editor).not.toContainText('Kai pulang.');
});

test.describe('motion', { tag: '@motion' }, () => {
  test.use({ contextOptions: { reducedMotion: 'reduce' } });
  test('under reduced motion, switching views animates nothing', async ({ page }) => {
    await openSample(page);
    await openScene(page, 'Platform at Dusk');
    await page.waitForTimeout(600);
    const running = () =>
      page.evaluate(() =>
        document
          .getAnimations()
          .filter((a) => a.playState === 'running')
          .map((a) => (a.effect as KeyframeEffect | null)?.target as Element | null)
          .filter((el) => !el?.closest?.('.cm-cursorLayer'))
          .map((el) => `${el?.tagName.toLowerCase()}.${[...(el?.classList ?? [])].join('.')}`),
      );
    for (const key of ['Control+2', 'Control+3', 'Control+5', 'Control+1']) {
      await page.keyboard.press(key);
      expect(await running(), key).toEqual([]);
    }
  });
});

test('the M2 names switch to Indonesian live from Settings (DoD 19)', async ({ page }) => {
  const u = await openSample(page);
  await openScene(page, 'Platform at Dusk');
  await u.spineCollections.click();
  const names = async () => ({
    tabs: await u.viewTabs.getByRole('tab').allInnerTexts(),
    inspector: await u.inspector.innerText(),
    contents: await u.collections.innerText(),
  });
  let n = await names();
  expect(n.tabs.join(' ')).toMatch(/Write.*Corkboard.*Outliner/s);
  expect(n.inspector).toMatch(/synopsis/i);
  expect(n.inspector).toMatch(/details/i);
  expect(n.contents).toMatch(/collections/i);
  await openSettings(page);
  await u.choice('language', 'id').check();
  await page.keyboard.press('Escape');
  await expect(u.viewTab('corkboard')).toContainText('Papan');
  n = await names();
  expect(n.tabs.join(' ')).toMatch(/Tulis.*Papan.*Kerangka/s);
  expect(n.inspector).toMatch(/sinopsis/i);
  expect(n.inspector).toMatch(/detail/i);
  expect(n.contents).toMatch(/koleksi/i);
});

test.describe('the title bar at real window sizes (review fix)', () => {
  const measure = (page: import('@playwright/test').Page) =>
    page.evaluate(() => {
      const box = (sel: string) => document.querySelector(sel)!.getBoundingClientRect();
      const save = box('[data-testid="save-state"]');
      const crumb = box('[data-testid="crumb"]');
      const tabs = box('[data-testid="view-tabs"]');
      const close = box('[data-testid="project-close"]');
      let clipped = false;
      for (let el = document.querySelector('[data-testid="save-state"]')!.parentElement; el; el = el.parentElement) {
        const r = el.getBoundingClientRect();
        if (getComputedStyle(el).overflow !== 'visible' && (save.left < r.left - 0.5 || save.right > r.right + 0.5)) clipped = true;
      }
      const tools = Object.fromEntries(
        ['format-menu-open', 'compile-open', 'view-tabs', 'settings-open', 'project-close', 'save-state', 'titlebar-revision'].map((id) => {
          const els = id === 'view-tabs' ? [...document.querySelectorAll('[data-testid^="view-tab-"]')] : [document.querySelector(`[data-testid="${id}"]`)];
          const rs = els.filter(Boolean).map((el) => el!.getBoundingClientRect());
          if (!rs.length) return [id, null];
          return [id, { left: Math.min(...rs.map((r) => r.left)), right: Math.max(...rs.map((r) => r.right)), top: Math.min(...rs.map((r) => r.top)), bottom: Math.max(...rs.map((r) => r.bottom)) }];
        }),
      );
      return { saveRight: save.right, crumbRight: crumb.right, tabsLeft: tabs.left, tabsRight: tabs.right, closeLeft: close.left, clipped, tools };
    });

  const expectToolsFit = (m: Awaited<ReturnType<typeof measure>>, width: number) => {
    const { tools } = m;
    for (const id of ['format-menu-open', 'compile-open']) {
      const b = tools[id];
      expect(b, `${id} is in the title bar`).not.toBeNull();
      expect(b!.left, `${id} left`).toBeGreaterThanOrEqual(0);
      expect(b!.right, `${id} right`).toBeLessThanOrEqual(width);
    }
    const ids = ['format-menu-open', 'compile-open', 'view-tabs', 'settings-open', 'project-close', 'titlebar-revision'];
    for (let i = 0; i < ids.length; i++) {
      for (let j = i + 1; j < ids.length; j++) {
        const a = tools[ids[i]];
        const b = tools[ids[j]];
        if (!a || !b) continue;
        const overlap = a.left < b.right - 0.5 && b.left < a.right - 0.5 && a.top < b.bottom - 0.5 && b.top < a.bottom - 0.5;
        expect(overlap, `${ids[i]} overlaps ${ids[j]}: ${JSON.stringify([a, b])}`).toBe(false);
      }
    }
  };

  for (const locale of ['en', 'id'] as const) {
    test(`1280 × 820 (${locale}): the save state is fully visible, left of the tabs`, async ({ page }) => {
      await page.setViewportSize({ width: 1280, height: 820 });
      const u = await openSample(page);
      if (locale === 'id') {
        await openSettings(page);
        await u.choice('language', 'id').click();
        await page.keyboard.press('Escape');
      }
      await openScene(page, 'Toko Alat Tulis Kisaragi');
      await expect(u.saveState).toContainText(locale === 'id' ? 'Tersimpan' : 'Saved');
      const m = await measure(page);
      expect(m.clipped, JSON.stringify(m)).toBe(false);
      expect(m.saveRight, JSON.stringify(m)).toBeLessThanOrEqual(m.tabsLeft);
      expectToolsFit(m, 1280);
    });
  }

  for (const locale of ['en', 'id'] as const) {
    test(`the Revision pill in the bar (${locale}): it never runs under the tabs at 1,330, 1,360 and 1,400 px`, async ({ page }) => {
      const u = await openSample(page);
      if (locale === 'id') {
        await openSettings(page);
        await u.choice('language', 'id').click();
        await page.keyboard.press('Escape');
      }
      await openScene(page, 'Lanterns on the Water');
      for (const width of [1330, 1360, 1400]) {
        await page.setViewportSize({ width, height: 820 });
        await page.evaluate(async () => {
          const { deskRoom } = window.__kalemMock!.app;
          deskRoom.tight = true;
        });
        await expect(page.getByTestId('titlebar-revision')).toBeVisible();
        await expect(page.getByTestId('compile-open').locator('.txt')).toBeHidden();
        expectToolsFit(await measure(page), width);
      }
    });
  }

  for (const locale of ['en', 'id'] as const) {
    test(`the Revision pill in the bar (${locale}): the tabs join the row, no overlap at 1,180–1,300 px`, async ({ page }) => {
      const u = await openSample(page);
      if (locale === 'id') {
        await openSettings(page);
        await u.choice('language', 'id').click();
        await page.keyboard.press('Escape');
      }
      await openScene(page, 'Lanterns on the Water');
      for (const width of [1180, 1200, 1250, 1300]) {
        await page.setViewportSize({ width, height: 820 });
        await page.evaluate(async () => {
          const { deskRoom } = window.__kalemMock!.app;
          deskRoom.tight = true;
        });
        await expect(page.getByTestId('titlebar-revision')).toBeVisible();
        await expect(page.getByTestId('view-tabs')).toHaveCSS('position', 'static');
        const boxes = await page.evaluate(() => {
          const box = (el: Element) => {
            const r = el.getBoundingClientRect();
            return { left: r.left, right: r.right, top: r.top, bottom: r.bottom };
          };
          return {
            pill: box(document.querySelector('[data-testid="titlebar-revision"]')!),
            tabs: [...document.querySelectorAll('[data-testid^="view-tab-"]')].map(box),
          };
        });
        expect(boxes.tabs, 'five tabs').toHaveLength(5);
        for (const [i, t] of boxes.tabs.entries()) {
          const p = boxes.pill;
          const overlap = p.left < t.right - 0.5 && t.left < p.right - 0.5 && p.top < t.bottom - 0.5 && t.top < p.bottom - 0.5;
          expect(overlap, `${width} px: the pill overlaps tab ${i}: ${JSON.stringify({ pill: p, tab: t })}`).toBe(false);
        }
        expectToolsFit(await measure(page), width);
      }
    });
  }

  for (const width of [720, 760, 1000, 1200, 1330]) {
    test(`${width} px wide: the tabs never overlap the tools, and the title bar fits the window`, async ({ page }) => {
      await page.setViewportSize({ width, height: 700 });
      const u = await openSample(page);
      await openScene(page, 'Toko Alat Tulis Kisaragi');
      await expect(u.saveState).toBeVisible();
      const m = await measure(page);
      expect(m.tabsRight, JSON.stringify(m)).toBeLessThanOrEqual(m.closeLeft);
      expect(m.clipped, JSON.stringify(m)).toBe(false);
      expect(m.saveRight, JSON.stringify(m)).toBeLessThanOrEqual(m.tabsLeft);
      expect((await page.getByTestId('titlebar').boundingBox())!.width).toBeLessThanOrEqual(width);
      expectToolsFit(m, width);
      await expect(page.getByTestId('settings-open')).toBeInViewport({ ratio: 1 });
      const compileText = page.getByTestId('compile-open').locator('.txt');
      if (width > 1320) await expect(compileText).toBeVisible();
      else await expect(compileText).toBeHidden();
      await expect(page.getByTestId('compile-open')).toHaveAccessibleName('Compile');
    });
  }
});
