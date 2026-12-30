import type { Page } from '@playwright/test';

import { expect } from '../fixtures';
import { mock } from '../helpers/ipc';
import { openMobileContents, openMobileSample, openMobileView } from '../helpers/mobile';
import { frames, ui } from '../helpers/ui';
import {
  assertBaseInvariants,
  createRng,
  dismissMobileOverlays,
  formatMonkeyReport,
  type GuardHandle,
  pick,
  pickWeighted,
  pressAndroidBack,
  setMobileImeInset,
  switchMobileLocale,
  switchMobileTheme,
  THEMES,
} from './monkey-core';

type PhoneAction =
  | 'furigana'
  | 'lenses'
  | 'cuttings'
  | 'chapterFlow'
  | 'webCopy'
  | 'splitModal'
  | 'seriesAndCodex'
  | 'onlineHistory'
  | 'viewport'
  | 'theme'
  | 'locale';

const WEIGHTS: readonly { kind: PhoneAction; weight: number }[] = [
  { kind: 'furigana', weight: 11 },
  { kind: 'lenses', weight: 11 },
  { kind: 'cuttings', weight: 11 },
  { kind: 'chapterFlow', weight: 9 },
  { kind: 'webCopy', weight: 9 },
  { kind: 'splitModal', weight: 8 },
  { kind: 'seriesAndCodex', weight: 11 },
  { kind: 'onlineHistory', weight: 11 },
  { kind: 'viewport', weight: 6 },
  { kind: 'theme', weight: 5 },
  { kind: 'locale', weight: 4 },
];

const PHONE_VIEWPORTS = [
  { label: '412x839', width: 412, height: 839 },
  { label: '360x800', width: 360, height: 800 },
  { label: '844x390', width: 844, height: 390 },
] as const;

interface PhoneState {
  viewport: { label: string; width: number; height: number };
  theme: string;
  locale: 'en' | 'id';
  seriesCreated: boolean;
  stats: Record<string, number>;
  replay: string[];
}

async function seedOnlineHistory(page: Page): Promise<void> {
  await mock.syncPush(page, 'synced', {
    book: {
      history_inventory: { freshness: 'complete', confirmed: true, bytes: 3160 },
      history_publication: { enabled: true },
    },
  });
}

async function exitPhoneTyping(page: Page): Promise<void> {
  const dismiss = page.getByTestId('mobile-fmt-dismiss');
  if (await dismiss.isVisible().catch(() => false)) {
    await dismiss.click();
    await frames(page, 2);
  }
}

async function ensurePhoneWrite(page: Page): Promise<void> {
  await dismissMobileOverlays(page);
  await exitPhoneTyping(page);
  const u = ui(page);
  if (!(await u.editor.isVisible().catch(() => false))) {
    await openMobileView(page, 'write');
    await expect(u.editor).toBeVisible();
  }
}

async function stepPhoneFurigana(page: Page, st: PhoneState, rng: () => number): Promise<string> {
  await ensurePhoneWrite(page);
  const u = ui(page);
  const existing = u.editor.locator('ruby.cm-ruby rt.cm-ruby-rt');
  if ((await existing.count()) === 0) {
    await u.editor.click();
    await page.keyboard.press('Control+End');
    await page.keyboard.type(' {漢字|かんじ}');
    await expect(existing.first()).toBeVisible();
  }
  await existing.first().click();
  const pop = page.getByTestId('furigana-popover');
  await expect(pop).toBeVisible();
  const imePx = st.viewport.height < 500 ? 120 : 260;
  await setMobileImeInset(page, imePx, false, st.viewport.height);
  await frames(page, 2);
  const popBox = (await pop.boundingBox())!;
  if (popBox.y + popBox.height > st.viewport.height - imePx + 2) {
    throw new Error(`Furigana popover obscured by IME (${Math.round(popBox.y + popBox.height)} > ${st.viewport.height - imePx})`);
  }
  if (rng() < 0.5) {
    const nextReading = rng() < 0.5 ? 'カンジ' : 'かんじ';
    await page.getByTestId('furigana-reading-input').fill(nextReading);
    await page.getByTestId('furigana-apply').click();
    await expect(pop).toBeHidden();
    await expect(existing.first()).toHaveText(nextReading);
  } else {
    expect(await pressAndroidBack(page)).toBe(true);
    await expect(pop).toBeHidden();
  }
  await setMobileImeInset(page, 0, false, st.viewport.height);
  await exitPhoneTyping(page);
  return 'phoneFurigana(ime+clearance+backOrSave)';
}

async function stepPhoneLenses(page: Page, st: PhoneState): Promise<string> {
  await ensurePhoneWrite(page);
  const u = ui(page);
  await openMobileContents(page);
  await page.getByTestId('mobile-lens-open').click();
  const pop = page.getByTestId('lens-popover');
  await expect(pop).toBeVisible();
  await page.getByTestId('lens-opt-dialogue').click();
  expect(await pressAndroidBack(page)).toBe(true);
  await expect(pop).toBeHidden();
  const chip = page.getByTestId('active-lens-chip');
  await expect(chip).toBeVisible();
  const box = (await chip.boundingBox())!;
  if (box.height > 64 || box.width >= st.viewport.width - 32) {
    throw new Error(`Phone active-lens-chip stretched (${Math.round(box.width)}x${Math.round(box.height)} in ${st.viewport.label})`);
  }
  await u.editor.click();
  await exitPhoneTyping(page);
  expect(await pressAndroidBack(page)).toBe(true);
  await expect(chip).toBeHidden();
  return 'phoneLenses(chipBounds+editorHit+back)';
}

async function stepPhoneCuttings(page: Page): Promise<string> {
  await ensurePhoneWrite(page);
  const u = ui(page);
  await u.editor.click();
  await page.keyboard.press('Control+Home');
  await page.keyboard.press('Shift+End');
  const fmtMore = page.getByTestId('mobile-fmt-more');
  if (await fmtMore.isVisible().catch(() => false)) {
    await fmtMore.click();
    const copyBtn = page.getByTestId('mobile-fmt-copy-to-cuttings');
    if (await copyBtn.isVisible().catch(() => false)) {
      await copyBtn.click();
      await frames(page, 2);
    } else {
      await pressAndroidBack(page);
    }
  }
  await exitPhoneTyping(page);

  await openMobileContents(page);
  await page.getByTestId('mobile-cuttings-open').click();
  const drawer = page.getByTestId('cuttings-drawer');
  await expect(drawer).toBeVisible();
  const inert = await drawer.evaluate((el) => Boolean(el.closest('[inert]')));
  if (inert) throw new Error('Phone Cuttings sheet rendered inside inert ancestor');
  await page.getByTestId('cuttings-tab-scene').click();
  await page.getByTestId('cuttings-tab-all').click();
  expect(await pressAndroidBack(page)).toBe(true);
  await expect(drawer).toBeHidden();
  return 'phoneCuttings(sheet+tabs+back)';
}

async function stepPhoneChapterFlow(page: Page): Promise<string> {
  await ensurePhoneWrite(page);
  await page.getByTestId('write-chapter-flow-btn').click();
  const flow = page.getByTestId('chapter-flow-view');
  await expect(flow).toBeVisible();
  await expect(page.getByTestId('chapter-flow-read-aloud')).toHaveCount(0);
  expect(await pressAndroidBack(page)).toBe(true);
  await expect(flow).toBeHidden();
  return 'phoneChapterFlow(open+noReadAloud+back)';
}

async function stepPhoneWebCopy(page: Page, rng: () => number): Promise<string> {
  await ensurePhoneWrite(page);
  await openMobileContents(page);
  await page.getByTestId('mobile-web-copy-open').click();
  const modal = page.getByTestId('web-copy-modal');
  await expect(modal).toBeVisible();
  const mode = pick(rng, ['rich', 'html', 'md'] as const);
  await page.getByTestId(`web-copy-mode-${mode}`).click();
  await expect(page.getByTestId('web-copy-primary')).toBeEnabled();
  const overflow = await page.evaluate(() => {
    const m = document.querySelector<HTMLElement>('[data-testid="web-copy-modal"]');
    return m ? m.scrollWidth - m.clientWidth : 0;
  });
  if (overflow > 1) throw new Error(`Phone WebCopyModal overflowed by ${overflow}px`);
  expect(await pressAndroidBack(page)).toBe(true);
  await expect(modal).toBeHidden();
  return `phoneWebCopy(${mode}+back)`;
}

async function stepPhoneSplitModal(page: Page): Promise<string> {
  await ensurePhoneWrite(page);
  const u = ui(page);
  await u.editor.click();
  await page.keyboard.press('Control+Home');
  for (let k = 0; k < 10; k++) await page.keyboard.press('ArrowRight');
  await exitPhoneTyping(page);
  await openMobileContents(page);
  await page.getByTestId('mobile-split-open').click();
  const modal = page.getByTestId('split-scene-modal');
  await expect(modal).toBeVisible();
  expect(await pressAndroidBack(page)).toBe(true);
  await expect(modal).toBeHidden();
  return 'phoneSplitModal(open+back)';
}

async function stepPhoneSeriesAndCodex(page: Page, st: PhoneState): Promise<string> {
  await ensurePhoneWrite(page);
  await openMobileContents(page);
  await page.getByTestId('mobile-series-open').click();
  const modal = page.getByTestId('series-modal');
  await expect(modal).toBeVisible();
  if (!st.seriesCreated) {
    await page.getByTestId('series-create-input').fill('Harbour Mobile');
    await page.getByTestId('series-create-submit').click();
    await expect(page.getByTestId('series-overview-title')).toHaveText('Harbour Mobile');
    await page.getByTestId('series-link-current').click();
    await expect(page.getByTestId('series-book-row')).toHaveCount(1);
    st.seriesCreated = true;
    await seedOnlineHistory(page);
  }
  expect(await pressAndroidBack(page)).toBe(true);
  await expect(modal).toBeHidden();

  await openMobileView(page, 'codex');
  await page.getByTestId('codex-tab-series').click();
  await expect(page.getByTestId('series-codex-view')).toBeVisible();
  const row = page.getByTestId('series-codex-row').first();
  await expect(row).toBeVisible();
  await row.click();
  const backBtn = page.getByTestId('series-detail-back');
  await expect(backBtn).toBeVisible();
  const deskInert = await page.locator('main.desk').evaluate((el) => el.hasAttribute('inert'));
  if (deskInert) throw new Error('Phone Series Codex detail self-inerted main.desk');
  expect(await pressAndroidBack(page)).toBe(true);
  await expect(backBtn).toBeHidden();
  await page.getByTestId('series-sub-timeline').click();
  await expect(page.getByTestId('series-timeline')).toBeVisible();
  await openMobileView(page, 'write');
  return 'phoneSeriesAndCodex(modal+detail+back)';
}

async function stepPhoneOnlineHistory(page: Page): Promise<string> {
  await ensurePhoneWrite(page);
  await openMobileView(page, 'history');
  await page.getByTestId('history-tab-online').click();
  const tab = page.getByTestId('online-history-tab');
  await expect(tab).toBeVisible();
  const listCol = tab.locator('.list-col');
  const compareCol = tab.locator('.compare-col');
  await expect(listCol).toBeVisible();
  await expect(compareCol).toBeHidden();
  await page.getByTestId('online-version-row').first().click();
  await expect(tab).toHaveAttribute('data-phone-detail', 'true');
  await expect(listCol).toBeHidden();
  await expect(compareCol).toBeVisible();
  expect(await pressAndroidBack(page)).toBe(true);
  await expect(tab).not.toHaveAttribute('data-phone-detail', 'true');
  expect(await pressAndroidBack(page)).toBe(true);
  await expect(page.getByTestId('history-view')).toBeHidden();
  return 'phoneOnlineHistory(list+detail+back)';
}

export async function runPhoneV020Monkey(
  page: Page,
  guard: GuardHandle,
  seed: number,
  steps: number,
): Promise<{ report: string; summary: string }> {
  page.setDefaultTimeout(12_000);
  const rng = createRng(seed);
  const st: PhoneState = {
    viewport: PHONE_VIEWPORTS[0],
    theme: 'utsuwa-dark',
    locale: 'en',
    seriesCreated: false,
    stats: {},
    replay: [],
  };

  await page.setViewportSize({ width: st.viewport.width, height: st.viewport.height });
  const u = await openMobileSample(page);
  await expect(u.editor).toBeVisible();
  await seedOnlineHistory(page);

  for (let i = 1; i <= steps; i++) {
    const action = pickWeighted(rng, WEIGHTS);
    try {
      let detail = '';
      if (action === 'furigana') detail = await stepPhoneFurigana(page, st, rng);
      else if (action === 'lenses') detail = await stepPhoneLenses(page, st);
      else if (action === 'cuttings') detail = await stepPhoneCuttings(page);
      else if (action === 'chapterFlow') detail = await stepPhoneChapterFlow(page);
      else if (action === 'webCopy') detail = await stepPhoneWebCopy(page, rng);
      else if (action === 'splitModal') detail = await stepPhoneSplitModal(page);
      else if (action === 'seriesAndCodex') detail = await stepPhoneSeriesAndCodex(page, st);
      else if (action === 'onlineHistory') detail = await stepPhoneOnlineHistory(page);
      else if (action === 'viewport') {
        st.viewport = pick(rng, PHONE_VIEWPORTS);
        await page.setViewportSize({ width: st.viewport.width, height: st.viewport.height });
        await frames(page, 2);
        detail = `viewport(${st.viewport.label})`;
      } else if (action === 'theme') {
        const target = pick(rng, THEMES);
        await switchMobileTheme(page, target);
        st.theme = target.id;
        detail = `theme(${target.id})`;
      } else if (action === 'locale') {
        st.locale = st.locale === 'en' ? 'id' : 'en';
        await switchMobileLocale(page, st.locale);
        detail = `locale(${st.locale})`;
      }

      st.stats[action] = (st.stats[action] ?? 0) + 1;
      const stepLabel = `step ${i}/${steps} [${detail}]`;
      st.replay.push(`${stepLabel} @ ${st.viewport.label} ${st.theme} ${st.locale}`);
      await assertBaseInvariants(page, guard, stepLabel, {
        allowOverflowPx: 1,
        checkToolbars: false,
        expectNoOverlays: true,
        context: `${st.viewport.label} ${st.theme} ${st.locale}`,
      });
    } catch (error) {
      const msg = error instanceof Error ? error.message : String(error);
      const report = formatMonkeyReport('phone-v020', seed, i, st.stats, [...st.replay, `FAILED step ${i}/${steps} [${action}] @ ${st.viewport.label} ${st.theme} ${st.locale}`]);
      throw new Error(`${msg}\n\n${report}`);
    }
  }

  const report = formatMonkeyReport('phone-v020', seed, steps, st.stats, st.replay);
  const summary = `Phone 0.2.0 monkey passed: seed=${seed} steps=${steps}`;
  return { report, summary };
}
