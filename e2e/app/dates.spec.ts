import type { Page } from '@playwright/test';

import { expect, test } from '../fixtures';
import { axe } from '../helpers/axe';
import { appCalls, diffLines, diskFile, ipcMark, mock, waitForIpc } from '../helpers/ipc';
import { openHistory, openSample, openScene, pickDate, showView, ui } from '../helpers/ui';

test.use({ locale: 'en-US', mockConfig: { settings: { detailsOpen: true } } });

const FILE = '/Platform at Dusk.md';
const US_DATE = /\b\d{1,2}\/\d{1,2}\/\d{4}\b/;

async function revisedOn(page: Page) {
  await openSample(page);
  const u = await openScene(page, 'Platform at Dusk');
  await expect(u.details).toBeVisible();
  return u.fieldInput('revised_on');
}

async function typeDate(page: Page, input: ReturnType<ReturnType<typeof ui>['fieldInput']>, text: string, key = 'Enter') {
  const before = (await diskFile(page, FILE))!;
  const mark = await ipcMark(page);
  await input.click();
  await expect(input).toBeFocused();
  await page.keyboard.press('ControlOrMeta+a');
  await page.keyboard.type(text, { delay: 10 });
  await page.keyboard.press(key);
  await page.waitForTimeout(250);
  const patches = (await appCalls(page, mark)).filter((c) => c.cmd === 'doc_set_meta').map((c) => (c.args as { patch: unknown }).patch);
  return { patches, diff: diffLines(before, (await diskFile(page, FILE))!) };
}

test.describe('typed dates (P1 #19)', () => {
  test('no input[type=date]; the box shows the UI language format', async ({ page }) => {
    const input = await revisedOn(page);
    await expect(page.locator('input[type="date"]')).toHaveCount(0);
    await expect(input).toHaveAttribute('type', 'text');
    await expect(input).toHaveValue('20 Oct 2026');
    await expect(input).toHaveAttribute('data-date-iso', '2026-10-20');
  });

  for (const [typed, iso, shown] of [
    ['21/10/2026', '2026-10-21', '21 Oct 2026'],
    ['5-11-2026', '2026-11-05', '5 Nov 2026'],
    ['6.11.2026', '2026-11-06', '6 Nov 2026'],
    ['2026-11-07', '2026-11-07', '7 Nov 2026'],
    ['8 Nov 2026', '2026-11-08', '8 Nov 2026'],
    ['9 November 2026', '2026-11-09', '9 Nov 2026'],
    ['10 Okt 2026', '2026-10-10', '10 Oct 2026'],
    ['11 Oktober 2026', '2026-10-11', '11 Oct 2026'],
  ] as const) {
    test(`"${typed}" is stored as ${iso} (one line) and shown as "${shown}"`, async ({ page }) => {
      const input = await revisedOn(page);
      const r = await typeDate(page, input, typed);
      expect(r.patches).toEqual([{ meta: { revised_on: iso } }]);
      expect(r.diff).toEqual({ removed: ['  revised_on: "2026-10-20"'], added: [`  revised_on: "${iso}"`] });
      await expect(input).toHaveValue(shown);
      await expect(input).toHaveAttribute('data-date-iso', iso);
    });
  }

  test('blur commits too; Esc reverts', async ({ page }) => {
    const input = await revisedOn(page);
    let r = await typeDate(page, input, '1/12/2026', 'Tab');
    expect(r.patches).toEqual([{ meta: { revised_on: '2026-12-01' } }]);
    await expect(input).toHaveValue('1 Dec 2026');
    r = await typeDate(page, input, '2/12/2026', 'Escape');
    expect(r.patches).toEqual([]);
    await expect(input).toHaveValue('1 Dec 2026');
  });

  test('an early year: shown with four digits, picked in the calendar, re-saved from its own text', async ({ page }) => {
    const input = await revisedOn(page);
    let r = await typeDate(page, input, '0850-03-01');
    expect(r.patches).toEqual([{ meta: { revised_on: '0850-03-01' } }]);
    await expect(input).toHaveValue('1 Mar 0850');
    const before = (await diskFile(page, FILE))!;
    const mark = await ipcMark(page);
    await pickDate(page, input, '0850-03-02');
    await expect(input).toHaveValue('2 Mar 0850');
    await expect(input).toHaveAttribute('data-date-iso', '0850-03-02');
    await expect(input).not.toHaveAttribute('aria-invalid', 'true');
    expect((await appCalls(page, mark)).filter((c) => c.cmd === 'doc_set_meta').map((c) => (c.args as { patch: unknown }).patch)).toEqual([
      { meta: { revised_on: '0850-03-02' } },
    ]);
    expect(diffLines(before, (await diskFile(page, FILE))!)).toEqual({ removed: ['  revised_on: "0850-03-01"'], added: ['  revised_on: "0850-03-02"'] });
    r = await typeDate(page, input, '3 Mar 0850');
    expect(r.patches).toEqual([{ meta: { revised_on: '0850-03-03' } }]);
    await expect(input).toHaveValue('3 Mar 0850');
  });

  for (const bad of ['31/02/2026', '10/20/2026', 'soon']) {
    test(`"${bad}" is refused inline, never swapped or stored`, async ({ page }) => {
      const input = await revisedOn(page);
      const r = await typeDate(page, input, bad);
      expect(r.patches).toEqual([]);
      expect(r.diff).toEqual({ removed: [], added: [] });
      await expect(input).toHaveAttribute('aria-invalid', 'true');
      await expect(input).toHaveAttribute('data-date-iso', '2026-10-20');
      await page.keyboard.press('Escape');
    });
  }

  test('the outliner\'s date cell is a DateInput too', async ({ page }) => {
    await openSample(page);
    await openScene(page, 'Lanterns on the Water');
    const u = await showView(page, 'outliner');
    if (!(await u.columnsMenu.isVisible())) await u.columnsButton.click();
    await u.columnItem('meta.revised_on').click();
    await page.keyboard.press('Escape');
    const id = (await mock.findId(page, 'Platform at Dusk'))!;
    await expect(u.cell(id, 'meta.revised_on')).toHaveText('20 Oct 2026');
    await u.cell(id, 'meta.revised_on').click();
    await page.keyboard.press('Enter');
    const box = u.outlinerEditor.locator('input').first();
    await expect(box).toBeVisible();
    await expect(page.locator('input[type="date"]')).toHaveCount(0);
    await expect(box).toHaveAttribute('type', 'text');
    const mark = await ipcMark(page);
    await expect(box).toBeFocused();
    await page.keyboard.press('ControlOrMeta+a');
    await page.keyboard.type('24/12/2026', { delay: 10 });
    await page.keyboard.press('Enter');
    const call = await waitForIpc(page, 'doc_set_meta', { since: mark });
    expect(call.args).toMatchObject({ patch: { meta: { revised_on: '2026-12-24' } } });
    await expect(u.cell(id, 'meta.revised_on')).toHaveText('24 Dec 2026');
  });
});

test.describe('the calendar (P1 #19)', () => {
  test('arrows move by day, PageUp/PageDown by month, Enter picks; focus returns', async ({ page }) => {
    const input = await revisedOn(page);
    const u = ui(page);
    const field = input.locator('xpath=..');
    await field.getByTestId('date-picker-toggle').click();
    await expect(u.datePicker).toBeVisible();
    await expect(u.dateDay('2026-10-20')).toBeFocused();
    await expect(u.dateDay('2026-10-20')).toHaveAttribute('aria-selected', 'true');
    await page.keyboard.press('ArrowRight');
    await expect(u.dateDay('2026-10-21')).toBeFocused();
    await page.keyboard.press('ArrowDown');
    await expect(u.dateDay('2026-10-28')).toBeFocused();
    await page.keyboard.press('PageDown');
    await expect(u.dateDay('2026-11-28')).toBeFocused();
    await page.keyboard.press('PageUp');
    await page.keyboard.press('PageUp');
    await expect(u.dateDay('2026-09-28')).toBeFocused();
    const before = (await diskFile(page, FILE))!;
    const mark = await ipcMark(page);
    await page.keyboard.press('Enter');
    await expect(u.datePicker).toBeHidden();
    const call = await waitForIpc(page, 'doc_set_meta', { since: mark });
    expect((call.args as { patch: unknown }).patch).toEqual({ meta: { revised_on: '2026-09-28' } });
    await expect(input).toHaveValue(/^28 Sept? 2026$/);
    await expect(input).toBeFocused();
    await expect.poll(() => diskFile(page, FILE)).not.toBe(before);
    expect(diffLines(before, (await diskFile(page, FILE))!)).toEqual({ removed: ['  revised_on: "2026-10-20"'], added: ['  revised_on: "2026-09-28"'] });
    await field.getByTestId('date-picker-toggle').click();
    await expect(u.datePicker).toBeVisible();
    await page.keyboard.press('Escape');
    await expect(u.datePicker).toBeHidden();
    await expect(field.getByTestId('date-picker-toggle')).toBeFocused();
    await expect(u.app).toHaveAttribute('data-focus', 'false');
  });

  test('prev / next / today / clear, and a click on a day', async ({ page }) => {
    const input = await revisedOn(page);
    const u = ui(page);
    await pickDate(page, input, '2026-12-03');
    await expect(input).toHaveAttribute('data-date-iso', '2026-12-03');
    const field = input.locator('xpath=..');
    await field.getByTestId('date-picker-toggle').click();
    await u.datePrev.click();
    await expect(u.dateDay('2026-11-15')).toBeVisible();
    await u.dateNext.click();
    await u.dateNext.click();
    await expect(u.dateDay('2027-01-15')).toBeVisible();
    await u.dateToday.click();
    await expect(u.datePicker).toBeHidden();
    const today = await page.evaluate(() => {
      const d = new Date();
      return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`;
    });
    await expect(input).toHaveAttribute('data-date-iso', today);
    const mark = await ipcMark(page);
    await field.getByTestId('date-picker-toggle').click();
    await u.dateClear.click();
    const call = await waitForIpc(page, 'doc_set_meta', { since: mark });
    expect((call.args as { patch: unknown }).patch).toEqual({ meta: { revised_on: null } });
    await expect(input).toHaveValue('');
  });

  test('axe: the open calendar has no violations', async ({ page }) => {
    const input = await revisedOn(page);
    await input.locator('xpath=..').getByTestId('date-picker-toggle').click();
    await expect(ui(page).datePicker).toBeVisible();
    expect(await axe(page, '[data-testid="date-picker"]')).toEqual([]);
  });

  test.describe('Indonesian', () => {
    test.use({ mockConfig: { settings: { detailsOpen: true, locale: 'id' } } });
    test('month and weekday names and the box follow the UI language', async ({ page }) => {
      const input = await revisedOn(page);
      await expect(input).toHaveValue('20 Okt 2026');
      await input.locator('xpath=..').getByTestId('date-picker-toggle').click();
      const picker = ui(page).datePicker;
      await expect(picker).toContainText('Oktober 2026');
      await expect(picker).toContainText(/Sen|Sn/);
      await expect(picker).not.toContainText('October');
      expect(await axe(page, '[data-testid="date-picker"]')).toEqual([]);
    });
  });
});

test.describe('every displayed date follows the UI language (P1 #19)', () => {
  test('nothing on screen matches d/d/dddd: Welcome, Inspector, colophon, outliner, History', async ({ page }) => {
    const u = await openSample(page);
    const id = (await mock.findId(page, 'Platform at Dusk'))!;
    await mock.externalMetaEdit(page, id, { meta: { story_date: '2026-10-19' } });
    const texts: [string, string][] = [];
    const grab = async (where: string) => texts.push([where, await page.locator('body').innerText()]);
    await openScene(page, 'Platform at Dusk');
    await expect(u.colophonItem('story_date')).toContainText('19 Oct 2026');
    await grab('write + Inspector + colophon');
    await showView(page, 'outliner');
    if (!(await u.columnsMenu.isVisible())) await u.columnsButton.click();
    await u.columnItem('meta.revised_on').click();
    await page.keyboard.press('Escape');
    await grab('outliner');
    await showView(page, 'history');
    await expect(u.versionDays.first()).toBeVisible();
    await grab('history');
    await u.projectMenuOpen.click();
    await u.projectClose.click();
    await expect(u.welcome).toBeVisible();
    await grab('welcome');
    for (const [where, text] of texts) expect(text.match(US_DATE)?.[0] ?? null, where).toBeNull();
  });

  test.describe('Indonesian', () => {
    test.use({ mockConfig: { settings: { locale: 'id' } } });
    test('History has no US dates either, and Indonesian month names', async ({ page }) => {
      await openHistory(page, 'Platform at Dusk');
      await expect(ui(page).versionDays.first()).toBeVisible();
      const text = await page.locator('body').innerText();
      expect(text.match(US_DATE)).toBeNull();
      expect(text).toMatch(/\b\d{1,2} (Okt|Oktober)\b/);
    });
  });
});
