import type { Page } from '@playwright/test';

import { expect, test } from '../fixtures';
import { gotoWelcome, openSample, ui } from '../helpers/ui';

async function findCurlyRoundedBorders(page: Page): Promise<string[]> {
  return page.evaluate(() => {
    const bad: string[] = [];
    for (const el of document.querySelectorAll('*')) {
      const st = getComputedStyle(el);
      if (st.display === 'none' || st.visibility === 'hidden') continue;
      const rad = Math.max(
        parseFloat(st.borderTopLeftRadius) || 0,
        parseFloat(st.borderTopRightRadius) || 0,
        parseFloat(st.borderBottomRightRadius) || 0,
        parseFloat(st.borderBottomLeftRadius) || 0,
      );
      if (rad < 2) continue;
      const r = el.getBoundingClientRect();
      if (r.width === 0 || r.height === 0) continue;
      const bs = st.boxShadow;
      if (bs && bs !== 'none' && bs.includes('inset')) {
        for (const layer of bs.split(/,(?![^()]*\))/)) {
          if (!layer.includes('inset')) continue;
          let stripped = layer.replace(/\binset\b/gi, '');
          let prev = '';
          while (stripped !== prev) {
            prev = stripped;
            stripped = stripped.replace(/(?:oklch|oklab|lch|lab|color-mix|color|rgba?|hsla?)\([^()]*\)/gi, '');
          }
          stripped = stripped.replace(/#[0-9a-f]{3,8}\b/gi, '').trim();
          const nums = stripped.split(/\s+/).map((n) => parseFloat(n)).filter((n) => !Number.isNaN(n));
          const [ox = 0, oy = 0, blur = 0] = nums;
          if ((ox !== 0 || oy !== 0) && Math.abs(blur) <= 1) {
            const isSubtleAchromatic = /(?:rgb\(255,\s*255,\s*255|rgba\(255,\s*255,\s*255|oklch\(\s*1\s+0\s+0\b|oklch\(\s*0\.9999)/i.test(layer) && Math.abs(ox) <= 1 && Math.abs(oy) <= 1;
            if (!isSubtleAchromatic) {
              bad.push(`${el.tagName.toLowerCase()}[data-testid="${(el as HTMLElement).dataset.testid ?? ''}"] (r=${rad}): ${layer.trim()}`);
            }
          }
        }
      }
      const sides: ['Left' | 'Right' | 'Top' | 'Bottom', number, string][] = [
        ['Left', parseFloat(st.borderLeftWidth) || 0, st.borderLeftColor],
        ['Right', parseFloat(st.borderRightWidth) || 0, st.borderRightColor],
        ['Bottom', parseFloat(st.borderBottomWidth) || 0, st.borderBottomColor],
        ['Top', parseFloat(st.borderTopWidth) || 0, st.borderTopColor],
      ];
      const tag = el.tagName.toLowerCase();
      for (const [side, w, color] of sides) {
        if (w < 2) continue;
        if (color === 'rgba(0, 0, 0, 0)' || color === 'transparent') continue;
        if (side === 'Bottom' && tag === 'kbd') continue;
        if (side === 'Top' && rad < 4) continue;
        const other = sides.filter(([s]) => s !== side).map(([, bw]) => bw);
        if (other.every((bw) => bw < w)) {
          bad.push(`${tag}[data-testid="${(el as HTMLElement).dataset.testid ?? ''}"] (r=${rad}): thick border${side}=${w}px`);
        }
      }
    }
    return bad;
  });
}

async function checkNoCurlyInsetShadows(page: Page, where: string) {
  expect(await findCurlyRoundedBorders(page), `${where}: no rounded element has a one-sided inset accent shadow or thick curved border`).toEqual([]);
}

async function checkNoStrandedHeaderControls(page: Page, where: string, maxOffset = 1000) {
  const offenders = await page.evaluate((limit) => {
    const main = document.querySelector('main');
    if (!main) return [];
    const mainRect = main.getBoundingClientRect();
    const bad: string[] = [];
    for (const el of main.querySelectorAll<HTMLElement>('button, input, select, [role="tab"]')) {
      if (el.closest('aside, table, [role="grid"], [data-testid="names-list"], [data-testid="outliner-grid"]')) continue;
      const st = getComputedStyle(el);
      if (st.display === 'none' || st.visibility === 'hidden') continue;
      const r = el.getBoundingClientRect();
      if (r.width === 0 || r.height === 0) continue;
      if (r.top > 220) continue;
      const offset = Math.round(r.left - mainRect.left);
      if (offset > limit) {
        const label = (el.textContent || el.getAttribute('aria-label') || el.dataset.testid || '').replace(/\s+/g, ' ').trim().slice(0, 40);
        bad.push(`${el.tagName.toLowerCase()}[data-testid="${el.dataset.testid ?? ''}"] "${label}" at +${offset}px`);
      }
    }
    return bad;
  }, maxOffset);
  expect(offenders, `${where}: no header/toolbar control stranded past +${maxOffset}px on 1920px`).toEqual([]);
}

async function checkHeaderAlignment(page: Page, scopeTestId: string, switchTestId?: string, titleActionTestId?: string) {
  const scope = page.getByTestId(scopeTestId);
  const kicker = scope.locator('.room-kicker').first();
  await expect(kicker).toBeVisible();
  const kr = (await kicker.boundingBox())!;
  if (switchTestId) {
    const sw = scope.getByTestId(switchTestId);
    await expect(sw).toBeVisible();
    const sr = (await sw.boundingBox())!;
    const kMid = kr.y + kr.height / 2;
    const sMid = sr.y + sr.height / 2;
    expect(Math.abs(kMid - sMid), `${scopeTestId}: RoomSwitch vertically centered with kicker`).toBeLessThanOrEqual(2);
  }
  if (titleActionTestId) {
    const h1 = scope.locator('h1.room-title').first();
    const act = scope.getByTestId(titleActionTestId);
    await expect(h1).toBeVisible();
    await expect(act).toBeVisible();
    const hr = (await h1.boundingBox())!;
    const ar = (await act.boundingBox())!;
    const hMid = hr.y + hr.height / 2;
    const aMid = ar.y + ar.height / 2;
    expect(Math.abs(hMid - aMid), `${scopeTestId}: ${titleActionTestId} vertically centered with H1`).toBeLessThanOrEqual(5);
  }
}

async function checkIconButtonsAligned(page: Page, where: string) {
  const offenders = await page.evaluate(() => {
    const main = document.querySelector('main');
    if (!main) return [];
    const bad: string[] = [];
    for (const btn of main.querySelectorAll<HTMLButtonElement>('button')) {
      const st = getComputedStyle(btn);
      if (st.display === 'none' || st.visibility === 'hidden') continue;
      const br = btn.getBoundingClientRect();
      if (br.width === 0 || br.height === 0) continue;
      if (st.flexDirection === 'column' || st.flexDirection === 'column-reverse') continue;
      const svg = btn.querySelector('svg');
      if (!svg) continue;
      const sr = svg.getBoundingClientRect();
      if (sr.width === 0 || sr.height === 0) continue;
      const walker = document.createTreeWalker(btn, NodeFilter.SHOW_TEXT);
      let textRect: DOMRect | null = null;
      let node: Node | null;
      while ((node = walker.nextNode())) {
        const t = node.textContent?.trim();
        if (!t) continue;
        const parent = node.parentElement;
        if (parent?.closest('.visually-hidden')) continue;
        const range = document.createRange();
        range.selectNodeContents(node);
        const r = range.getBoundingClientRect();
        if (r.width > 0 && r.height > 0) {
          textRect = r;
          break;
        }
      }
      if (!textRect) continue;
      const svgMid = sr.top + sr.height / 2;
      const txtMid = textRect.top + textRect.height / 2;
      const dy = Math.abs(svgMid - txtMid);
      const gap = sr.right <= textRect.left + 1 ? textRect.left - sr.right : textRect.right <= sr.left + 1 ? sr.left - textRect.right : 99;
      if (dy > 3 || gap < 3) {
        const label = (btn.textContent || btn.dataset.testid || '').replace(/\s+/g, ' ').trim().slice(0, 40);
        bad.push(`button[data-testid="${btn.dataset.testid ?? ''}"] "${label}" dy=${dy.toFixed(1)}px gap=${gap.toFixed(1)}px`);
      }
    }
    return bad;
  });
  expect(offenders, `${where}: icon+text buttons have vertically centered icons and >=3px gap`).toEqual([]);
}

async function boxOf(page: Page, testid: string) {
  const el = page.getByTestId(testid);
  await expect(el).toBeVisible();
  return (await el.boundingBox())!;
}

test.describe('wide desktop (1920x1080) and empty-book ergonomics', () => {
  test.use({ viewport: { width: 1920, height: 1080 } });

  test('switching Spine rooms closes Search cleanly (no stuck Search or dual-lit Spine)', async ({ page }) => {
    await gotoWelcome(page);
    const u = ui(page);
    await u.welcomeTitle.fill('Sunbreaker');
    await u.welcomeCreate.click();
    await expect(u.write).toBeVisible();

    await u.spineSearch.click();
    await expect(u.search.panel).toBeVisible();
    await expect(u.spineSearch).toHaveAttribute('aria-pressed', 'true');

    await u.spineRoom('board').click();
    await expect(u.corkboard).toBeVisible();
    await expect(u.search.panel).toBeHidden();
    await expect(u.spineSearch).toHaveAttribute('aria-pressed', 'false');
    await expect(u.spineRoom('board')).toHaveAttribute('aria-current', 'page');
    await expect(u.spineCurrentRoom).toHaveCount(1);

    await u.spineSearch.click();
    await expect(u.search.panel).toBeVisible();
    await expect(u.search.input).toBeFocused();
    await page.keyboard.press('Control+6');
    await expect(u.search.panel).toBeHidden();
    await expect(u.spineSearch).toHaveAttribute('aria-pressed', 'false');
    await expect(u.spineRoom('codex')).toHaveAttribute('aria-current', 'page');
    await expect(page.getByTestId('cast-new')).toBeFocused();

    await u.spineSearch.click();
    await expect(u.search.panel).toBeVisible();
    await expect(u.search.input).toBeFocused();
    await page.keyboard.press('Control+1');
    await expect(u.search.panel).toBeHidden();
    await expect(u.spineSearch).toHaveAttribute('aria-pressed', 'false');
    await expect(u.spineRoom('write')).toHaveAttribute('aria-current', 'page');
    await expect(page.locator('[data-testid="editor-empty-book"] button').first()).toBeFocused();

    await page.evaluate(() => {
      const probe = document.createElement('div');
      probe.dataset.testid = 'curly-border-probe';
      probe.style.cssText = 'position:fixed;top:0;left:0;width:40px;height:20px;border-radius:4px;border:1px solid #333;border-left:3px solid red;box-shadow:none;';
      document.body.appendChild(probe);
    });
    expect(await findCurlyRoundedBorders(page)).toEqual(['div[data-testid="curly-border-probe"] (r=4): thick borderLeft=3px']);
    await page.evaluate(() => document.querySelector('[data-testid="curly-border-probe"]')?.remove());
  });

  test('empty book at 1920x1080: left-anchored switches, zero-jump sub-rooms, no far-right stranded actions, no curly inset borders', async ({ page }) => {
    await gotoWelcome(page);
    const u = ui(page);
    await u.welcomeTitle.fill('Sunbreaker');
    await u.welcomeCreate.click();
    await expect(u.write).toBeVisible();

    const mainLeft = (await page.locator('main').boundingBox())!.x;
    await checkNoCurlyInsetShadows(page, 'empty write');

    await u.spineRoom('board').click();
    await expect(u.corkboard).toBeVisible();
    const boardSw = await boxOf(page, 'room-switch-board');
    expect(boardSw.x - mainLeft, 'Board switch stays left-anchored').toBeLessThan(420);
    await checkHeaderAlignment(page, 'corkboard', 'room-switch-board');
    const boardTotal = await boxOf(page, 'board-total');
    expect(Math.abs((boardTotal.y + boardTotal.height / 2) - (boardSw.y + boardSw.height / 2)), 'Board count shares kicker row with RoomSwitch').toBeLessThanOrEqual(3);
    await checkNoCurlyInsetShadows(page, 'empty corkboard');

    await u.boardSwitch('outliner').click();
    await expect(u.outliner).toBeVisible();
    const outSw = await boxOf(page, 'room-switch-board');
    expect(Math.abs(outSw.x - boardSw.x), 'Outliner switch x matches Corkboard').toBeLessThanOrEqual(2);
    expect(Math.abs(outSw.y - boardSw.y), 'Outliner switch y matches Corkboard').toBeLessThanOrEqual(2);
    const outCols = await boxOf(page, 'outliner-columns');
    expect(outCols.x - mainLeft, 'Outliner Columns button not stranded far right').toBeLessThan(900);
    await checkHeaderAlignment(page, 'outliner', 'room-switch-board', 'outliner-columns');
    await checkNoStrandedHeaderControls(page, 'empty outliner');

    await u.columnsButton.click();
    const colMenu = (await u.columnsMenu.boundingBox())!;
    expect(colMenu.x, 'Outliner ColumnMenu stays inside main left edge').toBeGreaterThanOrEqual(mainLeft);
    await u.fieldNew.click();
    const formBox = (await u.fieldForm.boundingBox())!;
    expect(formBox.x, 'Outliner FieldForm stays inside main left edge').toBeGreaterThanOrEqual(mainLeft);
    await page.keyboard.press('Escape');

    await u.spineRoom('plot').click();
    await expect(page.getByTestId('plot-view')).toBeVisible();
    const plotSw = await boxOf(page, 'plan-switch');
    const plotGuide = await boxOf(page, 'plot-guide-open');
    expect(plotSw.x - mainLeft, 'Plot switch stays left-anchored').toBeLessThan(420);
    await checkHeaderAlignment(page, 'plot-view', 'plan-switch');
    const addPlotline = await boxOf(page, 'plot-add-plotline');
    expect(addPlotline.x - mainLeft, 'Empty Plot + Plotline not stranded far right').toBeLessThan(420);
    await checkNoCurlyInsetShadows(page, 'empty plot');
    await checkNoStrandedHeaderControls(page, 'empty plot');

    await page.getByTestId('plot-plan').click();
    await expect(page.getByTestId('plan-view')).toBeVisible();
    const planSw = await boxOf(page, 'plan-switch');
    const planGuide = await boxOf(page, 'plan-guide-open');
    expect(Math.abs(planSw.x - plotSw.x), 'Plan switch x matches Grid').toBeLessThanOrEqual(2);
    expect(Math.abs(planSw.y - plotSw.y), 'Plan switch y matches Grid').toBeLessThanOrEqual(2);
    expect(Math.abs(planGuide.x - plotGuide.x), 'Plan guide x matches Grid').toBeLessThanOrEqual(2);
    const planKicker = (await page.getByTestId('plan-view').locator('.room-kicker').boundingBox())!;
    const planRail = await boxOf(page, 'plan-rail');
    expect(Math.abs(planRail.x - planKicker.x), 'Plan content rail left-aligns with room kicker').toBeLessThanOrEqual(2);
    await checkHeaderAlignment(page, 'plan-view', 'plan-switch');
    await checkNoStrandedHeaderControls(page, 'empty plan');

    await page.getByTestId('plot-timeline').click();
    await expect(page.getByTestId('timeline-view')).toBeVisible();
    const tlSw = await boxOf(page, 'plan-switch');
    const tlGuide = await boxOf(page, 'timeline-guide-toggle');
    expect(Math.abs(tlSw.x - plotSw.x), 'Timeline switch x matches Grid').toBeLessThanOrEqual(2);
    expect(Math.abs(tlSw.y - plotSw.y), 'Timeline switch y matches Grid').toBeLessThanOrEqual(2);
    expect(Math.abs(tlGuide.x - plotGuide.x), 'Timeline guide x matches Grid/Plan').toBeLessThanOrEqual(2);
    expect(Math.abs(tlGuide.y - plotGuide.y), 'Timeline guide y matches Grid/Plan').toBeLessThanOrEqual(2);
    await checkHeaderAlignment(page, 'timeline-view', 'plan-switch', 'timeline-cal-trigger');
    const addEvent = await boxOf(page, 'timeline-add-toggle');
    expect(addEvent.x - mainLeft, 'Timeline Add event stays within left reading zone').toBeLessThan(900);
    await checkNoStrandedHeaderControls(page, 'empty timeline');

    await u.spineRoom('codex').click();
    await expect(page.getByTestId('codex-view')).toBeVisible();
    const castSw = await boxOf(page, 'codex-switch');
    expect(castSw.x - mainLeft, 'Codex switch stays left-anchored').toBeLessThan(420);
    const newEntry = await boxOf(page, 'cast-new');
    expect(newEntry.x - mainLeft, 'Codex + New entry stays near title').toBeLessThan(650);
    await checkHeaderAlignment(page, 'codex-view', 'codex-switch', 'cast-new');
    const codexKickerX = (await page.getByTestId('codex-view').locator('.room-kicker').first().boundingBox())!.x;
    const castEmptyBox = (await page.locator('[data-testid="cast-empty"] p').boundingBox())!;
    expect(castEmptyBox.y, 'Cast & world empty state stays near top below toolbar').toBeLessThan(340);
    expect(Math.abs(castEmptyBox.x - codexKickerX), 'Cast & world empty state left-aligns with room kicker').toBeLessThanOrEqual(2);
    await checkIconButtonsAligned(page, 'empty codex cast');
    await checkNoCurlyInsetShadows(page, 'empty codex cast');
    await checkNoStrandedHeaderControls(page, 'empty codex cast');

    await page.getByTestId('codex-tab-family').click();
    await expect(page.getByTestId('family-tree-view')).toBeVisible();
    const famSw = await boxOf(page, 'codex-switch');
    expect(Math.abs(famSw.x - castSw.x), 'Family switch x matches Cast').toBeLessThanOrEqual(2);
    expect(Math.abs(famSw.y - castSw.y), 'Family switch y matches Cast').toBeLessThanOrEqual(2);
    await checkHeaderAlignment(page, 'codex-view', 'codex-switch', 'cast-new');
    const ftMode = await boxOf(page, 'ft-mode-canvas');
    expect(ftMode.x - mainLeft, 'Family tree toolbar stays left-anchored').toBeLessThan(650);
    const ftEmptyBox = (await page.locator('[data-testid="ft-empty"] h2').boundingBox())!;
    expect(Math.abs(ftEmptyBox.y - castEmptyBox.y), 'Family tree empty state aligns vertically with Cast & world').toBeLessThanOrEqual(24);
    expect(Math.abs(ftEmptyBox.x - codexKickerX), 'Family tree empty state left-aligns with room kicker').toBeLessThanOrEqual(2);
    await checkIconButtonsAligned(page, 'empty family tree');
    await checkNoStrandedHeaderControls(page, 'empty family tree');

    await page.getByTestId('codex-tab-pinboard').click();
    await expect(page.getByTestId('pinboard-view')).toBeVisible();
    const pbSw = await boxOf(page, 'codex-switch');
    expect(Math.abs(pbSw.x - castSw.x), 'Pin-board switch x matches Cast').toBeLessThanOrEqual(2);
    expect(Math.abs(pbSw.y - castSw.y), 'Pin-board switch y matches Cast').toBeLessThanOrEqual(2);
    await checkHeaderAlignment(page, 'codex-view', 'codex-switch', 'cast-new');
    const pbNew = await boxOf(page, 'pb-new-board');
    expect(pbNew.x - mainLeft, 'Pin-board + New board stays left-anchored').toBeLessThan(420);
    const pbEmptyBox = (await page.locator('[data-testid="pb-empty"] h2').boundingBox())!;
    expect(Math.abs(pbEmptyBox.y - castEmptyBox.y), 'Pin-board empty state aligns vertically with Cast & world').toBeLessThanOrEqual(24);
    expect(Math.abs(pbEmptyBox.x - codexKickerX), 'Pin-board empty state left-aligns with room kicker').toBeLessThanOrEqual(2);
    await checkIconButtonsAligned(page, 'empty pin-board');
    await checkNoStrandedHeaderControls(page, 'empty pin-board');

    await page.getByTestId('cast-names-open').click();
    await expect(page.getByTestId('names-view')).toBeVisible();
    const namesSw = await boxOf(page, 'codex-switch');
    expect(Math.abs(namesSw.x - castSw.x), 'Names switch x matches Cast').toBeLessThanOrEqual(2);
    expect(Math.abs(namesSw.y - castSw.y), 'Names switch y matches Cast').toBeLessThanOrEqual(2);
    await checkHeaderAlignment(page, 'names-view', 'codex-switch', 'names-generate');
    const genBtn = await boxOf(page, 'names-generate');
    expect(genBtn.x - mainLeft, 'Names New list stays near title').toBeLessThan(650);
    await checkNoStrandedHeaderControls(page, 'empty names');

    await u.spineRoom('history').click();
    await expect(u.historyView).toBeVisible();
    const snapBtn = await boxOf(page, 'snapshot-take');
    expect(snapBtn.x - mainLeft, 'History Take snapshot stays near title').toBeLessThan(700);
    await checkHeaderAlignment(page, 'history-view', undefined, 'snapshot-take');
    await checkNoCurlyInsetShadows(page, 'empty history');
    await checkNoStrandedHeaderControls(page, 'empty history');
  });

  test('populated book at 1920x1080: folder cards, plot toolbar, codex toolbar have no curly borders or far-right sprawl', async ({ page }) => {
    const u = await openSample(page);
    const mainLeft = (await page.locator('main').boundingBox())!.x;

    await u.spineRoom('board').click();
    await expect(u.corkboard).toBeVisible();
    await checkNoCurlyInsetShadows(page, 'populated corkboard');

    await u.spineRoom('plot').click();
    await expect(page.getByTestId('plot-view')).toBeVisible();
    const addPlotline = await boxOf(page, 'plot-add-plotline');
    expect(addPlotline.x - mainLeft, 'Populated Plot + Plotline stays within left reading zone').toBeLessThan(900);
    await checkNoCurlyInsetShadows(page, 'populated plot');

    await u.spineRoom('codex').click();
    await expect(page.getByTestId('codex-view')).toBeVisible();
    const layoutGrid = await boxOf(page, 'cast-layout-grid');
    expect(layoutGrid.x - mainLeft, 'Codex layout toggle stays beside filter pills').toBeLessThan(950);
    await checkIconButtonsAligned(page, 'populated codex');
    await checkNoCurlyInsetShadows(page, 'populated codex');

    await u.spineRoom('history').click();
    await expect(u.historyView).toBeVisible();
    const dayHead = u.historyView.locator('.dayh').first();
    await expect(dayHead).toBeVisible();
    const dayBox = (await dayHead.boundingBox())!;
    const hint = u.historyView.locator('.compare-col > .hint');
    if (await hint.isVisible()) {
      const hintBox = (await hint.boundingBox())!;
      expect(Math.abs(hintBox.y - dayBox.y), 'History choose-version hint aligns with first date header y').toBeLessThanOrEqual(4);
    }
    const restoreBtn = page.getByTestId('restore-version');
    if (await restoreBtn.isVisible()) {
      const rBox = (await restoreBtn.boundingBox())!;
      expect(rBox.x - mainLeft, 'History Restore button stays near version heading').toBeLessThan(950);
    }
    await checkIconButtonsAligned(page, 'populated history');
  });
});
