import { expect, test } from '../fixtures';
import { openSample, openScene } from '../helpers/ui';

for (const colorScheme of ['dark', 'light'] as const) {
  for (const locale of ['en', 'id'] as const) {
    for (const width of [1440, 1024]) {
      for (const sync of [false, true]) {
        test.describe(`${colorScheme}, ${locale}, ${width}px, Sync ${sync ? 'shown' : 'hidden'}`, () => {
          const theme = `utsuwa-${colorScheme}`;
          test.use({
            colorScheme,
            viewport: { width, height: 900 },
            mockConfig: {
              settings: { locale, theme },
              capabilities: { sync },
              ...(sync && { sync: { book: 'synced', account: 'trial' } }),
            },
          });

          test('wordmark, book and scene share a baseline', async ({ page }, testInfo) => {
            await openSample(page);
            await openScene(page, 'Platform at Dusk');

            await expect(page.locator('html')).toHaveAttribute('lang', locale);
            await expect(page.locator('html')).toHaveAttribute('data-theme-id', theme);
            const bar = page.getByTestId('titlebar');
            const pill = bar.getByTestId('sync-state');
            if (sync) await expect(pill).toBeVisible();
            else await expect(pill).toHaveCount(0);

            const selectors = ['.mark', '.crumb strong', '.crumb .scene'];
            for (const selector of selectors) await expect(bar.locator(selector)).toBeVisible();

            const [mark, book, scene] = await bar.evaluate(async (bar, selectors) => {
              await document.fonts.ready;
              const markers = selectors.map((selector) => {
                const marker = document.createElement('span');
                marker.style.cssText = 'display:inline-block;width:0;height:0;vertical-align:baseline';
                bar.querySelector(selector)!.prepend(marker);
                return marker;
              });
              const baselines = markers.map((marker) => marker.getBoundingClientRect().bottom);
              for (const marker of markers) marker.remove();
              return baselines;
            }, selectors);

            const gap = Math.max(mark, book, scene) - Math.min(mark, book, scene);
            await testInfo.attach('text baselines (CSS px)', {
              body: JSON.stringify({ mark, book, scene, gap }),
              contentType: 'application/json',
            });
            expect(gap, `Baseline y in CSS px (wordmark, book, scene): ${mark}, ${book}, ${scene}`).toBeLessThanOrEqual(0.5);
          });
        });
      }
    }
  }
}
