import type { Page, TestInfo } from '@playwright/test';

import { SERIES_PART } from '../../src/dev/mock-backend';
import { expect, test } from '../fixtures';
import { callsSince, ipcMark, mock } from '../helpers/ipc';
import { openPlot, tid } from '../helpers/plot';
import { openSample } from '../helpers/ui';
import { expectLatency, judgeLatency, KEYS_BUDGET, SCROLL_BUDGET } from './latency';

test.use({ motion: 'on' });

test.use({ mockConfig: { seed: 'plot-series', settings: { hintsSeen: ['bubble'], contextOpen: true } } });
test.setTimeout(120_000);

type W = Window & Record<string, unknown>;

function report(testInfo: TestInfo, summary: string): void {
  console.log(summary);
  testInfo.annotations.push({ type: 'perf', description: summary });
}

async function openSeries(page: Page) {
  const u = await openSample(page);
  await expect(u.node(SERIES_PART)).toBeAttached();
  await page.waitForTimeout(300);
  return u;
}

async function arm(page: Page, event: 'keydown' | 'pointerdown', cond: string): Promise<() => Promise<number>> {
  const key = `__ms${Math.random().toString(36).slice(2)}`;
  await page.evaluate(
    ([ev, expr, k]) => {
      (window as unknown as W)[k] = new Promise<number>((done) => {
        addEventListener(
          ev,
          () => {
            const t0 = performance.now();
            const check = () => {
              if (new Function(`return (${expr})`)()) {
                requestAnimationFrame(() => {
                  const ch = new MessageChannel();
                  ch.port1.onmessage = () => done(performance.now() - t0);
                  ch.port2.postMessage(0);
                });
              } else requestAnimationFrame(check);
            };
            requestAnimationFrame(check);
          },
          { capture: true, once: true },
        );
      });
    },
    [event, cond, key] as const,
  );
  return () => page.evaluate((k) => (window as unknown as W)[k] as Promise<number>, key);
}

const VISIBLE_CARDS = `(() => {
  const vh = innerHeight, vw = innerWidth;
  const cards = [...document.querySelectorAll('[data-testid="plot-card"]')].filter((c) => { const r = c.getBoundingClientRect(); return r.right > 0 && r.bottom > 0 && r.left < vw && r.top < vh; });
  return cards.length > 0 && cards.every((c) => { const r = c.getBoundingClientRect(); return r.width > 0 && r.height > 0 && c.checkVisibility(); });
})()`;

test('Ctrl+5: every card in the viewport has a box ≤ 1,000 ms', async ({ page }, testInfo) => {
  await openSeries(page);
  const ms = await arm(page, 'keydown', VISIBLE_CARDS);
  await page.keyboard.press('Control+5');
  const t = await ms();
  const n = await page.getByTestId('plot-card').count();
  report(testInfo, `plot open: ${n} cards in the DOM, every card in the viewport painted ${t.toFixed(0)} ms after Ctrl+5 (budget 1,000)`);
  await expect(tid(page, 'plot-grid')).toBeVisible();
  expect(t).toBeLessThanOrEqual(1000);
});

test('the grid wheel-scrolled left → right then top → bottom: median frame ≤ 17 ms, ≤ 2 % over 33 ms, no long task > 100 ms', async ({ page }, testInfo) => {
  await openSeries(page);
  await openPlot(page);
  const scroller = await tid(page, 'plot-scroll').elementHandle();
  if (!scroller) throw new Error('no plot-scroll');
  const maxX = await scroller.evaluate((el) => el.scrollWidth - el.clientWidth);
  const maxY = await scroller.evaluate((el) => el.scrollHeight - el.clientHeight);
  expect(maxX).toBeGreaterThan(5_000);
  await page.evaluate(() => {
    const w = window as unknown as W;
    const frames: number[] = [];
    const longTasks: number[] = [];
    w.__frames = frames;
    w.__longTasks = longTasks;
    w.__obs = new PerformanceObserver((list) => list.getEntries().forEach((e) => longTasks.push(e.duration)));
    (w.__obs as PerformanceObserver).observe({ type: 'longtask' });
    let last = performance.now();
    w.__scrolling = true;
    const tick = (t: number) => {
      frames.push(t - last);
      last = t;
      if (w.__scrolling) requestAnimationFrame(tick);
    };
    requestAnimationFrame(tick);
  });
  const box = (await tid(page, 'plot-scroll').boundingBox())!;
  const vp = page.viewportSize()!;
  await page.mouse.move(box.x + Math.min(box.width, vp.width - box.x) / 2, Math.min(box.y + box.height / 2, vp.height - 50));
  let steps = 0;
  while ((await scroller.evaluate((el) => el.scrollLeft)) < maxX - 1 && steps < 600) {
    await page.mouse.wheel(480, 0);
    steps++;
  }
  while (maxY > 10 && (await scroller.evaluate((el) => el.scrollTop)) < maxY - 1 && steps < 1200) {
    await page.mouse.wheel(0, 360);
    steps++;
  }
  await page.waitForTimeout(200);
  const { frames, longTasks } = (await page.evaluate(() => {
    const w = window as unknown as W;
    w.__scrolling = false;
    (w.__obs as PerformanceObserver).disconnect();
    return { frames: (w.__frames as number[]).slice(1), longTasks: w.__longTasks as number[] };
  })) as { frames: number[]; longTasks: number[] };
  const worst = longTasks.length ? Math.max(...longTasks) : 0;
  const verdict = judgeLatency('plot scroll', [frames], SCROLL_BUDGET, `over ${steps} wheel steps on ${maxX} × ${maxY} px`);
  report(
    testInfo,
    `${verdict.summary}; long tasks ${longTasks.length}, longest ${worst.toFixed(0)} ms (budget 100)`,
  );
  expect(await scroller.evaluate((el) => el.scrollLeft)).toBeGreaterThanOrEqual(maxX - 1);
  expect(frames.length).toBeGreaterThan(20);
  expectLatency(verdict, SCROLL_BUDGET, 'frame');
  expect(worst).toBeLessThanOrEqual(100);
});

test('Alt+→ on a card: the card painted in the next column ≤ 250 ms', async ({ page }, testInfo) => {
  await openSeries(page);
  await openPlot(page);
  const card = page.locator('[data-testid="plot-card"]').first();
  const id = (await card.getAttribute('data-id'))!;
  const from = await card.evaluate((el) => el.closest('[data-testid="plot-cell"]')!.getAttribute('data-column'));
  const keys = await page.getByTestId('plot-column').evaluateAll((els) => els.map((e) => e.getAttribute('data-column')));
  const next = keys[keys.indexOf(from)! + 1];
  expect(next).toBeTruthy();
  await card.focus();
  const ms = await arm(page, 'keydown', `(() => { const c = document.querySelector('[data-testid="plot-card"][data-id="${id}"]'); const r = c && c.getBoundingClientRect(); return !!c && r.width > 0 && c.closest('[data-testid="plot-cell"]').getAttribute('data-column') === ${JSON.stringify(next)}; })()`);
  await page.keyboard.press('Alt+ArrowRight');
  const t = await ms();
  report(testInfo, `plot move: the card painted in the next column ${t.toFixed(0)} ms after Alt+→ (budget 250)`);
  expect(t).toBeLessThanOrEqual(250);
});

test('Enter in a cell input: the stub card painted ≤ 250 ms', async ({ page }, testInfo) => {
  await openSeries(page);
  await openPlot(page);
  const empty = page.locator('[data-testid="plot-cell"][data-empty="true"]').first();
  await empty.scrollIntoViewIfNeeded();
  await empty.focus();
  const title = 'Perf stub';
  await page.keyboard.type(title);
  await expect(tid(page, 'plot-cell-input')).toHaveValue(title);
  const ms = await arm(page, 'keydown', `[...document.querySelectorAll('[data-testid="plot-card-title"]')].some((t) => t.textContent.trim() === ${JSON.stringify(title)} && t.getBoundingClientRect().width > 0)`);
  await page.keyboard.press('Enter');
  const t = await ms();
  report(testInfo, `plot stub: the stub card painted ${t.toFixed(0)} ms after Enter (budget 250)`);
  expect(t).toBeLessThanOrEqual(250);
});

test('the order switch: the story columns painted ≤ 600 ms', async ({ page }, testInfo) => {
  await openSeries(page);
  await openPlot(page);
  const ms = await arm(
    page,
    'pointerdown',
    `(() => { const grid = document.querySelector('[data-testid="plot-grid"]'); const cols = [...document.querySelectorAll('[data-testid="plot-column"]')]; return Number(grid && grid.getAttribute('aria-colcount')) > 100 && cols.length > 0 && cols.every((c) => /^(sort:|unsorted)/.test(c.getAttribute('data-column'))) && [...document.querySelectorAll('[data-testid="plot-card"]')].some((c) => c.getBoundingClientRect().width > 0); })()`,
  );
  await tid(page, 'plot-order-story').click();
  const t = await ms();
  report(testInfo, `plot order switch: ${Number(await tid(page, 'plot-grid').getAttribute('aria-colcount')) - 1} story columns (${await page.getByTestId('plot-column').count()} rendered) painted ${t.toFixed(0)} ms after the click (budget 600)`);
  expect(t).toBeLessThanOrEqual(600);
  await expect(tid(page, 'plot-view')).toHaveAttribute('data-order', 'story');
});

test('typing in an episode with the stack unfolded and a beat chip: p50 < 16 ms, ≤ 10 % of keys over a frame, ≤ 1 % over 33 ms, with an autosave in the window', async ({ page }, testInfo) => {
  const u = await openSeries(page);
  const tree = await mock.tree(page);
  type N = { title: string; kind: string; meta: Record<string, unknown>; children: N[] };
  let title = '';
  const walk = (n: N, inSeries: boolean) => {
    const here = inSeries || (n.kind === 'folder' && n.title === SERIES_PART);
    if (!title && here && n.kind === 'doc' && typeof n.meta.beat === 'string') title = n.title;
    n.children.forEach((c) => walk(c, here));
  };
  walk(tree.manuscript as unknown as N, false);
  expect(title).not.toBe('');
  await u.node(title).scrollIntoViewIfNeeded();
  await u.node(title).click();
  await expect(u.sceneTitle).toHaveText(title);
  await expect(tid(page, 'beat-chip')).toBeVisible();
  await expect(tid(page, 'context-stack-toggle')).toHaveAttribute('aria-expanded', 'true');
  await expect(tid(page, 'spine-beat').first()).toBeVisible();
  await u.editor.click();
  await page.keyboard.press('Control+End');
  await page.evaluate(async () => {
    const { frameProbe } = await import('/src/lib/editor/perf.ts');
    frameProbe.clear();
    (window as unknown as W).__stopProbe = frameProbe.start();
  });
  await page.keyboard.type('warm up ', { delay: 20 });
  await page.evaluate(async () => {
    const { frameProbe } = await import('/src/lib/editor/perf.ts');
    frameProbe.clear();
  });
  const mark = await ipcMark(page);
  const KEYS = 200;
  const text = 'Kai menulis surat. The lantern swung. '.repeat(Math.ceil(KEYS / 38)).slice(0, KEYS);
  await page.keyboard.type(text, { delay: 25 });
  await page.waitForTimeout(100);
  const stats = (await page.evaluate(async () => {
    const { frameProbe } = await import('/src/lib/editor/perf.ts');
    ((window as unknown as W).__stopProbe as () => void)();
    return { ...frameProbe.stats(), samples: frameProbe.samples };
  })) as { n: number; p50: number; p95: number; max: number; samples: number[] };
  const writes = await callsSince(page, 'doc_write', mark);
  const verdict = judgeLatency('plot typing', [stats.samples], KEYS_BUDGET, `in "${title}", ${writes.length} autosave(s) in the window`);
  report(testInfo, verdict.summary);
  expect(writes.length).toBeGreaterThanOrEqual(1);
  expect(stats.n).toBeGreaterThanOrEqual(KEYS * 0.9);
  expectLatency(verdict, KEYS_BUDGET, 'key');
});
