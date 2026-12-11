import type { Page } from '@playwright/test';

import { expect } from '../fixtures';
import { mock } from '../helpers/ipc';
import { drawViewBoxStroke, findSketchRelPaths, readMockSketch, readPaperAspectParity } from '../helpers/sketch';
import { frames, settled, ui } from '../helpers/ui';
import {
  assertBaseInvariants,
  createComicProject,
  createRng,
  DESKTOP_VIEWPORTS,
  formatMonkeyReport,
  pick,
  pickWeighted,
  switchDesktopLocale,
  switchDesktopTheme,
  THEMES,
  type GuardHandle,
  type ViewportPreset,
} from './monkey-core';

type DesktopAction = 'mode' | 'page-ops' | 'panel-edit' | 'sketch' | 'drawing-export' | 'chapter-sheet' | 'theme' | 'locale' | 'resize';

interface DesktopState {
  mode: 'board' | 'script' | 'read';
  theme: string;
  locale: 'en' | 'id';
  viewport: ViewportPreset;
  lastStep: string;
  lastPanelOracle: string | null;
  replayLog: string[];
  stats: Record<string, number>;
}

const ACTION_WEIGHTS: readonly { kind: DesktopAction; weight: number }[] = [
  { kind: 'mode', weight: 15 },
  { kind: 'page-ops', weight: 17 },
  { kind: 'panel-edit', weight: 20 },
  { kind: 'sketch', weight: 15 },
  { kind: 'drawing-export', weight: 10 },
  { kind: 'chapter-sheet', weight: 10 },
  { kind: 'theme', weight: 4 },
  { kind: 'locale', weight: 4 },
  { kind: 'resize', weight: 5 },
];

const DIALOGUE_SPEAKERS = ['REN', 'KAI', 'SORA', 'CAPTION'] as const;
const WORDS = ['lantern', 'harbour', 'rain', 'rooftop', 'ink', 'wind', 'alley', 'shadow', 'ferry'] as const;

async function ensureBoardMode(page: Page, st: DesktopState): Promise<void> {
  if (await page.getByTestId('storyboard-read').isVisible()) {
    await page.keyboard.press('Escape');
    await expect(page.getByTestId('storyboard-read')).toHaveCount(0);
  }
  if (!(await page.getByTestId('storyboard-board').isVisible())) {
    const backBtn = page.getByTestId('storyboard-mode-board');
    if (await backBtn.isVisible()) await backBtn.click();
    else await ui(page).node('Chapter 1').click();
    await expect(page.getByTestId('storyboard-board')).toBeVisible();
  }
  st.mode = 'board';
}

async function ensureInspectorVisible(page: Page): Promise<void> {
  if (await page.getByTestId('storyboard-inspector').isVisible()) return;
  const toggle = page.getByTestId('storyboard-drawer-toggle');
  if (await toggle.isVisible()) {
    await toggle.click();
    await expect(page.getByTestId('storyboard-inspector')).toBeVisible();
  }
}

async function closeNarrowInspectorIfOpen(page: Page): Promise<void> {
  const closeBtn = page.getByTestId('inspector-drawer-close');
  if (await closeBtn.isVisible()) await closeBtn.click();
}

async function openInspectorMenuItem(page: Page, testid: string): Promise<boolean> {
  await ensureInspectorVisible(page);
  const moreBtn = page.getByTestId('inspector-more-btn');
  if (!(await moreBtn.isVisible())) return false;
  await moreBtn.click();
  const item = page.getByTestId(testid);
  const canClick = (await item.count()) > 0 && (await item.isVisible()) && (await item.isEnabled());
  if (canClick) {
    await item.click();
    return true;
  }
  await page.keyboard.press('Escape');
  await expect(page.getByTestId('inspector-more-menu')).toHaveCount(0);
  return false;
}

async function runModeSwitch(page: Page, rng: () => number, st: DesktopState): Promise<string> {
  const target = pick(rng, (['board', 'script', 'read'] as const).filter((m) => m !== st.mode));
  if (target === 'board') {
    await ensureBoardMode(page, st);
    st.stats.modeBoard += 1;
    return 'mode -> Pages';
  }
  if (target === 'script') {
    await ensureBoardMode(page, st);
    await ensureInspectorVisible(page);
    await page.getByTestId('studio-full-script').click();
    await expect(page.getByTestId('storyboard-board')).toHaveCount(0);
    await expect(ui(page).editor).toBeVisible();
    st.mode = 'script';
    st.stats.modeScript += 1;
    return 'mode -> Script';
  }
  if (st.mode === 'read') await ensureBoardMode(page, st);
  await page.getByTestId('storyboard-mode-read').click();
  await expect(page.getByTestId('storyboard-read')).toBeVisible();
  const nextBtn = page.getByTestId('read-next');
  if (await nextBtn.isEnabled()) await nextBtn.click();
  const prevBtn = page.getByTestId('read-prev');
  if (rng() < 0.5 && (await prevBtn.isEnabled())) await prevBtn.click();
  await page.keyboard.press('Escape');
  await expect(page.getByTestId('storyboard-read')).toHaveCount(0);
  st.mode = (await page.getByTestId('storyboard-board').isVisible()) ? 'board' : 'script';
  st.stats.modePreview += 1;
  return 'mode -> Preview + Esc';
}

async function selectNonBlankCard(page: Page, rng: () => number): Promise<number> {
  const cards = page.locator('[data-testid^="storyboard-card-"]:not(.is-blank)');
  const count = await cards.count();
  const chosen = cards.nth(Math.floor(rng() * count));
  const testid = (await chosen.getAttribute('data-testid')) ?? 'storyboard-card-0';
  await chosen.click();
  return Number.parseInt(testid.replace('storyboard-card-', ''), 10) || 0;
}

async function runPageOps(page: Page, rng: () => number, st: DesktopState, step: number): Promise<string> {
  await ensureBoardMode(page, st);
  const straddleFix = page.getByTestId('straddle-fix-blank');
  if (await straddleFix.isVisible()) {
    await straddleFix.click();
    await expect(page.getByTestId('storyboard-straddle-banner')).toHaveCount(0);
    st.stats.pageOps += 1;
    return 'page-op fix-straddle';
  }
  const cards = page.locator('[data-testid^="storyboard-card-"]');
  const count = await cards.count();
  const op = pick(rng, ['add', 'select-label', 'reorder', 'merge-split', 'reveal', 'delete'] as const);
  if (op === 'add' || count < 3) {
    await page.getByTestId('storyboard-add-page-ghost').click();
    await expect(cards).toHaveCount(count + 1);
    st.stats.pageOps += 1;
    return `page-op add (${count} -> ${count + 1})`;
  }
  const chosen = await selectNonBlankCard(page, rng);
  if (op === 'select-label') {
    await ensureInspectorVisible(page);
    const label = page.getByTestId('inspector-page-label');
    await label.fill(`Beat ${step}`);
    await label.blur();
    await expect.poll(() => mock.body(page, 'Chapter 1')).toContain(`Beat ${step}`);
    await closeNarrowInspectorIfOpen(page);
    st.stats.pageOps += 1;
    return `page-op label card=${chosen} "Beat ${step}"`;
  }
  if (op === 'reorder') {
    const dir = chosen > 0 && (chosen === count - 1 || rng() < 0.5) ? 'inspector-move-up' : 'inspector-move-down';
    const moved = await openInspectorMenuItem(page, dir);
    await closeNarrowInspectorIfOpen(page);
    st.stats.pageOps += 1;
    return `page-op ${dir} card=${chosen} moved=${moved}`;
  }
  if (op === 'merge-split') {
    const merged = await openInspectorMenuItem(page, 'inspector-merge-spread');
    if (merged) {
      await frames(page, 2);
      const split = await openInspectorMenuItem(page, 'inspector-split-spread');
      await closeNarrowInspectorIfOpen(page);
      st.stats.pageOps += 1;
      return `page-op merge+split card=${chosen} split=${split}`;
    }
    const split = await openInspectorMenuItem(page, 'inspector-split-spread');
    await closeNarrowInspectorIfOpen(page);
    st.stats.pageOps += 1;
    return `page-op split card=${chosen} split=${split}`;
  }
  if (op === 'reveal') {
    await ensureInspectorVisible(page);
    const toggle = page.getByTestId('inspector-reveal-toggle');
    if (await toggle.isVisible()) await toggle.click();
    await closeNarrowInspectorIfOpen(page);
    st.stats.pageOps += 1;
    return `page-op reveal card=${chosen}`;
  }
  if (count >= 5) {
    const deleted = await openInspectorMenuItem(page, 'inspector-delete-page');
    if (deleted) st.lastPanelOracle = null;
    await closeNarrowInspectorIfOpen(page);
    st.stats.pageOps += 1;
    return `page-op delete card=${chosen} deleted=${deleted}`;
  }
  await page.getByTestId('storyboard-add-page-ghost').click();
  st.stats.pageOps += 1;
  return `page-op add-fallback (${count} -> ${count + 1})`;
}

async function runPanelEdit(page: Page, rng: () => number, st: DesktopState, step: number): Promise<string> {
  await ensureBoardMode(page, st);
  await ensureInspectorVisible(page);
  const ta = page.getByTestId('panel-textarea-0');
  if (!(await ta.isVisible())) {
    const cards = page.locator('[data-testid^="storyboard-card-"]');
    const count = await cards.count();
    for (let i = 0; i < count; i++) {
      await closeNarrowInspectorIfOpen(page);
      await page.getByTestId(`storyboard-card-${i}`).click();
      await ensureInspectorVisible(page);
      if (await ta.isVisible()) break;
    }
  }
  if (!(await ta.isVisible())) {
    await page.getByTestId('inspector-add-panel').click();
  }
  const speaker = pick(rng, DIALOGUE_SPEAKERS);
  const word = pick(rng, WORDS);
  const line = `${speaker}: Beat ${step} ${word}.`;
  await ta.click();
  await ta.fill(line);
  await ta.blur();
  await expect.poll(() => mock.body(page, 'Chapter 1')).toContain(line);

  if (rng() < 0.45) {
    await ta.click();
    const temp = `${line}\nSFX: TEMP${step}`;
    await ta.fill(temp);
    await ta.blur();
    await expect.poll(() => mock.body(page, 'Chapter 1')).toContain(`TEMP${step}`);
    await ta.click();
    await page.keyboard.press('ControlOrMeta+z');
    await expect(ta).toHaveValue(line);
    await page.keyboard.press(process.platform === 'darwin' ? 'Meta+Shift+Z' : 'Control+y');
    await expect(ta).toHaveValue(temp);
    await page.keyboard.press('ControlOrMeta+z');
    await expect(ta).toHaveValue(line);
    await ta.blur();
    st.stats.panelUndoRedo += 1;
  }

  if (rng() < 0.35) {
    const before = await page.locator('[data-testid^="panel-card-"]').count();
    await page.getByTestId('inspector-add-panel').click();
    await expect(page.locator('[data-testid^="panel-card-"]')).toHaveCount(before + 1);
    const added = page.getByTestId(`panel-textarea-${before}`);
    await added.fill(`SFX: SNAP${step}`);
    await added.blur();
    await page.getByTestId(`panel-delete-${before}`).click();
    await expect(page.locator('[data-testid^="panel-card-"]')).toHaveCount(before);
    const undoBtn = page.getByTestId('toast-action').last();
    if (await undoBtn.isVisible()) {
      await undoBtn.click();
      await expect(page.locator('[data-testid^="panel-card-"]')).toHaveCount(before + 1);
    }
  }

  st.lastPanelOracle = line;
  await closeNarrowInspectorIfOpen(page);
  st.stats.panelEdits += 1;
  return `panel-edit "${line}"`;
}

async function runSketchSession(page: Page, rng: () => number, st: DesktopState, step: number): Promise<string> {
  await ensureBoardMode(page, st);
  await ensureInspectorVisible(page);
  const sketchBtn = page.getByTestId('inspector-sketch-btn');
  if (!(await sketchBtn.isVisible())) {
    await closeNarrowInspectorIfOpen(page);
    await page.locator('[data-testid^="storyboard-card-"]:not(.is-blank)').first().click();
    await ensureInspectorVisible(page);
  }
  await sketchBtn.click();
  const promptTrace = page.getByTestId('sketch-trace-underlay');
  if (await promptTrace.isVisible()) await promptTrace.click();
  await expect(page.getByTestId('sketch-sheet')).toBeVisible();
  const aspect = await readPaperAspectParity(page);
  expect(aspect.diff).toBeLessThan(0.03);

  await page.keyboard.press('p');
  await page.keyboard.press(pick(rng, ['1', '2', '3', '4'] as const));
  const y0 = 180 + Math.floor(rng() * 500);
  await drawViewBoxStroke(page, [{ vx: 160, vy: y0, pressure: 0.4 }, { vx: 620, vy: y0 + 60, pressure: 0.8 }], {
    pointerType: 'pen',
    pointerId: 10 + (step % 50),
  });
  await page.keyboard.press('l');
  await page.keyboard.press('b');
  await drawViewBoxStroke(page, [{ vx: 130, vy: 130 }, { vx: 870, vy: 760 }]);
  await page.keyboard.press('k');
  await drawViewBoxStroke(page, [{ vx: 90, vy: 280 }, { vx: 910, vy: 520 }]);
  await page.keyboard.press('l');

  if (rng() < 0.65) {
    const toggle = page.getByTestId('sketch-script-toggle');
    await toggle.click();
    const drawer = page.getByTestId('sketch-script-panel');
    await expect(drawer).toBeVisible();
    const drawerTa = drawer.getByTestId('panel-textarea-0');
    if (await drawerTa.isVisible()) {
      const note = `REN: Sketch drawer ${step}.`;
      await drawerTa.fill(note);
      await drawerTa.blur();
      st.lastPanelOracle = note;
    }
    await toggle.click();
    await expect(drawer).toHaveCount(0);
  }

  await page.keyboard.press('Escape');
  await expect(page.getByTestId('sketch-sheet')).toHaveCount(0);
  await closeNarrowInspectorIfOpen(page);
  const paths = await findSketchRelPaths(page, 'Chapter 1');
  expect(paths.length).toBeGreaterThan(0);
  const anySaved = await readMockSketch(page, paths[paths.length - 1]!);
  expect(anySaved).not.toBeNull();
  expect(anySaved!.strokes.length).toBeGreaterThan(0);
  st.stats.sketchSessions += 1;
  return `sketch stroke+box+knife+drawer paths=${paths.length}`;
}

async function runDrawingExport(page: Page, rng: () => number, st: DesktopState, step: number): Promise<string> {
  await ensureBoardMode(page, st);
  await page.getByTestId('storyboard-export-btn').click();
  await page.getByTestId('storyboard-export-drawing-btn').click();
  const dlg = page.getByTestId('drawing-export-dialog');
  await expect(dlg).toBeVisible();

  const wantPng = rng() < 0.5;
  await page.getByTestId(wantPng ? 'drawing-export-format-png' : 'drawing-export-format-psd').click();
  const wantPage = rng() < 0.45;
  await page.getByTestId(wantPage ? 'drawing-export-scope-page' : 'drawing-export-scope-chapter').click();
  await page.getByTestId('drawing-export-blue-pencil').click();

  await page.getByTestId('drawing-export-more-toggle').click();
  await page.getByTestId('drawing-export-guides').click();
  await page.getByTestId(rng() < 0.5 ? 'drawing-export-bg-white' : 'drawing-export-bg-clear').click();
  await page.getByTestId(rng() < 0.5 ? 'drawing-export-size-print' : 'drawing-export-size-screen').click();

  const confirm = page.getByTestId('drawing-export-confirm');
  if ((await confirm.isEnabled()) && rng() < 0.7) {
    const ext = wantPng ? 'png' : 'psd';
    await mock.dialog(page, wantPage ? `/tmp/monkey-draw-${step}.${ext}` : `/tmp/monkey-draw-dir-${step}`);
    await confirm.click();
    await expect(dlg).toHaveCount(0);
    st.stats.drawingExports += 1;
    return `drawing-export ${wantPng ? 'png' : 'psd'} scope=${wantPage ? 'page' : 'chapter'} confirmed`;
  }
  await page.keyboard.press('Escape');
  await expect(dlg).toHaveCount(0);
  st.stats.drawingExports += 1;
  return `drawing-export ${wantPng ? 'png' : 'psd'} scope=${wantPage ? 'page' : 'chapter'} esc`;
}

async function runChapterSheet(page: Page, rng: () => number, st: DesktopState, step: number): Promise<string> {
  if (st.mode === 'read') await ensureBoardMode(page, st);
  await page.getByTestId('storyboard-export-btn').click();
  await page.getByTestId('storyboard-sheet-btn').click();
  const dlg = page.getByTestId('chapter-sheet-dialog');
  await expect(dlg).toBeVisible();

  await page.getByTestId('sheet-mode-lettering').click();
  await page.getByTestId('sheet-mode-balloons').click();
  const sfx = page.getByTestId('sheet-include-sfx');
  await expect(sfx).toBeVisible();
  if (rng() < 0.5) await sfx.check();
  else await sfx.uncheck();

  const showText = page.getByTestId('sheet-show-text');
  await showText.click();
  const rawBox = page.getByTestId('sheet-raw-text');
  if (await rawBox.isVisible()) {
    const rawVal = await rawBox.inputValue();
    expect(rawVal).not.toContain('![rough]');
    expect(rawVal).not.toContain('<!--');
  }

  await page.getByTestId('sheet-mode-full').click();
  if (rng() < 0.5) {
    await mock.dialog(page, `/tmp/monkey-sheet-${step}`);
    await page.getByTestId('sheet-save-txt').click();
  }
  await showText.click();
  await page.keyboard.press('Escape');
  await expect(dlg).toHaveCount(0);
  st.stats.chapterSheets += 1;
  return 'chapter-sheet lettering+balloons+full+sfx+raw';
}

async function verifyReloadOracle(page: Page, st: DesktopState): Promise<void> {
  await ensureBoardMode(page, st);
  await page.keyboard.press('Control+s');
  await expect(ui(page).saveState).toHaveAttribute('data-state', 'saved', { timeout: 10_000 });
  const beforeBody = (await mock.body(page, 'Chapter 1')) ?? '';
  expect(beforeBody).toContain('## Page');
  if (st.lastPanelOracle) {
    expect(beforeBody, 'latest panel oracle line missing before reload').toContain(st.lastPanelOracle);
  }
  const beforeSketches = await findSketchRelPaths(page, 'Chapter 1');

  await page.reload();
  await expect(ui(page).tree).toBeVisible({ timeout: 15_000 });
  await settled(page);
  await ui(page).node('Chapter 1').click();
  await expect(page.getByTestId('storyboard-bar')).toBeVisible({ timeout: 10_000 });
  const afterBody = (await mock.body(page, 'Chapter 1')) ?? '';
  expect(afterBody, 'comic chapter body diverged across reload').toBe(beforeBody);
  if (st.lastPanelOracle) {
    expect(afterBody, 'latest panel oracle line lost across reload').toContain(st.lastPanelOracle);
  }
  for (const rel of beforeSketches) {
    const restored = await readMockSketch(page, rel);
    expect(restored, `saved sketch missing after reload: ${rel}`).not.toBeNull();
  }
  st.mode = (await page.getByTestId('storyboard-board').isVisible()) ? 'board' : 'script';
  st.stats.reloads += 1;
}

function pickNextDesktopAction(rng: () => number, st: DesktopState, step: number, steps: number): DesktopAction {
  const remaining = steps - step;
  if (remaining <= 6) {
    if (st.stats.sketchSessions === 0) return 'sketch';
    if (st.stats.drawingExports === 0) return 'drawing-export';
    if (st.stats.chapterSheets === 0) return 'chapter-sheet';
    if (st.stats.panelEdits === 0) return 'panel-edit';
    if (st.stats.modePreview === 0 || st.stats.modeScript === 0) return 'mode';
    if (st.stats.pageOps === 0) return 'page-ops';
  }
  return pickWeighted(rng, ACTION_WEIGHTS);
}

export async function runDesktopStoryboardMonkey(
  page: Page,
  guard: GuardHandle,
  seed: number,
  steps: number,
): Promise<{ report: string; summary: string }> {
  const rng = createRng(seed);
  const st: DesktopState = {
    mode: 'board',
    theme: 'utsuwa-dark',
    locale: 'en',
    viewport: DESKTOP_VIEWPORTS[0],
    lastStep: 'bootstrap',
    lastPanelOracle: null,
    replayLog: [],
    stats: {
      modeBoard: 0, modeScript: 0, modePreview: 0, pageOps: 0, panelEdits: 0, panelUndoRedo: 0,
      sketchSessions: 0, drawingExports: 0, chapterSheets: 0, themes: 0, locales: 0, resizes: 0, reloads: 0,
    },
  };

  const record = (idx: number, detail: string) => {
    st.lastStep = `#${idx} ${detail}`;
    st.replayLog.push(st.lastStep);
  };

  try {
    await createComicProject(page, 'Chaos Manga');
    await expect(ui(page).write).toBeVisible();
    await ui(page).node('Chapter 1').click();
    await expect(page.getByTestId('storyboard-board')).toBeVisible();
    record(0, `open comic project viewport=${st.viewport.label}`);
    await assertBaseInvariants(page, guard, st.lastStep, { context: `mode=${st.mode} vp=${st.viewport.label}` });

    for (let step = 1; step <= steps; step++) {
      const action = pickNextDesktopAction(rng, st, step, steps);
      let detail = '';
      if (action === 'mode') detail = await runModeSwitch(page, rng, st);
      else if (action === 'page-ops') detail = await runPageOps(page, rng, st, step);
      else if (action === 'panel-edit') detail = await runPanelEdit(page, rng, st, step);
      else if (action === 'sketch') detail = await runSketchSession(page, rng, st, step);
      else if (action === 'drawing-export') detail = await runDrawingExport(page, rng, st, step);
      else if (action === 'chapter-sheet') detail = await runChapterSheet(page, rng, st, step);
      else if (action === 'theme') {
        const next = pick(rng, THEMES.filter((t) => t.id !== st.theme));
        await switchDesktopTheme(page, next);
        st.theme = next.id;
        st.stats.themes += 1;
        detail = `theme -> ${next.id}`;
      } else if (action === 'locale') {
        const next: 'en' | 'id' = st.locale === 'en' ? 'id' : 'en';
        await switchDesktopLocale(page, next);
        st.locale = next;
        st.stats.locales += 1;
        detail = `locale -> ${next}`;
      } else {
        const next = pick(rng, DESKTOP_VIEWPORTS.filter((v) => v.label !== st.viewport.label));
        await page.setViewportSize({ width: next.width, height: next.height });
        st.viewport = next;
        st.stats.resizes += 1;
        detail = `resize -> ${next.label}`;
      }
      record(step, detail);
      await assertBaseInvariants(page, guard, st.lastStep, {
        context: `mode=${st.mode} vp=${st.viewport.label} locale=${st.locale}`,
      });

      if (step % 25 === 0 && step < steps) {
        await verifyReloadOracle(page, st);
        record(step, 'reload-oracle ok');
        await assertBaseInvariants(page, guard, st.lastStep, { context: `reload vp=${st.viewport.label}` });
      }
    }

    await verifyReloadOracle(page, st);
    record(steps + 1, 'final-reload-oracle ok');
    await assertBaseInvariants(page, guard, st.lastStep, { context: `final vp=${st.viewport.label}` });

    expect(st.stats.panelEdits).toBeGreaterThan(0);
    expect(st.stats.sketchSessions).toBeGreaterThan(0);
    expect(st.stats.drawingExports).toBeGreaterThan(0);
    expect(st.stats.chapterSheets).toBeGreaterThan(0);
    expect(st.stats.reloads).toBeGreaterThan(0);

    const report = formatMonkeyReport('desktop-storyboard', seed, steps, st.stats, st.replayLog);
    const summary = report.split('\n').slice(0, 4).join(' | ');
    return { report, summary };
  } catch (error) {
    const report = formatMonkeyReport('desktop-storyboard', seed, steps, st.stats, st.replayLog);
    const msg = error instanceof Error ? error.message : String(error);
    throw new Error(`Desktop Storyboard monkey failed at ${st.lastStep}: ${msg}\n\n${report}`);
  }
}
