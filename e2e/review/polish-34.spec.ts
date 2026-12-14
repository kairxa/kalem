import { mkdir } from 'node:fs/promises';
import { join } from 'node:path';
import type { Page } from '@playwright/test';

import { expect, test } from '../fixtures';
import { axe } from '../helpers/axe';
import { addSlot, chooseCandidate, onlyCulture, openFamilyFromRow, panel as familyPanel } from '../helpers/family';
import { MOCK_MD_SOURCE, MOCK_SCRIV_SOURCE } from '../helpers/importOutline';
import { mock } from '../helpers/ipc';
import { openMobileContents, openMobileSample, openMobileView } from '../helpers/mobile';
import {
  gotoWelcome,
  openCompile,
  openCreateEntry,
  openNames,
  openResearch,
  openSample,
  openScene,
  openTemplatePicker,
  selectText,
  settled,
  showResearch,
  starName,
} from '../helpers/ui';
import { reviewOutput } from './shot';

const CLIP_URL = 'https://example.org/obon-lanterns';
const FOLDER = 'Chapter 1: The Last Ferry';

async function capture(page: Page, name: string, opts: { keepMouse?: boolean } = {}) {
  const dir = reviewOutput();
  await mkdir(dir, { recursive: true });
  await page.evaluate(() => document.fonts.ready);
  await settled(page);
  if (!opts.keepMouse) await page.mouse.move(0, 0);
  await page.waitForTimeout(150);
  await page.screenshot({ path: join(dir, `${name}.png`), animations: 'disabled' });
}

async function setupNamesRich(page: Page) {
  const u = await openSample(page);
  await openNames(page);
  await expect(u.names.rows).toHaveCount(20);
  await starName(page, u.names.rows.nth(1));
  await starName(page, u.names.rows.nth(4));
  await u.names.rows.nth(0).getByTestId('name-part-lock').first().click();
  await expect(u.names.rows.nth(0).getByTestId('name-part-lock').first()).toHaveAttribute('aria-pressed', 'true');
  const clashDisplay = (await u.names.rows.nth(6).getAttribute('data-display'))!;
  await mock.externalCodexEdit(
    page,
    `codex/characters/${clashDisplay}.md`,
    `---\nid: clashme1\ntitle: ${clashDisplay}\nkind: character\n---\n`,
  );
  await expect(u.names.rows.nth(6).getByTestId('name-clash')).toBeVisible();
  return { u, clashDisplay };
}

async function addSampleTemplates(page: Page) {
  await page.evaluate(async () => {
    const b = window.__kalemMock!.backend;
    const kai = b.findId('Kai Returns')!;
    const r = (await b.handle('doc_read', { id: kai })) as { hash: string };
    await b.handle('doc_write', {
      id: kai,
      body: '## {{title}}\n\nWritten on {{date}}.\n\n## Beats\n\n## Aftermath\n',
      baseHash: r.hash,
    });
    await b.handle('template_save', { from: kai, title: 'Night scene' });
    await b.handle('template_save', { from: b.findId('Cap Pos')!, title: 'Letter' });
  });
}

async function auditTabletNamesTouch(page: Page) {
  return page.evaluate(() => {
    const view = document.querySelector('[data-testid="names-view"]');
    if (!view) return { tooSmall: [{ label: 'names-view missing', width: 0, height: 0 }], overlaps: [] };
    const selector = [
      '[data-testid="codex-tab-cast"]',
      '[data-testid="names-culture-all"]',
      '[data-testid="names-culture"]',
      '[data-testid="names-gender"] label.opt',
      '[data-testid="names-commonness"] label.opt',
      '[data-testid="names-mix"]',
      '[data-testid="names-shortlist-jump"]',
      '[data-testid="names-generate"]',
      '[data-testid="name-part-lock"]',
      '[data-testid="name-star"]',
      '[data-testid="name-more"]',
      '[data-testid="shortlist-copy"]',
      '[data-testid="shortlist-family"]',
      '[data-testid="shortlist-create-entry"]',
      '[data-testid="shortlist-remove"]',
    ].join(', ');
    const describe = (el: Element) =>
      el.getAttribute('data-testid') || el.getAttribute('aria-label') || el.textContent?.trim() || el.tagName;
    const effectiveRect = (el: Element) => {
      const r = el.getBoundingClientRect();
      const cs = getComputedStyle(el);
      const padLeft = r.left + (parseFloat(cs.borderLeftWidth) || 0);
      const padTop = r.top + (parseFloat(cs.borderTopWidth) || 0);
      const padRight = r.right - (parseFloat(cs.borderRightWidth) || 0);
      const padBottom = r.bottom - (parseFloat(cs.borderBottomWidth) || 0);
      let top = r.top;
      let bottom = r.bottom;
      let left = r.left;
      let right = r.right;
      for (const pseudo of ['::before', '::after'] as const) {
        const ps = getComputedStyle(el, pseudo);
        if (ps.content === 'none' || ps.position !== 'absolute' || ps.pointerEvents === 'none') continue;
        const pTopOff = parseFloat(ps.top);
        const pBottomOff = parseFloat(ps.bottom);
        const pLeftOff = parseFloat(ps.left);
        const pRightOff = parseFloat(ps.right);
        const pW = parseFloat(ps.width);
        const pH = parseFloat(ps.height);
        const pTop = Number.isFinite(pTopOff) ? padTop + pTopOff : padBottom - (Number.isFinite(pBottomOff) ? pBottomOff : 0) - (Number.isFinite(pH) ? pH : 0);
        const pLeft = Number.isFinite(pLeftOff) ? padLeft + pLeftOff : padRight - (Number.isFinite(pRightOff) ? pRightOff : 0) - (Number.isFinite(pW) ? pW : 0);
        const pBottom = Number.isFinite(pH) && pH > 0 ? pTop + pH : padBottom - (Number.isFinite(pBottomOff) ? pBottomOff : 0);
        const pRight = Number.isFinite(pW) && pW > 0 ? pLeft + pW : padRight - (Number.isFinite(pRightOff) ? pRightOff : 0);
        top = Math.min(top, pTop);
        bottom = Math.max(bottom, pBottom);
        left = Math.min(left, pLeft);
        right = Math.max(right, pRight);
      }
      return { left, right, top, bottom, width: right - left, height: bottom - top };
    };
    const items = [...view.querySelectorAll(selector)]
      .filter((el) => {
        const s = getComputedStyle(el);
        return s.display !== 'none' && s.visibility !== 'hidden';
      })
      .map((el) => ({ el, label: describe(el), rect: effectiveRect(el) }))
      .filter((b) => b.rect.width > 0 && b.rect.height > 0);
    const tooSmall: { label: string; width: number; height: number }[] = [];
    for (const b of items) {
      if (b.rect.height < 43.5 || b.rect.width < 43.5) {
        tooSmall.push({
          label: b.label,
          width: Math.round(b.rect.width * 10) / 10,
          height: Math.round(b.rect.height * 10) / 10,
        });
      }
    }
    const overlaps: { a: string; b: string }[] = [];
    for (let i = 0; i < items.length; i++) {
      for (let j = i + 1; j < items.length; j++) {
        const a = items[i].rect;
        const b = items[j].rect;
        const sep = a.right <= b.left + 1 || b.right <= a.left + 1 || a.bottom <= b.top + 1 || b.bottom <= a.top + 1;
        if (!sep) overlaps.push({ a: items[i].label, b: items[j].label });
      }
    }
    return { tooSmall, overlaps };
  });
}

test.describe('Issue #34: Research & Web Clips (Dark)', () => {
  test.use({
    mockConfig: {
      seed: 'research',
      settings: { theme: 'utsuwa-dark', themeDark: 'utsuwa-dark', themeLight: 'utsuwa-dark', hintsSeen: ['bubble'] },
    },
  });

  test('research views: note, image, PDF (+ zoom), unsupported file, web clip note + margin card', async ({ page }) => {
    const u = await openSample(page);
    await showResearch(page);

    await openResearch(page, 'Lantern festival notes');
    await expect(page.getByTestId('crumb-scene')).toHaveText('Lantern festival notes');
    await expect(page.getByTestId('save-state')).toBeVisible();
    await page.addStyleTag({ content: '.cm-cursorLayer { visibility: hidden !important; }' });
    await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
    await capture(page, 'polish-34-research-note-dark');
    expect(await axe(page, '[data-testid="write-view"]'), 'research note dark axe').toEqual([]);

    await openResearch(page, 'Shiomi map');
    await expect(u.research.image).toBeVisible();
    await expect(page.getByTestId('crumb-scene')).toHaveText('Shiomi map');
    await expect(page.getByTestId('save-state')).toHaveCount(0);
    await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
    await capture(page, 'polish-34-research-image-dark');
    expect(await axe(page, '[data-testid="research-view"]'), 'research image dark axe').toEqual([]);

    await openResearch(page, 'Ferry timetable 1989');
    await expect(u.research.page.first()).toHaveAttribute('data-rendered', 'true', { timeout: 10_000 });
    await expect(page.getByTestId('crumb-scene')).toHaveText('Ferry timetable 1989');
    await expect(page.getByTestId('save-state')).toHaveCount(0);
    await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
    await capture(page, 'polish-34-research-pdf-dark');
    expect(await axe(page, '[data-testid="research-view"]'), 'research pdf dark axe').toEqual([]);

    const fitLeft = (await u.research.page.first().boundingBox())!.x;
    await u.research.zoomIn.click();
    await u.research.zoomIn.click();
    await expect(u.research.fit).toHaveAttribute('aria-pressed', 'false');
    await expect(u.research.page.first()).toHaveAttribute('data-rendered', 'true', { timeout: 10_000 });
    const zoomedBox = (await u.research.page.first().boundingBox())!;
    const scrollerBox = (await u.research.pdf.boundingBox())!;
    expect(zoomedBox.x, 'zoomed PDF does not clip on the left').toBeGreaterThanOrEqual(scrollerBox.x);
    expect(Math.abs(zoomedBox.x - fitLeft), 'zoomed PDF stays aligned with header left').toBeLessThanOrEqual(1);
    await capture(page, 'polish-34-research-pdf-zoom');

    await openResearch(page, 'Interview');
    await expect(u.research.other).toBeVisible();
    await expect(page.getByTestId('crumb-scene')).toHaveText('Interview');
    await expect(page.getByTestId('save-state')).toHaveCount(0);
    await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
    await capture(page, 'polish-34-research-other-dark');
    expect(await axe(page, '[data-testid="research-view"]'), 'research unsupported dark axe').toEqual([]);

    await openResearch(page, 'Tōrō nagashi: floating lanterns');
    await expect(u.research.source).toBeVisible();
    await expect(page.getByTestId('crumb-scene')).toHaveText('Tōrō nagashi: floating lanterns');
    await expect(page.getByTestId('save-state')).toBeVisible();
    await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
    await capture(page, 'polish-34-research-clip-dark');
    expect(await axe(page, '[data-testid="write-view"]'), 'research clip dark axe').toEqual([]);
  });

  test('clip sheet: URL form and offline paste fallback with error', async ({ page }) => {
    const u = await openSample(page);
    await openScene(page, 'Lanterns on the Water');
    await page.addStyleTag({ content: '.cm-cursorLayer { visibility: hidden !important; }' });
    await mock.webPage(page, CLIP_URL, { failure: 'offline', detail: 'connect error' });
    await showResearch(page);
    await u.research.add.click();
    await u.research.addClip.click();
    await expect(u.clip.sheet).toBeVisible();
    await u.clip.url.fill(CLIP_URL);
    await capture(page, 'polish-34-clip-sheet-dark');
    expect(await axe(page, '[data-testid="clip-sheet"]'), 'clip sheet dark axe').toEqual([]);

    await u.clip.run.click();
    await expect(u.clip.error).toBeVisible();
    await expect(u.clip.fallback).toBeVisible();
    await u.clip.text.fill('Paper lanterns drift down the harbour mouth on the last evening of Obon.');
    await capture(page, 'polish-34-clip-sheet-fallback-dark');
    expect(await axe(page, '[data-testid="clip-sheet"]'), 'clip sheet fallback dark axe').toEqual([]);
  });
});

test.describe('Issue #34: Names & Family Panel (Dark)', () => {
  test.use({
    mockConfig: {
      seed: 'mockup',
      settings: { theme: 'utsuwa-dark', themeDark: 'utsuwa-dark', themeLight: 'utsuwa-dark', hintsSeen: ['bubble'] },
    },
  });

  test('names view: filters, part locks, clash indicator, shortlist, focus ring, codex handoff, clash ask', async ({ page }) => {
    const { u } = await setupNamesRich(page);
    await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
    await capture(page, 'polish-34-names-dark');
    expect(await axe(page, '[data-testid="names-view"]'), 'names dark axe').toEqual([]);

    await u.names.generate.focus();
    await page.keyboard.press('Tab');
    await page.keyboard.press('Tab');
    await page.keyboard.press('Tab');
    await page.keyboard.press('Tab');
    await capture(page, 'polish-34-names-focus-dark', { keepMouse: true });

    const handoffRow = u.names.rows.nth(2);
    const handoffDisplay = (await handoffRow.getAttribute('data-display'))!;
    await handoffRow.hover();
    await handoffRow.getByTestId('name-create-entry').click();
    await expect(u.toasts.filter({ hasText: handoffDisplay })).toBeVisible();
    await expect(handoffRow.getByTestId('name-clash')).toBeVisible();
    await capture(page, 'polish-34-names-codex-handoff-dark');

    await u.names.rows.nth(6).hover();
    await u.names.rows.nth(6).getByTestId('name-create-entry').click();
    await expect(u.names.rows.nth(6).getByTestId('name-clash-confirm')).toBeVisible();
    await capture(page, 'polish-34-names-clash-ask', { keepMouse: true });
    expect(await axe(page, '[data-testid="names-view"]'), 'names clash ask axe').toEqual([]);
  });

  test('family panel spot-check with active and chosen slots', async ({ page }) => {
    const u = await openSample(page);
    await openNames(page);
    await onlyCulture(page, 'ja');
    await openFamilyFromRow(page, u.names.rows.first());
    await expect(familyPanel(page)).toBeVisible();
    const father = await addSlot(page, 'father');
    await chooseCandidate(father, 0);
    await addSlot(page, 'sibling');
    await capture(page, 'polish-34-family-panel-dark');
    expect(await axe(page, '[data-testid="family-panel"]'), 'family panel dark axe').toEqual([]);
  });
});

test.describe('Issue #34: Compile Sheet (Dark)', () => {
  test.use({
    mockConfig: {
      seed: 'mockup',
      settings: { theme: 'utsuwa-dark', themeDark: 'utsuwa-dark', themeLight: 'utsuwa-dark', hintsSeen: ['bubble'] },
    },
  });

  test('compile presets (PDF, DOCX, EPUB, MD, HTML), progress, warning, and error states', async ({ page, guard }) => {
    guard.allow(/compile rejected/);
    const u = await openSample(page);
    await openScene(page, 'Lanterns on the Water');
    await page.addStyleTag({ content: '.cm-cursorLayer { visibility: hidden !important; }' });
    await openCompile(page);
    await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
    await capture(page, 'polish-34-compile-pdf-dark');
    expect(await axe(page, '[data-testid="compile-sheet"]'), 'compile pdf dark axe').toEqual([]);

    await u.compile.format('docx').check();
    await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
    await capture(page, 'polish-34-compile-docx-dark');

    await u.compile.format('epub').check();
    await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
    await capture(page, 'polish-34-compile-epub-dark');

    await u.compile.format('md').check();
    await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
    await capture(page, 'polish-34-compile-md-dark');

    await u.compile.format('html').check();
    await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
    await capture(page, 'polish-34-compile-html-dark');

    await u.compile.format('pdf').check();
    await mock.holdCompile(page, 'writing');
    await u.compile.run.click();
    await expect(u.compile.progress).toHaveText('Writing the file…');
    await expect(page.getByTestId('compile-job-meta')).toContainText('PDF');
    await capture(page, 'polish-34-compile-progress-dark');
    await mock.releaseCompile(page);
    await expect(u.compile.sheet).toBeHidden();
    const toastClose = page.locator('[data-testid="toast"] button[aria-label]').last();
    if (await toastClose.isVisible()) await toastClose.click();

    await openCompile(page);
    await mock.failNext(page, 'compile', 'io', 'The disk is full');
    await u.compile.run.click();
    await expect(u.compile.error).toBeVisible();
    await capture(page, 'polish-34-compile-error-dark');
    expect(await axe(page, '[data-testid="compile-sheet"]'), 'compile error dark axe').toEqual([]);
    await page.keyboard.press('Escape');

    const cfg = await mock.compileConfig(page);
    cfg.presets.find((p) => p.format === 'pdf')!.scope = { kind: 'folder', id: 'gone0001' };
    cfg.presets.find((p) => p.format === 'pdf')!.font = 'EB Garamond';
    cfg.last = 'pdf';
    await mock.compileConfigSet(page, cfg);
    await openCompile(page);
    await expect(page.getByTestId('compile-scope-gone')).toBeVisible();
    await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
    await capture(page, 'polish-34-compile-warning-dark');
    expect(await axe(page, '[data-testid="compile-sheet"]'), 'compile warning dark axe').toEqual([]);
  });
});

test.describe('Issue #34: Import Sheet (Dark)', () => {
  test.use({
    mockConfig: {
      seed: 'empty',
      settings: { theme: 'utsuwa-dark', themeDark: 'utsuwa-dark', themeLight: 'utsuwa-dark', hintsSeen: ['bubble'] },
    },
  });

  test('import sheet: form, progress, report, and error states', async ({ page, guard }) => {
    guard.allow(/import_project rejected/);
    guard.allow(/injected already_exists/);
    const u = await gotoWelcome(page);
    await u.import.open.click();
    await expect(u.import.sheet).toBeVisible();
    await mock.dialog(page, MOCK_SCRIV_SOURCE);
    await u.import.choose.click();
    await expect(u.import.sourcePath).toHaveText(MOCK_SCRIV_SOURCE);
    await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
    await capture(page, 'polish-34-import-dark');
    expect(await axe(page, '[data-testid="import-sheet"]'), 'import dark axe').toEqual([]);

    await mock.dialog(page, '/mock/projects');
    await mock.failNext(page, 'import_project', 'already_exists');
    await u.import.run.click();
    await expect(u.import.error).toBeVisible();
    await capture(page, 'polish-34-import-error-dark');
    expect(await axe(page, '[data-testid="import-sheet"]'), 'import error dark axe').toEqual([]);

    await mock.dialog(page, '/mock/projects');
    await mock.holdImport(page, 2);
    await u.import.run.click();
    await expect(u.import.progress).toBeVisible();
    await capture(page, 'polish-34-import-progress-dark');

    await mock.releaseImport(page);
    await expect(u.import.report).toBeVisible();
    await capture(page, 'polish-34-import-report-dark');
    expect(await axe(page, '[data-testid="import-sheet"]'), 'import report dark axe').toEqual([]);
  });

  test('import sheet: Markdown folder flow', async ({ page }) => {
    const u = await gotoWelcome(page);
    await u.import.open.click();
    await expect(u.import.sheet).toBeVisible();
    await u.import.kindRadio('markdown').check();
    await mock.dialog(page, MOCK_MD_SOURCE);
    await u.import.choose.click();
    await expect(u.import.sourcePath).toHaveText(MOCK_MD_SOURCE);
    await expect(u.import.title).toHaveValue('Hujan');
    await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
    await capture(page, 'polish-34-import-markdown-dark');
    expect(await axe(page, '[data-testid="import-sheet"]'), 'import markdown dark axe').toEqual([]);
  });
});

test.describe('Issue #34: Template Picker (Dark)', () => {
  test.use({
    mockConfig: {
      seed: 'mockup',
      settings: { theme: 'utsuwa-dark', themeDark: 'utsuwa-dark', themeLight: 'utsuwa-dark', hintsSeen: ['bubble'] },
    },
  });

  test('template picker: scene empty guidance, scene populated, and codex entry picker', async ({ page }) => {
    const u = await openSample(page);
    await openScene(page, 'Lanterns on the Water');
    await openTemplatePicker(page, FOLDER);
    await expect(u.templatePickerEmpty).toBeVisible();
    await capture(page, 'polish-34-template-scene-empty-dark');
    expect(await axe(page, '[data-testid="template-picker"]'), 'template empty dark axe').toEqual([]);
    await page.keyboard.press('Escape');

    await addSampleTemplates(page);
    await openTemplatePicker(page, FOLDER);
    await expect(u.templateOptions).toHaveCount(2);
    await capture(page, 'polish-34-template-scene-populated-dark');
    expect(await axe(page, '[data-testid="template-picker"]'), 'template populated dark axe').toEqual([]);
    await page.keyboard.press('Escape');

    await openScene(page, 'Platform at Dusk');
    await selectText(page, 'clerk');
    await openCreateEntry(page);
    await u.codexCreateTemplate.click();
    await expect(u.templatePicker).toBeVisible();
    await capture(page, 'polish-34-template-codex-dark');
    expect(await axe(page, '[data-testid="template-picker"]'), 'template codex dark axe').toEqual([]);
  });
});

test.describe('Issue #34: Light Theme (Washi)', () => {
  test.use({
    colorScheme: 'light',
    mockConfig: {
      seed: 'research',
      settings: { theme: 'utsuwa-light', themeDark: 'utsuwa-light', themeLight: 'utsuwa-light', hintsSeen: ['bubble'] },
    },
  });

  test('research, clip sheet, names, compile, and template picker in Utsuwa Light', async ({ page }) => {
    const u = await openSample(page);
    await openResearch(page, 'Tōrō nagashi: floating lanterns');
    await page.addStyleTag({ content: '.cm-cursorLayer { visibility: hidden !important; }' });
    await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
    await capture(page, 'polish-34-research-clip-light');
    expect(await axe(page, '[data-testid="write-view"]'), 'research clip light axe').toEqual([]);

    await openResearch(page, 'Ferry timetable 1989');
    await expect(u.research.page.first()).toHaveAttribute('data-rendered', 'true', { timeout: 10_000 });
    await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
    await capture(page, 'polish-34-research-pdf-light');
    expect(await axe(page, '[data-testid="research-view"]'), 'research pdf light axe').toEqual([]);

    await mock.webPage(page, CLIP_URL, { failure: 'offline' });
    await showResearch(page);
    await u.research.add.click();
    await u.research.addClip.click();
    await u.clip.url.fill(CLIP_URL);
    await u.clip.run.click();
    await expect(u.clip.fallback).toBeVisible();
    await capture(page, 'polish-34-clip-sheet-fallback-light');
    expect(await axe(page, '[data-testid="clip-sheet"]'), 'clip sheet light axe').toEqual([]);
    await page.keyboard.press('Escape');

    await openNames(page);
    await expect(u.names.rows).toHaveCount(20);
    await starName(page, u.names.rows.nth(1));
    await u.names.rows.nth(0).getByTestId('name-part-lock').first().click();
    const clashDisplay = (await u.names.rows.nth(6).getAttribute('data-display'))!;
    await mock.externalCodexEdit(page, `codex/characters/${clashDisplay}.md`, `---\nid: clashlt1\ntitle: ${clashDisplay}\nkind: character\n---\n`);
    await expect(u.names.rows.nth(6).getByTestId('name-clash')).toBeVisible();
    await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
    await capture(page, 'polish-34-names-light');
    expect(await axe(page, '[data-testid="names-view"]'), 'names light axe').toEqual([]);

    await openCompile(page);
    await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
    await capture(page, 'polish-34-compile-light');
    expect(await axe(page, '[data-testid="compile-sheet"]'), 'compile light axe').toEqual([]);
    await page.keyboard.press('Escape');

    await addSampleTemplates(page);
    await openTemplatePicker(page, FOLDER);
    await expect(u.templateOptions).toHaveCount(2);
    await capture(page, 'polish-34-template-scene-light');
    expect(await axe(page, '[data-testid="template-picker"]'), 'template light axe').toEqual([]);
  });

  test('import sheet in Utsuwa Light', async ({ page }) => {
    const u = await gotoWelcome(page);
    await u.import.open.click();
    await mock.dialog(page, MOCK_SCRIV_SOURCE);
    await u.import.choose.click();
    await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
    await capture(page, 'polish-34-import-light');
    expect(await axe(page, '[data-testid="import-sheet"]'), 'import light axe').toEqual([]);
  });
});

test.describe('Issue #34: High Contrast Theme', () => {
  test.use({
    mockConfig: {
      seed: 'research',
      settings: { theme: 'high-contrast', themeDark: 'high-contrast', themeLight: 'high-contrast', hintsSeen: ['bubble'] },
    },
  });

  test('research clip, names, compile, and template picker in High Contrast', async ({ page }) => {
    const u = await openSample(page);
    await openResearch(page, 'Tōrō nagashi: floating lanterns');
    await page.addStyleTag({ content: '.cm-cursorLayer { visibility: hidden !important; }' });
    await u.research.sourceCopy.focus();
    await capture(page, 'polish-34-research-clip-hc', { keepMouse: true });
    expect(await axe(page, '[data-testid="write-view"]'), 'research clip hc axe').toEqual([]);

    await openNames(page);
    await expect(u.names.rows).toHaveCount(20);
    await starName(page, u.names.rows.nth(1));
    await u.names.rows.nth(0).getByTestId('name-part-lock').first().click();
    await u.names.generate.focus();
    await capture(page, 'polish-34-names-hc', { keepMouse: true });
    expect(await axe(page, '[data-testid="names-view"]'), 'names hc axe').toEqual([]);

    await openCompile(page);
    await u.compile.format('pdf').focus();
    await capture(page, 'polish-34-compile-hc', { keepMouse: true });
    expect(await axe(page, '[data-testid="compile-sheet"]'), 'compile hc axe').toEqual([]);
    await page.keyboard.press('Escape');

    await addSampleTemplates(page);
    await openTemplatePicker(page, FOLDER);
    await expect(u.templateOptions).toHaveCount(2);
    await capture(page, 'polish-34-template-scene-hc', { keepMouse: true });
    expect(await axe(page, '[data-testid="template-picker"]'), 'template hc axe').toEqual([]);
  });
});

test.describe('Issue #34: Indonesian (id-ID)', () => {
  test.use({
    locale: 'id-ID',
    mockConfig: {
      seed: 'research',
      settings: { theme: 'utsuwa-dark', themeDark: 'utsuwa-dark', themeLight: 'utsuwa-dark', hintsSeen: ['bubble'] },
    },
  });

  test('research PDF, clip sheet, names, compile, and template picker in Bahasa Indonesia', async ({ page }) => {
    const u = await openSample(page);
    await openResearch(page, 'Ferry timetable 1989');
    await expect(u.research.page.first()).toHaveAttribute('data-rendered', 'true', { timeout: 10_000 });
    await expect(page.getByTestId('crumb-scene')).toHaveText('Ferry timetable 1989');
    await expect(page.getByTestId('save-state')).toHaveCount(0);
    await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
    await capture(page, 'polish-34-research-pdf-id');

    await showResearch(page);
    await u.research.add.click();
    await u.research.addClip.click();
    await u.clip.offline.click();
    await capture(page, 'polish-34-clip-sheet-id');
    await page.keyboard.press('Escape');

    await openNames(page);
    await expect(u.names.rows).toHaveCount(20);
    await starName(page, u.names.rows.nth(1));
    await u.names.rows.nth(0).getByTestId('name-part-lock').first().click();
    await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
    await capture(page, 'polish-34-names-id');

    await openCompile(page);
    await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
    await capture(page, 'polish-34-compile-id');
    await page.keyboard.press('Escape');

    await openScene(page, 'Lanterns on the Water');
    await u.node(FOLDER).focus();
    await page.keyboard.press('Shift+F10');
    await u.menuNewFromTemplate.click();
    await expect(u.templatePickerEmpty).toBeVisible();
    await capture(page, 'polish-34-template-scene-id');
  });

  test('import sheet in Bahasa Indonesia', async ({ page }) => {
    const u = await gotoWelcome(page);
    await u.import.open.click();
    await mock.dialog(page, MOCK_SCRIV_SOURCE);
    await u.import.choose.click();
    await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
    await capture(page, 'polish-34-import-id');
  });
});

test.describe('Issue #34: Narrow Desktop (1000x700)', () => {
  test.use({
    viewport: { width: 1000, height: 700 },
    mockConfig: {
      seed: 'research',
      settings: { theme: 'utsuwa-dark', themeDark: 'utsuwa-dark', themeLight: 'utsuwa-dark', hintsSeen: ['bubble'] },
    },
  });

  test('research clip, clip fallback, names, family panel, compile, template picker at 1000x700', async ({ page }) => {
    const u = await openSample(page);
    await openResearch(page, 'Tōrō nagashi: floating lanterns');
    await expect(u.research.source).toBeVisible();
    await page.addStyleTag({ content: '.cm-cursorLayer { visibility: hidden !important; }' });
    await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
    await capture(page, 'polish-34-research-clip-narrow');

    await mock.webPage(page, CLIP_URL, { failure: 'offline' });
    await showResearch(page);
    await u.research.add.click();
    await u.research.addClip.click();
    await u.clip.url.fill(CLIP_URL);
    await u.clip.run.click();
    await expect(u.clip.fallback).toBeVisible();
    await capture(page, 'polish-34-clip-sheet-fallback-narrow');
    const clipSaveBox = await u.clip.saveText.boundingBox();
    expect(clipSaveBox, 'clip save button visible').not.toBeNull();
    expect(clipSaveBox!.y + clipSaveBox!.height, 'clip sheet footer pinned within 700px').toBeLessThanOrEqual(700);
    await page.keyboard.press('Escape');

    await openNames(page);
    await expect(u.names.rows).toHaveCount(20);
    await starName(page, u.names.rows.nth(1));
    await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
    await capture(page, 'polish-34-names-narrow');

    await openFamilyFromRow(page, u.names.rows.first());
    const father = await addSlot(page, 'father');
    await chooseCandidate(father, 0);
    await addSlot(page, 'sibling');
    await capture(page, 'polish-34-family-panel-narrow');
    const famCreateBox = await page.getByTestId('family-create-all').boundingBox();
    expect(famCreateBox, 'family create button visible').not.toBeNull();
    expect(famCreateBox!.y + famCreateBox!.height, 'family panel footer pinned within 700px').toBeLessThanOrEqual(700);
    await page.getByTestId('family-cancel').click();

    await openCompile(page);
    await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
    await capture(page, 'polish-34-compile-narrow');
    const compileRunBox = await u.compile.run.boundingBox();
    expect(compileRunBox, 'compile run button visible').not.toBeNull();
    expect(compileRunBox!.y + compileRunBox!.height, 'compile sheet footer pinned within 700px').toBeLessThanOrEqual(700);
    await page.keyboard.press('Escape');

    await openScene(page, 'Lanterns on the Water');
    await openTemplatePicker(page, FOLDER);
    await capture(page, 'polish-34-template-scene-narrow');
  });

  test('import sheet at 1000x700', async ({ page }) => {
    const u = await gotoWelcome(page);
    await u.import.open.click();
    await mock.dialog(page, MOCK_SCRIV_SOURCE);
    await u.import.choose.click();
    await capture(page, 'polish-34-import-narrow');
    const importRunBox = await u.import.run.boundingBox();
    expect(importRunBox, 'import run button visible').not.toBeNull();
    expect(importRunBox!.y + importRunBox!.height, 'import sheet footer pinned within 700px').toBeLessThanOrEqual(700);
  });
});

test.describe('Issue #34: Tablet Landscape (1318x825)', () => {
  test.use({
    viewport: { width: 1318, height: 825 },
    userAgent: 'Mozilla/5.0 (Linux; Android 16; SM-X800) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/147.0.0.0 Safari/537.36',
    hasTouch: true,
    isMobile: false,
    mockConfig: {
      seed: 'mockup',
      settings: { theme: 'utsuwa-dark', themeDark: 'utsuwa-dark', themeLight: 'utsuwa-dark', hintsSeen: ['bubble'] },
    },
  });

  test('names view on Android tablet landscape with >= 44px touch targets', async ({ page }) => {
    const u = await openMobileSample(page);
    await expect(page.locator('html')).toHaveAttribute('data-platform', 'android');
    await expect(page.locator('html')).toHaveAttribute('data-mobile-form', 'tablet-land');
    await u.spineCodex.tap();
    await page.getByTestId('names-open').tap();
    await expect(u.names.view).toBeVisible();
    await expect(u.names.rows).toHaveCount(20);
    await starName(page, u.names.rows.nth(1));
    await u.names.rows.nth(0).getByTestId('name-part-lock').first().tap();
    await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
    await capture(page, 'polish-34-names-tablet-land');
    expect(await axe(page, '[data-testid="names-view"]'), 'tablet land names axe').toEqual([]);
    const audit = await auditTabletNamesTouch(page);
    expect(audit.tooSmall, 'tablet landscape Names controls must be >= 44x44px').toEqual([]);
    expect(audit.overlaps, 'tablet landscape Names controls must not overlap').toEqual([]);
  });
});

test.describe('Issue #34: Tablet Portrait (825x1318)', () => {
  test.use({
    viewport: { width: 825, height: 1318 },
    userAgent: 'Mozilla/5.0 (Linux; Android 16; SM-X800) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/147.0.0.0 Safari/537.36',
    hasTouch: true,
    isMobile: true,
    mockConfig: {
      seed: 'research',
      settings: { theme: 'utsuwa-dark', themeDark: 'utsuwa-dark', themeLight: 'utsuwa-dark', hintsSeen: ['bubble'] },
    },
  });

  test('names view and research PDF on Android tablet portrait', async ({ page }) => {
    const u = await openMobileSample(page);
    await expect(page.locator('html')).toHaveAttribute('data-platform', 'android');
    await expect(page.locator('html')).toHaveAttribute('data-mobile-form', 'tablet');
    await openMobileView(page, 'names');
    await expect(u.names.view).toBeVisible();
    await expect(u.names.rows).toHaveCount(20);
    await starName(page, u.names.rows.nth(1));
    await u.names.rows.nth(0).getByTestId('name-part-lock').first().tap();
    await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
    await capture(page, 'polish-34-names-tablet-port');
    expect(await axe(page, '[data-testid="names-view"]'), 'tablet port names axe').toEqual([]);
    const audit = await auditTabletNamesTouch(page);
    expect(audit.tooSmall, 'tablet portrait Names controls must be >= 44x44px').toEqual([]);
    expect(audit.overlaps, 'tablet portrait Names controls must not overlap').toEqual([]);

    await page.evaluate(() => {
      const cultures = document.querySelector<HTMLElement>('[data-testid="names-view"] .cultures');
      if (cultures) cultures.style.maxWidth = '260px';
    });
    const wrappedCultures = await auditTabletNamesTouch(page);
    expect(wrappedCultures.tooSmall, 'wrapped culture chips must be >= 44x44px').toEqual([]);
    expect(wrappedCultures.overlaps, 'wrapped culture chips must not overlap').toEqual([]);
    await page.evaluate(() => {
      const cultures = document.querySelector<HTMLElement>('[data-testid="names-view"] .cultures');
      if (cultures) cultures.style.maxWidth = '';
    });

    await openMobileContents(page);
    await page.getByTestId('research-row').filter({ hasText: 'Ferry timetable 1989' }).tap();
    await expect(page.getByTestId('mobile-not-yet')).toHaveCount(0);
    await expect(page.getByTestId('research-view')).toBeVisible();
    await expect(page.getByTestId('research-pdf')).toBeVisible();
    await expect(page.locator('[data-testid="research-pdf-page"][data-rendered="true"]').first()).toBeVisible();
    await capture(page, 'polish-34-research-tablet-port');
    expect(await axe(page, '[data-testid="research-view"]'), 'tablet port research axe').toEqual([]);
  });
});
