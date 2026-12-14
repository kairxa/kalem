import type { Page } from '@playwright/test';

import { SAMPLE_TITLE } from '../../src/dev/mock-backend';
import { expect, test } from '../fixtures';
import { appCalls, diffLines, diskFile, ipcMark, mock, nodeIn, waitForIpc } from '../helpers/ipc';
import { cardDrag, cardTitles, digits, openCardMenu, openSample, openScene, pointerDrag, showView, ui } from '../helpers/ui';

const PART = 'Part One: Low Tide';
const CH1 = 'Chapter 1: The Last Ferry';
const CH2 = 'Bab 2: Surat Garam';
const CH1_SCENES = ['Platform at Dusk', 'Toko Alat Tulis Kisaragi', 'Lanterns on the Water'];
const CH2_SCENES = ['Cap Pos', 'Kai Returns'];
const CH2_YAML = 'Part One Low Tide/Bab 2 Surat Garam/_folder.yaml';

async function partBoard(page: Page, scene = 'Lanterns on the Water') {
  await openSample(page);
  await openScene(page, scene);
  return showView(page, 'corkboard');
}

test.describe('corkboard of the sample (DoD 7)', () => {
  test('header, chapter bands, cards and the open scene', async ({ page }) => {
    const u = await partBoard(page);
    const tree = await mock.tree(page);
    const part = nodeIn(tree, PART);
    await expect(u.corkboard).toHaveAttribute('data-scope', `folder:${part.id}`);
    await expect(u.boardKicker).toContainText('Corkboard');
    await expect(u.boardTitle).toHaveText(PART);
    await expect(u.boardTotal).toContainText('5 scenes');
    expect(digits((await u.boardTotal.textContent())!.split('·')[1])).toBe(part.counts.words);

    await expect(u.bands).toHaveCount(2);
    await expect(u.bands.getByTestId('board-band-title')).toHaveText([CH1, CH2]);
    for (const [title, n] of [[CH1, 3], [CH2, 2]] as const) {
      const band = u.band(title);
      await expect(band).toHaveAttribute('data-folder-id', nodeIn(tree, title).id);
      await expect(band.getByTestId('board-band-total')).toContainText(`${n} scenes`);
      const total = (await band.getByTestId('board-band-total').textContent())!;
      expect(digits(total.split('·')[1])).toBe(nodeIn(tree, title).counts.words);
    }
    expect(await cardTitles(page, CH1)).toEqual(CH1_SCENES);
    expect(await cardTitles(page, CH2)).toEqual(CH2_SCENES);
    await expect(u.cards.getByTestId('card-num')).toHaveText(['1.1', '1.2', '1.3', '2.1', '2.2']);

    for (const title of [...CH1_SCENES, ...CH2_SCENES]) {
      const n = nodeIn(tree, title);
      const card = u.card(title);
      await expect(card).toHaveAttribute('data-node-id', n.id);
      await expect(card).toHaveAttribute('data-status', n.status!);
      await expect(card).toHaveAccessibleName(title);
      await expect(card.getByTestId('card-synopsis')).toHaveText(n.synopsis!);
      await expect(card.getByTestId('card-pov')).toHaveText(String(n.meta.pov));
      expect(digits(await card.getByTestId('card-count').textContent())).toBe(n.counts.words);
      await expect(card.getByTestId('card-vn')).toHaveCount(n.doc_type === 'vn' ? 1 : 0);
    }
    await expect(page.locator('[data-testid="card"][data-open="true"]')).toHaveCount(1);
    await expect(u.card('Lanterns on the Water')).toHaveAttribute('data-open', 'true');
    await expect(u.card('Lanterns on the Water').getByTestId('card-open-tag')).toBeVisible();
    expect(new Set(await u.cards.evaluateAll((cs) => cs.map((c) => c.getAttribute('data-status'))))).toEqual(
      new Set(['done', 'revised', 'draft', 'todo']),
    );
  });

  test('VN scenes: the binder row uses the script glyph, the card a VN badge (DoD 21)', async ({ page }) => {
    const u = await openSample(page);
    await mock.externalMetaEdit(page, (await mock.findId(page, 'Kai Returns'))!, { type: 'vn' });
    await expect(u.node('Kai Returns').locator('[data-icon]').first()).toHaveAttribute('data-icon', 'script');
    for (const title of ['Cap Pos', 'Platform at Dusk']) {
      await expect(u.node(title).locator('[data-icon]').first()).not.toHaveAttribute('data-icon', 'script');
    }
    await mock.externalMetaEdit(page, (await mock.findId(page, CH1))!, { type: 'vn' });
    await expect(u.node('Platform at Dusk').locator('[data-icon]').first()).toHaveAttribute('data-icon', 'script');
    await openScene(page, 'Toko Alat Tulis Kisaragi');
    await showView(page, 'corkboard');
    await expect(u.card('Platform at Dusk').getByTestId('card-vn')).toBeVisible();
  });

  test('opening the corkboard and the outliner reads no doc (DoD 3)', async ({ page }) => {
    await openSample(page);
    await openScene(page, 'Cap Pos');
    const mark = await ipcMark(page);
    await showView(page, 'corkboard');
    await expect(ui(page).cards).toHaveCount(5);
    await showView(page, 'outliner');
    await expect(ui(page).rows.first()).toBeVisible();
    await showView(page, 'corkboard');
    expect((await appCalls(page, mark)).map((c) => c.cmd)).not.toContain('doc_read');
  });

  test('an empty synopsis shows "No synopsis"; an external edit updates the card', async ({ page }) => {
    const u = await partBoard(page);
    const id = (await mock.findId(page, 'Kai Returns'))!;
    await mock.externalMetaEdit(page, id, { synopsis: null });
    await expect(u.card('Kai Returns').getByTestId('card-synopsis')).toHaveText('No synopsis');
    await mock.externalMetaEdit(page, id, { synopsis: 'Kai pulang lewat laut.', meta: { pov: 'Sumi' } });
    await expect(u.card('Kai Returns').getByTestId('card-synopsis')).toHaveText('Kai pulang lewat laut.');
    await expect(u.card('Kai Returns').getByTestId('card-pov')).toHaveText('Sumi');
  });

  test('the manuscript board shows folder cards; double-click opens one, board-up goes back', async ({ page }) => {
    const u = await openSample(page);
    await showView(page, 'corkboard');
    const tree = await mock.tree(page);
    await expect(u.corkboard).toHaveAttribute('data-scope', `folder:${tree.manuscript.id}`);
    await expect(u.boardTitle).toHaveText(SAMPLE_TITLE);
    await expect(u.bands.getByTestId('board-band-title')).toHaveText([PART, 'Part Two: Undertow']);
    await expect(u.folderCards).toHaveCount(2);
    await u.folderCard(CH2).dblclick();
    await expect(u.corkboard).toHaveAttribute('data-scope', `folder:${nodeIn(tree, CH2).id}`);
    await expect.poll(() => cardTitles(page)).toEqual(CH2_SCENES);
    await u.boardUp.click();
    await expect(u.corkboard).toHaveAttribute('data-scope', `folder:${nodeIn(tree, PART).id}`);
  });
});

test.describe('exit test: a corkboard reorder = the binder reorder (DoD 8)', () => {
  test('dragging "Kai Returns" before "Cap Pos" writes what the binder\'s Alt+↑ writes', async ({ page }) => {
    const u = await partBoard(page);
    const original = (await diskFile(page, CH2_YAML))!;
    let mark = await ipcMark(page);
    await cardDrag(page, u.card('Kai Returns'), u.card('Cap Pos'), 'before');
    const board = await waitForIpc(page, 'node_move', { since: mark });
    await expect.poll(() => cardTitles(page, CH2)).toEqual(['Kai Returns', 'Cap Pos']);
    const viaBoard = (await diskFile(page, CH2_YAML))!;

    await mock.reset(page);
    await page.reload();
    const v = await openSample(page);
    await v.node('Kai Returns').click();
    mark = await ipcMark(page);
    await v.node('Kai Returns').press('Alt+ArrowUp');
    const binder = await waitForIpc(page, 'node_move', { since: mark });
    const viaBinder = (await diskFile(page, CH2_YAML))!;

    expect(board.args).toEqual(binder.args);
    expect(viaBoard).toBe(viaBinder);
    const d = diffLines(original, viaBoard);
    expect(d.removed).toHaveLength(1);
    expect(d.added).toHaveLength(1);
    expect(d.removed[0]).toMatch(/^order: /);
    expect(d.added[0]).toMatch(/^order: /);
  });

  test('a cross-band drag = the binder drag to the same place (both _folder.yaml files, one file move)', async ({ page }) => {
    const u = await partBoard(page, 'Cap Pos');
    let mark = await ipcMark(page);
    await cardDrag(page, u.card('Lanterns on the Water'), u.card('Kai Returns'), 'before');
    const board = await waitForIpc(page, 'node_move', { since: mark });
    await expect.poll(() => cardTitles(page, CH2)).toEqual(['Cap Pos', 'Lanterns on the Water', 'Kai Returns']);
    const diskBoard = await mock.disk(page);

    await mock.reset(page);
    await page.reload();
    const v = await openSample(page);
    mark = await ipcMark(page);
    await pointerDrag(page, v.node('Lanterns on the Water'), v.node('Kai Returns'), 0.2);
    const binder = await waitForIpc(page, 'node_move', { since: mark });
    const diskBinder = await mock.disk(page);

    expect(board.args).toEqual(binder.args);
    const pick = (d: Record<string, string>) =>
      Object.fromEntries(Object.entries(d).filter(([p]) => p.endsWith('_folder.yaml') || p.endsWith('Lanterns on the Water.md')));
    expect(pick(diskBoard)).toEqual(pick(diskBinder));
    expect(Object.keys(diskBoard).filter((p) => p.endsWith('/Lanterns on the Water.md'))).toEqual([
      'manuscript/Part One Low Tide/Bab 2 Surat Garam/Lanterns on the Water.md',
    ]);
  });

  test('Escape cancels a drag; dropping outside the board does nothing', async ({ page }) => {
    const u = await partBoard(page);
    const before = await mock.disk(page);
    const mark = await ipcMark(page);
    await cardDrag(page, u.card('Platform at Dusk'), u.card('Lanterns on the Water'), 'after', { release: false });
    await expect(u.dropIndicator).toBeVisible();
    await page.keyboard.press('Escape');
    await page.mouse.up();
    await expect(u.dropIndicator).toBeHidden();
    const s = (await u.card('Toko Alat Tulis Kisaragi').boundingBox())!;
    await page.mouse.move(s.x + s.width / 2, s.y + s.height / 2);
    await page.mouse.down();
    await page.mouse.move(s.x + s.width / 2 + 10, s.y + 20, { steps: 3 });
    await page.mouse.move(20, 450, { steps: 10 });
    await page.mouse.up();
    await page.waitForTimeout(300);
    expect((await appCalls(page, mark)).map((c) => c.cmd)).not.toContain('node_move');
    expect(await mock.disk(page)).toEqual(before);
    expect(await cardTitles(page, CH1)).toEqual(CH1_SCENES);
  });
});

test.describe('keyboard and editing on the corkboard (DoD 9)', () => {
  test('roving grid: arrows (across bands), Home/End', async ({ page }) => {
    const u = await partBoard(page);
    await u.card('Platform at Dusk').focus();
    await page.keyboard.press('ArrowRight');
    await expect(u.card('Toko Alat Tulis Kisaragi')).toBeFocused();
    await page.keyboard.press('ArrowLeft');
    await expect(u.card('Platform at Dusk')).toBeFocused();
    await page.keyboard.press('ArrowDown');
    await expect(u.card('Cap Pos')).toBeFocused();
    await page.keyboard.press('ArrowRight');
    await page.keyboard.press('ArrowUp');
    await expect(u.card('Toko Alat Tulis Kisaragi')).toBeFocused();
    await page.keyboard.press('End');
    await expect(u.card('Kai Returns')).toBeFocused();
    await page.keyboard.press('Home');
    await expect(u.card('Platform at Dusk')).toBeFocused();
    expect(await u.cards.evaluateAll((cs) => cs.filter((c) => c.getAttribute('tabindex') === '0').length)).toBe(1);
  });

  test('Enter opens the scene in Write; Ctrl+2 comes back to the same card', async ({ page }) => {
    const u = await partBoard(page);
    await u.card('Cap Pos').focus();
    await page.keyboard.press('Enter');
    await expect(u.app).toHaveAttribute('data-view', 'write');
    await expect(u.sceneTitle).toHaveText('Cap Pos');
    await page.keyboard.press('Control+2');
    await expect(u.card('Cap Pos')).toBeFocused();
    await u.card('Toko Alat Tulis Kisaragi').dblclick();
    await expect(u.sceneTitle).toHaveText('Toko Alat Tulis Kisaragi');
  });

  test('Alt+arrows move a card one place, across band edges, focus kept, each a node_move', async ({ page }) => {
    const u = await partBoard(page);
    const tree = await mock.tree(page);
    const [ch1, ch2] = [nodeIn(tree, CH1).id, nodeIn(tree, CH2).id];
    const moves = async (since: number) => (await appCalls(page, since)).filter((c) => c.cmd === 'node_move').map((c) => c.args);

    const mark = await ipcMark(page);
    await u.card('Kai Returns').focus();
    await page.keyboard.press('Alt+ArrowLeft');
    await expect.poll(() => cardTitles(page, CH2)).toEqual(['Kai Returns', 'Cap Pos']);
    await expect(u.card('Kai Returns')).toBeFocused();
    await page.keyboard.press('Alt+ArrowUp');
    await expect.poll(() => cardTitles(page, CH1)).toEqual([...CH1_SCENES, 'Kai Returns']);
    await expect(u.card('Kai Returns')).toBeFocused();
    await page.keyboard.press('Alt+ArrowRight');
    await expect.poll(() => cardTitles(page, CH2)).toEqual(['Kai Returns', 'Cap Pos']);
    await page.keyboard.press('Alt+ArrowDown');
    await expect.poll(() => cardTitles(page, CH2)).toEqual(CH2_SCENES);
    await expect(u.card('Kai Returns')).toBeFocused();
    const kai = nodeIn(tree, 'Kai Returns').id;
    expect(await moves(mark)).toEqual([
      { id: kai, parent: ch2, index: 0 },
      { id: kai, parent: ch1, index: 3 },
      { id: kai, parent: ch2, index: 0 },
      { id: kai, parent: ch2, index: 1 },
    ]);
  });

  test('Shift+F10 opens the card menu; Status ▸ Done changes one line', async ({ page }) => {
    const u = await partBoard(page);
    await u.card('Kai Returns').focus();
    await page.keyboard.press('Shift+F10');
    await expect(u.cardMenuList).toBeVisible();
    await expect(u.cardMenuList.getByRole('menuitem')).toContainText(['Open', 'Status', 'Label', 'Add to collection', 'Move to trash']);
    await page.keyboard.press('Escape');
    await expect(u.cardMenuList).toBeHidden();
    await expect(u.card('Kai Returns')).toBeFocused();

    const before = (await diskFile(page, '/Kai Returns.md'))!;
    const mark = await ipcMark(page);
    await openCardMenu(page, 'Kai Returns');
    await u.cardMenuList.getByRole('menuitem', { name: 'Status' }).click();
    await page.getByRole('menuitemradio', { name: 'Done' }).click();
    await waitForIpc(page, 'doc_set_meta');
    await expect(u.card('Kai Returns')).toHaveAttribute('data-status', 'done');
    expect((await appCalls(page, mark)).map((c) => c.cmd)).not.toContain('binder_tree');
    expect(diffLines(before, (await diskFile(page, '/Kai Returns.md'))!)).toEqual({ removed: ['status: todo'], added: ['status: done'] });
  });

  test('the app shortcuts work while a synopsis is edited; Ctrl+1 keeps what was typed', async ({ page }) => {
    const u = await partBoard(page);
    const card = u.card('Cap Pos');
    await card.focus();
    await page.keyboard.press('F2');
    await expect(u.cardSynopsisInput).toBeFocused();
    await page.keyboard.press('End');
    await page.keyboard.type(' Lagi.');
    const mark = await ipcMark(page);
    await page.keyboard.press('Control+1');
    await expect(u.app).toHaveAttribute('data-view', 'write');
    const set = await waitForIpc(page, 'doc_set_meta', { since: mark });
    expect(set.args).toMatchObject({ patch: { synopsis: 'Kai menerima surat tanpa nama pengirim, hanya gambar perahu berlentera. Lagi.' } });
  });

  test('F2 edits the synopsis inline: Enter saves one line, Esc cancels, empty clears', async ({ page }) => {
    const u = await partBoard(page);
    const card = u.card('Cap Pos');
    const before = (await diskFile(page, '/Cap Pos.md'))!;
    await card.focus();
    await page.keyboard.press('F2');
    await expect(u.cardSynopsisInput).toBeFocused();
    await u.cardSynopsisInput.fill('Surat itu datang tanpa nama.');
    let mark = await ipcMark(page);
    await page.keyboard.press('Enter');
    const set = await waitForIpc(page, 'doc_set_meta', { since: mark });
    expect(set.args).toEqual({ id: await card.getAttribute('data-node-id'), patch: { synopsis: 'Surat itu datang tanpa nama.' } });
    await expect(card.getByTestId('card-synopsis')).toHaveText('Surat itu datang tanpa nama.');
    expect((await appCalls(page, mark)).map((c) => c.cmd)).not.toContain('binder_tree');
    const after = (await diskFile(page, '/Cap Pos.md'))!;
    expect(diffLines(before, after)).toEqual({
      removed: ['synopsis: "Kai menerima surat tanpa nama pengirim, hanya gambar perahu berlentera."'],
      added: ['synopsis: "Surat itu datang tanpa nama."'],
    });
    await expect(card).toBeFocused();

    mark = await ipcMark(page);
    await card.getByTestId('card-synopsis').click();
    await u.cardSynopsisInput.fill('Tidak jadi.');
    await page.keyboard.press('Escape');
    await expect(card.getByTestId('card-synopsis')).toHaveText('Surat itu datang tanpa nama.');
    expect((await appCalls(page, mark)).map((c) => c.cmd)).not.toContain('doc_set_meta');

    await page.keyboard.press('F2');
    await u.cardSynopsisInput.fill('');
    await page.keyboard.press('Enter');
    const cleared = await waitForIpc(page, 'doc_set_meta', { since: mark });
    expect(cleared.args).toMatchObject({ patch: { synopsis: null } });
    await expect(card.getByTestId('card-synopsis')).toHaveText('No synopsis');
    expect((await diskFile(page, '/Cap Pos.md'))!).not.toMatch(/^synopsis:/m);
  });

  test('"New scene" at the end of a band creates it in that folder and opens its synopsis', async ({ page }) => {
    const u = await partBoard(page);
    const ch2 = nodeIn(await mock.tree(page), CH2).id;
    const mark = await ipcMark(page);
    await u.band(CH2).getByTestId('card-new').click();
    const created = await waitForIpc(page, 'node_create', { since: mark });
    expect(created.args).toMatchObject({ parent: ch2, kind: 'doc' });
    await expect(u.band(CH2).getByTestId('card')).toHaveCount(3);
    await expect(u.cardSynopsisInput).toBeFocused();
    await u.cardSynopsisInput.fill('Adegan baru dari papan.');
    await page.keyboard.press('Enter');
    await waitForIpc(page, 'doc_set_meta', { since: mark });
    const id = (created.result as { id: string }).id;
    await expect(page.locator(`[data-testid="card"][data-node-id="${id}"] [data-testid="card-synopsis"]`)).toHaveText('Adegan baru dari papan.');
  });
});

test.describe('Bahasa Indonesia (DoD 19)', () => {
  test.use({ locale: 'id-ID' });

  test('the board in Indonesian, with 1.840-style grouping', async ({ page }) => {
    const u = await partBoard(page);
    await expect(u.boardSwitch('corkboard')).toContainText('Papan');
    await expect(u.spineRoom('write')).toContainText('Tulis');
    await expect(u.boardSwitch('outliner')).toContainText('Kerangka');
    await expect(u.boardKicker).toContainText('Papan');
    expect(nodeIn(await mock.tree(page), CH1).counts.chars).toBeGreaterThan(1000);
    await mock.externalProjectChange(page, { targets: { project: 2000, session: 1000, unit: 'chars' } });
    await expect(u.band(CH1).getByTestId('board-band-total')).toContainText(/\d\.\d{3}/);
    await expect(u.card('Platform at Dusk').getByTestId('card-count')).toContainText(/\d/);
  });
});
