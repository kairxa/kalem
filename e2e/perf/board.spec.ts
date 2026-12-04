import { BOARD_CHAPTERS, BOARD_PART, BOARD_SCENES } from '../../src/dev/mock-backend';
import { expect, test } from '../fixtures';
import { openSample, openScene, ui } from '../helpers/ui';

test.use({ motion: 'on' });

test.use({ mockConfig: { seed: 'board' } });

const CARDS = BOARD_CHAPTERS * BOARD_SCENES;

test(`Ctrl+2 shows all ${CARDS} cards of a part within 500 ms`, async ({ page }, testInfo) => {
  const u = await openSample(page);
  await u.node(BOARD_PART).scrollIntoViewIfNeeded();
  await openScene(page, 'Card 1.1');
  await page.waitForTimeout(300);
  await page.evaluate((n) => {
    (window as unknown as { __boardMs: Promise<number> }).__boardMs = new Promise((done) => {
      addEventListener(
        'keydown',
        () => {
          const t0 = performance.now();
          const tick = () => {
            const cards = document.querySelectorAll<HTMLElement>('[data-testid="card"]');
            if (cards.length >= n && [...cards].every((c) => c.checkVisibility())) done(performance.now() - t0);
            else requestAnimationFrame(tick);
          };
          requestAnimationFrame(tick);
        },
        { capture: true, once: true },
      );
    });
  }, CARDS);
  await page.keyboard.press('Control+2');
  const ms = await page.evaluate(() => (window as unknown as { __boardMs: Promise<number> }).__boardMs);
  const summary = `corkboard: ${CARDS} cards visible ${ms.toFixed(0)} ms after Ctrl+2`;
  console.log(summary);
  testInfo.annotations.push({ type: 'perf', description: summary });
  await expect(ui(page).cards).toHaveCount(CARDS);
  await expect(ui(page).bands).toHaveCount(BOARD_CHAPTERS);
  expect(ms, summary).toBeLessThan(500);
});
