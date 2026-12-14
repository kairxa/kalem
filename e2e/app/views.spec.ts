import { expect, test } from '../fixtures';
import { mock, nodeIn } from '../helpers/ipc';
import { openBoardView, openCodexView, openEntry, openPlotView, openRoom, openSample, openScene, openSettings, showView } from '../helpers/ui';

const CH1 = 'Chapter 1: The Last Ferry';
const CH2 = 'Bab 2: Surat Garam';

test('the spine rooms: Write · Board · Plot · Codex · History and their sub-switches', async ({ page }) => {
  const u = await openSample(page);
  await openScene(page, 'Platform at Dusk');
  await expect(u.spineRooms).toHaveCount(5);
  await expect(u.spineRoom('write')).toHaveAttribute('aria-current', 'page');
  for (const [room, name] of [
    ['write', 'Write'],
    ['board', 'Board'],
    ['plot', 'Plot'],
    ['codex', 'Codex'],
    ['history', 'History'],
  ] as const) {
    await expect(u.spineRoom(room)).toContainText(name);
  }
  await openBoardView(page, 'corkboard');
  await expect(u.app).toHaveAttribute('data-view', 'corkboard');
  await expect(u.spineRoom('board')).toHaveAttribute('aria-current', 'page');
  await expect(u.spineRoom('write')).not.toHaveAttribute('aria-current', 'page');
  await openBoardView(page, 'outliner');
  await expect(u.app).toHaveAttribute('data-view', 'outliner');
  await expect(u.spineRoom('board')).toHaveAttribute('aria-current', 'page');
  await openPlotView(page, 'timeline');
  await expect(u.app).toHaveAttribute('data-view', 'timeline');
  await expect(u.spineRoom('plot')).toHaveAttribute('aria-current', 'page');
  await openCodexView(page, 'names');
  await expect(u.app).toHaveAttribute('data-view', 'names');
  await expect(u.spineRoom('codex')).toHaveAttribute('aria-current', 'page');
  await openRoom(page, 'history');
  await expect(u.app).toHaveAttribute('data-view', 'history');
  await expect(u.historyView).toBeVisible();
  await expect(u.spineRoom('history')).toHaveAttribute('aria-current', 'page');
  await openRoom(page, 'write');
  await expect(u.app).toHaveAttribute('data-view', 'write');
  await expect(u.spineRoom('write')).toHaveAttribute('aria-current', 'page');
});

test('Batch 1 round-trips: Write leaves Codex entry, Board keeps collection, Codex remembers Names, RoomSwitch arrows keep focus across lazy views', async ({ page }) => {
  const u = await openSample(page);
  await openScene(page, 'Platform at Dusk');

  await openEntry(page, 'Kai Asano');
  await expect(u.spineRoom('codex')).toHaveAttribute('aria-current', 'page');
  await openRoom(page, 'write');
  await expect(u.sceneTitle).toHaveText('Platform at Dusk');
  await expect(u.spineRoom('write')).toHaveAttribute('aria-current', 'page');

  await u.spineCollections.click();
  await u.collectionRow('Scenes with Kai').click();
  await expect(u.corkboard).toHaveAttribute('data-scope', /^collection:/);
  const colScope = await u.corkboard.getAttribute('data-scope');
  await openRoom(page, 'history');
  await expect(u.historyView).toBeVisible();
  await openRoom(page, 'board');
  await expect(u.corkboard).toHaveAttribute('data-scope', colScope!);

  await u.spineCodex.click();
  await page.getByTestId('names-open').click();
  await expect(u.app).toHaveAttribute('data-view', 'names');
  await openRoom(page, 'history');
  await openRoom(page, 'codex');
  await expect(u.app).toHaveAttribute('data-view', 'names');

  await openRoom(page, 'plot');
  const gridBtn = page.getByTestId('plot-view').getByTestId('plan-switch').locator('[data-switch-opt="grid"]');
  await gridBtn.focus();
  await page.keyboard.press('ArrowRight');
  await expect(u.app).toHaveAttribute('data-view', 'plan');
  await expect(page.getByTestId('plan-view').getByTestId('plan-switch').locator('[data-switch-opt="plan"]')).toBeFocused();
  await page.keyboard.press('ArrowRight');
  await expect(u.app).toHaveAttribute('data-view', 'timeline');
  await expect(page.getByTestId('timeline-view').getByTestId('plan-switch').locator('[data-switch-opt="timeline"]')).toBeFocused();
  await page.keyboard.press('ArrowRight');
  await expect(u.app).toHaveAttribute('data-view', 'plot');
  await expect(page.getByTestId('plot-view').getByTestId('plan-switch').locator('[data-switch-opt="grid"]')).toBeFocused();

  await openCodexView(page, 'pinboard');
  const pinBtn = page.getByTestId('codex-view').getByTestId('codex-switch').locator('[data-switch-opt="pinboard"]');
  await pinBtn.focus();
  await page.keyboard.press('ArrowRight');
  await expect(u.app).toHaveAttribute('data-view', 'names');
  await expect(page.getByTestId('names-view').getByTestId('names-generate')).toBeVisible();
  await expect(page.getByTestId('names-view').getByTestId('codex-switch').locator('[data-switch-opt="names"]')).toBeFocused();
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
  await expect(u.spineRoom('plot')).toHaveAttribute('aria-current', 'page');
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
    rooms: await u.spineRooms.allInnerTexts(),
    inspector: await u.inspector.innerText(),
    contents: await u.collections.innerText(),
  });
  let n = await names();
  expect(n.rooms.join(' ')).toMatch(/Write.*Board.*Plot.*Codex.*History/s);
  expect(n.inspector).toMatch(/synopsis/i);
  expect(n.inspector).toMatch(/details/i);
  expect(n.contents).toMatch(/collections/i);
  await openSettings(page);
  await u.choice('language', 'id').check();
  await page.keyboard.press('Escape');
  await expect(u.spineRoom('board')).toContainText('Susun');
  n = await names();
  expect(n.rooms.join(' ')).toMatch(/Tulis.*Susun.*Alur.*Kodeks.*Riwayat/s);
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
      const settings = box('[data-testid="settings-open"]');
      let clipped = false;
      for (let el = document.querySelector('[data-testid="save-state"]')!.parentElement; el; el = el.parentElement) {
        const r = el.getBoundingClientRect();
        if (getComputedStyle(el).overflow !== 'visible' && (save.left < r.left - 0.5 || save.right > r.right + 0.5)) clipped = true;
      }
      const tools = Object.fromEntries(
        ['project-menu-open', 'format-menu-open', 'compile-open', 'help-open', 'titlebar-more', 'settings-open', 'save-state', 'titlebar-revision'].map((id) => {
          const el = document.querySelector(`[data-testid="${id}"]`);
          if (!el) return [id, null];
          const r = el.getBoundingClientRect();
          return [id, { left: r.left, right: r.right, top: r.top, bottom: r.bottom }];
        }),
      );
      return { saveRight: save.right, crumbRight: crumb.right, settingsLeft: settings.left, clipped, tools };
    });

  const expectToolsFit = (m: Awaited<ReturnType<typeof measure>>, width: number) => {
    const { tools } = m;
    const required = width < 760
      ? ['titlebar-more', 'settings-open']
      : ['format-menu-open', 'compile-open', 'help-open', 'settings-open'];
    for (const id of required) {
      const b = tools[id];
      expect(b, `${id} is in the title bar`).not.toBeNull();
      expect(b!.left, `${id} left`).toBeGreaterThanOrEqual(0);
      expect(b!.right, `${id} right`).toBeLessThanOrEqual(width);
    }
    const ids = ['project-menu-open', 'save-state', 'titlebar-revision', 'format-menu-open', 'compile-open', 'help-open', 'titlebar-more', 'settings-open'];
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
    test(`1280 × 820 (${locale}): the save state is fully visible, left of the tools`, async ({ page }) => {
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
      expect(m.saveRight, JSON.stringify(m)).toBeLessThanOrEqual(m.settingsLeft);
      expectToolsFit(m, 1280);
    });
  }

  for (const locale of ['en', 'id'] as const) {
    test(`the Revision pill in the bar (${locale}): never overlaps tools at 1,180–1,400 px`, async ({ page }) => {
      const u = await openSample(page);
      if (locale === 'id') {
        await openSettings(page);
        await u.choice('language', 'id').click();
        await page.keyboard.press('Escape');
      }
      await openScene(page, 'Lanterns on the Water');
      for (const width of [1180, 1250, 1330, 1400]) {
        await page.setViewportSize({ width, height: 820 });
        await page.evaluate(async () => {
          const { deskRoom } = window.__kalemMock!.app;
          deskRoom.tight = true;
        });
        await expect(page.getByTestId('titlebar-revision')).toBeVisible();
        expectToolsFit(await measure(page), width);
      }
    });
  }

  for (const width of [720, 760, 1000, 1200, 1330]) {
    test(`${width} px wide: the book header fits the window with no overlap`, async ({ page }) => {
      const u = await openSample(page);
      await openScene(page, 'Toko Alat Tulis Kisaragi');
      await page.setViewportSize({ width, height: 700 });
      await expect(u.saveState).toBeVisible();
      const m = await measure(page);
      expect(m.clipped, JSON.stringify(m)).toBe(false);
      expect(m.saveRight, JSON.stringify(m)).toBeLessThanOrEqual(m.settingsLeft);
      expect((await page.getByTestId('titlebar').boundingBox())!.width).toBeLessThanOrEqual(width);
      expectToolsFit(m, width);
      await expect(page.getByTestId('settings-open')).toBeInViewport({ ratio: 1 });
      if (width < 760) {
        await expect(page.getByTestId('titlebar-more')).toBeVisible();
        await page.getByTestId('titlebar-more').click();
        await expect(page.getByTestId('titlebar-more-menu')).toBeVisible();
        await expect(page.getByTestId('titlebar-more-compile')).toBeVisible();
        await expect(page.getByTestId('titlebar-more-help')).toBeVisible();
      } else {
        const compileText = page.getByTestId('compile-open').locator('.txt');
        if (width > 1100) await expect(compileText).toBeVisible();
        else await expect(compileText).toBeHidden();
        await expect(page.getByTestId('compile-open')).toHaveAccessibleName('Compile');
      }
    });
  }
});
