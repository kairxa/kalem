import type { Page } from '@playwright/test';

import { expect, test } from '../fixtures';
import { axe } from '../helpers/axe';
import { expectSameColour, resolveColour } from '../helpers/colour';
import { t } from '../helpers/i18n';
import { sheetBody } from '../helpers/resources';
import { appCalls, callsSince, diffLines, ipcMark, mock, waitForIpc } from '../helpers/ipc';
import {
  CAST,
  cardTitles,
  cmDoc,
  cmSelection,
  markedSection,
  openCreateEntry,
  openEntry,
  openSample,
  openScene,
  openSearch,
  pointOfText,
  selectText,
  setCaret,
  showView,
  ui,
} from '../helpers/ui';

const ENTRY = 'codex/characters/Kai Asano.md';
const disk = async (page: Page, path: string) => (await mock.disk(page))[path];

async function oneLine(page: Page, path: string, before: string): Promise<{ removed: string[]; added: string[] }> {
  let after = before;
  await expect.poll(async () => (after = (await disk(page, path)) ?? '') !== before, { message: `${path} changes` }).toBe(true);
  return diffLines(before, after);
}

test.describe('Contents › Codex and the spine (M4 #14)', () => {
  test('the Codex section sits between the manuscript and Collections, rows in codex_list order', async ({ page }) => {
    const u = await openSample(page);
    await expect(u.codexSection).toBeVisible();
    const order = await page.evaluate(() =>
      ['binder-tree', 'codex-section', 'binder-collections', 'binder-trash'].map((t) => {
        const el = document.querySelector(`[data-testid="${t}"]`);
        return el ? el.getBoundingClientRect().top + (document.querySelector('[data-sortable-scroll]')?.scrollTop ?? 0) : null;
      }),
    );
    expect(order.every((y) => y !== null)).toBe(true);
    expect([...order].sort((a, b) => a! - b!)).toEqual(order);
    await expect(u.codexSection).toContainText('Codex');
    await expect(page.getByTestId('codex-count')).toHaveText('7');
    for (const kind of ['character', 'place', 'item'] as const) await expect(u.codexGroup(kind)).toBeVisible();
    await expect(u.codexGroup('character')).toContainText('Characters');
    const entries = await mock.codex(page);
    await expect(u.codexRows).toHaveCount(entries.length);
    expect(await u.codexRows.evaluateAll((rows) => rows.map((r) => r.getAttribute('data-entry-id')))).toEqual(entries.map((e) => e.id));
    await expect(u.codexRowId(CAST.tokio)).toContainText('Tokio');
    await expect(u.codexRowId(CAST.tokio)).toContainText('the ferryman');
    const tint = await u.codexRowId(CAST.shiomi).locator('.tile, [class*="tile"]').first().evaluate((el) => getComputedStyle(el).backgroundColor);
    expect(tint).not.toBe('rgba(0, 0, 0, 0)');
  });

  test('an empty group is hidden', async ({ page }) => {
    await openSample(page);
    await mock.externalCodexEdit(page, 'codex/items/The Brass Lantern.md', null);
    await expect(ui(page).codexGroup('item')).toHaveCount(0);
    await expect(ui(page).codexGroup('place')).toBeVisible();
  });

  test('New entry › Character: "New character" from the default template, its rename box takes the keys', async ({ page }) => {
    const u = await openSample(page);
    await mock.latency(page, 80);
    await u.codexNew.click();
    await u.codexNewKind('character').click();
    const made = await waitForIpc(page, 'codex_create');
    expect(made.args).toMatchObject({ kind: 'character', title: 'New character', aliases: [], template: null });
    const box = u.codexSection.getByRole('textbox');
    await expect(box).toBeFocused();
    await page.keyboard.press('Control+A');
    await page.keyboard.type('Hiro Tanabe', { delay: 15 });
    await expect(box).toBeFocused();
    await page.keyboard.press('Enter');
    await waitForIpc(page, 'node_rename', { match: (e) => (e.args as { title: string }).title === 'Hiro Tanabe' });
    await expect(u.codexRow('Hiro Tanabe')).toBeVisible();
    const files = await mock.disk(page);
    expect(files['codex/characters/New character.md']).toContain('\ntitle: Hiro Tanabe\n');
    expect(files['codex/characters/New character.md']).toContain('\n  occupation: ""\n');
    expect(Object.keys(files).filter((p) => p.startsWith('templates/')).sort()).toEqual(['templates/character.md', 'templates/item.md', 'templates/lore.md', 'templates/place.md']);
    expect(Object.keys(files).some((p) => p.startsWith('codex/') && p.endsWith('_folder.yaml'))).toBe(false);
  });

  test('row menu: Open, Rename, Kind ▸, Move to trash; Trash lists it and restores it to the Codex', async ({ page }) => {
    const u = await openSample(page);
    await u.codexRowId(CAST.lantern).hover();
    await u.codexMenu('The Brass Lantern').click();
    const menu = page.getByRole('menu').first();
    await expect(menu.getByRole('menuitem')).toContainText(['Open', 'Rename', 'Kind', 'Move to trash']);
    await u.menuItem('Move to trash').click();
    await waitForIpc(page, 'node_trash');
    await expect(u.codexRowId(CAST.lantern)).toHaveCount(0);
    await expect(u.trashNode('The Brass Lantern')).toBeVisible();
    expect(Object.keys(await mock.disk(page))).toContain('trash/The Brass Lantern.md');
    await u.restore('The Brass Lantern').click();
    await waitForIpc(page, 'node_restore');
    await expect(u.codexRowId(CAST.lantern)).toBeVisible();
    expect(await disk(page, 'codex/items/The Brass Lantern.md')).toContain('id: brasslnt');
    await u.codexRowId(CAST.lantern).hover();
    await u.codexMenu('The Brass Lantern').click();
    await page.getByRole('menuitem', { name: /Kind/ }).click();
    await page.locator('[role="menuitemradio"][data-kind="place"], [role="menuitem"][data-kind="place"]').first().click();
    await waitForIpc(page, 'codex_set', { match: (e) => (e.args as { patch: { kind?: string } }).patch.kind === 'place' });
    await expect(u.codexGroup('item')).toHaveCount(0);
    expect(await disk(page, 'codex/places/The Brass Lantern.md')).toContain('kind: place');
  });

  test('the contents jump sits between Manuscript and Collections, scrolls Contents to the Codex and marks it', async ({ page }) => {
    const u = await openSample(page);
    const xs: number[] = [];
    for (const s of ['manuscript', 'codex', 'collections', 'trash'] as const) xs.push((await u.spineTile(s).boundingBox())!.x);
    expect([...xs].sort((a, b) => a - b), 'Manuscript → Codex → Collections → Trash').toEqual(xs);
    await expect(u.spineCodex).toHaveAccessibleName(/Codex/);
    const mark = await ipcMark(page);
    await u.spineCodex.click();
    await expect.poll(() => markedSection(page)).toBe('codex');
    expect(await appCalls(page, mark)).toEqual([]);
    await openEntry(page, 'Kai Asano');
    await expect(u.spineRoom('codex')).toHaveAttribute('aria-current', 'page');
  });

  test('keyboard: arrows move between rows, Enter opens, F2 renames, Shift+F10 opens the menu', async ({ page }) => {
    const u = await openSample(page);
    await u.codexRowId(CAST.kai).focus();
    await page.keyboard.press('ArrowDown');
    await expect(u.codexRowId(CAST.mara)).toBeFocused();
    await page.keyboard.press('Enter');
    await expect(u.deskEntry).toBeVisible();
    await expect(u.sceneTitle).toHaveText('Mara Kisaragi');
    await u.codexRowId(CAST.mara).focus();
    await page.keyboard.press('Shift+F10');
    await expect(page.getByRole('menu').first()).toBeVisible();
    await page.keyboard.press('Escape');
    await page.keyboard.press('F2');
    await expect(u.codexSection.getByRole('textbox')).toBeFocused();
    await page.keyboard.press('Escape');
  });

  test('axe: Contents with the Codex, dark and light', async ({ page }) => {
    await openSample(page);
    expect(await axe(page, '[data-testid="contents"]')).toEqual([]);
    await page.emulateMedia({ colorScheme: 'light' });
    expect(await axe(page, '[data-testid="contents"]')).toEqual([]);
  });
});

test.describe('an external codex/ edit (M4 #4)', () => {
  test('an alias added on disk decorates the open scene without a reload or doc_read', async ({ page }) => {
    const u = await openSample(page);
    await openScene(page, 'Platform at Dusk');
    await expect(u.marks(CAST.tokio)).toHaveCount(0);
    const mark = await ipcMark(page);
    const file = (await disk(page, 'codex/characters/Tokio.md'))!;
    await mock.externalCodexEdit(page, 'codex/characters/Tokio.md', file.replace('aliases: [the ferryman]', 'aliases: [the ferryman, ticket clerk]'));
    await expect(u.marks(CAST.tokio)).toHaveCount(1);
    await expect(u.marks(CAST.tokio)).toHaveText('ticket clerk');
    expect(await callsSince(page, 'doc_read', mark)).toEqual([]);
    await mock.externalCodexEdit(page, 'codex/characters/Tokio.md', null);
    await expect(u.marks(CAST.tokio)).toHaveCount(0);
    await expect(u.codexRowId(CAST.tokio)).toHaveCount(0);
  });
});

test.describe('the Entry desk (M4 #15)', () => {
  test('Kai Asano on the desk: kicker, title, entry-fields instead of the Inspector; no chip, colophon or meter', async ({ page }) => {
    const u = await openSample(page);
    await openEntry(page, 'Kai Asano');
    await expect(u.entryKicker).toContainText('Codex');
    await expect(u.entryKicker).toContainText('Character');
    await expect(u.entryFields).toBeVisible();
    await expect(u.inspector).toHaveCount(0);
    await expect(u.statusChip).toHaveCount(0);
    await expect(u.colophon).toHaveCount(0);
    await expect(u.targetMeter).toBeHidden();
    await expect(u.entrySummary).toHaveValue(/childhood friend/);
    await expect(u.entryAlias('Kai')).toHaveAttribute('data-case', 'auto');
    for (const k of ['age', 'occupation', 'origin', 'role']) await expect(u.entryField(k)).toBeVisible();
    await expect(u.entryField('occupation')).toContainText('Occupation');
    await expect(u.entryKind('character')).toBeChecked();
    await expect(u.entryTint('kind')).toBeChecked();
    const want = await mock.mentions(page, CAST.kai);
    await expect(u.appearsRows).toHaveCount(want.length);
    for (const m of want) await expect(u.appearsRow(m.doc)).toHaveAttribute('data-count', String(m.count));
    expect(await cmDoc(page)).toContain('## Background');
    expect(await axe(page, '[data-testid="write-view"]')).toEqual([]);
  });

  test('summary: Enter saves one line with one codex_set; Esc reverts', async ({ page }) => {
    const u = await openSample(page);
    await openEntry(page, 'Kai Asano');
    const before = (await disk(page, ENTRY))!;
    await u.entrySummary.click();
    await page.keyboard.press('Control+A');
    await page.keyboard.type('Ferry mechanic. Came back in October.', { delay: 5 });
    const mark = await ipcMark(page);
    await page.keyboard.press('Enter');
    await waitForIpc(page, 'codex_set', { since: mark });
    expect(await oneLine(page, ENTRY, before)).toEqual({
      removed: ['summary: Mara’s childhood friend; left Shiomi in 1978.'],
      added: ['summary: Ferry mechanic. Came back in October.'],
    });
    expect((await appCalls(page, mark)).map((c) => c.cmd).filter((c) => c !== 'mentions' && c !== 'codex_patterns')).toEqual(['codex_set']);
    await u.entrySummary.click();
    await page.keyboard.type(' Draft.');
    const m2 = await ipcMark(page);
    await page.keyboard.press('Escape');
    await expect(u.entrySummary).toHaveValue('Ferry mechanic. Came back in October.');
    expect(await callsSince(page, 'codex_set', m2)).toEqual([]);
  });

  test('aliases: Enter or comma adds, Backspace twice on an empty input removes, the chip menu sets case and disabled', async ({ page }) => {
    const u = await openSample(page);
    await openEntry(page, 'Kai Asano');
    let before = (await disk(page, ENTRY))!;
    await u.entryAliasInput.click();
    await expect(u.entryAliasInput).toBeFocused();
    await page.keyboard.type('Asano');
    await page.keyboard.press('Enter');
    expect(await oneLine(page, ENTRY, before)).toEqual({ removed: ['aliases: [Kai]'], added: ['aliases: [Kai, Asano]'] });
    before = (await disk(page, ENTRY))!;
    await page.keyboard.type('Kai-kun,');
    expect(await oneLine(page, ENTRY, before)).toEqual({ removed: ['aliases: [Kai, Asano]'], added: ['aliases: [Kai, Asano, Kai-kun]'] });
    before = (await disk(page, ENTRY))!;
    let mark = await ipcMark(page);
    await page.keyboard.press('Backspace');
    await expect(u.entryAlias('Kai-kun')).toHaveClass(/armed/);
    await expect(page.getByRole('status').filter({ hasText: 'Press Backspace again to remove Kai-kun' })).toBeAttached();
    expect(await callsSince(page, 'codex_set', mark)).toEqual([]);
    await page.keyboard.press('Backspace');
    expect(await oneLine(page, ENTRY, before)).toEqual({ removed: ['aliases: [Kai, Asano, Kai-kun]'], added: ['aliases: [Kai, Asano]'] });
    await page.keyboard.press('Backspace');
    await expect(u.entryAlias('Asano')).toHaveClass(/armed/);
    await page.keyboard.press('Escape');
    await expect(u.entryAlias('Asano')).not.toHaveClass(/armed/);
    mark = await ipcMark(page);
    await page.keyboard.press('Backspace');
    await page.keyboard.type('x');
    await page.keyboard.press('Backspace');
    await page.keyboard.press('Backspace');
    expect(await callsSince(page, 'codex_set', mark)).toEqual([]);
    before = (await disk(page, ENTRY))!;
    await u.entryAlias('Asano').getByRole('button', { name: /Options for Asano/ }).click();
    await expect(u.entryAliasMenu).toBeVisible();
    await u.entryAliasMenu.getByText('Exact case').click();
    expect(await oneLine(page, ENTRY, before)).toEqual({ removed: ['aliases: [Kai, Asano]'], added: ['aliases: [Kai, { text: Asano, case: sensitive }]'] });
    await expect(u.entryAlias('Asano')).toHaveAttribute('data-case', 'sensitive');
    before = (await disk(page, ENTRY))!;
    await u.entryAlias('Asano').getByRole('button', { name: /Options for Asano/ }).click();
    await u.entryAliasMenu.getByText("Don't link").click();
    expect(await oneLine(page, ENTRY, before)).toEqual({
      removed: ['aliases: [Kai, { text: Asano, case: sensitive }]'],
      added: ['aliases: [Kai, { text: Asano, case: sensitive, disabled: true }]'],
    });
    await expect(u.entryAlias('Asano')).toHaveAttribute('data-disabled', 'true');
    before = (await disk(page, ENTRY))!;
    await u.entryAlias('Asano').getByRole('button', { name: /Remove alias Asano/ }).click();
    expect(await oneLine(page, ENTRY, before)).toEqual({ removed: ['aliases: [Kai, { text: Asano, case: sensitive, disabled: true }]'], added: ['aliases: [Kai]'] });
  });

  test('kind moves the file; tint writes one line; a field is one doc_set_meta and one meta line', async ({ page }) => {
    const u = await openSample(page);
    await openEntry(page, 'Kai Asano');
    let before = (await disk(page, ENTRY))!;
    await u.entryTint('ai').click();
    expect(await oneLine(page, ENTRY, before)).toEqual({ removed: [], added: ['tint: ai'] });
    before = (await disk(page, ENTRY))!;
    await u.entryTint('kind').click();
    expect(await oneLine(page, ENTRY, before)).toEqual({ removed: ['tint: ai'], added: [] });
    before = (await disk(page, ENTRY))!;
    await u.entryFieldInput('role').click();
    await expect(u.entryFieldInput('role')).toBeFocused();
    await page.keyboard.type('Second lead', { delay: 10 });
    const mark = await ipcMark(page);
    await page.keyboard.press('Tab');
    await waitForIpc(page, 'doc_set_meta', { since: mark, match: (e) => JSON.stringify(e.args).includes('Second lead') });
    expect(await oneLine(page, ENTRY, before)).toEqual({ removed: ['  role: ""'], added: ['  role: Second lead'] });
    expect(await callsSince(page, 'doc_set_meta', mark)).toHaveLength(1);
    await u.entryKind('place').click();
    await waitForIpc(page, 'codex_set', { match: (e) => (e.args as { patch: { kind?: string } }).patch.kind === 'place' });
    await expect.poll(async () => Object.keys(await mock.disk(page)).filter((p) => p.includes('Kai Asano'))).toEqual(['codex/places/Kai Asano.md']);
    await expect(u.entryKicker).toContainText('Place');
    expect(await disk(page, 'codex/places/Kai Asano.md')).toContain('id: kaiasano');
  });

  test('review fix: a held Backspace (key repeat) clears the typed text and never the chips', async ({ page }) => {
    const u = await openSample(page);
    await openEntry(page, 'Sumi Kisaragi');
    await u.entryAliasInput.click();
    await page.keyboard.type('Nen');
    const mark = await ipcMark(page);
    for (let i = 0; i < 8; i++) await page.keyboard.down('Backspace');
    await page.keyboard.up('Backspace');
    await expect(u.entryAliasInput).toHaveValue('');
    await page.waitForTimeout(150);
    expect(await callsSince(page, 'codex_set', mark)).toEqual([]);
    await expect(u.entryAliases).toHaveCount(2);
  });

  test('review fix: alias edits on a slow disk never overwrite each other (each built on the one before)', async ({ page }) => {
    const u = await openSample(page);
    await openEntry(page, 'Sumi Kisaragi');
    await mock.latency(page, 120);
    await u.entryAliasInput.click();
    await page.keyboard.type('Granny');
    await u.entryAlias('Sumi').getByRole('button', { name: 'Remove alias Sumi' }).click();
    await expect.poll(async () => (await mock.codex(page)).find((e) => e.id === CAST.sumi)?.aliases.map((a) => a.text)).toEqual(['Nenek Sumi', 'Granny']);
    await expect(u.entryAliases).toHaveCount(2);
    expect(await u.entryAliases.evaluateAll((els) => els.map((e) => e.getAttribute('data-text')))).toEqual(['Nenek Sumi', 'Granny']);
    await mock.latency(page, 0);
  });

  test('review fix: tabbing through fields writes nothing; several lines and maps are read-only; an edit keeps the type', async ({ page }) => {
    const u = await openSample(page);
    await mock.externalMetaEdit(page, CAST.kai, { meta: { backstory: 'Born in Kobe.\nMoved at 12.', nick: 'two  spaces', traits: ['brave', 'loyal'], boats: 3 } });
    await openEntry(page, 'Kai Asano');
    await expect(u.entryFieldInput('backstory')).toHaveValue('Born in Kobe.\nMoved at 12.');
    await expect(u.entryFieldInput('backstory')).toHaveAttribute('readonly', '');
    const before = (await disk(page, ENTRY))!;
    const mark = await ipcMark(page);
    await u.entryFieldInput('age').click();
    for (let i = 0; i < 8; i++) await page.keyboard.press('Tab');
    await u.entrySummary.click();
    await page.waitForTimeout(100);
    expect(await callsSince(page, 'doc_set_meta', mark)).toEqual([]);
    expect(await disk(page, ENTRY)).toBe(before);
    await u.entryFieldInput('traits').click();
    await page.keyboard.press('End');
    await page.keyboard.type(', stubborn');
    await page.keyboard.press('Enter');
    expect(await oneLine(page, ENTRY, before)).toEqual({ removed: ['  traits: [brave, loyal]'], added: ['  traits: [brave, loyal, stubborn]'] });
    const mid = (await disk(page, ENTRY))!;
    await u.entryFieldInput('boats').click();
    await page.keyboard.press('Control+A');
    await page.keyboard.type('4');
    await page.keyboard.press('Enter');
    expect(await oneLine(page, ENTRY, mid)).toEqual({ removed: ['  boats: 3'], added: ['  boats: 4'] });
  });

  test('review fix: below 1,181 px the entry\'s fields sit under its title (the margin is gone)', async ({ page }) => {
    await page.setViewportSize({ width: 1093, height: 680 });
    const u = await openSample(page);
    await openEntry(page, 'Kai Asano');
    await expect(u.deskEntry).toBeVisible();
    await expect(u.entryFields).toHaveCount(1);
    await expect(u.entryFields).toBeVisible();
    await expect(u.entryAliasInput).toBeVisible();
    const title = (await u.sceneTitle.boundingBox())!;
    const fields = (await u.entryFields.boundingBox())!;
    expect(fields.y).toBeGreaterThan(title.y + title.height - 1);
    expect(Math.abs(fields.x - title.x)).toBeLessThan(2);
    await u.entryAliasInput.click();
    await page.keyboard.type('Asano');
    await page.keyboard.press('Enter');
    await expect(u.entryAlias('Asano')).toBeVisible();
    expect(await axe(page, '[data-testid="entry-fields"]')).toEqual([]);
    await page.setViewportSize({ width: 1440, height: 900 });
    await expect(page.locator('[data-testid="margin"] [data-testid="entry-fields"]')).toBeVisible();
  });

  test('review fix: Replace all + Undo keep an open entry open, and its typing saves to its own file', async ({ page }) => {
    const u = await openSample(page);
    await openEntry(page, 'Kai Asano');
    await openSearch(page);
    let mark = await ipcMark(page);
    await page.keyboard.type('ferry', { delay: 30 });
    await waitForIpc(page, 'search', { since: mark });
    await u.search.replace.click();
    mark = await ipcMark(page);
    await page.keyboard.type('boat', { delay: 30 });
    await waitForIpc(page, 'replace_preview', { since: mark });
    await u.search.replaceAll.click();
    await u.search.confirm.click();
    await waitForIpc(page, 'replace_apply', { since: mark });
    mark = await ipcMark(page);
    await u.search.undo.click();
    await waitForIpc(page, 'history_restore', { since: mark });
    await expect(u.toasts.filter({ hasText: 'The replace was undone.' })).toBeVisible();
    await expect(u.deskEntry).toBeVisible();
    await expect(u.sceneTitle).toHaveText('Kai Asano');
    expect(await callsSince(page, 'recovery_save', mark)).toEqual([]);
    await u.editor.click();
    await page.keyboard.press('Control+End');
    await page.keyboard.type(' Still here.');
    const w = await waitForIpc(page, 'doc_write', { since: mark, match: (e) => (e.args as { id: string }).id === CAST.kai });
    expect((w.result as { kind: string }).kind).toBe('written');
    expect(await disk(page, ENTRY)).toContain('Still here.');
  });

  test('Appears in: a row opens the scene with its first mention selected; Save as collection', async ({ page }) => {
    const u = await openSample(page);
    await openEntry(page, 'Kai Asano');
    const [first] = await mock.mentions(page, CAST.kai);
    await u.appearsRow(first.doc).click();
    await expect(u.deskScene).toBeVisible();
    await expect(u.sceneTitle).toHaveText(first.title);
    await expect.poll(() => cmSelection(page)).toEqual({ from: first.first_start, to: first.first_end, text: 'Kai' });
    await openEntry(page, 'Kai Asano');
    const mark = await ipcMark(page);
    await u.appearsCollection.click();
    const saved = await waitForIpc(page, 'collection_save', { since: mark });
    expect(saved.args).toMatchObject({ collection: { id: '', name: 'Mentions of Kai Asano', kind: 'smart', query: { filters: { mentions: [CAST.kai] } } } });
    await expect(u.corkboard).toBeVisible();
    await expect.poll(() => cardTitles(page)).toEqual((await mock.mentions(page, CAST.kai)).map((m) => m.title));
    expect(await disk(page, 'collections.yaml')).toContain('name: Mentions of Kai Asano, kind: smart, query: { filters: { mentions: [kaiasano] } } }');
  });

  test('Save as template writes templates/<title>.md for the kind', async ({ page }) => {
    const u = await openSample(page);
    await openEntry(page, 'Kai Asano');
    await u.entryTemplateSave.click();
    const box = page.getByRole('dialog').getByRole('textbox').first();
    if (await box.isVisible().catch(() => false)) {
      await expect(box).toBeFocused();
      await page.keyboard.press('Control+A');
      await page.keyboard.type('Sailor');
      await page.keyboard.press('Enter');
    }
    const saved = await waitForIpc(page, 'template_save');
    const title = (saved.args as { title: string }).title;
    const file = (await mock.disk(page))[`templates/${title}.md`];
    expect(file).toContain('template_for: character');
    expect(file).not.toContain('id: kaiasano');
  });

  test('entry ↔ scene keeps both buffers and their undo; Ctrl+2 shows the manuscript board; Ctrl+. works', async ({ page }) => {
    const u = await openSample(page);
    await openEntry(page, 'Kai Asano');
    await u.editor.click();
    await page.keyboard.press('Control+End');
    await page.keyboard.type(' Owes Mara a letter.');
    await openScene(page, 'Cap Pos');
    await expect(u.deskScene).toBeVisible();
    await openEntry(page, 'Kai Asano');
    expect(await cmDoc(page)).toContain('Owes Mara a letter.');
    await u.editor.click();
    await page.keyboard.press('Control+Z');
    await expect.poll(() => cmDoc(page)).not.toContain('Owes Mara a letter.');
    await expect.poll(async () => (await mock.disk(page))[ENTRY]).not.toContain('Owes Mara');
    expect(((await mock.disk(page))['.kalem/stats/mock-device.csv'] ?? '').includes(CAST.kai)).toBe(false);
    await showView(page, 'corkboard');
    await expect(u.boardTitle).toContainText(/Manuscript|Kapal Lentera/);
    await showView(page, 'write');
    await expect(u.deskScene).toBeVisible();
    await openEntry(page, 'Kai Asano');
    await expect(u.deskEntry).toBeVisible();
    await page.keyboard.press('Control+.');
    await expect(u.app).toHaveAttribute('data-focus', 'true');
    await page.keyboard.press('Escape');
    await expect(u.app).not.toHaveAttribute('data-focus', 'true');
  });

  test('the title renames the entry (one title line), keys typed one by one', async ({ page }) => {
    const u = await openSample(page);
    await openEntry(page, 'Tokio');
    const path = 'codex/characters/Tokio.md';
    const before = (await disk(page, path))!;
    await u.sceneTitle.click();
    await expect(u.sceneTitleInput).toBeFocused();
    await page.keyboard.press('End');
    await page.keyboard.type(' Hara', { delay: 15 });
    await page.keyboard.press('Enter');
    expect(await oneLine(page, path, before)).toEqual({ removed: ['title: Tokio'], added: ['title: Tokio Hara'] });
    await expect(u.codexRowId(CAST.tokio)).toContainText('Tokio Hara');
  });
});

for (const locale of ['en', 'id'] as const) {
  test.describe(`the Entry desk polish (P1.5-margin #15, #16, ${locale})`, () => {
    test.use({ mockConfig: { settings: { locale } } });

    test(`kind dots: 8 px in the kind's ink, 4 px between the pills, Character / Place / Item on one row, Lore after them (${locale})`, async ({ page }) => {
      const u = await openSample(page);
      await openEntry(page, 'Kai Asano');
      const kinds = await u.entryFields.getByTestId('entry-kind').evaluate((fs) =>
        [...fs.querySelectorAll('input[type="radio"]')].map((input) => {
          const label = input.closest('label')!;
          const dot = label.querySelector('.dot, i')!;
          const text = [...label.querySelectorAll('span')].find((s) => (s.textContent ?? '').trim())!;
          const ink = getComputedStyle(label).getPropertyValue('--c').trim();
          const probe = document.createElement('span');
          probe.style.color = ink;
          document.body.appendChild(probe);
          const inkColor = getComputedStyle(probe).color;
          probe.remove();
          const d = dot.getBoundingClientRect();
          const t = text.getBoundingClientRect();
          const l = label.getBoundingClientRect();
          return {
            kind: (input as HTMLInputElement).dataset.kind,
            dot: { w: d.width, h: d.height, x: d.x, right: d.right, bg: getComputedStyle(dot).backgroundColor, radius: getComputedStyle(dot).borderRadius },
            textX: t.x,
            y: l.y,
            x: l.x,
            right: l.right,
            inkColor,
            svg: label.querySelectorAll('svg').length,
          };
        }),
      );
      expect(kinds.map((k) => k.kind)).toEqual(['character', 'place', 'item', 'lore']);
      for (const k of kinds) {
        expect(Math.abs(k.dot.w - 8), `${k.kind} dot width ${k.dot.w}`).toBeLessThanOrEqual(0.5);
        expect(Math.abs(k.dot.h - 8), `${k.kind} dot height ${k.dot.h}`).toBeLessThanOrEqual(0.5);
        expect(k.dot.radius, `${k.kind} a round dot`).toMatch(/50%|^[4-9](\.\d+)?px|999/);
        expect(k.dot.bg, `${k.kind} dot in the kind's ink`).toBe(k.inkColor);
        expect(k.svg, `${k.kind}: no IconTile`).toBe(0);
        expect(k.textX, `${k.kind}: the dot before its name`).toBeGreaterThan(k.dot.right);
      }
      for (let i = 1; i < 3; i++) expect(Math.abs(kinds[i].x - kinds[i - 1].right - 4), `${kinds[i - 1].kind} → ${kinds[i].kind} gap`).toBeLessThanOrEqual(1);
      const ys = kinds.slice(0, 3).map((k) => k.y);
      expect(Math.max(...ys) - Math.min(...ys), `one row: ${ys.join(', ')}`).toBeLessThanOrEqual(1);
      const lore = kinds[3];
      if (Math.abs(lore.y - ys[0]) <= 1) expect(Math.abs(lore.x - kinds[2].right - 4), 'item → lore gap').toBeLessThanOrEqual(1);
      else {
        expect(lore.y, 'Lore wraps below the first row').toBeGreaterThan(ys[0] + 8);
        expect(Math.abs(lore.x - kinds[0].x), 'Lore starts at the left edge of the row above').toBeLessThanOrEqual(1);
      }
      expect(await axe(page, '[data-testid="entry-kind"]')).toEqual([]);
    });

    test(`one hairline 12 px above, then Save as collection and Save as template in one row (${locale})`, async ({ page }) => {
      const u = await openSample(page);
      await openEntry(page, 'Kai Asano');
      await expect(u.appearsCollection).toBeVisible();
      await expect(u.entryTemplateSave).toBeVisible();
      const r = await u.appearsCollection.evaluate((btn) => {
        const row = btn.parentElement!;
        const other = document.querySelector('[data-testid="entry-template-save"]')!;
        const cs = getComputedStyle(row);
        const probe = document.createElement('span');
        probe.style.color = getComputedStyle(document.documentElement).getPropertyValue('--line-soft').trim();
        document.body.appendChild(probe);
        const lineSoft = getComputedStyle(probe).color;
        probe.remove();
        const fields = document.querySelector('[data-testid="entry-fields"]')!;
        const prev = row.previousElementSibling!;
        const after = [...fields.querySelectorAll('*')].filter((e) => prev.compareDocumentPosition(e) & Node.DOCUMENT_POSITION_FOLLOWING && !prev.contains(e));
        const ruled = [prev, ...after].filter((e) => parseFloat(getComputedStyle(e).borderTopWidth) > 0 || parseFloat(getComputedStyle(e).borderBottomWidth) > 0);
        return {
          sameParent: other.parentElement === row,
          border: [cs.borderTopWidth, cs.borderTopStyle, cs.borderTopColor],
          lineSoft,
          rowTop: row.getBoundingClientRect().top,
          fits: row.scrollWidth <= row.clientWidth && other.getBoundingClientRect().right <= fields.getBoundingClientRect().right + 0.5,
          lines: [...row.children].map((c) => Math.round(c.getBoundingClientRect().height)),
          a: btn.getBoundingClientRect(),
          b: other.getBoundingClientRect(),
          last: fields.lastElementChild === row || fields.lastElementChild?.contains(row),
          ruled: ruled.map((e) => e.getAttribute('data-testid') ?? e.className),
        };
      });
      expect(r.sameParent, 'both actions in one container').toBe(true);
      expect(r.border).toEqual(['1px', 'solid', r.lineSoft]);
      expect(Math.abs(r.a.y - (r.rowTop + 1 + 12)), 'the hairline 12 px above the row').toBeLessThanOrEqual(1.5);
      expect(Math.abs(r.a.y - r.b.y), 'one row').toBeLessThanOrEqual(2);
      expect(r.b.x).toBeGreaterThan(r.a.x + r.a.width - 1);
      expect(r.last, 'the row closes the margin').toBe(true);
      expect(r.fits, 'the row fits the margin on one line').toBe(true);
      expect(Math.max(...r.lines), `one line each: ${r.lines.join(', ')}`).toBeLessThanOrEqual(22);
      expect(r.ruled, 'one hairline').toHaveLength(1);
    });
  });
}

test.describe('Create entry from a selection (M4 #16, exit test)', () => {
  const BODY = 'Hiro rowed. Hiro waited.\n\nLater, Hiro slept by the pier.\n';

  async function harbourScene(page: Page) {
    const u = await openSample(page);
    await mock.externalAdd(page, 'Chapter 1: The Last Ferry', 'Harbour Night', BODY);
    await expect(u.node('Harbour Night')).toBeVisible();
    await openScene(page, 'Harbour Night');
    return u;
  }

  test('Shift+arrows, Ctrl+Shift+E, Enter: every "Hiro" is marked within 300 ms, no doc_read, caret, scroll and bytes kept', async ({ page }) => {
    const u = await harbourScene(page);
    await setCaret(page, 0);
    for (let i = 0; i < 4; i++) await page.keyboard.press('Shift+ArrowRight');
    expect(await cmSelection(page)).toMatchObject({ from: 0, to: 4, text: 'Hiro' });
    await openCreateEntry(page);
    await expect(u.codexCreateName).toHaveValue('Hiro');
    await expect(u.codexCreateKind('character')).toBeChecked();
    await expect(u.codexCreateTemplate).toContainText(/Character sheet/);
    expect(await axe(page, '[data-testid="codex-create"]')).toEqual([]);
    const scroll = await page.locator('[data-testid="editor-host"] .cm-scroller').evaluate((el) => el.scrollTop);
    await page.evaluate(() => {
      const w = window as unknown as { __m4: { t0: number; t1: number; reloaded: boolean } };
      w.__m4 = { t0: 0, t1: 0, reloaded: false };
      document.addEventListener('keydown', (e) => e.key === 'Enter' && !w.__m4.t0 && (w.__m4.t0 = performance.now()), { capture: true });
      const done = () => [...document.querySelectorAll('[data-testid="editor-host"] .cm-codex-mention')].filter((m) => m.textContent === 'Hiro').length === 3;
      new MutationObserver((_, obs) => {
        if (w.__m4.t0 && done()) {
          w.__m4.t1 = performance.now();
          obs.disconnect();
        }
      }).observe(document.querySelector('[data-testid="editor-host"]')!, { subtree: true, childList: true, attributes: true, characterData: true });
    });
    const mark = await ipcMark(page);
    await page.keyboard.press('Enter');
    const made = await waitForIpc(page, 'codex_create', { since: mark });
    const id = (made.result as { id: string }).id;
    expect(made.args).toMatchObject({ kind: 'character', title: 'Hiro', template: null });
    await expect(u.marks(id)).toHaveCount(3);
    const t = await page.evaluate(() => (window as unknown as { __m4: { t0: number; t1: number } }).__m4);
    expect(t.t1, 'marks appeared').toBeGreaterThan(0);
    expect(t.t1 - t.t0, 'Enter → every mention marked (ms)').toBeLessThanOrEqual(300);
    test.info().annotations.push({ type: 'enter→marks', description: `${(t.t1 - t.t0).toFixed(1)} ms` });
    expect(await callsSince(page, 'doc_read', mark)).toEqual([]);
    expect(await page.evaluate(() => !!(window as unknown as { __m4?: object }).__m4)).toBe(true);
    expect(await cmSelection(page)).toMatchObject({ from: 0, to: 4 });
    expect(await page.locator('[data-testid="editor-host"] .cm-scroller').evaluate((el) => el.scrollTop)).toBe(scroll);
    await expect(u.codexCard).toHaveAttribute('data-entry-id', id);
    await expect(u.codexRowId(id)).toBeVisible();
    const files = await mock.disk(page);
    expect(files['codex/characters/Hiro.md']).toMatch(/^---\nid: [a-z2-7]{8}\ntitle: Hiro\nkind: character\n/);
    expect(Object.keys(files).filter((p) => p.startsWith('templates/')).sort()).toEqual(['templates/character.md', 'templates/item.md', 'templates/lore.md', 'templates/place.md']);
    expect(await mock.body(page, 'Harbour Night')).toBe(BODY);
    expect((await callsSince(page, 'doc_write', mark)).filter((c) => (c.args as { id: string }).id !== id)).toEqual([]);
  });

  test('a double-click selects the name; the popover opens at the selection', async ({ page }) => {
    const u = await harbourScene(page);
    const at = await pointOfText(page, 'Hiro', 2);
    await page.mouse.dblclick(at.x, at.y);
    const third = BODY.indexOf('Later, Hiro') + 'Later, '.length;
    await expect.poll(() => cmSelection(page)).toEqual({ from: third, to: third + 4, text: 'Hiro' });
    const r = await page.evaluate(() => {
      const b = getSelection()!.getRangeAt(0).getBoundingClientRect();
      return { top: b.top, bottom: b.bottom, left: b.left };
    });
    await openCreateEntry(page);
    await expect(u.codexCreateName).toHaveValue('Hiro');
    const pop = (await u.codexCreate.boundingBox())!;
    expect(Math.min(Math.abs(pop.y - r.bottom), Math.abs(pop.y + pop.height - r.top)), 'popover edge to the selection').toBeLessThan(40);
    expect(Math.abs(pop.x - r.left)).toBeLessThan(200);
    await page.keyboard.press('Escape');
  });

  test('Esc cancels: focus and selection back, nothing created', async ({ page }) => {
    const u = await harbourScene(page);
    await selectText(page, 'Hiro', 1);
    const sel = await cmSelection(page);
    const mark = await ipcMark(page);
    await openCreateEntry(page);
    await page.keyboard.press('Escape');
    await expect(u.codexCreate).toBeHidden();
    await expect(u.editor).toBeFocused();
    expect(await cmSelection(page)).toEqual(sel);
    expect(await callsSince(page, 'codex_create', mark)).toEqual([]);
  });

  test('a selection across lines or a blank one shows codex-create-error and creates nothing', async ({ page }) => {
    const u = await harbourScene(page);
    const mark = await ipcMark(page);
    await setCaret(page, 5, 30);
    await openCreateEntry(page);
    await expect(u.codexCreateError).toBeVisible();
    await expect(u.codexCreateError).toContainText('one line');
    await page.keyboard.press('Escape');
    await setCaret(page, 3);
    await openCreateEntry(page);
    await expect(u.codexCreateError).toBeVisible();
    await page.keyboard.press('Escape');
    expect(await callsSince(page, 'codex_create', mark)).toEqual([]);
  });

  test('a name equal to an existing title or alias warns before creating', async ({ page }) => {
    const u = await openSample(page);
    await openScene(page, 'Platform at Dusk');
    await selectText(page, 'Mara');
    const mark = await ipcMark(page);
    await openCreateEntry(page);
    await expect(u.codexCreate).toContainText('Already in the Codex: Mara Kisaragi');
    await page.keyboard.press('Enter');
    await page.waitForTimeout(150);
    expect(await callsSince(page, 'codex_create', mark)).toEqual([]);
    await expect(u.codexCreateSave).toContainText('Create anyway');
    await u.codexCreateSave.click();
    await waitForIpc(page, 'codex_create', { since: mark });
  });
});

test.describe('Lore: Contents and the filter (M7b #20)', () => {
  test.use({ mockConfig: { seed: 'lore', settings: { hintsSeen: ['bubble'] } } });

  test('a Lore group after Items holds both entries, with fuji tiles and the lore glyph', async ({ page }) => {
    const u = await openSample(page);
    await u.spineCodex.click();
    expect(await page.getByTestId('codex-group').evaluateAll((els) => els.map((e) => e.getAttribute('data-kind')))).toEqual(['character', 'place', 'item', 'lore']);
    await expect(u.codexGroup('lore')).toContainText(t('en', 'codex.lore'));
    expect(await u.codexGroup('lore').getByTestId('codex-row').evaluateAll((els) => els.map((e) => e.getAttribute('data-entry-id')))).toEqual(['lorefest', 'loreferr']);
    for (const id of ['lorefest', 'loreferr']) {
      const row = u.codexRowId(id);
      await expect(row).toHaveAttribute('data-kind', 'lore');
      await expect(row.locator('[data-icon="lore"]').first()).toBeVisible();
    }
    const fuji = await resolveColour(page, 'var(--fuji)');
    const tile = await u.codexRowId('lorefest').locator('[data-icon="lore"]').first().evaluate((el) => getComputedStyle(el).color);
    expectSameColour(tile, fuji, 'the lore glyph');
    expect((await mock.codex(page)).map((e) => e.kind)).toEqual(['character', 'character', 'character', 'character', 'place', 'place', 'item', 'lore', 'lore']);
  });

  test('New entry › Lore: "New lore entry" in codex/lore from the lore sheet, its rename box takes the keys', async ({ page }) => {
    const u = await openSample(page);
    await mock.latency(page, 80);
    await u.codexNew.click();
    await u.codexNewKind('lore').click();
    const made = await waitForIpc(page, 'codex_create');
    expect(made.args).toEqual({ kind: 'lore', customKind: null, title: t('en', 'codex.newLore'), aliases: [], template: null });
    const box = u.codexSection.getByRole('textbox');
    await expect(box).toBeFocused();
    await page.keyboard.press('Control+A');
    await page.keyboard.type('Curfew bell', { delay: 15 });
    await page.keyboard.press('Enter');
    await waitForIpc(page, 'node_rename', { match: (e) => (e.args as { title: string }).title === 'Curfew bell' });
    await expect(u.codexRow('Curfew bell')).toBeVisible();
    const file = (await mock.disk(page))['codex/lore/New lore entry.md'];
    expect(file).toContain('\ntitle: Curfew bell\nkind: lore\n');
    expect(file.endsWith(sheetBody('en', 'lore'))).toBe(true);
    expect(Object.keys(await mock.disk(page)).some((p) => p.startsWith('codex/lores'))).toBe(false);
  });

  test('pressing the Lore sub-heading shows only lore, "Show all" brings everything back; neither sends IPC', async ({ page }) => {
    const u = await openSample(page);
    await u.spineCodex.click();
    await expect(u.codexRows).toHaveCount(9);
    const mark = await ipcMark(page);
    const filter = u.codexGroup('lore').getByTestId('codex-filter');
    await expect(filter).toHaveAttribute('aria-pressed', 'false');
    await expect(page.getByTestId('codex-filter-all')).toHaveCount(0);
    await filter.click();
    await expect(filter).toHaveAttribute('aria-pressed', 'true');
    expect(await u.codexRows.evaluateAll((els) => els.map((e) => e.getAttribute('data-kind')))).toEqual(['lore', 'lore']);
    await expect(page.getByTestId('codex-filter-all')).toBeVisible();
    await expect(page.getByTestId('codex-filter-all')).toHaveText(t('en', 'codex.filterAll'));
    await page.getByTestId('codex-filter-all').click();
    await expect(u.codexRows).toHaveCount(9);
    await expect(page.getByTestId('codex-filter-all')).toHaveCount(0);
    expect(await appCalls(page, mark)).toEqual([]);
  });

  test('Enter and Space work on the sub-headings', async ({ page }) => {
    const u = await openSample(page);
    await u.spineCodex.click();
    const filter = u.codexGroup('lore').getByTestId('codex-filter');
    await filter.focus();
    await page.keyboard.press('Enter');
    await expect(filter).toHaveAttribute('aria-pressed', 'true');
    await expect(u.codexRows).toHaveCount(2);
    await filter.focus();
    await page.keyboard.press('Space');
    await expect(filter).toHaveAttribute('aria-pressed', 'false');
    await expect(u.codexRows).toHaveCount(9);
    await u.codexGroup('place').getByTestId('codex-filter').focus();
    await page.keyboard.press('Space');
    expect(await u.codexRows.evaluateAll((els) => els.map((e) => e.getAttribute('data-kind')))).toEqual(['place', 'place']);
  });

  test('New entry › Character while Lore is pressed: the filter lets go and the new row is in rename with the keys', async ({ page }) => {
    const u = await openSample(page);
    await u.spineCodex.click();
    await u.codexGroup('lore').getByTestId('codex-filter').click();
    await expect(u.codexRows).toHaveCount(2);
    await u.codexNew.click();
    await u.codexNewKind('character').click();
    const made = await waitForIpc(page, 'codex_create');
    const id = (made.result as { id: string }).id;
    const rename = page.getByTestId('codex-rename-input');
    await expect(rename).toBeFocused();
    await expect(page.getByTestId('codex-filter-all')).toHaveCount(0);
    await expect(u.codexRows).toHaveCount(9);
    await page.keyboard.type('Ren');
    await page.keyboard.press('Enter');
    await expect(u.codexRowId(id)).toContainText('Ren');
  });

  test('a project open resets the filter (in memory only)', async ({ page }) => {
    const u = await openSample(page);
    await u.spineCodex.click();
    await u.codexGroup('lore').getByTestId('codex-filter').click();
    await expect(u.codexRows).toHaveCount(2);
    await u.projectMenuOpen.click();
    await u.projectClose.click();
    await u.recent('Kapal Lentera').click();
    await expect(u.tree).toBeVisible();
    await u.spineCodex.click();
    await expect(u.codexRows).toHaveCount(9);
  });

  test('axe finds nothing in Contents with Lore, unfiltered and with the Lore filter pressed', async ({ page }) => {
    const u = await openSample(page);
    await u.spineCodex.click();
    expect(await axe(page, '[data-testid="contents"]')).toEqual([]);
    await u.codexGroup('lore').getByTestId('codex-filter').click();
    expect(await axe(page, '[data-testid="contents"]')).toEqual([]);
  });
});

test.describe('The lore desk (M7b #23)', () => {
  test.use({ mockConfig: { seed: 'lore', settings: { hintsSeen: ['bubble'] } } });
  const FEST = 'codex/lore/Lantern festival.md';

  test('the kicker reads "Codex · Lore" in fuji; Category and Applies to are fields, one doc_set_meta each', async ({ page }) => {
    const u = await openSample(page);
    await u.spineCodex.click();
    await openEntry(page, 'Lantern festival');
    await expect(u.entryKicker).toContainText('Codex');
    await expect(u.entryKicker).toContainText(t('en', 'codex.kind.lore'));
    await expect(u.entryKicker).toHaveText(/Codex\s*·?\s*Lore/);
    expectSameColour(await u.entryKicker.evaluate((el) => getComputedStyle(el).color), await resolveColour(page, 'var(--fuji)'), 'the kicker');
    await expect(u.entryField('category')).toContainText(t('en', 'codex.field.category'));
    await expect(u.entryField('applies_to')).toContainText(t('en', 'codex.field.applies_to'));
    const before = (await mock.disk(page))[FEST];
    for (const [key, value] of [['category', 'Rite'], ['applies_to', 'Shiomi']] as const) {
      const mark = await ipcMark(page);
      const input = u.entryFieldInput(key);
      await input.click();
      await page.keyboard.press('Control+A');
      await page.keyboard.type(value);
      await page.keyboard.press('Enter');
      await waitForIpc(page, 'doc_set_meta', { since: mark });
      expect((await callsSince(page, 'doc_set_meta', mark)).map((e) => e.args)).toEqual([{ id: 'lorefest', patch: { meta: { [key]: value } } }]);
    }
    expect(diffLines(before, (await mock.disk(page))[FEST])).toEqual({ removed: ['  applies_to: Shiomi Harbour', '  category: Custom'], added: ['  applies_to: Shiomi', '  category: Rite'] });
  });

  test('the kind radios move it to Item and back: one kind line, the file moves', async ({ page }) => {
    const u = await openSample(page);
    await u.spineCodex.click();
    await openEntry(page, 'Lantern festival');
    const before = (await mock.disk(page))[FEST];
    let mark = await ipcMark(page);
    await u.entryKind('item').click();
    await waitForIpc(page, 'codex_set', { since: mark });
    expect((await callsSince(page, 'codex_set', mark)).map((e) => e.args)).toEqual([{ id: 'lorefest', patch: { kind: 'item' } }]);
    const moved = (await mock.disk(page))['codex/items/Lantern festival.md'];
    expect((await mock.disk(page))[FEST]).toBeUndefined();
    expect(diffLines(before, moved)).toEqual({ removed: ['kind: lore'], added: ['kind: item'] });
    mark = await ipcMark(page);
    await u.entryKind('lore').click();
    await waitForIpc(page, 'codex_set', { since: mark });
    expect((await mock.disk(page))[FEST]).toBe(before);
  });

  test('Save as template writes template_for: lore', async ({ page }) => {
    const u = await openSample(page);
    await u.spineCodex.click();
    await openEntry(page, 'Lantern festival');
    await u.entryTemplateSave.click();
    const box = page.getByRole('dialog').getByRole('textbox').first();
    if (await box.isVisible().catch(() => false)) {
      await expect(box).toBeFocused();
      await page.keyboard.press('Control+A');
      await page.keyboard.type('Rite sheet');
      await page.keyboard.press('Enter');
    }
    const saved = await waitForIpc(page, 'template_save');
    const file = (await mock.disk(page))[`templates/${(saved.args as { title: string }).title}.md`];
    expect(file).toContain('template_for: lore\n');
    expect(file).not.toContain('id: lorefest');
  });

  test('the switch: on for a linked entry, off for a "link: false" one; Appears in says linking is off and lists nothing', async ({ page }) => {
    const u = await openSample(page);
    await u.spineCodex.click();
    await openEntry(page, 'Lantern festival');
    await expect(page.getByTestId('entry-link')).toHaveAttribute('role', 'switch');
    await expect(page.getByTestId('entry-link')).toHaveAttribute('aria-checked', 'true');
    await expect(page.getByTestId('appears-off')).toHaveCount(0);
    await openEntry(page, 'The ferry stopped in 1978');
    await expect(page.getByTestId('entry-link')).toHaveAttribute('aria-checked', 'false');
    await expect(page.getByTestId('appears-off')).toHaveText(t('en', 'codex.linkOff'));
    await expect(u.appearsRows).toHaveCount(0);
    await openEntry(page, 'Kai Asano');
    await expect(page.getByTestId('entry-link')).toHaveCount(0);
  });

  test('an unlinked lore entry moved to Item keeps its switch, so linking can be turned on again', async ({ page }) => {
    const u = await openSample(page);
    await u.spineCodex.click();
    await openEntry(page, 'The ferry stopped in 1978');
    let mark = await ipcMark(page);
    await u.entryKind('item').click();
    await waitForIpc(page, 'codex_set', { since: mark });
    const file = 'codex/items/The ferry stopped in 1978.md';
    expect((await mock.disk(page))[file]).toContain('\nlink: false\n');
    await expect(page.getByTestId('entry-link')).toHaveAttribute('aria-checked', 'false');
    await expect(page.getByTestId('appears-off')).toBeVisible();
    mark = await ipcMark(page);
    await page.getByTestId('entry-link').click();
    await waitForIpc(page, 'codex_set', { since: mark });
    expect((await callsSince(page, 'codex_set', mark)).map((e) => e.args)).toEqual([{ id: 'loreferr', patch: { link: true } }]);
    expect((await mock.disk(page))[file]).not.toContain('link:');
    await expect(page.getByTestId('entry-link')).toHaveAttribute('aria-checked', 'true');
    await expect(page.getByTestId('entry-link')).toBeFocused();
    await expect(page.getByTestId('appears-off')).toHaveCount(0);
  });

  test('axe finds nothing on a lore desk with its switch (on and off)', async ({ page }) => {
    const u = await openSample(page);
    await u.spineCodex.click();
    await openEntry(page, 'Lantern festival');
    expect(await axe(page, '[data-testid="write-view"]')).toEqual([]);
    await openEntry(page, 'The ferry stopped in 1978');
    expect(await axe(page, '[data-testid="write-view"]')).toEqual([]);
  });
});

test.describe('Lore in Indonesian (M7b #24)', () => {
  test.use({ mockConfig: { seed: 'lore', settings: { locale: 'id', hintsSeen: ['bubble'] } } });

  test('a lore entry: "Lore", "Garis bawahi sebutan", the kicker and the new entry speak Indonesian', async ({ page }) => {
    const u = await openSample(page);
    await u.spineCodex.click();
    await expect(u.codexGroup('lore')).toContainText('Lore');
    await expect(u.codexGroup('lore')).toContainText(t('id', 'codex.lore'));
    await openEntry(page, 'Lantern festival');
    await expect(u.entryKicker).toContainText(t('id', 'codex.kind.lore'));
    await expect(page.getByTestId('entry-link').locator('xpath=..')).toContainText('Garis bawahi sebutan');
    await expect(u.entryField('category')).toContainText(t('id', 'codex.field.category'));
    await u.codexNew.click();
    await u.codexNewKind('lore').click();
    const made = await waitForIpc(page, 'codex_create');
    expect((made.args as { title: string }).title).toBe(t('id', 'codex.newLore'));
    const id = (made.result as { id: string }).id;
    const file = Object.entries(await mock.disk(page)).find(([, text]) => text.includes(`id: ${id}\n`))!;
    expect(file[0].startsWith('codex/lore/')).toBe(true);
    expect(file[1].endsWith(sheetBody('en', 'lore'))).toBe(true);
  });
});
