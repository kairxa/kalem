import type { Page } from '@playwright/test';

import { expect } from '../fixtures';
import { mock } from '../helpers/ipc';
import { frames, openSample, openScene, ui } from '../helpers/ui';
import {
  assertBaseInvariants,
  createRng,
  DESKTOP_VIEWPORTS,
  formatMonkeyReport,
  type GuardHandle,
  pick,
  pickWeighted,
  switchDesktopLocale,
  switchDesktopTheme,
  THEMES,
} from './monkey-core';

type DesktopAction =
  | 'keepBeside'
  | 'lensesAndFocus'
  | 'sceneFind'
  | 'onlineHistory'
  | 'webCopy'
  | 'docxReview'
  | 'bookStudio'
  | 'cuttings'
  | 'splitModal'
  | 'chapterFlowReadAloud'
  | 'furigana'
  | 'seriesAndCodex'
  | 'viewport'
  | 'theme'
  | 'locale';

const WEIGHTS: readonly { kind: DesktopAction; weight: number }[] = [
  { kind: 'keepBeside', weight: 10 },
  { kind: 'lensesAndFocus', weight: 10 },
  { kind: 'sceneFind', weight: 8 },
  { kind: 'onlineHistory', weight: 8 },
  { kind: 'webCopy', weight: 8 },
  { kind: 'docxReview', weight: 7 },
  { kind: 'bookStudio', weight: 8 },
  { kind: 'cuttings', weight: 9 },
  { kind: 'splitModal', weight: 7 },
  { kind: 'chapterFlowReadAloud', weight: 8 },
  { kind: 'furigana', weight: 10 },
  { kind: 'seriesAndCodex', weight: 8 },
  { kind: 'viewport', weight: 6 },
  { kind: 'theme', weight: 5 },
  { kind: 'locale', weight: 4 },
];

const RUBY_PAIRS: readonly (readonly [string, string])[] = [
  ['漢字', 'かんじ'],
  ['東京', 'とうきょう'],
  ['灯台', 'とうだい'],
  ['銀河', 'ぎんが'],
];

interface DesktopState {
  viewport: { label: string; width: number; height: number };
  theme: string;
  locale: 'en' | 'id';
  seriesCreated: boolean;
  docxApplied: boolean;
  stats: Record<string, number>;
  replay: string[];
}

interface MockSpeechState {
  spoken: { text: string; onend: (() => void) | null }[];
  cancels: number;
}

type SpeechWindow = Window & { __kalemMockSpeech?: MockSpeechState };

async function seedOnlineHistory(page: Page): Promise<void> {
  await mock.syncPush(page, 'synced', {
    book: {
      history_inventory: { freshness: 'complete', confirmed: true, bytes: 3160 },
      history_publication: { enabled: true },
    },
  });
}

async function installMockSpeech(page: Page): Promise<void> {
  await page.addInitScript(() => {
    const fakeVoice = {
      voiceURI: 'local-en-1',
      name: 'Offline English',
      lang: 'en-US',
      localService: true,
      default: true,
    };
    const state: MockSpeechState = { spoken: [], cancels: 0 };
    (window as SpeechWindow).__kalemMockSpeech = state;
    Object.defineProperty(window, 'speechSynthesis', {
      value: {
        getVoices: () => [fakeVoice],
        speak: (u: { text: string; onend: (() => void) | null }) => {
          state.spoken.push(u);
        },
        cancel: () => {
          state.cancels += 1;
        },
        addEventListener: () => {},
        removeEventListener: () => {},
      },
      configurable: true,
    });
    Object.defineProperty(window, 'SpeechSynthesisUtterance', {
      value: class {
        text: string;
        voice: unknown = null;
        lang = '';
        rate = 1;
        onend: (() => void) | null = null;
        onerror: ((ev: { error: string }) => void) | null = null;
        constructor(t: string) {
          this.text = t;
        }
      },
      configurable: true,
    });
  });
}

async function ensureWriteScene(page: Page): Promise<void> {
  const u = ui(page);
  if (!(await u.editor.isVisible().catch(() => false))) {
    await page.getByTestId('spine-write').click();
    await frames(page, 2);
    if (!(await u.editor.isVisible().catch(() => false))) {
      await openScene(page, 'Platform at Dusk');
    }
  }
}

async function assertV020DesktopHealth(page: Page, label: string, requireChipClearance = false): Promise<void> {
  const report = await page.evaluate((mustCheckPill) => {
    const orphanRt = document.querySelectorAll('rt.cm-ruby-rt').length - document.querySelectorAll('ruby.cm-ruby > rt.cm-ruby-rt').length;
    const chip = document.querySelector<HTMLElement>('[data-testid="active-lens-chip"]');
    const rev = document.querySelector<HTMLElement>('[data-testid="revision-pill"]');
    const margin = document.querySelector<HTMLElement>('[data-testid="margin"]');
    let chipOverlap = false;
    let missingPill = false;
    if (mustCheckPill && margin && margin.checkVisibility()) {
      if (!rev || !rev.checkVisibility()) missingPill = true;
    }
    if (chip && rev && chip.checkVisibility() && rev.checkVisibility()) {
      const a = chip.getBoundingClientRect();
      const b = rev.getBoundingClientRect();
      chipOverlap = a.left < b.right && a.right > b.left && a.top < b.bottom && a.bottom > b.top;
    }
    const kb = document.querySelector<HTMLElement>('[data-testid="keep-beside-pane"]');
    const write = document.querySelector<HTMLElement>('[data-testid="write-view"]');
    let kbOverlap = false;
    if (kb && write && kb.checkVisibility() && write.checkVisibility()) {
      const wRect = write.getBoundingClientRect();
      const kRect = kb.getBoundingClientRect();
      kbOverlap = wRect.x + wRect.width > kRect.x + 2;
    }
    return { orphanRt, chipOverlap, missingPill, kbOverlap };
  }, requireChipClearance);
  if (report.orphanRt !== 0) {
    throw new Error(`Orphaned ruby <rt> elements (${report.orphanRt}) after ${label}`);
  }
  if (report.missingPill) {
    throw new Error(`Expected visible revision-pill when checking active-lens-chip clearance after ${label}`);
  }
  if (report.chipOverlap) {
    throw new Error(`Active lens chip overlapped Margin revision-pill after ${label}`);
  }
  if (report.kbOverlap) {
    throw new Error(`Keep Beside pane overlapped Write pane after ${label}`);
  }
}

async function stepKeepBeside(page: Page, st: DesktopState, rng: () => number): Promise<string> {
  await ensureWriteScene(page);
  const u = ui(page);
  const pane = page.getByTestId('keep-beside-pane');
  if (await pane.isVisible().catch(() => false)) {
    const swapBtn = page.getByTestId('keep-beside-swap');
    if (rng() < 0.45 && (await swapBtn.isEnabled().catch(() => false))) {
      const before = await page.getByTestId('keep-beside-title').textContent();
      await swapBtn.click();
      await expect(page.getByTestId('keep-beside-title')).not.toHaveText(before ?? '');
      return 'keepBeside(swap)';
    }
    await page.getByTestId('keep-beside-close').click();
    await expect(pane).toBeHidden();
    return 'keepBeside(close)';
  }
  const target = 'Toko Alat Tulis Kisaragi';
  await u.node(target).hover();
  await u.node(target).locator('..').locator('button[aria-haspopup="menu"]').click();
  await page.getByTestId('binder-keep-beside').click();
  await frames(page, 2);
  if (st.viewport.width >= 1024) {
    await expect(pane).toBeVisible();
    return 'keepBeside(open)';
  }
  return 'keepBeside(narrow-guard)';
}

async function stepLensesAndFocus(page: Page, rng: () => number): Promise<string> {
  await ensureWriteScene(page);
  const u = ui(page);
  await page.keyboard.press('Control+.');
  await expect(u.app).toHaveAttribute('data-focus', 'true');
  await page.getByTestId('focus-lens-btn').click();
  const pop = page.getByTestId('lens-popover');
  await expect(pop).toBeVisible();
  const mode = pick(rng, ['dialogue', 'repeats', 'words'] as const);
  await page.getByTestId(`lens-opt-${mode}`).click();
  if (mode === 'dialogue') {
    await page.getByTestId('lens-dialogue-flip').click();
  } else if (mode === 'words') {
    await page.getByTestId('lens-word-input').fill('rain');
    await page.getByTestId('lens-word-add').click();
  }
  await page.keyboard.press('Escape');
  await expect(pop).toBeHidden();
  await expect(u.app).toHaveAttribute('data-focus', 'true');
  await page.keyboard.press('Control+.');
  await expect(u.app).toHaveAttribute('data-focus', 'false');
  await expect(page.getByTestId('active-lens-chip')).toBeVisible();
  await assertV020DesktopHealth(page, `lens-chip-${mode}`, true);
  await page.getByTestId('active-lens-chip').locator('button').last().click();
  await expect(page.getByTestId('active-lens-chip')).toBeHidden();
  return `lensesAndFocus(${mode})`;
}

async function stepSceneFind(page: Page): Promise<string> {
  await ensureWriteScene(page);
  await page.keyboard.press('Control+f');
  const bar = page.getByTestId('scene-find-bar');
  await expect(bar).toBeVisible();
  const input = bar.locator('input').first();
  await input.fill('rain');
  await frames(page, 2);
  await page.keyboard.press('Escape');
  await expect(bar).toBeHidden();
  await page.keyboard.press('ArrowRight');
  return 'sceneFind(query+esc)';
}

async function stepOnlineHistory(page: Page): Promise<string> {
  await page.getByTestId('spine-history').click();
  await expect(page.getByTestId('history-view')).toBeVisible();
  await page.getByTestId('history-tab-online').click();
  const tab = page.getByTestId('online-history-tab');
  await expect(tab).toBeVisible();
  const rows = page.getByTestId('online-version-row');
  await expect(rows.first()).toBeVisible();
  await rows.first().click();
  await expect(page.getByTestId('online-history-files')).toBeVisible();
  const toggle = page.getByTestId('online-history-other-toggle');
  await expect(toggle).toBeVisible();
  if ((await toggle.getAttribute('aria-expanded')) !== 'true') {
    await toggle.click();
  }
  const codexFile = page.locator('[data-archive-path="codex/nadia.md"]');
  await expect(codexFile).toBeVisible();
  await codexFile.click();
  await expect(page.getByTestId('online-history-readonly-note')).toBeVisible();
  await page.getByTestId('spine-write').click();
  await frames(page, 2);
  return 'onlineHistory(browse+diff)';
}

async function stepWebCopy(page: Page, rng: () => number): Promise<string> {
  await ensureWriteScene(page);
  await page.getByTestId('project-menu-open').click();
  await page.getByTestId('project-web-copy').click();
  const modal = page.getByTestId('web-copy-modal');
  await expect(modal).toBeVisible();
  const mode = pick(rng, ['rich', 'html', 'md'] as const);
  await page.getByTestId(`web-copy-mode-${mode}`).click();
  await expect(page.getByTestId('web-copy-primary')).toBeEnabled();
  const preview = page.getByTestId('web-copy-preview');
  if (mode === 'html') {
    await expect(preview).toContainText('<p>');
  } else {
    await expect(preview).not.toContainText('<p>');
    await expect(preview).not.toBeEmpty();
  }
  await page.getByTestId('web-copy-close').click();
  await expect(modal).toBeHidden();
  return `webCopy(${mode})`;
}

async function stepDocxReview(page: Page, st: DesktopState): Promise<string> {
  await ensureWriteScene(page);
  await page.getByTestId('project-menu-open').click();
  await page.getByTestId('project-docx-review').click();
  const sheet = page.getByTestId('docx-review-sheet');
  await expect(sheet).toBeVisible();
  await mock.dialog(page, '/mock/sources/Edited.docx');
  await page.getByTestId('docx-review-pick').click();
  await expect(page.getByTestId('docx-review-scene')).toHaveCount(1);
  if (!st.docxApplied) {
    await page.getByTestId('docx-review-apply').click();
    await expect(page.getByTestId('docx-review-result')).toBeVisible();
    await page.getByTestId('docx-review-done').click();
    st.docxApplied = true;
    await expect(sheet).toBeHidden();
    return 'docxReview(apply)';
  }
  await page.keyboard.press('Escape');
  await expect(sheet).toBeHidden();
  return 'docxReview(preview+esc)';
}

async function assertStudioBounds(page: Page, expectedSide: 'left' | 'right', label: string): Promise<{ w: number; h: number }> {
  await expect.poll(async () => {
    return page.evaluate((side) => {
      const stage = document.querySelector<HTMLElement>('[data-testid="book-studio-stage"]');
      const done = document.querySelector<HTMLElement>('[data-testid="book-studio-done"]');
      const target = document.querySelector<HTMLCanvasElement>(`[data-testid="book-studio-canvas-${side}"]`);
      if (
        !stage ||
        !done ||
        !target ||
        !target.style.width ||
        !target.style.height ||
        target.width <= 0 ||
        target.height <= 0 ||
        !target.checkVisibility()
      ) {
        return 'waiting';
      }
      const sr = stage.getBoundingClientRect();
      const dr = done.getBoundingClientRect();
      const cr = target.getBoundingClientRect();
      if (cr.width <= 0 || cr.height <= 0) return 'zero-rect';
      const inside =
        cr.top >= sr.top - 2 &&
        cr.left >= sr.left - 2 &&
        cr.bottom <= sr.bottom + 2 &&
        cr.right <= sr.right + 2 &&
        cr.bottom <= dr.top + 1;
      return inside ? 'ok' : `overflow(c:${Math.round(cr.top)},${Math.round(cr.bottom)} s:${Math.round(sr.top)},${Math.round(sr.bottom)})`;
    }, expectedSide);
  }, { message: `BookStudioModal bounds check failed (${label})` }).toBe('ok');
  return page.evaluate((side) => {
    const target = document.querySelector<HTMLCanvasElement>(`[data-testid="book-studio-canvas-${side}"]`)!;
    const r = target.getBoundingClientRect();
    return { w: Math.round(r.width), h: Math.round(r.height) };
  }, expectedSide);
}

async function stepBookStudio(page: Page, st: DesktopState): Promise<string> {
  await ensureWriteScene(page);
  await page.getByTestId('compile-open').click();
  await expect(page.getByTestId('compile-sheet')).toBeVisible();
  await page.locator('[data-testid="compile-format"] input[data-format="pdf"]').check();
  await page.getByTestId('compile-book-studio-open').click();
  const modal = page.getByTestId('book-studio-modal');
  await expect(modal).toBeVisible();

  await page.getByTestId('book-studio-spread').click();
  await assertStudioBounds(page, 'right', 'spread');

  await page.getByTestId('book-studio-single').click();
  const beforeResize = await assertStudioBounds(page, 'left', 'single');

  const targetH = st.viewport.height > 720 ? 600 : 860;
  await page.setViewportSize({ width: 1024, height: targetH });
  await expect.poll(async () => {
    const cur = await assertStudioBounds(page, 'left', `single-resized-1024x${targetH}`);
    return cur.h !== beforeResize.h || cur.w !== beforeResize.w;
  }, { message: 'BookStudioModal canvas did not refit on viewport resize' }).toBe(true);
  await page.setViewportSize({ width: st.viewport.width, height: st.viewport.height });
  await assertStudioBounds(page, 'left', 'single-restored');

  await page.getByTestId('book-studio-done').click();
  await expect(modal).toBeHidden();
  await page.keyboard.press('Escape');
  await expect(page.getByTestId('compile-sheet')).toBeHidden();
  return 'bookStudio(spread+single+resize)';
}

async function stepCuttings(page: Page, st: DesktopState): Promise<string> {
  await ensureWriteScene(page);
  const u = ui(page);
  const drawer = page.getByTestId('cuttings-drawer');
  if (await drawer.isVisible().catch(() => false)) {
    await page.getByTestId('cuttings-tab-scene').click();
    await page.getByTestId('cuttings-tab-all').click();
    await page.getByTestId('cuttings-close').click();
    await expect(drawer).toBeHidden();
    return 'cuttings(close)';
  }
  await u.editor.click();
  await page.keyboard.press('Control+Home');
  await page.keyboard.press('Shift+End');
  await page.getByTestId('format-menu-open').click();
  await page.getByTestId('format-menu-copy-to-cuttings').click();
  await page.keyboard.press('ArrowRight');
  await frames(page, 2);
  await page.getByTestId('project-menu-open').click();
  await page.getByTestId('project-cuttings').click();
  await frames(page, 2);
  if (st.viewport.width >= 1024 || (await drawer.isVisible().catch(() => false))) {
    await expect(drawer).toBeVisible();
    await expect(page.getByTestId('cutting-item').first()).toBeVisible();
    await page.getByTestId('cuttings-close').click();
    await expect(drawer).toBeHidden();
    return st.viewport.width >= 1024 ? 'cuttings(copy+open+close)' : 'cuttings(copy+narrow-open+close)';
  }
  return 'cuttings(copy+narrow-guard)';
}

async function stepSplitModal(page: Page): Promise<string> {
  await ensureWriteScene(page);
  const u = ui(page);
  const splitTitle = 'Monkey Split Half';
  await u.editor.click();
  await page.keyboard.press('Control+Home');
  for (let k = 0; k < 10; k++) await page.keyboard.press('ArrowRight');
  await page.getByTestId('project-menu-open').click();
  await page.getByTestId('project-split-scene').click();
  const modal = page.getByTestId('split-scene-modal');
  await expect(modal).toBeVisible();
  await page.getByTestId('split-scene-title').fill(splitTitle);
  await page.getByTestId('split-scene-confirm').click();
  const errAlert = page.getByTestId('split-scene-error');
  await expect.poll(async () => (await errAlert.isVisible()) || !(await modal.isVisible())).toBe(true);
  if (await errAlert.isVisible()) {
    await page.keyboard.press('Escape');
    await expect(modal).toBeHidden();
    return 'splitModal(refused+esc)';
  }
  await expect(page.getByTestId('binder-node').filter({ hasText: splitTitle })).toBeVisible();
  const splitToast = page.getByTestId('toast').filter({ hasText: /Scene split\.|Adegan dipisahkan\./ }).last();
  const undoBtn = splitToast.getByTestId('toast-action');
  await expect(undoBtn).toBeVisible();
  await undoBtn.click();
  await expect(page.getByTestId('binder-node').filter({ hasText: splitTitle })).toHaveCount(0);
  return 'splitModal(split+undo)';
}

async function stepChapterFlowReadAloud(page: Page): Promise<string> {
  await ensureWriteScene(page);
  const beforeSpoken = await page.evaluate(() => (window as SpeechWindow).__kalemMockSpeech?.spoken.length ?? 0);
  await page.getByTestId('write-chapter-flow-btn').click();
  const flow = page.getByTestId('chapter-flow-view');
  await expect(flow).toBeVisible();
  await page.getByTestId('chapter-flow-read-aloud').click();
  const bar = page.getByTestId('read-aloud-bar');
  await expect(bar).toBeVisible();
  await expect.poll(() =>
    page.evaluate(() => (window as SpeechWindow).__kalemMockSpeech?.spoken.length ?? 0),
  ).toBeGreaterThan(beforeSpoken);
  const firstIdx = await page.evaluate(() => ((window as SpeechWindow).__kalemMockSpeech?.spoken.length ?? 1) - 1);
  await page.getByTestId('read-aloud-next').click();
  await expect.poll(() =>
    page.evaluate(() => (window as SpeechWindow).__kalemMockSpeech?.spoken.length ?? 0),
  ).toBeGreaterThan(firstIdx + 1);
  const countAfterNext = await page.evaluate(() => (window as SpeechWindow).__kalemMockSpeech?.spoken.length ?? 0);
  const barTextAfterNext = await bar.innerText();
  await page.evaluate((idx) => {
    const s = (window as SpeechWindow).__kalemMockSpeech;
    s?.spoken[idx]?.onend?.();
  }, firstIdx);
  await frames(page, 2);
  expect(await page.evaluate(() => (window as SpeechWindow).__kalemMockSpeech?.spoken.length ?? 0)).toBe(countAfterNext);
  expect(await bar.innerText()).toBe(barTextAfterNext);
  const cancelsBeforeStop = await page.evaluate(() => (window as SpeechWindow).__kalemMockSpeech?.cancels ?? 0);
  await page.getByTestId('read-aloud-stop').click();
  await expect(bar).toBeHidden();
  await expect.poll(() =>
    page.evaluate(() => (window as SpeechWindow).__kalemMockSpeech?.cancels ?? 0),
  ).toBeGreaterThan(cancelsBeforeStop);
  const countAfterStop = await page.evaluate(() => (window as SpeechWindow).__kalemMockSpeech?.spoken.length ?? 0);
  await page.evaluate(() => {
    const s = (window as SpeechWindow).__kalemMockSpeech;
    s?.spoken[s.spoken.length - 1]?.onend?.();
  });
  await frames(page, 2);
  expect(await page.evaluate(() => (window as SpeechWindow).__kalemMockSpeech?.spoken.length ?? 0)).toBe(countAfterStop);
  await expect(bar).toBeHidden();
  await page.keyboard.press('Control+2');
  await expect(flow).toBeHidden();
  await page.keyboard.press('Control+1');
  await frames(page, 2);
  return 'chapterFlowReadAloud(play+staleEnd+stop+roomExit)';
}

async function stepFurigana(page: Page, rng: () => number): Promise<string> {
  await ensureWriteScene(page);
  const u = ui(page);
  const existing = u.editor.locator('ruby.cm-ruby rt.cm-ruby-rt');
  const count = await existing.count();
  if (count > 0 && rng() < 0.45) {
    await existing.first().click();
    const pop = page.getByTestId('furigana-popover');
    await expect(pop).toBeVisible();
    if (rng() < 0.5) {
      await page.getByTestId('furigana-remove').click();
      await expect(pop).toBeHidden();
      await expect(existing).toHaveCount(count - 1);
      return 'furigana(remove)';
    }
    const [, reading] = pick(rng, RUBY_PAIRS);
    await page.getByTestId('furigana-reading-input').fill(reading);
    await page.getByTestId('furigana-apply').click();
    await expect(pop).toBeHidden();
    await expect(existing.first()).toHaveText(reading);
    return `furigana(edit:${reading})`;
  }
  await u.editor.click();
  await page.keyboard.press('Control+End');
  await page.keyboard.type(' ');
  await page.getByTestId('format-menu-open').click();
  await page.getByTestId('format-menu-furigana').click();
  const pop = page.getByTestId('furigana-popover');
  await expect(pop).toBeVisible();
  const [base, reading] = pick(rng, RUBY_PAIRS);
  await page.getByTestId('furigana-base-input').fill(base);
  await page.getByTestId('furigana-reading-input').fill(reading);
  await page.getByTestId('furigana-apply').click();
  await expect(pop).toBeHidden();
  await expect(existing).toHaveCount(count + 1);
  return `furigana(insert:${base})`;
}

async function stepSeriesAndCodex(page: Page, st: DesktopState): Promise<string> {
  await ensureWriteScene(page);
  await page.getByTestId('project-menu-open').click();
  await page.getByTestId('project-series').click();
  const modal = page.getByTestId('series-modal');
  await expect(modal).toBeVisible();
  if (!st.seriesCreated) {
    await page.getByTestId('series-create-input').fill('Harbour Cycle');
    await page.getByTestId('series-create-submit').click();
    await expect(page.getByTestId('series-overview-title')).toHaveText('Harbour Cycle');
    await page.getByTestId('series-link-current').click();
    await expect(page.getByTestId('series-book-row')).toHaveCount(1);
    st.seriesCreated = true;
    await seedOnlineHistory(page);
  }
  await page.getByTestId('series-modal-close').click();
  await expect(modal).toBeHidden();

  await page.getByTestId('spine-codex').click();
  await page.getByTestId('codex-tab-series').click();
  await expect(page.getByTestId('series-codex-view')).toBeVisible();
  const row = page.getByTestId('series-codex-row').first();
  await expect(row).toBeVisible();
  await row.click();
  await page.getByTestId('series-sub-timeline').click();
  await expect(page.getByTestId('series-timeline')).toBeVisible();
  await page.getByTestId('spine-write').click();
  await frames(page, 2);
  return 'seriesAndCodex(modal+codex+timeline)';
}

export async function runDesktopV020Monkey(
  page: Page,
  guard: GuardHandle,
  seed: number,
  steps: number,
): Promise<{ report: string; summary: string }> {
  page.setDefaultTimeout(12_000);
  await installMockSpeech(page);
  const rng = createRng(seed);
  const st: DesktopState = {
    viewport: DESKTOP_VIEWPORTS[0]!,
    theme: 'utsuwa-dark',
    locale: 'en',
    seriesCreated: false,
    docxApplied: false,
    stats: {},
    replay: [],
  };

  await page.setViewportSize({ width: st.viewport.width, height: st.viewport.height });
  await openSample(page);
  await seedOnlineHistory(page);
  await openScene(page, 'Platform at Dusk');

  for (let i = 1; i <= steps; i++) {
    const action = pickWeighted(rng, WEIGHTS);
    try {
      let detail = '';
      if (action === 'keepBeside') detail = await stepKeepBeside(page, st, rng);
      else if (action === 'lensesAndFocus') detail = await stepLensesAndFocus(page, rng);
      else if (action === 'sceneFind') detail = await stepSceneFind(page);
      else if (action === 'onlineHistory') detail = await stepOnlineHistory(page);
      else if (action === 'webCopy') detail = await stepWebCopy(page, rng);
      else if (action === 'docxReview') detail = await stepDocxReview(page, st);
      else if (action === 'bookStudio') detail = await stepBookStudio(page, st);
      else if (action === 'cuttings') detail = await stepCuttings(page, st);
      else if (action === 'splitModal') detail = await stepSplitModal(page);
      else if (action === 'chapterFlowReadAloud') detail = await stepChapterFlowReadAloud(page);
      else if (action === 'furigana') detail = await stepFurigana(page, rng);
      else if (action === 'seriesAndCodex') detail = await stepSeriesAndCodex(page, st);
      else if (action === 'viewport') {
        st.viewport = pick(rng, DESKTOP_VIEWPORTS);
        await page.setViewportSize({ width: st.viewport.width, height: st.viewport.height });
        await frames(page, 2);
        detail = `viewport(${st.viewport.label})`;
      } else if (action === 'theme') {
        const target = pick(rng, THEMES);
        await switchDesktopTheme(page, target);
        st.theme = target.id;
        detail = `theme(${target.id})`;
      } else if (action === 'locale') {
        st.locale = st.locale === 'en' ? 'id' : 'en';
        await switchDesktopLocale(page, st.locale);
        detail = `locale(${st.locale})`;
      }

      st.stats[action] = (st.stats[action] ?? 0) + 1;
      const stepLabel = `step ${i}/${steps} [${detail}]`;
      st.replay.push(`${stepLabel} @ ${st.viewport.label} ${st.theme} ${st.locale}`);
      await assertBaseInvariants(page, guard, stepLabel, {
        expectNoOverlays: true,
        context: `${st.viewport.label} ${st.theme} ${st.locale}`,
      });
      await assertV020DesktopHealth(page, stepLabel);
    } catch (error) {
      const msg = error instanceof Error ? error.message : String(error);
      const report = formatMonkeyReport('desktop-v020', seed, i, st.stats, [...st.replay, `FAILED step ${i}/${steps} [${action}] @ ${st.viewport.label} ${st.theme} ${st.locale}`]);
      throw new Error(`${msg}\n\n${report}`);
    }
  }

  const report = formatMonkeyReport('desktop-v020', seed, steps, st.stats, st.replay);
  const summary = `Desktop 0.2.0 monkey passed: seed=${seed} steps=${steps}`;
  return { report, summary };
}
