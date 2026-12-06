import { mkdir } from 'node:fs/promises';
import { join } from 'node:path';
import type { Page } from '@playwright/test';

import { expect, test } from '../fixtures';
import { mock } from '../helpers/ipc';
import { openMobileContents, openMobileSample } from '../helpers/mobile';
import { openSample } from '../helpers/ui';

const outDir = () => process.env.KALEM_REVIEW_DIR ?? 'test-results/design-review-slice2';

async function shot(page: Page, name: string) {
  await mkdir(outDir(), { recursive: true });
  await page.mouse.move(0, 0);
  await page.waitForTimeout(280);
  await page.screenshot({ path: join(outDir(), `${name}.png`), animations: 'disabled' });
}

async function seed25CastAndBoard(page: Page) {
  const chars: [string, string, string, string][] = [
    ['harukisr', 'Haru Kisaragi', 'Founder of the Shiomi ferry line.', '[{ relation: spouse, of: sumiksrg }, { relation: father, of: kenjkisr }, { relation: father, of: renkisrg }]'],
    ['sumiksrg', 'Sumi Kisaragi', 'Mara’s grandmother. Kept the stationery shop; carried the brass lantern every Obon.', '[{ relation: mother, of: kenjkisr }, { relation: mother, of: renkisrg }]'],
    ['emikisrg', 'Emi Kisaragi', 'Kept the harbour tide logs for twenty years.', '[{ relation: spouse, of: kenjkisr }, { relation: mother, of: maraksrg }, { relation: mother, of: yukikisr }]'],
    ['kenjkisr', 'Kenji Kisaragi', 'Shipwright who vanished in 1998.', '[{ relation: father, of: maraksrg }, { relation: father, of: yukikisr }]'],
    ['renkisrg', 'Ren Kisaragi', 'Younger brother; runs the north slipway.', '[{ relation: spouse, of: aoikisrg }, { relation: father, of: norikisr }, { relation: father, of: sorakisr }]'],
    ['aoikisrg', 'Aoi Kisaragi', 'Botanist and lantern-oil supplier.', '[{ relation: mother, of: norikisr }, { relation: mother, of: sorakisr }]'],
    ['jirosato', 'Jiro Sato', 'Mara’s estranged spouse from Kanazawa.', '[{ relation: spouse, of: maraksrg }]'],
    ['yukikisr', 'Yuki Kisaragi', 'Mara’s younger brother; telegraph clerk.', '[]'],
    ['norikisr', 'Nori Kisaragi', 'Customs clerk with a photographic memory.', '[]'],
    ['sorakisr', 'Sora Kisaragi', 'Apprentice diver on the breakwater.', '[]'],

    ['minaasan', 'Mina Asano', 'Runs the harbour tea room.', '[{ relation: aunt, of: rinaasan }, { relation: sibling, of: daikasan }]'],
    ['daikasan', 'Daiki Asano', 'Retired signalman on the cape.', '[{ relation: uncle, of: kaitasan }]'],
    ['rinaasan', 'Rina Asano', 'Maps coastal shoals by hand.', '[{ relation: cousin, of: kaitasan }]'],
    ['kaitasan', 'Kaito Asano', 'First mate on the Lantern Ferry.', '[{ relation: cousin, of: meiasano }]'],
    ['meiasano', 'Mei Asano', 'Bookbinder at the municipal archive.', '[]'],

    ['tetsmori', 'Tetsu Morita', 'Harbourmaster of Shiomi Port.', '[{ relation: spouse, of: yumimori }, { relation: father, of: kojimori }, { relation: father, of: hinamori }]'],
    ['yumimori', 'Yumi Morita', 'Former magistrate clerk.', '[{ relation: mother, of: kojimori }, { relation: mother, of: hinamori }]'],
    ['kojimori', 'Koji Morita', 'Night watchman at the customs shed.', '[]'],
    ['hinamori', 'Hina Morita', 'Photographer documenting old hulls.', '[]'],

    ['captota1', 'Captain Ota', 'Skipper of the mail packet.', '[]'],
    ['inspvale', 'Inspector Vale', 'Provincial auditor from the capital.', '[]'],
    ['drchen01', 'Dr. Chen', 'Port physician.', '[]'],
    ['archlin1', 'Archivist Lin', 'Keeper of the 1968 flood register.', '[]'],
  ];

  for (const [id, title, summary, family] of chars) {
    const famLine = family === '[]' ? '' : `family: ${family}\n`;
    const md = `---\nid: ${id}\ntitle: ${title}\nkind: character\nsummary: ${summary}\n${famLine}---\n`;
    await mock.externalCodexEdit(page, `codex/characters/${title}.md`, md);
  }

  const portraits = await page.evaluate(() => {
    const makePortrait = (bg1: string, bg2: string, lantern: string): string => {
      const c = document.createElement('canvas');
      c.width = 240;
      c.height = 240;
      const ctx = c.getContext('2d')!;
      const grad = ctx.createLinearGradient(0, 0, 240, 240);
      grad.addColorStop(0, bg1);
      grad.addColorStop(1, bg2);
      ctx.fillStyle = grad;
      ctx.fillRect(0, 0, 240, 240);
      const glow = ctx.createRadialGradient(178, 66, 4, 178, 66, 90);
      glow.addColorStop(0, lantern);
      glow.addColorStop(1, 'rgba(232,184,120,0)');
      ctx.fillStyle = glow;
      ctx.fillRect(0, 0, 240, 240);
      ctx.fillStyle = 'rgba(28, 22, 18, 0.86)';
      ctx.beginPath();
      ctx.arc(108, 92, 34, 0, Math.PI * 2);
      ctx.fill();
      ctx.beginPath();
      ctx.ellipse(108, 226, 74, 84, 0, Math.PI, 0);
      ctx.fill();
      ctx.fillStyle = lantern;
      ctx.beginPath();
      ctx.arc(178, 66, 10, 0, Math.PI * 2);
      ctx.fill();
      return c.toDataURL('image/png').split(',')[1] ?? '';
    };
    return {
      mara: makePortrait('#3f3028', '#684a39', '#e8b878'),
      sumi: makePortrait('#31383c', '#5b4b3e', '#e0ab66'),
    };
  });

  await mock.externalAsset(page, '_assets/mara-portrait.png', { b64: portraits.mara });
  await mock.externalAsset(page, '_assets/sumi-portrait.png', { b64: portraits.sumi });

  await page.evaluate(async () => {
    const tauri = (window as unknown as {
      __TAURI_INTERNALS__: { invoke: (cmd: string, args: unknown) => Promise<unknown> };
    }).__TAURI_INTERNALS__;

    await tauri.invoke('codex_set', {
      id: 'maraksrg',
      patch: { portrait: '_assets/mara-portrait.png', portrait_focus: [0.46, 0.36] },
    });
    await tauri.invoke('codex_set', {
      id: 'sumiksrg',
      patch: { portrait: '_assets/sumi-portrait.png', portrait_focus: [0.48, 0.36] },
    });

    await tauri.invoke('board_create', {
      name: 'Shiomi Harbour Web',
      nodes: [
        { id: 'g1', type: 'group', x: 24, y: 54, width: 410, height: 422, label: 'Kisaragi Pier House' },
        { id: 'g2', type: 'group', x: 560, y: 54, width: 404, height: 422, label: 'Customs & Slipway' },
        { id: 'n1', type: 'file', x: 46, y: 94, width: 164, height: 176, file: 'codex/characters/Mara Kisaragi.md', kalemId: 'maraksrg' },
        { id: 'n2', type: 'file', x: 246, y: 94, width: 164, height: 176, file: 'codex/characters/Sumi Kisaragi.md', kalemId: 'sumiksrg' },
        { id: 'n3', type: 'file', x: 46, y: 288, width: 164, height: 176, file: 'codex/characters/Yuki Kisaragi.md', kalemId: 'yukikisr' },
        { id: 'n4', type: 'file', x: 584, y: 94, width: 164, height: 176, file: 'codex/characters/Tetsu Morita.md', kalemId: 'tetsmori' },
        { id: 'n5', type: 'file', x: 774, y: 288, width: 164, height: 176, file: 'codex/characters/Kaito Asano.md', kalemId: 'kaitasan' },
        { id: 'n6', type: 'file', x: 246, y: 504, width: 164, height: 176, file: 'codex/characters/Inspector Vale.md', kalemId: 'inspvale' },
        { id: 't1', type: 'text', x: 584, y: 518, width: 236, height: 132, text: '1998 flood manifest has two pages torn out before the slipway inspection.' },
      ],
      edges: [
        { id: 'e1', fromNode: 'n1', toNode: 'n4', kalemKind: 'tension', label: 'disputes berth rights' },
        { id: 'e2', fromNode: 'n1', toNode: 'n5', kalemKind: 'ally', label: 'shares night watch' },
        { id: 'e3', fromNode: 'n2', toNode: 'n4', kalemKind: 'secret', label: 'signed the 1998 waiver' },
        { id: 'e4', fromNode: 'n6', toNode: 't1', kalemKind: 'secret', label: 'auditing missing pages' },
        { id: 'e5', fromNode: 'n3', toNode: 'n5', kalemKind: 'ally', label: 'passes tide signals' },
      ],
    });
  });
}

test.describe('Codex Slice 2 review captures (desktop)', () => {
  test('desktop dark, light, Indonesian & keyboard focus', async ({ page }) => {
    await openSample(page);
    await seed25CastAndBoard(page);

    await page.getByTestId('codex-browse').click();
    await expect(page.getByTestId('codex-view')).toBeVisible();
    await shot(page, '01-cast-tabs-dark');

    await page.getByTestId('codex-tab-family').click();
    await expect(page.getByTestId('family-tree-view')).toBeVisible();
    await expect(page.getByTestId('ft-card').first()).toBeVisible();
    await shot(page, '02-family-kisaragi-dark');

    await page.getByTestId('ft-cluster-pill').filter({ hasText: 'Asano' }).click();
    await expect(page.locator('[data-relation="cousin"]').first()).toBeVisible();
    await shot(page, '03-family-parent-free-dark');

    await page.getByTestId('ft-cluster-pill').filter({ hasText: 'Kisaragi' }).click();
    await page.getByTestId('ft-card').filter({ hasText: 'Mara Kisaragi' }).click();
    await page.getByTestId('ft-unlinked-toggle').click();
    await shot(page, '04-family-focus-and-tray-dark');
    await page.getByTestId('ft-unlinked-toggle').click();
    await page.getByTestId('ft-clear-focus').click();

    await page.getByTestId('ft-fit-all').click();
    await expect(page.getByTestId('ft-overview')).toBeVisible();
    await shot(page, '05-family-fit-all-dark');

    await page.getByTestId('ft-mode-list').click();
    await expect(page.getByTestId('ft-list-view')).toBeVisible();
    await shot(page, '06-family-list-dark');
    await page.getByTestId('ft-mode-canvas').click();
    await page.getByTestId('ft-cluster-pill').filter({ hasText: 'Kisaragi' }).click();

    await page.getByTestId('codex-tab-pinboard').click();
    await expect(page.getByTestId('pinboard-view')).toBeVisible();
    await expect(page.getByTestId('pb-card').first()).toBeVisible();
    await shot(page, '07-pinboard-full-dark');

    await page.getByTestId('pb-card').filter({ hasText: 'Mara Kisaragi' }).click();
    await expect(page.getByTestId('pb-focus-chip')).toBeVisible();
    await shot(page, '08-pinboard-1hop-dark');
    await page.getByTestId('pb-clear-focus').click();

    await page.evaluate(() => document.documentElement.setAttribute('data-theme', 'light'));
    await shot(page, '09-pinboard-full-light');

    await page.getByTestId('codex-tab-family').click();
    await expect(page.getByTestId('family-tree-view')).toBeVisible();
    await shot(page, '10-family-kisaragi-light');

    await page.getByTestId('ft-cluster-pill').filter({ hasText: 'Asano' }).click();
    await shot(page, '11-family-parent-free-light');

    await page.evaluate(() => document.documentElement.setAttribute('data-theme', 'dark'));
    await page.getByTestId('ft-cluster-pill').filter({ hasText: 'Kisaragi' }).click();
    const sumiCard = page.getByTestId('ft-card').filter({ hasText: 'Sumi Kisaragi' });
    await sumiCard.focus();
    await page.keyboard.press('ArrowRight');
    await page.keyboard.press('ArrowLeft');
    await mkdir(outDir(), { recursive: true });
    await page.waitForTimeout(260);
    await page.screenshot({ path: join(outDir(), '24-desktop-keyboard-focus-dark.png'), animations: 'disabled' });

    await page.getByTestId('settings-open').click();
    await expect(page.getByTestId('settings-sheet')).toBeVisible();
    await page.getByTestId('settings-language').locator('input[type="radio"][value="id"]').check();
    await page.keyboard.press('Escape');
    await expect(page.getByTestId('settings-sheet')).toBeHidden();
    await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
    await expect(page.getByTestId('codex-tab-family')).toContainText('Silsilah');
    await shot(page, '23-desktop-id-family-dark');
  });
});

test.describe('Codex Slice 2 review captures (phone portrait)', () => {
  test.use({
    viewport: { width: 412, height: 839 },
    userAgent: 'Mozilla/5.0 (Linux; Android 15; Pixel 7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/147.0.0.0 Mobile Safari/537.36',
    hasTouch: true,
    isMobile: true,
  });

  test('phone portrait dark & light', async ({ page }) => {
    await openMobileSample(page);
    await seed25CastAndBoard(page);
    await openMobileContents(page);
    await page.getByTestId('codex-browse').click();
    await page.getByTestId('codex-tab-family').click();
    await expect(page.getByTestId('family-tree-view')).toBeVisible();
    await shot(page, '12-phone-family-dark');

    await page.getByTestId('ft-unlinked-toggle').click();
    await shot(page, '13-phone-family-tray-dark');
    await page.getByTestId('ft-unlinked-toggle').click();

    await page.getByTestId('codex-tab-pinboard').click();
    await expect(page.getByTestId('pinboard-view')).toBeVisible();
    await shot(page, '14-phone-pinboard-dark');

    await page.evaluate(() => document.documentElement.setAttribute('data-theme', 'light'));
    await shot(page, '15-phone-pinboard-light');
  });
});

test.describe('Codex Slice 2 review captures (phone 360px floor)', () => {
  test.use({
    viewport: { width: 360, height: 800 },
    userAgent: 'Mozilla/5.0 (Linux; Android 15; Pixel 7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/147.0.0.0 Mobile Safari/537.36',
    hasTouch: true,
    isMobile: true,
  });

  test('phone 360px floor family & pin-board', async ({ page }) => {
    await openMobileSample(page);
    await seed25CastAndBoard(page);
    await openMobileContents(page);
    await page.getByTestId('codex-browse').click();
    await page.getByTestId('codex-tab-family').click();
    await expect(page.getByTestId('family-tree-view')).toBeVisible();
    await shot(page, '19-phone-360-family-dark');

    await page.getByTestId('codex-tab-pinboard').click();
    await expect(page.getByTestId('pinboard-view')).toBeVisible();
    await shot(page, '20-phone-360-pinboard-dark');
  });
});

test.describe('Codex Slice 2 review captures (phone landscape)', () => {
  test.use({
    viewport: { width: 839, height: 412 },
    userAgent: 'Mozilla/5.0 (Linux; Android 15; Pixel 7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/147.0.0.0 Mobile Safari/537.36',
    hasTouch: true,
    isMobile: true,
  });

  test('phone landscape family tree', async ({ page }) => {
    await openMobileSample(page);
    await seed25CastAndBoard(page);
    await openMobileContents(page);
    await page.getByTestId('codex-browse').click();
    await page.getByTestId('codex-tab-family').click();
    await expect(page.getByTestId('family-tree-view')).toBeVisible();
    await shot(page, '21-phone-land-family-dark');
  });
});

test.describe('Codex Slice 2 review captures (tablet portrait & landscape)', () => {
  test.use({
    viewport: { width: 825, height: 1318 },
    userAgent: 'Mozilla/5.0 (Linux; Android 16; SM-X800) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/147.0.0.0 Safari/537.36',
    hasTouch: true,
    isMobile: true,
  });

  test('tablet portrait dark & light', async ({ page }) => {
    await openMobileSample(page);
    await seed25CastAndBoard(page);
    await openMobileContents(page);
    await page.getByTestId('codex-browse').click();
    await page.getByTestId('codex-tab-family').click();
    await expect(page.getByTestId('family-tree-view')).toBeVisible();
    await shot(page, '16-tablet-family-dark');

    await page.getByTestId('codex-tab-pinboard').click();
    await expect(page.getByTestId('pinboard-view')).toBeVisible();
    await shot(page, '17-tablet-pinboard-dark');

    await page.evaluate(() => document.documentElement.setAttribute('data-theme', 'light'));
    await shot(page, '18-tablet-pinboard-light');
  });
});

test.describe('Codex Slice 2 review captures (tablet landscape)', () => {
  test.use({
    viewport: { width: 1318, height: 825 },
    userAgent: 'Mozilla/5.0 (Linux; Android 16; SM-X800) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/147.0.0.0 Safari/537.36',
    hasTouch: true,
    isMobile: true,
  });

  test('tablet landscape pin-board', async ({ page }) => {
    await openMobileSample(page);
    await seed25CastAndBoard(page);
    await openMobileContents(page);
    await page.getByTestId('codex-browse').click();
    await page.getByTestId('codex-tab-pinboard').click();
    await expect(page.getByTestId('pinboard-view')).toBeVisible();
    await shot(page, '22-tablet-land-pinboard-dark');
  });
});
