import type { Page, TestInfo } from '@playwright/test';

import { SERIES_PART } from '../../src/dev/mock-backend';
import { expect, test } from '../fixtures';
import { openPlot, tid } from '../helpers/plot';
import { openSample } from '../helpers/ui';
import { expectLatency, judgeLatency, KEYS_BUDGET, SCROLL_BUDGET } from './latency';

test.use({ motion: 'on' });

test.use({ mockConfig: { seed: 'plot-series', settings: { hintsSeen: ['bubble'] } } });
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

async function openPlanOnSeries(page: Page) {
  await openSeries(page);
  await openPlot(page);
  await tid(page, 'plot-plan').click();
  await expect(tid(page, 'plan-view')).toBeVisible();
  await page.waitForTimeout(300);
}

async function arm(page: Page, cond: string): Promise<() => Promise<number>> {
  const key = `__ms${Math.random().toString(36).slice(2)}`;
  await page.evaluate(
    ([expr, k]) => {
      (window as unknown as W)[k] = new Promise<number>((done) => {
        addEventListener(
          'pointerdown',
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
    [cond, key] as const,
  );
  return () => page.evaluate((k) => (window as unknown as W)[k] as Promise<number>, key);
}

const VISIBLE_NOTES = `(() => {
  const panel = document.querySelector('[data-testid="plan-panel"]');
  if (!panel || panel.getAttribute('data-step') !== '7') return false;
  const vh = innerHeight;
  const notes = [...document.querySelectorAll('[data-testid="plan-note"]')].filter((n) => { const r = n.getBoundingClientRect(); return r.bottom > 0 && r.top < vh; });
  return notes.length > 0 && notes.every((n) => { const r = n.getBoundingClientRect(); const f = n.querySelector('[data-testid="plan-note-synopsis"]'); return r.width > 0 && r.height > 0 && !!f && f.getBoundingClientRect().width > 0; });
})()`;

async function tagScroller(page: Page, selector: string): Promise<void> {
  await page.evaluate((sel) => {
    let el = document.querySelector(sel) as HTMLElement | null;
    while (el && !(el.scrollHeight > el.clientHeight + 5 && /(auto|scroll)/.test(getComputedStyle(el).overflowY))) el = el.parentElement;
    if (!el) throw new Error(`no scroller above ${sel}`);
    el.setAttribute('data-perf-scroller', '1');
  }, selector);
}

test('step 7 opened: every note in the viewport painted ≤ 1,000 ms', async ({ page }, testInfo) => {
  await openPlanOnSeries(page);
  const ms = await arm(page, VISIBLE_NOTES);
  await page.locator('[data-testid="plan-step"][data-step="7"]').click();
  const t = await ms();
  const n = await page.getByTestId('plan-note').count();
  report(testInfo, `plan step 7: ${n} notes in the DOM, every note in the viewport painted ${t.toFixed(0)} ms after the click (budget 1,000)`);
  await expect(tid(page, 'plan-panel')).toHaveAttribute('data-step', '7');
  expect(t).toBeLessThanOrEqual(1000);
});

test('step 6 wheel-scrolled to its end: median frame ≤ 17 ms, ≤ 2 % over 33 ms, no long task > 100 ms', async ({ page }, testInfo) => {
  await openPlanOnSeries(page);
  await page.locator('[data-testid="plan-step"][data-step="6"]').click();
  await expect(tid(page, 'plan-panel')).toHaveAttribute('data-step', '6');
  await expect(tid(page, 'plan-scene').first()).toBeVisible();
  await tagScroller(page, '[data-testid="plan-scene"]');
  const scroller = page.locator('[data-perf-scroller]');
  const maxY = await scroller.evaluate((el) => el.scrollHeight - el.clientHeight);
  expect(maxY).toBeGreaterThan(10_000);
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
  const box = (await scroller.boundingBox())!;
  const vp = page.viewportSize()!;
  await page.mouse.move(box.x + Math.min(box.width, vp.width - box.x) / 2, Math.min(box.y + box.height / 2, vp.height - 50));
  let steps = 0;
  while ((await scroller.evaluate((el) => el.scrollTop)) < maxY - 1 && steps < 1500) {
    await page.mouse.wheel(0, 480);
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
  const verdict = judgeLatency('plan step 6 scroll', [frames], SCROLL_BUDGET, `over ${steps} wheel steps on ${maxY} px`);
  report(testInfo, `${verdict.summary}; long tasks ${longTasks.length}, longest ${worst.toFixed(0)} ms (budget 100)`);
  expect(await scroller.evaluate((el) => el.scrollTop)).toBeGreaterThanOrEqual(maxY - 1);
  expect(frames.length).toBeGreaterThan(20);
  expectLatency(verdict, SCROLL_BUDGET, 'frame');
  expect(worst).toBeLessThanOrEqual(100);
});

test('typing 40 characters in a step 7 synopsis: p50 < 16 ms, ≤ 10 % of keys over a frame, ≤ 1 % nominal over 33 ms', async ({ page }, testInfo) => {
  await openPlanOnSeries(page);
  await page.locator('[data-testid="plan-step"][data-step="7"]').click();
  await expect(tid(page, 'plan-panel')).toHaveAttribute('data-step', '7');
  const box = tid(page, 'plan-note-synopsis').nth(3);
  await box.scrollIntoViewIfNeeded();
  await box.click();
  await expect(box).toBeFocused();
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
  const KEYS = 40;
  await page.keyboard.type('Kai writes a letter to the sea. And more.'.slice(0, KEYS), { delay: 25 });
  await page.waitForTimeout(100);
  const stats = (await page.evaluate(async () => {
    const { frameProbe } = await import('/src/lib/editor/perf.ts');
    ((window as unknown as W).__stopProbe as () => void)();
    return { ...frameProbe.stats(), samples: frameProbe.samples };
  })) as { n: number; p50: number; p95: number; max: number; samples: number[] };
  const verdict = judgeLatency('plan typing', [stats.samples], KEYS_BUDGET, 'in a step 7 synopsis');
  report(testInfo, verdict.summary);
  expect(stats.n).toBeGreaterThanOrEqual(KEYS * 0.9);
  expectLatency(verdict, KEYS_BUDGET, 'key');
});
