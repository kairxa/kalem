import { preview } from '../helpers/sync-preview';
import type { Page } from '@playwright/test';
import { copyFile, mkdir } from 'node:fs/promises';

import { LANTERNS_BODY, SAMPLE_ROOT, SAMPLE_TITLE } from '../../src/dev/mock-backend';
import { expect, test } from '../fixtures';
import { distinctFrames, frameContrast, frameStrip, paddedBox, seekAnimation, startProbe, stopProbe } from '../helpers/frameStrip';
import { addSlot, chooseCandidate, onlyCulture, openFamilyFromRow } from '../helpers/family';
import { mock, waitForIpc } from '../helpers/ipc';
import { UPD, upd } from '../helpers/update';
import { openPlan, openPlanEmpty, toStep } from '../helpers/plan';
import { addColumn, addPlotline, card as plotCard, cell as plotCell, dragCard, openPlot, openPlotEmpty, tid as ptid } from '../helpers/plot';
import { pickOption } from '../helpers/select';
import { MOCK_SCRIV_SOURCE } from '../helpers/importOutline';
import { caretLineText, paragraphAt } from '../helpers/images';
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
  openCardMenu,
  openCreateEntry,
  openCompile,
  openDetails,
  openEntry,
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
  settled,
  setCaret,
  showView,
  starName,
  ui,
} from '../helpers/ui';

import { reviewOutput as out, shot } from './shot';

async function still(page: Page) {
  await page.mouse.move(0, 0);
  await page.waitForTimeout(600);
}

test('01 welcome', async ({ page }) => {
  await gotoWelcome(page);
  await page.mouse.move(0, 0);
  await shot(page, '01-welcome');
});

test('02 write view with Contents open', async ({ page }) => {
  await openSample(page);
  await openScene(page, 'Platform at Dusk');
  await page.mouse.move(0, 0);
  await shot(page, '02-write-contents-open');
});

test('03 write view, Contents folded', async ({ page }) => {
  const u = await openSample(page);
  await openScene(page, 'Platform at Dusk');
  await page.keyboard.press('Control+Backslash');
  await expect(u.contentsToggle).toHaveAttribute('aria-expanded', 'false');
  await page.mouse.move(0, 0);
  await page.waitForTimeout(600);
  await shot(page, '03-write-contents-folded');
});

test('04 binder row menu and trash', async ({ page }) => {
  const u = await openSample(page);
  await openScene(page, 'Toko Alat Tulis Kisaragi');
  await u.node('Cap Pos').hover();
  await u.nodeMenu('Cap Pos').click();
  await u.menuItem('Move to trash').click();
  await expect(u.trashNode('Cap Pos')).toBeVisible();
  await u.node('Platform at Dusk').hover();
  await u.nodeMenu('Platform at Dusk').click();
  await expect(page.getByRole('menu')).toBeVisible();
  await shot(page, '04-binder-menu-trash');
});

test('05 conflict toast and "Not saved"', async ({ page, guard }) => {
  guard.allow(/conflict/i);
  const u = await openSample(page);
  await openScene(page, 'Platform at Dusk');
  await mock.conflictNext(page);
  await u.editor.click();
  await page.keyboard.type(' A conflicting edit.');
  await expect(u.toasts.first()).toBeVisible({ timeout: 5000 });
  await mock.busy(page, Infinity);
  await page.keyboard.type(' Locked file.');
  await expect(u.saveState).toHaveAttribute('data-state', 'unsaved', { timeout: 8000 });
  await page.mouse.move(0, 0);
  await shot(page, '05-conflict-toast-unsaved');
});

test('06 live styling: markup only on the caret line', async ({ page }) => {
  const u = await openSample(page);
  await openScene(page, 'Lanterns on the Water');
  await page.keyboard.press('Control+Backslash');
  await expect(u.contentsToggle).toHaveAttribute('aria-expanded', 'false');
  await caretAfter(page, 'seven');
  await still(page);
  await shot(page, '06-editor-live');
});

test.describe('midnight session', () => {
  test.use({ mockConfig: { settings: { sessionMode: 'midnight' } } });

  test('07 focus mode', async ({ page }) => {
    const u = await openSample(page);
    await openScene(page, 'Platform at Dusk');
    await caretAfter(page, 'small and patient');
    await page.keyboard.press('Control+Period');
    await expect(u.app).toHaveAttribute('data-focus', 'true');
    await still(page);
    await shot(page, '07-focus');
  });

  test('08 binder: statuses, labels, counts, spine progress, meter', async ({ page }) => {
    await openSample(page);
    await openScene(page, 'Lanterns on the Water');
    await still(page);
    await shot(page, '08-binder-status');
  });

  test('09 settings sheet', async ({ page }) => {
    await openSample(page);
    await openScene(page, 'Platform at Dusk');
    await openSettings(page);
    await still(page);
    await shot(page, '09-settings');
  });

  test('10 status submenu on a row', async ({ page }) => {
    const u = await openSample(page);
    await openScene(page, 'Cap Pos');
    await u.node('Cap Pos').hover();
    await u.nodeMenu('Cap Pos').click();
    const sub = page.getByTestId('binder-menu-status');
    if (await sub.isVisible()) await sub.click();
    await expect(page.getByTestId('binder-menu-status-draft')).toBeVisible();
    await shot(page, '10-status-menu');
  });
});

test.describe('light theme', () => {
  test.use({ colorScheme: 'light', mockConfig: { settings: { sessionMode: 'midnight' } } });

  test('11 light: write view with Contents', async ({ page }) => {
    await openSample(page);
    await openScene(page, 'Lanterns on the Water');
    await still(page);
    await shot(page, '11-light-binder');
  });

  test('12 light: focus mode', async ({ page }) => {
    const u = await openSample(page);
    await openScene(page, 'Platform at Dusk');
    await caretAfter(page, 'small and patient');
    await page.keyboard.press('Control+Period');
    await expect(u.app).toHaveAttribute('data-focus', 'true');
    await still(page);
    await shot(page, '12-light-focus');
  });

  test('13 light: settings', async ({ page }) => {
    await openSample(page);
    await openScene(page, 'Platform at Dusk');
    await openSettings(page);
    await still(page);
    await shot(page, '13-light-settings');
  });
});

test.describe('Bahasa Indonesia', () => {
  test.use({ locale: 'id-ID' });
  test('14 Indonesian UI with counts', async ({ page }) => {
    await openSample(page);
    await openScene(page, 'Toko Alat Tulis Kisaragi');
    await still(page);
    await shot(page, '14-id-binder');
  });
});

async function partBoard(page: Page) {
  await openSample(page);
  await openScene(page, 'Lanterns on the Water');
  return showView(page, 'corkboard');
}

test('15 corkboard', async ({ page }) => {
  await partBoard(page);
  await still(page);
  await shot(page, '15-corkboard');
});

test('17 outliner', async ({ page }) => {
  const u = await partBoard(page);
  await showView(page, 'outliner');
  await u.head('words').getByTestId('outliner-sort').click();
  await still(page);
  await shot(page, '17-outliner');
});

test('18 inspector in the Write view', async ({ page }) => {
  const u = await openSample(page);
  await openScene(page, 'Platform at Dusk');
  await page.keyboard.press('Control+Backslash');
  await expect(u.inspector).toBeVisible();
  await still(page);
  await shot(page, '18-inspector');
});

test('19 collections: Contents and a smart collection board', async ({ page }) => {
  const u = await openSample(page);
  await u.spineCollections.click();
  await u.collectionRow('Scenes with Kai').click();
  await expect.poll(() => cardTitles(page)).toEqual(['Cap Pos', 'Kai Returns']);
  await still(page);
  await shot(page, '19-collections');
});

test('20 smart collection editor', async ({ page, guard }) => {
  guard.allow(/collection_preview rejected: .*"kind":"invalid"/);
  const u = await openSample(page);
  await u.spineCollections.click();
  await u.collectionNewSmart.click();
  await expect(u.collectionEditor).toBeVisible();
  await u.ce.status('draft').check();
  await u.ce.text.fill('(');
  await u.ce.regex.check();
  await expect(u.ce.error).toBeVisible();
  await still(page);
  await shot(page, '20-collection-editor');
});

test('22 card menu', async ({ page }) => {
  const u = await partBoard(page);
  await openCardMenu(page, 'Cap Pos');
  await u.cardMenuList.getByRole('menuitem', { name: 'Status' }).click();
  await shot(page, '22-card-menu');
});

test.describe('light theme (M2)', () => {
  test.use({ colorScheme: 'light' });
  test('16 light: corkboard', async ({ page }) => {
    await partBoard(page);
    await still(page);
    await shot(page, '16-light-corkboard');
  });
});

test.describe('Bahasa Indonesia (M2)', () => {
  test.use({ locale: 'id-ID' });
  test('21 Indonesian corkboard', async ({ page }) => {
    await partBoard(page);
    await expect(ui(page).boardSwitch('corkboard')).toContainText('Papan');
    await still(page);
    await shot(page, '21-id-corkboard');
  });
});

const ROOFTOP = 'Before the rooftop rewrite';

test('23 history: scene versions and the inline compare', async ({ page }) => {
  const u = await openHistory(page, 'Platform at Dusk');
  await u.versionsOf('snapshot').filter({ hasText: ROOFTOP }).click();
  await expect(u.compareIns).toHaveCount(2);
  await still(page);
  await shot(page, '23-history');
});

test('24 history: side by side', async ({ page }) => {
  const u = await openHistory(page, 'Platform at Dusk');
  await u.versionsOf('snapshot').filter({ hasText: 'First draft done' }).click();
  await u.compareLayout.click();
  await expect(u.compareView).toHaveAttribute('data-layout', 'side');
  await still(page);
  await shot(page, '24-history-side');
});

test('25 history: project scope, the changed scenes', async ({ page }) => {
  const u = await openHistory(page);
  await u.versionsOf('snapshot').filter({ hasText: 'First draft done' }).click();
  await expect(u.versionChanges).toBeVisible();
  await still(page);
  await shot(page, '25-history-project');
});

test('27 writing tab', async ({ page }) => {
  const u = await openHistory(page);
  await u.historyTab('writing').click();
  await expect(u.statsBars).toHaveCount(30);
  await still(page);
  await shot(page, '27-writing');
});

test('28 search with a replacement preview', async ({ page }) => {
  const u = await openSample(page);
  await openScene(page, 'Platform at Dusk');
  await openSearch(page);
  await page.keyboard.type('ferry');
  await u.search.replace.click();
  await page.keyboard.type('boat');
  await expect(u.search.hits.locator('ins')).toHaveCount(2);
  await still(page);
  await shot(page, '28-search');
});

test('29 sync conflict, side by side', async ({ page }) => {
  const u = await openSample(page);
  await mock.dropConflictOf(page, 'Platform at Dusk', 'syncthing');
  await mock.dropConflictOf(page, 'Cap Pos', 'dropbox');
  await u.spineHistory.click();
  await u.conflictRow('syncthing').click();
  await expect(u.conflictView).toBeVisible();
  await still(page);
  await shot(page, '29-conflict');
});

test('30 conflict: merge by hand', async ({ page }) => {
  const u = await openSample(page);
  await mock.dropConflictOf(page, 'Platform at Dusk', 'syncthing');
  await u.spineHistory.click();
  await u.conflictRow('syncthing').click();
  await u.conflictMerge.click();
  await expect(u.conflictMergeText).toBeVisible();
  await still(page);
  await shot(page, '30-conflict-merge');
});

test('31 snapshot sheet', async ({ page }) => {
  const u = await openSample(page);
  await openScene(page, 'Platform at Dusk');
  await page.keyboard.press('Control+Shift+S');
  await expect(u.snapshotTitle).toBeFocused();
  await page.keyboard.type('Before the ferry scene');
  await still(page);
  await shot(page, '31-snapshot-sheet');
});

test('34 restore asks first, a day unfolded', async ({ page }) => {
  const u = await openHistory(page, 'Platform at Dusk');
  await u.versionDayToggle.nth(1).click();
  await u.versionsOf('checkpoint').first().click();
  await expect(u.compareView).toBeVisible();
  await u.restoreVersion.click();
  await expect(u.restoreConfirm).toBeVisible();
  await still(page);
  await shot(page, '34-restore-confirm');
});

test.describe('light theme (M3)', () => {
  test.use({ colorScheme: 'light' });
  test('26 light: history', async ({ page }) => {
    const u = await openHistory(page, 'Platform at Dusk');
    await u.versionsOf('snapshot').filter({ hasText: ROOFTOP }).click();
    await expect(u.compareIns).toHaveCount(2);
    await still(page);
    await shot(page, '26-light-history');
  });
});

test.describe('Bahasa Indonesia (M3)', () => {
  test.use({ locale: 'id-ID' });
  test('32 Indonesian history', async ({ page }) => {
    const u = await openHistory(page, 'Platform at Dusk');
    await expect(u.historyView).toContainText('Riwayat');
    await u.versionsOf('snapshot').filter({ hasText: ROOFTOP }).click();
    await still(page);
    await shot(page, '32-id-history');
  });
  test('33 Indonesian writing tab', async ({ page }) => {
    const u = await openHistory(page);
    await u.historyTab('writing').click();
    await expect(u.statsBars).toHaveCount(30);
    await still(page);
    await shot(page, '33-id-writing');
  });
});

for (const [n, style] of [
  ['35', 'spaced'],
  ['36', 'book'],
] as const) {
  test.describe(`${n} paragraphs ${style}`, () => {
    test.use({ mockConfig: { settings: { paragraphStyle: style } } });
    test(`${n} editor, ${style} paragraphs`, async ({ page }) => {
      const u = await openSample(page);
      await openScene(page, 'Lanterns on the Water');
      await page.keyboard.press('Control+Backslash');
      await expect(u.contentsToggle).toHaveAttribute('aria-expanded', 'false');
      await setCaret(page, LANTERNS_BODY.length - 1);
      await still(page);
      await shot(page, `${n}-editor-${style}`);
    });
  });
}

test('37 margin: Details unfolded', async ({ page }) => {
  const u = await openSample(page);
  await openScene(page, 'Platform at Dusk');
  await page.keyboard.press('Control+Backslash');
  await expect(u.contentsToggle).toHaveAttribute('aria-expanded', 'false');
  await openDetails(page, { every: false });
  await still(page);
  await shot(page, '37-margin-details');
});

test('38 the empty desk', async ({ page }) => {
  const u = await openSample(page);
  await expect(u.editorEmpty).toBeVisible();
  await still(page);
  await shot(page, '38-empty-desk');
});

test('39 spine: the mark on Trash, the bookmark on the open scene (Contents scrolled)', async ({ page }) => {
  const u = await openSample(page);
  await openScene(page, 'Kai Returns');
  await u.spineTile('trash').click();
  await expect.poll(() => markedSection(page)).toBe('trash');
  await still(page);
  await shot(page, '39-spine-trash');
});

test('40 Settings › Writing', async ({ page }) => {
  await openSample(page);
  await openScene(page, 'Platform at Dusk');
  const u = await openWriting(page);
  await waitForIpc(page, 'fonts_list');
  await expect(u.fontButton).toBeVisible();
  await u.settingsWriting.evaluate((el) => el.scrollIntoView({ block: 'start', behavior: 'instant' }));
  await still(page);
  await shot(page, '40-settings-writing');
});

test('41 Settings › Writing, the lower half, a system font chosen', async ({ page }) => {
  await openSample(page);
  await openScene(page, 'Platform at Dusk');
  const u = await openWriting(page);
  await chooseFont(page, 'system:DejaVu Serif');
  await u.typographyReset.scrollIntoViewIfNeeded();
  await still(page);
  await shot(page, '41-settings-writing-lower');
});

test.describe('42 date picker (id)', () => {
  test.use({ mockConfig: { settings: { locale: 'id', detailsOpen: true } } });
  test('42 the calendar of a date field, Indonesian', async ({ page }) => {
    await page.clock.setFixedTime(new Date('2026-10-22T21:14:00+07:00'));
    const u = await openSample(page);
    await openScene(page, 'Platform at Dusk');
    const input = u.fieldInput('revised_on');
    await input.scrollIntoViewIfNeeded();
    await input.locator('xpath=..').getByTestId('date-picker-toggle').click();
    await expect(u.datePicker).toBeVisible();
    await still(page);
    await shot(page, '42-date-picker-id');
  });
});

test.describe('43 light (P1)', () => {
  test.use({ colorScheme: 'light' });
  test('43 light: book paragraphs with Details unfolded', async ({ page }) => {
    const u = await openSample(page);
    await openScene(page, 'Platform at Dusk');
    await page.keyboard.press('Control+Backslash');
    await expect(u.contentsToggle).toHaveAttribute('aria-expanded', 'false');
    await openDetails(page, { every: false });
    await still(page);
    await shot(page, '43-light-margin-details');
  });
});

test('44 frame strip: Details unfolding (details-toggle.png)', { tag: '@motion' }, async ({ page }, testInfo) => {
  const u = await openSample(page);
  await openScene(page, 'Platform at Dusk');
  await page.addStyleTag({ content: '.cm-cursorLayer { visibility: hidden !important; }' });
  await setCaret(page, 'Rain drummed on the platform roof. Mara checked the timetable again, as if the ink might have changed.\n\n'.length + 5);
  await still(page);
  const margin = (await page.getByTestId('margin').boundingBox())!;
  const strip = await frameStrip(page, testInfo, 'details-toggle', () => u.detailsToggle.click(), {
    frames: 18,
    intervalMs: 250,
    columns: 9,
    tileWidth: 180,
    playbackRate: 0.1,
    region: { x: margin.x - 8, y: margin.y, width: margin.width + 16, height: Math.min(margin.height, 820) },
  });
  await mkdir(out(), { recursive: true });
  await copyFile(strip.path, `${out()}/details-toggle.png`);
  expect(distinctFrames(strip)).toBeGreaterThanOrEqual(3);
});

const M4_CARD_BODY =
  [...Array(5).fill('The tide came in slowly over the flat stones, and nobody on the breakwater said a word for a long time.'), 'Kai stood up at last.', 'Nothing moved on the water.', 'Mara and Sumi laughed.'].join('\n\n') + '\n';

async function m4Names(page: Page) {
  const u = await openSample(page);
  await openNames(page);
  await expect(u.names.rows).toHaveCount(20);
  await starName(page, u.names.rows.nth(1));
  await starName(page, u.names.rows.nth(4));
  const clash = (await u.names.rows.nth(6).getAttribute('data-display'))!;
  await mock.externalCodexEdit(page, `codex/characters/${clash}.md`, `---\nid: clashme1\ntitle: ${clash}\nkind: character\n---\n`);
  await expect(u.names.rows.nth(6).getByTestId('name-clash')).toBeVisible();
  return u;
}

test('M4 44 Contents with the Codex', async ({ page }) => {
  const u = await openSample(page);
  await openScene(page, 'Lanterns on the Water');
  await u.spineCodex.click();
  await expect.poll(() => markedSection(page)).toBe('codex');
  await still(page);
  await shot(page, '44-codex-contents');
});

test('M4 45 the Entry desk: Kai Asano', async ({ page }) => {
  const u = await openSample(page);
  await openEntry(page, 'Kai Asano');
  await expect(u.appearsRows).toHaveCount(3);
  await still(page);
  await shot(page, '45-codex-entry');
});

test('M4 46 marks and the margin card', async ({ page }) => {
  const u = await openSample(page);
  await openScene(page, 'Lanterns on the Water');
  await caretOnMention(page, CAST.mara);
  await expect(u.codexCard).toBeVisible();
  await still(page);
  await shot(page, '46-mention-card');
});

test('M4 47 the hover card', async ({ page }) => {
  await page.setViewportSize({ width: 1100, height: 820 });
  const u = await openSample(page);
  await openScene(page, 'Platform at Dusk');
  await u.marks(CAST.kai).first().hover();
  await expect(u.codexHover).toBeVisible();
  await page.waitForTimeout(500);
  await shot(page, '47-mention-hover');
});

test('M4 48 create an entry from a selection', async ({ page }) => {
  const u = await openSample(page);
  await openScene(page, 'Platform at Dusk');
  await selectText(page, 'clerk');
  await openCreateEntry(page);
  await expect(u.codexCreateName).toHaveValue('clerk');
  await page.waitForTimeout(500);
  await shot(page, '48-codex-create');
});

test('M4 49 the template picker', async ({ page }) => {
  const u = await openSample(page);
  await page.evaluate(async () => {
    const m = window.__kalemMock!;
    await m.backend.handle('template_save', { from: m.findId('Kai Returns')!, title: 'Night scene' });
    await m.backend.handle('template_save', { from: m.findId('Cap Pos')!, title: 'Letter' });
  });
  await openTemplatePicker(page, 'Chapter 1: The Last Ferry');
  await expect(u.templateOptions).toHaveCount(2);
  await still(page);
  await shot(page, '49-template-picker');
});

test('M4 50 the Names view: two starred, one clash', async ({ page }) => {
  await m4Names(page);
  await still(page);
  await shot(page, '50-names');
});

test.describe('M4 51 names (id)', () => {
  test.use({ mockConfig: { settings: { locale: 'id' } } });
  test('M4 51 the Names view in Indonesian', async ({ page }) => {
    await m4Names(page);
    await still(page);
    await shot(page, '51-names-id');
  });
});

test('M4 52 Settings › About › Sources', async ({ page }) => {
  const u = await openSample(page);
  await openSettings(page, 'about');
  await u.settingsAbout.evaluate((el) => el.scrollIntoView({ block: 'start', behavior: 'instant' }));
  await still(page);
  await shot(page, '52-settings-about');
});

test.describe('M4 53–54 light', () => {
  test.use({ colorScheme: 'light' });
  test('M4 53 light: the Entry desk', async ({ page }) => {
    const u = await openSample(page);
    await openEntry(page, 'Kai Asano');
    await expect(u.appearsRows).toHaveCount(3);
    await still(page);
    await shot(page, '53-light-codex-entry');
  });
  test('M4 54 light: marks and the margin card', async ({ page }) => {
    const u = await openSample(page);
    await openScene(page, 'Lanterns on the Water');
    await caretOnMention(page, CAST.mara);
    await expect(u.codexCard).toBeVisible();
    await still(page);
    await shot(page, '54-light-mention-card');
  });
});

test('M4 strips: the margin card in (codex-card.png) and moving (codex-card-move.png)', { tag: '@motion' }, async ({ page }, testInfo) => {
  const u = await openSample(page);
  await mock.externalAdd(page, 'Chapter 1: The Last Ferry', 'Card Motion', M4_CARD_BODY);
  await openScene(page, 'Card Motion');
  await page.addStyleTag({ content: '.cm-cursorLayer { visibility: hidden !important; }' });
  await setCaret(page, 3);
  await still(page);
  const margin = (await page.getByTestId('margin').boundingBox())!;
  const region = { x: margin.x - 40, y: margin.y, width: Math.min(margin.width + 48, 1440 - margin.x + 40), height: Math.min(margin.height, 900 - margin.y) };
  const opts = { frames: 14, intervalMs: 200, columns: 7, tileWidth: 220, playbackRate: 0.1, region };
  const inStrip = await frameStrip(page, testInfo, 'codex-card', () => caretOnMention(page, CAST.kai), opts);
  await expect(u.codexCard).toBeVisible();
  await page.waitForTimeout(600);
  const moveStrip = await frameStrip(page, testInfo, 'codex-card-move', () => caretOnMention(page, CAST.sumi), opts);
  await mkdir(out(), { recursive: true });
  await copyFile(inStrip.path, `${out()}/codex-card.png`);
  await copyFile(moveStrip.path, `${out()}/codex-card-move.png`);
  expect(distinctFrames(inStrip)).toBeGreaterThanOrEqual(3);
  expect(distinctFrames(moveStrip)).toBeGreaterThanOrEqual(3);
});

async function notesScene(page: Page) {
  const u = await openSample(page);
  await openScene(page, 'Lanterns on the Water');
  await page.addStyleTag({ content: '.cm-cursorLayer { visibility: hidden !important; }' });
  const doc = await cmDoc(page);
  await setCaret(page, doc.indexOf('Kai Asano'));
  await expect(u.codexCard).toHaveAttribute('data-entry-id', CAST.kai);
  await still(page);
  await notesSettled(page);
  return u;
}

test.describe('P1.5-margin 55–58', () => {
  test.use({ mockConfig: { seed: 'mockup' } });

  test('55 the notes at rest: synopsis level with the title, the card at Kai Asano, leaders', async ({ page }) => {
    await notesScene(page);
    await shot(page, '55-margin-notes');
  });

  test('56 the card hot (pointer on it)', async ({ page }) => {
    const u = await notesScene(page);
    await u.codexCard.hover();
    await expect(u.codexCard).toHaveAttribute('data-hot', 'true');
    await page.waitForTimeout(400);
    await shot(page, '56-margin-notes-hot');
  });

  test('57 Details unfolded, the card below it', async ({ page }) => {
    const u = await notesScene(page);
    await openDetails(page);
    await still(page);
    await notesSettled(page);
    for (let y = 100; y <= 800 && !(await u.codexCard.isVisible()); y += 100) {
      await page.locator('[data-testid="write-view"] .scroller').evaluate((el, top) => (el.scrollTop = top), y);
      await notesSettled(page);
    }
    await expect(u.codexCard).toBeVisible();
    await shot(page, '57-margin-notes-details');
  });

  test.describe('58 light', () => {
    test.use({ colorScheme: 'light' });
    test('58 light: the notes at rest', async ({ page }) => {
      await notesScene(page);
      await shot(page, '58-light-margin-notes');
    });
  });

  test('strip: the card moving between two mention lines (margin-notes-move.png)', { tag: '@motion' }, async ({ page }, testInfo) => {
    const u = await notesScene(page);
    const doc = await cmDoc(page);
    const col = (await page.locator('[data-testid="editor-host"] .cm-content').boundingBox())!;
    const margin = (await page.getByTestId('margin').boundingBox())!;
    const x = col.x + col.width - 20;
    const region = { x, y: 40, width: Math.min(margin.x + margin.width + 8, 1440) - x, height: 860 };
    const strip = await frameStrip(page, testInfo, 'margin-notes-move', () => setCaret(page, doc.indexOf('Tokio') + 1), { frames: 16, intervalMs: 200, columns: 8, tileWidth: 200, playbackRate: 0.1, region });
    await expect(u.codexCard).toHaveAttribute('data-entry-id', CAST.tokio);
    await mkdir(out(), { recursive: true });
    await copyFile(strip.path, `${out()}/margin-notes-move.png`);
    expect(distinctFrames(strip)).toBeGreaterThanOrEqual(3);
  });
});

async function selectedLanterns(page: Page) {
  const u = await openSample(page);
  await openScene(page, 'Lanterns on the Water');
  await page.addStyleTag({ content: '.cm-cursorLayer { visibility: hidden !important; }' });
  await selectByDrag(page, 'Paper lanterns');
  await expect(u.format.bubble).toBeVisible({ timeout: 300 });
  await still(page);
  return u;
}

test.describe('M5a 59–69', () => {
  test.use({ mockConfig: { seed: 'mockup', settings: { hintsSeen: ['bubble'] } } });

  test('59 the selection bubble over a phrase', async ({ page }) => {
    await selectedLanterns(page);
    await shot(page, '59-format-bubble');
  });

  test('61 the editor menu', async ({ page }) => {
    const u = await selectedLanterns(page);
    const at = await pointOfText(page, 'lanterns');
    await page.mouse.click(at.x, at.y, { button: 'right' });
    await expect(u.format.editorMenu).toBeVisible();
    await page.mouse.move(0, 0);
    await still(page);
    await shot(page, '61-editor-menu');
  });

  test('62 the Format menu', async ({ page }) => {
    const u = await selectedLanterns(page);
    await u.format.menuOpen.click();
    await expect(u.format.menu).toBeVisible();
    await page.mouse.move(0, 0);
    await still(page);
    await shot(page, '62-format-menu');
  });

  test('63 the link popover', async ({ page }) => {
    const u = await selectedLanterns(page);
    await u.format.btn('link').click();
    await expect(u.format.linkUrl).toBeFocused();
    await page.keyboard.type('https://example.org/lanterns', { delay: 10 });
    await page.mouse.move(0, 0);
    await still(page);
    await shot(page, '63-link-popover');
  });

  test('64 Settings › Writing with the formatting marks group', async ({ page }) => {
    const u = await openSample(page);
    await openScene(page, 'Lanterns on the Water');
    await openWriting(page);
    await u.format.marks.scrollIntoViewIfNeeded();
    await still(page);
    await shot(page, '64-settings-writing-marks');
  });

  test('65 the Compile sheet (PDF)', async ({ page }) => {
    await openSample(page);
    await openCompile(page);
    await still(page);
    await shot(page, '65-compile-sheet-pdf');
  });

  test('66 the Compile sheet (DOCX)', async ({ page }) => {
    const u = await openSample(page);
    await openCompile(page);
    await u.compile.format('docx').check();
    await still(page);
    await shot(page, '66-compile-sheet-docx');
  });

  test('67 compiling: reading n of N scenes', async ({ page }) => {
    const u = await openSample(page);
    await openCompile(page);
    await mock.holdCompile(page);
    await u.compile.run.click();
    await expect(u.compile.progress).toContainText('Reading');
    await still(page);
    await shot(page, '67-compile-progress');
    await mock.releaseCompile(page);
    await expect(u.compile.sheet).toBeHidden();
  });

  test('68 a failed compile keeps the sheet and says why', async ({ page, guard }) => {
    guard.allow(/compile rejected/);
    const u = await openSample(page);
    await openCompile(page);
    await mock.failNext(page, 'compile', 'io', 'The disk is full');
    await u.compile.run.click();
    await expect(u.compile.error).toBeVisible();
    await still(page);
    await shot(page, '68-compile-error');
  });

  test('69 Contents with an excluded scene', async ({ page }) => {
    const u = await openSample(page);
    await openScene(page, 'Lanterns on the Water');
    await openRowMenu(page, 'Cap Pos');
    await u.compile.menuInclude.click();
    await expect(u.compile.excludedRows).toHaveCount(1);
    await page.mouse.move(0, 0);
    await still(page);
    await shot(page, '69-binder-excluded');
  });
});

test.describe('M5a 60', () => {
  test.use({ mockConfig: { seed: 'mockup' } });
  test('60 the first bubble on a device, with its hint', async ({ page }) => {
    const u = await selectedLanterns(page);
    await expect(u.format.hint).toBeVisible();
    await shot(page, '60-format-bubble-hint');
  });
});

test.describe('M5a 70–71 light', () => {
  test.use({ mockConfig: { seed: 'mockup', settings: { hintsSeen: ['bubble'] } }, colorScheme: 'light' });

  test('70 light: the Compile sheet', async ({ page }) => {
    await openSample(page);
    await openCompile(page);
    await still(page);
    await shot(page, '70-light-compile-sheet');
  });

  test('71 light: the selection bubble', async ({ page }) => {
    await selectedLanterns(page);
    await shot(page, '71-light-format-bubble');
  });
});

test.describe('M5a strip', { tag: '@motion' }, () => {
  test.use({ mockConfig: { seed: 'mockup', settings: { hintsSeen: ['bubble'] } } });

  test('strip: the bubble appearing after the drag (format-bubble.png)', async ({ page }, testInfo) => {
    const u = await openSample(page);
    await openScene(page, 'Lanterns on the Water');
    await page.addStyleTag({ content: '.cm-cursorLayer { visibility: hidden !important; }' });
    await selectByDrag(page, 'Paper lanterns', 0, { release: false });
    await expect(u.format.bubble).toBeHidden();
    await startProbe(page, `Number(getComputedStyle(document.querySelector('[data-testid="format-bubble"]') ?? document.body).opacity)`);
    const strip = await frameStrip(page, testInfo, 'format-bubble', () => page.mouse.up(), {
      frames: 10,
      columns: 5,
      tileWidth: 300,
      region: () => paddedBox(page, '[data-testid="format-bubble"]'),
      ...seekAnimation(page, { selector: '[data-testid="format-bubble"]', maxSeek: 0.9 }),
    });
    await stopProbe(page);
    await expect(u.format.bubble).toBeVisible();
    await mkdir(out(), { recursive: true });
    await copyFile(strip.path, `${out()}/format-bubble.png`);
    expect(distinctFrames(strip)).toBeGreaterThanOrEqual(2);
  });
});

async function lanternsPlate(page: Page) {
  const u = await openSample(page);
  await openScene(page, 'Lanterns on the Water');
  await expect(u.image.widget).toHaveCount(2);
  await expect(u.image.widget.first()).toHaveAttribute('data-state', 'loaded');
  await page.addStyleTag({ content: '.cm-cursorLayer { visibility: hidden !important; }' });
  return u;
}

test.describe('M5b 72–76 images', () => {
  test.use({ mockConfig: { seed: 'illustrated', settings: { hintsSeen: ['bubble'] } } });

  test('72 the lanterns plate with its caption', async ({ page }) => {
    const u = await lanternsPlate(page);
    await u.line('She didn’t turn.').first().click();
    await still(page);
    await shot(page, '72-editor-image');
  });

  test.describe('with marks on the active line', () => {
    test.use({ mockConfig: { seed: 'illustrated', settings: { hintsSeen: ['bubble'], formattingMarks: 'active-line' } } });

    test('73 the caret on the image line: its source above the plate', async ({ page }) => {
      const u = await lanternsPlate(page);
      const body = (await mock.body(page, 'Lanterns on the Water'))!;
      await setCaret(page, paragraphAt(body, 2).start + 3);
      expect(await caretLineText(page)).toContain('![Lanterns');
      await expect(u.line('![Lanterns')).toBeVisible();
      await still(page);
      await shot(page, '73-editor-image-active');
    });
  });

  test('75 the placeholder for a file that is not there', async ({ page }) => {
    const u = await lanternsPlate(page);
    await u.image.widget.nth(1).scrollIntoViewIfNeeded();
    await expect(u.image.missing).toBeVisible();
    await still(page);
    await shot(page, '75-editor-image-missing');
  });

  test('76 the caption being edited', async ({ page }) => {
    const u = await lanternsPlate(page);
    await u.image.widget.first().getByTestId('editor-image-caption').click();
    await expect(u.image.captionInput).toBeFocused();
    await still(page);
    await shot(page, '76-editor-image-caption');
  });
});

test.describe('M5b 74 never', () => {
  test.use({ mockConfig: { seed: 'illustrated', settings: { hintsSeen: ['bubble'], formattingMarks: 'never' } } });

  test('74 never mode: the plate selected, no Markdown anywhere', async ({ page }) => {
    const u = await lanternsPlate(page);
    await u.image.widget.first().getByTestId('editor-image-img').click();
    await expect(u.image.widget.first()).toHaveAttribute('data-selected', 'true');
    await still(page);
    await shot(page, '74-editor-image-never');
  });
});

test.describe('M5b 77–79 import', () => {
  test.use({ mockConfig: { seed: 'empty' } });

  async function chosen(page: Page) {
    const u = await gotoWelcome(page);
    await u.import.open.click();
    await mock.dialog(page, MOCK_SCRIV_SOURCE);
    await u.import.choose.click();
    await expect(u.import.title).toHaveValue('Bintang');
    return u;
  }

  test('77 the import sheet with a Scrivener project chosen', async ({ page }) => {
    await chosen(page);
    await still(page);
    await shot(page, '77-import-sheet');
  });

  test('78 importing: reading n of N', async ({ page }) => {
    const u = await chosen(page);
    await mock.dialog(page, '/mock/projects');
    await mock.holdImport(page, 2);
    await u.import.run.click();
    await expect(u.import.progress).toContainText('Reading 2 of');
    await still(page);
    await shot(page, '78-import-progress');
    await mock.releaseImport(page);
    await expect(u.import.report).toBeVisible();
  });

  test('79 the import report', async ({ page }) => {
    const u = await chosen(page);
    await mock.dialog(page, '/mock/projects');
    await u.import.run.click();
    await expect(u.import.report).toBeVisible();
    await still(page);
    await shot(page, '79-import-report');
  });
});

test.describe('M5b 80–81 trash', () => {
  test('80 the confirm sheet for Empty trash', async ({ page }) => {
    const u = await openSample(page);
    await openScene(page, 'Platform at Dusk');
    await u.trash.empty.click();
    await expect(u.confirm.sheet).toBeVisible();
    await still(page);
    await shot(page, '80-confirm-empty-trash');
  });

  test('81 a trash row\'s ⋯ menu', async ({ page }) => {
    const u = await openSample(page);
    await openScene(page, 'Platform at Dusk');
    await u.trash.rowMenu('Old Opening').click();
    await expect(u.trash.delete).toBeVisible();
    await still(page);
    await shot(page, '81-binder-trash-menu');
  });
});

test.describe('M5b 82–83 light', () => {
  test.use({ colorScheme: 'light', mockConfig: { seed: 'illustrated', settings: { hintsSeen: ['bubble'] } } });

  test('82 light: the lanterns plate', async ({ page }) => {
    const u = await lanternsPlate(page);
    await u.line('She didn’t turn.').first().click();
    await still(page);
    await shot(page, '82-light-editor-image');
  });

  test('83 light: the confirm sheet for Empty trash', async ({ page }) => {
    const u = await openSample(page);
    await openScene(page, 'Platform at Dusk');
    await u.trash.empty.click();
    await expect(u.confirm.sheet).toBeVisible();
    await still(page);
    await shot(page, '83-light-confirm-empty-trash');
  });
});

test.describe('M5b strip', { tag: '@motion' }, () => {
  test('strip: the confirm sheet appearing after Empty trash (confirm-sheet.png)', async ({ page }, testInfo) => {
    const u = await openSample(page);
    await openScene(page, 'Platform at Dusk');
    await page.addStyleTag({ content: '.cm-cursorLayer { visibility: hidden !important; }' });
    const probe = `(() => { const el = document.querySelector('[data-testid="confirm-sheet"]'); if (!el) return -1; let o = 1; for (let e = el; e; e = e.parentElement) o *= Number(getComputedStyle(e).opacity); return o; })()`;
    await startProbe(page, probe);
    const strip = await frameStrip(page, testInfo, 'confirm-sheet', () => u.trash.empty.click(), {
      frames: 8,
      columns: 4,
      tileWidth: 360,
      ...seekAnimation(page, {
        selector: '[data-testid="confirm-sheet"]',
        scope: 'document',
        maxSeek: 1,
        afterSettle: () => settled(page),
      }),
    });
    const ops = (await stopProbe<number>(page)).filter((o) => o >= 0);
    await expect(u.confirm.sheet).toBeVisible();
    await mkdir(out(), { recursive: true });
    await copyFile(strip.path, `${out()}/confirm-sheet.png`);
    expect(distinctFrames(strip)).toBeGreaterThanOrEqual(2);
    expect(new Set(ops.filter((o) => o > 0.02 && o < 0.98).map((o) => o.toFixed(2))).size, `opacities ${ops.join(' ')}`).toBeGreaterThanOrEqual(2);
    const contrast = await frameContrast(page, strip.frames);
    expect(Math.min(...contrast)).toBeGreaterThan(5);
  });
});

const P2_LOOKS = [
  { name: 'paper', theme: 'paper', vibrancy: 'none' },
  { name: 'high-contrast', theme: 'high-contrast', vibrancy: 'none' },
  { name: 'glass', theme: 'glass', vibrancy: 'mica' },
  { name: 'glass-solid', theme: 'glass', vibrancy: 'none' },
] as const;

P2_LOOKS.forEach((look, i) => {
  const n = (k: number) => String(84 + i * 5 + k);
  test.describe(`P2 ${n(0)}–${n(4)} ${look.name}`, () => {
    test.use({ mockConfig: { seed: 'mockup', vibrancy: look.vibrancy, settings: { theme: look.theme, hintsSeen: ['bubble'] } } });

    test(`${n(0)} ${look.name}: write view with the margin notes`, async ({ page }) => {
      await openSample(page);
      await openScene(page, 'Lanterns on the Water');
      await page.addStyleTag({ content: '.cm-cursorLayer { visibility: hidden !important; }' });
      const doc = await cmDoc(page);
      await setCaret(page, doc.indexOf('Kai Asano'));
      await expect(ui(page).codexCard).toBeVisible();
      await notesSettled(page);
      await still(page);
      await shot(page, `${n(0)}-${look.name}-write`);
    });

    test(`${n(1)} ${look.name}: corkboard`, async ({ page }) => {
      const u = await openSample(page);
      await u.node('Chapter 1: The Last Ferry').click();
      await showView(page, 'corkboard');
      await still(page);
      await shot(page, `${n(1)}-${look.name}-corkboard`);
    });

    test(`${n(2)} ${look.name}: outliner`, async ({ page }) => {
      const u = await openSample(page);
      await u.node('Chapter 1: The Last Ferry').click();
      await showView(page, 'outliner');
      await still(page);
      await shot(page, `${n(2)}-${look.name}-outliner`);
    });

    test(`${n(3)} ${look.name}: Compile with the Include list open`, async ({ page }) => {
      await openSample(page);
      const u = await openCompile(page);
      await u.compile.format('pdf').check();
      await u.compile.scope.click();
      await expect(page.getByTestId('compile-scope-listbox')).toBeVisible();
      await still(page);
      await shot(page, `${n(3)}-${look.name}-compile-select`);
    });

    test(`${n(4)} ${look.name}: Settings › Appearance`, async ({ page }) => {
      await openSample(page);
      await openSettings(page);
      await page.getByTestId('settings-theme').scrollIntoViewIfNeeded();
      await still(page);
      await shot(page, `${n(4)}-${look.name}-settings-appearance`);
    });
  });
});

test.describe('M6a 106–116 comments, footnotes, suggestions', () => {
  test.use({ mockConfig: { seed: 'annotated', settings: { hintsSeen: ['bubble'] } } });

  async function annotated(page: Page, where: string | null) {
    const u = await openSample(page);
    await openScene(page, 'Lanterns on the Water');
    await page.addStyleTag({ content: '.cm-cursorLayer { visibility: hidden !important; } textarea { caret-color: transparent !important; }' });
    await expect(u.review.highlight.first()).toBeVisible();
    await setCaret(page, where === null ? 0 : (await cmDoc(page)).indexOf(where) + 2);
    await notesSettled(page);
    await still(page);
    return u;
  }

  test('106 the comment note: the caret on the comment\'s line, the vermilion note and leader', async ({ page }) => {
    await annotated(page, 'a colour that was');
    await shot(page, '106-comment-note');
  });

  test('107 the comment note hot: the pointer on the highlight', async ({ page }) => {
    const u = await annotated(page, 'a colour that was');
    await u.review.highlight.first().hover();
    await expect(u.review.commentNote).toHaveAttribute('data-hot', 'true');
    await notesSettled(page);
    await page.waitForTimeout(300);
    await shot(page, '107-comment-note-hot');
  });

  test('108 the footnote note: the caret on the "eighty-nine" line, akari with its serif number', async ({ page }) => {
    await annotated(page, 'eighty-nine');
    await shot(page, '108-footnote-note');
  });

  test('109 suggestions at rest: paragraphs 2 and 7, the caret elsewhere', async ({ page }) => {
    await annotated(page, null);
    await shot(page, '109-suggestions');
  });

  test.describe('active-line mode', () => {
    test.use({ mockConfig: { seed: 'annotated', settings: { hintsSeen: ['bubble'], formattingMarks: 'active-line' } } });
    test('110 suggestions with the caret on paragraph 2: every mark shows', async ({ page }) => {
      await annotated(page, 'Paper lanterns');
      await shot(page, '110-suggestions-active-line');
    });
  });

  test('111 the suggestion bar over "dozens"', async ({ page }) => {
    const u = await annotated(page, null);
    const p = await pointOfText(page, 'dozens');
    await page.mouse.click(p.x, p.y);
    await expect(u.review.suggestionBar).toBeVisible();
    await page.mouse.move(0, 0);
    await notesSettled(page);
    await page.waitForTimeout(300);
    await shot(page, '111-suggestion-bar');
  });

  test('112 the editor menu with the review group, the caret in a suggestion', async ({ page }) => {
    const u = await annotated(page, 'most of them wrong');
    await page.keyboard.press('Shift+F10');
    await expect(u.format.editorMenu).toBeVisible();
    await expect(u.review.editorMenuItem('accept')).not.toHaveAttribute('aria-disabled', 'true');
    await still(page);
    await shot(page, '112-editor-menu-review');
  });

  test('113 the Format menu with the review group', async ({ page }) => {
    const u = await annotated(page, null);
    await u.format.menuOpen.click();
    await expect(u.format.menu).toBeVisible();
    await still(page);
    await shot(page, '113-format-menu-review');
  });

  test('114 a fresh comment being typed (the bubble gave way to the note)', async ({ page }) => {
    const u = await annotated(page, null);
    await selectByDrag(page, 'Tokio says');
    await u.format.btn('comment').click();
    await expect(page.locator('[data-note-id="comment-1"] [data-testid="comment-text"]')).toBeFocused();
    await page.keyboard.type('Check this', { delay: 10 });
    await page.mouse.move(0, 0);
    await notesSettled(page);
    await shot(page, '114-comment-editing');
  });

  test('115 the Compile sheet on DOCX with Comments and Suggestions', async ({ page }) => {
    await openSample(page);
    const u = await openCompile(page);
    await u.compile.format('docx').check();
    await expect(u.compile.comments).toBeVisible();
    await still(page);
    await shot(page, '115-compile-docx-review');
  });

  test.describe('light', () => {
    test.use({ colorScheme: 'light' });
    test('116 light: the comment and footnote notes, the suggestions', async ({ page }) => {
      await annotated(page, 'a colour that was');
      await shot(page, '116-light-annotated');
    });
  });
});

const M6A_LOOKS = P2_LOOKS.filter((l) => l.name === 'paper' || l.name === 'high-contrast' || l.name === 'glass');
M6A_LOOKS.forEach((look, i) => {
  test.describe(`M6a ${117 + i} ${look.name}`, () => {
    test.use({ mockConfig: { seed: 'annotated', vibrancy: look.vibrancy, settings: { theme: look.theme, hintsSeen: ['bubble'] } } });
    test(`${117 + i} ${look.name}: the annotated Write view`, async ({ page }) => {
      await openSample(page);
      await openScene(page, 'Lanterns on the Water');
      await page.addStyleTag({ content: '.cm-cursorLayer { visibility: hidden !important; }' });
      await setCaret(page, (await cmDoc(page)).indexOf('a colour that was') + 2);
      await expect(ui(page).review.commentNote).toBeVisible();
      await notesSettled(page);
      await still(page);
      await shot(page, `${117 + i}-${look.name}-annotated`);
    });
  });
});

test.describe('M6a strip', { tag: '@motion' }, () => {
  test.use({ mockConfig: { seed: 'annotated', settings: { hintsSeen: ['bubble'] } } });

  test('strip: the suggestion bar appearing after the click (suggestion-bar.png)', async ({ page }, testInfo) => {
    const u = await openSample(page);
    await openScene(page, 'Lanterns on the Water');
    await page.addStyleTag({ content: '.cm-cursorLayer { visibility: hidden !important; }' });
    await setCaret(page, 0);
    const at = await pointOfText(page, 'dozens');
    await startProbe(page, `Number(getComputedStyle(document.querySelector('[data-testid="suggestion-bar"]') ?? document.body).opacity)`);
    const strip = await frameStrip(page, testInfo, 'suggestion-bar', () => page.mouse.click(at.x, at.y), {
      frames: 10,
      columns: 5,
      tileWidth: 300,
      region: () => paddedBox(page, '[data-testid="suggestion-bar"]'),
      ...seekAnimation(page, {
        selector: '[data-testid="suggestion-bar"]',
        maxSeek: 0.9,
        afterSettle: () => settled(page),
      }),
    });
    await stopProbe(page);
    await expect(u.review.suggestionBar).toBeVisible();
    await mkdir(out(), { recursive: true });
    await copyFile(strip.path, `${out()}/suggestion-bar.png`);
    expect(distinctFrames(strip)).toBeGreaterThanOrEqual(2);
  });
});

const M6B = { hintsSeen: ['bubble'] };
const hideCaret = (page: Page) => page.addStyleTag({ content: '.cm-cursorLayer { visibility: hidden !important; } input, textarea { caret-color: transparent !important; }' });

async function revisedScene(page: Page) {
  const u = await openSample(page);
  await openScene(page, 'Lanterns on the Water');
  await hideCaret(page);
  await expect(u.revision.mark(2)).toHaveCount(1);
  await setCaret(page, (await cmDoc(page)).indexOf('a lot of things') + 2);
  await notesSettled(page);
  await still(page);
  return u;
}

test.describe('M6b revision', () => {
  test.use({ mockConfig: { seed: 'revised', settings: M6B } });

  test('120 revision marks: round 1 and 2, the moved paragraph plain, the header "Revision 2"', async ({ page }) => {
    await revisedScene(page);
    await shot(page, '120-revision-marks');
  });

  test('122 the revision menu open', async ({ page }) => {
    const u = await revisedScene(page);
    await u.revision.pill.click();
    await expect(u.revision.menu).toBeVisible();
    await still(page);
    await shot(page, '122-revision-menu');
  });

  test('123 the compare sheet for round 2', async ({ page }) => {
    const u = await revisedScene(page);
    await u.revision.pill.click();
    await u.revision.compare.click();
    await expect(u.revision.compareView).toBeVisible();
    await still(page);
    await shot(page, '123-revision-compare');
  });

  test.describe('light', () => {
    test.use({ colorScheme: 'light' });
    test('121 light: the revised scene', async ({ page }) => {
      await revisedScene(page);
      await shot(page, '121-revision-marks-light');
    });
  });
});

for (const [i, look] of P2_LOOKS.filter((l) => l.name === 'paper' || l.name === 'high-contrast').entries()) {
  test.describe(`M6b ${124 + i} ${look.name}`, () => {
    test.use({ mockConfig: { seed: 'revised', vibrancy: look.vibrancy, settings: { theme: look.theme, ...M6B } } });
    test(`${124 + i} ${look.name}: the revised Write view`, async ({ page }) => {
      await revisedScene(page);
      await shot(page, `${124 + i}-${look.name}-revision`);
    });
  });
}

test.describe('M6b margin header, no round', () => {
  test.use({ mockConfig: { seed: 'mockup', settings: M6B } });
  test('126 the quiet "Revision" pill (no round)', async ({ page }) => {
    await openSample(page);
    await openScene(page, 'Lanterns on the Water');
    await hideCaret(page);
    await notesSettled(page);
    await still(page);
    await shot(page, '126-margin-header-none');
  });
});

test.describe('M6b Research', () => {
  test.use({ mockConfig: { seed: 'research', settings: M6B } });

  const open = async (page: Page, title: string) => {
    const u = ui(page);
    await u.research.row(title).first().scrollIntoViewIfNeeded();
    await u.research.row(title).first().click();
    return u;
  };
  const pdf = async (page: Page) => {
    await openSample(page);
    const u = await open(page, 'Ferry timetable 1989');
    await expect(u.research.page.first()).toHaveAttribute('data-rendered', 'true');
    await expect(u.research.loading).toHaveCount(0);
    await still(page);
    return u;
  };

  test('127 Contents scrolled to the Research section', async ({ page }) => {
    const u = await openSample(page);
    await openScene(page, 'Platform at Dusk');
    await hideCaret(page);
    await page.getByTestId('contents').locator('[data-sortable-scroll]').evaluate((el) => {
      const h = document.getElementById('contents-research')!;
      el.scrollTop += h.getBoundingClientRect().top - el.getBoundingClientRect().top - 4;
    });
    await expect(u.research.rows).toHaveCount(5);
    await still(page);
    await shot(page, '127-research-contents');
  });

  test('128 the PDF viewer', async ({ page }) => {
    await pdf(page);
    await shot(page, '128-research-pdf');
  });

  test('130 the PDF viewer at 200 %', async ({ page }) => {
    const u = await pdf(page);
    for (let i = 0; i < 12 && (await u.research.zoom.innerText()).replace(/\D/g, '') !== '200'; i++) await u.research.zoomIn.click();
    await expect(u.research.page.first()).toHaveAttribute('data-rendered', 'true');
    await still(page);
    await shot(page, '130-research-pdf-zoom');
  });

  test('131 a picture', async ({ page }) => {
    const u = await openSample(page);
    await open(page, 'Shiomi map');
    await expect.poll(() => u.research.image.evaluate((e: HTMLImageElement) => e.naturalWidth)).toBe(1200);
    await still(page);
    await shot(page, '131-research-image');
  });

  test('132 another kind of file', async ({ page }) => {
    await openSample(page);
    const u = await open(page, 'Interview');
    await expect(u.research.other).toBeVisible();
    await still(page);
    await shot(page, '132-research-other');
  });

  test('133 a research note on the Write desk', async ({ page }) => {
    await openSample(page);
    const u = await open(page, 'Lantern festival notes');
    await expect(u.research.kicker).toBeVisible();
    await hideCaret(page);
    await still(page);
    await shot(page, '133-research-note');
  });

  test('134 a web clip note', async ({ page }) => {
    await openSample(page);
    const u = await open(page, 'Tōrō nagashi');
    await expect(u.research.source).toBeVisible();
    await expect(u.image.widget.first()).toHaveAttribute('data-state', 'loaded');
    await hideCaret(page);
    await still(page);
    await shot(page, '134-research-clip-note');
  });

  test.describe('light', () => {
    test.use({ colorScheme: 'light' });
    test('129 light: the PDF viewer', async ({ page }) => {
      await pdf(page);
      await shot(page, '129-research-pdf-light');
    });
  });

  test.describe('Indonesian', () => {
    test.use({ mockConfig: { seed: 'revised', settings: { ...M6B, locale: 'id' } } });
    test('138 Indonesian: the revised scene and the Research section', async ({ page }) => {
      const u = await revisedScene(page);
      await u.research.section.scrollIntoViewIfNeeded();
      await shot(page, '138-revised-id');
    });
  });
});

test.describe('M6b clip sheet', () => {
  test.use({ mockConfig: { seed: 'research', settings: M6B } });

  const sheet = async (page: Page) => {
    const u = await openSample(page);
    await openScene(page, 'Platform at Dusk');
    await hideCaret(page);
    await u.research.add.scrollIntoViewIfNeeded();
    await u.research.add.click();
    await u.research.addClip.click();
    await expect(u.clip.sheet).toBeVisible();
    return u;
  };

  test('135 the clip sheet', async ({ page }) => {
    await sheet(page);
    await still(page);
    await shot(page, '135-clip-sheet');
  });

  test('136 clipping: the progress and Cancel (held)', async ({ page }) => {
    await page.emulateMedia({ reducedMotion: 'reduce' });
    const u = await sheet(page);
    await mock.webPage(page, 'https://example.org/obon', { title: 'Tōrō nagashi', markdown: 'x' });
    await mock.holdClip(page);
    await u.clip.url.fill('https://example.org/obon');
    await u.clip.run.click();
    await expect(u.clip.progress).toBeVisible();
    await still(page);
    await shot(page, '136-clip-progress');
    await mock.releaseClip(page);
  });

  test('137 an offline failure and the paste-the-text fallback', async ({ page }) => {
    const u = await sheet(page);
    await u.clip.url.fill('https://example.org/obon');
    await u.clip.run.click();
    await expect(u.clip.fallback).toBeVisible();
    await still(page);
    await shot(page, '137-clip-fallback');
  });

  test('strip: the clip sheet appearing (clip-sheet.png)', { tag: '@motion' }, async ({ page }, testInfo) => {
    const u = await openSample(page);
    await openScene(page, 'Platform at Dusk');
    await hideCaret(page);
    await u.research.add.scrollIntoViewIfNeeded();
    await u.research.add.click();
    await expect(u.research.addClip).toBeVisible();
    const region = { x: 1440 - 520, y: 0, width: 520, height: 900 };
    await startProbe(page, `Number(getComputedStyle(document.querySelector('[data-testid="clip-sheet"]') ?? document.body).opacity)`);
    const strip = await frameStrip(page, testInfo, 'clip-sheet', () => u.research.addClip.click(), {
      frames: 10,
      columns: 5,
      tileWidth: 300,
      region,
      ...seekAnimation(page, {
        selector: '[data-testid="clip-sheet"]',
        seekSelector: '[data-testid="clip-sheet"], .scrim',
        maxSeek: 0.9,
        settleTimeout: 10_000,
        waitForDocumentIdle: true,
      }),
    });
    await stopProbe(page);
    await expect(u.clip.sheet).toBeVisible();
    await mkdir(out(), { recursive: true });
    await copyFile(strip.path, `${out()}/clip-sheet.png`);
    expect(distinctFrames(strip)).toBeGreaterThanOrEqual(2);
  });
});

test.describe('M7a plot', () => {
  const M7A = { hintsSeen: ['bubble'] };

  test.describe('grid-first', () => {
    test.use({ mockConfig: { seed: 'plot-empty', settings: M7A } });

    test('140 plot-empty, then planned with a cell input', async ({ page }) => {
      await openPlotEmpty(page);
      await openPlot(page);
      await still(page);
      await shot(page, '140-plot-empty');
      await addPlotline(page, 'Main plot');
      await addPlotline(page, "Kai's letters");
      for (let i = 0; i < 3; i++) await addColumn(page);
      await (await plotCell(page, 'Chapter 1', 'main')).focus();
      await page.keyboard.type('Mara finds the letter');
      await expect(ptid(page, 'plot-cell-input')).toBeVisible();
      await still(page);
      await shot(page, '141-plot-planned-input');
    });
  });

  test.describe('the seed', () => {
    test.use({ mockConfig: { seed: 'plot', settings: M7A } });

    test('142 the grid with beats, 143 story order, 144 the card menu, 145 a drag with Shift', async ({ page }) => {
      await openSample(page);
      await openPlot(page);
      await still(page);
      await shot(page, '142-plot-grid-beats');
      await ptid(page, 'plot-order-story').click();
      await still(page);
      await shot(page, '143-plot-story');
      await ptid(page, 'plot-order-manuscript').click();
      await plotCard(page, 'Cap Pos').focus();
      await page.keyboard.press('Shift+F10');
      await expect(ptid(page, 'plot-card-menu')).toBeVisible();
      await still(page);
      await shot(page, '144-plot-card-menu');
      await page.keyboard.press('Escape');
      await ptid(page, 'plot-scroll').evaluate((el) => { el.scrollTop = 0; el.scrollLeft = 0; });
      await dragCard(page, plotCard(page, 'Platform at Dusk', 'main'), await plotCell(page, 'Chapter 1: The Last Ferry', 'kai-letters'), { shift: true, release: false, noScroll: true });
      await expect(ptid(page, 'plot-drop-indicator')).toBeVisible();
      await page.waitForTimeout(600);
      await shot(page, '145-plot-drag-add');
      await page.keyboard.press('Escape');
      await page.mouse.up();
      await page.keyboard.up('Shift');
    });

    test('146 the structure sheet, 147 the Write view with the stack and the beat chip, 148 the beat menu, 149 the spine', async ({ page }) => {
      await openSample(page);
      await openPlot(page);
      await pickOption(page, 'plot-structure', 'custom');
      await expect(ptid(page, 'structure-sheet')).toBeVisible();
      await still(page);
      await shot(page, '146-structure-sheet');
      await page.keyboard.press('Escape');
      await openScene(page, 'Lanterns on the Water');
      await ptid(page, 'context-stack-toggle').click();
      await notesSettled(page);
      await still(page);
      await shot(page, '147-write-context');
      await ptid(page, 'beat-chip').click();
      await still(page);
      await shot(page, '148-beat-menu');
      await page.keyboard.press('Escape');
      await expect(ptid(page, 'spine-beats')).toBeVisible();
      await still(page);
      await shot(page, '149-spine-beats');
    });

    test('strip: a grid move settling (plot-card-settle.png)', { tag: '@motion' }, async ({ page }, testInfo) => {
      await openSample(page);
      await openPlot(page);
      await plotCard(page, 'Platform at Dusk', 'main').focus();
      const grid = (await ptid(page, 'plot-grid').boundingBox())!;
      const region = { x: grid.x, y: grid.y, width: grid.width, height: Math.min(grid.height, 420) };
      const strip = await frameStrip(page, testInfo, 'plot-card-settle', () => page.keyboard.press('Alt+ArrowRight'), { frames: 16, intervalMs: 250, columns: 4, tileWidth: 400, playbackRate: 0.1, region });
      await mkdir(out(), { recursive: true });
      await copyFile(strip.path, `${out()}/plot-card-settle.png`);
      expect(distinctFrames(strip)).toBeGreaterThanOrEqual(3);
    });

    test('strip: the context stack unfolding (context-stack.png)', { tag: '@motion' }, async ({ page }, testInfo) => {
      await page.setViewportSize({ width: 1440, height: 1400 });
      await openSample(page);
      await openScene(page, 'Lanterns on the Water');
      await notesSettled(page);
      const margin = (await ptid(page, 'margin').boundingBox())!;
      const region = { x: margin.x - 8, y: margin.y, width: Math.min(margin.width + 16, 1440 - margin.x + 8), height: Math.min(margin.height, 900) };
      const strip = await frameStrip(page, testInfo, 'context-stack', () => ptid(page, 'context-stack-toggle').click(), { frames: 16, intervalMs: 250, columns: 8, tileWidth: 200, playbackRate: 0.1, region });
      await mkdir(out(), { recursive: true });
      await copyFile(strip.path, `${out()}/context-stack.png`);
      expect(distinctFrames(strip)).toBeGreaterThanOrEqual(3);
    });
  });

  test.describe('light and Indonesian', () => {
    test.use({ colorScheme: 'light', mockConfig: { seed: 'plot', settings: { ...M7A, theme: 'light', locale: 'id' } } });
    test('150 the grid in light and Indonesian, 151 the Write view', async ({ page }) => {
      await openSample(page);
      await openPlot(page);
      await still(page);
      await shot(page, '150-plot-grid-light-id');
      await openScene(page, 'Lanterns on the Water');
      await ptid(page, 'context-stack-toggle').click();
      await notesSettled(page);
      await still(page);
      await shot(page, '151-write-context-light-id');
    });
  });
});

test.describe('M7b plan, family and lore', () => {
  const M7B = { hintsSeen: ['bubble'] };

  test.describe('the Plan', () => {
    test.use({ mockConfig: { seed: 'plan', settings: M7B } });
    test('160-164 the Plan: steps 1, 3, 4, 6 and 7', async ({ page }) => {
      await openPlan(page);
      for (const [n, name] of [[1, '160-plan-1-sentence'], [3, '161-plan-3-characters'], [4, '162-plan-4-page'], [6, '163-plan-6-scenes'], [7, '164-plan-7-notes']] as const) {
        await toStep(page, n);
        await still(page);
        await shot(page, name);
      }
    });
    test('165 step 5 charts and the rail', async ({ page }) => {
      await openPlan(page);
      await toStep(page, 5);
      await still(page);
      await shot(page, '165-plan-5-charts');
    });
  });

  test.describe('the empty Plan', () => {
    test.use({ mockConfig: { seed: 'plan-empty', settings: M7B } });
    test('166 plan-empty step 1 and the empty step 5', async ({ page }) => {
      await openPlanEmpty(page);
      await still(page);
      await shot(page, '166-plan-empty-1');
      await toStep(page, 5);
      await still(page);
      await shot(page, '167-plan-empty-5');
    });
  });

  test.describe('the Plan, light and Indonesian', () => {
    test.use({ colorScheme: 'light', mockConfig: { seed: 'plan', settings: { ...M7B, theme: 'light', locale: 'id' } } });
    test('168 step 4 in light and Indonesian', async ({ page }) => {
      await openPlan(page);
      await toStep(page, 4);
      await still(page);
      await shot(page, '168-plan-4-light-id');
    });
  });

  test.describe('families', () => {
    test.use({ mockConfig: { seed: 'mockup', settings: M7B } });
    test('170 the family panel (es), 171 its rules strip (ko), 172 the relation on the Entry desk', async ({ page }) => {
      const u = await openSample(page);
      await openNames(page);
      await onlyCulture(page, 'es');
      await openFamilyFromRow(page, u.names.rows.first());
      await chooseCandidate(await addSlot(page, 'father'), 0);
      await chooseCandidate(await addSlot(page, 'mother'), 0);
      await addSlot(page, 'child');
      await still(page);
      await shot(page, '170-family-panel-es');
      await page.keyboard.press('Escape');
      await ptid(page, 'family-cancel').click();
      await expect(ptid(page, 'family-panel')).toBeHidden();
      await onlyCulture(page, 'ko');
      await openFamilyFromRow(page, u.names.rows.first());
      await pickOption(page, ptid(page, 'family-rule-generation'), 'first');
      await addSlot(page, 'sibling');
      await still(page);
      await shot(page, '171-family-rules-ko');
      await page.keyboard.press('Escape');
      await page.keyboard.press('Escape');
      await expect(ptid(page, 'family-panel')).toBeHidden();
      await u.spineTile('codex').click();
      await openEntry(page, 'Mara Kisaragi');
      await ptid(page, 'entry-family').click();
      await chooseCandidate(await addSlot(page, 'mother'), 0);
      await ptid(page, 'family-create-all').click();
      await expect(ptid(page, 'family-panel')).toBeHidden();
      await expect(ptid(page, 'toast').first()).toBeVisible();
      await openEntry(page, 'Mara Kisaragi');
      await expect(ptid(page, 'entry-relation')).toHaveCount(1);
      await still(page);
      await shot(page, '172-entry-relations');
    });
  });

  test.describe('lore', () => {
    test.use({ mockConfig: { seed: 'lore', settings: M7B } });
    test('180 the lore desk, 181 the lore card in a scene, 182 Contents filtered to Lore', async ({ page }) => {
      const u = await openSample(page);
      await u.spineCodex.click();
      await openEntry(page, 'Lantern festival');
      await still(page);
      await shot(page, '180-lore-entry');
      await openScene(page, 'Lanterns on the Water');
      await caretOnMention(page, 'lorefest');
      await expect(u.codexCard).toBeVisible();
      await still(page);
      await shot(page, '181-lore-card');
      await u.spineCodex.click();
      await u.codexGroup('lore').getByTestId('codex-filter').click();
      await still(page);
      await shot(page, '182-lore-contents-filtered');
    });
  });

  test.describe('motion', { tag: '@motion' }, () => {
    test.use({ mockConfig: { seed: 'plan', settings: M7B } });
    test('strip: a Plan step change (plan-step.png)', async ({ page }, testInfo) => {
      await openPlan(page);
      await page.addStyleTag({ content: '* { caret-color: transparent !important; }' });
      const box = (await ptid(page, 'plan-panel').boundingBox())!;
      const region = { x: Math.max(0, box.x - 8), y: Math.max(0, box.y - 8), width: Math.min(box.width + 16, 1440), height: Math.min(box.height + 16, 600) };
      const strip = await frameStrip(page, testInfo, 'plan-step', () => ptid(page, 'plan-next').click(), { frames: 16, intervalMs: 250, columns: 4, tileWidth: 400, playbackRate: 0.1, region });
      await mkdir(out(), { recursive: true });
      await copyFile(strip.path, `${out()}/plan-step.png`);
      expect(distinctFrames(strip)).toBeGreaterThanOrEqual(3);
    });
  });
  test.describe('M10 the updater', () => {
    test.use({ mockConfig: { update: { on: true, version: '0.1.0-alpha.3' } } });
    test('m10-*: the alpha note, the pill, Settings › Updates ready and failed, About', async ({ page }) => {
      await gotoWelcome(page);
      await expect(page.locator(UPD.note)).toBeVisible();
      await still(page);
      await shot(page, 'm10-welcome-alpha-note');
      await page.locator(UPD.noteOk).click();
      await openSample(page);
      await still(page);
      await shot(page, 'm10-titlebar-alpha');
      await openSettings(page, 'about');
      await upd.fail(page, 'bad_signature');
      await page.locator(UPD.check).click();
      await expect(page.locator(UPD.status)).toHaveAttribute('data-failure', 'bad_signature');
      await page.locator(UPD.section).scrollIntoViewIfNeeded();
      await still(page);
      await shot(page, 'm10-settings-updates-failed');
      await upd.offer(page, { version: '0.1.0-alpha.4', notes: 'Fixed the save toast after a Dropbox conflict.\nThe corkboard keeps its scroll.' });
      await page.locator(UPD.check).click();
      await expect(page.locator(UPD.restart)).toBeVisible();
      await page.locator(UPD.notes).locator('summary').click();
      await still(page);
      await shot(page, 'm10-settings-updates-ready');
      await page.locator('[data-testid="settings-about"]').scrollIntoViewIfNeeded();
      await still(page);
      await shot(page, 'm10-settings-about');
      await page.keyboard.press('Escape');
      await page.locator(UPD.gear).click();
      await expect(page.getByTestId('settings-page')).toHaveAttribute('data-page', 'about');
      await expect(page.locator(UPD.restart)).toBeVisible();
      await still(page);
      await shot(page, 'a4-gear-opens-about-ready');
    });
  });
});

test.describe('Sync local build review', () => {
  test.use({ mockConfig: { capabilities: { sync: true, preview: preview(true) }, update: { version: '0.1.0-alpha.4' }, sync: { book: 'synced', account: 'trial' } } });
  test('218 Staging beside Alpha', async ({ page }) => {
    await openSample(page);
    await openScene(page, 'Platform at Dusk');
    await expect(page.getByTestId('titlebar-alpha')).toBeVisible();
    await syncReview(page, 'titlebar-preview', '218-sync-staging-pill');
  });
});

const SYNC_ON = { capabilities: { sync: true } } as const;
const SYNC_BOOK = { ...SYNC_ON, sync: { book: 'synced', account: 'trial', notices: [] } } as const;

async function syncReview(page: Page, target: string, name: string) {
  const item = page.getByTestId(target);
  await expect(item).toBeVisible();
  await item.scrollIntoViewIfNeeded();
  await page.mouse.move(0, 0);
  await settled(page);
  await shot(page, name);
}

test.describe('Sync review signed out', () => {
  test.use({ mockConfig: SYNC_ON });

  test('183 Sync signed out', async ({ page }) => {
    await openSample(page);
    await openSettings(page, 'sync');
    await syncReview(page, 'sync-signedout', '183-sync-signed-out');
  });

  test('184 Sync sign-up password', async ({ page }) => {
    await openSample(page);
    await openSettings(page, 'sync');
    await page.getByTestId('sync-signup-open').click();
    const flow = page.getByTestId('sync-signup');
    await flow.getByTestId('sync-signup-continue').click();
    await flow.getByTestId('sync-signup-username').fill('reader');
    await flow.getByTestId('sync-signup-continue').click();
    await expect(flow.getByTestId('sync-signup-continue')).toHaveAttribute('aria-disabled', 'false');
    await syncReview(page, 'sync-signup-pass-meter', '184-sync-signup-password');
  });

  test('190 Sync device limit sheet', async ({ page }) => {
    await openSample(page);
    await openSettings(page, 'sync');
    await page.getByTestId('sync-signin-open').click();
    await page.getByTestId('sync-signin-login').fill('limit-reader');
    await page.getByTestId('sync-signin-password').fill('hujan-deras-malam-43');
    await page.getByTestId('sync-signin-submit').click();
    await syncReview(page, 'sync-limit-sheet', '190-sync-device-limit-sheet');
  });
});

for (const [theme, name] of [['dark', '185-sync-kit-paper'], ['light', '195-light-sync-kit-paper']] as const) {
  test.describe(name, () => {
    test.use({ mockConfig: { ...SYNC_BOOK, sync: { ...SYNC_BOOK.sync, kitPending: true }, settings: { theme } } });
    test(name, async ({ page }) => {
      await openSample(page);
      await openSettings(page, 'sync');
      await syncReview(page, 'sync-kit-paper', name);
    });
  });
}

for (const [theme, locale, name] of [
  ['dark', 'en', '186-sync-signed-in'],
  ['light', 'en', '194-light-sync-signed-in'],
  ['dark', 'id', '196-id-sync-signed-in'],
] as const) {
  test.describe(name, () => {
    test.use({ mockConfig: { ...SYNC_BOOK, settings: { locale, theme } } });
    test(name, async ({ page }) => {
      await openSample(page);
      await openSettings(page, 'sync');
      await syncReview(page, 'sync-account', name);
    });
  });
}

test.describe('Sync review signed in', () => {
  test.use({ mockConfig: {
    ...SYNC_BOOK,
    sync: { ...SYNC_BOOK.sync, devices: 1, billing: 1,
      books: [{ title: SAMPLE_TITLE, here: SAMPLE_ROOT, on: true }],
      notices: [{ id: 'review-info', severity: 'info', effective_on: 2, has_link: true }] },
  } });

  test('187 Sync signed in lower', async ({ page }) => {
    await openSample(page);
    await openSettings(page, 'sync');
    const notice = page.getByTestId('sync-notice-row');
    await expect(notice).toHaveCount(1);
    await expect(page.getByTestId('sync-device-row')).toHaveCount(1);
    await expect(page.getByTestId('sync-billing-row')).toHaveCount(1);
    await expect(page.getByTestId('sync-book-open').getByTestId('sync-book-delete')).toHaveAttribute('aria-disabled', 'false');
    await page.getByTestId('sync-devices').evaluate((section) => section.scrollIntoView({ block: 'start' }));
    await page.mouse.move(0, 0);
    await settled(page);
    for (const section of ['sync-devices', 'sync-billing', 'sync-storage']) {
      await expect(page.getByTestId(section).getByRole('heading').first()).toBeInViewport();
    }
    await shot(page, '187-sync-signed-in-lower');
    await page.getByTestId('sync-notices').evaluate((section) => section.scrollIntoView({ block: 'end' }));
    await page.mouse.move(0, 0);
    await settled(page);
    for (const section of ['sync-storage', 'sync-notices']) {
      await expect(page.getByTestId(section).getByRole('heading').first()).toBeInViewport();
    }
    await expect(notice).toBeInViewport();
    await shot(page, '187b-sync-signed-in-notices');
  });

  test('189 Sync attention', async ({ page }) => {
    await openSample(page);
    await mock.syncNotice(page, 'failed_apply', 'Platform at Dusk');
    await mock.syncNotice(page, 'unopenable', 'Kai Returns');
    await openSettings(page, 'sync');
    await expect(page.getByTestId('sync-report-offer')).toHaveCount(2);
    await syncReview(page, 'sync-attention', '189-sync-attention');
  });

  test('191 Sync pill synced', async ({ page }) => {
    await openSample(page);
    await openScene(page, 'Platform at Dusk');
    await syncReview(page, 'sync-state', '191-sync-pill-synced');
  });
});

test.describe('Sync review payment stop', () => {
  test.use({ mockConfig: { ...SYNC_ON, sync: { stop: '402', notices: [] } } });
  test('188 Sync payment stop', async ({ page }) => {
    await openSample(page);
    await openSettings(page, 'sync');
    await syncReview(page, 'sync-stop-payment', '188-sync-stop-402');
  });
  test('192 Sync stop pill', async ({ page }) => {
    await openSample(page);
    await syncReview(page, 'sync-state', '192-sync-pill-stop');
  });
});

test.describe('Sync review urgent banner', () => {
  test.use({ mockConfig: { ...SYNC_BOOK, sync: { ...SYNC_BOOK.sync, notices: [{ id: 'review-urgent', severity: 'urgent', effective_on: 1, has_link: true }] } } });
  test('193 Sync urgent banner', async ({ page }) => {
    await page.clock.setFixedTime(1_800_000_000_000);
    await openSample(page);
    const banner = page.getByTestId('sync-banner');
    await expect(banner.getByTestId('sync-notice-open')).toBeVisible();
    await expect(banner.getByTestId('sync-banner-dismiss')).toBeVisible();
    await syncReview(page, 'sync-banner', '193-sync-banner-urgent');
  });
});

test.describe('Sync review narrow Indonesian pill', () => {
  test.use({ viewport: { width: 1024, height: 900 }, mockConfig: { ...SYNC_ON, settings: { locale: 'id' }, sync: { stop: '426', notices: [] } } });
  test('197 Indonesian Sync pill', async ({ page }) => {
    await openSample(page);
    await expect(page.getByTestId('sync-state')).toContainText('Perbarui Kalem untuk terus menyinkronkan');
    await syncReview(page, 'sync-state', '197-id-sync-pill');
  });
});

test.describe('Sync review Glass sheet', () => {
  test.use({ mockConfig: { ...SYNC_ON, vibrancy: 'mica', settings: { theme: 'glass' }, sync: { account: 'out', notices: [] } } });
  test('198 Sync sheet on Glass', async ({ page }) => {
    await openSample(page);
    await openSettings(page, 'sync');
    await expect(page.locator('html')).toHaveAttribute('data-glass', 'on');
    await page.getByTestId('sync-signin-open').click();
    await page.getByTestId('sync-signin-login').fill('limit-reader');
    await page.getByTestId('sync-signin-password').fill('hujan-deras-malam-43');
    await page.getByTestId('sync-signin-submit').click();
    await syncReview(page, 'sync-limit-sheet', '198-glass-sync-sheet');
  });
});

const REVIEW_BOOKS = [
  { title: 'The Lighthouse', here: null, on: false },
  { title: 'A Letter from Tokyo', here: '/mock/books/letter', on: true },
] as const;

for (const [theme, locale, name] of [
  ['dark', 'en', '199-sync-books'],
  ['light', 'en', '203-light-sync-books'],
  ['dark', 'id', '204-id-sync-books'],
] as const) {
  test.describe(name, () => {
    test.use({ mockConfig: { ...SYNC_BOOK, sync: { ...SYNC_BOOK.sync, books: [...REVIEW_BOOKS, { title: SAMPLE_TITLE, here: SAMPLE_ROOT, on: true }] }, settings: { theme, locale } } });
    test(name, async ({ page }) => {
      await openSample(page);
      await openSettings(page, 'sync');
      await expect(page.getByTestId('sync-book-row')).toHaveCount(2);
      await syncReview(page, 'sync-books', name);
    });
  });
}

test.describe('Sync review book actions', () => {
  test.use({ mockConfig: { ...SYNC_BOOK, sync: { ...SYNC_BOOK.sync, books: REVIEW_BOOKS, otherAccount: true } } });

  test('200 Sync get a book', async ({ page }) => {
    await openSample(page);
    await openSettings(page, 'sync');
    await expect(page.getByTestId('sync-book-row')).toHaveCount(2);
    const download = page.getByTestId('sync-book-row').filter({ hasText: 'The Lighthouse' }).getByTestId('sync-book-folder');
    await expect(download).toHaveAttribute('aria-disabled', 'false');
    await download.focus();
    await syncReview(page, 'sync-book-folder', '200-sync-get-book');
  });

  test('201 Sync delete book sheet', async ({ page }) => {
    await openSample(page);
    await openSettings(page, 'sync');
    await page.getByTestId('sync-book-row').filter({ hasText: 'The Lighthouse' }).getByTestId('sync-book-delete').click();
    await page.getByTestId('sync-book-delete-sheet').getByTestId('sync-password-field').fill('review example');
    await expect(page.getByTestId('sync-password-action')).toHaveAttribute('aria-disabled', 'false');
    await syncReview(page, 'sync-book-delete-sheet', '201-sync-delete-book-sheet');
  });

  test('202 Sync switching sheet', async ({ page }) => {
    await openSample(page);
    await openSettings(page, 'sync');
    await page.getByTestId('sync-book-switch').click();
    await syncReview(page, 'sync-book-switch-sheet', '202-sync-switching-sheet');
  });
});
