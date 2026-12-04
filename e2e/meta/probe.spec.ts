import { expect, test } from '../fixtures';
import { startProbe, stopProbe } from '../helpers/frameStrip';
import { frames, gotoWelcome } from '../helpers/ui';

test('stopProbe: the last sample comes from a frame drawn after the call', async ({ page }) => {
  await gotoWelcome(page);
  const seen: number[] = [];
  for (let i = 1; i <= 20; i++) {
    await startProbe(page, `document.querySelectorAll('[data-probe-mark]').length`);
    await frames(page, 1);
    await page.evaluate(() => {
      const mark = document.createElement('i');
      mark.dataset.probeMark = '';
      document.body.append(mark);
    });
    seen.push((await stopProbe<number>(page)).at(-1)!);
  }
  expect(seen).toEqual(Array.from({ length: 20 }, (_, i) => i + 1));
});

test('stopProbe with no probe started returns no samples', async ({ page }) => {
  await gotoWelcome(page);
  expect(await stopProbe(page)).toEqual([]);
});
