import AxeBuilder from '@axe-core/playwright';
import type { Page, TestInfo } from '@playwright/test';

import { readFileSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

import { expect, test } from '../fixtures';
import { distinctFrames, frameContrast, frameStrip, startProbe, stopProbe } from '../helpers/frameStrip';
import { axe as axeCheck } from '../helpers/axe';
import { addSlot, chooseCandidate, onlyCulture, openFamilyFromRow } from '../helpers/family';
import { ipcMark, mock, waitForIpc } from '../helpers/ipc';
import { openPlan, openPlanEmpty, toStep, type StepNo } from '../helpers/plan';
import { addColumn, addPlotline, card as plotCard, cell as plotCell, dragCard, gridIdle, openPlot, openPlotEmpty, tid as ptid } from '../helpers/plot';
import { pickOption } from '../helpers/select';
import { MISSING_ASSET, caretLineText, paragraphAt } from '../helpers/images';
import { MOCK_SCRIV_SOURCE } from '../helpers/importOutline';
import { followBox, glassNote, themeCard, themeCards, themeCell, themeGrid, themeSection } from '../helpers/themes';
import { HEADER_Y, NOTE_BOXES_EXPR, caretIn, mentionLines } from '../helpers/notes';
import {
  CAST,
  caretAfter,
  caretOnMention,
  cardTitles,
  chooseFont,
  cmDoc,
  gotoWelcome,
  markedSection,
  notesSettled,
  openAnnotated,
  bubbleBox,
  openCompile,
  openCreateEntry,
  openDetails,
  openEntry,
  openBoard,
  openFontList,
  openHistory,
  openNames,
  openSample,
  openScene,
  openSearch,
  openSettings,
  openTemplatePicker,
  openRowMenu,
  openWriting,
  pointOfText,
  selectByDrag,
  selectText,
  setCaret,
  settled as pageSettled,
  showView,
  starName,
  ui,
} from '../helpers/ui';

const dynamic = (page: Page) => [
  page.locator('[data-testid="recent-item"] .rd'),
  ui(page).saveState,
  ui(page).toasts,
];

async function settle(page: Page) {
  await page.evaluate(() => document.fonts.ready);
  await page.mouse.move(0, 0);
  await page.waitForTimeout(450);
  await pageSettled(page);
  await page.evaluate(() => {
    for (const el of document.querySelectorAll<HTMLElement>('*')) if (el.scrollTop) el.scrollTo({ top: 0, behavior: 'instant' });
  });
  await page.waitForTimeout(100);
}

const PLATFORM_LINE3 = 'Rain drummed on the platform roof. Mara checked the timetable again, as if the ink might have changed.\n\n'.length + 5;

const hideCaret = (page: Page) => page.addStyleTag({ content: '.cm-cursorLayer { visibility: hidden !important; }' });

test.describe('screenshots', () => {
  test('welcome', async ({ page }) => {
    await gotoWelcome(page);
    await settle(page);
    await expect(page).toHaveScreenshot('welcome.png', { mask: dynamic(page) });
  });

  test('editor (Contents folded)', async ({ page }) => {
    const u = await openSample(page);
    await openScene(page, 'Platform at Dusk');
    await u.contentsToggle.click();
    await expect(u.contentsToggle).toHaveAttribute('aria-expanded', 'false');
    await settle(page);
    await expect(page).toHaveScreenshot('editor.png', { mask: dynamic(page) });
  });

  test('binder open', async ({ page }) => {
    const u = await openSample(page);
    await openScene(page, 'Toko Alat Tulis Kisaragi');
    await expect(u.contentsToggle).toHaveAttribute('aria-expanded', 'true');
    expect(await page.locator('#contents').evaluate((el) => el.scrollLeft)).toBe(0);
    await settle(page);
    await expect(page).toHaveScreenshot('binder-open.png', { mask: dynamic(page) });
  });

  test.describe('active-line mode', () => {
    test.use({ mockConfig: { settings: { formattingMarks: 'active-line' } } });
    test('editor with live styling (markup only on the caret line)', async ({ page }) => {
      const u = await openSample(page);
      await openScene(page, 'Lanterns on the Water');
      await page.keyboard.press('Control+Backslash');
      await expect(u.contentsToggle).toHaveAttribute('aria-expanded', 'false');
      await caretAfter(page, 'seven');
      await expect(u.line('seven')).toContainText('**seven**');
      const inactive = await page.evaluate(() =>
        [...document.querySelectorAll('[data-testid="editor-host"] .cm-line:not(.cm-activeLine)')].map((l) => l.textContent ?? ''),
      );
      expect(inactive.length).toBeGreaterThan(3);
      for (const text of inactive) expect(text).not.toMatch(/\*\*|^#|\* \* \*|\]\(|^> /);
      await expect(page.locator('.cm-scene-break')).toHaveCount(1);
      await settle(page);
      await expect(page).toHaveScreenshot('editor-live.png', { mask: dynamic(page) });
    });
  });

  test.describe('midnight session', () => {
    test.use({ mockConfig: { settings: { sessionMode: 'midnight' } } });

    test('focus mode', async ({ page }) => {
      const u = await openSample(page);
      await openScene(page, 'Platform at Dusk');
      await caretAfter(page, 'small and patient');
      await page.keyboard.press('Control+Period');
      await expect(u.app).toHaveAttribute('data-focus', 'true');
      await expect(u.focusProgress).toContainText('216 of 1,000 today');
      await settle(page);
      await expect(page).toHaveScreenshot('focus.png', { mask: dynamic(page) });
    });

    test('binder with statuses, labels, counts and the spine progress', async ({ page }) => {
      const u = await openSample(page);
      await openScene(page, 'Lanterns on the Water');
      await expect(u.spineProgress).toBeVisible();
      const tiles = await page.getByRole('treeitem').evaluateAll((rows) =>
        Object.fromEntries(
          rows.map((r) => [
            r.querySelector('[data-testid="binder-node-title"]')?.textContent?.trim(),
            [...(r.querySelector('.ico')?.classList ?? [])].find((c) => c.startsWith('c-')),
          ]),
        ),
      );
      expect(tiles).toMatchObject({
        'Platform at Dusk': 'c-koke',
        'Toko Alat Tulis Kisaragi': 'c-fuji',
        'Lanterns on the Water': 'c-ai',
        'Kai Returns': 'c-nezumi',
      });
      for (const title of ['Lanterns on the Water', 'Cap Pos']) await expect(u.labelMark(title)).toBeVisible();
      const fill = page.locator('[data-testid="spine-progress"] .sp-fill');
      await expect(fill).toBeVisible();
      expect(await fill.evaluate((el) => getComputedStyle(el, '::after').height)).not.toBe('0px');
      await settle(page);
      await expect(page).toHaveScreenshot('binder-status.png', { mask: dynamic(page) });
    });
  });

  test('settings sheet', async ({ page }) => {
    await openSample(page);
    await openScene(page, 'Platform at Dusk');
    await openSettings(page);
    await settle(page);
    await expect(page).toHaveScreenshot('settings.png', { mask: dynamic(page) });
  });

  test('help: Settings › Help ("How do I…?")', async ({ page }) => {
    await openSample(page);
    await openSettings(page, 'help');
    await expect(page.getByTestId('help-page')).toBeVisible();
    await expect(page.getByTestId('help-guide-open')).toHaveText('Open the guide');
    await expect(page.getByTestId('help-entry')).toHaveCount(41);
    await settle(page);
    await expect(page.getByTestId('settings-sheet')).toHaveScreenshot('help.png');
  });

  test.describe('help (light)', () => {
    test.use({ colorScheme: 'light' });

    test('help-light: Settings › Help on the light page', async ({ page }) => {
      await openSample(page);
      await openSettings(page, 'help');
      await expect(page.getByTestId('help-page')).toBeVisible();
      await settle(page);
      await expect(page.getByTestId('settings-sheet')).toHaveScreenshot('help-light.png');
    });
  });

  test('help-show-me: the ring on the shown control', async ({ page }) => {
    await page.emulateMedia({ reducedMotion: 'reduce' });
    await openSample(page);
    await openSettings(page, 'help');
    await page.clock.install();
    await page.clock.pauseAt(Date.now() + 5000);
    const details = page.locator('[data-testid="help-entry"][data-slug="new-scene"]');
    await details.locator('summary').click();
    await details.getByTestId('help-show').click();
    const target = page.getByTestId('new-scene');
    await expect(target).toHaveAttribute('data-show-ring', '');
    await page.clock.runFor(700);
    await page.waitForTimeout(600);
    await expect(target).toHaveAttribute('data-show-ring', '');
    await page.mouse.move(0, 0);
    await expect(page.getByTestId('contents')).toHaveScreenshot('help-show-me.png', { mask: dynamic(page) });
    await expect(target).toHaveAttribute('data-show-ring', '');
    await page.clock.runFor(1000);
    await expect(target).not.toHaveAttribute('data-show-ring', '');
  });

  test('help-show-me-view: the ring on the shown view’s title-bar tab', async ({ page }) => {
    await page.emulateMedia({ reducedMotion: 'reduce' });
    await openSample(page);
    await openSettings(page, 'help');
    await page.clock.install();
    await page.clock.pauseAt(Date.now() + 5000);
    const details = page.locator('[data-testid="help-entry"][data-slug="find-version-history"]');
    await details.locator('summary').click();
    await details.getByTestId('help-show').click();
    await expect(page.getByTestId('history-view')).toBeVisible();
    const target = page.getByTestId('spine-history');
    await expect(target).toHaveAttribute('data-show-ring', '');
    await expect(target).toBeFocused();
    await page.mouse.move(0, 0);
    await expect(page.locator('[data-chrome="spine"]')).toHaveScreenshot('help-show-me-view.png', { mask: dynamic(page) });
    await expect(target).toHaveAttribute('data-show-ring', '');
    await page.clock.runFor(1700);
    await expect(target).not.toHaveAttribute('data-show-ring', '');
  });

  test.describe('light theme', () => {
    test.use({ colorScheme: 'light' });

    test('editor (light)', async ({ page }) => {
      const u = await openSample(page);
      await openScene(page, 'Lanterns on the Water');
      await page.keyboard.press('Control+Backslash');
      await expect(u.contentsToggle).toHaveAttribute('aria-expanded', 'false');
      await expect(page.locator('html')).toHaveAttribute('data-theme', 'light');
      await settle(page);
      await expect(page).toHaveScreenshot('editor-light.png', { mask: dynamic(page) });
    });

    test('binder (light)', async ({ page }) => {
      await openSample(page);
      await openScene(page, 'Toko Alat Tulis Kisaragi');
      await expect(page.locator('html')).toHaveAttribute('data-theme', 'light');
      await settle(page);
      await expect(page).toHaveScreenshot('binder-light.png', { mask: dynamic(page) });
    });

    test('corkboard (light)', async ({ page }) => {
      await partBoard(page);
      await expect(page.locator('html')).toHaveAttribute('data-theme', 'light');
      await settle(page);
      await expect(page).toHaveScreenshot('corkboard-light.png', { mask: dynamic(page) });
    });

    test('history (light)', async ({ page }) => {
      const u = await openHistory(page, 'Platform at Dusk');
      await u.versionsOf('snapshot').filter({ hasText: 'Before the rooftop rewrite' }).click();
      await expect(u.compareIns).toHaveCount(2);
      await settle(page);
      await expect(page).toHaveScreenshot('history-light.png', { mask: dynamic(page) });
    });
  });

  test('corkboard: Part One, two chapter bands, four statuses, the VN badge, the open card', async ({ page }) => {
    const u = await partBoard(page);
    await mock.externalMetaEdit(page, (await mock.findId(page, 'Kai Returns'))!, { type: 'vn' });
    await expect(u.bands).toHaveCount(2);
    expect(new Set(await u.cards.evaluateAll((cs) => cs.map((c) => c.getAttribute('data-status'))))).toEqual(
      new Set(['todo', 'draft', 'revised', 'done']),
    );
    await expect(u.card('Kai Returns').getByTestId('card-vn')).toBeVisible();
    await expect(u.card('Lanterns on the Water').getByTestId('card-open-tag')).toBeVisible();
    await settle(page);
    await expect(page).toHaveScreenshot('corkboard.png', { mask: dynamic(page) });
  });

  test('outliner: default columns, sorted by words', async ({ page }) => {
    const u = await partBoard(page);
    await showView(page, 'outliner');
    await u.head('words').getByTestId('outliner-sort').click();
    await expect(u.head('words')).toHaveAttribute('aria-sort', 'ascending');
    await settle(page);
    await expect(page).toHaveScreenshot('outliner.png', { mask: dynamic(page) });
  });

  test('inspector: the Write view with every field type filled', async ({ page }) => {
    const u = await openSample(page);
    await openScene(page, 'Platform at Dusk');
    await page.keyboard.press('Control+Backslash');
    await expect(u.contentsToggle).toHaveAttribute('aria-expanded', 'false');
    await expect(u.inspector).toBeVisible();
    await openDetails(page);
    for (const key of ['pov', 'story_date', 'story_sort', 'location', 'tension', 'revised_on']) {
      await expect(u.fieldInput(key)).not.toHaveValue('');
    }
    await expect(u.fieldInput('mood')).toHaveAttribute('data-value', 'Sendu');
    await expect(u.colophon).toBeVisible();
    await settle(page);
    await expect(page).toHaveScreenshot('inspector.png', { mask: dynamic(page) });
  });

  test('collections: Contents with collections and a smart collection\'s corkboard', async ({ page }) => {
    const u = await openSample(page);
    await u.spineCollections.click();
    await u.collectionRow('Scenes with Kai').click();
    await expect.poll(() => cardTitles(page)).toEqual(['Cap Pos', 'Kai Returns']);
    await settle(page);
    await expect(page).toHaveScreenshot('collections.png', { mask: dynamic(page) });
  });

  test('collection editor (smart)', async ({ page }) => {
    const u = await openSample(page);
    await u.spineCollections.click();
    await u.collectionRow('Scenes with Kai').click();
    await u.boardEditSearch.click();
    await expect(u.collectionEditor).toBeVisible();
    await expect(u.ce.count).toContainText('2');
    await settle(page);
    await expect(page).toHaveScreenshot('collection-editor.png', { mask: dynamic(page) });
  });

  test('history: scene versions, a snapshot chosen, folded days, the inline compare', async ({ page }) => {
    const u = await openHistory(page, 'Platform at Dusk');
    await u.versionsOf('snapshot').filter({ hasText: 'Before the rooftop rewrite' }).click();
    await expect(u.compareView).toHaveAttribute('data-layout', 'inline');
    await expect(u.versionDayToggle.first()).toHaveAttribute('aria-expanded', 'false');
    await expect(u.compareIns).toHaveCount(2);
    await settle(page);
    await expect(page).toHaveScreenshot('history.png', { mask: dynamic(page) });
  });

  test('history: side by side', async ({ page }) => {
    const u = await openHistory(page, 'Platform at Dusk');
    await u.versionsOf('snapshot').filter({ hasText: 'First draft done' }).click();
    await u.compareLayout.click();
    await expect(u.compareView).toHaveAttribute('data-layout', 'side');
    await settle(page);
    await expect(page).toHaveScreenshot('history-side.png', { mask: dynamic(page) });
  });

  test('history: project scope with the changed scenes', async ({ page }) => {
    await page.emulateMedia({ reducedMotion: 'reduce' });
    const u = await openHistory(page);
    await expect(u.historyScope('project')).toBeChecked();
    await u.versionsOf('snapshot').filter({ hasText: 'First draft done' }).click();
    await expect(u.versionChanges).toBeVisible();
    await expect(u.compareView).toBeVisible();
    await settle(page);
    await expect(page).toHaveScreenshot('history-project.png', { mask: dynamic(page) });
  });

  test('writing: 30 days, two devices', async ({ page }) => {
    const u = await openHistory(page);
    await u.historyTab('writing').click();
    await expect(u.statsBars).toHaveCount(30);
    await settle(page);
    await expect(page).toHaveScreenshot('stats.png', { mask: dynamic(page) });
  });

  test('search: grouped results with a replacement preview', async ({ page }) => {
    const u = await openSample(page);
    await openScene(page, 'Platform at Dusk');
    await openSearch(page);
    await page.keyboard.type('ferry');
    await u.search.replace.click();
    await page.keyboard.type('boat');
    await expect(u.search.hits.locator('ins')).toHaveCount(2);
    await u.search.replace.blur();
    await settle(page);
    await expect(page).toHaveScreenshot('search.png', { mask: dynamic(page) });
  });

  test('conflict: mine | theirs side by side', async ({ page }) => {
    const u = await openSample(page);
    await mock.dropConflictOf(page, 'Platform at Dusk', 'syncthing');
    await u.spineHistory.click();
    await u.conflictRow('syncthing').click();
    await expect(u.conflictView.locator('ins')).toHaveCount(1);
    await settle(page);
    await expect(page).toHaveScreenshot('conflict.png', { mask: dynamic(page) });
  });

  test('conflict: merge by hand', async ({ page }) => {
    const u = await openSample(page);
    await mock.dropConflictOf(page, 'Platform at Dusk', 'syncthing');
    await u.spineHistory.click();
    await u.conflictRow('syncthing').click();
    await u.conflictMerge.click();
    await expect(u.conflictMergeText).toBeFocused();
    await u.conflictMergeText.blur();
    await settle(page);
    await expect(page).toHaveScreenshot('conflict-merge.png', { mask: dynamic(page) });
  });

  test('snapshot sheet', async ({ page }) => {
    const u = await openSample(page);
    await openScene(page, 'Platform at Dusk');
    await hideCaret(page);
    await page.keyboard.press('Control+Shift+S');
    await expect(u.snapshotTitle).toBeFocused();
    await page.keyboard.type('Before the ferry scene');
    await settle(page);
    await expect(page).toHaveScreenshot('snapshot-sheet.png', { mask: dynamic(page) });
  });
});

test.describe('screenshots (P1)', () => {
  for (const style of ['spaced', 'book'] as const) {
    test.describe(`editor-${style}`, () => {
      test.use({ mockConfig: { settings: { paragraphStyle: style } } });
      test(`editor in ${style} paragraphs (the same scene)`, async ({ page }) => {
        const u = await openSample(page);
        await openScene(page, 'Lanterns on the Water');
        await page.keyboard.press('Control+Backslash');
        await expect(u.contentsToggle).toHaveAttribute('aria-expanded', 'false');
        await expect(u.cmEditor).toHaveAttribute('data-paragraphs', style);
        await hideCaret(page);
        await setCaret(page, 0);
        await expect(u.paraGaps).toHaveCount(6);
        await expect(u.paraIndents).toHaveCount(style === 'book' ? 1 : 0);
        await settle(page);
        await expect(page).toHaveScreenshot(`editor-${style}.png`, { mask: dynamic(page) });
      });
    });
  }

  test('margin-details: Details unfolded', async ({ page }) => {
    const u = await openSample(page);
    await openScene(page, 'Platform at Dusk');
    await page.keyboard.press('Control+Backslash');
    await expect(u.contentsToggle).toHaveAttribute('aria-expanded', 'false');
    await openDetails(page, { every: false });
    await expect(page.getByTestId('inspector-field').first()).toBeVisible();
    await hideCaret(page);
    await settle(page);
    await expect(page).toHaveScreenshot('margin-details.png', { mask: dynamic(page) });
  });

  test('empty-desk: no scene open', async ({ page }) => {
    const u = await openSample(page);
    await expect(u.editorEmpty).toBeVisible();
    await settle(page);
    await expect(page).toHaveScreenshot('empty-desk.png', { mask: dynamic(page) });
  });

  test('empty-desk-book: a new project’s first screen points at the guide', async ({ page }) => {
    const u = await gotoWelcome(page);
    await mock.dialog(page, '/home/writer/kalem-projects');
    await u.welcomeTitle.fill('Buku Baru');
    await u.welcomeCreate.click();
    const empty = page.getByTestId('editor-empty-book');
    await expect(empty).toBeVisible();
    const order = await empty.evaluate((box) => [...box.querySelectorAll('button')].map((b) => b.getAttribute('data-testid')));
    expect(order).toEqual(['empty-write-first', 'empty-plan-first', 'empty-guide']);
    await expect(page.getByTestId('empty-guide')).toHaveText('New to Kalem? Open the guide');
    await settle(page);
    await expect(page).toHaveScreenshot('empty-desk-book.png', { mask: dynamic(page) });
  });

  test('spine-{section}: the unified rooms and the bookmark', async ({ page }) => {
    const u = await openSample(page);
    await openScene(page, 'Toko Alat Tulis Kisaragi');
    await expect(u.spineBookmark).toBeVisible();
    const spine = page.locator('nav.spine');
    const steps: [string, () => Promise<unknown>, () => Promise<void>][] = [
      ['manuscript', async () => {}, async () => expect(u.spineRoom('write')).toHaveAttribute('aria-current', 'page')],
      ['codex', () => u.spineRoom('codex').click(), async () => expect(u.spineRoom('codex')).toHaveAttribute('aria-current', 'page')],
      ['collections', () => u.spineRoom('board').click(), async () => expect(u.spineRoom('board')).toHaveAttribute('aria-current', 'page')],
      ['trash', () => u.spineRoom('plot').click(), async () => expect(u.spineRoom('plot')).toHaveAttribute('aria-current', 'page')],
      ['search', () => page.keyboard.press('Control+Shift+F'), async () => expect(u.spineSearch).toHaveAttribute('aria-pressed', 'true')],
      ['history', () => showView(page, 'history'), async () => expect(u.spineRoom('history')).toHaveAttribute('aria-current', 'page')],
    ];
    for (const [section, go, check] of steps) {
      await go();
      await check();
      await settle(page);
      await expect(spine).toHaveScreenshot(`spine-${section}.png`);
    }
  });

  for (const theme of ['dark', 'light'] as const) {
    test.describe(`settings-writing ${theme}`, () => {
      test.use({ colorScheme: theme });
      test(`Settings › Writing (${theme})`, async ({ page }) => {
        await openSample(page);
        await openScene(page, 'Platform at Dusk');
        const u = await openWriting(page);
        await waitForIpc(page, 'fonts_list');
        await expect(u.fontButton).toBeVisible();
        await u.settingsWriting.evaluate((el) => el.scrollIntoView({ block: 'start', behavior: 'instant' }));
        await page.mouse.move(0, 0);
        await page.evaluate(() => document.fonts.ready);
        await page.waitForTimeout(450);
        await expect(page).toHaveScreenshot(theme === 'dark' ? 'settings-writing.png' : 'settings-writing-light.png', { mask: dynamic(page) });
        await u.format.marks.evaluate((el) => el.scrollIntoView({ block: 'center', behavior: 'instant' }));
        await expect(u.format.marksRadio('never')).toBeChecked();
        await expect(u.format.marksRadio('active-line')).not.toBeChecked();
        await expect(u.format.marks).toBeInViewport();
        await page.mouse.move(0, 0);
        await page.waitForTimeout(250);
        await expect(page).toHaveScreenshot(theme === 'dark' ? 'settings-writing-marks.png' : 'settings-writing-marks-light.png', { mask: dynamic(page) });
      });
    });
  }

  test('font-picker: the dropdown open, filtered to "dejavu", a system font chosen', async ({ page }) => {
    await openSample(page);
    await openScene(page, 'Platform at Dusk');
    const u = await openWriting(page);
    await waitForIpc(page, 'fonts_list');
    await chooseFont(page, 'system:DejaVu Serif');
    await openFontList(page);
    await page.keyboard.type('dejavu');
    await expect(u.fontOption('system:FreeSerif')).toHaveCount(0);
    await expect(u.fontOptions).toHaveCount(3);
    await page.mouse.move(0, 0);
    await page.evaluate(() => document.fonts.ready);
    await page.waitForTimeout(450);
    await expect(page.getByTestId('settings-sheet')).toHaveScreenshot('font-picker.png');
  });

  test.describe('date-picker (id)', () => {
    test.use({ mockConfig: { settings: { locale: 'id', detailsOpen: true } } });
    test('the calendar of a date field, in Indonesian', async ({ page }) => {
      await page.clock.setFixedTime(new Date('2026-10-22T21:14:00+07:00'));
      await page.emulateMedia({ reducedMotion: 'reduce' });
      const u = await openSample(page);
      await openScene(page, 'Platform at Dusk');
      await page.keyboard.press('Control+Backslash');
      await expect(u.contentsToggle).toHaveAttribute('aria-expanded', 'false');
      const input = u.fieldInput('revised_on');
      await input.scrollIntoViewIfNeeded();
      await input.locator('xpath=..').getByTestId('date-picker-toggle').click();
      await expect(u.datePicker).toBeVisible();
      await expect(u.datePicker).toContainText('Oktober 2026');
      await hideCaret(page);
      await page.mouse.move(0, 0);
      await page.waitForTimeout(450);
      await expect(page).toHaveScreenshot('date-picker.png', { mask: dynamic(page) });
    });
  });
});

async function partBoard(page: Page) {
  await openSample(page);
  await openScene(page, 'Lanterns on the Water');
  return showView(page, 'corkboard');
}

const KNOWN_A11Y: Record<string, string> = {};

test.describe('accessibility (axe)', () => {
  async function axe(page: Page) {
    const res = await new AxeBuilder({ page }).withTags(['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa']).analyze();
    const violations = res.violations.map((v) => ({
      id: v.id,
      impact: v.impact,
      help: v.help,
      nodes: v.nodes.slice(0, 3).map((n) => n.target.join(' ')),
    }));
    for (const v of violations.filter((v) => KNOWN_A11Y[v.id])) {
      test.info().annotations.push({ type: 'known-a11y', description: `${v.id} (${v.nodes.join(', ')}): ${KNOWN_A11Y[v.id]}` });
    }
    return violations.filter((v) => !KNOWN_A11Y[v.id]);
  }

  test('welcome has no violations', async ({ page }) => {
    await gotoWelcome(page);
    expect(await axe(page)).toEqual([]);
  });

  test('focus mode has no violations', async ({ page }) => {
    const u = await openSample(page);
    await openScene(page, 'Platform at Dusk');
    await page.keyboard.press('Control+Period');
    await expect(u.app).toHaveAttribute('data-focus', 'true');
    await page.waitForTimeout(450);
    expect(await axe(page)).toEqual([]);
  });

  test('settings sheet has no violations', async ({ page }) => {
    await openSample(page);
    await openSettings(page);
    await page.waitForTimeout(450);
    expect(await axe(page)).toEqual([]);
  });

  test.describe('light theme', () => {
    test.use({ colorScheme: 'light' });
    test('write view and row menu (light) have no violations', async ({ page }) => {
      const u = await openSample(page);
      await openScene(page, 'Platform at Dusk');
      await expect(page.locator('html')).toHaveAttribute('data-theme', 'light');
      expect(await axe(page)).toEqual([]);
      await u.node('Cap Pos').hover();
      await u.nodeMenu('Cap Pos').click();
      await expect(page.getByRole('menu')).toBeVisible();
      expect(await axe(page)).toEqual([]);
    });
  });

  test('write view with Contents open has no violations', async ({ page }) => {
    await openSample(page);
    await openScene(page, 'Platform at Dusk');
    expect(await axe(page)).toEqual([]);
  });

  test('binder row menu has no violations', async ({ page }) => {
    const u = await openSample(page);
    await u.node('Cap Pos').hover();
    await u.nodeMenu('Cap Pos').click();
    await expect(page.getByRole('menu')).toBeVisible();
    expect(await axe(page)).toEqual([]);
  });

  test('corkboard has no violations', async ({ page }) => {
    await partBoard(page);
    await page.waitForTimeout(450);
    expect(await axe(page)).toEqual([]);
  });

  test('outliner with a cell editor open has no violations', async ({ page }) => {
    const u = await partBoard(page);
    await showView(page, 'outliner');
    const id = (await mock.findId(page, 'Cap Pos'))!;
    await u.cell(id, 'meta.pov').dblclick();
    await expect(u.outlinerEditor).toBeVisible();
    await page.waitForTimeout(450);
    expect(await axe(page)).toEqual([]);
  });

  test('write view with the Inspector has no violations', async ({ page }) => {
    const u = await openSample(page);
    await openScene(page, 'Platform at Dusk');
    await expect(u.inspector).toBeVisible();
    expect(await axe(page)).toEqual([]);
  });

  test('Contents with collections and the smart editor have no violations', async ({ page }) => {
    const u = await openSample(page);
    await u.spineCollections.click();
    await expect(u.collections).toBeVisible();
    await page.waitForTimeout(450);
    expect(await axe(page)).toEqual([]);
    await u.collectionNewSmart.click();
    await expect(u.collectionEditor).toBeVisible();
    await page.waitForTimeout(450);
    expect(await axe(page)).toEqual([]);
  });

  test.describe('light theme (M2)', () => {
    test.use({ colorScheme: 'light' });
    test('corkboard, outliner and Inspector (light) have no violations', async ({ page }) => {
      test.slow();
      const u = await partBoard(page);
      await expect(page.locator('html')).toHaveAttribute('data-theme', 'light');
      await page.waitForTimeout(450);
      expect(await axe(page)).toEqual([]);
      await showView(page, 'outliner');
      await page.waitForTimeout(450);
      expect(await axe(page)).toEqual([]);
      await showView(page, 'write');
      await expect(u.inspector).toBeVisible();
      await page.waitForTimeout(450);
      expect(await axe(page)).toEqual([]);
    });
  });

  test('History view: versions + inline compare, then side by side; snapshot sheet (M3)', async ({ page }) => {
    test.slow();
    const u = await openHistory(page, 'Platform at Dusk');
    await u.versionDayToggle.nth(1).click();
    await u.versionsOf('snapshot').filter({ hasText: 'Before the rooftop rewrite' }).click();
    await expect(u.compareView).toBeVisible();
    await page.waitForTimeout(300);
    expect(await axe(page)).toEqual([]);
    await u.compareLayout.click();
    await expect(u.compareView).toHaveAttribute('data-layout', 'side');
    await page.waitForTimeout(300);
    expect(await axe(page)).toEqual([]);
    await u.historyScope('project').check();
    await u.versionsOf('snapshot').filter({ hasText: 'First draft done' }).click();
    await expect(u.versionChanges).toBeVisible();
    await page.waitForTimeout(300);
    expect(await axe(page)).toEqual([]);
    await page.keyboard.press('Control+Shift+S');
    await expect(u.snapshotSheet).toBeVisible();
    await page.waitForTimeout(450);
    expect(await axe(page)).toEqual([]);
  });

  test('Writing tab, search panel with results and a replacement, conflict view and merge editor (M3)', async ({ page }) => {
    test.slow();
    const u = await openHistory(page, 'Platform at Dusk');
    await u.historyTab('writing').click();
    await expect(u.statsBars).toHaveCount(30);
    expect(await axe(page)).toEqual([]);
    await openSearch(page);
    await page.keyboard.type('ferry');
    await u.search.replace.click();
    await page.keyboard.type('boat');
    await expect(u.search.hits.locator('ins')).toHaveCount(2);
    await page.waitForTimeout(300);
    expect(await axe(page)).toEqual([]);
    await mock.dropConflictOf(page, 'Platform at Dusk', 'dropbox');
    await u.historyTab('conflicts').click();
    await u.conflictRow('dropbox').click();
    await expect(u.conflictView).toBeVisible();
    expect(await axe(page)).toEqual([]);
    await u.conflictMerge.click();
    await expect(u.conflictMergeText).toBeVisible();
    expect(await axe(page)).toEqual([]);
  });

  test.describe('light theme (M3)', () => {
    test.use({ colorScheme: 'light' });
    test('History view, Writing tab and search panel (light) have no violations', async ({ page }) => {
      test.slow();
      const u = await openHistory(page, 'Platform at Dusk');
      await u.versionsOf('snapshot').filter({ hasText: 'Before the rooftop rewrite' }).click();
      await expect(u.compareView).toBeVisible();
      await page.waitForTimeout(300);
      expect(await axe(page)).toEqual([]);
      await u.historyTab('writing').click();
      await expect(u.statsBars).toHaveCount(30);
      expect(await axe(page)).toEqual([]);
      await openSearch(page);
      await page.keyboard.type('ferry');
      await expect(u.search.hits).toHaveCount(2);
      await page.waitForTimeout(300);
      expect(await axe(page)).toEqual([]);
    });
  });

  test('known violations are still real (keeps KNOWN_A11Y honest)', async ({ page }) => {
    await openSample(page);
    await openScene(page, 'Platform at Dusk');
    await axe(page);
    const seen = new Set(test.info().annotations.filter((a) => a.type === 'known-a11y').map((a) => a.description!.split(' ')[0]));
    expect([...seen].sort(), 'a KNOWN_A11Y entry no longer occurs: delete it').toEqual(Object.keys(KNOWN_A11Y).sort());
  });
});

test.describe('motion', { tag: '@motion' }, () => {
  test('Contents sheet fold/unfold frame strips', async ({ page }, testInfo) => {
    const u = await openSample(page);
    await openScene(page, 'Platform at Dusk');
    await settle(page);
    const region = { x: 0, y: 0, width: 760, height: 360 };
    const SHEET_RUNNING = `document.getAnimations().filter((a) => {
      const t = a.effect?.target;
      return t?.closest?.('.app') && (a.playState === 'running' || a.playState === 'pending') && Number.isFinite(Number(a.effect.getComputedTiming().endTime));
    })`;
    const waitForStart = async () => {
      await page.waitForFunction(`(${SHEET_RUNNING}).length > 0`, undefined, { timeout: 10_000 });
    };
    const seek = (i: number, n: number) =>
      page.evaluate(
        ([expr, f]) => {
          const anims = new Function(`return (${expr});`)() as Animation[];
          for (const a of anims) {
            const t = (a.effect as KeyframeEffect).getComputedTiming();
            const end = Number(t.endTime);
            if (end > 0) a.currentTime = (f as number) * end;
          }
        },
        [SHEET_RUNNING, i / (n - 2)] as const,
      );
    const settleAnims = async () => {
      await pageSettled(page, 10_000);
      await page.evaluate(() => new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(() => r(null)))));
    };
    const opts = { frames: 10, intervalMs: 50, region, playbackRate: 0, waitForStart, settle: settleAnims, beforeFrame: seek };

    const close = await frameStrip(page, testInfo, 'contents-close', () => page.keyboard.press('Control+Backslash'), opts);
    await expect(u.contentsToggle).toHaveAttribute('aria-expanded', 'false');
    const open = await frameStrip(page, testInfo, 'contents-open', () => u.contentsToggle.click(), opts);
    await expect(u.contentsToggle).toHaveAttribute('aria-expanded', 'true');

    console.log(`frame strips: ${close.path} (${distinctFrames(close)} distinct), ${open.path} (${distinctFrames(open)} distinct)`);
    expect(distinctFrames(close)).toBeGreaterThanOrEqual(3);
    expect(distinctFrames(open)).toBeGreaterThanOrEqual(3);
  });

  test('focus mode enter/exit frame strips', async ({ page }, testInfo) => {
    test.slow();
    const u = await openSample(page);
    await openScene(page, 'Platform at Dusk');
    await caretAfter(page, 'small and patient');
    await hideCaret(page);
    await settle(page);
    const FOCUS_RUNNING = `document.getAnimations().filter((a) => {
      const t = a.effect?.target;
      return t?.closest?.('.app') && (a.playState === 'running' || a.playState === 'pending') && Number.isFinite(Number(a.effect.getComputedTiming().endTime));
    })`;
    const waitForStart = async () => {
      await page.waitForFunction(`(${FOCUS_RUNNING}).length > 0`, undefined, { timeout: 10_000 });
    };
    const seek = (i: number, n: number) =>
      page.evaluate(
        ([expr, f]) => {
          const anims = new Function(`return (${expr});`)() as Animation[];
          const w = window as unknown as { __focusDurations: number[] };
          w.__focusDurations ??= [];
          for (const a of anims) {
            const t = (a.effect as KeyframeEffect).getComputedTiming();
            const end = Number(t.endTime);
            w.__focusDurations.push(Number(t.duration) + Number(t.delay));
            if (end > 0) a.currentTime = (f as number) * end;
          }
        },
        [FOCUS_RUNNING, i / (n - 2)] as const,
      );
    const settleAnims = async () => {
      await pageSettled(page, 10_000);
      await page.evaluate(() => new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(() => r(null)))));
    };
    const opts = { frames: 12, intervalMs: 50, columns: 4, tileWidth: 400, playbackRate: 0, waitForStart, settle: settleAnims, beforeFrame: seek };

    const enter = await frameStrip(page, testInfo, 'focus-enter', () => page.keyboard.press('Control+Period'), opts);
    await expect(u.app).toHaveAttribute('data-focus', 'true');
    const exit = await frameStrip(page, testInfo, 'focus-exit', () => page.keyboard.press('Escape'), opts);
    await expect(u.app).toHaveAttribute('data-focus', 'false');

    console.log(`frame strips: ${enter.path} (${distinctFrames(enter)} distinct), ${exit.path} (${distinctFrames(exit)} distinct)`);
    const durations = await page.evaluate(() => (window as unknown as { __focusDurations: number[] }).__focusDurations ?? []);
    expect(durations.length, 'a focus transition ran').toBeGreaterThan(0);
    for (const d of durations) expect(d).toBeLessThanOrEqual(450);
    for (const strip of [enter, exit]) {
      expect(distinctFrames(strip)).toBeGreaterThanOrEqual(3);
      expect(strip.frames.at(-1)!.equals(strip.frames.at(-2)!), `${strip.path}: still moving at the end`).toBe(true);
    }
  });

  test('card settle (FLIP after a keyboard move) frame strip', async ({ page }, testInfo) => {
    const u = await partBoard(page);
    await hideCaret(page);
    await u.card('Platform at Dusk').focus();
    await settle(page);
    const band = (await u.band('Chapter 1: The Last Ferry').boundingBox())!;
    const region = { x: band.x, y: band.y, width: band.width, height: Math.min(band.height, 360) };
    const id = (await mock.findId(page, 'Platform at Dusk'))!;
    await startProbe(
      page,
      `(() => {
        const el = document.querySelector('[data-flip-id="${id}"]');
        const anims = document.getAnimations().filter((a) => a.effect && a.effect.target && a.effect.target.closest && a.effect.target.closest('[data-flip-id]'));
        return { x: el ? el.getBoundingClientRect().x : null, durations: anims.map((a) => a.effect.getTiming().duration) };
      })()`,
    );
    const strip = await frameStrip(page, testInfo, 'card-settle', () => page.keyboard.press('Alt+ArrowRight'), {
      frames: 20,
      intervalMs: 250,
      columns: 4,
      tileWidth: 400,
      playbackRate: 0.1,
      region,
    });
    await expect.poll(() => cardTitles(page, 'Chapter 1: The Last Ferry')).toEqual([
      'Toko Alat Tulis Kisaragi',
      'Platform at Dusk',
      'Lanterns on the Water',
    ]);
    const samples = await stopProbe<{ x: number | null; durations: number[] }>(page);
    console.log(`frame strips: ${strip.path} (${distinctFrames(strip)} distinct)`);
    expect(distinctFrames(strip)).toBeGreaterThanOrEqual(3);
    expect(strip.frames.at(-1)!.equals(strip.frames.at(-2)!), `${strip.path}: still moving at the end`).toBe(true);
    const xs = samples.map((s) => s.x).filter((x): x is number => x !== null);
    for (let i = 1; i < xs.length; i++) expect(xs[i], `x at sample ${i}: ${xs.slice(0, i + 1).join(', ')}`).toBeGreaterThanOrEqual(xs[i - 1] - 0.5);
    expect(xs.at(-1)!).toBeGreaterThan(xs[0] + 50);
    expect(new Set(xs.map((x) => Math.round(x))).size, 'in-between places').toBeGreaterThanOrEqual(4);
    const durations = samples.flatMap((s) => s.durations);
    expect(durations.length, 'a settle animation ran').toBeGreaterThan(0);
    for (const d of durations) expect(d).toBeLessThanOrEqual(280);
    for (const [i, c] of (await frameContrast(page, strip.frames)).entries()) expect(c, `frame #${i} is blank`).toBeGreaterThan(8);
  });

  test('view switch crossfade frame strip', async ({ page }, testInfo) => {
    await openSample(page);
    await openScene(page, 'Lanterns on the Water');
    await hideCaret(page);
    await settle(page);
    await startProbe(
      page,
      `(() => {
        const board = document.querySelector('[data-testid="corkboard"]');
        const write = document.querySelector('[data-testid="write-view"]');
        return {
          board: board ? Number(getComputedStyle(board).opacity) : null,
          write: write && write.checkVisibility() ? Number(getComputedStyle(write).opacity) : 0,
          cards: document.querySelectorAll('[data-testid="card"]').length,
        };
      })()`,
    );
    const strip = await frameStrip(page, testInfo, 'view-switch', () => page.keyboard.press('Control+2'), {
      frames: 16,
      intervalMs: 300,
      columns: 4,
      tileWidth: 400,
      playbackRate: 0.1,
    });
    await expect(ui(page).app).toHaveAttribute('data-view', 'corkboard');
    const samples = await stopProbe<{ board: number | null; write: number; cards: number }>(page);
    console.log(`frame strips: ${strip.path} (${distinctFrames(strip)} distinct)`);
    expect(distinctFrames(strip)).toBeGreaterThanOrEqual(3);
    expect(strip.frames.at(-1)!.equals(strip.frames.at(-2)!), `${strip.path}: still moving at the end`).toBe(true);
    const board = samples.map((s) => s.board).filter((o): o is number => o !== null);
    const between = new Set(board.filter((o) => o > 0.02 && o < 0.98).map((o) => o.toFixed(2)));
    expect(between.size, `board opacities: ${board.map((o) => o.toFixed(2)).join(' ')}`).toBeGreaterThanOrEqual(2);
    for (let i = 1; i < board.length; i++) expect(board[i]).toBeGreaterThanOrEqual(board[i - 1] - 0.01);
    expect(board.at(-1)).toBe(1);
    expect(samples.at(-1)!.cards).toBeGreaterThan(0);
    const write = samples.map((s) => s.write);
    for (let i = 1; i < write.length; i++) expect(write[i]).toBeLessThanOrEqual(write[i - 1] + 0.01);
    for (const [i, c] of (await frameContrast(page, strip.frames)).entries()) expect(c, `frame #${i} is blank`).toBeGreaterThan(8);
    const settled = await page.screenshot({ animations: 'allow', caret: 'initial', scale: 'css' });
    expect(settled.equals(strip.frames.at(-1)!), 'the last frame is the settled board').toBe(true);
  });

  test('Contents ↔ Search crossfade frame strip (M3)', async ({ page }, testInfo) => {
    await openSample(page);
    await openScene(page, 'Platform at Dusk');
    await hideCaret(page);
    await page.addStyleTag({ content: '#contents input { caret-color: transparent !important; }' });
    await settle(page);
    const region = (await page.getByTestId('contents').boundingBox())!;
    await startProbe(
      page,
      `(() => {
        const [contents, search] = document.querySelectorAll('#contents > .drawer-in');
        const durations = document.getAnimations()
          .filter((a) => (a.effect?.target)?.classList?.contains('drawer-in'))
          .map((a) => Number(a.effect.getTiming().duration) + Number(a.effect.getTiming().delay ?? 0));
        return { contents: Number(getComputedStyle(contents).opacity), search: Number(getComputedStyle(search).opacity), durations };
      })()`,
    );
    const strip = await frameStrip(page, testInfo, 'drawer-swap', () => page.keyboard.press('Control+Shift+F'), {
      frames: 12,
      intervalMs: 250,
      columns: 6,
      tileWidth: 240,
      playbackRate: 0.1,
      region,
    });
    await expect(ui(page).search.input).toBeFocused();
    const samples = await stopProbe<{ contents: number; search: number; durations: number[] }>(page);
    console.log(`frame strips: ${strip.path} (${distinctFrames(strip)} distinct)`);
    expect(distinctFrames(strip)).toBeGreaterThanOrEqual(3);
    expect(strip.frames.at(-1)!.equals(strip.frames.at(-2)!), `${strip.path}: still moving at the end`).toBe(true);
    const longest = Math.max(...samples.flatMap((s) => s.durations));
    expect(longest).toBeGreaterThan(0);
    expect(longest).toBeLessThanOrEqual(250);
    const search = samples.map((s) => s.search);
    const between = new Set(search.filter((o) => o > 0.02 && o < 0.98).map((o) => o.toFixed(2)));
    expect(between.size, `search opacities: ${search.map((o) => o.toFixed(2)).join(' ')}`).toBeGreaterThanOrEqual(2);
    for (let i = 1; i < search.length; i++) expect(search[i]).toBeGreaterThanOrEqual(search[i - 1] - 0.01);
    expect(search.at(-1)).toBe(1);
    const contents = samples.map((s) => s.contents);
    for (let i = 1; i < contents.length; i++) expect(contents[i]).toBeLessThanOrEqual(contents[i - 1] + 0.01);
    expect(contents.at(-1)).toBe(0);
    const contrast = await frameContrast(page, strip.frames);
    const floor = 0.6 * Math.min(contrast[0], contrast.at(-1)!);
    console.log(`drawer-swap contrast: ${contrast.map((c) => c.toFixed(1)).join(' ')}`);
    for (const [i, c] of contrast.entries()) expect(c, `frame #${i} is blank`).toBeGreaterThan(floor);
    const settled = await page.screenshot({ animations: 'allow', caret: 'initial', scale: 'css', clip: region });
    expect(settled.equals(strip.frames.at(-1)!), 'the last frame is the settled search panel').toBe(true);
  });

  test('compare pane fade-in frame strip (M3)', async ({ page }, testInfo) => {
    const u = await openHistory(page, 'Platform at Dusk');
    await u.historyScope('project').check();
    await expect(u.compareView).toHaveCount(0);
    await settle(page);
    await startProbe(
      page,
      `(() => {
        const c = document.querySelector('[data-testid="compare-view"]');
        return c ? Number(getComputedStyle(c).opacity) : null;
      })()`,
    );
    const strip = await frameStrip(page, testInfo, 'compare-in', () => u.versionsOf('snapshot').filter({ hasText: 'Before the rooftop rewrite' }).click(), {
      frames: 14,
      intervalMs: 250,
      columns: 4,
      tileWidth: 400,
      playbackRate: 0.1,
    });
    await expect(u.compareView).toBeVisible();
    const samples = (await stopProbe<number | null>(page)).filter((o): o is number => o !== null);
    console.log(`frame strips: ${strip.path} (${distinctFrames(strip)} distinct)`);
    expect(distinctFrames(strip)).toBeGreaterThanOrEqual(3);
    expect(strip.frames.at(-1)!.equals(strip.frames.at(-2)!), `${strip.path}: still moving at the end`).toBe(true);
    const between = new Set(samples.filter((o) => o > 0.02 && o < 0.98).map((o) => o.toFixed(2)));
    expect(between.size, `compare opacities: ${samples.map((o) => o.toFixed(2)).join(' ')}`).toBeGreaterThanOrEqual(2);
    for (let i = 1; i < samples.length; i++) expect(samples[i]).toBeGreaterThanOrEqual(samples[i - 1] - 0.01);
    expect(samples.at(-1)).toBe(1);
    for (const [i, c] of (await frameContrast(page, strip.frames)).entries()) expect(c, `frame #${i} is blank`).toBeGreaterThan(8);
    const settled = await page.screenshot({ animations: 'allow', caret: 'initial', scale: 'css' });
    expect(settled.equals(strip.frames.at(-1)!), 'the last frame is the settled compare').toBe(true);
  });

  test('Details unfold/fold frame strip (P1 #9)', async ({ page }, testInfo) => {
    const u = await openSample(page);
    await openScene(page, 'Platform at Dusk');
    await hideCaret(page);
    await setCaret(page, PLATFORM_LINE3);
    await expect(u.codexCard).toBeHidden();
    await settle(page);
    const margin = (await page.getByTestId('margin').boundingBox())!;
    const region = { x: margin.x - 8, y: margin.y, width: Math.min(margin.width + 16, 1440 - margin.x + 8), height: Math.min(margin.height, 820) };
    const probe = `(() => {
      const d = document.querySelector('[data-testid="margin-details"]');
      const col = document.querySelector('[data-testid="editor-host"]');
      const durations = document.getAnimations()
        .filter((a) => a.effect && a.effect.target && a.effect.target.closest && a.effect.target.closest('[data-testid="margin-details"]'))
        .map((a) => Number(a.effect.getTiming().duration) + Number(a.effect.getTiming().delay || 0));
      return { h: d ? d.getBoundingClientRect().height : 0, o: d ? Number(getComputedStyle(d).opacity) : 0, x: col.getBoundingClientRect().x, durations };
    })()`;
    const MARGIN_RUNNING = `document.getAnimations().filter((a) => {
      const t = a.effect?.target;
      return t?.closest?.('[data-testid="margin"]') && (a.playState === 'running' || a.playState === 'pending') && Number.isFinite(Number(a.effect.getComputedTiming().endTime));
    })`;
    const waitForStart = async () => {
      await page.waitForFunction(`(${MARGIN_RUNNING}).length > 0`, undefined, { timeout: 10_000 });
    };
    const seek = (i: number, n: number) =>
      page.evaluate(
        ([expr, f]) => {
          const anims = new Function(`return (${expr});`)() as Animation[];
          for (const a of anims) {
            const end = Number((a.effect as KeyframeEffect).getComputedTiming().endTime);
            if (end > 0) a.currentTime = (f as number) * end;
          }
        },
        [MARGIN_RUNNING, i / (n - 2)] as const,
      );
    const settleAnims = async () => {
      await pageSettled(page, 10_000);
      await page.evaluate(() => new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(() => r(null)))));
    };
    const opts = { frames: 18, intervalMs: 50, columns: 9, tileWidth: 180, playbackRate: 0, waitForStart, settle: settleAnims, beforeFrame: seek, region };
    await startProbe(page, probe);
    const strip = await frameStrip(page, testInfo, 'details-toggle', () => u.detailsToggle.click(), opts);
    await expect(u.details).toBeVisible();
    const open = await stopProbe<{ h: number; o: number; x: number; durations: number[] }>(page);
    console.log(`frame strips: ${strip.path} (${distinctFrames(strip)} distinct)`);
    expect(distinctFrames(strip)).toBeGreaterThanOrEqual(3);
    expect(strip.frames.at(-1)!.equals(strip.frames.at(-2)!), `${strip.path}: still moving at the end`).toBe(true);
    const hs = open.map((s) => s.h);
    for (let i = 1; i < hs.length; i++) expect(hs[i], `heights: ${hs.map((h) => h.toFixed(0)).join(' ')}`).toBeGreaterThanOrEqual(hs[i - 1] - 0.5);
    expect(new Set(hs.filter((h) => h > 1 && h < hs.at(-1)! - 1).map((h) => Math.round(h))).size, 'in-between heights').toBeGreaterThanOrEqual(2);
    const xs = open.map((s) => s.x);
    expect(Math.max(...xs) - Math.min(...xs), 'the text column\'s x').toBeLessThanOrEqual(0.5);
    const durations = open.flatMap((s) => s.durations);
    expect(durations.length, 'an unfold animation ran').toBeGreaterThan(0);
    for (const d of durations) expect(d).toBeLessThanOrEqual(250);
    const contrast = await frameContrast(page, strip.frames);
    const floor = 0.6 * Math.min(contrast[0], contrast.at(-1)!);
    for (const [i, c] of contrast.entries()) expect(c, `frame #${i} is blank`).toBeGreaterThan(floor);
    const settled = await page.screenshot({ animations: 'allow', caret: 'initial', scale: 'css', clip: region });
    expect(settled.equals(strip.frames.at(-1)!), 'the last frame is the settled margin').toBe(true);

    await startProbe(page, probe);
    const fold = await frameStrip(page, testInfo, 'details-fold', () => u.detailsToggle.click(), opts);
    await expect(u.details).toHaveCount(0);
    const shut = await stopProbe<{ h: number; o: number; x: number; durations: number[] }>(page);
    expect(distinctFrames(fold)).toBeGreaterThanOrEqual(3);
    const fh = shut.map((s) => s.h);
    for (let i = 1; i < fh.length; i++) expect(fh[i]).toBeLessThanOrEqual(fh[i - 1] + 0.5);
    expect(fh.at(-1)).toBe(0);
    const fx = shut.map((s) => s.x);
    expect(Math.max(...fx) - Math.min(...fx)).toBeLessThanOrEqual(0.5);
    for (const d of shut.flatMap((s) => s.durations)) expect(d).toBeLessThanOrEqual(250);
  });

  test.describe('reduced motion', () => {
    test.use({ contextOptions: { reducedMotion: 'reduce' } });

    async function freezeAnims(page: Page, quiet: () => Promise<boolean>) {
      await expect.poll(quiet, { timeout: 10_000 }).toBe(true);
      const cdp = await page.context().newCDPSession(page);
      await cdp.send('Animation.enable');
      const freeze = () => cdp.send('Animation.setPlaybackRate', { playbackRate: 0 });
      await freeze();
      return {
        freeze,
        restore: async () => {
          await cdp.send('Animation.setPlaybackRate', { playbackRate: 1 });
          await cdp.detach();
        },
      };
    }

    test('card moves and view switches run no animation (M2)', async ({ page }) => {
      const u = await partBoard(page);
      await page.waitForTimeout(600);
      const animations = () => page.evaluate(() => document.getAnimations().filter((a) => !(a.effect as KeyframeEffect | null)?.target || !((a.effect as KeyframeEffect).target as Element).closest?.('.cm-cursorLayer')).length);
      const anims = await freezeAnims(page, async () => (await animations()) === 0);
      await u.card('Platform at Dusk').focus();
      await anims.freeze();
      await page.keyboard.press('Alt+ArrowRight');
      await expect.poll(() => cardTitles(page, 'Chapter 1: The Last Ferry')).toEqual([
        'Toko Alat Tulis Kisaragi',
        'Platform at Dusk',
        'Lanterns on the Water',
      ]);
      expect(await animations()).toBe(0);
      await anims.freeze();
      await page.keyboard.press('Control+3');
      expect(await animations()).toBe(0);
      await anims.freeze();
      await page.keyboard.press('Control+1');
      expect(await animations()).toBe(0);
      await anims.restore();
    });

    test('focus mode and the Contents sheet switch without transitions', async ({ page }) => {
      const u = await openSample(page);
      await openScene(page, 'Platform at Dusk');
      await hideCaret(page);
      const running = () =>
        page.evaluate(() =>
          document
            .getAnimations()
            .filter((a) => a.playState === 'running')
            .map((a) => {
              const el = (a.effect as KeyframeEffect | null)?.target as Element | null;
              const name = (a as CSSTransition).transitionProperty ?? (a as CSSAnimation).animationName ?? '?';
              return { el, what: `${el?.tagName.toLowerCase()}.${[...(el?.classList ?? [])].join('.')} ${name}` };
            })
            .filter((a) => !a.el?.closest?.('.cm-cursorLayer'))
            .map((a) => a.what),
        );
      const anims = await freezeAnims(page, async () => (await running()).length === 0);
      await anims.freeze();
      await page.keyboard.press('Control+Period');
      expect(await running()).toEqual([]);
      await expect(u.app).toHaveAttribute('data-focus', 'true');
      await anims.freeze();
      await page.keyboard.press('Escape');
      expect(await running()).toEqual([]);
      await anims.freeze();
      await page.keyboard.press('Control+Backslash');
      expect(await running()).toEqual([]);
      await anims.restore();
    });

    test('the Contents ↔ Search swap and the compare pane run no animation (M3)', async ({ page }) => {
      const u = await openSample(page);
      await openScene(page, 'Platform at Dusk');
      await hideCaret(page);
      await page.waitForTimeout(600);
      const animations = () =>
        page.evaluate(() => document.getAnimations().filter((a) => !((a.effect as KeyframeEffect | null)?.target as Element | null)?.closest?.('.cm-cursorLayer')).length);
      const anims = await freezeAnims(page, async () => (await animations()) === 0);
      await anims.freeze();
      await page.keyboard.press('Control+Shift+F');
      await expect(u.search.input).toBeFocused();
      expect(await animations()).toBe(0);
      await page.keyboard.press('Escape');
      await showView(page, 'history');
      await page.waitForTimeout(100);
      await anims.freeze();
      await u.versionsOf('snapshot').first().click();
      await expect(u.compareView).toBeVisible();
      expect(await animations()).toBe(0);
      await anims.restore();
    });

    test('Details folds and unfolds with no animation (P1 #9)', async ({ page }) => {
      const u = await openSample(page);
      await openScene(page, 'Platform at Dusk');
      await hideCaret(page);
      await page.waitForTimeout(600);
      const animations = () =>
        page.evaluate(() => document.getAnimations().filter((a) => !((a.effect as KeyframeEffect | null)?.target as Element | null)?.closest?.('.cm-cursorLayer')).length);
      const anims = await freezeAnims(page, async () => (await animations()) === 0);
      await anims.freeze();
      await u.detailsToggle.click();
      await expect(u.details).toBeVisible();
      expect(await animations()).toBe(0);
      await anims.freeze();
      await u.detailsToggle.click();
      await expect(u.details).toHaveCount(0);
      expect(await animations()).toBe(0);
      await anims.freeze();
      await u.colophonItem('pov').click();
      await expect(u.fieldInput('pov')).toBeFocused();
      expect(await animations()).toBe(0);
      await anims.restore();
    });

    test('control: without reduced motion the same triggers animate', async ({ page }) => {
      await page.emulateMedia({ reducedMotion: 'no-preference' });
      const u = await openSample(page);
      await openScene(page, 'Platform at Dusk');
      await hideCaret(page);
      await page.waitForTimeout(600);
      const running = () =>
        page.evaluate(() =>
          document
            .getAnimations()
            .filter((a) => a.playState === 'running')
            .map((a) => (a.effect as KeyframeEffect | null)?.target as Element | null)
            .filter((el) => !el?.closest?.('.cm-cursorLayer'))
            .map((el) => `${el?.tagName.toLowerCase()}.${[...(el?.classList ?? [])].join('.')}`),
        );
      expect(await running(), 'quiet before any trigger').toEqual([]);
      const cdp = await page.context().newCDPSession(page);
      await cdp.send('Animation.enable');
      const freeze = () => cdp.send('Animation.setPlaybackRate', { playbackRate: 0 });
      const seenRunning = async (what: string, parts: string[]) => {
        try {
          await page.waitForFunction(
            (ps) =>
              document
                .getAnimations()
                .filter((a) => a.playState === 'running')
                .map((a) => (a.effect as KeyframeEffect | null)?.target as Element | null)
                .filter((el) => !el?.closest?.('.cm-cursorLayer'))
                .map((el) => `${el?.tagName.toLowerCase()}.${[...(el?.classList ?? [])].join('.')}`)
                .some((w) => (ps as string[]).some((p) => w.includes(p))),
            parts,
            { timeout: 10_000 },
          );
        } catch {
          throw new Error(`${what} (no running animation on ${parts.join(', ')} within 10 s)`);
        }
      };
      const settleAnims = async () => {
        await cdp.send('Animation.setPlaybackRate', { playbackRate: 1 });
        await pageSettled(page, 10_000);
        await freeze();
      };
      await freeze();
      await page.keyboard.press('Control+Period');
      await expect(u.app).toHaveAttribute('data-focus', 'true');
      await seenRunning('entering focus mode animates', ['.app', '.titlebar', '.write', '.main']);
      await settleAnims();
      await page.keyboard.press('Escape');
      await expect(u.app).toHaveAttribute('data-focus', 'false');
      await seenRunning('leaving focus mode animates', ['.app', '.titlebar', '.write', '.main']);
      await settleAnims();
      await page.keyboard.press('Control+Backslash');
      await seenRunning('folding Contents animates', ['.main', '.drawer', '.app']);
      await settleAnims();
      await page.keyboard.press('Control+Backslash');
      await settleAnims();
      await page.keyboard.press('Control+Shift+F');
      await expect(u.search.input).toBeFocused();
      await seenRunning('the Contents ↔ Search crossfade is seen', ['.drawer-in']);
      await settleAnims();
      await page.keyboard.press('Escape');
      await showView(page, 'history');
      await page.waitForTimeout(600);
      await u.versionsOf('snapshot').first().click();
      await expect(u.compareView).toBeVisible();
      await seenRunning('the compare fade-in is seen', ['section.compare']);
      await cdp.send('Animation.setPlaybackRate', { playbackRate: 1 });
      await cdp.detach();
    });
  });
});

async function sceneTemplates(page: Page) {
  await page.evaluate(async () => {
    const m = window.__kalemMock!;
    await m.backend.handle('template_save', { from: m.findId('Kai Returns')!, title: 'Night scene' });
    await m.backend.handle('template_save', { from: m.findId('Cap Pos')!, title: 'Letter' });
  });
}

async function contentsStill(page: Page) {
  const top = () => page.getByTestId('contents').locator('[data-sortable-scroll]').evaluate((el) => el.scrollTop).catch(() => -1);
  let last = await top();
  for (let still = 0; still < 3; ) {
    await page.waitForTimeout(100);
    const now = await top();
    still = now === last ? still + 1 : 0;
    last = now;
  }
}

async function namesScene(page: Page) {
  const u = await openSample(page);
  await openNames(page);
  await expect(u.names.rows).toHaveCount(20);
  await starName(page, u.names.rows.nth(1));
  await starName(page, u.names.rows.nth(4));
  const clash = (await u.names.rows.nth(6).getAttribute('data-display'))!;
  await mock.externalCodexEdit(page, `codex/characters/${clash}.md`, `---\nid: clashme1\ntitle: ${clash}\nkind: character\n---\n`);
  await expect(u.names.rows.nth(6).getByTestId('name-clash')).toBeVisible();
  await contentsStill(page);
  return u;
}

test.describe('screenshots (M4)', () => {
  test('codex-contents: Contents with the sample Codex', async ({ page }) => {
    const u = await openSample(page);
    await openScene(page, 'Lanterns on the Water');
    await settle(page);
    await u.spineCodex.click();
    await expect.poll(() => markedSection(page)).toBe('codex');
    await expect(u.codexRows).toHaveCount(7);
    await page.waitForTimeout(450);
    await expect(page.getByTestId('contents')).toHaveScreenshot('codex-contents.png');
  });

  for (const theme of ['dark', 'light'] as const) {
    test.describe(`codex-entry ${theme}`, () => {
      test.use({ colorScheme: theme });
      test(`codex-entry: Kai Asano on the Entry desk with fields and Appears in (${theme})`, async ({ page }) => {
        const u = await openSample(page);
        await openEntry(page, 'Kai Asano');
        await expect(u.appearsRows).toHaveCount(3);
        await hideCaret(page);
        await settle(page);
        await expect(page).toHaveScreenshot(theme === 'dark' ? 'codex-entry.png' : 'codex-entry-light.png', { mask: dynamic(page) });
      });
    });
  }

  test('mention-card: "Lanterns on the Water", dotted marks, the margin card under the synopsis, leader drawn', async ({ page }) => {
    const u = await openSample(page);
    await openScene(page, 'Lanterns on the Water');
    await hideCaret(page);
    await caretOnMention(page, CAST.mara);
    await expect(u.codexCard).toHaveAttribute('data-entry-id', CAST.mara);
    await expect(u.codexLeader).toHaveCount(1);
    await expect(u.marks().first()).toBeVisible();
    await page.mouse.move(0, 0);
    await page.waitForTimeout(500);
    await expect(page).toHaveScreenshot('mention-card.png', { mask: dynamic(page) });
  });

  test('mention-hover: the hover card over a mark (no margin: alpha.2 U6)', async ({ page }) => {
    await page.setViewportSize({ width: 1100, height: 820 });
    const u = await openSample(page);
    await openScene(page, 'Platform at Dusk');
    await hideCaret(page);
    await setCaret(page, 0);
    await settle(page);
    await u.marks(CAST.kai).first().hover();
    await expect(u.codexHover).toBeVisible();
    await page.waitForTimeout(400);
    await expect(page).toHaveScreenshot('mention-hover.png', { mask: dynamic(page) });
  });

  test('codex-create: the popover at a selection', async ({ page }) => {
    const u = await openSample(page);
    await openScene(page, 'Platform at Dusk');
    await hideCaret(page);
    await selectText(page, 'clerk');
    await openCreateEntry(page);
    await expect(u.codexCreateName).toHaveValue('clerk');
    await page.waitForTimeout(400);
    await expect(page).toHaveScreenshot('codex-create.png', { mask: dynamic(page) });
  });

  test('template-picker: two scene templates', async ({ page }) => {
    const u = await openSample(page);
    await sceneTemplates(page);
    await openTemplatePicker(page, 'Chapter 1: The Last Ferry');
    await expect(u.templateOptions).toHaveCount(2);
    await page.mouse.move(0, 0);
    await page.waitForTimeout(450);
    await expect(page).toHaveScreenshot('template-picker.png', { mask: dynamic(page) });
  });

  test('template-picker-empty: no scene template yet, the explainer with "Save … as a template" for the open scene', async ({ page }) => {
    const u = await openSample(page);
    await openScene(page, 'Cap Pos');
    await openTemplatePicker(page, 'Chapter 1: The Last Ferry');
    await expect(u.templateSaveOpen).toBeVisible();
    await page.mouse.move(0, 0);
    await page.waitForTimeout(450);
    await expect(page).toHaveScreenshot('template-picker-empty.png', { mask: dynamic(page) });
  });

  test('names: 20 names, two starred, one clash', async ({ page }) => {
    await namesScene(page);
    await page.mouse.move(0, 0);
    await page.waitForTimeout(450);
    await expect(page).toHaveScreenshot('names.png', { mask: dynamic(page) });
  });

  test.describe('names-id', () => {
    test.use({ mockConfig: { settings: { locale: 'id' } } });
    test('names-id: the Names view in Indonesian', async ({ page }) => {
      await namesScene(page);
      await page.mouse.move(0, 0);
      await page.waitForTimeout(450);
      await expect(page).toHaveScreenshot('names-id.png', { mask: dynamic(page) });
    });
  });

  test('settings-about: Settings › About › Sources', async ({ page }) => {
    const u = await openSample(page);
    await openSettings(page, 'about');
    await u.settingsAbout.evaluate((el) => el.scrollIntoView({ block: 'start', behavior: 'instant' }));
    await page.mouse.move(0, 0);
    await page.waitForTimeout(450);
    await expect(page.getByTestId('settings-sheet')).toHaveScreenshot('settings-about.png');
  });
});

test.describe('accessibility (axe, M4)', () => {
  async function axe(page: Page, include?: string) {
    let b = new AxeBuilder({ page }).withTags(['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa']);
    if (include) b = b.include(include);
    const res = await b.analyze();
    return res.violations.map((v) => `${v.id}: ${v.nodes.map((n) => n.target.join(' ')).join(', ')}`);
  }

  for (const theme of ['dark', 'light'] as const) {
    test.describe(theme, () => {
      test.use({ colorScheme: theme });
      test(`Contents with the Codex, the Entry desk, the margin card, the hover card (${theme})`, async ({ page }) => {
        test.slow();
        const u = await openSample(page);
        await openEntry(page, 'Kai Asano');
        await page.waitForTimeout(400);
        expect(await axe(page)).toEqual([]);
        await openScene(page, 'Lanterns on the Water');
        await caretOnMention(page, CAST.mara);
        await expect(u.codexCard).toBeVisible();
        await page.waitForTimeout(400);
        expect(await axe(page)).toEqual([]);
        await u.marks(CAST.mara).first().hover();
        await expect(page.getByTestId('codex-card-appears')).toBeVisible();
        expect(await axe(page, '[data-testid="codex-card"]')).toEqual([]);
        await page.setViewportSize({ width: 1100, height: 820 });
        await u.marks(CAST.mara).first().hover();
        await expect(u.codexHover).toBeVisible();
        expect(await axe(page, '[data-testid="codex-hover"]')).toEqual([]);
      });

      test(`the Names view with a shortlist, codex-create, the template picker, Settings › About (${theme})`, async ({ page }) => {
        test.slow();
        const u = await namesScene(page);
        expect(await axe(page)).toEqual([]);
        await page.keyboard.press('Control+1');
        await openScene(page, 'Platform at Dusk');
        await selectText(page, 'clerk');
        await openCreateEntry(page);
        expect(await axe(page, '[data-testid="codex-create"]')).toEqual([]);
        await page.keyboard.press('Escape');
        await sceneTemplates(page);
        await openTemplatePicker(page, 'Chapter 1: The Last Ferry');
        expect(await axe(page, '[data-testid="template-picker"]')).toEqual([]);
        await page.keyboard.press('Escape');
        await openSettings(page, 'about');
        await u.settingsAbout.scrollIntoViewIfNeeded();
        await page.waitForTimeout(300);
        expect(await axe(page, '[data-testid="settings-about"]')).toEqual([]);
      });
    });
  }
});

const CARD_BODY =
  [...Array(5).fill('The tide came in slowly over the flat stones, and nobody on the breakwater said a word for a long time.'), 'Kai stood up at last.', 'Nothing moved on the water.', 'Mara and Sumi laughed.'].join('\n\n') + '\n';

test.describe('motion (M4 #13)', { tag: '@motion' }, () => {
  async function cardScene(page: Page) {
    const u = await openSample(page);
    await mock.externalAdd(page, 'Chapter 1: The Last Ferry', 'Card Motion', CARD_BODY);
    await openScene(page, 'Card Motion');
    await hideCaret(page);
    await setCaret(page, 3);
    await expect(u.codexCard).toBeHidden();
    await settle(page);
    return u;
  }

  const cardProbe = `(() => {
    const c = document.querySelector('[data-testid="codex-card"]');
    const col = document.querySelector('[data-testid="editor-host"] .cm-content');
    // hidden (no mention under the caret): visibility hidden, not counted
    if (!c || getComputedStyle(c).visibility !== 'visible') return { o: null, top: null, x: col.getBoundingClientRect().x, durations: [] };
    // each running animation by what it moves: the fade-in keyframes (card-in) or a transition's property
    const durations = document.getAnimations()
      .filter((a) => a.effect && a.effect.target && a.effect.target.closest && a.effect.target.closest('[data-testid="codex-card"]'))
      .map((a) => [a.animationName || a.transitionProperty || '?', Number(a.effect.getTiming().duration) + Number(a.effect.getTiming().delay || 0)]);
    return { o: Number(getComputedStyle(c).opacity), top: c.getBoundingClientRect().top, x: col.getBoundingClientRect().x, durations };
  })()`;
  type Sample = { o: number | null; top: number | null; x: number; durations: [string, number][] };
  const checkDurations = (samples: Sample[]) => {
    const all = samples.flatMap((s) => s.durations);
    for (const [what, ms] of all) expect(ms, what).toBeLessThanOrEqual(what === 'top' ? 300 : what === 'transform' ? 250 : 200);
    return all;
  };

  test('codex-card.png: the card fades and slides in (≤ 200 ms), the text column still', async ({ page }, testInfo) => {
    const u = await cardScene(page);
    const margin = (await page.getByTestId('margin').boundingBox())!;
    const region = { x: margin.x - 40, y: margin.y, width: Math.min(margin.width + 48, 1440 - margin.x + 40), height: Math.min(margin.height, 900 - margin.y) };
    await startProbe(page, cardProbe);
    const strip = await frameStrip(page, testInfo, 'codex-card', () => caretOnMention(page, CAST.kai), { frames: 14, intervalMs: 200, columns: 7, tileWidth: 220, playbackRate: 0.1, region });
    await expect(u.codexCard).toBeVisible();
    const samples = await stopProbe<Sample>(page);
    console.log(`frame strips: ${strip.path} (${distinctFrames(strip)} distinct)`);
    expect(distinctFrames(strip)).toBeGreaterThanOrEqual(3);
    expect(strip.frames.at(-1)!.equals(strip.frames.at(-2)!), `${strip.path}: still moving at the end`).toBe(true);
    const os = samples.map((s) => s.o).filter((o): o is number => o !== null);
    for (let i = 1; i < os.length; i++) expect(os[i], `opacities: ${os.map((o) => o.toFixed(2)).join(' ')}`).toBeGreaterThanOrEqual(os[i - 1] - 0.01);
    expect(new Set(os.filter((o) => o > 0.02 && o < 0.98).map((o) => o.toFixed(2))).size, 'in-between opacities').toBeGreaterThanOrEqual(2);
    expect(os.at(-1)).toBe(1);
    const xs = samples.map((s) => s.x);
    expect(Math.max(...xs) - Math.min(...xs), "the text column's x").toBeLessThanOrEqual(0.5);
    expect(checkDurations(samples).some(([what]) => what.endsWith('card-in')), 'the fade-in ran').toBe(true);
    const contrast = await frameContrast(page, strip.frames);
    const floor = 0.6 * Math.min(contrast[0], contrast.at(-1)!);
    for (const [i, c] of contrast.entries()) expect(c, `frame #${i} is blank or a flash`).toBeGreaterThan(floor);
    const settled = await page.screenshot({ animations: 'allow', caret: 'initial', scale: 'css', clip: region });
    expect(settled.equals(strip.frames.at(-1)!), 'the last frame is the settled card').toBe(true);
  });

  test('codex-card-move.png: re-anchoring moves the top one way (≤ 300 ms, --ease)', async ({ page }, testInfo) => {
    const u = await cardScene(page);
    await caretOnMention(page, CAST.kai);
    await expect(u.codexCard).toBeVisible();
    await page.waitForTimeout(600);
    const margin = (await page.getByTestId('margin').boundingBox())!;
    const region = { x: margin.x - 40, y: margin.y, width: Math.min(margin.width + 48, 1440 - margin.x + 40), height: Math.min(margin.height, 900 - margin.y) };
    await startProbe(page, cardProbe);
    const strip = await frameStrip(page, testInfo, 'codex-card-move', () => caretOnMention(page, CAST.sumi), { frames: 16, intervalMs: 200, columns: 8, tileWidth: 200, playbackRate: 0.1, region });
    await expect(u.codexCard).toHaveAttribute('data-entry-id', CAST.sumi);
    const samples = await stopProbe<Sample>(page);
    console.log(`frame strips: ${strip.path} (${distinctFrames(strip)} distinct)`);
    expect(distinctFrames(strip)).toBeGreaterThanOrEqual(3);
    const tops = samples.map((s) => s.top).filter((t): t is number => t !== null);
    const down = tops.at(-1)! > tops[0];
    for (let i = 1; i < tops.length; i++) {
      if (down) expect(tops[i], `tops: ${tops.map((t) => t.toFixed(0)).join(' ')}`).toBeGreaterThanOrEqual(tops[i - 1] - 0.5);
      else expect(tops[i]).toBeLessThanOrEqual(tops[i - 1] + 0.5);
    }
    expect(new Set(tops.filter((t) => Math.abs(t - tops[0]) > 1 && Math.abs(t - tops.at(-1)!) > 1).map((t) => Math.round(t))).size, 'in-between places').toBeGreaterThanOrEqual(2);
    expect(checkDurations(samples).some(([what]) => what === 'top'), 'the top transition ran').toBe(true);
  });

  test.describe('reduced motion', () => {
    test.use({ contextOptions: { reducedMotion: 'reduce' } });
    test('the card appears, moves and hides with no animation', async ({ page }) => {
      const u = await cardScene(page);
      const animations = () =>
        page.evaluate(() => document.getAnimations().filter((a) => !((a.effect as KeyframeEffect | null)?.target as Element | null)?.closest?.('.cm-cursorLayer')).length);
      await caretOnMention(page, CAST.kai);
      await expect(u.codexCard).toBeVisible();
      expect(await animations()).toBe(0);
      await caretOnMention(page, CAST.sumi);
      await expect(u.codexCard).toHaveAttribute('data-entry-id', CAST.sumi);
      expect(await animations()).toBe(0);
      await setCaret(page, 3);
      await expect(u.codexCard).toBeHidden();
      expect(await animations()).toBe(0);
    });
  });
});

async function mockupKai(page: Page) {
  const u = await openSample(page);
  await openScene(page, 'Lanterns on the Water');
  await hideCaret(page);
  const doc = await cmDoc(page);
  const at = doc.indexOf('Kai Asano');
  expect(at === 0 || doc[at - 1] === '\n', '"Kai Asano" starts its line').toBe(true);
  await setCaret(page, at);
  await expect(u.codexCard).toHaveAttribute('data-entry-id', CAST.kai);
  await expect(u.synopsisNote).toBeVisible();
  await settle(page);
  await notesSettled(page);
  return u;
}

async function scrollUntilCard(page: Page) {
  for (let y = 100; y <= 800 && !(await ui(page).codexCard.isVisible()); y += 100) {
    await page.locator('[data-testid="write-view"] .scroller').evaluate((el, top) => (el.scrollTop = top), y);
    await notesSettled(page);
  }
  await expect(ui(page).codexCard).toBeVisible();
}

test.describe('screenshots (P1.5-margin)', () => {
  test.use({ mockConfig: { seed: 'mockup' } });

  test('margin-notes: the synopsis level with the title, the card at Kai Asano, both leaders', async ({ page }) => {
    const u = await mockupKai(page);
    await expect(u.leader()).toHaveCount(2);
    await expect(page).toHaveScreenshot('margin-notes.png', { mask: dynamic(page) });
  });

  test('margin-notes-hot: the pointer on the card', async ({ page }) => {
    const u = await mockupKai(page);
    await u.codexCard.hover();
    await expect(u.codexCard).toHaveAttribute('data-hot', 'true');
    await notesSettled(page);
    await page.waitForTimeout(300);
    await expect(page).toHaveScreenshot('margin-notes-hot.png', { mask: dynamic(page) });
  });

  test('margin-notes-details: Details unfolded, the card below it', async ({ page }) => {
    const u = await mockupKai(page);
    await openDetails(page);
    await page.mouse.move(0, 0);
    await notesSettled(page);
    await scrollUntilCard(page);
    await page.waitForTimeout(300);
    await expect(u.codexCard).toBeVisible();
    await expect(page).toHaveScreenshot('margin-notes-details.png', { mask: dynamic(page) });
  });

  test.describe('light', () => {
    test.use({ colorScheme: 'light' });
    test('margin-notes-light', async ({ page }) => {
      const u = await mockupKai(page);
      await expect(u.leader()).toHaveCount(2);
      await expect(page).toHaveScreenshot('margin-notes-light.png', { mask: dynamic(page) });
    });
  });
});

test.describe('motion (P1.5-margin #10)', { tag: '@motion' }, () => {
  test.use({ mockConfig: { seed: 'mockup' } });

  const moveProbe = `(() => {
    const c = document.querySelector('[data-testid="codex-card"]');
    const path = document.querySelector('[data-testid="codex-leader"]');
    const dot = document.querySelector('[data-testid="codex-leader-dot"]');
    const anims = document.getAnimations()
      .filter((a) => a.playState === 'running' && a.effect && a.effect.target && a.effect.target.closest && a.effect.target.closest('[data-testid="margin-notes"], [data-testid="margin-leaders"]'))
      .map((a) => [a.animationName || a.transitionProperty || '?', Number(a.effect.getTiming().duration) + Number(a.effect.getTiming().delay || 0)]);
    if (!c || getComputedStyle(c).visibility !== 'visible' || !path) return { top: null, anims };
    const m = path.getScreenCTM();
    const pt = (p) => ({ x: p.x * m.a + p.y * m.c + m.e, y: p.x * m.b + p.y * m.d + m.f });
    const start = pt(path.getPointAtLength(0));
    const end = pt(path.getPointAtLength(path.getTotalLength()));
    let d = null;
    if (dot) {
      const dm = dot.getScreenCTM();
      const ds = getComputedStyle(dot);
      const cx = parseFloat(ds.cx) || dot.cx.baseVal.value;
      const cy = parseFloat(ds.cy) || dot.cy.baseVal.value;
      d = { x: cx * dm.a + cy * dm.c + dm.e, y: cx * dm.b + cy * dm.d + dm.f };
    }
    const el = document.querySelector('[data-testid="editor-host"] .cm-content');
    const view = el && el.cmTile && el.cmTile.root && el.cmTile.root.view;
    const from = Number(c.getAttribute('data-from'));
    const co = view && view.coordsAtPos(Math.min(from + 1, view.state.doc.length), -1);
    return { top: c.getBoundingClientRect().top, start, end, dot: d, anchor: co ? (co.top + co.bottom) / 2 : null, anims };
  })()`;
  type MoveSample = { top: number | null; start?: { x: number; y: number }; end?: { x: number; y: number }; dot?: { x: number; y: number } | null; anchor?: number | null; anims: [string, number][] };

  const budget = (what: string) =>
    /^(top|d|cx|cy|transform)$/.test(what) ? 300 : /opacity$|fade|-in$|note-in|card-in/.test(what) && what !== 'stroke-opacity' ? 200 : /^(left|right|padding-right|stroke-opacity|r|color|background-color|fill|stroke)$/.test(what) ? 250 : 300;
  const checkBudgets = (samples: { anims: [string, number][] }[]) => {
    const all = samples.flatMap((s) => s.anims);
    for (const [what, ms] of all) expect(ms, `${what} ≤ ${budget(what)} ms`).toBeLessThanOrEqual(budget(what));
    return all;
  };

  test('margin-notes-move.png: the card moves between two mention lines, one way, the leader attached in every frame', async ({ page }, testInfo) => {
    const u = await mockupKai(page);
    const doc = await cmDoc(page);
    const tokio = doc.indexOf('Tokio');
    const margin = (await page.getByTestId('margin').boundingBox())!;
    const col = (await page.locator('[data-testid="editor-host"] .cm-content').boundingBox())!;
    const x = col.x + col.width - 20;
    const region = { x, y: 40, width: Math.min(margin.x + margin.width + 8, 1440) - x, height: 860 };
    await startProbe(page, moveProbe);
    const strip = await frameStrip(page, testInfo, 'margin-notes-move', () => setCaret(page, tokio + 1), { frames: 16, intervalMs: 200, columns: 8, tileWidth: 200, playbackRate: 0.1, region });
    await expect(u.codexCard).toHaveAttribute('data-entry-id', CAST.tokio);
    await notesSettled(page);
    const samples = await stopProbe<MoveSample>(page);
    console.log(`frame strips: ${strip.path} (${distinctFrames(strip)} distinct)`);
    expect(distinctFrames(strip)).toBeGreaterThanOrEqual(3);
    const shown = samples.filter((s) => s.top !== null);
    const tops = shown.map((s) => s.top!);
    const down = tops.at(-1)! > tops[0];
    for (let i = 1; i < tops.length; i++) {
      if (down) expect(tops[i], `tops: ${tops.map((t) => t.toFixed(0)).join(' ')}`).toBeGreaterThanOrEqual(tops[i - 1] - 0.5);
      else expect(tops[i], `tops: ${tops.map((t) => t.toFixed(0)).join(' ')}`).toBeLessThanOrEqual(tops[i - 1] + 0.5);
    }
    expect(new Set(tops.filter((t) => Math.abs(t - tops[0]) > 1 && Math.abs(t - tops.at(-1)!) > 1).map((t) => Math.round(t))).size, 'in-between places').toBeGreaterThanOrEqual(2);
    for (const [i, s] of shown.entries()) {
      expect(Math.abs(s.end!.y - (s.top! + HEADER_Y)), `frame ${i}: leader end ${s.end!.y.toFixed(1)} vs card top + 9 ${(s.top! + HEADER_Y).toFixed(1)}`).toBeLessThanOrEqual(4);
      if (s.dot) expect(Math.hypot(s.start!.x - s.dot.x, s.start!.y - s.dot.y), `frame ${i}: leader start at its dot`).toBeLessThanOrEqual(4);
    }
    const last = shown.at(-1)!;
    expect(Math.abs(last.start!.y - last.anchor!), 'settled: the leader starts at the new line').toBeLessThanOrEqual(4);
    const all = checkBudgets(samples);
    expect(all.some(([what]) => what === 'top'), `the top transition ran (${[...new Set(all.map((a) => a[0]))].join(', ')})`).toBe(true);
    await expect(u.leader('codex')).toHaveCount(1);
  });

  test('a fade ≤ 200 ms, hot ≤ 250 ms; scroll, resize, an edit and a size change apply at once (no top transition)', async ({ page }) => {
    const u = await mockupKai(page);
    const doc = await cmDoc(page);
    await setCaret(page, doc.indexOf('Below her'));
    await expect(u.codexCard).toBeHidden();
    await notesSettled(page);
    await startProbe(page, moveProbe);
    await setCaret(page, doc.indexOf('Kai Asano'));
    await expect(u.codexCard).toBeVisible();
    await page.waitForTimeout(400);
    let all = checkBudgets(await stopProbe<MoveSample>(page));
    const fades = all.filter(([what]) => /card-in$/.test(what));
    expect(fades.length, `the card faded in (${[...new Set(all.map((a) => a[0]))].join(', ')})`).toBeGreaterThan(0);
    for (const [, ms] of fades) expect(ms, 'card-in').toBeLessThanOrEqual(200);
    await startProbe(page, moveProbe);
    await u.codexCard.hover();
    await expect(u.codexCard).toHaveAttribute('data-hot', 'true');
    await page.waitForTimeout(350);
    await page.mouse.move(0, 0);
    await expect(u.codexCard).toHaveAttribute('data-hot', 'false');
    await page.waitForTimeout(350);
    all = all.concat(checkBudgets(await stopProbe<MoveSample>(page)));
    expect(all.length, 'something animated').toBeGreaterThan(0);
    const tops = (s: MoveSample[]) => s.flatMap((x) => x.anims).filter(([w]) => w === 'top' || w === 'd' || w === 'cy');
    await startProbe(page, moveProbe);
    await page.locator('[data-testid="write-view"] .scroller').evaluate((el) => (el.scrollTop = 90));
    await page.waitForTimeout(200);
    await page.setViewportSize({ width: 1300, height: 900 });
    await page.waitForTimeout(200);
    await page.setViewportSize({ width: 1440, height: 900 });
    await page.waitForTimeout(200);
    expect(tops(await stopProbe<MoveSample>(page)), 'scroll / resize: no move transition').toEqual([]);
    await page.locator('[data-testid="write-view"] .scroller').evaluate((el) => (el.scrollTop = 0));
    const kaiAt = (await cmDoc(page)).indexOf('Kai Asano');
    await setCaret(page, kaiAt + 1);
    await notesSettled(page);
    const before = (await u.codexCard.boundingBox())!.y;
    await startProbe(page, moveProbe);
    await page.evaluate((at) => {
      type View = { dispatch(tr: unknown): void };
      const view = (document.querySelector('[data-testid="editor-host"] .cm-content') as unknown as { cmTile: { root: { view: View } } }).cmTile.root.view;
      view.dispatch({ changes: { from: at, insert: 'The planks creaked.\n\n' }, userEvent: 'input.type' });
    }, kaiAt);
    await expect(u.codexCard).toHaveAttribute('data-entry-id', CAST.kai);
    await page.waitForTimeout(400);
    let probe = await stopProbe<MoveSample>(page);
    expect((await u.codexCard.boundingBox())!.y, 'the card moved with its line').toBeGreaterThan(before + 10);
    expect(tops(probe), 'an edit: no move transition').toEqual([]);
    await page.setViewportSize({ width: 1440, height: 1400 });
    await notesSettled(page);
    await expect(u.codexCard).toBeVisible();
    await startProbe(page, moveProbe);
    await u.detailsToggle.click();
    await expect(u.details).toBeVisible();
    await page.waitForTimeout(500);
    probe = await stopProbe<MoveSample>(page);
    expect(probe.filter((x) => x.top !== null).length, 'the card stayed visible').toBe(probe.length);
    expect(new Set(probe.map((x) => Math.round(x.top!))).size, 'the card moved below the unfolding Details').toBeGreaterThan(1);
    expect(tops(probe), 'Details unfolding: no move transition').toEqual([]);
  });

  test.describe('reduced motion', () => {
    test.use({ contextOptions: { reducedMotion: 'reduce' } });
    test('a move, a hot change and a Details fold run no animation on any note or leader', async ({ page }) => {
      const u = await mockupKai(page);
      const animations = () =>
        page.evaluate(() =>
          document
            .getAnimations()
            .filter((a) => ((a.effect as KeyframeEffect | null)?.target as Element | null)?.closest?.('[data-testid="margin-notes"], [data-testid="margin-leaders"]'))
            .map((a) => (a as CSSTransition).transitionProperty ?? (a as CSSAnimation).animationName ?? '?'),
        );
      const doc = await cmDoc(page);
      await startProbe(page, `document.getAnimations().filter((a) => a.effect && a.effect.target && a.effect.target.closest && a.effect.target.closest('[data-testid="margin-notes"], [data-testid="margin-leaders"]')).length`);
      await setCaret(page, doc.indexOf('Tokio') + 1);
      await expect(u.codexCard).toHaveAttribute('data-entry-id', CAST.tokio);
      expect(await animations(), 'a move').toEqual([]);
      await u.codexCard.hover();
      await expect(u.codexCard).toHaveAttribute('data-hot', 'true');
      expect(await animations(), 'a hot change').toEqual([]);
      await page.mouse.move(0, 0);
      await u.detailsToggle.click();
      await expect(u.details).toBeVisible();
      expect(await animations(), 'a Details fold').toEqual([]);
      await u.detailsToggle.click();
      await expect(u.details).toBeHidden();
      const counts = await stopProbe<number>(page);
      expect(Math.max(0, ...counts), 'no animation in any frame').toBe(0);
    });
  });
});

async function lanternSelection(page: Page) {
  const u = await openSample(page);
  await openScene(page, 'Lanterns on the Water');
  await hideCaret(page);
  await selectByDrag(page, 'Paper lanterns');
  await expect(u.format.bubble).toBeVisible({ timeout: 300 });
  expect((await bubbleBox(page))!.width).toBeGreaterThan(40);
  return u;
}

const PHRASE_NOW = 'Paper lanterns';

test.describe('screenshots (M5a)', () => {
  test.use({ mockConfig: { seed: 'mockup', settings: { hintsSeen: ['bubble'] } } });

  test('format-bubble: a phrase selected in "Lanterns on the Water", Bold pressed', async ({ page }) => {
    const u = await lanternSelection(page);
    await u.format.btn('bold').click();
    await expect(u.format.btn('bold')).toHaveAttribute('aria-pressed', 'true');
    expect(await cmDoc(page)).toContain(`**${PHRASE_NOW}**`);
    await expect(u.format.hint).toHaveCount(0);
    await settle(page);
    await expect(page).toHaveScreenshot('format-bubble.png', { mask: dynamic(page) });
  });

  test('editor-menu: the right-click menu over a selection', async ({ page }) => {
    const u = await lanternSelection(page);
    const at = await pointOfText(page, 'lanterns');
    await page.mouse.click(at.x, at.y, { button: 'right' });
    await expect(u.format.editorMenu).toBeVisible();
    await expect(u.format.editorMenuItem('bold')).toHaveAttribute('aria-checked', 'false');
    await expect(u.format.editorMenuItem('create-entry')).toBeVisible();
    await page.mouse.move(0, 0);
    await page.waitForTimeout(450);
    await expect(page).toHaveScreenshot('editor-menu.png', { mask: dynamic(page) });
  });

  test('format-menu: the title bar menu open over the Write desk', async ({ page }) => {
    const u = await lanternSelection(page);
    await u.format.menuOpen.click();
    await expect(u.format.menu).toBeVisible();
    await expect(u.format.menuItem('bold')).toBeVisible();
    await page.mouse.move(0, 0);
    await page.waitForTimeout(450);
    await expect(page).toHaveScreenshot('format-menu.png', { mask: dynamic(page) });
  });

  test('link-popover: the URL field under the selection', async ({ page }) => {
    const u = await lanternSelection(page);
    await u.format.btn('link').click();
    await expect(u.format.linkUrl).toBeFocused();
    await page.keyboard.type('https://example.org/lanterns', { delay: 10 });
    await expect(u.format.linkUrl).toHaveValue('https://example.org/lanterns');
    await expect(u.format.linkApply).toBeVisible();
    await page.mouse.move(0, 0);
    await page.waitForTimeout(450);
    await expect(page).toHaveScreenshot('link-popover.png', { mask: dynamic(page) });
  });

  test('compile-progress: reading n of N scenes, held', async ({ page }) => {
    await page.emulateMedia({ reducedMotion: 'reduce' });
    const u = await openSample(page);
    await openCompile(page);
    await mock.holdCompile(page);
    await u.compile.run.click();
    const total = await page.evaluate(() => window.__kalemMock!.backend.compileWalk({ kind: 'manuscript' }).docs.length);
    await expect(u.compile.progress).toHaveText(`Reading ${total} of ${total} scenes…`);
    await settle(page);
    await expect(page).toHaveScreenshot('compile-progress.png', { mask: dynamic(page) });
    await mock.releaseCompile(page);
    await expect(u.compile.sheet).toBeHidden();
  });

  test('binder-excluded: Contents with "Cap Pos" left out of the compile', async ({ page }) => {
    const u = await openSample(page);
    await openScene(page, 'Toko Alat Tulis Kisaragi');
    await openRowMenu(page, 'Cap Pos');
    await u.compile.menuInclude.click();
    await expect(u.node('Cap Pos')).toHaveAttribute('data-compile', 'false');
    await expect(u.compile.excludedRows).toHaveCount(1);
    await settle(page);
    await expect(u.contents).toHaveScreenshot('binder-excluded.png');
  });
});

test.describe('screenshots (M5a, no preset)', () => {
  test.use({ mockConfig: { seed: 'mockup' } });
  test('format-bubble-hint: the first bubble on a device carries the hint', async ({ page }) => {
    const u = await lanternSelection(page);
    await expect(u.format.hint).toBeVisible();
    await settle(page);
    await expect(page).toHaveScreenshot('format-bubble-hint.png', { mask: dynamic(page) });
  });
});

for (const theme of ['dark', 'light'] as const) {
  test.describe(`compile-sheet ${theme}`, () => {
    test.use({ colorScheme: theme });
    test(`compile-sheet: the PDF preset (${theme})`, async ({ page }) => {
      const u = await openSample(page);
      await openScene(page, 'Platform at Dusk');
      await openCompile(page);
      await expect(u.compile.format('pdf')).toBeChecked();
      await expect(u.compile.scopeCount).toContainText('scenes');
      await hideCaret(page);
      await settle(page);
      await expect(page).toHaveScreenshot(theme === 'dark' ? 'compile-sheet.png' : 'compile-sheet-light.png', { mask: dynamic(page) });
    });
  });
}

test.describe('accessibility (axe, M5a)', () => {
  test.use({ mockConfig: { seed: 'mockup' } });

  for (const theme of ['dark', 'light'] as const) {
    test.describe(theme, () => {
      test.use({ colorScheme: theme });

      test(`the bubble with and without the hint, the link popover, the editor menu, the Format menu (${theme})`, async ({ page }) => {
        test.slow();
        const u = await lanternSelection(page);
        await expect(u.format.hint).toBeVisible();
        await page.waitForTimeout(300);
        expect(await axeCheck(page, '[data-testid="format-bubble"]')).toEqual([]);
        await u.format.btn('link').click();
        await expect(u.format.linkPopover).toBeVisible();
        expect(await axeCheck(page, '[data-testid="link-popover"]')).toEqual([]);
        await page.keyboard.press('Escape');
        await expect(u.format.linkPopover).toBeHidden();
        await page.reload();
        await u.recent('Kapal Lentera').click();
        await openScene(page, 'Lanterns on the Water');
        await selectByDrag(page, PHRASE_NOW);
        await expect(u.format.bubble).toBeVisible({ timeout: 300 });
        await expect(u.format.hint).toHaveCount(0);
        await page.waitForTimeout(300);
        expect(await axeCheck(page, '[data-testid="format-bubble"]')).toEqual([]);
        const at = await pointOfText(page, 'lanterns');
        await page.mouse.click(at.x, at.y, { button: 'right' });
        await expect(u.format.editorMenu).toBeVisible();
        expect(await axeCheck(page, '[data-testid="editor-menu"]')).toEqual([]);
        await page.keyboard.press('Escape');
        await u.format.menuOpen.click();
        await expect(u.format.menu).toBeVisible();
        expect(await axeCheck(page, '[data-testid="format-menu"]')).toEqual([]);
      });

      test(`Settings › Writing with the marks group, Contents with an excluded row (${theme})`, async ({ page }) => {
        const u = await openSample(page);
        await openScene(page, 'Platform at Dusk');
        await openWriting(page);
        await u.format.marks.scrollIntoViewIfNeeded();
        await page.waitForTimeout(300);
        expect(await axeCheck(page, '[data-testid="settings-writing"]')).toEqual([]);
        await page.keyboard.press('Escape');
        await openRowMenu(page, 'Cap Pos');
        await u.compile.menuInclude.click();
        await expect(u.compile.excludedRows).toHaveCount(1);
        await page.waitForTimeout(300);
        expect(await axeCheck(page, '[data-testid="contents"]')).toEqual([]);
      });

      test(`the Compile sheet for each format, in progress and with an error (${theme})`, async ({ page, guard }) => {
        test.slow();
        guard.allow(/compile rejected/);
        const u = await openSample(page);
        await openCompile(page);
        for (const f of ['pdf', 'md', 'html', 'docx', 'epub'] as const) {
          await u.compile.format(f).check();
          await page.waitForTimeout(250);
          expect(await axeCheck(page, '[data-testid="compile-sheet"]'), `format ${f}`).toEqual([]);
        }
        await u.compile.format('pdf').check();
        await mock.holdCompile(page);
        await u.compile.run.click();
        await expect(u.compile.progress).toBeVisible();
        await page.waitForTimeout(250);
        expect(await axeCheck(page, '[data-testid="compile-sheet"]'), 'in progress').toEqual([]);
        await mock.releaseCompile(page);
        await expect(u.compile.sheet).toBeHidden();
        await openCompile(page);
        await mock.failNext(page, 'compile', 'io', 'disk full');
        await u.compile.run.click();
        await expect(u.compile.error).toBeVisible();
        await page.waitForTimeout(250);
        expect(await axeCheck(page, '[data-testid="compile-sheet"]'), 'with an error').toEqual([]);
      });
    });
  }
});

test.describe('motion (M5a #30)', { tag: '@motion' }, () => {
  test.use({ mockConfig: { seed: 'mockup', settings: { hintsSeen: ['bubble'] } } });

  const BUBBLE_PROBE = `(() => {
    const b = document.querySelector('[data-testid="format-bubble"]');
    if (!b || !b.checkVisibility()) return { o: null, top: null, durations: [], running: 0, t: performance.now() };
    const anims = b.getAnimations({ subtree: true });
    const durations = anims.map((a) => Number(a.effect.getTiming().duration) + Number(a.effect.getTiming().delay || 0));
    return { o: Number(getComputedStyle(b).opacity), top: b.getBoundingClientRect().top, durations, running: anims.filter((a) => a.playState === 'running').length, t: performance.now() };
  })()`;
  type Sample = { o: number | null; top: number | null; durations: number[]; running: number; t: number };

  async function runBubbleStrip(page: Page, testInfo: TestInfo, opts: { css?: string; settleTimeout?: number } = {}) {
    const u = await openSample(page);
    await openScene(page, 'Lanterns on the Water');
    await hideCaret(page);
    if (opts.css) await page.addStyleTag({ content: opts.css });
    const e = await selectByDrag(page, 'Paper lanterns', 0, { release: false });
    await expect(u.format.bubble).toBeHidden();
    const region = { x: Math.max(0, e.from.x - 160), y: Math.max(0, e.from.y - 90), width: 480, height: 130 };
    await startProbe(page, BUBBLE_PROBE);
    const settle = async () => {
      try {
        await page.waitForFunction(
          () => {
            const b = document.querySelector('[data-testid="format-bubble"]');
            return !!b && b.getAnimations({ subtree: true }).every((a) => a.playState === 'finished');
          },
          null,
          { timeout: opts.settleTimeout ?? 5_000 },
        );
      } catch (err) {
        throw new Error(`the bubble's animations never settle: ${String(err).split('\n')[0]}`);
      }
      await page.evaluate(() => new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(() => r(null)))));
    };
    const seek = (i: number, n: number) =>
      page.evaluate((f) => {
        const b = document.querySelector('[data-testid="format-bubble"]');
        for (const a of b?.getAnimations({ subtree: true }) ?? []) {
          const t = a.effect!.getComputedTiming();
          const end = Number.isFinite(Number(t.endTime)) ? Number(t.endTime) : Number(t.duration) + Number(t.delay);
          a.currentTime = f * end;
        }
      }, (0.9 * i) / (n - 2));
    const strip = await frameStrip(page, testInfo, 'format-bubble', () => page.mouse.up(), { frames: 10, intervalMs: 70, columns: 5, tileWidth: 300, region, playbackRate: 0, settle, beforeFrame: seek });
    await expect(u.format.bubble).toBeVisible();
    const samples = (await stopProbe<Sample>(page)).filter((s) => s.o !== null);
    const contrast = await frameContrast(page, strip.frames);
    const settled = await page.screenshot({ animations: 'allow', caret: 'initial', scale: 'css', clip: region });
    return { samples, strip, contrast, settled };
  }

  function bubbleStripProblems({ samples, strip, contrast, settled }: Awaited<ReturnType<typeof runBubbleStrip>>): string[] {
    const out: string[] = [];
    if (samples.length <= 3) out.push(`only ${samples.length} probe samples`);
    const ops = samples.map((s) => s.o!);
    for (let i = 1; i < ops.length; i++) if (ops[i] < ops[i - 1] - 0.001) out.push(`opacity falls: ${ops.join(' ')}`);
    const between = new Set(ops.filter((o) => o > 0.02 && o < 0.98).map((o) => o.toFixed(2))).size;
    if (between < 2) out.push(`in-between opacities: ${between} (< 2): ${ops.join(' ')}`);
    if (ops.at(-1) !== 1) out.push(`the bubble ends at opacity ${ops.at(-1)}`);
    const tops = samples.map((s) => s.top!);
    if (Math.max(...tops) - Math.min(...tops) > 4) out.push(`top moves more than 4 px: ${tops.map((t) => t.toFixed(1)).join(' ')}`);
    const dir = Math.sign(tops.at(-1)! - tops[0]);
    for (let i = 1; i < tops.length; i++) if (dir && Math.sign(tops[i] - tops[i - 1]) * dir < 0) out.push('top moves both ways');
    const durations = samples.flatMap((s) => s.durations);
    if (durations.length === 0) out.push('the bubble does not animate (no animation seen)');
    for (const d of durations) if (d > 150) out.push(`duration bound: an animation lasts ${d} ms (> 150)`);
    if (distinctFrames(strip) < 2) out.push('fewer than 2 distinct frames');
    const floor = 0.6 * Math.min(contrast[0], contrast.at(-1)!);
    contrast.forEach((c, i) => c <= floor && out.push(`frame #${i} is blank`));
    if (samples.at(-1)!.running !== 0) out.push(`${samples.at(-1)!.running} animation(s) still running at the last probe sample`);
    if (!strip.frames.at(-1)!.equals(settled)) out.push('the last frame is not the settled bubble');
    return out;
  }

  test('format-bubble.png strip: opacity rises through ≥ 2 in-between values, ≤ 150 ms, the top moves ≤ 4 px one way, no blank frame, a last frame taken only once every bubble animation has finished', async ({ page }, testInfo) => {
    expect(bubbleStripProblems(await runBubbleStrip(page, testInfo))).toEqual([]);
  });

  test('control: a bubble that fades for 400 ms is reported (the duration bound)', async ({ page }, testInfo) => {
    const problems = bubbleStripProblems(
      await runBubbleStrip(page, testInfo, { css: '[data-testid="format-bubble"], [data-testid="format-bubble"] *{animation-duration:400ms!important;transition-duration:400ms!important}' }),
    );
    expect(problems.join('\n')).toContain('duration bound');
  });

  test('control: a bubble animation that never ends makes the strip fail with "never settle"', async ({ page }, testInfo) => {
    await expect(
      runBubbleStrip(page, testInfo, { css: '[data-testid="format-bubble"], [data-testid="format-bubble"] *{animation-iteration-count:infinite!important}', settleTimeout: 1_500 }),
    ).rejects.toThrow(/never settle/);
  });

  test('control: a bubble with no animation is reported (no in-between opacities)', async ({ page }, testInfo) => {
    const problems = bubbleStripProblems(await runBubbleStrip(page, testInfo, { css: '[data-testid="format-bubble"], [data-testid="format-bubble"] *{animation:none!important;transition:none!important}' }));
    expect(problems.join('\n')).toContain('in-between opacities');
  });

  test('control: without reduced motion the bubble does animate', async ({ page }) => {
    const u = await openSample(page);
    await openScene(page, 'Lanterns on the Water');
    await selectByDrag(page, 'Paper lanterns', 0, { release: false });
    await startProbe(page, `document.querySelector('[data-testid="format-bubble"]')?.getAnimations({ subtree: true }).length ?? 0`);
    await page.mouse.up();
    await expect(u.format.bubble).toBeVisible();
    expect(Math.max(...(await stopProbe<number>(page))), 'the bubble ran an animation').toBeGreaterThan(0);
  });

  test.describe('reduced motion', () => {
    test.use({ contextOptions: { reducedMotion: 'reduce' } });
    test('the bubble appears with no animation', async ({ page }) => {
      const u = await openSample(page);
      await openScene(page, 'Lanterns on the Water');
      await selectByDrag(page, 'Paper lanterns', 0, { release: false });
      await startProbe(page, `document.querySelector('[data-testid="format-bubble"]')?.getAnimations({ subtree: true }).length ?? 0`);
      await page.mouse.up();
      await expect(u.format.bubble).toBeVisible();
      await page.waitForTimeout(300);
      expect(Math.max(0, ...(await stopProbe<number>(page))), 'no animation on the bubble in any frame').toBe(0);
    });
  });
});

async function illustrated(page: Page) {
  const u = await openSample(page);
  await openScene(page, 'Lanterns on the Water');
  await expect(u.image.widget).toHaveCount(2);
  await expect(u.image.widget.first()).toHaveAttribute('data-state', 'loaded');
  await expect(u.image.widget.first().getByTestId('editor-image-img')).toHaveJSProperty('naturalWidth', 1600);
  await hideCaret(page);
  return u;
}

for (const theme of ['dark', 'light'] as const) {
  test.describe(`screenshots (M5b, images, ${theme})`, () => {
    test.use({ colorScheme: theme, mockConfig: { seed: 'illustrated', settings: { hintsSeen: ['bubble'] } } });

    test(`editor-image: the lanterns plate with its caption, the caret two paragraphs below (${theme})`, async ({ page }) => {
      const u = await illustrated(page);
      await u.line('She didn’t turn.').first().click();
      await expect(u.image.widget.first().getByTestId('editor-image-caption')).toHaveText('Lanterns drifting on the harbour');
      await expect(page.locator('.cm-content')).not.toContainText('![Lanterns');
      await settle(page);
      await expect(page).toHaveScreenshot(theme === 'dark' ? 'editor-image.png' : 'editor-image-light.png', { mask: dynamic(page) });
    });
  });
}

test.describe('screenshots (M5b, images)', () => {
  test.use({ mockConfig: { seed: 'illustrated', settings: { hintsSeen: ['bubble'] } } });

  test.describe('active-line mode', () => {
    test.use({ mockConfig: { seed: 'illustrated', settings: { hintsSeen: ['bubble'], formattingMarks: 'active-line' } } });
    test('editor-image-active: the caret on the image line shows its source above the plate', async ({ page }) => {
      const u = await illustrated(page);
      const body = (await mock.body(page, 'Lanterns on the Water'))!;
      await setCaret(page, paragraphAt(body, 2).start + 3);
      expect(await caretLineText(page)).toMatch(/^!\[Lanterns drifting on the harbour\]\(\.\.\/\.\.\/\.\.\/_assets\/lanterns-/);
      await expect(u.line('![Lanterns')).toBeVisible();
      await expect(u.image.widget.first()).toHaveAttribute('data-state', 'loaded');
      await settle(page);
      await expect(page).toHaveScreenshot('editor-image-active.png', { mask: dynamic(page) });
    });
  });

  test('editor-image-missing: the placeholder for a file that is not there', async ({ page }) => {
    const u = await illustrated(page);
    const gone = u.image.widget.nth(1);
    await expect(gone).toHaveAttribute('data-asset', MISSING_ASSET);
    await expect(gone).toHaveAttribute('data-state', 'missing');
    await expect(u.image.missing).toContainText('Image not found');
    await gone.scrollIntoViewIfNeeded();
    await page.mouse.move(0, 0);
    await page.waitForTimeout(450);
    await expect(page).toHaveScreenshot('editor-image-missing.png', { mask: dynamic(page) });
  });

  test('editor-image-caption: the caption being edited', async ({ page }) => {
    const u = await illustrated(page);
    await u.image.widget.first().getByTestId('editor-image-caption').click();
    await expect(u.image.captionInput).toBeFocused();
    await expect(u.image.captionInput).toHaveValue('Lanterns drifting on the harbour');
    await settle(page);
    await expect(page).toHaveScreenshot('editor-image-caption.png', { mask: dynamic(page) });
  });
});

test.describe('screenshots (M5b, never mode)', () => {
  test.use({ mockConfig: { seed: 'illustrated', settings: { hintsSeen: ['bubble'], formattingMarks: 'never' } } });

  test('editor-image-never: the image selected', async ({ page }) => {
    const u = await illustrated(page);
    await u.image.widget.first().getByTestId('editor-image-img').click();
    await expect(u.image.widget.first()).toHaveAttribute('data-selected', 'true');
    await expect(page.locator('.cm-content')).not.toContainText('](');
    await settle(page);
    await expect(page).toHaveScreenshot('editor-image-never.png', { mask: dynamic(page) });
  });
});

test.describe('screenshots (M5b, import)', () => {
  test.use({ mockConfig: { seed: 'empty' } });

  async function chosen(page: Page) {
    const u = await gotoWelcome(page);
    await u.import.open.click();
    await mock.dialog(page, MOCK_SCRIV_SOURCE);
    await u.import.choose.click();
    await expect(u.import.sourcePath).toHaveText(MOCK_SCRIV_SOURCE);
    await expect(u.import.title).toHaveValue('Bintang');
    return u;
  }

  test('import-sheet: a Scrivener project chosen, ready to run', async ({ page }) => {
    await chosen(page);
    await settle(page);
    await expect(page).toHaveScreenshot('import-sheet.png', { mask: dynamic(page) });
  });

  test('import-progress: reading 1 of N, held', async ({ page }) => {
    await page.emulateMedia({ reducedMotion: 'reduce' });
    const u = await chosen(page);
    await mock.dialog(page, '/mock/projects');
    await mock.holdImport(page, 1);
    await u.import.run.click();
    await expect(u.import.progress).toContainText('Reading 1 of');
    await settle(page);
    await expect(page).toHaveScreenshot('import-progress.png', { mask: dynamic(page) });
    await mock.releaseImport(page);
    await expect(u.import.report).toBeVisible();
  });

  test('import-report: the counts and what did not come across', async ({ page }) => {
    const u = await chosen(page);
    await mock.dialog(page, '/mock/projects');
    await u.import.run.click();
    await expect(u.import.report).toBeVisible();
    await expect(u.import.counts).toHaveText('7 scenes · 5 folders · 1 image · 1 in the trash');
    await expect(u.import.issues.first()).toBeVisible();
    await settle(page);
    await expect(page).toHaveScreenshot('import-report.png', { mask: dynamic(page) });
  });
});

for (const theme of ['dark', 'light'] as const) {
  test.describe(`screenshots (M5b, confirm, ${theme})`, () => {
    test.use({ colorScheme: theme });

    test(`confirm-empty-trash: the sheet asking to empty the trash (${theme})`, async ({ page }) => {
      const u = await openSample(page);
      await openScene(page, 'Platform at Dusk');
      await hideCaret(page);
      await u.trash.empty.click();
      await expect(u.confirm.sheet).toBeVisible();
      await expect(u.confirm.title).toHaveText('Empty the trash?');
      await expect(u.confirm.cancel).toBeFocused();
      await settle(page);
      await expect(page).toHaveScreenshot(theme === 'dark' ? 'confirm-empty-trash.png' : 'confirm-empty-trash-light.png', { mask: dynamic(page) });
    });
  });
}

test.describe('screenshots (M5b, trash row menu)', () => {
  test('binder-trash-menu: the ⋯ menu of the Old Opening row, opening upwards', async ({ page }) => {
    const u = await openSample(page);
    await openScene(page, 'Platform at Dusk');
    await u.trash.rowMenu('Old Opening').click();
    await expect(u.trash.delete).toBeVisible();
    await expect(u.trash.restore).toBeVisible();
    await settle(page);
    await expect(u.contents).toHaveScreenshot('binder-trash-menu.png');
  });
});

test.describe('motion (M5b, the confirm sheet)', { tag: '@motion' }, () => {
  const SHEET_PROBE = `(() => {
    const el = document.querySelector('[data-testid="confirm-sheet"]');
    if (!el) return { present: false, o: null };
    let o = 1;
    for (let e = el; e; e = e.parentElement) o *= Number(getComputedStyle(e).opacity);
    return { present: true, o };
  })()`;
  type Sample = { present: boolean; o: number | null };

  test('confirm-sheet.png strip: opacity rises through ≥ 2 in-between values, present in every frame after the first, a stable last frame', async ({ page }, testInfo) => {
    const u = await openSample(page);
    await openScene(page, 'Platform at Dusk');
    await hideCaret(page);
    await expect(u.trash.empty).toBeVisible();
    await startProbe(page, SHEET_PROBE);
    const strip = await frameStrip(page, testInfo, 'confirm-sheet', () => u.trash.empty.click(), { frames: 8, intervalMs: 25, columns: 4, tileWidth: 360, playbackRate: 0.25 });
    await expect(u.confirm.sheet).toBeVisible();
    const samples = await stopProbe<Sample>(page);
    const first = samples.findIndex((s) => s.present);
    expect(first, 'the sheet appeared').toBeGreaterThanOrEqual(0);
    const shown = samples.slice(first);
    expect(shown.every((s) => s.present), 'present in every frame after the first').toBe(true);
    const ops = shown.map((s) => s.o!);
    for (let i = 1; i < ops.length; i++) expect(ops[i], `opacity rises: ${ops.join(' ')}`).toBeGreaterThanOrEqual(ops[i - 1] - 0.001);
    expect(new Set(ops.filter((o) => o > 0.02 && o < 0.98).map((o) => o.toFixed(2))).size, `in-between opacities: ${ops.join(' ')}`).toBeGreaterThanOrEqual(2);
    expect(ops.at(-1)).toBe(1);
    expect(distinctFrames(strip)).toBeGreaterThanOrEqual(2);
    expect(strip.frames.at(-1)!.equals(strip.frames.at(-2)!), 'the last two frames are identical').toBe(true);
    const contrast = await frameContrast(page, strip.frames);
    const floor = 0.6 * Math.min(contrast[0], contrast.at(-1)!);
    for (const [i, c] of contrast.entries()) expect(c, `frame #${i} is blank`).toBeGreaterThan(floor);
  });

  test.describe('reduced motion', () => {
    test.use({ contextOptions: { reducedMotion: 'reduce' } });

    test('the sheet is final in its first frame', async ({ page }) => {
      const u = await openSample(page);
      await openScene(page, 'Platform at Dusk');
      await startProbe(page, SHEET_PROBE);
      await u.trash.empty.click();
      await expect(u.confirm.sheet).toBeVisible();
      await page.waitForTimeout(300);
      const samples = (await stopProbe<Sample>(page)).filter((s) => s.present);
      expect(samples.length).toBeGreaterThan(0);
      expect(samples[0].o, 'opacity of the first frame with the sheet').toBe(1);
    });
  });
});

const P2_LOOKS = [
  { name: 'paper', theme: 'paper', vibrancy: 'none', glass: null },
  { name: 'high-contrast', theme: 'high-contrast', vibrancy: 'none', glass: null },
  { name: 'glass', theme: 'glass', vibrancy: 'mica', glass: 'on' },
  { name: 'glass-solid', theme: 'glass', vibrancy: 'none', glass: 'off' },
] as const;

const toleranceOf = (look: (typeof P2_LOOKS)[number]) => (look.glass === 'on' ? { maxDiffPixels: 1500 } : {});

async function expectLook(page: Page, look: (typeof P2_LOOKS)[number]) {
  const html = page.locator('html');
  await expect(html).toHaveAttribute('data-theme-id', look.theme);
  if (look.glass) await expect(html).toHaveAttribute('data-glass', look.glass);
  else await expect(html).not.toHaveAttribute('data-glass', /.*/);
}

async function appearanceInView(page: Page) {
  await themeSection(page).scrollIntoViewIfNeeded();
  await expect(themeSection(page)).toBeVisible();
  await page.waitForTimeout(150);
}

for (const look of P2_LOOKS) {
  test.describe(`screenshots (P2, ${look.name})`, () => {
    test.use({ mockConfig: { seed: 'mockup', vibrancy: look.vibrancy, settings: { theme: look.theme, hintsSeen: ['bubble'] } } });

    test(`theme-${look.name}-write: Contents, the scene, the synopsis note and a Codex card on the caret line`, async ({ page }) => {
      const u = await mockupKai(page);
      await expectLook(page, look);
      await expect(u.contents).toBeVisible();
      await expect(u.codexCard).toHaveAttribute('data-entry-id', CAST.kai);
      await expect(u.synopsisNote).toBeVisible();
      await expect(page).toHaveScreenshot(`theme-${look.name}-write.png`, { mask: dynamic(page), ...toleranceOf(look) });
    });

    test(`theme-${look.name}-corkboard: the corkboard of Chapter 1`, async ({ page }) => {
      const u = await openBoard(page, 'corkboard', 'Chapter 1: The Last Ferry');
      await expectLook(page, look);
      await expect(u.corkboard).toBeVisible();
      await expect(u.cards.first()).toBeVisible();
      await settle(page);
      await expect(page).toHaveScreenshot(`theme-${look.name}-corkboard.png`, { mask: dynamic(page), ...toleranceOf(look) });
    });

    test(`theme-${look.name}-compile: the PDF Compile sheet with the Include list open`, async ({ page }) => {
      await openSample(page);
      const u = await openCompile(page);
      await u.compile.format('pdf').check();
      await expectLook(page, look);
      await u.compile.scope.click();
      await expect(page.getByTestId('compile-scope-listbox')).toBeVisible();
      await settle(page);
      await expect(page.getByTestId('compile-scope-listbox')).toBeVisible();
      await expect(page).toHaveScreenshot(`theme-${look.name}-compile.png`, { mask: dynamic(page), ...toleranceOf(look) });
    });

    test(`theme-${look.name}-settings: Settings scrolled to Appearance`, async ({ page }) => {
      await openSample(page);
      await openSettings(page);
      await expectLook(page, look);
      await settle(page);
      await appearanceInView(page);
      await expect(themeGrid(page)).toBeVisible();
      await expect(themeCard(page, look.theme)).toHaveAttribute('aria-checked', 'true');
      if (look.theme === 'glass') await expect(glassNote(page)).toHaveCount(look.glass === 'off' ? 1 : 0);
      await expect(page).toHaveScreenshot(`theme-${look.name}-settings.png`, { mask: dynamic(page), ...toleranceOf(look) });
    });
  });
}

test.describe('screenshots (P2, the Appearance section)', () => {
  const COMMUNITY = [
    { file: 'moss.json', text: readFileSync(join(dirname(fileURLToPath(import.meta.url)), '../fixtures/themes/moss.json'), 'utf8') },
    { file: 'dusk.json', text: readFileSync(join(dirname(fileURLToPath(import.meta.url)), '../fixtures/themes/dusk.json'), 'utf8') },
    { file: 'broken.json', text: '{' },
  ];

  async function appearance(page: Page) {
    await openSample(page);
    await openSettings(page);
    await settle(page);
    await appearanceInView(page);
  }

  test.describe('Utsuwa Dark, picking from the grid', () => {
    test.use({ mockConfig: { settings: { theme: 'utsuwa-dark' } } });
    test('settings-themes: the five built-in cards, Utsuwa Dark checked', async ({ page }) => {
      await appearance(page);
      await expect(themeGrid(page)).toBeVisible();
      await expect(themeCards(page)).toHaveCount(5);
      await expect(themeCard(page, 'utsuwa-dark')).toHaveAttribute('aria-checked', 'true');
      await expect(page).toHaveScreenshot('settings-themes.png', { mask: dynamic(page) });
    });
  });

  test.describe('Utsuwa Light', () => {
    test.use({ colorScheme: 'light', mockConfig: { settings: { theme: 'utsuwa-light' } } });
    test('settings-themes-light: the same grid on the light page, Utsuwa Light checked', async ({ page }) => {
      await appearance(page);
      await expect(page.locator('html')).toHaveAttribute('data-theme', 'light');
      await expect(themeCard(page, 'utsuwa-light')).toHaveAttribute('aria-checked', 'true');
      await expect(page).toHaveScreenshot('settings-themes-light.png', { mask: dynamic(page) });
    });
  });

  test.describe('following the system', () => {
    test.use({ mockConfig: { settings: { theme: 'auto' } } });
    test('settings-themes-follow: the light and dark pickers with their swatches, no grid', async ({ page }) => {
      await appearance(page);
      await expect(followBox(page)).toBeChecked();
      await expect(themeGrid(page)).toBeHidden();
      await expect(page.getByTestId('theme-for-light')).toHaveAttribute('data-value', 'utsuwa-light');
      await expect(page.getByTestId('theme-for-dark')).toHaveAttribute('data-value', 'utsuwa-dark');
      await expect(page).toHaveScreenshot('settings-themes-follow.png', { mask: dynamic(page) });
    });
  });

  test.describe('community themes', () => {
    test.use({ mockConfig: { settings: { theme: 'utsuwa-dark' }, themeFiles: COMMUNITY } });
    test('settings-themes-community: Moss, Dusk with its three notes open, and a file that cannot be used', async ({ page }) => {
      await appearance(page);
      await expect(themeCard(page, 'moss')).toHaveAttribute('data-source', 'community');
      await themeCell(page, 'dusk').getByTestId('theme-card-notes').click();
      await expect(themeCell(page, 'dusk').getByTestId('theme-note')).toHaveCount(3);
      await expect(themeCards(page).and(page.locator('[data-state="unusable"]'))).toHaveCount(1);
      await page.mouse.move(0, 0);
      await page.waitForTimeout(150);
      await expect(page).toHaveScreenshot('settings-themes-community.png', { mask: dynamic(page) });
    });
  });

  for (const scheme of ['dark', 'light'] as const) {
    test.describe(`an open Select (${scheme})`, () => {
      test.use({ colorScheme: scheme });
      test(`select-open${scheme === 'light' ? '-light' : ''}: the Compile Include list open on the sheet`, async ({ page }) => {
        await openSample(page);
        const u = await openCompile(page);
        await u.compile.scope.click();
        await expect(page.getByTestId('compile-scope-listbox')).toBeVisible();
        await expect(page.getByTestId('compile-scope')).toHaveAttribute('aria-expanded', 'true');
        await settle(page);
        await expect(page.getByTestId('compile-scope-listbox')).toBeVisible();
        await expect(page).toHaveScreenshot(scheme === 'dark' ? 'select-open.png' : 'select-open-light.png', { mask: dynamic(page) });
      });
    });
  }
});

test.describe('screenshots (M6a)', () => {
  test.use({ mockConfig: { seed: 'annotated', settings: { hintsSeen: ['bubble'] } }, viewport: { width: 1440, height: 900 } });

  async function annotated(page: Page, where: string | null) {
    const u = await openAnnotated(page);
    await hideCaret(page);
    await page.addStyleTag({ content: 'textarea { caret-color: transparent !important; }' });
    const doc = await cmDoc(page);
    await setCaret(page, where === null ? 0 : doc.indexOf(where) + 2);
    await settle(page);
    await notesSettled(page);
    return u;
  }

  test('comment-note: the caret on the comment\'s line, the note level with it, leader and dot in shu', async ({ page }) => {
    const u = await annotated(page, 'a colour that was');
    await expect(u.review.commentNote).toBeVisible();
    await expect(u.review.commentText).toHaveValue('Decide the colour; echo it in ch. 4?');
    await expect(u.review.commentLeader).toHaveCount(1);
    await expect(u.review.commentLeaderDot).toHaveCount(1);
    await expect(u.review.highlight.first()).toHaveAttribute('data-note-id', /comment-1/);
    await expect(page).toHaveScreenshot('comment-note.png', { mask: dynamic(page) });
  });

  test('comment-note-hot: the pointer on the highlight', async ({ page }) => {
    const u = await annotated(page, 'a colour that was');
    await u.review.highlight.first().hover();
    await expect(u.review.commentNote).toHaveAttribute('data-hot', 'true');
    await expect(u.review.highlight.first()).toHaveClass(/\bhot\b/);
    await notesSettled(page);
    await page.waitForTimeout(300);
    await expect(page).toHaveScreenshot('comment-note-hot.png', { mask: dynamic(page) });
  });

  test.describe('editing', () => {
    test.use({ mockConfig: { seed: 'mockup', settings: { hintsSeen: ['bubble'] } } });
    test('comment-note-editing: a fresh note with "Check this" typed, before Enter', async ({ page }) => {
      const u = await openSample(page);
      await openScene(page, 'Lanterns on the Water');
      await hideCaret(page);
      await page.addStyleTag({ content: 'textarea { caret-color: transparent !important; }' });
      await selectByDrag(page, 'not quite anything');
      await u.format.btn('comment').click();
      await expect(u.review.commentText).toBeFocused();
      await page.keyboard.type('Check this', { delay: 10 });
      await page.mouse.move(0, 0);
      await settle(page);
      await notesSettled(page);
      await expect(u.review.commentText).toHaveValue('Check this');
      await expect(u.review.commentText).toBeFocused();
      await expect(page).toHaveScreenshot('comment-note-editing.png', { mask: dynamic(page) });
    });
  });

  test('footnote-note: the caret on the "eighty-nine" line, the note in akari with its serif number', async ({ page }) => {
    const u = await annotated(page, 'eighty-nine');
    await expect(u.review.footnoteNote).toBeVisible();
    await expect(u.review.footnoteNumber).toHaveText('1');
    await expect(u.review.footnoteLeader).toHaveCount(1);
    await expect(page).toHaveScreenshot('footnote-note.png', { mask: dynamic(page) });
  });

  test('suggestions: paragraphs 2 and 7, the caret elsewhere', async ({ page }) => {
    const u = await annotated(page, null);
    await expect(u.review.ins).toHaveCount(1);
    await expect(u.review.del).toHaveCount(1);
    await expect(u.review.old).toHaveCount(1);
    await expect(u.review.new).toHaveCount(1);
    await expect(page).toHaveScreenshot('suggestions.png', { mask: dynamic(page) });
  });

  test.describe('active-line mode', () => {
    test.use({ mockConfig: { seed: 'annotated', settings: { hintsSeen: ['bubble'], formattingMarks: 'active-line' } } });
    test('suggestions-active-line: the caret in the substitution shows its marks (alpha.2 U10: that span only)', async ({ page }) => {
      const u = await annotated(page, 'hundreds');
      await expect(u.line('Paper lanterns').first()).toContainText('{~~hundreds~>dozens~~}');
      await expect(u.line('Paper lanterns').first()).not.toContainText('{--');
      await expect(u.review.criticMarks.first()).toBeVisible();
      await expect(page).toHaveScreenshot('suggestions-active-line.png', { mask: dynamic(page) });
    });
  });

  test.describe('never mode', () => {
    test.use({ mockConfig: { seed: 'annotated', settings: { hintsSeen: ['bubble'], formattingMarks: 'never' } } });
    test('suggestions-never: no mark character anywhere, even on the caret line', async ({ page }) => {
      const u = await annotated(page, 'Paper lanterns');
      await expect(u.line('Paper lanterns').first()).not.toContainText('{~~');
      await expect(u.review.criticMarks).toHaveCount(0);
      await expect(page).toHaveScreenshot('suggestions-never.png', { mask: dynamic(page) });
    });
  });

  test('suggestion-bar: the caret in "dozens" shows the bar above the span', async ({ page }) => {
    const u = await annotated(page, null);
    const p = await pointOfText(page, 'dozens');
    await page.mouse.click(p.x, p.y);
    await expect(u.review.suggestionBar).toBeVisible();
    await expect(u.review.suggestionBar).toHaveAttribute('data-kind', 'substitute');
    await page.mouse.move(0, 0);
    await notesSettled(page);
    await page.waitForTimeout(300);
    await expect(page).toHaveScreenshot('suggestion-bar.png', { mask: dynamic(page) });
  });

  test.describe('light', () => {
    test.use({ colorScheme: 'light' });
    test('annotated-light: the comment and footnote notes and the suggestions in Utsuwa Light', async ({ page }) => {
      const u = await annotated(page, 'a colour that was');
      await expect(page.locator('html')).toHaveAttribute('data-theme', 'light');
      await expect(u.review.commentNote).toBeVisible();
      await expect(u.review.footnoteNote).toBeVisible();
      await expect(u.review.ins).toHaveCount(1);
      await expect(page).toHaveScreenshot('annotated-light.png', { mask: dynamic(page) });
    });
  });
});

for (const look of P2_LOOKS.filter((l) => l.name === 'paper' || l.name === 'high-contrast' || l.name === 'glass')) {
  test.describe(`screenshots (M6a, ${look.name})`, () => {
    test.use({ mockConfig: { seed: 'annotated', vibrancy: look.vibrancy, settings: { theme: look.theme, hintsSeen: ['bubble'] } }, viewport: { width: 1440, height: 900 } });

    test(`theme-${look.name}-annotated: the annotated Write view`, async ({ page }) => {
      const u = await openAnnotated(page);
      await hideCaret(page);
      await setCaret(page, (await cmDoc(page)).indexOf('a colour that was') + 2);
      await expectLook(page, look);
      await settle(page);
      await notesSettled(page);
      await expect(u.review.commentNote).toBeVisible();
      await expect(u.review.footnoteNote).toBeVisible();
      await expect(u.review.ins).toHaveCount(1);
      await expect(page).toHaveScreenshot(`theme-${look.name}-annotated.png`, { mask: dynamic(page), ...toleranceOf(look) });
    });
  });
}

test.describe('motion (M6a, the suggestion bar)', { tag: '@motion' }, () => {
  test.use({ mockConfig: { seed: 'annotated', settings: { hintsSeen: ['bubble'] } }, viewport: { width: 1440, height: 900 } });

  const BAR = 'suggestion-bar';
  const BAR_PROBE = `(() => {
    const b = document.querySelector('[data-testid="${BAR}"]');
    if (!b || !b.checkVisibility()) return { o: null, top: null, durations: [], running: 0, t: performance.now() };
    const anims = b.getAnimations({ subtree: true });
    const durations = anims.map((a) => Number(a.effect.getTiming().duration) + Number(a.effect.getTiming().delay || 0));
    return { o: Number(getComputedStyle(b).opacity), top: b.getBoundingClientRect().top, durations, running: anims.filter((a) => a.playState === 'running').length, t: performance.now() };
  })()`;
  type Sample = { o: number | null; top: number | null; durations: number[]; running: number; t: number };

  async function runBarStrip(page: Page, testInfo: TestInfo, opts: { css?: string } = {}) {
    const u = await openAnnotated(page);
    await hideCaret(page);
    await setCaret(page, 0);
    if (opts.css) await page.addStyleTag({ content: opts.css });
    const at = await pointOfText(page, 'dozens');
    const region = { x: Math.max(0, at.x - 240), y: Math.max(0, at.y - 90), width: 480, height: 130 };
    await startProbe(page, BAR_PROBE);
    const settle = async () => {
      await page.waitForFunction(
        (id) => {
          const b = document.querySelector(`[data-testid="${id}"]`);
          return !!b && b.getAnimations({ subtree: true }).every((a) => a.playState === 'finished');
        },
        BAR,
        { timeout: 5_000 },
      );
      await pageSettled(page);
      await page.evaluate(() => new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(() => r(null)))));
    };
    const seek = (i: number, n: number) =>
      page.evaluate(
        ([id, f]) => {
          const b = document.querySelector(`[data-testid="${id}"]`);
          for (const a of b?.getAnimations({ subtree: true }) ?? []) {
            const t = a.effect!.getComputedTiming();
            const end = Number.isFinite(Number(t.endTime)) ? Number(t.endTime) : Number(t.duration) + Number(t.delay);
            a.currentTime = (f as number) * end;
          }
        },
        [BAR, (0.9 * i) / (n - 2)] as const,
      );
    const strip = await frameStrip(page, testInfo, 'suggestion-bar', () => page.mouse.click(at.x, at.y), { frames: 10, intervalMs: 70, columns: 5, tileWidth: 300, region, playbackRate: 0, settle, beforeFrame: seek });
    await expect(u.review.suggestionBar).toBeVisible();
    const samples = (await stopProbe<Sample>(page)).filter((s) => s.o !== null);
    const contrast = await frameContrast(page, strip.frames);
    const settled = await page.screenshot({ animations: 'allow', caret: 'initial', scale: 'css', clip: region });
    return { samples, strip, contrast, settled };
  }

  function barProblems({ samples, strip, contrast, settled }: Awaited<ReturnType<typeof runBarStrip>>): string[] {
    const out: string[] = [];
    if (samples.length <= 3) out.push(`only ${samples.length} probe samples`);
    const ops = samples.map((s) => s.o!);
    for (let i = 1; i < ops.length; i++) if (ops[i] < ops[i - 1] - 0.001) out.push(`opacity falls: ${ops.join(' ')}`);
    const between = new Set(ops.filter((o) => o > 0.02 && o < 0.98).map((o) => o.toFixed(2))).size;
    if (between < 2) out.push(`in-between opacities: ${between} (< 2): ${ops.join(' ')}`);
    if (ops.at(-1) !== 1) out.push(`the bar ends at opacity ${ops.at(-1)}`);
    const tops = samples.map((s) => s.top!);
    if (Math.max(...tops) - Math.min(...tops) > 4) out.push(`top moves more than 4 px: ${tops.map((t) => t.toFixed(1)).join(' ')}`);
    const dir = Math.sign(tops.at(-1)! - tops[0]);
    for (let i = 1; i < tops.length; i++) if (dir && Math.sign(tops[i] - tops[i - 1]) * dir < 0) out.push('top moves both ways');
    const durations = samples.flatMap((s) => s.durations);
    if (durations.length === 0) out.push('the bar does not animate (no animation seen)');
    for (const d of durations) if (d > 150) out.push(`duration bound: an animation lasts ${d} ms (> 150)`);
    if (distinctFrames(strip) < 2) out.push('fewer than 2 distinct frames');
    const floor = 0.6 * Math.min(contrast[0], contrast.at(-1)!);
    contrast.forEach((c, i) => c <= floor && out.push(`frame #${i} is blank`));
    if (samples.at(-1)!.running !== 0) out.push(`${samples.at(-1)!.running} animation(s) still running at the last probe sample`);
    if (!strip.frames.at(-1)!.equals(settled)) out.push('the last frame is not the settled bar');
    return out;
  }

  test('suggestion-bar.png strip: opacity through ≥ 2 in-between values, ≤ 150 ms, ≤ 4 px one way, no blank frame, the last frame is the settled bar', async ({ page }, testInfo) => {
    expect(barProblems(await runBarStrip(page, testInfo))).toEqual([]);
  });

  test('control: a bar that fades for 400 ms is reported (the duration bound)', async ({ page }, testInfo) => {
    const problems = barProblems(await runBarStrip(page, testInfo, { css: `[data-testid="${BAR}"], [data-testid="${BAR}"] *{animation-duration:400ms!important;transition-duration:400ms!important}` }));
    expect(problems.join('\n')).toContain('duration bound');
  });

  test.describe('reduced motion', () => {
    test.use({ contextOptions: { reducedMotion: 'reduce' } });
    test('the bar appears with no animation in any frame', async ({ page }) => {
      const u = await openAnnotated(page);
      await setCaret(page, 0);
      const at = await pointOfText(page, 'dozens');
      await startProbe(page, `document.querySelector('[data-testid="${BAR}"]')?.getAnimations({ subtree: true }).length ?? 0`);
      await page.mouse.click(at.x, at.y);
      await expect(u.review.suggestionBar).toBeVisible();
      await page.waitForTimeout(300);
      expect(Math.max(0, ...(await stopProbe<number>(page))), 'no animation on the bar').toBe(0);
      expect(await page.evaluate(() => document.getAnimations().filter((a) => a.effect && (a.effect as KeyframeEffect).target?.closest?.('[data-testid="suggestion-bar"]')).length)).toBe(0);
    });
  });
});

const M6B_SETTINGS = { hintsSeen: ['bubble'] };

async function revised(page: Page) {
  const u = await openSample(page);
  await openScene(page, 'Lanterns on the Water');
  await hideCaret(page);
  await page.addStyleTag({ content: 'textarea { caret-color: transparent !important; }' });
  await expect(u.revision.mark(2)).toHaveCount(1);
  await expect(u.revision.mark(1).first()).toBeVisible();
  await setCaret(page, (await cmDoc(page)).indexOf('a lot of things') + 2);
  await settle(page);
  await notesSettled(page);
  return u;
}

async function expectRevisedWrite(u: ReturnType<typeof ui>) {
  await expect(u.revision.pill).toHaveText('Revision 2');
  await expect(u.revision.mark(2)).toHaveText('like it owed him money');
  expect((await u.revision.mark(1).allInnerTexts()).join('')).toContain('He smelled of diesel');
  await expect(u.line('She didn’t turn.').locator('.cm-rev')).toHaveCount(0);
}

test.describe('screenshots (M6b, revision)', () => {
  test.use({ mockConfig: { seed: 'revised', settings: M6B_SETTINGS }, viewport: { width: 1440, height: 900 } });

  test('revision-marks: round 1 and round 2 text, the moved paragraph plain, the header "Revision 2", the caret in paragraph 7', async ({ page }) => {
    const u = await revised(page);
    await expectRevisedWrite(u);
    await expect(page).toHaveScreenshot('revision-marks.png', { mask: dynamic(page) });
  });

  test('revision-menu: the pill’s menu open (Show checked, Start revision 3, Compare, Finish)', async ({ page }) => {
    const u = await revised(page);
    await u.revision.pill.click();
    await expect(u.revision.menu).toBeVisible();
    await expect(u.revision.show).toHaveAttribute('aria-checked', 'true');
    await expect(u.revision.start).toHaveText('Start revision 3');
    await expect(u.revision.compare).toHaveText('Compare with the start of revision 2');
    await expect(u.revision.end).toHaveText('Finish revising…');
    await page.mouse.move(0, 0);
    await settle(page);
    await expect(page).toHaveScreenshot('revision-menu.png', { mask: dynamic(page) });
  });

  test('revision-compare: the compare sheet for round 2, the added phrase in its added style', async ({ page }) => {
    const u = await revised(page);
    await u.revision.pill.click();
    await u.revision.compare.click();
    await expect(u.revision.compareView).toBeVisible();
    await expect(u.revision.compareView).toContainText('like it owed him money');
    await settle(page);
    await expect(page).toHaveScreenshot('revision-compare.png', { mask: dynamic(page) });
  });

  test.describe('light', () => {
    test.use({ colorScheme: 'light' });
    test('revision-marks-light: the same scene in Utsuwa Light', async ({ page }) => {
      const u = await revised(page);
      await expect(page.locator('html')).toHaveAttribute('data-theme', 'light');
      await expectRevisedWrite(u);
      await expect(page).toHaveScreenshot('revision-marks-light.png', { mask: dynamic(page) });
    });
  });
});

for (const look of P2_LOOKS.filter((l) => l.name === 'paper' || l.name === 'high-contrast')) {
  test.describe(`screenshots (M6b, revision, ${look.name})`, () => {
    test.use({ mockConfig: { seed: 'revised', vibrancy: look.vibrancy, settings: { theme: look.theme, ...M6B_SETTINGS } }, viewport: { width: 1440, height: 900 } });

    test(`theme-${look.name}-revision: the revised Write view`, async ({ page }) => {
      const u = await revised(page);
      await expectLook(page, look);
      await expectRevisedWrite(u);
      await expect(page).toHaveScreenshot(`theme-${look.name}-revision.png`, { mask: dynamic(page) });
    });
  });
}

test.describe('screenshots (M6b, the margin header with no round)', () => {
  test.use({ mockConfig: { seed: 'mockup', settings: M6B_SETTINGS }, viewport: { width: 1440, height: 900 } });

  test('margin-header-none: the quiet "Revision" pill with its outlined square', async ({ page }) => {
    const u = await openSample(page);
    await openScene(page, 'Lanterns on the Water');
    await hideCaret(page);
    await settle(page);
    await notesSettled(page);
    await expect(u.revision.pill).toHaveText('Revision');
    await expect(u.revision.pill).toHaveAttribute('data-round', '');
    await expect(u.revision.header).toHaveAttribute('data-revising', 'false');
    await expect(page).toHaveScreenshot('margin-header-none.png', { mask: dynamic(page) });
  });
});

test.describe('screenshots (M6b, Research)', () => {
  test.use({ mockConfig: { seed: 'research', settings: M6B_SETTINGS }, viewport: { width: 1440, height: 900 } });

  async function readyPdf(page: Page) {
    const u = await openSample(page);
    await showResearchRow(page, 'Ferry timetable 1989');
    await expect(u.research.view).toHaveAttribute('data-kind', 'pdf');
    await expect(u.research.page).toHaveCount(3);
    await expect(u.research.page.first()).toHaveAttribute('data-rendered', 'true');
    await expect(u.research.loading).toHaveCount(0);
    await page.evaluate(() => document.fonts.ready);
    return u;
  }
  async function showResearchRow(page: Page, title: string) {
    await ui(page).research.row(title).first().scrollIntoViewIfNeeded();
    await ui(page).research.row(title).first().click();
  }

  test('research-contents: Contents scrolled to the Research section: five rows, tiles, tags, the clip’s link icon', async ({ page }) => {
    const u = await openSample(page);
    await openScene(page, 'Platform at Dusk');
    await hideCaret(page);
    await settle(page);
    await page.getByTestId('contents').locator('[data-sortable-scroll]').evaluate((el) => {
      const h = document.getElementById('contents-research')!;
      el.scrollTop += h.getBoundingClientRect().top - el.getBoundingClientRect().top - 4;
    });
    await page.waitForTimeout(200);
    await expect(u.research.rows).toHaveCount(5);
    await expect(u.research.rowTag).toHaveText(['PDF', 'DOCX', 'PNG']);
    await expect(u.research.row('Tōrō nagashi').locator('[data-icon="link"]').first()).toBeVisible();
    await expect(u.research.section).toBeInViewport();
    await expect(page).toHaveScreenshot('research-contents.png', { mask: dynamic(page) });
  });

  test('research-pdf: the timetable, page 1 painted, "Page 1 of 3"', async ({ page }) => {
    const u = await readyPdf(page);
    await settle(page);
    await expect(u.research.pageno).toHaveText('Page 1 of 3');
    await expect(page).toHaveScreenshot('research-pdf.png', { mask: dynamic(page) });
  });

  test('research-pdf-zoom: at 200 %', async ({ page }) => {
    const u = await readyPdf(page);
    for (let i = 0; i < 12 && (await u.research.zoom.innerText()).replace(/\D/g, '') !== '200'; i++) await u.research.zoomIn.click();
    await expect(u.research.zoom).toHaveText(/200\s?%/);
    await expect(u.research.page.first()).toHaveAttribute('data-rendered', 'true');
    await page.waitForTimeout(300);
    await settle(page);
    await expect(page).toHaveScreenshot('research-pdf-zoom.png', { mask: dynamic(page) });
  });

  test('research-image: the harbour map fitted in the desk', async ({ page }) => {
    const u = await openSample(page);
    await showResearchRow(page, 'Shiomi map');
    await expect(u.research.view).toHaveAttribute('data-kind', 'image');
    await expect.poll(() => u.research.image.evaluate((e: HTMLImageElement) => e.naturalWidth)).toBe(1200);
    await settle(page);
    await expect(page).toHaveScreenshot('research-image.png', { mask: dynamic(page) });
  });

  test('research-other: a file Kalem cannot show', async ({ page }) => {
    const u = await openSample(page);
    await showResearchRow(page, 'Interview');
    await expect(u.research.other).toHaveText("Kalem can't show this kind of file.");
    await settle(page);
    await expect(page).toHaveScreenshot('research-other.png', { mask: dynamic(page) });
  });

  test('research-note: a note on the Write desk with its kicker', async ({ page }) => {
    const u = await openSample(page);
    await showResearchRow(page, 'Lantern festival notes');
    await expect(u.research.desk).toBeVisible();
    await expect(u.research.kicker).toHaveText('Research · Note');
    await hideCaret(page);
    await settle(page);
    await expect(page).toHaveScreenshot('research-note.png', { mask: dynamic(page) });
  });

  test('research-clip-note: a web clip with its address, date and picture', async ({ page }) => {
    const u = await openSample(page);
    await showResearchRow(page, 'Tōrō nagashi');
    await expect(u.research.kicker).toHaveText('Research · Web clip');
    await expect(u.research.sourceUrl).toHaveText('https://example.org/obon/toro-nagashi');
    await expect(u.research.sourceDate).toContainText('20 Oct 2026');
    await expect(u.image.widget.first()).toHaveAttribute('data-state', 'loaded');
    await hideCaret(page);
    await settle(page);
    await expect(page).toHaveScreenshot('research-clip-note.png', { mask: dynamic(page) });
  });

  test.describe('light', () => {
    test.use({ colorScheme: 'light' });
    test('research-pdf-light: the timetable in Utsuwa Light', async ({ page }) => {
      const u = await readyPdf(page);
      await expect(page.locator('html')).toHaveAttribute('data-theme', 'light');
      await settle(page);
      await expect(u.research.pageno).toHaveText('Page 1 of 3');
      await expect(page).toHaveScreenshot('research-pdf-light.png', { mask: dynamic(page) });
    });
  });
});

test.describe('screenshots (M6b, the clip sheet)', () => {
  test.use({ mockConfig: { seed: 'research', settings: M6B_SETTINGS }, viewport: { width: 1440, height: 900 } });

  async function sheet(page: Page) {
    const u = await openSample(page);
    await openScene(page, 'Platform at Dusk');
    await hideCaret(page);
    await page.addStyleTag({ content: 'input, textarea { caret-color: transparent !important; }' });
    await u.research.add.scrollIntoViewIfNeeded();
    await u.research.add.click();
    await u.research.addClip.click();
    await expect(u.clip.sheet).toBeVisible();
    await expect(u.clip.url).toBeFocused();
    return u;
  }

  test('clip-sheet: the form, the address focused', async ({ page }) => {
    const u = await sheet(page);
    await settle(page);
    await expect(u.clip.run).toBeDisabled();
    await expect(page).toHaveScreenshot('clip-sheet.png', { mask: dynamic(page) });
  });

  test('clip-progress: "Fetching the page…" with Cancel, the address read-only (held)', async ({ page }) => {
    await page.emulateMedia({ reducedMotion: 'reduce' });
    const u = await sheet(page);
    await mock.webPage(page, 'https://example.org/obon', { title: 'Tōrō nagashi', markdown: 'x' });
    await mock.holdClip(page);
    await u.clip.url.fill('https://example.org/obon');
    await u.clip.run.click();
    await expect(u.clip.progress).toHaveText('Fetching the page…');
    await expect(u.clip.url).not.toBeEditable();
    await expect(u.clip.cancel).toBeEnabled();
    await settle(page);
    await expect(page).toHaveScreenshot('clip-progress.png', { mask: dynamic(page) });
    await mock.releaseClip(page);
  });

  test('clip-fallback: an offline failure and the paste-the-text form', async ({ page }) => {
    const u = await sheet(page);
    await u.clip.url.fill('https://example.org/obon');
    await u.clip.run.click();
    await expect(u.clip.error).toHaveAttribute('data-reason', 'offline');
    await expect(u.clip.fallback).toBeVisible();
    await expect(u.clip.title).toHaveValue('example.org');
    await expect(u.clip.text).toBeFocused();
    await settle(page);
    await expect(page).toHaveScreenshot('clip-fallback.png', { mask: dynamic(page) });
  });
});

test.describe('motion (M6b, the clip sheet)', { tag: '@motion' }, () => {
  test.use({ mockConfig: { seed: 'research', settings: M6B_SETTINGS }, viewport: { width: 1440, height: 900 } });

  const SHEET = 'clip-sheet';
  const SHEET_PROBE = `(() => {
    const el = document.querySelector('[data-testid="${SHEET}"]');
    if (!el || !el.checkVisibility()) return { o: null, durations: [], running: 0 };
    let o = 1;
    for (let e = el; e; e = e.parentElement) o *= Number(getComputedStyle(e).opacity);
    const anims = el.getAnimations({ subtree: true });
    const durations = anims.map((a) => Number(a.effect.getTiming().duration) + Number(a.effect.getTiming().delay || 0));
    return { o, durations, running: anims.filter((a) => a.playState === 'running').length };
  })()`;
  type Sample = { o: number | null; durations: number[]; running: number };

  async function runSheetStrip(page: Page, testInfo: TestInfo, opts: { css?: string } = {}) {
    const u = await openSample(page);
    await openScene(page, 'Platform at Dusk');
    await hideCaret(page);
    await page.addStyleTag({ content: 'input, textarea { caret-color: transparent !important; }' });
    if (opts.css) await page.addStyleTag({ content: opts.css });
    await u.research.add.scrollIntoViewIfNeeded();
    await u.research.add.click();
    await expect(u.research.addClip).toBeVisible();
    const region = { x: 1440 - 520, y: 0, width: 520, height: 900 };
    await startProbe(page, SHEET_PROBE);
    const settle = async () => {
      try {
        await page.waitForFunction(
          (id) => {
            const el = document.querySelector(`[data-testid="${id}"]`);
            return !!el && el.getAnimations({ subtree: true }).every((a) => a.playState === 'finished') && document.getAnimations().every((a) => a.playState !== 'running' || (a.effect as KeyframeEffect | null)?.getTiming().iterations === Infinity);
          },
          SHEET,
          { timeout: 10_000 },
        );
      } catch (e) {
        const stuck = await page.evaluate(() =>
          document.getAnimations().map((a) => {
            const el = (a.effect as KeyframeEffect | null)?.target as Element | null;
            const t = (a.effect as KeyframeEffect | null)?.getComputedTiming();
            return `${el?.tagName.toLowerCase() ?? '?'}${(el as HTMLElement | null)?.dataset?.testid ? `#${(el as HTMLElement).dataset.testid}` : ''} ${a.playState} duration=${String(t?.duration)} delay=${String(t?.delay)} end=${String(t?.endTime)} time=${String(a.currentTime)}`;
          }),
        );
        throw new Error(`the clip sheet never settled; animations present: ${stuck.length ? stuck.join(' | ') : '(none)'}: ${e}`);
      }
      await page.evaluate(() => new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(() => r(null)))));
    };
    const seek = (i: number, n: number) =>
      page.evaluate(
        ([id, f]) => {
          const el = document.querySelector(`[data-testid="${id}"]`);
          for (const a of el?.getAnimations({ subtree: true }) ?? []) {
            const t = a.effect!.getComputedTiming();
            const end = Number.isFinite(Number(t.endTime)) ? Number(t.endTime) : Number(t.duration) + Number(t.delay);
            a.currentTime = (f as number) * end;
          }
        },
        [SHEET, (0.9 * i) / (n - 2)] as const,
      );
    const strip = await frameStrip(page, testInfo, 'clip-sheet', () => u.research.addClip.click(), { frames: 10, intervalMs: 70, columns: 5, tileWidth: 300, region, playbackRate: 0, settle, beforeFrame: seek });
    await expect(u.clip.sheet).toBeVisible();
    const samples = (await stopProbe<Sample>(page)).filter((s) => s.o !== null);
    const contrast = await frameContrast(page, strip.frames);
    const settled = await page.screenshot({ animations: 'allow', caret: 'initial', scale: 'css', clip: region });
    return { samples, strip, contrast, settled };
  }

  function sheetProblems({ samples, strip, contrast, settled }: Awaited<ReturnType<typeof runSheetStrip>>): string[] {
    const out: string[] = [];
    if (samples.length <= 3) out.push(`only ${samples.length} probe samples`);
    const ops = samples.map((s) => s.o!);
    for (let i = 1; i < ops.length; i++) if (ops[i] < ops[i - 1] - 0.001) out.push(`opacity falls: ${ops.join(' ')}`);
    const between = new Set(ops.filter((o) => o > 0.02 && o < 0.98).map((o) => o.toFixed(2))).size;
    if (between < 2) out.push(`in-between opacities: ${between} (< 2): ${ops.join(' ')}`);
    if (ops.at(-1) !== 1) out.push(`the sheet ends at opacity ${ops.at(-1)}`);
    const durations = samples.flatMap((s) => s.durations);
    if (durations.length === 0) out.push('the sheet does not animate (no animation seen)');
    for (const d of durations) if (d > 200) out.push(`duration bound: an animation lasts ${d} ms (> 200)`);
    if (distinctFrames(strip) < 2) out.push('fewer than 2 distinct frames');
    const floor = 0.6 * Math.min(contrast[0], contrast.at(-1)!);
    contrast.forEach((c, i) => c <= floor && out.push(`frame #${i} is blank`));
    if (samples.at(-1)!.running !== 0) out.push(`${samples.at(-1)!.running} animation(s) still running at the last probe sample`);
    if (!strip.frames.at(-1)!.equals(settled)) out.push('the last frame is not the settled sheet');
    return out;
  }

  test('clip-sheet.png strip: ≤ 200 ms, opacity through ≥ 2 in-between values, no blank frame, the last frame is the settled sheet', async ({ page }, testInfo) => {
    const run = await runSheetStrip(page, testInfo);
    if (!run.strip.frames.at(-1)!.equals(run.settled)) {
      writeFileSync(testInfo.outputPath('last-frame.png'), run.strip.frames.at(-1)!);
      writeFileSync(testInfo.outputPath('settled.png'), run.settled);
    }
    expect(sheetProblems(run)).toEqual([]);
  });

  test('control: a sheet that fades for 500 ms is reported (the duration bound)', async ({ page }, testInfo) => {
    const problems = sheetProblems(await runSheetStrip(page, testInfo, { css: `[data-testid="${SHEET}"], [data-testid="${SHEET}"] *{animation-duration:500ms!important;transition-duration:500ms!important}` }));
    expect(problems.join('\n')).toContain('duration bound');
  });

  test.describe('reduced motion', () => {
    test.use({ contextOptions: { reducedMotion: 'reduce' } });
    test('the sheet appears with no animation in any frame; document.getAnimations() is empty once it is open', async ({ page }) => {
      const u = await openSample(page);
      await u.research.add.scrollIntoViewIfNeeded();
      await u.research.add.click();
      await startProbe(page, `document.querySelector('[data-testid="${SHEET}"]')?.getAnimations({ subtree: true }).length ?? 0`);
      await u.research.addClip.click();
      await expect(u.clip.sheet).toBeVisible();
      await page.waitForTimeout(300);
      expect(Math.max(0, ...(await stopProbe<number>(page))), 'no animation on the sheet').toBe(0);
      expect(await page.evaluate(() => document.getAnimations().filter((a) => a.playState === 'running' && !(a.effect as KeyframeEffect | null)?.target?.closest?.('.cm-cursorLayer')).length)).toBe(0);
    });
  });
});

const PLOT_SEED = { seed: 'plot', settings: { hintsSeen: ['bubble'] } } as const;

async function plotShot(page: Page, name: string, opts: Record<string, unknown> = {}) {
  await settle(page);
  await expect(page).toHaveScreenshot(name, { mask: dynamic(page), ...opts });
}

test.describe('screenshots (M7a, the plot grid)', () => {
  test.use({ mockConfig: PLOT_SEED, viewport: { width: 1440, height: 900 } });

  test.describe('grid-first', () => {
    test.use({ mockConfig: { seed: 'plot-empty', settings: { hintsSeen: ['bubble'] } } });

    test('plot-empty: the hint of an empty project', async ({ page }) => {
      await openPlotEmpty(page);
      await openPlot(page);
      await expect(ptid(page, 'plot-empty')).toBeVisible();
      await plotShot(page, 'plot-empty.png');
    });

    test('plot-planned: two plotlines, three placeholder columns, a focused empty cell', async ({ page }) => {
      await openPlotEmpty(page);
      await openPlot(page);
      await addPlotline(page, 'Main plot');
      await addPlotline(page, "Kai's letters");
      for (let i = 0; i < 3; i++) await addColumn(page);
      await (await plotCell(page, 'Chapter 1', 'kai-letters')).focus();
      await page.keyboard.press('ArrowRight');
      const target = await plotCell(page, 'Chapter 2', 'kai-letters');
      await expect(target).toBeFocused();
      await expect(target).toHaveAttribute('data-empty', 'true');
      await expect(ptid(page, 'plot-column')).toHaveCount(3);
      await plotShot(page, 'plot-planned.png');
    });

    test('plot-cell-input: "Mara finds the letter" typed, not yet entered', async ({ page }) => {
      await openPlotEmpty(page);
      await openPlot(page);
      await addPlotline(page, 'Main plot');
      await addColumn(page);
      await (await plotCell(page, 'Chapter 1', 'main')).focus();
      await page.keyboard.type('Mara finds the letter');
      await expect(ptid(page, 'plot-cell-input')).toHaveValue('Mara finds the letter');
      await plotShot(page, 'plot-cell-input.png');
    });
  });

  test('plot-grid: the seed plot with the pacing ruler and the beat ledger', async ({ page }) => {
    await openSample(page);
    await openPlot(page);
    await expect(ptid(page, 'plot-beats')).toBeVisible();
    await expect(ptid(page, 'plot-margin')).toHaveAttribute('data-mode', 'ledger');
    await expect(plotCard(page, 'Letters in the Tide')).toHaveAttribute('data-stub', 'true');
    await page.mouse.move(0, 0);
    await plotShot(page, 'plot-grid.png');
  });

  test('plot-beats: an open beat armed from the ledger, each card ready to take it', async ({ page }) => {
    await openSample(page);
    await openPlot(page);
    await page.locator('[data-testid="plot-beat"][data-beat="debate"]').getByTestId('plot-beat-row').click();
    await expect(ptid(page, 'plot-arm')).toBeVisible();
    await page.mouse.move(0, 0);
    await plotShot(page, 'plot-beats.png');
  });

  test('plot-story: columns by story order', async ({ page }) => {
    await openSample(page);
    await openPlot(page);
    await ptid(page, 'plot-order-story').click();
    await expect(ptid(page, 'plot-view')).toHaveAttribute('data-order', 'story');
    await expect(ptid(page, 'plot-column')).toHaveCount(4);
    await plotShot(page, 'plot-story.png');
  });

  test('plot-card-menu: the card menu with the Plotlines group open', async ({ page }) => {
    await openSample(page);
    await openPlot(page);
    await plotCard(page, 'Cap Pos').focus();
    await page.keyboard.press('Shift+F10');
    await expect(ptid(page, 'plot-card-menu')).toBeVisible();
    await gridIdle(page);
    await ptid(page, 'plot-card-menu-plotlines').click();
    await expect(ptid(page, 'plot-card-menu-plotlines-harbour')).toBeVisible();
    await plotShot(page, 'plot-card-menu.png');
  });

  test.describe('dragging', () => {
    test.use({ mockConfig: { seed: 'plot', settings: { hintsSeen: ['bubble'] } } });
    test('plot-drag: mid-drag over another cell with Shift held, the add indicator', async ({ page }) => {
      await openSample(page);
      await openPlot(page);
      const target = await plotCell(page, 'Chapter 1: The Last Ferry', 'kai-letters');
      await page.getByTestId('plot-scroll').evaluate((el) => el.scrollTo(0, 0));
      await dragCard(page, plotCard(page, 'Platform at Dusk'), target, { shift: true, release: false, noScroll: true });
      await expect(plotCard(page, 'Platform at Dusk', 'main')).toHaveAttribute('data-dragging', 'true');
      await expect(target).toHaveAttribute('data-drop', 'true');
      await expect(target).toHaveAttribute('data-drop-mode', 'add');
      await expect(ptid(page, 'plot-drop-indicator')).toBeVisible();
      await page.evaluate(() => document.fonts.ready);
      await page.waitForTimeout(450);
      await expect(page).toHaveScreenshot('plot-drag.png', { mask: dynamic(page) });
      await page.keyboard.press('Escape');
      await page.mouse.up();
      await page.keyboard.up('Shift');
    });
  });

  test.describe('Indonesian', () => {
    test.use({ mockConfig: { seed: 'plot', settings: { hintsSeen: ['bubble'], locale: 'id' } } });
    test('plot-id: the grid in Indonesian', async ({ page }) => {
      await openSample(page);
      await openPlot(page);
      await expect(ptid(page, 'plot-add-plotline')).toHaveAccessibleName('Tambah jalur cerita');
      await expect(plotCard(page, 'Letters in the Tide')).toContainText('Belum ditulis');
      await plotShot(page, 'plot-id.png');
    });
  });

  test('structure-sheet: Custom… prefilled from Save the Cat', async ({ page }) => {
    await openSample(page);
    await openPlot(page);
    await pickOption(page, 'plot-structure', 'custom');
    await expect(ptid(page, 'structure-sheet')).toBeVisible();
    await expect(ptid(page, 'structure-row')).toHaveCount(15);
    await plotShot(page, 'structure-sheet.png');
  });

  test.describe('light', () => {
    test.use({ colorScheme: 'light', mockConfig: { seed: 'plot', settings: { hintsSeen: ['bubble'], theme: 'light', plotSynopses: true } } });
    test('plot-grid-light: synopses on and a card in the inspector', async ({ page }) => {
      await openSample(page);
      await openPlot(page);
      await expect(page.locator('html')).toHaveAttribute('data-theme', 'light');
      await plotCard(page, 'Cap Pos').click();
      await expect(ptid(page, 'plot-inspector')).toBeVisible();
      await page.mouse.move(0, 0);
      await plotShot(page, 'plot-grid-light.png');
    });
  });

  test.describe('light with beats', () => {
    test.use({ colorScheme: 'light', mockConfig: { seed: 'plot', settings: { hintsSeen: ['bubble'], theme: 'light' } } });
    test('plot-beats-light', async ({ page }) => {
      await openSample(page);
      await openPlot(page);
      await expect(page.locator('html')).toHaveAttribute('data-theme', 'light');
      await expect(ptid(page, 'plot-beats')).toBeVisible();
      await plotShot(page, 'plot-beats-light.png');
    });
  });
});

test.describe('screenshots (M7a, the Write view)', () => {
  test.use({ mockConfig: PLOT_SEED, viewport: { width: 1440, height: 900 } });

  async function lanterns(page: Page, unfold: boolean) {
    const u = await openSample(page);
    await openScene(page, 'Lanterns on the Water');
    await hideCaret(page);
    await expect(ptid(page, 'beat-chip')).toBeVisible();
    const toggle = ptid(page, 'context-stack-toggle');
    if (unfold !== ((await toggle.getAttribute('aria-expanded')) === 'true')) await toggle.click();
    await notesSettled(page);
    return u;
  }

  test('write-context: the stack unfolded and the beat chip', async ({ page }) => {
    await lanterns(page, true);
    await expect(ptid(page, 'context-item')).toHaveCount(3);
    await plotShot(page, 'write-context.png');
  });

  test('write-context-folded: the stack as one line of crumbs', async ({ page }) => {
    await lanterns(page, false);
    await expect(ptid(page, 'context-stack-toggle')).toContainText('Book › Part One: Low Tide');
    await plotShot(page, 'write-context-folded.png');
  });

  test('beat-menu: the beat chip\'s menu', async ({ page }) => {
    await lanterns(page, false);
    await ptid(page, 'beat-chip').click();
    await expect(ptid(page, 'beat-menu')).toBeVisible();
    await expect(ptid(page, 'beat-menu-beat-catalyst')).toHaveAttribute('aria-checked', 'true');
    await plotShot(page, 'beat-menu.png');
  });

  test('spine-beats: the spine with a mark per placed beat and a hairline per target', async ({ page }) => {
    await openSample(page);
    await openScene(page, 'Lanterns on the Water');
    await hideCaret(page);
    await expect(ptid(page, 'spine-beats')).toBeVisible();
    await expect(ptid(page, 'spine-beat')).toHaveCount(4);
    await expect(ptid(page, 'spine-beat-target')).toHaveCount(15);
    await settle(page);
    const track = (await ptid(page, 'spine-track').boundingBox())!;
    await expect(page).toHaveScreenshot('spine-beats.png', { mask: dynamic(page), clip: { x: Math.max(0, track.x - 40), y: track.y - 12, width: track.width + 80, height: track.height + 24 } });
  });

  test.describe('light', () => {
    test.use({ colorScheme: 'light', mockConfig: { seed: 'plot', settings: { hintsSeen: ['bubble'], theme: 'light' } } });
    test('write-context-light', async ({ page }) => {
      await lanterns(page, true);
      await expect(page.locator('html')).toHaveAttribute('data-theme', 'light');
      await plotShot(page, 'write-context-light.png');
    });
  });
});

for (const look of P2_LOOKS.filter((l) => l.name === 'paper' || l.name === 'high-contrast' || l.name === 'glass')) {
  test.describe(`screenshots (M7a, ${look.name})`, () => {
    test.use({ mockConfig: { seed: 'plot', vibrancy: look.vibrancy, settings: { theme: look.theme, hintsSeen: ['bubble'] } }, viewport: { width: 1440, height: 900 } });

    test(`theme-${look.name}-plot: the plot grid`, async ({ page }) => {
      await openSample(page);
      await openPlot(page);
      await expectLook(page, look);
      await expect(plotCard(page, 'Letters in the Tide')).toHaveAttribute('data-stub', 'true');
      await settle(page);
      await expect(page).toHaveScreenshot(`theme-${look.name}-plot.png`, { mask: dynamic(page), ...toleranceOf(look) });
    });
  });
}

test.describe('motion (M7a)', { tag: '@motion' }, () => {
  test.use({ mockConfig: PLOT_SEED, viewport: { width: 1440, height: 900 } });

  test('plot-card-settle: Alt+ArrowRight on a card, ≥ 3 distinct frames, one direction, ≤ 280 ms, a stable last frame', async ({ page }, testInfo) => {
    test.slow();
    await openSample(page);
    await openPlot(page);
    await hideCaret(page);
    const id = (await mock.findId(page, 'Platform at Dusk'))!;
    await plotCard(page, 'Platform at Dusk', 'main').focus();
    await settle(page);
    const grid = (await ptid(page, 'plot-grid').boundingBox())!;
    const region = { x: grid.x, y: grid.y, width: grid.width, height: Math.min(grid.height, 420) };
    await startProbe(
      page,
      `(() => {
        const el = document.querySelector('[data-testid="plot-card"][data-id="${id}"]');
        const anims = document.getAnimations().filter((a) => a.effect && a.effect.target && a.effect.target.closest && a.effect.target.closest('[data-testid="plot-card"]'));
        return { x: el ? el.getBoundingClientRect().x : null, durations: anims.map((a) => a.effect.getTiming().duration) };
      })()`,
    );
    const strip = await frameStrip(page, testInfo, 'plot-card-settle', () => page.keyboard.press('Alt+ArrowRight'), { frames: 16, intervalMs: 250, columns: 4, tileWidth: 400, playbackRate: 0.1, region });
    await expect.poll(async () => (await plotCell(page, 'Bab 2: Surat Garam', 'main').then((c) => c.getByTestId('plot-card-title').allInnerTexts()))).toContain('Platform at Dusk');
    const samples = await stopProbe<{ x: number | null; durations: number[] }>(page);
    console.log(`frame strips: ${strip.path} (${distinctFrames(strip)} distinct)`);
    expect(distinctFrames(strip)).toBeGreaterThanOrEqual(3);
    expect(strip.frames.at(-1)!.equals(strip.frames.at(-2)!), `${strip.path}: still moving at the end`).toBe(true);
    const xs = samples.map((s) => s.x).filter((x): x is number => x !== null);
    for (let i = 1; i < xs.length; i++) expect(xs[i], `x at sample ${i}: ${xs.slice(0, i + 1).join(', ')}`).toBeGreaterThanOrEqual(xs[i - 1] - 0.5);
    expect(xs.at(-1)!).toBeGreaterThan(xs[0] + 50);
    expect(new Set(xs.map((x) => Math.round(x))).size, 'in-between places').toBeGreaterThanOrEqual(3);
    const durations = samples.flatMap((s) => s.durations);
    expect(durations.length, 'a settle animation ran').toBeGreaterThan(0);
    for (const d of durations) expect(d).toBeLessThanOrEqual(280);
    for (const [i, c] of (await frameContrast(page, strip.frames)).entries()) expect(c, `frame #${i} is blank`).toBeGreaterThan(8);
  });

  test('context-stack: unfolding is ≤ 200 ms, the height goes through ≥ 2 in-between values, no frame overlaps the note below', async ({ page }, testInfo) => {
    test.slow();
    await page.setViewportSize({ width: 1440, height: 1400 });
    await openSample(page);
    await openScene(page, 'Lanterns on the Water');
    await hideCaret(page);
    const mentions = await mentionLines(page);
    await caretIn(page, mentions.find((m) => m.text === 'Kai Asano') ?? mentions[0]);
    await notesSettled(page);
    await settle(page);
    await expect(ptid(page, 'context-stack-toggle')).toHaveAttribute('aria-expanded', 'false');
    const margin = (await ptid(page, 'margin').boundingBox())!;
    const region = { x: margin.x - 8, y: margin.y, width: Math.min(margin.width + 16, 1440 - margin.x + 8), height: Math.min(margin.height, 900) };
    const probe = `(() => {
      const st = document.querySelector('[data-testid="context-stack"]');
      const b = ${NOTE_BOXES_EXPR};
      const durations = document.getAnimations()
        .filter((a) => a.effect && a.effect.target && a.effect.target.closest && a.effect.target.closest('[data-testid="context-stack"]'))
        .map((a) => Number(a.effect.getTiming().duration) + Number(a.effect.getTiming().delay || 0));
      return { h: st ? st.getBoundingClientRect().height : 0, syn: b.syn, card: b.card, durations };
    })()`;
    await startProbe(page, probe);
    const strip = await frameStrip(page, testInfo, 'context-stack', () => ptid(page, 'context-stack-toggle').click(), { frames: 16, intervalMs: 250, columns: 8, tileWidth: 200, playbackRate: 0.1, region });
    await expect(ptid(page, 'context-stack-list')).toBeVisible();
    const samples = await stopProbe<{ h: number; syn: number[] | null; card: number[] | null; durations: number[] }>(page);
    console.log(`frame strips: ${strip.path} (${distinctFrames(strip)} distinct)`);
    expect(distinctFrames(strip)).toBeGreaterThanOrEqual(3);
    expect(strip.frames.at(-1)!.equals(strip.frames.at(-2)!), `${strip.path}: still moving at the end`).toBe(true);
    const hs = samples.map((s) => s.h);
    for (let i = 1; i < hs.length; i++) expect(hs[i], `heights: ${hs.map((h) => h.toFixed(0)).join(' ')}`).toBeGreaterThanOrEqual(hs[i - 1] - 0.5);
    expect(new Set(hs.filter((h) => h > 1 && h < hs.at(-1)! - 1).map((h) => Math.round(h))).size, 'in-between heights').toBeGreaterThanOrEqual(2);
    for (const d of samples.flatMap((s) => s.durations)) expect(d).toBeLessThanOrEqual(200);
    for (const [i, s] of samples.entries()) {
      if (s.syn && s.card) expect(s.card[1] - (s.syn[1] + s.syn[3]), `sample #${i}: the synopsis note vs the card below`).toBeGreaterThanOrEqual(21);
    }
    for (const [i, c] of (await frameContrast(page, strip.frames)).entries()) expect(c, `frame #${i} is blank`).toBeGreaterThan(5);
    const settled = await page.screenshot({ animations: 'allow', caret: 'initial', scale: 'css', clip: region });
    expect(settled.equals(strip.frames.at(-1)!), 'the last frame is the settled margin').toBe(true);
  });

  test.describe('reduced motion', () => {
    test.use({ contextOptions: { reducedMotion: 'reduce' } });

    test('a grid move and the stack animate nothing', async ({ page }) => {
      await openSample(page);
      await openPlot(page);
      await page.waitForTimeout(600);
      const animations = () => page.evaluate(() => document.getAnimations().filter((a) => !(a.effect as KeyframeEffect | null)?.target || !((a.effect as KeyframeEffect).target as Element).closest?.('.cm-cursorLayer')).length);
      await plotCard(page, 'Platform at Dusk', 'main').focus();
      await page.keyboard.press('Alt+ArrowRight');
      await expect.poll(async () => (await plotCell(page, 'Bab 2: Surat Garam', 'main').then((c) => c.getByTestId('plot-card-title').allInnerTexts()))).toContain('Platform at Dusk');
      expect(await animations()).toBe(0);
      await openScene(page, 'Lanterns on the Water');
      await ptid(page, 'context-stack-toggle').click();
      await expect(ptid(page, 'context-stack-list')).toBeVisible();
      expect(await animations()).toBe(0);
    });
  });
});

const PLAN_SEED = { seed: 'plan', settings: { hintsSeen: ['bubble'] } } as const;

async function m7bShot(page: Page, name: string, opts: Record<string, unknown> = {}) {
  await hideCaret(page);
  await settle(page);
  await expect(page).toHaveScreenshot(name, { mask: dynamic(page), ...opts });
}

async function planAt(page: Page, step: StepNo) {
  await openPlan(page);
  await toStep(page, step);
  await expect(ptid(page, 'plan-panel')).toHaveAttribute('data-step', String(step));
}

test.describe('screenshots (M7b, the Plan view)', () => {
  test.use({ mockConfig: PLAN_SEED, viewport: { width: 1440, height: 900 } });

  for (const step of [1, 2, 3, 4, 5, 6, 7] as const) {
    test(`plan-${step}: step ${step} of seed plan`, async ({ page }) => {
      test.slow();
      await planAt(page, step);
      await expect(ptid(page, 'plan-step').nth(step - 1)).toHaveAttribute('aria-current', 'step');
      if (step === 1) await expect(ptid(page, 'plan-logline')).toHaveValue(/ferry that stopped running/);
      if (step === 3) await expect(ptid(page, 'plan-character')).toHaveCount(4);
      if (step === 4) await expect(ptid(page, 'plan-folder')).toHaveCount(4);
      if (step === 5) await expect(ptid(page, 'plan-chart')).toHaveCount(4);
      if (step === 6) await expect(ptid(page, 'plan-scene')).toHaveCount(6);
      if (step === 7) await expect(ptid(page, 'plan-note')).toHaveCount(6);
      await m7bShot(page, `plan-${step}.png`);
    });
  }

  test.describe('light', () => {
    test.use({ colorScheme: 'light', mockConfig: { seed: 'plan', settings: { hintsSeen: ['bubble'], theme: 'light' } } });
    for (const step of [1, 4, 6] as const) {
      test(`plan-${step}-light`, async ({ page }) => {
        test.slow();
        await planAt(page, step);
        await expect(page.locator('html')).toHaveAttribute('data-theme', 'light');
        await m7bShot(page, `plan-${step}-light.png`);
      });
    }
  });

  test.describe('plan-empty', () => {
    test.use({ mockConfig: { seed: 'plan-empty', settings: { hintsSeen: ['bubble'] } } });
    test('plan-empty: step 1 of a project with nothing written', async ({ page }) => {
      await openPlanEmpty(page);
      await expect(ptid(page, 'plan-view')).toHaveAttribute('data-step', '1');
      await expect(ptid(page, 'plan-logline')).toHaveValue('');
      await m7bShot(page, 'plan-empty.png');
    });
  });

  test.describe('plan-id', () => {
    test.use({ mockConfig: { seed: 'plan', settings: { hintsSeen: ['bubble'], locale: 'id' } } });
    test('plan-id: step 4 in Indonesian', async ({ page }) => {
      await planAt(page, 4);
      await expect(ptid(page, 'plan-step').nth(3).getByTestId('plan-step-name')).toHaveText('Satu halaman');
      await m7bShot(page, 'plan-id.png');
    });
  });
});

for (const look of P2_LOOKS.filter((l) => l.name === 'paper' || l.name === 'high-contrast' || l.name === 'glass')) {
  test.describe(`screenshots (M7b, ${look.name})`, () => {
    test.use({ mockConfig: { seed: 'plan', vibrancy: look.vibrancy, settings: { theme: look.theme, hintsSeen: ['bubble'] } }, viewport: { width: 1440, height: 900 } });

    test(`theme-${look.name}-plan: Plan step 3`, async ({ page }) => {
      await planAt(page, 3);
      await expectLook(page, look);
      await hideCaret(page);
      await settle(page);
      await expect(page).toHaveScreenshot(`theme-${look.name}-plan.png`, { mask: dynamic(page), ...toleranceOf(look) });
    });
  });
}

test.describe('screenshots (M7b, the family panel)', () => {
  test.use({ mockConfig: { seed: 'mockup', settings: { hintsSeen: ['bubble'] } }, viewport: { width: 1440, height: 900 } });

  async function esFamily(page: Page) {
    const u = await openSample(page);
    await openNames(page);
    await onlyCulture(page, 'es');
    await openFamilyFromRow(page, u.names.rows.first());
    await chooseCandidate(await addSlot(page, 'father'), 0);
    await chooseCandidate(await addSlot(page, 'mother'), 0);
    await addSlot(page, 'child');
    await expect(ptid(page, 'family-member')).toHaveCount(2);
    await expect(ptid(page, 'family-slot').filter({ has: page.locator('[data-testid="family-candidate"]') })).toHaveCount(1);
    return u;
  }

  test('family-panel: an es person, father and mother chosen, a child slot choosing', async ({ page }) => {
    await esFamily(page);
    await m7bShot(page, 'family-panel.png');
  });

  test.describe('light', () => {
    test.use({ colorScheme: 'light', mockConfig: { seed: 'mockup', settings: { hintsSeen: ['bubble'], theme: 'light' } } });
    test('family-panel-light', async ({ page }) => {
      test.slow();
      await esFamily(page);
      await expect(page.locator('html')).toHaveAttribute('data-theme', 'light');
      await m7bShot(page, 'family-panel-light.png');
    });
  });

  test('family-rules: a ko person, Generation "first syllable", a sibling slot', async ({ page }) => {
    const u = await openSample(page);
    await openNames(page);
    await onlyCulture(page, 'ko');
    await openFamilyFromRow(page, u.names.rows.first());
    await pickOption(page, ptid(page, 'family-rule-generation'), 'first');
    await addSlot(page, 'sibling');
    await expect(ptid(page, 'family-rule-generation')).toHaveAttribute('data-value', 'first');
    await m7bShot(page, 'family-rules.png');
  });

  test('entry-relations: the new mother\'s desk with "Mara Kisaragi\'s mother"', async ({ page }) => {
    const u = await openSample(page);
    await u.spineTile('codex').click();
    await openEntry(page, 'Mara Kisaragi');
    await ptid(page, 'entry-family').click();
    await chooseCandidate(await addSlot(page, 'mother'), 0);
    const mark = await ipcMark(page);
    await ptid(page, 'family-create-all').click();
    const made = await waitForIpc(page, 'family_create', { since: mark });
    const [, id] = (made.result as { ids: string[] }).ids;
    await expect(ptid(page, 'family-panel')).toBeHidden();
    await u.spineTile('codex').click();
    await u.codexRowId(id).click();
    await expect(ptid(page, 'entry-relation')).toHaveAttribute('data-of', 'maraksrg');
    await expect(ptid(page, 'entry-relation')).toContainText("Mara Kisaragi's mother");
    await m7bShot(page, 'entry-relations.png');
  });
});

test.describe('screenshots (M7b, Lore)', () => {
  test.use({ mockConfig: { seed: 'lore', settings: { hintsSeen: ['bubble'] } }, viewport: { width: 1440, height: 900 } });

  test('lore-entry: Lantern festival on the Entry desk with its switch', async ({ page }) => {
    const u = await openSample(page);
    await u.spineCodex.click();
    await openEntry(page, 'Lantern festival');
    await expect(ptid(page, 'entry-link')).toHaveAttribute('aria-checked', 'true');
    await expect(u.appearsRows).toHaveCount(1);
    await m7bShot(page, 'lore-entry.png');
  });

  test.describe('light', () => {
    test.use({ colorScheme: 'light', mockConfig: { seed: 'lore', settings: { hintsSeen: ['bubble'], theme: 'light' } } });
    test('lore-entry-light', async ({ page }) => {
      const u = await openSample(page);
      await u.spineCodex.click();
      await openEntry(page, 'Lantern festival');
      await expect(page.locator('html')).toHaveAttribute('data-theme', 'light');
      await m7bShot(page, 'lore-entry-light.png');
    });
  });

  test('lore-card: a scene with lore marks and the margin card', async ({ page }) => {
    const u = await openSample(page);
    await openScene(page, 'Lanterns on the Water');
    await hideCaret(page);
    await caretOnMention(page, 'lorefest');
    await expect(u.codexCard).toHaveAttribute('data-entry-id', 'lorefest');
    await expect(u.marks('lorefest').first()).toHaveAttribute('data-kind', 'lore');
    await expect(u.codexLeader).toHaveCount(1);
    await page.mouse.move(0, 0);
    await page.waitForTimeout(500);
    await expect(page).toHaveScreenshot('lore-card.png', { mask: dynamic(page) });
  });

  test('lore-contents: Contents filtered to Lore', async ({ page }) => {
    const u = await openSample(page);
    await openScene(page, 'Lanterns on the Water');
    await u.spineCodex.click();
    await expect.poll(() => markedSection(page)).toBe('codex');
    await u.codexGroup('lore').getByTestId('codex-filter').click();
    await expect(u.codexRows).toHaveCount(2);
    await expect(ptid(page, 'codex-filter-all')).toBeVisible();
    await settle(page);
    await expect(page.getByTestId('contents')).toHaveScreenshot('lore-contents.png');
  });
});

test.describe('motion (M7b, the Plan)', { tag: '@motion' }, () => {
  test.use({ mockConfig: PLAN_SEED, viewport: { width: 1440, height: 900 } });

  test('plan-step: Next fades the panel in and lifts it ≤ 4 px, ≥ 3 distinct frames, ≤ 200 ms, a stable last frame', async ({ page }, testInfo) => {
    test.slow();
    await openPlan(page);
    await hideCaret(page);
    await page.addStyleTag({ content: '* { caret-color: transparent !important; }' });
    await settle(page);
    const box = (await ptid(page, 'plan-panel').boundingBox())!;
    const region = { x: Math.max(0, box.x - 8), y: Math.max(0, box.y - 8), width: Math.min(box.width + 16, 1440), height: Math.min(box.height + 16, 600) };
    await startProbe(
      page,
      `(() => {
        const p = document.querySelector('[data-testid="plan-panel"]');
        const anims = document.getAnimations().filter((a) => a.effect && a.effect.target && a.effect.target.closest && a.effect.target.closest('[data-testid="plan-panel"]'));
        return { step: p ? p.getAttribute('data-step') : null, op: p ? Number(getComputedStyle(p).opacity) : null, top: p ? p.getBoundingClientRect().top : null, durations: anims.map((a) => Number(a.effect.getTiming().duration) + Number(a.effect.getTiming().delay || 0)) };
      })()`,
    );
    const strip = await frameStrip(page, testInfo, 'plan-step', () => ptid(page, 'plan-next').click(), { frames: 16, intervalMs: 250, columns: 4, tileWidth: 400, playbackRate: 0.1, region });
    await expect(ptid(page, 'plan-view')).toHaveAttribute('data-step', '4');
    const samples = await stopProbe<{ step: string | null; op: number | null; top: number | null; durations: number[] }>(page);
    console.log(`frame strips: ${strip.path} (${distinctFrames(strip)} distinct)`);
    expect(distinctFrames(strip)).toBeGreaterThanOrEqual(3);
    expect(strip.frames.at(-1)!.equals(strip.frames.at(-2)!), `${strip.path}: still moving at the end`).toBe(true);
    const incoming = samples.filter((s) => s.step === '4' && s.op !== null && s.top !== null);
    const ops = incoming.map((s) => s.op!);
    for (let i = 1; i < ops.length; i++) expect(ops[i], `opacity: ${ops.map((o) => o.toFixed(2)).join(' ')}`).toBeGreaterThanOrEqual(ops[i - 1] - 0.001);
    expect(ops.at(-1)).toBe(1);
    expect(Math.min(...ops), 'it starts faded').toBeLessThan(0.6);
    expect(new Set(ops.map((o) => o.toFixed(2))).size, 'in-between opacities').toBeGreaterThanOrEqual(3);
    const tops = incoming.map((s) => s.top!);
    const rest = tops.at(-1)!;
    for (let i = 1; i < tops.length; i++) expect(tops[i], `tops: ${tops.map((x) => x.toFixed(1)).join(' ')}`).toBeLessThanOrEqual(tops[i - 1] + 0.3);
    expect(tops[0] - rest).toBeLessThanOrEqual(4.5);
    expect(tops[0] - rest, 'it lifts').toBeGreaterThan(1);
    for (const d of samples.flatMap((s) => s.durations)) expect(d).toBeLessThanOrEqual(200);
    expect(samples.flatMap((s) => s.durations).length, 'an animation ran').toBeGreaterThan(0);
    for (const [i, c] of (await frameContrast(page, strip.frames)).entries()) {
      if (i === 0) continue;
      expect(c, `frame #${i} is blank`).toBeGreaterThan(5);
    }
  });

  test.describe('reduced motion', () => {
    test.use({ contextOptions: { reducedMotion: 'reduce' } });
    test('a step change animates nothing', async ({ page }) => {
      await openPlan(page);
      await page.waitForTimeout(500);
      const animations = () => page.evaluate(() => document.getAnimations().filter((a) => !(a.effect as KeyframeEffect | null)?.target || !((a.effect as KeyframeEffect).target as Element).closest?.('.cm-cursorLayer')).length);
      await toStep(page, 6);
      await ptid(page, 'plan-back').click();
      await expect(ptid(page, 'plan-view')).toHaveAttribute('data-step', '5');
      expect(await animations()).toBe(0);
    });
  });
});

test.describe('screenshots (M10)', () => {
  test.use({ viewport: { width: 1440, height: 900 } });
  const UPDATES = '[data-testid="settings-updates"]';
  const settingsUpdates = async (page: Page) => {
    await openSettings(page, 'about');
    await page.locator(UPDATES).evaluate((el) => el.scrollIntoView({ block: 'start', behavior: 'instant' }));
    await page.mouse.move(0, 0);
    await page.waitForTimeout(450);
  };
  const ready = async (page: Page) => {
    await page.evaluate(() => window.__kalemMock!.update.offer({ version: '0.1.0-alpha.4', notes: 'The save toast no longer covers the title.\nNames keep their macrons in the shortlist.' }));
    await page.locator('[data-testid="update-check"]').click();
    await page.locator('[data-testid="update-restart"]').waitFor();
    await page.locator('[data-testid="update-notes"] summary').click();
  };

  test.describe('alpha, updates on', () => {
    test.use({ mockConfig: { update: { on: true, version: '0.1.0-alpha.3', note_seen: true } } });
    test('report-sheet: the story, a screenshot, the details; report-sheet-sent', async ({ page }) => {
      await openSample(page);
      await page.getByTestId('titlebar-alpha').click();
      await page.getByTestId('report-story').fill('After I rename a chapter in Contents, Compile to PDF says it failed. Renaming it back makes it work again.');
      await pageSettled(page);
      const png = await page.screenshot({ clip: { x: 60, y: 40, width: 300, height: 300 } });
      await page.getByTestId('report-shot-input').setInputFiles({ name: 'shot.png', mimeType: 'image/png', buffer: png });
      await expect(page.getByTestId('report-shot-preview')).toBeVisible();
      await page.getByTestId('report-email').fill('writer@example.com');
      await page.locator('[data-testid="report-details"] summary').click();
      await page.getByTestId('report-sheet').evaluate((el) => (el.scrollTop = 0));
      await page.mouse.move(0, 0);
      await page.waitForTimeout(450);
      await expect(page).toHaveScreenshot('report-sheet.png', { mask: dynamic(page) });
      await page.getByTestId('report-send').click();
      await expect(page.getByTestId('report-sent')).toBeVisible();
      await page.waitForTimeout(300);
      await expect(page.getByTestId('report-sheet')).toHaveScreenshot('report-sheet-sent.png');
    });
    test('titlebar-alpha: the pill after the wordmark', async ({ page }) => {
      await openSample(page);
      await page.mouse.move(0, 0);
      await page.waitForTimeout(450);
      await expect(page.getByTestId('titlebar')).toHaveScreenshot('titlebar-alpha.png');
    });
    test('settings-updates: ready, the notes open; settings-updates-failed', async ({ page }) => {
      await openSample(page);
      await settingsUpdates(page);
      await ready(page);
      await page.waitForTimeout(300);
      await expect(page.getByTestId('settings-sheet')).toHaveScreenshot('settings-updates.png', { mask: [page.locator('[data-testid="about-version"]')] });
      expect(await axeCheck(page, UPDATES)).toEqual([]);
    });
    test('settings-updates-failed: a refused update', async ({ page }) => {
      await openSample(page);
      await settingsUpdates(page);
      await page.evaluate(() => window.__kalemMock!.update.fail('bad_signature'));
      await page.locator('[data-testid="update-check"]').click();
      await expect(page.locator('[data-testid="update-status"]')).toHaveAttribute('data-failure', 'bad_signature');
      await page.waitForTimeout(300);
      await expect(page.getByTestId('settings-sheet')).toHaveScreenshot('settings-updates-failed.png');
      expect(await axeCheck(page, UPDATES)).toEqual([]);
    });
    test('settings-about-alpha: the version, the pill, the channel and the backup line', async ({ page }) => {
      const u = await openSample(page);
      await openSettings(page, 'about');
      await u.settingsAbout.evaluate((el) => el.scrollIntoView({ block: 'start', behavior: 'instant' }));
      await page.mouse.move(0, 0);
      await page.waitForTimeout(450);
      await expect(page.getByTestId('settings-sheet')).toHaveScreenshot('settings-about-alpha.png');
      expect(await axeCheck(page, '[data-testid="settings-about"]')).toEqual([]);
    });
    test('axe: Updates idle and downloading', async ({ page }) => {
      await openSample(page);
      await settingsUpdates(page);
      expect(await axeCheck(page, UPDATES)).toEqual([]);
      await page.evaluate(() => {
        window.__kalemMock!.update.hold();
        window.__kalemMock!.update.offer({ version: '0.1.0-alpha.4' });
      });
      await page.locator('[data-testid="update-check"]').click();
      await page.locator('[data-testid="update-progress"]').waitFor();
      expect(await axeCheck(page, UPDATES)).toEqual([]);
    });
  });

  test.describe('alpha, light', () => {
    test.use({ colorScheme: 'light', mockConfig: { update: { on: true, version: '0.1.0-alpha.3', note_seen: true }, settings: { theme: 'utsuwa-light' } } });
    test('settings-updates-light', async ({ page }) => {
      await openSample(page);
      await settingsUpdates(page);
      await ready(page);
      await page.waitForTimeout(300);
      await expect(page.getByTestId('settings-sheet')).toHaveScreenshot('settings-updates-light.png', { mask: [page.locator('[data-testid="about-version"]')] });
      expect(await axeCheck(page, UPDATES)).toEqual([]);
    });
  });

  test.describe('the first-launch note', () => {
    test.use({ mockConfig: { update: { on: true, version: '0.1.0-alpha.3' } } });
    test('welcome-alpha-note', async ({ page }) => {
      await gotoWelcome(page);
      await page.mouse.move(0, 0);
      await page.waitForTimeout(450);
      await expect(page).toHaveScreenshot('welcome-alpha-note.png', { mask: dynamic(page) });
      expect(await axeCheck(page, '[data-testid="alpha-note"]')).toEqual([]);
    });
  });

  test.describe('the first-launch note, Indonesian', () => {
    test.use({ mockConfig: { update: { on: true, version: '0.1.0-alpha.3' }, settings: { locale: 'id' } } });
    test('welcome-alpha-note-id', async ({ page }) => {
      await gotoWelcome(page);
      await page.mouse.move(0, 0);
      await page.waitForTimeout(450);
      await expect(page).toHaveScreenshot('welcome-alpha-note-id.png', { mask: dynamic(page) });
    });
  });

  test.describe('the first-launch note, light', () => {
    test.use({ colorScheme: 'light', mockConfig: { update: { on: true, version: '0.1.0-alpha.3' }, settings: { theme: 'utsuwa-light' } } });
    test('axe: the note in Utsuwa Light', async ({ page }) => {
      await gotoWelcome(page);
      expect(await axeCheck(page, '[data-testid="alpha-note"]')).toEqual([]);
    });
  });
});
