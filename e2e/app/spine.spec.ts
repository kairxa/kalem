import type { Page } from '@playwright/test';

import { expect, test } from '../fixtures';
import { axe } from '../helpers/axe';
import { expectedBeats, plotInfo } from '../helpers/plot';
import { appCalls, callsSince, ipcMark, mock, waitForIpc } from '../helpers/ipc';
import { bookmarkPlace, cardTitles, expectedPosition, markedSection, openEntry, openResearch, openSample, openScene, openSearch, revealContentsSection, setCaret, showView, ui } from '../helpers/ui';

const scroller = (page: Page) => page.getByTestId('contents').locator('[data-sortable-scroll]');

async function scrollContents(page: Page, to: 'top' | 'bottom' | string) {
  await scroller(page).evaluate((el, where) => {
    if (where === 'top') el.scrollTop = 0;
    else if (where === 'bottom') el.scrollTop = el.scrollHeight;
    else {
      const h = document.getElementById(where)!;
      el.scrollTop += h.getBoundingClientRect().top - el.getBoundingClientRect().top - 4;
    }
  }, to);
}

test.describe('the lantern mark after a tile, on a sheet that cannot scroll (P1 #10)', () => {
  test.use({ viewport: { width: 1440, height: 1080 } });

  test('opening a scene, choosing a row or switching view gives the mark back to the scroll position', async ({ page }) => {
    const u = await openSample(page);
    await openScene(page, 'Platform at Dusk');
    expect(await scroller(page).evaluate((el) => el.scrollHeight <= el.clientHeight)).toBe(true);
    await u.spineTile('trash').click();
    await expect.poll(() => markedSection(page)).toBe('trash');
    await openScene(page, 'Cap Pos');
    await expect.poll(() => markedSection(page)).toBe('manuscript');
    await u.editor.click();
    await page.keyboard.type(' Sedikit lagi.', { delay: 10 });
    await expect(u.saveState).toHaveAttribute('data-state', 'saved', { timeout: 6000 });
    expect(await markedSection(page)).toBe('manuscript');
    await u.spineTile('trash').click();
    await expect.poll(() => markedSection(page)).toBe('trash');
    await showView(page, 'corkboard');
    await expect.poll(() => markedSection(page)).toBe('manuscript');
    await u.spineTile('collections').click();
    await expect.poll(() => markedSection(page)).toBe('collections');
    await showView(page, 'write');
    await expect.poll(() => markedSection(page)).toBe('manuscript');
    await u.spineTile('collections').click();
    await u.collectionRow('Scenes with Kai').click();
    await expect.poll(() => cardTitles(page)).toEqual(['Cap Pos', 'Kai Returns']);
    expect(await markedSection(page)).toBe('collections');
    await showView(page, 'write');
    await expect.poll(() => markedSection(page)).toBe('manuscript');
    await u.spineTile('trash').click();
    await page.waitForTimeout(300);
    expect(await markedSection(page)).toBe('trash');
  });
});

test.describe('the lantern mark (P1 #10)', () => {
  test.use({ mockConfig: { seed: 'board' } });

  test('with Contents open it follows the scroll position, one tile at a time, with no IPC', async ({ page }) => {
    await openSample(page);
    expect(await markedSection(page)).toBe('manuscript');
    const mark = await ipcMark(page);
    const max = await scroller(page).evaluate((el) => el.scrollHeight - el.clientHeight);
    expect(max).toBeGreaterThan(1000);
    const seen = await scroller(page).evaluate(async (el, m) => {
      const positions = [0, ...[...Array(101).keys()].map((k) => Math.max(0, m - 1600 + k * 16))];
      const frame = () => new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r)));
      const out: string[] = [];
      for (const top of [...positions, ...positions.slice().reverse()]) {
        el.scrollTop = top;
        await frame();
        const marked = [...document.querySelectorAll('[aria-current="true"][data-testid^="contents-jump-"]')].map((t) => t.getAttribute('data-testid')!.slice('contents-jump-'.length));
        const s = marked.length === 1 ? marked[0] : `${marked.length} marks`;
        if (out.at(-1) !== s) out.push(s);
      }
      return out;
    }, max);
    expect(seen).toEqual(['manuscript', 'codex', 'research', 'collections', 'trash', 'collections', 'research', 'codex', 'manuscript']);
    expect(await appCalls(page, mark)).toEqual([]);
  });

  test('tile clicks scroll there and mark it', async ({ page }) => {
    const u = await openSample(page);
    const mark = await ipcMark(page);
    for (const s of ['codex', 'research', 'collections', 'trash', 'manuscript'] as const) {
      await u.spineTile(s).click();
      await expect.poll(() => markedSection(page)).toBe(s);
      if (s !== 'manuscript') {
        const clearance = await page.locator(`#contents-${s}`).evaluate((h) => {
          const sc = h.closest('[data-sortable-scroll]')!.getBoundingClientRect();
          const jump = document.querySelector('[data-testid="contents-jump"]')!.getBoundingClientRect();
          const r = h.getBoundingClientRect();
          return { inView: r.top >= sc.top - 1 && r.top < sc.bottom, clearsJump: r.top >= jump.bottom - 1 };
        });
        expect(clearance.inView, `${s}: its heading is in view`).toBe(true);
        expect(clearance.clearsJump, `${s}: its heading clears the sticky quick-jump strip`).toBe(true);
      } else expect(await scroller(page).evaluate((el) => el.scrollTop)).toBe(0);
    }
    expect(await appCalls(page, mark)).toEqual([]);
  });

  test('active spine room follows the desk; Research leaves no room marked and room switches close Search', async ({ page }) => {
    const u = await openSample(page);
    await openScene(page, 'Platform at Dusk');
    await expect(u.spineRoom('write')).toHaveAttribute('aria-current', 'page');
    await expect(u.spineCurrentRoom).toHaveCount(1);
    await openSearch(page);
    await expect(u.spineSearch).toHaveAttribute('aria-pressed', 'true');
    await expect(u.spineRoom('write')).toHaveAttribute('aria-current', 'page');
    await showView(page, 'history');
    await expect(u.spineRoom('history')).toHaveAttribute('aria-current', 'page');
    await expect(u.spineCurrentRoom).toHaveCount(1);
    await expect(u.search.panel).toBeHidden();
    await expect(u.spineSearch).toHaveAttribute('aria-pressed', 'false');
    await showView(page, 'write');
    await expect(u.spineRoom('write')).toHaveAttribute('aria-current', 'page');
    await openSearch(page);
    await expect(u.search.panel).toBeVisible();
    await u.spineSearch.click();
    await expect(u.search.panel).toBeHidden();
    await u.collectionRow('Needs revision').click();
    await expect(u.corkboard).toBeVisible();
    await expect(u.spineRoom('board')).toHaveAttribute('aria-current', 'page');
    await openEntry(page, 'Tokio');
    await expect(u.spineRoom('codex')).toHaveAttribute('aria-current', 'page');
    await expect(u.spineCurrentRoom).toHaveCount(1);
  });

  test('trashing the open scene with Contents folded keeps exactly one room mark', async ({ page }) => {
    const u = await openSample(page);
    await openScene(page, 'Cap Pos');
    await page.getByRole('treeitem').filter({ hasText: 'Cap Pos' }).hover();
    await u.nodeMenu('Cap Pos').click();
    await page.getByTestId('binder-menu-trash').click();
    await waitForIpc(page, 'node_trash');
    await page.keyboard.press('Control+Backslash');
    await expect(u.contentsToggle).toHaveAttribute('aria-expanded', 'false');
    await expect(u.spineCurrentRoom).toHaveCount(1);
    await expect(u.spineRoom('write')).toHaveAttribute('aria-current', 'page');
  });
});

test.describe('the quick-jump strip and Research (M6b #14)', () => {
  test.use({ mockConfig: { seed: 'research' } });

  test('the Research jump pill is marked at the scroll positions where its heading is the last above the reading line, and only one pill is marked', async ({ page }) => {
    const u = await openSample(page);
    for (let i = 0; i < 40; i++) await mock.externalAdd(page, 'Chapter 1: The Last Ferry', `Spare scene ${i + 1}`, 'Words.\n');
    await expect(u.node('Spare scene 40')).toBeAttached();
    const max = await scroller(page).evaluate((el) => el.scrollHeight - el.clientHeight);
    expect(max).toBeGreaterThan(800);
    const seen = await scroller(page).evaluate(async (el, m) => {
      const frame = () => new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r)));
      const out: string[] = [];
      for (let top = m; top >= 0; top -= 12) {
        el.scrollTop = top;
        await frame();
        const marked = [...document.querySelectorAll('[aria-current="true"][data-testid^="contents-jump-"]')].map((t) => t.getAttribute('data-testid')!.slice('contents-jump-'.length));
        const s = marked.length === 1 ? marked[0] : `${marked.length} marks`;
        if (out.at(-1) !== s) out.push(s);
      }
      return out;
    }, max);
    expect(seen).toEqual(['trash', 'collections', 'research', 'codex', 'manuscript']);
    await scroller(page).evaluate(async (el) => {
      const frame = () => new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r)));
      for (let top = el.scrollHeight; top >= 0; top -= 12) {
        el.scrollTop = top;
        await frame();
        if (document.querySelector('[data-testid="contents-jump-research"][aria-current="true"]')) return;
      }
    });
    await expect(u.spineResearch).toHaveAttribute('aria-current', 'true');
    await expect(u.spineMarked).toHaveCount(1);
  });

  test('a research file leaves no room marked; a research note in Write marks Write', async ({ page }) => {
    const u = await openSample(page);
    await openResearch(page, 'Shiomi map');
    await expect(u.research.image).toBeVisible();
    await expect(u.spineCurrentRoom).toHaveCount(0);
    await openResearch(page, 'Lantern festival notes');
    await expect(u.research.desk).toBeVisible();
    await expect(u.spineRoom('write')).toHaveAttribute('aria-current', 'page');
    await expect(u.spineCurrentRoom).toHaveCount(1);
  });

  test('unfolding Contents and jumping to Research scrolls there with no IPC', async ({ page }) => {
    const u = await openSample(page);
    await page.keyboard.press('Control+Backslash');
    await expect(u.contentsToggle).toHaveAttribute('aria-expanded', 'false');
    const mark = await ipcMark(page);
    await revealContentsSection(page, 'research');
    await expect(u.contentsToggle).toHaveAttribute('aria-expanded', 'true');
    await expect(u.research.section).toBeInViewport();
    await expect.poll(() => markedSection(page)).toBe('research');
    expect(await appCalls(page, mark)).toEqual([]);
  });

  test('axe: the spine and Contents quick-jump strip stay clean', async ({ page }) => {
    const u = await openSample(page);
    await expect(u.spineResearch).toBeVisible();
    await expect(u.spineResearch).toHaveAccessibleName(/./);
    expect(await axe(page, 'nav.spine')).toEqual([]);
    expect(await axe(page, '[data-testid="contents-jump"]')).toEqual([]);
  });
});

const CONTENTS_SECTIONS = ['manuscript', 'codex', 'research', 'collections', 'trash'] as const;
const heading = (page: Page, s: string) => page.locator(`[data-section-head="${s}"]`);
const flashing = (page: Page) => page.locator('[data-flash]');
const flashAnimations = (page: Page) =>
  flashing(page).evaluate((row) => row.getAnimations().map((a) => ({ name: (a as CSSAnimation).animationName, ms: Number(a.effect?.getComputedTiming().duration) })));
const scrollTop = (page: Page) => scroller(page).evaluate((el) => el.scrollTop);

test.describe('a tile answers every click: its heading is washed and focused (fix)', { tag: '@motion' }, () => {
  test.use({ viewport: { width: 1440, height: 1080 } });

  test('each tile washes its heading for half a second and focuses it, with no scroll and no IPC', async ({ page }) => {
    const u = await openSample(page);
    expect(await scroller(page).evaluate((el) => el.scrollHeight <= el.clientHeight)).toBe(true);
    const mark = await ipcMark(page);
    for (const s of CONTENTS_SECTIONS) {
      await u.spineTile(s).click();
      await expect(heading(page, s), `${s}: its heading takes the focus`).toBeFocused();
      await expect(flashing(page)).toHaveCount(1);
      expect(await flashing(page).evaluate((row, sec) => row.contains(document.querySelector(`[data-section-head="${sec}"]`)), s), `${s}: the wash is on its heading's row`).toBe(true);
      expect(await flashAnimations(page)).toEqual([{ name: 'section-flash', ms: 500 }]);
      await expect(flashing(page), `${s}: the wash clears`).toHaveCount(0, { timeout: 2000 });
      await expect(heading(page, s)).toBeFocused();
      expect(await markedSection(page)).toBe(s);
      expect(await scrollTop(page), `${s}: the sheet did not move`).toBe(0);
    }
    expect(await appCalls(page, mark)).toEqual([]);
  });

  test('a second click restarts the wash; a mouse click shows no focus ring, Enter does', async ({ page }) => {
    const u = await openSample(page);
    await u.spineTile('codex').click();
    await expect(flashing(page)).toHaveCount(1);
    await page.waitForTimeout(300);
    await u.spineTile('codex').click();
    await expect(flashing(page)).toHaveCount(1);
    const restarted = await flashing(page).evaluate((row) => Number(row.getAnimations()[0]?.currentTime ?? 1e9));
    expect(restarted).toBeLessThan(250);
    expect(await heading(page, 'codex').evaluate((h) => h.matches(':focus-visible'))).toBe(false);
    await u.spineTile('trash').focus();
    await page.keyboard.press('Enter');
    await expect(heading(page, 'trash')).toBeFocused();
    expect(await heading(page, 'trash').evaluate((h) => h.matches(':focus-visible'))).toBe(true);
    await expect(flashing(page)).toHaveCount(1);
    await page.keyboard.press('Shift+Tab');
    await expect(heading(page, 'trash')).not.toBeFocused();
  });

  test('axe: the spine and Contents stay clean while a heading is washed and focused', async ({ page }) => {
    const u = await openSample(page);
    await u.spineTile('research').click();
    await expect(heading(page, 'research')).toBeFocused();
    expect(await axe(page, 'nav.spine')).toEqual([]);
    expect(await axe(page, '[data-testid="contents"]')).toEqual([]);
  });

  test.describe('reduced motion', () => {
    test.use({ contextOptions: { reducedMotion: 'reduce' } });
    test('the wash shows without fading, then goes; the focus moves the same', async ({ page }) => {
      const u = await openSample(page);
      await u.spineTile('collections').click();
      await expect(heading(page, 'collections')).toBeFocused();
      await expect(flashing(page)).toHaveCount(1);
      expect(await flashAnimations(page)).toEqual([]);
      expect(await flashing(page).evaluate((row) => getComputedStyle(row).backgroundColor)).not.toBe('rgba(0, 0, 0, 0)');
      await expect(flashing(page)).toHaveCount(0, { timeout: 2000 });
      await expect(heading(page, 'collections')).toBeFocused();
    });
  });
});

test.describe('a tile on a sheet that scrolls (fix)', () => {
  test.use({ mockConfig: { seed: 'board' } });

  test('a heading already at the top of the sheet: washed and focused, the sheet does not move', async ({ page }) => {
    const u = await openSample(page);
    await scroller(page).evaluate((el) => {
      const h = document.getElementById('contents-codex')!;
      el.scrollTop += h.getBoundingClientRect().top - el.getBoundingClientRect().top;
    });
    const before = await scrollTop(page);
    expect(before).toBeGreaterThan(0);
    await u.spineTile('codex').click();
    await expect(heading(page, 'codex')).toBeFocused();
    await expect(flashing(page)).toHaveCount(1);
    expect(Math.abs((await scrollTop(page)) - before)).toBeLessThanOrEqual(1);
    await u.spineTile('manuscript').click();
    await expect(heading(page, 'manuscript')).toBeFocused();
    expect(await scrollTop(page)).toBe(0);
    await expect(heading(page, 'manuscript')).toBeInViewport();
  });
});

test.describe('the jump pills and spine buttons say where they go (fix)', () => {
  const SIDE = ['contents-toggle', 'spine-search', 'spine-history'];
  const jumpLabels = (page: Page) =>
    page.locator('[data-testid="contents-jump"] button[data-testid]').evaluateAll((els) => Object.fromEntries(els.map((e) => [e.getAttribute('data-testid')!, [e.getAttribute('title'), e.getAttribute('aria-label')]])));
  const spineLabels = (page: Page) =>
    page.locator('nav.spine button[data-testid]').evaluateAll((els) => Object.fromEntries(els.map((e) => [e.getAttribute('data-testid')!, [e.getAttribute('title'), e.getAttribute('aria-label')]])));

  test('en: "Go to …" on jump pills; the spine room and utility buttons keep their labels', async ({ page }) => {
    await openSample(page);
    const jumps = await jumpLabels(page);
    const spine = await spineLabels(page);
    const want = { manuscript: 'Manuscript', codex: 'Codex', research: 'Research', collections: 'Collections', trash: 'Trash' };
    for (const [s, name] of Object.entries(want)) expect(jumps[`contents-jump-${s}`]).toEqual([`Go to ${name}`, `Go to ${name}`]);
    expect(spine['contents-toggle']).toEqual(['Contents (Ctrl+\\)', 'Contents (Ctrl+\\)']);
    for (const id of SIDE) expect(spine[id]?.[0], id).not.toMatch(/^Go to/);
  });

  test.describe('id', () => {
    test.use({ mockConfig: { settings: { locale: 'id' } } });
    test('id: "Ke …" with the sheet\'s own section names', async ({ page }) => {
      await openSample(page);
      const jumps = await jumpLabels(page);
      const spine = await spineLabels(page);
      const want = { manuscript: 'Naskah', codex: 'Kodeks', research: 'Riset', collections: 'Koleksi', trash: 'Sampah' };
      for (const [s, name] of Object.entries(want)) expect(jumps[`contents-jump-${s}`]).toEqual([`Ke ${name}`, `Ke ${name}`]);
      expect(spine['contents-toggle']).toEqual(['Daftar Isi (Ctrl+\\)', 'Daftar Isi (Ctrl+\\)']);
      for (const id of SIDE) expect(spine[id]?.[0], id).not.toMatch(/^Ke /);
    });
  });
});

test.describe('the bookmark (P1 #11)', () => {
  async function checkBookmark(page: Page, title: string, unit: 'words' | 'chars' = 'words') {
    const id = (await mock.findId(page, title))!;
    const gap = async () => {
      const want = expectedPosition(await mock.tree(page), id, unit)!;
      return Math.abs(Number(await ui(page).spineBookmark.getAttribute('data-at')) - want);
    };
    await expect.poll(gap, { message: `${title}: data-at vs manuscriptPosition` }).toBeLessThanOrEqual(0.001);
    await expect
      .poll(async () => {
        const p = await bookmarkPlace(page);
        return Math.abs(p.centrePx - p.at * p.trackHeight);
      })
      .toBeLessThanOrEqual(1);
    return expectedPosition(await mock.tree(page), id, unit)!;
  }

  test('data-at = manuscriptPosition on mock.tree (±0.001), its centre at that height of the track (±1 px)', async ({ page }) => {
    const u = await openSample(page);
    await expect(u.spineBookmark).toHaveCount(0);
    const tree = await mock.tree(page);
    const docs: string[] = [];
    const walk = (n: typeof tree.manuscript) => (n.kind === 'doc' ? docs.push(n.title) : n.children.forEach(walk));
    walk(tree.manuscript);
    const mark = await ipcMark(page);
    for (const title of [docs[0], docs[Math.floor(docs.length / 2)], docs.at(-1)!]) {
      await openScene(page, title);
      await checkBookmark(page, title);
    }
    await expect(u.spineBookmark).toHaveAccessibleName(new RegExp(`^${docs.at(-1)}.*\\d+\\s?%`));
    expect(await callsSince(page, 'binder_tree', mark)).toEqual([]);
  });

  test('it moves after an autosave changes the counts, with no binder_tree', async ({ page }) => {
    const u = await openSample(page);
    await openScene(page, 'Platform at Dusk');
    const before = await checkBookmark(page, 'Platform at Dusk');
    const mark = await ipcMark(page);
    await u.editor.click();
    await setCaret(page, 0);
    await page.keyboard.type('Many more words typed at the start of the first scene to move it along. '.repeat(3), { delay: 2 });
    await waitForIpc(page, 'doc_write', { since: mark });
    await expect(u.saveState).toHaveAttribute('data-state', 'saved');
    const after = await checkBookmark(page, 'Platform at Dusk');
    expect(after).toBeGreaterThan(before);
    expect(await callsSince(page, 'binder_tree', mark)).toEqual([]);
  });

  test('it follows the unit (chars)', async ({ page }) => {
    await openSample(page);
    await openScene(page, 'Platform at Dusk');
    const words = await checkBookmark(page, 'Platform at Dusk', 'words');
    await page.keyboard.press('Control+Comma');
    await ui(page).choice('unit', 'chars').check();
    await waitForIpc(page, 'targets_set');
    await page.keyboard.press('Escape');
    const chars = await checkBookmark(page, 'Platform at Dusk', 'chars');
    expect(Math.abs(words - chars)).toBeGreaterThan(0.01);
  });

  test.describe('a long sheet', () => {
    test.use({ mockConfig: { seed: 'board' } });
    test('a click (or Enter) unfolds Contents, closes search, scrolls to the row and focuses it, with no IPC', async ({ page }) => {
      const u = await openSample(page);
      await openScene(page, 'Kai Returns');
      await openSearch(page);
      await page.keyboard.press('Control+Backslash');
      await expect(u.contentsToggle).toHaveAttribute('aria-expanded', 'false');
      const mark = await ipcMark(page);
      await u.spineBookmark.click();
      await expect(u.contentsToggle).toHaveAttribute('aria-expanded', 'true');
      await expect(u.search.panel).toBeHidden();
      const row = page.locator('[data-testid="binder-node"]').filter({ hasText: 'Kai Returns' });
      await expect(row).toBeFocused();
      await expect(row).toBeInViewport();
      expect(await appCalls(page, mark)).toEqual([]);
      await scrollContents(page, 'bottom');
      await u.spineBookmark.focus();
      await page.keyboard.press('Enter');
      await expect(row).toBeFocused();
      await expect(row).toBeInViewport();
    });
  });

  test('with no project target the track is a hairline without the fill', async ({ page }) => {
    const u = await openSample(page);
    await openScene(page, 'Platform at Dusk');
    await expect(u.spineTrack.locator('[style*="--p"]')).toHaveCount(1);
    await mock.externalProjectChange(page, {
      targets: { project: null, session: null, unit: 'words' },
    });
    await expect(u.spineTrack.locator('[style*="--p"]')).toHaveCount(0);
    await expect(u.spineTrack).toBeVisible();
    const w = (await u.spineTrack.boundingBox())!.width;
    expect(w).toBeLessThanOrEqual(1.01);
    await checkBookmark(page, 'Platform at Dusk');
  });

  test.describe('targets hidden', () => {
    test.use({ mockConfig: { settings: { showTargets: false } } });
    test('the track and the bookmark go', async ({ page }) => {
      const u = await openSample(page);
      await openScene(page, 'Platform at Dusk');
      await expect(u.spineTrack).toHaveCount(0);
      await expect(u.spineBookmark).toHaveCount(0);
    });
  });

  test('axe: the spine with the bookmark and the mark has no violations; Tab reaches the bookmark', async ({ page }) => {
    const u = await openSample(page);
    await openScene(page, 'Platform at Dusk');
    expect(await axe(page, 'nav.spine')).toEqual([]);
    await u.spineRoom('history').focus();
    let reached = false;
    for (let i = 0; i < 12 && !reached; i++) {
      await page.keyboard.press('Tab');
      reached = await u.spineBookmark.evaluate((el) => el === document.activeElement);
    }
    expect(reached).toBe(true);
  });
});

test.describe('the beats on the spine (M7a #17)', () => {
  test.use({ mockConfig: { seed: 'plot', settings: { hintsSeen: ['bubble'] } } });

  async function fromBottom(page: Page, mark: ReturnType<Page['locator']>): Promise<number> {
    const t = (await ui(page).spineTrack.boundingBox())!;
    const b = (await mark.boundingBox())!;
    return (t.y + t.height - (b.y + b.height / 2)) / t.height;
  }

  test('one mark per placed beat at its actual start, one target per beat at its expected place', async ({ page }) => {
    await openSample(page);
    const info = await plotInfo(page);
    const want = expectedBeats(await mock.tree(page), info.plot, 'words');
    const placed = want.filter((b) => b.actual !== null);
    await expect(page.getByTestId('spine-beat')).toHaveCount(placed.length);
    await expect(page.getByTestId('spine-beat-target')).toHaveCount(want.length);
    for (const b of placed) {
      const el = page.locator(`[data-testid="spine-beat"][data-beat="${b.id}"]`);
      expect(Number(await el.getAttribute('data-at')), `${b.id} data-at`).toBeCloseTo(b.actual!, 3);
      expect(Math.abs((await fromBottom(page, el)) - b.actual!) * (await ui(page).spineTrack.boundingBox())!.height, `${b.id} y`).toBeLessThanOrEqual(1);
      expect(await el.getAttribute('title')).toMatch(/\S/);
    }
    for (const b of want) {
      const el = page.locator(`[data-testid="spine-beat-target"][data-beat="${b.id}"]`);
      expect(Number(await el.getAttribute('data-at')), `${b.id} target`).toBeCloseTo(b.expected, 3);
      expect(await el.getAttribute('title')).toMatch(/\S/);
    }
  });

  test('after an autosave that changes counts the marks move, with no binder_tree call', async ({ page }) => {
    const u = await openSample(page);
    await openScene(page, 'Platform at Dusk');
    const midpoint = page.locator('[data-testid="spine-beat"][data-beat="midpoint"]');
    const before = Number(await midpoint.getAttribute('data-at'));
    await u.editor.click();
    await page.keyboard.press('Control+Home');
    const mark = await ipcMark(page);
    await page.keyboard.type('A longer opening, so that the later scenes start further on. '.repeat(5));
    await waitForIpc(page, 'doc_write', { since: mark });
    const info = await plotInfo(page);
    await expect
      .poll(async () => Math.abs(Number(await midpoint.getAttribute('data-at')) - expectedBeats(await mock.tree(page), info.plot, 'words').find((b) => b.id === 'midpoint')!.actual!))
      .toBeLessThanOrEqual(0.001);
    expect(Number(await midpoint.getAttribute('data-at'))).not.toBeCloseTo(before, 3);
    expect((await appCalls(page, mark)).map((c) => c.cmd).filter((c) => !['doc_write', 'session_status'].includes(c))).toEqual([]);
  });

  test('axe is clean on the spine with its beats', async ({ page }) => {
    await openSample(page);
    await expect(page.getByTestId('spine-beats')).toBeVisible();
    expect(await axe(page, '[data-testid=spine-track]')).toEqual([]);
  });

  test.describe('no structure', () => {
    test.use({ mockConfig: { seed: 'mockup' } });
    test('seed mockup has no spine-beats', async ({ page }) => {
      await openSample(page);
      await expect(ui(page).spineTrack).toBeVisible();
      await expect(page.getByTestId('spine-beats')).toHaveCount(0);
    });
  });
});
