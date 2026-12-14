import { mkdir } from 'node:fs/promises';
import { join } from 'node:path';
import type { Page } from '@playwright/test';

import { SAMPLE_COLLECTIONS } from '../../src/dev/mock-backend';
import { expect, test } from '../fixtures';
import { axe } from '../helpers/axe';
import { mock } from '../helpers/ipc';
import { openMobileSample, openMobileScene, openMobileView } from '../helpers/mobile';
import { pickOption } from '../helpers/select';
import { openCardMenu, openSample, openScene, settled, showView } from '../helpers/ui';
import { reviewOutput } from './shot';

async function capture(page: Page, name: string, opts: { keepMouse?: boolean } = {}) {
  const dir = reviewOutput();
  await mkdir(dir, { recursive: true });
  await page.evaluate(() => document.fonts.ready);
  await settled(page);
  if (!opts.keepMouse) await page.mouse.move(0, 0);
  await page.waitForTimeout(150);
  await page.screenshot({ path: join(dir, `${name}.png`), animations: 'disabled' });
}

async function openPartBoard(page: Page, view: 'corkboard' | 'outliner' = 'corkboard') {
  const u = await openSample(page);
  await openScene(page, 'Lanterns on the Water');
  await showView(page, view);
  return u;
}

test.describe('Issue #32: Corkboard, Outliner & Collections (Dark)', () => {
  test.use({
    mockConfig: {
      settings: { theme: 'utsuwa-dark', themeDark: 'utsuwa-dark', themeLight: 'utsuwa-dark' },
    },
  });

  test('corkboard desktop dark: part scope, card states, menu, inline edit, folders, empty', async ({ page }) => {
    const u = await openPartBoard(page, 'corkboard');
    await expect(u.cards).toHaveCount(5);
    await expect(u.card('Lanterns on the Water')).toHaveAttribute('data-open', 'true');
    await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
    await capture(page, 'polish-32-corkboard-dark');
    expect(await axe(page, '[data-testid="corkboard"]'), 'corkboard dark axe').toEqual([]);

    await u.card('Platform at Dusk').focus();
    await u.card('Toko Alat Tulis Kisaragi').hover();
    await openCardMenu(page, 'Toko Alat Tulis Kisaragi');
    await capture(page, 'polish-32-corkboard-card-menu', { keepMouse: true });
    await page.keyboard.press('Escape');
    await expect(u.cardMenuList).toBeHidden();

    await u.card('Cap Pos').focus();
    await page.keyboard.press('F2');
    await expect(u.cardSynopsisInput).toBeFocused();
    await page.mouse.move(0, 0);
    await capture(page, 'polish-32-corkboard-inline-edit');
    await page.keyboard.press('Escape');

    await u.boardUp.click();
    await expect(u.folderCards).toHaveCount(2);
    await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
    await capture(page, 'polish-32-corkboard-folders');

    const emptyFolder = u.node('Part Two: Undertow');
    await emptyFolder.click();
    await expect(u.corkboard).toBeVisible();
    await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
    await capture(page, 'polish-32-corkboard-empty');
  });

  test('outliner desktop dark: grid, inline edit, column chooser, new field form', async ({ page }) => {
    const u = await openPartBoard(page, 'outliner');
    await expect(u.rows).toHaveCount(5);
    await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
    await capture(page, 'polish-32-outliner-dark');
    expect(await axe(page, '[data-testid="outliner"]'), 'outliner dark axe').toEqual([]);

    const capId = (await mock.findId(page, 'Cap Pos'))!;
    const kaiId = (await mock.findId(page, 'Kai Returns'))!;
    const measureRows = () =>
      page.evaluate(
        ([cap, kai]) => {
          const capRow = document.querySelector(`tr[data-node-id="${CSS.escape(cap)}"]`)!;
          const kaiRow = document.querySelector(`tr[data-node-id="${CSS.escape(kai)}"]`)!;
          return {
            capHeight: capRow.getBoundingClientRect().height,
            kaiTop: kaiRow.getBoundingClientRect().top,
          };
        },
        [capId, kaiId] as const,
      );
    const beforeEdit = await measureRows();
    await u.cell(capId, 'synopsis').click();
    await page.keyboard.press('Enter');
    await expect(u.outlinerEditor).toBeVisible();
    const afterEdit = await measureRows();
    expect(Math.abs(afterEdit.capHeight - beforeEdit.capHeight), 'Cap Pos row height stays stable on synopsis edit').toBeLessThanOrEqual(1);
    expect(Math.abs(afterEdit.kaiTop - beforeEdit.kaiTop), 'Kai Returns row top stays stable on synopsis edit').toBeLessThanOrEqual(1);
    await capture(page, 'polish-32-outliner-edit', { keepMouse: true });
    expect(await axe(page, '[data-testid="outliner"]'), 'outliner inline edit axe').toEqual([]);
    await page.keyboard.press('Escape');

    await u.columnsButton.click();
    await expect(u.columnsMenu).toBeVisible();
    await capture(page, 'polish-32-outliner-columns', { keepMouse: true });
    expect(await axe(page, '[data-testid="outliner"]'), 'outliner columns menu axe').toEqual([]);

    await u.fieldNew.click();
    await expect(u.fieldForm).toBeVisible();
    await page.mouse.move(0, 0);
    await capture(page, 'polish-32-outliner-field-form');
    await page.keyboard.press('Escape');
  });

  test('collections & smart editor dark: manual, smart, empty smart, editor with mentions & regex error', async ({ page, guard }) => {
    guard.allow(/collection_preview rejected: .*"kind":"invalid"/);
    const u = await openSample(page);
    await u.spineCollections.click();
    await expect(u.collections).toBeVisible();

    await u.collectionRow(SAMPLE_COLLECTIONS.manual.name).click();
    await expect(u.corkboard).toBeVisible();
    await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
    await capture(page, 'polish-32-collection-manual-dark');
    expect(await axe(page, '[data-testid="corkboard"]'), 'manual collection axe').toEqual([]);

    await u.collectionRow(SAMPLE_COLLECTIONS.smart.name).click();
    await expect(u.boardEditSearch).toBeVisible();
    await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
    await capture(page, 'polish-32-collection-smart-dark');
    expect(await axe(page, '[data-testid="corkboard"]'), 'smart collection axe').toEqual([]);

    await u.boardEditSearch.click();
    await expect(u.collectionEditor).toBeVisible();
    await u.ce.status('draft').check();
    await u.ce.fieldAdd.click();
    await pickOption(page, u.ce.fieldKey(1), 'mentions');
    await pickOption(page, u.ceMentions.last(), 'sumiksrg');
    await expect(u.ce.count).not.toHaveText('Counting…');
    await capture(page, 'polish-32-smart-editor-dark');
    expect(await axe(page, '[data-testid="collection-editor"]'), 'smart editor dark axe').toEqual([]);

    await u.ceMentions.last().click();
    await expect(page.getByRole('listbox')).toBeVisible();
    await capture(page, 'polish-32-smart-editor-mentions', { keepMouse: true });
    await page.keyboard.press('Escape');
    await expect(page.getByRole('listbox')).toBeHidden();

    await u.ce.regex.check();
    await u.ce.text.fill('(unclosed');
    await expect(u.ce.error).toBeVisible();
    await expect(u.ce.count).toHaveText('— scenes');
    const saveBox = await u.ce.save.boundingBox();
    expect(saveBox).not.toBeNull();
    expect(saveBox!.y + saveBox!.height).toBeLessThanOrEqual(900);
    await capture(page, 'polish-32-smart-editor-regex-err');
    expect(await axe(page, '[data-testid="collection-editor"]'), 'smart editor regex error axe').toEqual([]);

    await page.keyboard.press('Escape');
    await expect(u.collectionEditor).toBeHidden();

    await mock.externalCollectionsEdit(
      page,
      '- { id: empty000, name: Unmatched, kind: smart, color: ai, query: { text: "zzznomatch" } }\n',
    );
    await u.collectionRow('Unmatched').click();
    await expect(u.corkboard).toBeVisible();
    await expect(u.cards).toHaveCount(0);
    await expect(u.boardEditSearch).toHaveCount(1);
    await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
    await capture(page, 'polish-32-collection-smart-empty');
  });
});

test.describe('Issue #32: Light theme (Washi)', () => {
  test.use({
    colorScheme: 'light',
    mockConfig: {
      settings: { theme: 'utsuwa-light', themeDark: 'utsuwa-light', themeLight: 'utsuwa-light' },
    },
  });

  test('corkboard, outliner, and smart editor in Utsuwa Light', async ({ page }) => {
    const u = await openPartBoard(page, 'corkboard');
    await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
    await capture(page, 'polish-32-corkboard-light');
    expect(await axe(page, '[data-testid="corkboard"]'), 'corkboard light axe').toEqual([]);

    await showView(page, 'outliner');
    await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
    await capture(page, 'polish-32-outliner-light');
    expect(await axe(page, '[data-testid="outliner"]'), 'outliner light axe').toEqual([]);

    await u.spineCollections.click();
    await u.collectionRow(SAMPLE_COLLECTIONS.smart.name).click();
    await u.boardEditSearch.click();
    await expect(u.collectionEditor).toBeVisible();
    await u.ce.fieldAdd.click();
    await pickOption(page, u.ce.fieldKey(1), 'mentions');
    await expect(u.ce.count).not.toHaveText('Counting…');
    await capture(page, 'polish-32-smart-editor-light');
    expect(await axe(page, '[data-testid="collection-editor"]'), 'smart editor light axe').toEqual([]);
  });
});

test.describe('Issue #32: High Contrast theme', () => {
  test.use({
    mockConfig: {
      settings: { theme: 'high-contrast', themeDark: 'high-contrast', themeLight: 'high-contrast' },
    },
  });

  test('corkboard, outliner, and smart editor in High Contrast', async ({ page }) => {
    const u = await openPartBoard(page, 'corkboard');
    await u.card('Platform at Dusk').focus();
    await page.keyboard.press('ArrowRight');
    await page.keyboard.press('ArrowLeft');
    await expect(u.card('Platform at Dusk')).toBeFocused();
    await capture(page, 'polish-32-corkboard-hc', { keepMouse: true });
    expect(await axe(page, '[data-testid="corkboard"]'), 'corkboard hc axe').toEqual([]);

    await showView(page, 'outliner');
    await page.keyboard.press('ArrowDown');
    await page.keyboard.press('ArrowUp');
    await capture(page, 'polish-32-outliner-hc', { keepMouse: true });
    expect(await axe(page, '[data-testid="outliner"]'), 'outliner hc axe').toEqual([]);

    await u.spineCollections.click();
    await u.collectionRow(SAMPLE_COLLECTIONS.smart.name).click();
    await u.boardEditSearch.click();
    await expect(u.collectionEditor).toBeVisible();
    await expect(u.ce.count).not.toHaveText('Counting…');
    await capture(page, 'polish-32-smart-editor-hc');
    expect(await axe(page, '[data-testid="collection-editor"]'), 'smart editor hc axe').toEqual([]);
  });
});

test.describe('Issue #32: Indonesian (id-ID)', () => {
  test.use({
    locale: 'id-ID',
    mockConfig: {
      settings: { theme: 'utsuwa-dark', themeDark: 'utsuwa-dark', themeLight: 'utsuwa-dark' },
    },
  });

  test('corkboard, outliner, and smart editor in Bahasa Indonesia', async ({ page }) => {
    const u = await openPartBoard(page, 'corkboard');
    await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
    await capture(page, 'polish-32-corkboard-id');

    await showView(page, 'outliner');
    await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
    await capture(page, 'polish-32-outliner-id');

    await u.spineCollections.click();
    await u.collectionRow(SAMPLE_COLLECTIONS.smart.name).click();
    await u.boardEditSearch.click();
    await expect(u.collectionEditor).toBeVisible();
    await u.ce.fieldAdd.click();
    await pickOption(page, u.ce.fieldKey(1), 'mentions');
    await expect(u.ce.count).not.toHaveText('Menghitung…');
    await capture(page, 'polish-32-smart-editor-id');
  });
});

test.describe('Issue #32: Narrow desktop (1000x700)', () => {
  test.use({
    viewport: { width: 1000, height: 700 },
    mockConfig: {
      settings: { theme: 'utsuwa-dark', themeDark: 'utsuwa-dark', themeLight: 'utsuwa-dark' },
    },
  });

  test('corkboard, outliner, and smart editor at 1000x700', async ({ page }) => {
    const u = await openPartBoard(page, 'corkboard');
    await page.evaluate(() => {
      (document.activeElement as HTMLElement | null)?.blur();
      const b = document.querySelector('[data-testid="corkboard"]');
      if (b) b.scrollTop = 0;
    });
    await capture(page, 'polish-32-corkboard-narrow');

    await showView(page, 'outliner');
    await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
    const outlinerOverflow = await page.evaluate(() => {
      const el = document.querySelector('[data-testid="outliner"]');
      return el ? el.scrollWidth - el.clientWidth : 0;
    });
    expect(outlinerOverflow, 'outliner fits default columns at 1000x700 without horizontal clipping').toBeLessThanOrEqual(2);
    await capture(page, 'polish-32-outliner-narrow');

    await u.spineCollections.click();
    await u.collectionRow(SAMPLE_COLLECTIONS.smart.name).click();
    await u.boardEditSearch.click();
    await expect(u.collectionEditor).toBeVisible();
    await expect(u.ce.count).not.toHaveText('Counting…');
    const narrowSaveBox = await u.ce.save.boundingBox();
    expect(narrowSaveBox).not.toBeNull();
    expect(narrowSaveBox!.y + narrowSaveBox!.height).toBeLessThanOrEqual(700);
    await capture(page, 'polish-32-smart-editor-narrow');
  });
});

test.describe('Issue #32: Tablet landscape (1318x825)', () => {
  test.use({
    viewport: { width: 1318, height: 825 },
    userAgent: 'Mozilla/5.0 (Linux; Android 16; SM-X800) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/147.0.0.0 Safari/537.36',
    hasTouch: true,
    isMobile: false,
    mockConfig: {
      settings: { theme: 'utsuwa-dark', themeDark: 'utsuwa-dark', themeLight: 'utsuwa-dark' },
    },
  });

  test('corkboard and outliner on Android tablet landscape', async ({ page }) => {
    const u = await openMobileSample(page);
    await expect(page.locator('html')).toHaveAttribute('data-platform', 'android');
    await expect(page.locator('html')).toHaveAttribute('data-mobile-form', 'tablet-land');
    await u.node('Lanterns on the Water').tap();
    await expect(u.sceneTitle).toHaveText('Lanterns on the Water');
    await page.keyboard.press('Control+2');
    await expect(u.corkboard).toBeVisible();
    await capture(page, 'polish-32-corkboard-tablet-land');
    expect(await axe(page, '[data-testid="corkboard"]'), 'tablet land corkboard axe').toEqual([]);

    await page.keyboard.press('Control+3');
    await expect(u.outliner).toBeVisible();
    await capture(page, 'polish-32-outliner-tablet-land');
    expect(await axe(page, '[data-testid="outliner"]'), 'tablet land outliner axe').toEqual([]);

    await u.spineCollections.tap();
    await expect(u.collections).toBeVisible();
    await u.collectionRow(SAMPLE_COLLECTIONS.smart.name).tap();
    await page.keyboard.press('Control+2');
    await expect(u.corkboard).toBeVisible();
    await expect(page.locator('[data-testid="card"] [data-sortable-handle]')).toHaveCount(0);
    await capture(page, 'polish-32-collection-smart-tablet-land');
    expect(await axe(page, '[data-testid="corkboard"]'), 'tablet land smart collection axe').toEqual([]);

    await u.boardEditSearch.tap();
    await expect(u.collectionEditor).toBeVisible();
    await expect(u.ce.count).not.toHaveText('Counting…');
    const tabletSaveBox = await u.ce.save.boundingBox();
    expect(tabletSaveBox).not.toBeNull();
    expect(tabletSaveBox!.y + tabletSaveBox!.height).toBeLessThanOrEqual(825);
    const touchAudit = await page.evaluate(() => {
      const sheet = document.querySelector('[data-testid="collection-editor"]')!;
      const selector = 'button, input:not([type="checkbox"]), [role="combobox"], label.choice, label.chip';
      const regions = [
        { name: 'head', root: sheet.querySelector('.head') },
        { name: 'body', root: sheet.querySelector('.body') },
        { name: 'foot', root: sheet.querySelector('.foot') },
      ];
      const tooSmall: { region: string; label: string; height: number }[] = [];
      const overlaps: { region: string; a: string; b: string }[] = [];
      const describe = (el: Element) =>
        el.getAttribute('data-testid') || el.getAttribute('aria-label') || el.textContent?.trim() || el.tagName;
      for (const { name, root } of regions) {
        if (!root) continue;
        const boxes = [...root.querySelectorAll(selector)]
          .map((el) => ({ label: describe(el), rect: el.getBoundingClientRect() }))
          .filter((b) => b.rect.width > 0 && b.rect.height > 0);
        for (const b of boxes) {
          if (b.rect.height < 43.5) tooSmall.push({ region: name, label: b.label, height: Math.round(b.rect.height * 10) / 10 });
        }
        for (let i = 0; i < boxes.length; i++) {
          for (let j = i + 1; j < boxes.length; j++) {
            const a = boxes[i].rect;
            const b = boxes[j].rect;
            const sep = a.right <= b.left + 0.5 || b.right <= a.left + 0.5 || a.bottom <= b.top + 0.5 || b.bottom <= a.top + 0.5;
            if (!sep) overlaps.push({ region: name, a: boxes[i].label, b: boxes[j].label });
          }
        }
      }
      return { tooSmall, overlaps };
    });
    expect(touchAudit.tooSmall, 'all SmartEditor controls on Android tablet must be >= 44px tall').toEqual([]);
    expect(touchAudit.overlaps, 'no two SmartEditor controls on Android tablet may overlap').toEqual([]);
    await capture(page, 'polish-32-smart-editor-tablet-land');
    expect(await axe(page, '[data-testid="collection-editor"]'), 'tablet land smart editor axe').toEqual([]);
  });
});

test.describe('Issue #32: Tablet portrait (825x1318)', () => {
  test.use({
    viewport: { width: 825, height: 1318 },
    userAgent: 'Mozilla/5.0 (Linux; Android 16; SM-X800) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/147.0.0.0 Safari/537.36',
    hasTouch: true,
    isMobile: true,
    mockConfig: {
      settings: { theme: 'utsuwa-dark', themeDark: 'utsuwa-dark', themeLight: 'utsuwa-dark' },
    },
  });

  test('corkboard on Android tablet portrait', async ({ page }) => {
    const u = await openMobileSample(page);
    await expect(page.locator('html')).toHaveAttribute('data-platform', 'android');
    await expect(page.locator('html')).toHaveAttribute('data-mobile-form', 'tablet');
    await openMobileScene(page, 'Lanterns on the Water');
    await openMobileView(page, 'corkboard');
    await expect(u.corkboard).toBeVisible();
    await expect(u.cards).toHaveCount(5);
    await capture(page, 'polish-32-corkboard-tablet-port');
    expect(await axe(page, '[data-testid="corkboard"]'), 'tablet port corkboard axe').toEqual([]);
  });
});
