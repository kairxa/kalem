import type { Page } from '@playwright/test';

import { expect, test } from '../fixtures';
import { axe } from '../helpers/axe';
import { t } from '../helpers/i18n';
import { appCalls, callsSince, diffLines, ipcMark, mock, nodeIn, waitForIpc } from '../helpers/ipc';
import { expectHeaderClear, expectNoOverlaps, expectNotesPlaced, mentionLines, caretIn } from '../helpers/notes';
import { builtinTemplate, diskText, percentRe, plotInfo, expectedBeats, tid, kalemYaml } from '../helpers/plot';
import { frames, notesGeometry, notesGeometryUnfolded, notesSettled, openDetails, openEntry, openSample, openScene, ui } from '../helpers/ui';
import { PLOT_CHAPTER_ONE_SYNOPSIS, PLOT_LOGLINE, PLOT_PART_ONE_SYNOPSIS } from '../../src/dev/mock-backend';
import { plain } from '../../src/dev/mock-front';

test.use({ mockConfig: { seed: 'plot', settings: { hintsSeen: ['bubble'] } } });

const LANTERNS = 'Lanterns on the Water';
const STC = builtinTemplate('save-the-cat');
const NAME = (id: string) => t('en', `beat.save-the-cat.${id}`);

async function lanterns(page: Page) {
  await openSample(page);
  return openScene(page, LANTERNS);
}

const diskOf = async (page: Page, title: string) => {
  const disk = await mock.disk(page);
  return disk[Object.keys(disk).find((p) => p.endsWith(`/${title}.md`))!];
};

test.describe('the beat chip (#18)', () => {
  const chip = (page: Page) => tid(page, 'beat-chip');

  test('the kicker reads folder · status chip · beat chip, the chip says Catalyst and titles two percents', async ({ page }) => {
    await lanterns(page);
    await expect(chip(page)).toHaveText(new RegExp(NAME('catalyst')));
    await expect(chip(page)).toHaveAttribute('data-beat', 'catalyst');
    expect(await chip(page).getAttribute('title')).toMatch(/(\d+\s?%[\s\S]*){2}/);
    const kicker = tid(page, 'write-view').locator('.kicker');
    const x = async (el: ReturnType<Page['locator']>) => (await el.boundingBox())!.x;
    const folder = await x(kicker.locator('span').first());
    const status = await x(tid(page, 'status-chip'));
    const beat = await x(chip(page));
    expect(folder).toBeLessThan(status);
    expect(status).toBeLessThan(beat);
    const info = await plotInfo(page);
    const want = expectedBeats(await mock.tree(page), info.plot, 'words').find((b) => b.id === 'catalyst')!;
    expect(await chip(page).getAttribute('title')).toMatch(percentRe('en-US', want.actual!));
    expect(await chip(page).getAttribute('title')).toMatch(percentRe('en-US', want.expected));
  });

  test('click opens the beat menu with all 15 beats and No beat; Catalyst is checked', async ({ page }) => {
    await lanterns(page);
    await chip(page).click();
    await expect(tid(page, 'beat-menu')).toBeVisible();
    await expect(chip(page)).toHaveAttribute('aria-expanded', 'true');
    for (const b of STC) await expect(tid(page, `beat-menu-beat-${b.id}`)).toHaveCount(1);
    await expect(tid(page, 'beat-menu-beat-none')).toHaveCount(1);
    await expect(tid(page, 'beat-menu').getByRole('menuitemradio')).toHaveCount(16);
    await expect(tid(page, 'beat-menu-beat-catalyst')).toHaveAttribute('aria-checked', 'true');
    await expect(tid(page, 'beat-menu-beat-midpoint')).toHaveAttribute('aria-checked', 'false');
  });

  test('choosing Midpoint writes one changed line and the chip reads Midpoint; No beat removes both', async ({ page }) => {
    await lanterns(page);
    const before = await diskOf(page, LANTERNS);
    await chip(page).click();
    const mark = await ipcMark(page);
    await tid(page, 'beat-menu-beat-midpoint').click();
    await waitForIpc(page, 'doc_set_meta', { since: mark });
    await expect(chip(page)).toHaveText(new RegExp(NAME('midpoint')));
    expect(diffLines(before, await diskOf(page, LANTERNS))).toEqual({ removed: ['  beat: catalyst'], added: ['  beat: midpoint'] });
    await chip(page).click();
    await tid(page, 'beat-menu-beat-none').click();
    await expect(chip(page)).toHaveCount(0);
    expect(diffLines(before, await diskOf(page, LANTERNS))).toEqual({ removed: ['  beat: catalyst'], added: [] });
  });

  test('after No beat the chip goes and the keys are back in the manuscript (review fix)', async ({ page }) => {
    const u = await lanterns(page);
    await chip(page).click();
    await tid(page, 'beat-menu-beat-none').click();
    await expect(chip(page)).toHaveCount(0);
    await expect.poll(() => page.evaluate(() => !!document.activeElement?.closest('.cm-content'))).toBe(true);
    const mark = await ipcMark(page);
    await page.keyboard.type('zzz');
    await expect(u.editor).toContainText('zzz');
    await waitForIpc(page, 'doc_write', { since: mark });
  });

  for (const key of ['Enter', 'Space', 'ArrowDown']) {
    test(`${key} on the chip opens the menu; Escape closes it with the focus back on the chip`, async ({ page }) => {
      await lanterns(page);
      await chip(page).focus();
      await page.keyboard.press(key);
      await expect(tid(page, 'beat-menu')).toBeVisible();
      await page.keyboard.press('Escape');
      await expect(tid(page, 'beat-menu')).toBeHidden();
      await expect(chip(page)).toBeFocused();
    });
  }

  test('a scene with no beat shows no chip; one whose beat the structure lacks shows the id, dim', async ({ page }) => {
    await openSample(page);
    await openScene(page, 'Toko Alat Tulis Kisaragi');
    await expect(chip(page)).toHaveCount(0);
    const id = (await mock.findId(page, 'Toko Alat Tulis Kisaragi'))!;
    await mock.externalMetaEdit(page, id, { meta: { beat: 'climax' } });
    await expect(chip(page)).toContainText('climax');
    const dim = await chip(page).evaluate((el) => getComputedStyle(el).color);
    await openScene(page, LANTERNS);
    const named = await chip(page).evaluate((el) => getComputedStyle(el).color);
    expect(dim).not.toBe(named);
  });

  test.describe('no structure', () => {
    test.use({ mockConfig: { seed: 'mockup' } });
    test('seed mockup: no beat chip anywhere', async ({ page }) => {
      await lanterns(page);
      await expect(chip(page)).toHaveCount(0);
      await expect(tid(page, 'status-chip')).toBeVisible();
    });
  });

  test.describe('Indonesian', () => {
    test.use({ mockConfig: { seed: 'plot', settings: { locale: 'id', hintsSeen: ['bubble'] } } });
    test('the chip names the beat in Indonesian and its title uses Indonesian percents', async ({ page }) => {
      await lanterns(page);
      await expect(chip(page)).toContainText(t('id', 'beat.save-the-cat.catalyst'));
      const want = expectedBeats(await mock.tree(page), (await plotInfo(page)).plot, 'words').find((b) => b.id === 'catalyst')!;
      expect(await chip(page).getAttribute('title')).toMatch(percentRe('id-ID', want.actual!));
    });
  });

  test('axe with the beat menu open (dark)', async ({ page }) => {
    await lanterns(page);
    await chip(page).click();
    await expect(tid(page, 'beat-menu')).toBeVisible();
    expect(await axe(page, '[data-testid=write-view]')).toEqual([]);
  });

  test.describe('light', () => {
    test.use({ colorScheme: 'light', mockConfig: { seed: 'plot', settings: { theme: 'light', hintsSeen: ['bubble'] } } });
    test('axe with the beat menu open (light)', async ({ page }) => {
      await lanterns(page);
      await chip(page).click();
      await expect(tid(page, 'beat-menu')).toBeVisible();
      expect(await axe(page, '[data-testid=write-view]')).toEqual([]);
    });
  });
});

test.describe('the context stack (#19)', () => {
  const stack = (page: Page) => tid(page, 'context-stack');
  const toggle = (page: Page) => tid(page, 'context-stack-toggle');
  const box = (page: Page, level: 'part' | 'chapter') => page.locator(`[data-testid="context-item"][data-level="${level}"] textarea[data-testid="context-item-text"]`);
  const CHAPTER_YAML = 'Chapter 1 The Last Ferry/_folder.yaml';

  test('inside the synopsis note, before the Inspector, folded to the crumbs', async ({ page }) => {
    await lanterns(page);
    await expect(ui(page).synopsisNote.getByTestId('context-stack')).toHaveCount(1);
    const order = await page.evaluate(() => {
      const s = document.querySelector('[data-testid="context-stack"]')!;
      const i = document.querySelector('[data-testid="inspector"]')!;
      return !!(s.compareDocumentPosition(i) & Node.DOCUMENT_POSITION_FOLLOWING);
    });
    expect(order).toBe(true);
    await expect(toggle(page)).toHaveAttribute('aria-expanded', 'false');
    await expect(toggle(page)).toHaveText('Book › Part One: Low Tide › Chapter 1: The Last Ferry');
    await expect(tid(page, 'context-stack-list')).toHaveCount(0);
  });

  test('Enter unfolds the three levels with their texts; the state is kept across scenes and a reload', async ({ page }) => {
    await lanterns(page);
    await toggle(page).focus();
    await page.keyboard.press('Enter');
    await expect(toggle(page)).toHaveAttribute('aria-expanded', 'true');
    const items = tid(page, 'context-item');
    await expect(items).toHaveCount(3);
    expect(await items.evaluateAll((els) => els.map((e) => e.getAttribute('data-level')))).toEqual(['book', 'part', 'chapter']);
    await expect(page.locator('dd[data-testid="context-item-text"]')).toHaveText(PLOT_LOGLINE);
    await expect(page.locator('textarea[data-testid="context-item-text"]')).toHaveCount(2);
    await expect(box(page, 'part')).toHaveValue(PLOT_PART_ONE_SYNOPSIS);
    await expect(box(page, 'chapter')).toHaveValue(PLOT_CHAPTER_ONE_SYNOPSIS);
    const tree = await mock.tree(page);
    expect(await items.evaluateAll((els) => els.map((e) => e.getAttribute('data-id')))).toEqual(['', nodeIn(tree, 'Part One: Low Tide').id, nodeIn(tree, 'Chapter 1: The Last Ferry').id]);
    await expect(items.first().getByTestId('context-item-label')).toHaveText(t('en', 'context.book'));
    await openScene(page, 'Platform at Dusk');
    await expect(toggle(page)).toHaveAttribute('aria-expanded', 'true');
    await expect.poll(async () => (await mock.store(page)).contextOpen).toBe(true);
    await page.reload();
    await openSample(page);
    await openScene(page, 'Platform at Dusk');
    await expect(toggle(page)).toHaveAttribute('aria-expanded', 'true');
  });

  test('a scene in Bab 2 (no chapter synopsis) shows the book and part only', async ({ page }) => {
    await openSample(page);
    await openScene(page, 'Cap Pos');
    await toggle(page).click();
    const items = tid(page, 'context-item');
    await expect(items).toHaveCount(2);
    expect(await items.evaluateAll((els) => els.map((e) => e.getAttribute('data-level')))).toEqual(['book', 'part']);
    await expect(toggle(page)).toHaveText('Book › Part One: Low Tide');
  });

  test('Tab reaches the toggle before the synopsis', async ({ page }) => {
    await lanterns(page);
    await toggle(page).focus();
    await page.keyboard.press('Tab');
    await expect(ui(page).inspectorSynopsis).toBeFocused();
    await page.keyboard.press('Shift+Tab');
    await expect(toggle(page)).toBeFocused();
  });

  test('the synopsis note\'s top stays the title\'s top + 4 (±4 px), folded and unfolded', async ({ page }) => {
    const u = await lanterns(page);
    for (const open of [false, true]) {
      if (open !== ((await toggle(page).getAttribute('aria-expanded')) === 'true')) await toggle(page).click();
      await notesSettled(page);
      const note = (await u.synopsisNote.boundingBox())!;
      const title = (await u.sceneTitle.boundingBox())!;
      expect(Math.abs(note.y - title.y - 4), open ? 'unfolded' : 'folded').toBeLessThanOrEqual(4);
    }
  });

  test('unfolding re-lays the notes below within two frames, with no IPC', { tag: '@motion' }, async ({ page }) => {
    const u = await lanterns(page);
    await page.setViewportSize({ width: 1440, height: 1400 });
    const lines = await mentionLines(page);
    await caretIn(page, lines.find((m) => m.text === 'Kai Asano') ?? lines[0]);
    await notesSettled(page);
    const mark = await ipcMark(page);
    await toggle(page).click();
    await expect(tid(page, 'context-stack-list')).toBeAttached();
    await frames(page, 2);
    const g = await notesGeometryUnfolded(page);
    expectNoOverlaps(g, 'two frames after unfolding');
    expectNotesPlaced(g, 'two frames after unfolding');
    expect((await appCalls(page, mark)).map((c) => c.cmd)).toEqual([]);
    await expect(u.synopsisNote).toBeVisible();
  });

  for (const stackState of ['folded', 'unfolded'] as const) {
    for (const details of ['folded', 'unfolded'] as const) {
      test(`no overlaps: every mention line × scroll top / middle / bottom, stack ${stackState}, Details ${details}`, async ({ page }) => {
        test.setTimeout(150_000);
        await lanterns(page);
        if (stackState === 'unfolded') await toggle(page).click();
        if (details === 'unfolded') await openDetails(page);
        const scroller = page.locator('[data-testid="write-view"] .scroller');
        const scrollTo = (w: 'top' | 'middle' | 'bottom') =>
          scroller.evaluate((el, where) => {
            const max = el.scrollHeight - el.clientHeight;
            el.scrollTop = where === 'top' ? 0 : where === 'middle' ? max / 2 : max;
          }, w);
        const mentions = await mentionLines(page);
        let checked = 0;
        for (const m of mentions) {
          await scrollTo('top');
          await caretIn(page, m);
          await notesSettled(page);
          for (const where of ['top', 'middle', 'bottom'] as const) {
            await scrollTo(where);
            await frames(page, 2);
            const g = await notesGeometry(page);
            const ctx = `stack ${stackState}, Details ${details}, line ${m.line}, ${where}`;
            expectNoOverlaps(g, ctx, { detailsOpen: details === 'unfolded' });
            expectNotesPlaced(g, ctx);
            await expectHeaderClear(page, ctx);
            checked++;
          }
        }
        expect(checked).toBeGreaterThanOrEqual(15);
      });
    }
  }

  test('the stack hides in focus mode and at 1,180 px, and is absent on the Entry desk and a research note', async ({ page }) => {
    const u = await lanterns(page);
    await expect(stack(page)).toBeVisible();
    await page.setViewportSize({ width: 1180, height: 900 });
    await expect(stack(page)).toBeHidden();
    await page.setViewportSize({ width: 1440, height: 900 });
    await expect(stack(page)).toBeVisible();
    await u.editor.click();
    await page.keyboard.press('Control+Period');
    await expect(u.app).toHaveAttribute('data-focus', 'true');
    await expect(stack(page)).toBeHidden();
    await page.keyboard.press('Escape');
    await expect(u.app).not.toHaveAttribute('data-focus', 'true');
    await u.spineTile('codex').click();
    await openEntry(page, 'Kai Asano');
    await expect(u.entryKicker).toBeVisible();
    await expect(stack(page)).toHaveCount(0);
    await u.research.add.click();
    await u.research.addNote.click();
    await expect(u.research.kicker).toBeVisible();
    await page.keyboard.press('Escape');
    await expect(u.editor).toBeVisible();
    await expect(stack(page)).toHaveCount(0);
  });

  test.describe('Indonesian (#20)', () => {
    test.use({ mockConfig: { seed: 'plot', settings: { locale: 'id', hintsSeen: ['bubble'] } } });
    test('the crumbs and the level labels speak Indonesian', async ({ page }) => {
      await lanterns(page);
      await expect(toggle(page)).toHaveText(`${t('id', 'context.book')} › Part One: Low Tide › Chapter 1: The Last Ferry`);
      await toggle(page).click();
      expect((await tid(page, 'context-item-label').allTextContents()).map((x) => x.trim())).toEqual([t('id', 'context.book'), t('id', 'context.part'), t('id', 'context.chapter')]);
      await expect(box(page, 'part')).toHaveAccessibleName(t('id', 'context.editSynopsis', { level: t('id', 'context.part'), title: 'Part One: Low Tide' }));
      await expect(box(page, 'chapter')).toHaveAccessibleName(t('id', 'context.editSynopsis', { level: t('id', 'context.chapter'), title: 'Chapter 1: The Last Ferry' }));
    });
  });

  test('a chapter synopsis edited from outside and a logline from a new kalem.yaml refresh it without a reload', async ({ page }) => {
    await lanterns(page);
    await toggle(page).click();
    const tree = await mock.tree(page);
    await mock.externalMetaEdit(page, nodeIn(tree, 'Chapter 1: The Last Ferry').id, { synopsis: 'New text' });
    await expect(box(page, 'chapter')).toHaveValue('New text');
    await mock.externalProjectFile(page, (await kalemYaml(page)).replace(PLOT_LOGLINE, 'A different line.'));
    await expect(tid(page, 'context-item-text').first()).toHaveText('A different line.');
  });

  const lineOf = (text: string) => `synopsis: ${plain(text)}`;
  const OLD_LINE = lineOf(PLOT_CHAPTER_ONE_SYNOPSIS);
  const NEW_TEXT = 'The ferry comes late, and the lanterns still go out.';

  const chapterDiff = async (page: Page, before: string) => diffLines(before, await diskText(page, CHAPTER_YAML));

  async function openUnfoldedChapter(page: Page): Promise<{ id: string; before: string }> {
    await lanterns(page);
    await toggle(page).click();
    await expect(box(page, 'chapter')).toBeVisible();
    await notesSettled(page);
    const id = nodeIn(await mock.tree(page), 'Chapter 1: The Last Ferry').id;
    const before = await diskText(page, CHAPTER_YAML);
    expect(before.split('\n')).toContain(OLD_LINE);
    return { id, before };
  }

  test('Enter saves one line: one doc_set_meta on the folder; the box keeps the value, the focus and the crumbs', async ({ page }) => {
    const { id, before } = await openUnfoldedChapter(page);
    const el = box(page, 'chapter');
    await el.focus();
    await expect(el).toBeFocused();
    await page.keyboard.press('Control+a');
    const mark = await ipcMark(page);
    await page.keyboard.type(NEW_TEXT);
    expect(await appCalls(page, mark), 'typing sends nothing').toEqual([]);
    await page.keyboard.press('Enter');
    const call = await waitForIpc(page, 'doc_set_meta', { since: mark });
    expect(call.args).toEqual({ id, patch: { synopsis: NEW_TEXT } });
    expect(await callsSince(page, 'doc_set_meta', mark)).toHaveLength(1);
    await expect(el).toHaveValue(NEW_TEXT);
    await expect(el).toBeFocused();
    await expect(toggle(page)).toHaveText('Book › Part One: Low Tide › Chapter 1: The Last Ferry');
    await expect.poll(() => chapterDiff(page, before)).toEqual({ removed: [OLD_LINE], added: [lineOf(NEW_TEXT)] });
    expect(await callsSince(page, 'binder_tree', mark), 'the tree is patched in place').toHaveLength(0);
  });

  test('blur saves the same way: one doc_set_meta, one changed line, and the click keeps its focus target', async ({ page }) => {
    const { id, before } = await openUnfoldedChapter(page);
    const el = box(page, 'chapter');
    await el.focus();
    await page.keyboard.press('Control+a');
    const mark = await ipcMark(page);
    await page.keyboard.type(NEW_TEXT);
    await ui(page).inspectorSynopsis.click();
    const call = await waitForIpc(page, 'doc_set_meta', { since: mark });
    expect(call.args).toEqual({ id, patch: { synopsis: NEW_TEXT } });
    expect(await callsSince(page, 'doc_set_meta', mark)).toHaveLength(1);
    await expect(ui(page).inspectorSynopsis).toBeFocused();
    await expect(el).toHaveValue(NEW_TEXT);
    await expect.poll(() => chapterDiff(page, before)).toEqual({ removed: [OLD_LINE], added: [lineOf(NEW_TEXT)] });
  });

  test('a clear by blur removes the part level but leaves the focus where the user clicked', async ({ page }) => {
    const { before } = await openUnfoldedChapter(page);
    const part = nodeIn(await mock.tree(page), 'Part One: Low Tide').id;
    const el = box(page, 'part');
    await el.focus();
    await page.keyboard.press('Control+a');
    await page.keyboard.press('Backspace');
    const mark = await ipcMark(page);
    await ui(page).inspectorSynopsis.click();
    const call = await waitForIpc(page, 'doc_set_meta', { since: mark });
    expect(call.args).toEqual({ id: part, patch: { synopsis: null } });
    await expect(tid(page, 'context-item')).toHaveCount(2);
    expect(await tid(page, 'context-item').evaluateAll((els) => els.map((e) => e.getAttribute('data-level')))).toEqual(['book', 'chapter']);
    await expect(toggle(page)).toHaveText('Book › Chapter 1: The Last Ferry');
    await expect(ui(page).inspectorSynopsis).toBeFocused();
    expect(diffLines(before, await diskText(page, 'Chapter 1 The Last Ferry/_folder.yaml')), 'the chapter is untouched').toEqual({ removed: [], added: [] });
  });

  test('Escape puts the saved text back, keeps the focus and sends nothing', async ({ page }) => {
    await openUnfoldedChapter(page);
    const el = box(page, 'chapter');
    await el.focus();
    await page.keyboard.press('Control+a');
    const mark = await ipcMark(page);
    await page.keyboard.type('Something else entirely.');
    await expect(el).toHaveValue('Something else entirely.');
    await page.keyboard.press('Escape');
    await expect(el).toHaveValue(PLOT_CHAPTER_ONE_SYNOPSIS);
    await expect(el).toBeFocused();
    expect(await appCalls(page, mark), 'Escape sends nothing').toEqual([]);
  });

  test('an IME composition\u2019s Enter does not commit', async ({ page }) => {
    await openUnfoldedChapter(page);
    const el = box(page, 'chapter');
    await el.focus();
    await page.keyboard.press('Control+a');
    const mark = await ipcMark(page);
    await page.keyboard.type('まだ composing');
    await el.evaluate((node) => node.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', isComposing: true, bubbles: true, cancelable: true })));
    await page.waitForTimeout(150);
    expect(await callsSince(page, 'doc_set_meta', mark), 'no commit from an IME Enter').toHaveLength(0);
    await page.keyboard.press('Escape');
    await expect(el).toHaveValue(PLOT_CHAPTER_ONE_SYNOPSIS);
  });

  test('clearing keeps the level while editing and in flight, then removes it and the crumbs take the keys', async ({ page }) => {
    const { id, before } = await openUnfoldedChapter(page);
    const el = box(page, 'chapter');
    await el.focus();
    await page.keyboard.press('Control+a');
    await page.keyboard.press('Backspace');
    const state = () =>
      page.evaluate(() => ({
        levels: [...document.querySelectorAll('[data-testid="context-item"]')].map((e) => e.getAttribute('data-level')),
        active: (document.activeElement as HTMLElement | null)?.dataset?.testid ?? document.activeElement?.tagName ?? '',
        value: (document.querySelector('[data-testid="context-item"][data-level="chapter"] textarea') as HTMLTextAreaElement | null)?.value ?? null,
      }));
    expect(await state()).toEqual({ levels: ['book', 'part', 'chapter'], active: 'context-item-text', value: '' });
    await mock.latency(page, 400);
    const mark = await ipcMark(page);
    await page.keyboard.press('Enter');
    const inFlight = await state();
    expect(inFlight.levels, 'still 3 levels while the clear is in flight').toEqual(['book', 'part', 'chapter']);
    expect(inFlight.active, 'the box keeps the keys while the clear is in flight').toBe('context-item-text');
    await mock.latency(page, 0);
    const call = await waitForIpc(page, 'doc_set_meta', { since: mark });
    expect(call.args).toEqual({ id, patch: { synopsis: null } });
    await expect(tid(page, 'context-item')).toHaveCount(2);
    expect(await tid(page, 'context-item').evaluateAll((els) => els.map((e) => e.getAttribute('data-level')))).toEqual(['book', 'part']);
    await expect(toggle(page)).toHaveText('Book › Part One: Low Tide');
    await expect(toggle(page), 'the removed level\u2019s keys land on the crumbs').toBeFocused();
    await expect.poll(() => chapterDiff(page, before)).toEqual({ removed: [OLD_LINE], added: [] });
  });

  test('a clear whose keys moved during the reply leaves them where the user put them', async ({ page }) => {
    const { id } = await openUnfoldedChapter(page);
    const el = box(page, 'chapter');
    await el.focus();
    await page.keyboard.press('Control+a');
    await page.keyboard.press('Backspace');
    await mock.latency(page, 400);
    const mark = await ipcMark(page);
    await page.keyboard.press('Enter');
    await page.keyboard.press('Tab');
    await expect(ui(page).inspectorSynopsis).toBeFocused();
    await mock.latency(page, 0);
    const call = await waitForIpc(page, 'doc_set_meta', { since: mark });
    expect(call.args).toEqual({ id, patch: { synopsis: null } });
    await expect(tid(page, 'context-item')).toHaveCount(2);
    await expect(ui(page).inspectorSynopsis).toBeFocused();
    await expect(toggle(page)).not.toBeFocused();
  });

  test('two named boxes (part, chapter), the book still text; Tab goes toggle → part → chapter; a missing level has no row', async ({ page }) => {
    await lanterns(page);
    await toggle(page).click();
    const boxes = page.locator('textarea[data-testid="context-item-text"]');
    await expect(boxes).toHaveCount(2);
    await expect(boxes.nth(0)).toHaveAccessibleName(t('en', 'context.editSynopsis', { level: t('en', 'context.part'), title: 'Part One: Low Tide' }));
    await expect(boxes.nth(1)).toHaveAccessibleName(t('en', 'context.editSynopsis', { level: t('en', 'context.chapter'), title: 'Chapter 1: The Last Ferry' }));
    await expect(tid(page, 'context-item').first().locator('textarea')).toHaveCount(0);
    await toggle(page).focus();
    await page.keyboard.press('Tab');
    await expect(boxes.nth(0)).toBeFocused();
    await page.keyboard.press('Tab');
    await expect(boxes.nth(1)).toBeFocused();
    await openScene(page, 'Cap Pos');
    await expect(boxes).toHaveCount(1);
    await expect(tid(page, 'context-item')).toHaveCount(2);
    await expect(page.locator('[data-testid="context-item"][data-level="chapter"]')).toHaveCount(0);
  });

  test('a long draft grows the box: no overlap, the notes re-lay within two frames, no IPC; Enter commits', { tag: '@motion' }, async ({ page }) => {
    await openUnfoldedChapter(page);
    const el = box(page, 'part');
    await el.focus();
    await page.keyboard.press('Control+a');
    const mark = await ipcMark(page);
    await page.keyboard.type('Mara comes home to Shiomi for Obon and stays for the lanterns, the ferry horn and the whole long night of the festival that nobody on the island remembers quite the same way.');
    await frames(page, 2);
    const size = await el.evaluate((node) => ({ height: node.getBoundingClientRect().height, client: node.clientHeight, scroll: node.scrollHeight }));
    expect(size.height, 'the box grew past one line').toBeGreaterThan(21);
    expect(size.scroll, 'the box fits its text').toBeLessThanOrEqual(size.client + 1);
    const g = await notesGeometry(page);
    expectNoOverlaps(g, 'a long draft in the part box');
    expectNotesPlaced(g, 'a long draft in the part box');
    expect((await appCalls(page, mark)).map((c) => c.cmd), 'typing sends nothing').toEqual([]);
    await page.keyboard.press('Enter');
    await waitForIpc(page, 'doc_set_meta', { since: mark });
    await frames(page, 2);
    const after = await notesGeometry(page);
    expectNoOverlaps(after, 'after the commit');
    expectNotesPlaced(after, 'after the commit');
  });

  test('axe with the stack folded, unfolded and with an empty box being cleared', async ({ page }) => {
    await lanterns(page);
    expect(await axe(page, '[data-testid=write-view]')).toEqual([]);
    await toggle(page).click();
    await expect(tid(page, 'context-stack-list')).toBeVisible();
    expect(await axe(page, '[data-testid=write-view]')).toEqual([]);
    const el = box(page, 'chapter');
    await el.focus();
    await page.keyboard.press('Control+a');
    await page.keyboard.press('Backspace');
    await expect(el).toHaveValue('');
    expect(await axe(page, '[data-testid=write-view]')).toEqual([]);
    await page.keyboard.press('Escape');
    await expect(el).toHaveValue(PLOT_CHAPTER_ONE_SYNOPSIS);
  });
});

test.describe('the context stack on seed mockup', () => {
  test.use({ mockConfig: { seed: 'mockup', settings: { hintsSeen: ['bubble'] } } });
  test('there is none', async ({ page }) => {
    await lanterns(page);
    await expect(ui(page).synopsisNote).toBeVisible();
    await expect(tid(page, 'context-stack')).toHaveCount(0);
  });
});
