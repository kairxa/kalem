import type { Page } from '@playwright/test';

import { expect, test } from '../fixtures';
import { ipcMark, waitForIpc } from '../helpers/ipc';
import { openHistory, openSettings, ui } from '../helpers/ui';

interface Day {
  date: string;
  words: number;
  chars: number;
}

const series = (page: Page, days: number) =>
  page.evaluate((n) => window.__kalemMock!.backend.handle('stats_series', { days: n }), days) as Promise<{
    days: Day[];
    today: string;
    streak: { current: number; longest: number };
    devices: number;
  }>;

async function openWriting(page: Page) {
  const u = await openHistory(page);
  await u.historyTab('writing').click();
  await expect(u.historyTab('writing')).toHaveAttribute('aria-selected', 'true');
  await expect(u.statsChart).toBeVisible();
  return u;
}

const bars = (page: Page) =>
  ui(page).statsBars.evaluateAll((els) =>
    els.map((e) => {
      const b = (e as SVGGraphicsElement).getBBox();
      return { date: e.getAttribute('data-date')!, words: Number(e.getAttribute('data-words')), chars: Number(e.getAttribute('data-chars')), y: b.y, h: b.height, neg: e.classList.contains('neg') };
    }),
  );

function expectProportional(list: { h: number; words: number; chars: number }[], unit: 'words' | 'chars') {
  const nz = list.filter((b) => b[unit] !== 0);
  expect(nz.length).toBeGreaterThan(10);
  const k = Math.max(...nz.map((b) => b.h / Math.abs(b[unit])));
  for (const b of nz) expect(Math.abs(b.h - k * Math.abs(b[unit]))).toBeLessThanOrEqual(1.01);
  for (const b of list.filter((x) => x[unit] === 0)) expect(b.h).toBeLessThanOrEqual(0.5);
}

test('30 days, two devices: bars match stats_series and are proportional; negative days below the baseline; today marked', async ({ page }) => {
  const u = await openWriting(page);
  const want = await series(page, 30);
  expect(want.devices).toBe(2);
  await expect(u.statsBars).toHaveCount(30);
  const got = await bars(page);
  expect(got.map(({ date, words, chars }) => ({ date, words, chars }))).toEqual(want.days);
  expect(got.at(-1)!.date).toBe('2026-10-22');
  expect(got.at(-1)!.words).toBe(216);
  expectProportional(got, 'words');
  const neg = got.filter((b) => b.words < 0);
  expect(neg.map((b) => b.date)).toEqual(['2026-10-10']);
  expect(neg[0].neg).toBe(true);
  const base = Math.max(...got.filter((b) => b.words > 0).map((b) => b.y + b.h));
  expect(neg[0].y).toBeGreaterThanOrEqual(base - 0.5);
  await expect(u.statsChart.locator('circle.today')).toHaveCount(1);
  await expect(u.statsChart).toHaveAttribute('role', 'img');
  await expect(u.historyView).toContainText('2 devices');
  expect(want.streak).toEqual({ current: 3, longest: 6 });
  await expect(u.streakCurrent).toHaveText('3 days');
  await expect(u.streakLongest).toHaveText('6 days');
  await expect(u.statsProgress).toContainText('289 of 2,000');
  await expect(u.statsProgress.locator('li')).toHaveText([/Part One: Low Tide\s*289/, /Part Two: Undertow\s*0/]);
  const rows = u.statsTable.locator('tbody tr');
  await expect(rows).toHaveCount(30);
  await expect(rows.last().locator('td')).toHaveText(['216', want.days.at(-1)!.chars.toLocaleString('en-US')]);
});

test('range 90 / 365 / 30 asks stats_series for that many days', async ({ page }) => {
  const u = await openWriting(page);
  await expect(u.statsRange(30)).toBeChecked();
  const mark = await ipcMark(page);
  await u.statsRange(90).check();
  await waitForIpc(page, 'stats_series', { since: mark, match: (e) => (e.args as { days: number }).days === 90 });
  await expect(u.statsBars).toHaveCount(90);
  expectProportional(await bars(page), 'words');
  await u.statsRange(365).check();
  await waitForIpc(page, 'stats_series', { since: mark, match: (e) => (e.args as { days: number }).days === 365 });
  await expect(u.statsBars).toHaveCount(365);
  await u.statsRange(30).check();
  await expect(u.statsBars).toHaveCount(30);
});

test('the unit toggle redraws in characters; no hairline outside midnight mode', async ({ page }) => {
  const u = await openWriting(page);
  await expect(u.statsChart).toHaveAttribute('data-unit', 'words');
  await expect(page.getByTestId('stats-target')).toHaveCount(0);
  await openSettings(page);
  await u.choice('unit', 'chars').check();
  await page.keyboard.press('Escape');
  await expect(u.statsChart).toHaveAttribute('data-unit', 'chars');
  expectProportional(await bars(page), 'chars');
});

test.describe('midnight mode', () => {
  test.use({ mockConfig: { settings: { sessionMode: 'midnight' } } });
  test('the session target is one hairline across the chart', async ({ page }) => {
    const u = await openWriting(page);
    const line = page.getByTestId('stats-target');
    await expect(line).toHaveCount(1);
    const top = Math.min(...(await bars(page)).filter((b) => b.h > 0).map((b) => b.y));
    const y = Number(await line.getAttribute('y1'));
    expect(y).toBeLessThan(top);
    await expect(u.statsChart).toContainText('1,000');
  });
});

test.describe('Indonesian', () => {
  test.use({ mockConfig: { settings: { locale: 'id' } } });
  test('the Writing tab in Bahasa Indonesia, 1.840-style grouping', async ({ page }) => {
    const u = await openWriting(page);
    await expect(u.historyTab('writing')).toHaveText(/Tulisan/);
    const want = await series(page, 30);
    const big = want.days.find((d) => d.chars >= 1000)!;
    const grouped = big.chars.toLocaleString('id-ID');
    expect(grouped).toMatch(/^\d\.\d{3}$/);
    await expect(u.statsTable.locator('tbody')).toContainText(grouped);
    await expect(u.statsProgress).toContainText('289 dari 2.000');
    await expect(u.streakCurrent).toHaveText('3 hari');
  });
});
