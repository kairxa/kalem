import type { Page, TestInfo } from '@playwright/test';

import {
  SAMPLE_TITLE,
  SERIES_BIG_CHAPTER,
  SERIES_BIG_SCENES,
  SERIES_CHAPTERS,
  SERIES_PART,
  SERIES_SCENES,
  SERIES_TOTAL,
  seriesChapter,
  seriesScene,
} from '../../src/dev/mock-backend';
import { expect, test } from '../fixtures';
import { callsSince, ipcMark } from '../helpers/ipc';
import { gotoWelcome, openSample } from '../helpers/ui';
import { expectLatency, judgeLatency, KEYS_BUDGET, SCROLL_BUDGET } from './latency';

test.use({ motion: 'on' });

test.use({ mockConfig: { seed: 'series' } });
test.setTimeout(90_000);

type W = Window & Record<string, unknown>;

function p95(values: number[]): number {
  if (!values.length) return 0;
  const s = [...values].sort((a, b) => a - b);
  return s[Math.min(s.length - 1, Math.ceil(0.95 * s.length) - 1)];
}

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

test(`open from Recent: ${SERIES_TOTAL} scenes in Contents and the desk ready ≤ 1,500 ms`, async ({ page }, testInfo) => {
  const u = await gotoWelcome(page);
  await page.evaluate((lastChapter) => {
    (window as unknown as W).__openMs = new Promise<number>((done) => {
      addEventListener(
        'pointerdown',
        () => {
          const t0 = performance.now();
          const tick = () => {
            const rows = document.querySelectorAll('[role="treeitem"]');
            const last = [...document.querySelectorAll('[data-testid="binder-node-title"]')].some((t) => t.textContent?.trim() === lastChapter);
            const desk = document.querySelector('[data-testid="write-view"]');
            const welcome = document.querySelector('[data-testid="welcome"]');
            if (rows.length > 2000 && last && desk && (desk as HTMLElement).checkVisibility() && !welcome) done(performance.now() - t0);
            else requestAnimationFrame(tick);
          };
          requestAnimationFrame(tick);
        },
        { capture: true, once: true },
      );
    });
  }, seriesChapter(SERIES_CHAPTERS));
  await u.recent(SAMPLE_TITLE).click();
  const ms = (await page.evaluate(() => (window as unknown as W).__openMs)) as number;
  const rows = await page.getByRole('treeitem').count();
  report(testInfo, `scale open: ${rows} Contents rows painted, desk ready ${ms.toFixed(0)} ms after the click (budget 1,500 ms)`);
  expect(rows).toBeGreaterThan(SERIES_TOTAL + SERIES_CHAPTERS);
  await expect(u.editorEmpty).toBeVisible();
  expect(ms).toBeLessThanOrEqual(1500);
});

test('Contents wheel scroll top → bottom: median frame ≤ 17 ms, ≤ 2 % over 33 ms, no long task > 100 ms', async ({ page }, testInfo) => {
  const u = await openSeries(page);
  const sheet = u.contents;
  const box = (await sheet.boundingBox())!;
  const handle = await u.tree.evaluateHandle((tree) => {
    let el: HTMLElement | null = tree as HTMLElement;
    while (el && !(el.scrollHeight > el.clientHeight + 10 && /(auto|scroll)/.test(getComputedStyle(el).overflowY))) el = el.parentElement;
    if (!el) throw new Error('no scrolling ancestor of the tree');
    return el;
  });
  const total = await handle.evaluate((el) => el.scrollHeight - el.clientHeight);
  expect(total).toBeGreaterThan(10_000);
  await page.evaluate(() => {
    const w = window as unknown as W;
    const frames: number[] = [];
    const longTasks: number[] = [];
    w.__frames = frames;
    w.__longTasks = longTasks;
    w.__scrollObs = new PerformanceObserver((list) => list.getEntries().forEach((e) => longTasks.push(e.duration)));
    (w.__scrollObs as PerformanceObserver).observe({ type: 'longtask' });
    let last = performance.now();
    w.__scrolling = true;
    const tick = (t: number) => {
      frames.push(t - last);
      last = t;
      if (w.__scrolling) requestAnimationFrame(tick);
    };
    requestAnimationFrame(tick);
  });
  await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
  const t0 = Date.now();
  let steps = 0;
  while ((await handle.evaluate((el) => el.scrollTop)) < total - 1 && steps < 400) {
    await page.mouse.wheel(0, 360);
    steps++;
  }
  const seconds = (Date.now() - t0) / 1000;
  await page.waitForTimeout(200);
  const { frames, longTasks } = (await page.evaluate(() => {
    const w = window as unknown as W;
    w.__scrolling = false;
    (w.__scrollObs as PerformanceObserver).disconnect();
    return { frames: (w.__frames as number[]).slice(1), longTasks: w.__longTasks as number[] };
  })) as { frames: number[]; longTasks: number[] };
  const top = await handle.evaluate((el) => el.scrollTop);
  const worstTask = longTasks.length ? Math.max(...longTasks) : 0;
  const verdict = judgeLatency('scale scroll', [frames], SCROLL_BUDGET, `over ${steps} wheel steps on ${total} px in ${seconds.toFixed(1)} s`);
  report(testInfo, `${verdict.summary}; long tasks ${longTasks.length}, longest ${worstTask.toFixed(0)} ms (budget 100)`);
  expect(top).toBeGreaterThanOrEqual(total - 1);
  expect(frames.length).toBeGreaterThan(20);
  expectLatency(verdict, SCROLL_BUDGET, 'frame');
  expect(worstTask).toBeLessThanOrEqual(100);
});

test('20 scene switches across the series: click → first line painted p95 ≤ 150 ms', async ({ page }, testInfo) => {
  const u = await openSeries(page);
  const picks = Array.from({ length: 20 }, (_, k) => {
    const c = 1 + k * 5 + (k % 3);
    const n = c === SERIES_BIG_CHAPTER ? SERIES_BIG_SCENES : SERIES_SCENES;
    return seriesScene(c, 1 + ((k * 7) % n));
  });
  const times: number[] = [];
  for (const title of picks) {
    const row = u.node(title);
    await row.scrollIntoViewIfNeeded();
    await page.evaluate((t) => {
      (window as unknown as W).__switchMs = new Promise<number>((done) => {
        addEventListener(
          'pointerdown',
          () => {
            const t0 = performance.now();
            const tick = () => {
              const first = document.querySelector('[data-testid="editor-host"] .cm-line');
              const title = document.querySelector('[data-testid="scene-title"]');
              if (first?.textContent?.startsWith(`${t}.`) && title?.textContent?.trim() === t) done(performance.now() - t0);
              else requestAnimationFrame(tick);
            };
            requestAnimationFrame(tick);
          },
          { capture: true, once: true },
        );
      });
    }, title);
    await row.click();
    times.push((await page.evaluate(() => (window as unknown as W).__switchMs)) as number);
    await expect(u.sceneTitle).toHaveText(title);
  }
  const p = p95(times);
  report(
    testInfo,
    `scale switch: ${times.length} scene switches, click → first line painted p50 ${[...times].sort((a, b) => a - b)[10].toFixed(0)} ms, p95 ${p.toFixed(0)} ms (budget 150), max ${Math.max(...times).toFixed(0)} ms`,
  );
  expect(times).toHaveLength(20);
  expect(p).toBeLessThanOrEqual(150);
});

test(`corkboard of ${seriesChapter(SERIES_BIG_CHAPTER)} (${SERIES_BIG_SCENES} cards) ≤ 300 ms`, async ({ page }, testInfo) => {
  const u = await openSeries(page);
  const chapter = u.node(seriesChapter(SERIES_BIG_CHAPTER));
  await chapter.scrollIntoViewIfNeeded();
  await chapter.click();
  await page.waitForTimeout(300);
  await page.evaluate((n) => {
    (window as unknown as W).__boardMs = new Promise<number>((done) => {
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
  }, SERIES_BIG_SCENES);
  await page.keyboard.press('Control+2');
  const ms = (await page.evaluate(() => (window as unknown as W).__boardMs)) as number;
  report(testInfo, `scale corkboard: ${SERIES_BIG_SCENES} cards of ${seriesChapter(SERIES_BIG_CHAPTER)} visible ${ms.toFixed(0)} ms after Ctrl+2 (budget 300)`);
  await expect(u.cards).toHaveCount(SERIES_BIG_SCENES);
  await expect(u.boardTitle).toHaveText(seriesChapter(SERIES_BIG_CHAPTER));
  expect(ms).toBeLessThanOrEqual(300);
});

test('typing in an episode: p50 < 16 ms, ≤ 10 % of keys over a frame, ≤ 1 % over 33 ms, with an autosave in the window', async ({ page }, testInfo) => {
  const u = await openSeries(page);
  const title = seriesScene(SERIES_BIG_CHAPTER, 50);
  await u.node(title).scrollIntoViewIfNeeded();
  await u.node(title).click();
  await expect(u.sceneTitle).toHaveText(title);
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
  const verdict = judgeLatency('scale typing', [stats.samples], KEYS_BUDGET, `in "${title}" (${SERIES_TOTAL}-scene project), ${writes.length} autosave(s) in the window`);
  report(testInfo, verdict.summary);
  expect(writes.length).toBeGreaterThanOrEqual(1);
  expect(stats.n).toBeGreaterThanOrEqual(KEYS * 0.9);
  expectLatency(verdict, KEYS_BUDGET, 'key');
});
