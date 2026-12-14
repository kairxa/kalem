import type { Page } from '@playwright/test';

import type { GeneratedName } from '../../src/lib/ipc/types/GeneratedName';
import { expect, test } from '../fixtures';
import { axe } from '../helpers/axe';
import { callsSince, ipcMark, mock, waitForIpc } from '../helpers/ipc';
import { openNames, openSample, openScene, showView, starName, ui } from '../helpers/ui';

const SHORTLIST = '.kalem/names-shortlist.yaml';
const MACRON = /[āēīōūĀĒĪŌŪ]/;

const SATO: GeneratedName = {
  display: 'Satō Yūki',
  culture: 'ja',
  order: 'family-given',
  gender: 'u',
  parts: [
    { kind: 'family', text: 'Satō', native: '佐藤', culture: 'ja' },
    { kind: 'given', text: 'Yūki', native: '悠希', culture: 'ja' },
  ],
};

async function presetShortlist(page: Page, names: GeneratedName[]) {
  await page.evaluate((n) => window.__kalemMock!.backend.handle('names_shortlist_set', { names: JSON.parse(n) }), JSON.stringify(names));
}

async function onlyCulture(page: Page, code: string): Promise<GeneratedName[]> {
  const n = ui(page).names;
  const only = (e: { args?: unknown }) => JSON.stringify((e.args as { filter: { cultures: string[] } }).filter.cultures) === JSON.stringify([code]);
  const before = await ipcMark(page);
  if ((await n.culturesToggle.getAttribute('aria-expanded')) !== 'true') await n.culturesToggle.click();
  const pressed = await n.cultures.evaluateAll((els) => els.filter((e) => e.getAttribute('aria-pressed') === 'true').map((e) => e.getAttribute('data-culture')));
  let changed = false;
  for (const c of pressed) if (c !== code) (await n.culture(c!).click(), (changed = true));
  if ((await n.culture(code).getAttribute('aria-pressed')) !== 'true') (await n.culture(code).click(), (changed = true));
  await n.culturesToggle.click();
  if (changed) await waitForIpc(page, 'names_generate', { since: before, match: only });
  const mark = await ipcMark(page);
  await n.generate.click();
  const call = await waitForIpc(page, 'names_generate', { since: mark, match: only });
  const list = call.result as GeneratedName[];
  await expect(n.rows).toHaveCount(list.length);
  await expect(n.rows.first()).toHaveAttribute('data-display', list[0].display);
  return list;
}

test.describe('the Names view (M4 #21)', () => {
  test('opens from Contents › Codex: kicker, title, one filter line, 20 rows; Ctrl+1 goes back', async ({ page }) => {
    const u = await openSample(page);
    await openNames(page);
    await expect(u.names.view).toContainText('Codex');
    await expect(u.names.view.getByRole('heading', { name: 'Names' })).toBeVisible();
    const info = (await page.evaluate(() => window.__kalemMock!.backend.handle('names_info', {}))) as { cultures: { code: string; name: string }[] };
    await u.names.culturesToggle.click();
    await expect(u.names.cultures).toHaveCount(info.cultures.length);
    await expect(u.names.culture('ja')).toHaveText(/Japanese/);
    await u.names.cultureSearch.fill('jap');
    await expect(u.names.cultures).toHaveCount(1);
    await u.names.cultureSearch.fill('');
    await u.names.culturesToggle.click();
    await u.names.filtersToggle.click();
    await expect(u.names.gender('any')).toBeChecked();
    await expect(u.names.commonness('any')).toBeChecked();
    await u.names.filtersToggle.click();
    await expect(u.names.generate).toHaveText(/New list/);
    await expect(u.names.rows).toHaveCount(20);
    const first = u.names.rows.first();
    expect(await first.getAttribute('data-display')).toBeTruthy();
    expect(await first.getAttribute('data-culture')).toBeTruthy();
    await page.keyboard.press('Control+1');
    await expect(u.app).toHaveAttribute('data-view', 'write');
  });

  test('fix (user, 2026-10-23): a scene chosen in Contents leaves Names for Write, the open scene too', async ({ page }) => {
    const u = await openSample(page);
    await openScene(page, 'Kai Returns');
    await openNames(page);
    await u.node('Cap Pos').click();
    await expect(u.app).toHaveAttribute('data-view', 'write');
    await expect(u.names.view).toBeHidden();
    await expect(u.sceneTitle).toHaveText('Cap Pos');
    await expect(u.cmEditor.locator('.cm-content')).toBeFocused();
    await openNames(page);
    await u.node('Cap Pos').click();
    await expect(u.app).toHaveAttribute('data-view', 'write');
    await expect(u.sceneTitle).toHaveText('Cap Pos');
    await expect(u.cmEditor.locator('.cm-content')).toBeFocused();
  });

  test('Japanese: family first, native script quietly, macrons; every part has a lock', async ({ page }) => {
    const u = await openSample(page);
    await openNames(page);
    const names = await onlyCulture(page, 'ja');
    expect(names.length).toBe(20);
    expect(names.some((n) => MACRON.test(n.display))).toBe(true);
    const row = u.names.row(names[0].display);
    await expect(row.getByTestId('name-part')).toHaveCount(names[0].parts.length);
    await expect(row.getByTestId('name-part').first()).toHaveAttribute('data-part', 'family');
    await expect(row.getByTestId('name-part-lock')).toHaveCount(names[0].parts.length);
    if (names[0].parts[0].native) {
      const native = row.getByText(names[0].parts.map((p) => p.native).join(''), { exact: false });
      await expect(native.first()).toBeVisible();
    }
  });

  test('P1.5-margin #18: the gap between a name\'s parts is one serif word space (≤ 0.35 em, text rects); locks keep their names', async ({ page }) => {
    const u = await openSample(page);
    await openNames(page);
    await expect(u.names.rows).toHaveCount(20);
    const gaps = await u.names.list.evaluate((list) =>
      [...list.querySelectorAll('[data-testid="name-row"]')].flatMap((row) => {
        const parts = [...row.querySelectorAll('[data-testid="name-part"]')];
        const rects = parts.map((p) => {
          const r = document.createRange();
          const btn = p.querySelector('[data-testid="name-part-lock"]')!;
          const text = [...btn.childNodes].find((n) => n.nodeType === 3 && (n.textContent ?? '').trim())!;
          r.selectNodeContents(text);
          return r.getBoundingClientRect();
        });
        const em = parseFloat(getComputedStyle(parts[0]).fontSize);
        return rects.slice(1).map((r, i) => ({ display: row.getAttribute('data-display'), gap: r.left - rects[i].right, em, sameLine: Math.abs(r.top - rects[i].top) < 2 }));
      }),
    );
    const onOneLine = gaps.filter((g) => g.sameLine);
    expect(onOneLine.length, 'names with two parts or more').toBeGreaterThanOrEqual(10);
    for (const g of onOneLine) {
      expect(g.gap, `"${g.display}": ${g.gap.toFixed(2)} px at ${g.em} px`).toBeLessThanOrEqual(0.35 * g.em);
      expect(g.gap, `"${g.display}": the parts don't touch`).toBeGreaterThan(0.1 * g.em);
    }
    const lock = u.names.rows.first().getByTestId('name-part-lock').first();
    const name = await lock.getAttribute('aria-label');
    await lock.click();
    await expect(lock).toHaveAttribute('aria-pressed', 'true');
    await expect(lock).toHaveAttribute('aria-label', name!);
    await lock.click();
    await expect(lock).toHaveAttribute('aria-pressed', 'false');
  });

  test('lock + reroll: one names_generate with count 1 and the locked part fixed', async ({ page }) => {
    const u = await openSample(page);
    await openNames(page);
    const names = await onlyCulture(page, 'ja');
    const row = u.names.row(names[2].display);
    const lock = row.getByTestId('name-part-lock').first();
    await lock.click();
    await expect(lock).toHaveAttribute('aria-pressed', 'true');
    const mark = await ipcMark(page);
    await row.getByTestId('name-reroll').click();
    const call = await waitForIpc(page, 'names_generate', { since: mark });
    const f = (call.args as { filter: { count: number; fixed: { family: { text: string } | null; given: unknown } } }).filter;
    expect(f.count).toBe(1);
    expect(f.fixed?.family?.text).toBe(names[2].parts[0].text);
    expect(f.fixed?.given ?? null).toBeNull();
    const got = (call.result as GeneratedName[])[0];
    await expect(u.names.rows.nth(2)).toHaveAttribute('data-display', got.display);
    expect(got.parts[0].text).toBe(names[2].parts[0].text);
    await expect(u.names.rows).toHaveCount(20);
  });

  test('copy puts the display on the clipboard with a quiet "Copied" toast', async ({ page, context }) => {
    await context.grantPermissions(['clipboard-read', 'clipboard-write']);
    const u = await openSample(page);
    await openNames(page);
    const display = (await u.names.rows.first().getAttribute('data-display'))!;
    await u.names.rows.first().getByTestId('name-copy').click();
    await expect(u.toasts.filter({ hasText: 'Copied' })).toBeVisible();
    expect(await page.evaluate(() => navigator.clipboard.readText())).toBe(display);
  });

  test('star → the shortlist panel and .kalem/names-shortlist.yaml (one line per name), back after a reload', async ({ page }) => {
    const u = await openSample(page);
    await openNames(page);
    const a = (await u.names.rows.nth(0).getAttribute('data-display'))!;
    const b = (await u.names.rows.nth(3).getAttribute('data-display'))!;
    await starName(page, u.names.rows.nth(0));
    await expect(u.names.rows.nth(0).getByTestId('name-star')).toHaveAttribute('aria-pressed', 'true');
    await starName(page, u.names.rows.nth(3));
    await expect(u.names.shortlistRows).toHaveCount(2);
    expect(await u.names.shortlistRows.evaluateAll((els) => els.map((e) => e.getAttribute('data-display')))).toEqual([a, b]);
    const file = (await mock.disk(page))[SHORTLIST];
    expect(file.split('\n').filter(Boolean)).toHaveLength(2);
    expect(file.startsWith(`- { display: ${a.includes(',') ? `"${a}"` : a}, `)).toBe(true);
    await starName(page, u.names.rows.nth(0));
    await expect(u.names.shortlistRows).toHaveCount(1);
    await starName(page, u.names.rows.nth(0));
    const mark = await ipcMark(page);
    await u.names.shortlistRow(a).getByTestId('shortlist-remove').click();
    await waitForIpc(page, 'names_shortlist_toggle', { since: mark, match: (e) => (e.args as { on: boolean }).on === false });
    await expect(u.names.shortlistRows).toHaveCount(1);
    await page.reload();
    await openSample(page);
    await openNames(page);
    await expect(u.names.shortlistRow(b)).toBeVisible();
  });

  test('filters persist per device (settings.json › namesFilter) across a reload; Mix needs two family cultures', async ({ page }) => {
    const u = await openSample(page);
    await openNames(page);
    await onlyCulture(page, 'ja');
    await u.names.filtersToggle.click();
    await expect(u.names.mix).toBeDisabled();
    await u.names.culturesToggle.click();
    await u.names.culture('id').click();
    await u.names.filtersToggle.click();
    await expect(u.names.mix).toBeEnabled();
    await u.names.mix.click();
    await expect(u.names.mix).toHaveAttribute('aria-pressed', 'true');
    await u.names.gender('f').check();
    await u.names.commonness('rare').check();
    await u.names.filtersToggle.click();
    const mark = await ipcMark(page);
    await u.names.generate.click();
    const call = await waitForIpc(page, 'names_generate', { since: mark });
    expect((call.args as { filter: unknown }).filter).toMatchObject({ cultures: expect.arrayContaining(['ja', 'id']), gender: 'f', commonness: 'rare', mix: true, count: 20 });
    for (const g of call.result as GeneratedName[]) expect(g.culture).toMatch(/^(id\+ja|ja\+id)$/);
    await expect.poll(async () => (await mock.store(page)).namesFilter).toMatchObject({ gender: 'f', commonness: 'rare', mix: true });
    await page.reload();
    await openSample(page);
    await openNames(page);
    await expect(u.names.activeCulture('ja')).toBeVisible();
    await expect(u.names.activeCulture('id')).toBeVisible();
    await u.names.filtersToggle.click();
    await expect(u.names.gender('f')).toBeChecked();
    await expect(u.names.commonness('rare')).toBeChecked();
    await expect(u.names.mix).toHaveAttribute('aria-pressed', 'true');
    const files = await mock.disk(page);
    expect(Object.entries(files).filter(([, text]) => /namesFilter|commonness/.test(text)).map(([path]) => path)).toEqual([]);
    expect(Object.keys(await mock.store(page))).toContain('namesFilter');
  });

  test('review fix: a filter change brings a new list by itself (no "New list" click)', async ({ page }) => {
    const u = await openSample(page);
    await openNames(page);
    await u.names.culturesToggle.click();
    const pressed = await u.names.cultures.evaluateAll((els) => els.filter((e) => e.getAttribute('aria-pressed') === 'true').map((e) => e.getAttribute('data-culture')));
    for (const c of pressed) await u.names.culture(c!).click();
    let mark = await ipcMark(page);
    await u.names.culture('ja').click();
    const call = await waitForIpc(page, 'names_generate', { since: mark, match: (e) => JSON.stringify((e.args as { filter: { cultures: string[] } }).filter.cultures) === '["ja"]' });
    const got = call.result as GeneratedName[];
    await expect(u.names.rows.first()).toHaveAttribute('data-display', got[0].display);
    expect(await u.names.rows.evaluateAll((els) => [...new Set(els.map((e) => e.getAttribute('data-culture')))])).toEqual(['ja']);
    await u.names.filtersToggle.click();
    mark = await ipcMark(page);
    await u.names.gender('f').check();
    const female = await waitForIpc(page, 'names_generate', { since: mark });
    expect((female.args as { filter: unknown }).filter).toMatchObject({ cultures: ['ja'], gender: 'f', count: 20 });
    await expect(u.names.rows.first()).toHaveAttribute('data-display', (female.result as GeneratedName[])[0].display);
    expect(await callsSince(page, 'names_generate', mark)).toHaveLength(1);
  });

  test('review fix: ★ keeps a star another device synced in meanwhile (one toggle, read-modify-write)', async ({ page }) => {
    const u = await openSample(page);
    await openNames(page);
    const a = (await u.names.rows.nth(0).getAttribute('data-display'))!;
    await page.evaluate((n) => window.__kalemMock!.backend.handle('names_shortlist_toggle', { name: JSON.parse(n), on: true }), JSON.stringify(SATO));
    await starName(page, u.names.rows.nth(0));
    await expect(u.names.shortlistRows).toHaveCount(2);
    expect(await u.names.shortlistRows.evaluateAll((els) => els.map((e) => e.getAttribute('data-display')))).toEqual([SATO.display, a]);
    const file = (await mock.disk(page))[SHORTLIST];
    expect(file.split('\n').filter(Boolean)).toHaveLength(2);
    expect(file).toContain('display: Satō Yūki');
  });

  test('a clash with a Codex title or alias (case- and macron-insensitive) shows name-clash; its create asks first', async ({ page }) => {
    const u = await openSample(page);
    await openNames(page);
    const names = await onlyCulture(page, 'ja');
    const target = names.find((n) => MACRON.test(n.display)) ?? names[0];
    const plain = target.display.normalize('NFD').replace(/̄/g, '').toLowerCase();
    await mock.externalCodexEdit(page, `codex/characters/${plain}.md`, `---\nid: clashme1\ntitle: ${plain}\nkind: character\n---\n`);
    const row = u.names.row(target.display);
    await expect(row.getByTestId('name-clash')).toBeVisible();
    await expect(row.getByTestId('name-clash')).toHaveAccessibleName(`Already in the Codex: ${plain}`);
    const mark = await ipcMark(page);
    const create = row.getByTestId('name-create-entry');
    await create.click();
    await expect(row.getByText(`Already in the Codex as ${plain}.`)).toBeVisible();
    await expect(row.getByTestId('name-clash-cancel')).toBeFocused();
    expect(await callsSince(page, 'codex_from_name', mark)).toEqual([]);
    await row.getByTestId('name-clash-cancel').click();
    await expect(row.getByTestId('name-clash-confirm')).toHaveCount(0);
    await expect(create).toBeFocused();
    await create.click();
    await row.getByTestId('name-clash-confirm').click();
    const made = await waitForIpc(page, 'codex_from_name', { since: mark });
    expect((made.args as { name: GeneratedName }).name.display).toBe(target.display);
    expect(await callsSince(page, 'codex_from_name', mark)).toHaveLength(1);
  });

  test('keyboard: the list and the shortlist are arrow-navigable, Tab reaches every control; axe dark and light', async ({ page }) => {
    test.setTimeout(90_000);
    const u = await openSample(page);
    const budi: GeneratedName = { display: 'Budi Santoso', culture: 'id', order: 'given-family', gender: 'm', parts: [{ kind: 'given', text: 'Budi', native: null, culture: 'id' }, { kind: 'family', text: 'Santoso', native: null, culture: 'id' }] };
    await presetShortlist(page, [SATO, budi]);
    await openNames(page);
    await expect(u.names.shortlistRows).toHaveCount(2);
    await u.names.shortlistRows.first().focus();
    await page.keyboard.press('ArrowDown');
    expect(await u.names.shortlistRows.nth(1).evaluate((el) => el.contains(document.activeElement))).toBe(true);
    await page.keyboard.press('ArrowUp');
    expect(await u.names.shortlistRows.nth(0).evaluate((el) => el.contains(document.activeElement))).toBe(true);
    await u.names.rows.first().focus();
    await page.keyboard.press('ArrowDown');
    expect(await u.names.rows.nth(2).evaluate((el) => el.contains(document.activeElement))).toBe(true);
    await page.keyboard.press('ArrowUp');
    expect(await u.names.rows.nth(0).evaluate((el) => el.contains(document.activeElement))).toBe(true);
    await page.keyboard.press('ArrowRight');
    expect(await u.names.rows.nth(1).evaluate((el) => el.contains(document.activeElement))).toBe(true);
    await page.keyboard.press('ArrowLeft');
    expect(await u.names.rows.nth(0).evaluate((el) => el.contains(document.activeElement))).toBe(true);
    const want = [
      'names-cultures-toggle', 'names-filters-toggle',
      'name-row', 'name-part-lock', 'name-reroll', 'name-copy', 'name-star', 'name-create-entry',
      'shortlist-row', 'shortlist-copy', 'shortlist-create-entry', 'shortlist-remove',
    ];
    const reached: string[] = [];
    await u.names.generate.focus();
    for (let i = 0; i < 80 && !want.every((t) => reached.includes(t)); i++) {
      await page.keyboard.press('Tab');
      reached.push(await page.evaluate(() => document.activeElement?.closest('[data-testid]')?.getAttribute('data-testid') ?? ''));
    }
    for (const t of want) expect(reached, `Tab reaches ${t}`).toContain(t);
    expect(reached.indexOf('shortlist-row'), reached.join(', ')).toBeLessThanOrEqual(16);
    expect(await axe(page, '[data-testid="names-view"]')).toEqual([]);
    await page.emulateMedia({ colorScheme: 'light' });
    expect(await axe(page, '[data-testid="names-view"]')).toEqual([]);
  });
});

test.describe('Indonesian (M4 #21, #25)', () => {
  test.use({ mockConfig: { settings: { locale: 'id' } } });

  test('the Names view in Indonesian: Kodeks, Nama, culture names, Daftar baru', async ({ page }) => {
    const u = await openSample(page);
    await expect(u.codexSection).toContainText('Kodeks');
    await openNames(page);
    await expect(u.names.view).toContainText('Kodeks');
    await expect(u.names.view.getByRole('heading', { name: 'Nama' })).toBeVisible();
    await u.names.culturesToggle.click();
    await expect(u.names.culture('ja')).toHaveText(/Jepang/);
    await expect(u.names.culture('id')).toHaveText(/Indonesia/);
    await u.names.culturesToggle.click();
    await expect(u.names.generate).toHaveText(/Daftar baru/);
    await u.names.filtersToggle.click();
    await expect(u.names.gender('m').locator('xpath=..')).toContainText('Laki-laki');
  });
});

test.describe('from a name to the Codex (M4 #22)', () => {
  test('"Satō Yūki" → codex/characters/Satō Yūki.md with exact aliases; Contents lists it; "Yuuki" and "Sato Yuki" marked at once', async ({ page }) => {
    const u = await openSample(page);
    await mock.externalAdd(page, 'Chapter 1: The Last Ferry', 'Yuki Scene', 'Yuuki waved from the pier. Sato Yuki did not.\n');
    await openScene(page, 'Yuki Scene');
    await presetShortlist(page, [SATO]);
    await openNames(page);
    const mark = await ipcMark(page);
    await u.names.shortlistRow('Satō Yūki').getByTestId('shortlist-create-entry').click();
    const made = await waitForIpc(page, 'codex_from_name', { since: mark });
    const id = (made.result as { id: string }).id;
    const file = (await mock.disk(page))['codex/characters/Satō Yūki.md'];
    expect(file.split('\n')).toEqual(expect.arrayContaining(['title: Satō Yūki', 'aliases: [Yūki, Satō]']));
    await expect(u.codexRowId(id)).toBeVisible();
    await showView(page, 'write');
    await expect(u.marks(id)).toHaveText(['Yuuki', 'Sato Yuki']);
    expect(await callsSince(page, 'doc_read', mark)).toEqual([]);
  });
});
