import { expect, test } from '../fixtures';
import { gotoWelcome, openSample, openScene, openSettings } from '../helpers/ui';

test.describe('Responsive narrow desktop & Welcome overflow (Batch 2)', () => {
  test('Welcome has zero horizontal overflow (document and internal container) at 360px and 390px', async ({ page }) => {
    for (const [width, height] of [
      [360, 740],
      [390, 844],
    ] as const) {
      await page.setViewportSize({ width, height });
      await gotoWelcome(page);
      const metrics = await page.evaluate(() => {
        const w = document.querySelector<HTMLElement>('[data-testid="welcome"]')!;
        const recents = Array.from(w.querySelectorAll<HTMLElement>('[data-testid="recent-item"]')).map((el) => el.getBoundingClientRect());
        return {
          docOverflow: document.documentElement.scrollWidth - window.innerWidth,
          welcomeOverflow: w.scrollWidth - w.clientWidth,
          recentOverflow: recents.some((r) => r.left < -0.5 || r.right > window.innerWidth + 0.5),
        };
      });
      expect(metrics.docOverflow, `Welcome document overflow at ${width}x${height}`).toBeLessThanOrEqual(1);
      expect(metrics.welcomeOverflow, `Welcome container overflow at ${width}x${height}`).toBeLessThanOrEqual(1);
      expect(metrics.recentOverflow, `Welcome recent item bounds at ${width}x${height}`).toBe(false);
    }
  });

  test('narrow desktop (<900px) uses transient Contents/Search overlay with Esc layering, (<760px) collapses header, and (<520px) keeps >=330px prose', async ({ page }) => {
    await page.setViewportSize({ width: 1440, height: 900 });
    const u = await openSample(page);
    await openScene(page, 'Platform at Dusk');
    await expect(u.tree).toBeVisible();

    await page.getByTestId('contents-toggle').click();
    await expect(page.getByTestId('contents-toggle')).toHaveAttribute('aria-expanded', 'false');

    await page.setViewportSize({ width: 820, height: 900 });
    await page.getByTestId('spine-search').click();
    await expect(page.getByTestId('search-input')).toBeVisible();
    await expect(page.getByTestId('narrow-contents-scrim')).toBeVisible();

    await page.keyboard.press('Escape');
    await expect(page.getByTestId('search-input')).toBeHidden();
    await expect(u.tree).toBeVisible();
    await page.keyboard.press('Escape');
    await expect(u.tree).toBeHidden();
    await expect(page.getByTestId('narrow-contents-scrim')).toHaveCount(0);
    await expect.poll(() => page.evaluate(() => !!document.activeElement?.closest('.cm-content'))).toBe(true);

    await page.getByTestId('contents-toggle').click();
    await expect(u.tree).toBeVisible();
    await u.node('Toko Alat Tulis Kisaragi').click();
    await expect(u.tree).toBeHidden();
    await expect(u.sceneTitle).toHaveText('Toko Alat Tulis Kisaragi');
    await expect.poll(() => page.evaluate(() => !!document.activeElement?.closest('.cm-content'))).toBe(true);

    await page.getByTestId('contents-toggle').click();
    await expect(u.tree).toBeVisible();
    await page.getByTestId('new-scene').click();
    await expect(u.tree).toBeHidden();
    await expect(page.getByTestId('narrow-contents-scrim')).toHaveCount(0);
    await expect.poll(() => page.evaluate(() => !!document.activeElement?.closest('.cm-content'))).toBe(true);
    await page.keyboard.type('Narrow scene opening.');
    await expect(u.editor).toContainText('Narrow scene opening.');

    await page.getByTestId('spine-search').click();
    await page.getByTestId('search-input').fill('ferry');
    await page.getByTestId('search-hit').first().click();
    await expect(u.tree).toBeHidden();
    await expect(page.getByTestId('narrow-contents-scrim')).toHaveCount(0);

    await page.getByTestId('contents-toggle').click();
    await expect(u.tree).toBeVisible();
    await page.getByTestId('codex-row').first().click();
    await expect(u.tree).toBeHidden();

    await page.getByTestId('contents-toggle').click();
    await expect(u.tree).toBeVisible();
    await page.getByTestId('narrow-contents-scrim').click({ position: { x: 600, y: 400 } });
    await expect(u.tree).toBeHidden();

    await page.setViewportSize({ width: 1440, height: 900 });
    await expect(page.getByTestId('contents-toggle')).toHaveAttribute('aria-expanded', 'false');

    await page.setViewportSize({ width: 720, height: 900 });
    await expect(page.getByTestId('titlebar-more')).toBeVisible();
    await expect(page.getByTestId('format-menu-open')).toHaveCount(0);
    await openSettings(page, 'help');
    const focusEntry = page.locator('[data-testid="help-entry"][data-slug="write-without-distractions"]');
    await focusEntry.locator('summary').click();
    await focusEntry.getByTestId('help-show').click();
    await expect(page.getByTestId('titlebar-more-menu')).toBeVisible();
    await expect(page.getByTestId('titlebar-more-focus')).toHaveAttribute('data-show-ring', '');
    await page.keyboard.press('Escape');

    await page.setViewportSize({ width: 390, height: 844 });
    const metrics = await page.evaluate(() => {
      const spine = document.querySelector<HTMLElement>('nav.spine')!.getBoundingClientRect();
      const desk = document.querySelector<HTMLElement>('main.desk')!.getBoundingClientRect();
      const textcol = document.querySelector<HTMLElement>('.write .textcol')?.getBoundingClientRect() ?? desk;
      return {
        spineW: Math.round(spine.width),
        deskW: Math.round(desk.width),
        proseW: Math.round(textcol.width),
        overflow: document.documentElement.scrollWidth - window.innerWidth,
      };
    });
    expect(metrics.spineW).toBeLessThanOrEqual(55);
    expect(metrics.deskW).toBeGreaterThanOrEqual(330);
    expect(metrics.proseW).toBeGreaterThanOrEqual(330);
    expect(metrics.overflow).toBeLessThanOrEqual(1);
  });

  test.describe('narrow desktop header with linked Publish + Sync + Revision in EN and ID', () => {
    test.use({
      mockConfig: {
        capabilities: { sync: true, publish: true },
        sync: { book: 'synced', account: 'trial' },
        publish: { signedIn: true, site: { site_id: 'site_1', slug: 'lantern-ferry', state: 'published' } },
      },
    });

    for (const locale of ['en', 'id'] as const) {
      test(`720px and 760px (${locale}): all controls fit with zero overlap, Revision stays reachable, and menus open above narrow Contents`, async ({ page }) => {
        const u = await openSample(page);
        if (locale === 'id') {
          await openSettings(page);
          await u.choice('language', 'id').click();
          await page.keyboard.press('Escape');
        }
        await openScene(page, 'Toko Alat Tulis Kisaragi');

        for (const width of [720, 760]) {
          await page.setViewportSize({ width, height: 900 });
          const required = width < 760
            ? ['project-menu-open', 'save-state', 'sync-state', 'titlebar-revision', 'titlebar-more', 'settings-open']
            : ['project-menu-open', 'save-state', 'sync-state', 'titlebar-revision', 'format-menu-open', 'publish-open', 'compile-open', 'help-open', 'settings-open'];
          for (const id of required) {
            await expect(page.getByTestId(id), `${id} visible at ${width}px (${locale})`).toBeVisible();
          }

          const res = await page.evaluate((ids) => {
            const rects = ids.map((id) => {
              const r = document.querySelector<HTMLElement>(`[data-testid="${id}"]`)!.getBoundingClientRect();
              return { id, left: r.left, right: r.right, top: r.top, bottom: r.bottom };
            });
            const overlaps: string[] = [];
            for (let i = 0; i < rects.length; i++) {
              for (let j = i + 1; j < rects.length; j++) {
                const a = rects[i];
                const b = rects[j];
                if (a.left < b.right - 0.5 && b.left < a.right - 0.5 && a.top < b.bottom - 0.5 && b.top < a.bottom - 0.5) {
                  overlaps.push(`${a.id} vs ${b.id}`);
                }
              }
            }
            return { overlaps, overflow: document.documentElement.scrollWidth - window.innerWidth };
          }, required);
          expect(res.overlaps, `titlebar overlaps at ${width}px (${locale})`).toEqual([]);
          expect(res.overflow, `horizontal overflow at ${width}px (${locale})`).toBeLessThanOrEqual(1);
        }

        await page.setViewportSize({ width: 720, height: 900 });
        await page.getByTestId('contents-toggle').click();
        await expect(page.getByTestId('narrow-contents-scrim')).toBeVisible();
        await page.getByTestId('titlebar-more').click();
        await expect(page.getByTestId('titlebar-more-menu')).toBeVisible();
        await page.getByTestId('titlebar-more-publish').click();
        await expect(page.getByTestId('publish-sheet')).toBeVisible();
        await page.keyboard.press('Escape');

        await page.getByTestId('titlebar-revision').click();
        await expect(page.getByTestId('revision-menu')).toBeVisible();
        await page.keyboard.press('Escape');
      });
    }
  });
});
