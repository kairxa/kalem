import type { Page } from '@playwright/test';

import { expect } from '../fixtures';
import { ipcMark, mock, waitForIpc } from '../helpers/ipc';
import { openMobileComicScene, openMobileScene } from '../helpers/mobile';
import { drawViewBoxStroke, findSketchRelPaths, readMockSketch, readPaperAspectParity, zoomAndPanSketch } from '../helpers/sketch';
import { settled, ui } from '../helpers/ui';
import {
  assertBaseInvariants,
  createComicProject,
  createRng,
  dismissMobileOverlays,
  formatMonkeyReport,
  pick,
  pickWeighted,
  pressAndroidBack,
  setMobileImeInset,
  switchMobileLocale,
  switchMobileTheme,
  THEMES,
  type GuardHandle,
  type ViewportPreset,
} from './monkey-core';

const TABLET_VIEWPORTS: readonly (ViewportPreset & { expectedForm: 'tablet-land' | 'tablet' })[] = [
  { label: '1280x800', width: 1280, height: 800, expectedForm: 'tablet-land' },
  { label: '1318x825', width: 1318, height: 825, expectedForm: 'tablet-land' },
  { label: '960x600', width: 960, height: 600, expectedForm: 'tablet' },
  { label: '600x960', width: 600, height: 960, expectedForm: 'tablet' },
  { label: '768x1024', width: 768, height: 1024, expectedForm: 'tablet' },
];

const PHONE_VIEWPORTS: readonly ViewportPreset[] = [
  { label: '412x839', width: 412, height: 839 },
  { label: '360x740', width: 360, height: 740 },
];

type TabletAction = 'rotate' | 'panel-edit' | 'hide-flush' | 'sketch-share' | 'chapter-sheet' | 'read-preview' | 'theme' | 'locale';
type PhoneAction = 'sketch-stroke' | 'pen-only-toggle' | 'share-sheet' | 'panels-drawer' | 'chapter-sheet' | 'theme' | 'locale' | 'resize';

const TABLET_WEIGHTS: readonly { kind: TabletAction; weight: number }[] = [
  { kind: 'rotate', weight: 22 },
  { kind: 'panel-edit', weight: 22 },
  { kind: 'hide-flush', weight: 12 },
  { kind: 'sketch-share', weight: 16 },
  { kind: 'chapter-sheet', weight: 10 },
  { kind: 'read-preview', weight: 8 },
  { kind: 'theme', weight: 5 },
  { kind: 'locale', weight: 5 },
];

const PHONE_WEIGHTS: readonly { kind: PhoneAction; weight: number }[] = [
  { kind: 'sketch-stroke', weight: 22 },
  { kind: 'pen-only-toggle', weight: 18 },
  { kind: 'share-sheet', weight: 20 },
  { kind: 'panels-drawer', weight: 16 },
  { kind: 'chapter-sheet', weight: 8 },
  { kind: 'theme', weight: 5 },
  { kind: 'locale', weight: 5 },
  { kind: 'resize', weight: 6 },
];

async function runShareSheetCycle(page: Page, rng: () => number, confirmShare: boolean): Promise<string> {
  const moreBtn = page.getByTestId('sketch-more-btn');
  const box = await moreBtn.boundingBox();
  const vw = page.viewportSize()?.width ?? 412;
  expect(box, 'sketch-more-btn must have layout box').not.toBeNull();
  expect(box!.x + box!.width, `sketch-more-btn clipped outside ${vw}px viewport`).toBeLessThanOrEqual(vw + 1);
  await moreBtn.click();
  await page.getByTestId('sketch-share-page').click();
  const sheet = page.getByTestId('sketch-share-sheet');
  await expect(sheet).toBeVisible();

  const fmt = rng() < 0.5 ? 'png' : 'psd';
  await page.getByTestId(`sketch-share-format-${fmt}`).click();
  await page.getByTestId('sketch-share-blue').click();
  await page.getByTestId('sketch-share-guides').click();
  const sizeId = rng() < 0.5 ? 'sketch-share-size-screen' : 'sketch-share-size-print';
  await page.getByTestId(sizeId).click();
  const bgId = rng() < 0.5 ? 'sketch-share-bg-clear' : 'sketch-share-bg-white';
  await page.getByTestId(bgId).click();

  if (confirmShare) {
    await page.getByTestId('sketch-share-confirm').click();
    await expect(sheet).toHaveCount(0);
    return `share-sheet ${fmt} ${sizeId} confirmed`;
  }
  expect(await pressAndroidBack(page)).toBe(true);
  await expect(sheet).toHaveCount(0);
  return `share-sheet ${fmt} ${sizeId} back-unwind`;
}

async function ensureTabletLandscapeBoard(page: Page, current: { vp: (typeof TABLET_VIEWPORTS)[number] }): Promise<void> {
  if (current.vp.expectedForm !== 'tablet-land') {
    const land = TABLET_VIEWPORTS[0];
    await page.setViewportSize({ width: land.width, height: land.height });
    current.vp = land;
    await expect(page.locator('html')).toHaveAttribute('data-mobile-form', 'tablet-land');
  }
  if (!(await page.getByTestId('storyboard-board').isVisible())) {
    const boardBtn = page.getByTestId('storyboard-mode-board');
    if (await boardBtn.isVisible()) {
      await boardBtn.click();
    } else {
      await openMobileComicScene(page, 'Chapter 1');
    }
    await expect(page.getByTestId('storyboard-board')).toBeVisible();
  }
}

async function runTabletStep(
  page: Page,
  rng: () => number,
  action: TabletAction,
  state: { vp: (typeof TABLET_VIEWPORTS)[number]; theme: string; locale: 'en' | 'id'; stats: Record<string, number> },
  step: number,
): Promise<string> {
  if (action === 'rotate') {
    const next = pick(rng, TABLET_VIEWPORTS.filter((v) => v.label !== state.vp.label));
    await page.setViewportSize({ width: next.width, height: next.height });
    state.vp = next;
    await expect(page.locator('html')).toHaveAttribute('data-mobile-form', next.expectedForm);
    if (next.expectedForm === 'tablet') {
      await expect(page.getByTestId('storyboard-board')).toHaveCount(0);
      await expect(ui(page).editor).toBeVisible();
    } else {
      const boardBtn = page.getByTestId('storyboard-mode-board');
      if (await boardBtn.isVisible()) await boardBtn.click();
      await expect(page.getByTestId('storyboard-board')).toBeVisible();
      await expect(page.getByTestId('storyboard-inspector')).toBeVisible();
    }
    state.stats.rotations += 1;
    return `tablet rotate -> ${next.label} (${next.expectedForm})`;
  }
  if (action === 'panel-edit') {
    await ensureTabletLandscapeBoard(page, state);
    const p0 = page.getByTestId('panel-textarea-0');
    const line = `REN: Tablet beat ${step}.`;
    await p0.fill(line);
    await p0.blur();
    await expect.poll(() => mock.body(page, 'Chapter 1')).toContain(line);
    state.stats.panelEdits += 1;
    return `tablet panel-edit "${line}"`;
  }
  if (action === 'hide-flush') {
    await ensureTabletLandscapeBoard(page, state);
    const p0 = page.getByTestId('panel-textarea-0');
    const line = `KAI: Hide flush ${step}.`;
    await p0.fill(line);
    const mark = await ipcMark(page);
    await page.evaluate(() => {
      Object.defineProperty(document, 'visibilityState', { configurable: true, get: () => 'hidden' });
      document.dispatchEvent(new Event('visibilitychange'));
      Object.defineProperty(document, 'visibilityState', { configurable: true, get: () => 'visible' });
      document.dispatchEvent(new Event('visibilitychange'));
      delete (document as unknown as Record<string, unknown>).visibilityState;
    });
    await waitForIpc(page, 'project_flush', { since: mark });
    await expect.poll(() => mock.body(page, 'Chapter 1')).toContain(line);
    state.stats.hideFlushes += 1;
    return `tablet visibility-flush "${line}"`;
  }
  if (action === 'sketch-share') {
    await ensureTabletLandscapeBoard(page, state);
    await page.getByTestId('inspector-sketch-btn').click();
    await expect(page.getByTestId('sketch-sheet')).toBeVisible();
    await drawViewBoxStroke(
      page,
      [
        { vx: 200, vy: 220 + (step % 5) * 40, pressure: 0.5 },
        { vx: 650, vy: 360 + (step % 5) * 40, pressure: 0.7 },
      ],
      { pointerType: 'pen', pointerId: 31 + (step % 30) },
    );
    const shareDetail = await runShareSheetCycle(page, rng, rng() < 0.7);
    expect(await pressAndroidBack(page)).toBe(true);
    await expect(page.getByTestId('sketch-sheet')).toHaveCount(0);
    state.stats.sketchShares += 1;
    return `tablet sketch+${shareDetail}`;
  }
  if (action === 'chapter-sheet') {
    await page.getByTestId('storyboard-sheet-btn').click();
    await expect(page.getByTestId('chapter-sheet-dialog')).toBeVisible();
    await page.getByTestId('sheet-mode-balloons').click();
    await page.getByTestId('sheet-include-sfx').click();
    await page.getByTestId('sheet-show-text').click();
    await expect(page.getByTestId('sheet-save-txt')).toHaveCount(0);
    expect(await pressAndroidBack(page)).toBe(true);
    await expect(page.getByTestId('chapter-sheet-dialog')).toHaveCount(0);
    state.stats.chapterSheets += 1;
    return 'tablet chapter-sheet balloons+back';
  }
  if (action === 'read-preview') {
    await page.getByTestId('storyboard-mode-read').click();
    await expect(page.getByTestId('storyboard-read')).toBeVisible();
    const nextBtn = page.getByTestId('read-next');
    if (await nextBtn.isEnabled()) await nextBtn.click();
    expect(await pressAndroidBack(page)).toBe(true);
    await expect(page.getByTestId('storyboard-read')).toHaveCount(0);
    state.stats.previews += 1;
    return 'tablet read-preview + back';
  }
  if (action === 'theme') {
    const next = pick(rng, THEMES.filter((t) => t.id !== state.theme));
    await switchMobileTheme(page, next);
    state.theme = next.id;
    state.stats.themes += 1;
    return `tablet theme -> ${next.id}`;
  }
  const next: 'en' | 'id' = state.locale === 'en' ? 'id' : 'en';
  await switchMobileLocale(page, next);
  state.locale = next;
  state.stats.locales += 1;
  return `tablet locale -> ${next}`;
}

export async function runTabletStoryboardMonkey(
  page: Page,
  guard: GuardHandle,
  seed: number,
  steps: number,
): Promise<{ report: string; summary: string }> {
  const rng = createRng((seed ^ 0x51f2c9a1) >>> 0);
  const state = {
    vp: TABLET_VIEWPORTS[0],
    theme: 'utsuwa-dark',
    locale: 'en' as 'en' | 'id',
    stats: { rotations: 0, panelEdits: 0, hideFlushes: 0, sketchShares: 0, chapterSheets: 0, previews: 0, themes: 0, locales: 0 },
  };
  const replayLog: string[] = [];
  let lastStep = 'bootstrap-tablet';

  const record = (idx: number, detail: string) => {
    lastStep = `#${idx} ${detail}`;
    replayLog.push(lastStep);
  };

  try {
    await page.setViewportSize({ width: state.vp.width, height: state.vp.height });
    await createComicProject(page, 'Tablet Chaos', { android: true });
    await openMobileComicScene(page, 'Chapter 1');
    await expect(page.locator('html')).toHaveAttribute('data-mobile-form', 'tablet-land');
    await expect(page.getByTestId('storyboard-board')).toBeVisible();
    record(0, `open tablet comic vp=${state.vp.label}`);
    await assertBaseInvariants(page, guard, lastStep, { allowOverflowPx: 1, checkToolbars: false, context: `tablet vp=${state.vp.label}` });

    for (let step = 1; step <= steps; step++) {
      let action = pickWeighted(rng, TABLET_WEIGHTS);
      if (steps - step <= 5) {
        if (state.stats.rotations === 0) action = 'rotate';
        else if (state.stats.sketchShares === 0) action = 'sketch-share';
        else if (state.stats.hideFlushes === 0) action = 'hide-flush';
        else if (state.stats.panelEdits === 0) action = 'panel-edit';
        else if (state.stats.chapterSheets === 0) action = 'chapter-sheet';
      }
      const detail = await runTabletStep(page, rng, action, state, step);
      record(step, detail);
      await assertBaseInvariants(page, guard, lastStep, { allowOverflowPx: 1, checkToolbars: false, context: `tablet vp=${state.vp.label}` });
    }

    expect(state.stats.rotations).toBeGreaterThan(0);
    expect(state.stats.panelEdits).toBeGreaterThan(0);
    expect(state.stats.hideFlushes).toBeGreaterThan(0);
    expect(state.stats.sketchShares).toBeGreaterThan(0);

    const report = formatMonkeyReport('tablet-storyboard', seed, steps, state.stats, replayLog);
    return { report, summary: report.split('\n').slice(0, 4).join(' | ') };
  } catch (error) {
    const report = formatMonkeyReport('tablet-storyboard', seed, steps, state.stats, replayLog);
    const msg = error instanceof Error ? error.message : String(error);
    throw new Error(`Tablet Storyboard monkey failed at ${lastStep}: ${msg}\n\n${report}`);
  }
}

async function openPhoneSketch(page: Page): Promise<void> {
  if (await page.getByTestId('sketch-sheet').isVisible()) return;
  if (!(await page.getByTestId('storyboard-read').isVisible())) {
    await page.getByTestId('storyboard-mode-read').click();
    await expect(page.getByTestId('storyboard-read')).toBeVisible();
  }
  await page.getByTestId('read-sketch-0').click();
  await expect(page.getByTestId('sketch-sheet')).toBeVisible();
}

async function closePhoneSketchToScript(page: Page): Promise<void> {
  if (await page.getByTestId('sketch-sheet').isVisible()) {
    expect(await pressAndroidBack(page)).toBe(true);
    await expect(page.getByTestId('sketch-sheet')).toHaveCount(0);
  }
  if (await page.getByTestId('storyboard-read').isVisible()) {
    expect(await pressAndroidBack(page)).toBe(true);
    await expect(page.getByTestId('storyboard-read')).toHaveCount(0);
  }
  await dismissMobileOverlays(page);
}

async function readPhoneStrokeCount(page: Page): Promise<number> {
  const paths = await findSketchRelPaths(page, 'Chapter 1');
  if (paths.length === 0) return 0;
  const saved = await readMockSketch(page, paths[0]!);
  return saved?.strokes.length ?? 0;
}

async function runPhonePenOnlyToggle(page: Page, stats: Record<string, number>): Promise<string> {
  const beforeStrokes = await readPhoneStrokeCount(page);
  await openPhoneSketch(page);
  await page.getByTestId('sketch-phone-layer').click();
  await expect(page.getByTestId('sketch-phone-layer-sheet')).toBeVisible();
  await page.getByTestId('sketch-phone-opacity-50').click();
  await page.getByTestId('sketch-phone-pen-mode').click();
  await expect(page.getByTestId('sketch-sheet')).toHaveAttribute('data-pen-mode', 'true');
  expect(await pressAndroidBack(page)).toBe(true);
  await expect(page.getByTestId('sketch-phone-layer-sheet')).toHaveCount(0);

  await drawViewBoxStroke(
    page,
    [
      { vx: 220, vy: 500 },
      { vx: 600, vy: 560 },
    ],
    { pointerType: 'touch', pointerId: 81 },
  );

  await page.getByTestId('sketch-phone-layer').click();
  await page.getByTestId('sketch-phone-pen-mode').click();
  await expect(page.getByTestId('sketch-sheet')).toHaveAttribute('data-pen-mode', 'false');
  expect(await pressAndroidBack(page)).toBe(true);
  await expect(page.getByTestId('sketch-phone-layer-sheet')).toHaveCount(0);
  await closePhoneSketchToScript(page);
  const afterStrokes = await readPhoneStrokeCount(page);
  expect(afterStrokes, 'touch stroke must be ignored while pen-only mode is enabled').toBe(beforeStrokes);
  stats.penToggles += 1;
  return `phone pen-only on->touch-ignored(${beforeStrokes})->off + back`;
}

async function runPhoneStep(
  page: Page,
  rng: () => number,
  action: PhoneAction,
  state: { vp: ViewportPreset; theme: string; locale: 'en' | 'id'; stats: Record<string, number> },
  step: number,
): Promise<string> {
  if (action === 'sketch-stroke') {
    const beforeStrokes = await readPhoneStrokeCount(page);
    await openPhoneSketch(page);
    const aspect = await readPaperAspectParity(page);
    expect(aspect.diff).toBeLessThan(0.03);
    await expect(page.getByTestId('sketch-sheet')).toHaveAttribute('data-pen-mode', 'false');
    await drawViewBoxStroke(
      page,
      [
        { vx: 160, vy: 220 + (step % 6) * 55 },
        { vx: 780, vy: 320 + (step % 6) * 55 },
      ],
      { pointerType: 'touch', pointerId: 40 + (step % 40) },
    );
    if (rng() < 0.35) {
      await zoomAndPanSketch(page, 2.0, 18, -14);
    }
    await closePhoneSketchToScript(page);
    const afterStrokes = await readPhoneStrokeCount(page);
    expect(afterStrokes, 'touch stroke should persist in sketch').toBe(beforeStrokes + 1);
    state.stats.strokes += 1;
    return `phone sketch-stroke total=${afterStrokes}`;
  }
  if (action === 'pen-only-toggle') {
    return runPhonePenOnlyToggle(page, state.stats);
  }
  if (action === 'share-sheet') {
    await openPhoneSketch(page);
    if (state.stats.strokes === 0) {
      await drawViewBoxStroke(
        page,
        [
          { vx: 180, vy: 260 },
          { vx: 720, vy: 340 },
        ],
        { pointerType: 'touch', pointerId: 60 + (step % 20) },
      );
      state.stats.strokes += 1;
    }
    const detail = await runShareSheetCycle(page, rng, rng() < 0.65);
    await closePhoneSketchToScript(page);
    state.stats.shareSheets += 1;
    return `phone ${detail}`;
  }
  if (action === 'panels-drawer') {
    await openPhoneSketch(page);
    await page.getByTestId('sketch-script-toggle').click();
    await expect(page.getByTestId('sketch-script-panel')).toBeVisible();
    const ta = page.getByTestId('sketch-script-panel').getByTestId('panel-textarea-0');
    const line = `REN: Phone drawer ${step}.`;
    await ta.fill(line);
    await ta.focus();
    await setMobileImeInset(page, 280, false);
    await expect(page.getByTestId('sketch-phone-pill')).toBeHidden();
    await setMobileImeInset(page, 0, false);
    await expect(page.getByTestId('sketch-phone-pill')).toBeVisible();
    expect(await pressAndroidBack(page)).toBe(true);
    await expect(page.getByTestId('sketch-script-panel')).toHaveCount(0);
    await closePhoneSketchToScript(page);
    await expect.poll(() => mock.body(page, 'Chapter 1')).toContain(line);
    state.stats.panelsDrawer += 1;
    return `phone panels-drawer+ime "${line}"`;
  }
  if (action === 'chapter-sheet') {
    await closePhoneSketchToScript(page);
    await page.getByTestId('storyboard-sheet-btn').click();
    await expect(page.getByTestId('chapter-sheet-dialog')).toBeVisible();
    await page.getByTestId('sheet-mode-balloons').click();
    await page.getByTestId('sheet-show-text').click();
    expect(await pressAndroidBack(page)).toBe(true);
    await expect(page.getByTestId('chapter-sheet-dialog')).toHaveCount(0);
    state.stats.chapterSheets += 1;
    return 'phone chapter-sheet + back';
  }
  if (action === 'theme') {
    await closePhoneSketchToScript(page);
    const next = pick(rng, THEMES.filter((t) => t.id !== state.theme));
    await switchMobileTheme(page, next);
    state.theme = next.id;
    state.stats.themes += 1;
    return `phone theme -> ${next.id}`;
  }
  if (action === 'locale') {
    await closePhoneSketchToScript(page);
    const next: 'en' | 'id' = state.locale === 'en' ? 'id' : 'en';
    await switchMobileLocale(page, next);
    state.locale = next;
    state.stats.locales += 1;
    return `phone locale -> ${next}`;
  }
  await closePhoneSketchToScript(page);
  const next = pick(rng, PHONE_VIEWPORTS.filter((v) => v.label !== state.vp.label));
  await page.setViewportSize({ width: next.width, height: next.height });
  state.vp = next;
  state.stats.resizes += 1;
  return `phone resize -> ${next.label}`;
}

export async function runPhoneSketchMonkey(
  page: Page,
  guard: GuardHandle,
  seed: number,
  steps: number,
): Promise<{ report: string; summary: string }> {
  const rng = createRng((seed ^ 0xa4c8d217) >>> 0);
  const state = {
    vp: PHONE_VIEWPORTS[0],
    theme: 'utsuwa-dark',
    locale: 'en' as 'en' | 'id',
    stats: { strokes: 0, penToggles: 0, shareSheets: 0, panelsDrawer: 0, chapterSheets: 0, themes: 0, locales: 0, resizes: 0 },
  };
  const replayLog: string[] = [];
  let lastStep = 'bootstrap-phone-sketch';

  const record = (idx: number, detail: string) => {
    lastStep = `#${idx} ${detail}`;
    replayLog.push(lastStep);
  };

  try {
    await page.setViewportSize({ width: state.vp.width, height: state.vp.height });
    await createComicProject(page, 'Phone Sketch Chaos', { android: true });
    await openMobileScene(page, 'Chapter 1');
    await expect(page.getByTestId('storyboard-bar')).toBeVisible();
    await settled(page);
    record(0, `open phone comic vp=${state.vp.label}`);
    await assertBaseInvariants(page, guard, lastStep, { allowOverflowPx: 1, checkToolbars: false, context: `phone vp=${state.vp.label}` });

    for (let step = 1; step <= steps; step++) {
      let action = pickWeighted(rng, PHONE_WEIGHTS);
      if (steps - step <= 5) {
        if (state.stats.strokes === 0) action = 'sketch-stroke';
        else if (state.stats.penToggles === 0) action = 'pen-only-toggle';
        else if (state.stats.shareSheets === 0) action = 'share-sheet';
        else if (state.stats.panelsDrawer === 0) action = 'panels-drawer';
      }
      const detail = await runPhoneStep(page, rng, action, state, step);
      record(step, detail);
      await assertBaseInvariants(page, guard, lastStep, { allowOverflowPx: 1, checkToolbars: false, context: `phone vp=${state.vp.label}` });
    }

    expect(state.stats.strokes).toBeGreaterThan(0);
    expect(state.stats.penToggles).toBeGreaterThan(0);
    expect(state.stats.shareSheets).toBeGreaterThan(0);
    expect(state.stats.panelsDrawer).toBeGreaterThan(0);

    const report = formatMonkeyReport('phone-sketch-share', seed, steps, state.stats, replayLog);
    return { report, summary: report.split('\n').slice(0, 4).join(' | ') };
  } catch (error) {
    const report = formatMonkeyReport('phone-sketch-share', seed, steps, state.stats, replayLog);
    const msg = error instanceof Error ? error.message : String(error);
    throw new Error(`Phone Sketch Share monkey failed at ${lastStep}: ${msg}\n\n${report}`);
  }
}
