import { mkdir } from 'node:fs/promises';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import type { Page } from '@playwright/test';

import { expect, test } from '../fixtures';
import { mock, waitForIpc } from '../helpers/ipc';
import { openMobileContents, openMobileSample } from '../helpers/mobile';
import { openEntry, openNames, openSample, starName, ui } from '../helpers/ui';

const outDir = () => process.env.KALEM_REVIEW_DIR ?? 'test-results/design-review';
const IMG_LANDSCAPE = fileURLToPath(new URL('../fixtures/images/lanterns-1600x900.png', import.meta.url));
const IMG_TALL = fileURLToPath(new URL('../fixtures/images/tall-400x2000.png', import.meta.url));
const IMG_SQUARE = fileURLToPath(new URL('../fixtures/images/alpha-200x200.png', import.meta.url));

async function shot(page: Page, name: string, keepMouse = false) {
  await mkdir(outDir(), { recursive: true });
  if (!keepMouse) await page.mouse.move(0, 0);
  await page.waitForTimeout(250);
  await page.screenshot({ path: join(outDir(), `${name}.png`), animations: 'disabled' });
}

async function seedRichCast(page: Page) {
  const extras = [
    {
      path: 'codex/characters/Ren Takahashi.md',
      text: '---\nid: rentakah\ntitle: Ren Takahashi\nkind: character\naliases: [Ren]\nsummary: Stationmaster on the late coastal line; keeps a ledger of missing trunks.\nname: { culture: ja, given: Ren, family: Takahashi, native: 高橋 蓮 }\nmeta:\n  role: Confidant\n  occupation: Stationmaster\n---\n',
    },
    {
      path: 'codex/characters/Aoi Morita.md',
      text: '---\nid: aoimorit\ntitle: Aoi Morita\nkind: character\naliases: [Aoi]\nsummary: Archivist at the municipal hall who catalogued the 1968 flood maps.\nname: { culture: ja, given: Aoi, family: Morita, native: 森田 葵 }\nmeta:\n  role: Witness\n  occupation: Archivist\n---\n',
    },
    {
      path: 'codex/characters/Daisuke Sato.md',
      text: '---\nid: daisukes\ntitle: Daisuke Satō\nkind: character\naliases: [Satō]\nsummary: Retired harbour pilot who still repairs compasses behind the drydock.\nname: { culture: ja, given: Daisuke, family: Satō, native: 佐藤 大輔 }\nmeta:\n  role: Elder\n  occupation: Harbour pilot\n---\n',
    },
    {
      path: 'codex/characters/Nadia Kusuma.md',
      text: '---\nid: nadiakus\ntitle: Nadia Kusuma\nkind: character\naliases: [Nadia]\nsummary: Visiting botanist sketching tidal reeds along the breakwater.\nmeta:\n  role: Outsider\n  occupation: Botanist\n---\n',
    },
    {
      path: 'codex/characters/Hana Kobayashi.md',
      text: '---\nid: hanakoba\ntitle: Hana Kobayashi\nkind: character\naliases: [Hana]\nsummary: Mara’s cousin from Kanazawa; arrived with a tin of pressed camellias.\nmeta:\n  role: Cousin\n  occupation: Bookbinder\n---\n',
    },
    {
      path: 'codex/characters/Kenji Ueda.md',
      text: '---\nid: kenjiued\ntitle: Kenji Ueda\nkind: character\naliases: [Ueda]\nsummary: Night watchman at the customs shed; never carries a torch.\nmeta:\n  role: Watchman\n  occupation: Customs guard\n---\n',
    },
  ];
  for (const e of extras) await mock.externalCodexEdit(page, e.path, e.text);

  await openEntry(page, 'Mara Kisaragi');
  await page.getByTestId('entry-portrait-input').setInputFiles(IMG_LANDSCAPE);
  await waitForIpc(page, 'codex_set');
  await expect(page.getByTestId('entry-portrait').locator('img')).toBeVisible();

  await openEntry(page, 'Kai Asano');
  await page.getByTestId('entry-portrait-input').setInputFiles(IMG_TALL);
  await waitForIpc(page, 'codex_set');
  await expect(page.getByTestId('entry-portrait').locator('img')).toBeVisible();

  await openEntry(page, 'Tokio');
  await page.getByTestId('entry-portrait-input').setInputFiles(IMG_SQUARE);
  await waitForIpc(page, 'codex_set');
  await expect(page.getByTestId('entry-portrait').locator('img')).toBeVisible();
}

test.describe('Codex Slice 1 review captures (dark)', () => {
  test('01 cast grid, list, folio, on-disk, focus pad, and names slips (dark)', async ({ page }) => {
    await openSample(page);
    await page.getByTestId('codex-browse').click();
    await expect(page.getByTestId('codex-view')).toBeVisible();
    await shot(page, '12-cast-all-monograms-dark');

    await seedRichCast(page);

    await page.getByTestId('codex-browse').click();
    await expect(page.getByTestId('codex-view')).toBeVisible();
    await shot(page, '01-cast-grid-dark');

    await page.getByTestId('cast-layout-list').click();
    await expect(page.getByTestId('cast-list').first()).toBeVisible();
    await shot(page, '02-cast-list-dark');

    await openEntry(page, 'Mara Kisaragi');
    await expect(page.getByTestId('entry-portrait').locator('img')).toBeVisible();
    await shot(page, '03-folio-portrait-dark');

    await page.getByTestId('entry-portrait-adjust').click();
    await expect(page.getByTestId('entry-portrait-focus-pad')).toBeVisible();
    await shot(page, '04-folio-focus-dark');
    await page.getByTestId('entry-portrait-focus-cancel').click();

    const onDisk = page.getByTestId('entry-on-disk');
    await onDisk.locator('summary').click();
    await expect(onDisk).toHaveAttribute('open', '');
    await page.locator('[data-testid="margin"] .margin-in').evaluate((el) => {
      el.scrollTop = el.scrollHeight;
    });
    await shot(page, '03b-folio-ondisk-open-dark');

    const u = await openNames(page);
    await expect(u.names.rows).toHaveCount(20);
    await starName(page, u.names.rows.nth(1));
    await starName(page, u.names.rows.nth(4));
    await page.mouse.move(10, 10);
    await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
    await shot(page, '05-names-slips-dark');

    await u.names.rows.nth(2).hover();
    await expect(u.names.rows.nth(2).getByTestId('name-copy')).toHaveCSS('opacity', '1');
    await shot(page, '15-names-hover-dark', true);

    await u.names.culturesToggle.click();
    await u.names.culture('ja').click();
    await u.names.filtersToggle.click();
    await expect(page.getByTestId('names-mix')).toBeDisabled();
    await u.names.filtersToggle.click();
    await expect(u.names.rows.first()).toHaveAttribute('data-culture', 'ja');
    const jaClash = u.names.rows.filter({ has: page.getByTestId('name-clash') }).first();
    await starName(page, jaClash);
    await page.mouse.move(10, 10);
    await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
    await shot(page, '16-names-filtered-dark');

    await jaClash.focus();
    const jaCreate = jaClash.getByTestId('name-create-entry');
    for (let i = 0; i < 8 && !(await jaCreate.evaluate((el) => el === document.activeElement)); i++) {
      await page.keyboard.press('Tab');
    }
    await expect(jaCreate).toBeFocused();
    expect(await jaCreate.evaluate((el) => el.matches(':focus-visible'))).toBe(true);
    await shot(page, '16d-names-overlap-focus-dark', true);

    const shortClash = u.names.shortlistRows.filter({ has: page.getByTestId('name-clash') }).first();
    const shortCreate = shortClash.getByTestId('shortlist-create-entry');
    await shortClash.hover();
    await shortCreate.focus();
    await page.keyboard.press('Enter');
    await expect(shortClash.getByTestId('shortlist-clash-cancel')).toBeFocused();
    await shot(page, '16c-shortlist-clash-ask-dark', true);
    await page.keyboard.press('Escape');
    await expect(shortClash.getByTestId('shortlist-clash-confirm')).toHaveCount(0);
    await expect(shortCreate).toBeFocused();

    await u.names.culturesToggle.click();
    await u.names.culture('ja').click();
    await u.names.culture('ar').click();
    await u.names.culturesToggle.click();
    await expect(u.names.rows.first()).toHaveAttribute('data-culture', 'ar');
    const arFirst = u.names.rows.filter({ has: page.locator('.native') }).first();
    const arName = (await arFirst.getAttribute('data-display')) ?? '';
    await mock.externalCodexEdit(
      page,
      `codex/characters/${arName}.md`,
      `---\nid: arclash1\ntitle: ${arName}\nkind: character\n---\n`,
    );
    await expect(arFirst.getByTestId('name-clash')).toBeVisible();
    await arFirst.hover();
    await arFirst.getByTestId('name-create-entry').focus();
    await page.keyboard.press('Enter');
    await expect(arFirst.getByTestId('name-clash-cancel')).toBeFocused();
    await shot(page, '16b-names-clash-ask-dark', true);
  });
});

test.describe('Codex Slice 1 review captures (light)', () => {
  test.use({ mockConfig: { settings: { theme: 'light' } } });

  test('06 cast grid, folio, on-disk, and names slips (light)', async ({ page }) => {
    await openSample(page);
    await seedRichCast(page);

    await page.getByTestId('codex-browse').click();
    await expect(page.getByTestId('codex-view')).toBeVisible();
    await shot(page, '06-cast-grid-light');

    await openEntry(page, 'Mara Kisaragi');
    await expect(page.getByTestId('entry-portrait').locator('img')).toBeVisible();
    await shot(page, '07-folio-portrait-light');

    const onDisk = page.getByTestId('entry-on-disk');
    await onDisk.locator('summary').click();
    await expect(onDisk).toHaveAttribute('open', '');
    await page.locator('[data-testid="margin"] .margin-in').evaluate((el) => {
      el.scrollTop = el.scrollHeight;
    });
    await shot(page, '07b-folio-ondisk-open-light');

    const u = await openNames(page);
    await expect(u.names.rows).toHaveCount(20);
    await starName(page, u.names.rows.nth(1));
    await page.mouse.move(10, 10);
    await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
    await shot(page, '08-names-slips-light');
  });
});

test.describe('Codex Slice 1 review captures (phone portrait)', () => {
  test.use({
    viewport: { width: 412, height: 839 },
    userAgent: 'Mozilla/5.0 (Linux; Android 15; Pixel 7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/147.0.0.0 Mobile Safari/537.36',
    hasTouch: true,
    isMobile: true,
  });

  test('09 phone cast list and phone entry folio', async ({ page }) => {
    await openMobileSample(page);
    await openMobileContents(page);
    await page.getByTestId('codex-browse').click();
    await expect(page.getByTestId('cast-list').first()).toBeVisible();

    await page.getByTestId('cast-list-row').filter({ hasText: 'Mara Kisaragi' }).click();
    await expect(ui(page).sceneTitle).toHaveText('Mara Kisaragi');
    await page.getByTestId('phone-entry-details').locator('> summary').click();
    await page.getByTestId('entry-portrait-input').setInputFiles(IMG_LANDSCAPE);
    await waitForIpc(page, 'codex_set');
    await expect(page.getByTestId('entry-portrait').locator('img')).toBeVisible();
    await page.getByTestId('entry-on-disk').locator('summary').click();
    await page.getByTestId('phone-entry-details').scrollIntoViewIfNeeded();
    await shot(page, '10b-phone-folio-details-open-dark');

    await page.getByTestId('phone-entry-details').locator('> summary').click();
    await page.locator('.write .scroller').evaluate((el) => {
      el.scrollTop = 0;
    });
    await shot(page, '10-phone-folio-dark');

    await page.getByTestId('focus-toggle').click();
    await expect(page.getByTestId('phone-folio-lead')).toBeHidden();
    await expect(page.getByTestId('phone-entry-details')).toBeHidden();
    await shot(page, '10c-phone-folio-focus-dark');
    await page.keyboard.press('Escape');
    await expect(page.getByTestId('phone-folio-lead')).toBeVisible();

    await page.getByTestId('entry-back-cast').click();
    await expect(page.getByTestId('cast-list').first()).toBeVisible();
    await shot(page, '09-phone-cast-list-dark');
  });
});

test.describe('Codex Slice 1 review captures (tablet portrait)', () => {
  test.use({
    viewport: { width: 825, height: 1318 },
    userAgent: 'Mozilla/5.0 (Linux; Android 16; SM-X800) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/147.0.0.0 Safari/537.36',
    hasTouch: true,
    isMobile: true,
  });

  test('11 tablet cast grid, folio, and names', async ({ page }) => {
    await openMobileSample(page);
    await openMobileContents(page);
    await page.getByTestId('codex-browse').click();
    await expect(page.getByTestId('cast-grid').first()).toBeVisible();

    await page.getByTestId('cast-card').filter({ hasText: 'Mara Kisaragi' }).click();
    await page.getByTestId('phone-entry-details').locator('> summary').click();
    await page.getByTestId('entry-portrait-input').setInputFiles(IMG_LANDSCAPE);
    await waitForIpc(page, 'codex_set');
    await page.getByTestId('phone-entry-details').locator('> summary').click();
    await page.locator('.write .scroller').evaluate((el) => {
      el.scrollTop = 0;
    });
    await shot(page, '13-tablet-folio-dark');

    await page.getByTestId('entry-back-cast').click();
    await expect(page.getByTestId('cast-grid').first()).toBeVisible();
    await shot(page, '11-tablet-cast-grid-dark');

    await page.getByTestId('cast-names-open').click();
    await expect(ui(page).names.rows).toHaveCount(20);
    await starName(page, ui(page).names.rows.nth(1));
    await shot(page, '14-tablet-names-dark');

    await page.getByTestId('names-shortlist-jump').click();
    const focusedShort = ui(page).names.shortlistRows.first();
    await expect(focusedShort).toBeFocused();
    await expect
      .poll(async () => {
        const rowBox = await focusedShort.boundingBox();
        const spineBox = await page.getByTestId('mobile-spine').boundingBox();
        return !!rowBox && !!spineBox && rowBox.y + rowBox.height <= spineBox.y;
      })
      .toBe(true);
    await shot(page, '14b-tablet-shortlist-dark');

    await page.locator('[data-testid="names-view"] .scroller').evaluate((el) => {
      el.scrollTop = 0;
    });
    await ui(page).names.culturesToggle.click();
    await ui(page).names.culture('ar').click();
    await ui(page).names.culturesToggle.click();
    await expect(ui(page).names.rows.first()).toHaveAttribute('data-culture', 'ar');
    const tabAr = ui(page).names.rows.filter({ has: page.locator('.native') }).first();
    const tabArName = (await tabAr.getAttribute('data-display')) ?? '';
    await mock.externalCodexEdit(
      page,
      `codex/characters/${tabArName}.md`,
      `---\nid: arclash2\ntitle: ${tabArName}\nkind: character\n---\n`,
    );
    await expect(tabAr.getByTestId('name-clash')).toBeVisible();
    await tabAr.getByTestId('name-more').click();
    const tabCreate = page.getByTestId('name-more-menu').getByRole('menuitem', { name: /Create Codex entry/ });
    await tabCreate.focus();
    await page.keyboard.press('Enter');
    await expect(tabAr.getByTestId('name-clash-cancel')).toBeFocused();
    await shot(page, '14c-tablet-names-clash-ask-dark');
  });
});
