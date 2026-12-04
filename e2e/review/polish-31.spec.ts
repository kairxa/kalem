import { mkdir } from 'node:fs/promises';
import type { Page } from '@playwright/test';

import { expect, test } from '../fixtures';
import { axe } from '../helpers/axe';
import { mock, timers } from '../helpers/ipc';
import { openMobileContents, openMobileSample, openMobileScene } from '../helpers/mobile';
import {
  CAST,
  caretAfter,
  cmDoc,
  gotoWelcome,
  notesSettled,
  openDetails,
  openSample,
  openScene,
  pointOfText,
  selectByDrag,
  setCaret,
  settled,
} from '../helpers/ui';

import { reviewOutput, shot as baseShot } from './shot';

const TABLET_UA = 'Mozilla/5.0 (Linux; Android 16; SM-X800) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/147.0.0.0 Safari/537.36';

async function shot(page: Page, name: string, keepMouse = false) {
  await mkdir(reviewOutput(), { recursive: true });
  if (!keepMouse) await page.mouse.move(0, 0);
  await settled(page);
  await page.waitForTimeout(180);
  await baseShot(page, name);
}

async function hideCaret(page: Page) {
  await page.addStyleTag({ content: '.cm-cursorLayer { visibility: hidden !important; } textarea, input { caret-color: transparent !important; }' });
}

async function assertNoHorizontalOverflow(page: Page, label: string) {
  const overflow = await page.evaluate(() => document.documentElement.scrollWidth > window.innerWidth + 1);
  expect(overflow, `${label}: unexpected horizontal overflow`).toBe(false);
}

async function assertTitlebarGeometry(page: Page, label: string) {
  const result = await page.evaluate(() => {
    const bar = document.querySelector<HTMLElement>('[data-testid="titlebar"]');
    if (!bar) return { ok: true, reason: 'no titlebar' };
    const barRect = bar.getBoundingClientRect();
    const titles = bar.querySelector<HTMLElement>('.titles')?.getBoundingClientRect();
    const tabs = bar.querySelector<HTMLElement>('[data-testid="view-tabs"]')?.getBoundingClientRect();
    const tools = bar.querySelector<HTMLElement>('.tools')?.getBoundingClientRect();
    if (titles && tabs && titles.right > tabs.left + 1) {
      return { ok: false, reason: `titles.right (${titles.right.toFixed(1)}) overlaps tabs.left (${tabs.left.toFixed(1)})` };
    }
    if (tabs && tools && tabs.right > tools.left + 1) {
      return { ok: false, reason: `tabs.right (${tabs.right.toFixed(1)}) overlaps tools.left (${tools.left.toFixed(1)})` };
    }
    if (tools && tools.right > barRect.right + 1) {
      return { ok: false, reason: `tools.right (${tools.right.toFixed(1)}) overflows titlebar.right (${barRect.right.toFixed(1)})` };
    }
    return { ok: true, reason: 'ok' };
  });
  expect(result.ok, `${label}: ${result.reason}`).toBe(true);
}

async function openAnnotatedLanterns(page: Page) {
  const u = await openSample(page);
  await openScene(page, 'Lanterns on the Water');
  await hideCaret(page);
  await expect(u.review.highlight.first()).toBeVisible();
  const doc = await cmDoc(page);
  await setCaret(page, doc.indexOf('Kai Asano') + 1);
  await expect(u.codexCard).toHaveAttribute('data-entry-id', CAST.kai);
  await notesSettled(page);
  return u;
}

test.describe('Issue #31 — Welcome views', () => {
  test('01 welcome dark', async ({ page }) => {
    await gotoWelcome(page);
    expect(await axe(page, '[data-testid="welcome"]')).toEqual([]);
    await assertNoHorizontalOverflow(page, 'welcome dark');
    await shot(page, 'polish-31-01-welcome-dark');
  });

  test.describe('light', () => {
    test.use({ colorScheme: 'light' });
    test('02 welcome light', async ({ page }) => {
      await gotoWelcome(page);
      expect(await axe(page, '[data-testid="welcome"]')).toEqual([]);
      await shot(page, 'polish-31-02-welcome-light');
    });
  });

  test.describe('Indonesian', () => {
    test.use({ locale: 'id-ID' });
    test('03 welcome id', async ({ page }) => {
      await gotoWelcome(page);
      expect(await axe(page, '[data-testid="welcome"]')).toEqual([]);
      await shot(page, 'polish-31-03-welcome-id');
    });
  });

  test.describe('first-run empty', () => {
    test.use({ mockConfig: { seed: 'empty' } });
    test('04 welcome first-run', async ({ page }) => {
      await gotoWelcome(page);
      await expect(page.getByTestId('recent-item')).toHaveCount(0);
      expect(await axe(page, '[data-testid="welcome"]')).toEqual([]);
      await shot(page, 'polish-31-04-welcome-first-run');
    });
  });

  test('05 welcome slow-open and synced folder tip', async ({ page }) => {
    const u = await openSample(page);
    await u.projectClose.click();
    await expect(u.welcome).toBeVisible();
    await page.evaluate(() => window.__kalemMock!.holdOpen());
    await u.recentItems.first().click();
    await page.evaluate(() => window.__kalemMock!.openProgress(1200, 3400));
    await expect(page.getByTestId('welcome-opening')).toBeVisible();
    await timers.flush(page, 'project.openSlow');
    await expect(page.getByTestId('welcome-opening-slow')).toContainText('synced folder');
    await page.waitForTimeout(250);
    await expect(page.getByTestId('welcome-opening-slow')).toContainText('synced folder');
    expect(await axe(page, '[data-testid="welcome"]')).toEqual([]);
    await shot(page, 'polish-31-05-welcome-slow-open');
    await page.evaluate(() => window.__kalemMock!.releaseOpen());
  });

  test.describe('tablet welcome', () => {
    test.use({ viewport: { width: 825, height: 1318 }, userAgent: TABLET_UA, hasTouch: true, isMobile: true });
    test('06 welcome tablet portrait', async ({ page }) => {
      await gotoWelcome(page);
      const boxes = await page.evaluate(() => ({
        input: document.querySelector('[data-testid="welcome-title"]')!.getBoundingClientRect().height,
        btn: document.querySelector('[data-testid="welcome-create"]')!.getBoundingClientRect().height,
      }));
      expect(boxes.input).toBeGreaterThanOrEqual(44);
      expect(Math.abs(boxes.input - boxes.btn)).toBeLessThanOrEqual(1);
      expect(await axe(page, '[data-testid="welcome"]')).toEqual([]);
      await assertNoHorizontalOverflow(page, 'welcome tablet');
      await shot(page, 'polish-31-06-welcome-tablet');
    });
  });
});

test.describe('Issue #31 — Write desk, Titlebar, Spine, Contents, Margin', () => {
  test.use({ mockConfig: { seed: 'annotated', settings: { sessionMode: 'midnight', hintsSeen: ['bubble'] } } });

  test('07 write desk dark with Contents, Margin, proof leaders', async ({ page }) => {
    await openAnnotatedLanterns(page);
    await assertTitlebarGeometry(page, 'write dark 1440');
    await assertNoHorizontalOverflow(page, 'write dark 1440');
    expect(await axe(page)).toEqual([]);
    await shot(page, 'polish-31-07-write-dark');
  });

  test.describe('light', () => {
    test.use({ colorScheme: 'light' });
    test('08 write desk light', async ({ page }) => {
      await openAnnotatedLanterns(page);
      await assertTitlebarGeometry(page, 'write light 1440');
      expect(await axe(page)).toEqual([]);
      await shot(page, 'polish-31-08-write-light');
    });
  });

  test.describe('high contrast', () => {
    test.use({ mockConfig: { seed: 'annotated', settings: { theme: 'high-contrast', sessionMode: 'midnight', hintsSeen: ['bubble'] } } });
    test('09 write desk high contrast', async ({ page }) => {
      await openAnnotatedLanterns(page);
      expect(await axe(page)).toEqual([]);
      await shot(page, 'polish-31-09-write-high-contrast');
    });
  });

  test.describe('Indonesian', () => {
    test.use({ locale: 'id-ID', mockConfig: { seed: 'annotated', settings: { sessionMode: 'midnight', hintsSeen: ['bubble'] } } });
    test('10 write desk id', async ({ page }) => {
      await openAnnotatedLanterns(page);
      await assertTitlebarGeometry(page, 'write id 1440');
      expect(await axe(page)).toEqual([]);
      await shot(page, 'polish-31-10-write-id');
    });
  });

  test('11–12 write desk narrow 1000x700 (Contents folded and open)', async ({ page }) => {
    await page.setViewportSize({ width: 1000, height: 700 });
    const u = await openSample(page);
    await openScene(page, 'Lanterns on the Water');
    await hideCaret(page);
    await assertTitlebarGeometry(page, 'write narrow 1000 contents open');
    await assertNoHorizontalOverflow(page, 'write narrow 1000 contents open');
    expect(await axe(page)).toEqual([]);
    await shot(page, 'polish-31-12-write-narrow-1000-contents');

    await page.keyboard.press('Control+Backslash');
    await expect(u.contentsToggle).toHaveAttribute('aria-expanded', 'false');
    await assertTitlebarGeometry(page, 'write narrow 1000 folded');
    await assertNoHorizontalOverflow(page, 'write narrow 1000 folded');
    await shot(page, 'polish-31-11-write-narrow-1000');
  });

  test('14 margin Details unfolded and date picker dark', async ({ page }) => {
    await page.clock.setFixedTime(new Date('2026-10-22T21:14:00+07:00'));
    const u = await openSample(page);
    await openScene(page, 'Platform at Dusk');
    await hideCaret(page);
    await page.keyboard.press('Control+Backslash');
    await expect(u.contentsToggle).toHaveAttribute('aria-expanded', 'false');
    await openDetails(page, { every: false });
    await notesSettled(page);
    const input = u.fieldInput('revised_on');
    await input.scrollIntoViewIfNeeded();
    await input.locator('xpath=..').getByTestId('date-picker-toggle').click();
    await expect(u.datePicker).toBeVisible();
    const calClear = await page.evaluate(() => {
      const pop = document.querySelector('[data-testid="date-picker"]')!.getBoundingClientRect();
      const hits = (el: Element | null) => {
        if (!el) return false;
        const r = el.getBoundingClientRect();
        return pop.left < r.right - 1 && pop.right > r.left + 1 && pop.top < r.bottom - 1 && pop.bottom > r.top + 1;
      };
      const revLabel = document.querySelector('[data-testid="inspector-field"][data-key="revised_on"] label');
      const ordLabel = document.querySelector('[data-testid="inspector-field"][data-key="story_order"] label');
      return !hits(revLabel) && !hits(ordLabel);
    });
    expect(calClear, 'date picker must not clip revised_on or story_order labels').toBe(true);
    expect(await axe(page)).toEqual([]);
    await shot(page, 'polish-31-14-margin-details-dark');
  });

  test.describe('margin details light', () => {
    test.use({ colorScheme: 'light' });
    test('15 margin Details unfolded and date picker light', async ({ page }) => {
      await page.clock.setFixedTime(new Date('2026-10-22T21:14:00+07:00'));
      const u = await openSample(page);
      await openScene(page, 'Platform at Dusk');
      await hideCaret(page);
      await page.keyboard.press('Control+Backslash');
      await expect(u.contentsToggle).toHaveAttribute('aria-expanded', 'false');
      await openDetails(page, { every: false });
      await notesSettled(page);
      const input = u.fieldInput('revised_on');
      await input.scrollIntoViewIfNeeded();
      await input.locator('xpath=..').getByTestId('date-picker-toggle').click();
      await expect(u.datePicker).toBeVisible();
      expect(await axe(page)).toEqual([]);
      await shot(page, 'polish-31-15-margin-details-light');
    });
  });

  test('16 comments, footnotes, and suggestion bar', async ({ page }) => {
    const u = await openAnnotatedLanterns(page);
    await page.keyboard.press('Control+Backslash');
    await expect(u.contentsToggle).toHaveAttribute('aria-expanded', 'false');
    const p = await pointOfText(page, 'dozens');
    await page.mouse.click(p.x, p.y);
    await expect(u.review.suggestionBar).toBeVisible();
    await notesSettled(page);
    expect(await axe(page)).toEqual([]);
    await shot(page, 'polish-31-16-comments-footnotes-suggestion');
  });

  test('17 empty desk state', async ({ page }) => {
    const u = await openSample(page);
    await expect(u.editorEmpty).toBeVisible();
    expect(await axe(page)).toEqual([]);
    await shot(page, 'polish-31-17-empty-desk');
  });

  test('19–20 inline popovers: FormatBubble and LinkPopover', async ({ page }) => {
    const u = await openAnnotatedLanterns(page);
    await selectByDrag(page, 'Paper lanterns');
    await expect(u.format.bubble).toBeVisible({ timeout: 500 });
    expect(await axe(page)).toEqual([]);
    await shot(page, 'polish-31-19-format-bubble');

    await u.format.btn('link').click();
    await expect(u.format.linkUrl).toBeFocused();
    await page.keyboard.type('https://example.org/lanterns');
    expect(await axe(page)).toEqual([]);
    await shot(page, 'polish-31-20-link-popover');
  });

  test('21–22 binder RowMenu with Status submenu, Trash, and inline rename', async ({ page }) => {
    const u = await openSample(page);
    await openScene(page, 'Toko Alat Tulis Kisaragi');
    await hideCaret(page);
    await u.node('Cap Pos').hover();
    await u.nodeMenu('Cap Pos').click();
    await u.menuItem('Move to trash').click();
    await expect(u.trashNode('Cap Pos')).toBeVisible();

    await u.node('Platform at Dusk').hover();
    await u.nodeMenu('Platform at Dusk').click();
    const statusSub = page.getByTestId('binder-menu-status');
    if (await statusSub.isVisible()) await statusSub.click();
    await expect(page.getByTestId('binder-menu-status-draft')).toBeVisible();
    expect(await axe(page)).toEqual([]);
    await shot(page, 'polish-31-21-binder-menu-trash');

    await page.keyboard.press('Escape');
    await u.node('Platform at Dusk').press('F2');
    await expect(u.renameInput).toBeFocused();
    expect(await axe(page)).toEqual([]);
    await shot(page, 'polish-31-22-binder-rename');
  });

  test('23 focus mode dark', async ({ page }) => {
    const u = await openSample(page);
    await openScene(page, 'Platform at Dusk');
    await hideCaret(page);
    await caretAfter(page, 'small and patient');
    await page.keyboard.press('Control+Period');
    await expect(u.app).toHaveAttribute('data-focus', 'true');
    expect(await axe(page)).toEqual([]);
    await shot(page, 'polish-31-23-focus-dark');
  });

  test.describe('focus light', () => {
    test.use({ colorScheme: 'light' });
    test('24 focus mode light', async ({ page }) => {
      const u = await openSample(page);
      await openScene(page, 'Platform at Dusk');
      await hideCaret(page);
      await caretAfter(page, 'small and patient');
      await page.keyboard.press('Control+Period');
      await expect(u.app).toHaveAttribute('data-focus', 'true');
      expect(await axe(page)).toEqual([]);
      await shot(page, 'polish-31-24-focus-light');
    });
  });
});

test.describe('Issue #31 — Beat chip, active revision, and empty book', () => {
  test.describe('revised', () => {
    test.use({ mockConfig: { seed: 'revised', settings: { sessionMode: 'midnight' } } });
    test('13 write desk with active revision round', async ({ page }) => {
      await openSample(page);
      await openScene(page, 'Lanterns on the Water');
      await hideCaret(page);
      await notesSettled(page);
      expect(await axe(page)).toEqual([]);
      await shot(page, 'polish-31-13-write-revised');
    });
  });

  test.describe('plot beat chip', () => {
    test.use({ mockConfig: { seed: 'plot', settings: { sessionMode: 'midnight' } } });
    test('13b write desk with beat chip', async ({ page }) => {
      await openSample(page);
      await openScene(page, 'Platform at Dusk');
      await hideCaret(page);
      await notesSettled(page);
      await expect(page.getByTestId('beat-chip')).toBeVisible();
      expect(await axe(page)).toEqual([]);
      await shot(page, 'polish-31-13b-write-beat');
    });
  });

  test.describe('empty book', () => {
    test.use({ mockConfig: { seed: 'empty' } });
    test('18 empty book state', async ({ page }) => {
      const u = await gotoWelcome(page);
      await mock.dialog(page, '/tmp/new-novel-parent');
      await u.welcomeTitle.fill('Harbour of Paper');
      await u.welcomeCreate.click();
      await expect(page.getByTestId('editor-empty-book')).toBeVisible();
      await expect(page.getByTestId('spine-manuscript')).toHaveAttribute('aria-current', 'true');
      expect(await axe(page)).toEqual([]);
      await shot(page, 'polish-31-18-empty-book');
    });
  });
});

test.describe('Issue #31 — Tablet portrait (825x1318)', () => {
  test.use({
    viewport: { width: 825, height: 1318 },
    userAgent: TABLET_UA,
    hasTouch: true,
    isMobile: true,
    mockConfig: { seed: 'annotated', settings: { sessionMode: 'midnight', hintsSeen: ['bubble'] } },
  });

  test('25–28 tablet portrait Write, Contents, Margin, Focus', async ({ page }) => {
    const u = await openMobileSample(page);
    await expect(page.locator('html')).toHaveAttribute('data-platform', 'android');
    await expect(page.locator('html')).toHaveAttribute('data-mobile-form', 'tablet');
    await openMobileScene(page, 'Lanterns on the Water');
    await hideCaret(page);
    await assertNoHorizontalOverflow(page, 'tablet portrait write');
    expect(await axe(page)).toEqual([]);
    await shot(page, 'polish-31-25-tablet-portrait-write');

    await openMobileContents(page);
    const indentOk = await page.evaluate(() => {
      const iconX = (title: string) => {
        const rows = [...document.querySelectorAll('[data-testid="binder-node"]')];
        const row = rows.find((r) => r.querySelector('[data-testid="binder-node-title"]')?.textContent?.trim() === title);
        return row?.querySelector('.ico')?.getBoundingClientRect().left ?? -1;
      };
      const part = iconX('Part One: Low Tide');
      const ch = iconX('Chapter 1: The Last Ferry');
      const scene = iconX('Platform at Dusk');
      return part > 0 && ch > part && scene > ch;
    });
    expect(indentOk, 'binder hierarchy must indent monotonically on tablet').toBe(true);
    expect(await axe(page)).toEqual([]);
    await shot(page, 'polish-31-26-tablet-portrait-contents');
    await page.getByTestId('mobile-contents-close').tap();

    await page.getByTestId('mobile-margin-toggle').tap();
    await expect(page.getByTestId('mobile-margin-sheet')).toBeVisible();
    expect(await axe(page)).toEqual([]);
    await shot(page, 'polish-31-27-tablet-portrait-margin');
    await page.getByTestId('mobile-margin-close').tap();

    await page.getByTestId('focus-toggle').tap();
    await expect(u.app).toHaveAttribute('data-focus', 'true');
    expect(await axe(page)).toEqual([]);
    await shot(page, 'polish-31-28-tablet-portrait-focus');
  });
});

test.describe('Issue #31 — Tablet landscape (1318x825)', () => {
  test.use({
    viewport: { width: 1318, height: 825 },
    userAgent: TABLET_UA,
    hasTouch: true,
    isMobile: false,
    mockConfig: { seed: 'annotated', settings: { sessionMode: 'midnight', hintsSeen: ['bubble'] } },
  });

  test('29–30 tablet landscape Write and Focus', async ({ page }) => {
    const u = await openMobileSample(page);
    await expect(page.locator('html')).toHaveAttribute('data-platform', 'android');
    await expect(page.locator('html')).toHaveAttribute('data-mobile-form', 'tablet-land');
    await expect(page.getByTestId('window-close')).toHaveCount(0);
    await u.node('Lanterns on the Water').tap();
    await expect(u.sceneTitle).toHaveText('Lanterns on the Water');
    await hideCaret(page);
    await notesSettled(page);
    await assertTitlebarGeometry(page, 'tablet landscape write');
    await assertNoHorizontalOverflow(page, 'tablet landscape write');
    expect(await axe(page)).toEqual([]);
    await shot(page, 'polish-31-29-tablet-landscape-write');

    await u.focusToggle.tap();
    await expect(u.app).toHaveAttribute('data-focus', 'true');
    expect(await axe(page)).toEqual([]);
    await shot(page, 'polish-31-30-tablet-landscape-focus');
  });
});
