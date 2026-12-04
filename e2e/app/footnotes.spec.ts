import type { Page } from '@playwright/test';

import { ANNOTATED_BODY, ANNOTATED_FOOTNOTE } from '../../src/dev/mock-annotated';
import { MOCKUP_BODY } from '../../src/dev/mock-mockup-prose';
import { expect, test } from '../fixtures';
import { axe } from '../helpers/axe';
import { placedNote } from '../helpers/notes';
import { expectSameColour, resolveColour } from '../helpers/colour';
import { mock } from '../helpers/ipc';
import {
  cmDoc,
  cmSelection,
  frames,
  lineMiddleOfPos,
  notesGeometry,
  notesSettled,
  openAnnotated,
  openSample,
  openScene,
  selectByDrag,
  setCaret,
} from '../helpers/ui';

const SCENE = 'Lanterns on the Water';
const NINE = 'eighty-nine';
const TEXT = 'Check the timetable.';
const FIRST = MOCKUP_BODY.replace(`${NINE},`, `${NINE}[^1],`) + `\n[^1]: ${TEXT}\n`;
const SECOND = FIRST.replace('was late,', 'was late[^2],') .replace('\n[^1]: ', '\n[^2]: Late.\n\n[^1]: ');

test.use({ mockConfig: { seed: 'mockup', settings: { hintsSeen: ['bubble'] } }, viewport: { width: 1440, height: 900 } });

const onDisk = (page: Page, body: string) =>
  expect.poll(() => mock.body(page, SCENE), { timeout: 6_000, message: `the body of ${SCENE} on disk` }).toBe(body);
const activeIs = (page: Page, selector: string) => page.evaluate((s) => document.activeElement?.matches(s) ?? false, selector);
const after = (doc: string, text: string) => doc.indexOf(text) + text.length;

async function openMockup(page: Page) {
  const u = await openSample(page);
  await openScene(page, SCENE);
  await expect(u.editor).toBeVisible();
  return u;
}

async function fresh(page: Page) {
  return openMockup(page);
}

for (const mode of ['active-line', 'never'] as const) {
  test.describe(`footnote note (${mode})`, () => {
    test.use({ mockConfig: { seed: 'mockup', settings: { hintsSeen: ['bubble'], formattingMarks: mode } } });

    test('Ctrl+Alt+F after a word: superscript 1, the note level with the line, an akari leader, focus in the note; typing + Enter writes the bytes', { tag: '@motion' }, async ({ page }) => {
      const u = await openMockup(page);
      await setCaret(page, after(MOCKUP_BODY, NINE));
      await page.keyboard.press('Control+Alt+f');
      await frames(page, 2);
      const early = await placedNote(page, '[data-testid="footnote-note"]');
      const middle0 = await lineMiddleOfPos(page, (await cmDoc(page)).indexOf('[^1]'));
      expect(early.shown, 'placed after 2 frames').toBe(true);
      expect(Math.abs(early.top - (middle0 - 12)), `note top after 2 frames ${early.top} vs line middle ${middle0} − 12`).toBeLessThanOrEqual(4);
      await notesSettled(page);
      const line = u.line('Tokio says the last ferry').first();
      if (mode === 'never') await expect(line.locator('sup.cm-footnote-ref')).toHaveText('1');
      else await expect(line).toContainText(`${NINE}[^1],`);
      await expect(u.review.footnoteNote).toBeVisible();
      await expect(u.review.footnoteNumber).toHaveText('1');
      const doc = await cmDoc(page);
      const middle = await lineMiddleOfPos(page, doc.indexOf('[^1]'));
      const g = await notesGeometry(page);
      const note = g.notes.find((n) => n.kind === 'footnote')!;
      expect(Math.abs(note.box.y - (middle - 12)), `note top ${note.box.y} vs line middle ${middle} − 12`).toBeLessThanOrEqual(4);
      expectSameColour(g.leaders.find((l) => l.id === note.id)!.stroke, await resolveColour(page, 'var(--akari)'), 'footnote-leader stroke');
      await expect(u.review.footnoteLeader).toHaveCount(1);
      await expect(u.review.footnoteText).toBeFocused();
      expect(await activeIs(page, '[data-testid="footnote-text"]')).toBe(true);

      await page.keyboard.type(TEXT, { delay: 15 });
      await page.keyboard.press('Enter');
      await expect(u.editor).toBeFocused();
      expect(await activeIs(page, '.cm-content')).toBe(true);
      expect(await cmDoc(page)).toBe(FIRST);
      expect((await cmSelection(page)).from, 'caret right after the reference').toBe(FIRST.indexOf('[^1]') + 4);
      await onDisk(page, FIRST);
    });
  });
}

test.describe('numbering by order of first reference', () => {
  test.use({ mockConfig: { seed: 'mockup', settings: { hintsSeen: ['bubble'], formattingMarks: 'never' } } });

  async function two(page: Page) {
    const u = await openMockup(page);
    await setCaret(page, after(MOCKUP_BODY, NINE));
    await page.keyboard.press('Control+Alt+f');
    await expect(page.locator('[data-testid="footnote-note"][data-label="1"] [data-testid="footnote-text"]')).toBeFocused();
    await page.keyboard.type(TEXT, { delay: 15 });
    await page.keyboard.press('Enter');
    await expect(u.editor).toBeFocused();
    await setCaret(page, after(await cmDoc(page), 'was late'));
    await page.keyboard.press('Control+Alt+f');
    await expect(page.locator('[data-testid="footnote-note"][data-label="2"] [data-testid="footnote-text"]')).toBeFocused();
    await page.keyboard.type('Late.', { delay: 15 });
    await page.keyboard.press('Enter');
    await expect(u.editor).toBeFocused();
    return u;
  }

  test('a footnote earlier in the scene shows 1 and the first becomes 2; the labels on disk stay [^2] and [^1]', async ({ page }) => {
    const u = await two(page);
    expect(await cmDoc(page)).toBe(SECOND);
    await onDisk(page, SECOND);
    await setCaret(page, SECOND.length - 2);
    await notesSettled(page);
    await expect(u.review.footnoteNote).toHaveCount(2);
    await expect(page.locator('[data-testid="footnote-note"][data-label="2"]')).toHaveAttribute('data-number', '1');
    await expect(page.locator('[data-testid="footnote-note"][data-label="1"]')).toHaveAttribute('data-number', '2');
    expect(await u.review.footnoteRef.allTextContents()).toEqual(['1', '2']);
    const nums = await u.review.footnoteNum.allTextContents();
    expect(nums.map((t) => t.trim().replace(/[^\d]/g, ''))).toEqual(['1', '2']);
  });

  test('footnote-delete removes the reference, the definition, the note and its leader (disk)', async ({ page }) => {
    const u = await two(page);
    await page.locator('[data-testid="footnote-note"][data-label="2"]').getByTestId('footnote-delete').click();
    await expect(u.review.footnoteNote).toHaveCount(1);
    await expect(u.review.footnoteLeader).toHaveCount(1);
    expect(await cmDoc(page)).toBe(FIRST);
    await onDisk(page, FIRST);
  });
});

test.describe('every route writes the same bytes', () => {
  const routes = ['editor menu', 'Format menu', 'bubble', 'bubble keys'] as const;
  for (const route of routes) {
    test(`via the ${route}`, async ({ page }) => {
      const u = await fresh(page);
      if (route === 'bubble') {
        await selectByDrag(page, NINE);
        await expect(u.format.bubble).toBeVisible();
        await u.review.bubbleItem('footnote').click();
      } else if (route === 'bubble keys') {
        await selectByDrag(page, NINE);
        await expect(u.format.bubble).toBeVisible();
        await page.keyboard.press('Alt+F10');
        await expect(u.format.btn('bold')).toBeFocused();
        await page.keyboard.press('f');
      } else {
        await setCaret(page, after(MOCKUP_BODY, NINE));
        if (route === 'editor menu') {
          await page.keyboard.press('Shift+F10');
          await expect(u.format.editorMenu).toBeVisible();
          await u.review.editorMenuItem('footnote').click();
        } else {
          await u.format.menuOpen.click();
          await u.review.menuItem('footnote').click();
        }
      }
      await expect(u.review.footnoteText).toBeFocused();
      await page.keyboard.type(TEXT, { delay: 15 });
      await page.keyboard.press('Enter');
      await onDisk(page, FIRST);
    });
  }

  test('Esc in a fresh note gives back the exact bytes', async ({ page }) => {
    const u = await openMockup(page);
    await setCaret(page, after(MOCKUP_BODY, NINE));
    await page.keyboard.press('Control+Alt+f');
    await expect(u.review.footnoteText).toBeFocused();
    await expect.poll(() => cmDoc(page)).toContain('[^1]: ');
    await page.keyboard.press('Escape');
    await expect(u.review.footnoteNote).toHaveCount(0);
    expect(await cmDoc(page)).toBe(MOCKUP_BODY);
    await expect(u.editor).toBeFocused();
    await onDisk(page, MOCKUP_BODY);
  });

  test('Ctrl+Z in the note: the box shows what the file holds, and the next key never brings the undone text back', async ({ page }) => {
    const u = await openMockup(page);
    await setCaret(page, after(MOCKUP_BODY, NINE));
    await page.keyboard.press('Control+Alt+f');
    await expect(u.review.footnoteText).toBeFocused();
    await page.keyboard.type('abc', { delay: 15 });
    await page.keyboard.press('Control+z');
    const empty = FIRST.replace(`[^1]: ${TEXT}`, '[^1]: ');
    expect(await cmDoc(page)).toBe(empty);
    await expect(u.review.footnoteText).toHaveValue('');
    await page.keyboard.type('d', { delay: 15 });
    await page.keyboard.press('Enter');
    await onDisk(page, FIRST.replace(`[^1]: ${TEXT}`, '[^1]: d'));
  });

  test('Ctrl+Z in a fresh untouched note undoes the footnote: the focus goes to the editor first', async ({ page }) => {
    const u = await openMockup(page);
    await setCaret(page, after(MOCKUP_BODY, NINE));
    await page.keyboard.press('Control+Alt+f');
    await expect(u.review.footnoteText).toBeFocused();
    await page.keyboard.press('Control+z');
    await expect(u.review.footnoteNote).toHaveCount(0);
    await expect(u.editor).toBeFocused();
    expect(await cmDoc(page)).toBe(MOCKUP_BODY);
    await frames(page, 4);
    expect(await activeIs(page, '.cm-content')).toBe(true);
  });
});

test.describe('seed annotated', () => {
  test.use({ mockConfig: { seed: 'annotated', settings: { hintsSeen: ['bubble'], formattingMarks: 'never' } } });

  test('the note shows the definition; hot from both ends', async ({ page }) => {
    const u = await openAnnotated(page);
    await expect(u.review.footnoteText).toHaveValue(ANNOTATED_FOOTNOTE);
    const sup = u.review.footnoteRef.first();
    await page.mouse.move(2, 2);
    await expect(u.review.footnoteNote).toHaveAttribute('data-hot', 'false');
    await sup.hover();
    await expect(u.review.footnoteNote).toHaveAttribute('data-hot', 'true');
    await expect(sup).toHaveClass(/\bhot\b/);
    await page.mouse.move(2, 2);
    await expect(u.review.footnoteNote).toHaveAttribute('data-hot', 'false');
    await u.review.footnoteNote.hover();
    await expect(sup).toHaveClass(/\bhot\b/);
    await page.mouse.move(2, 2);
    await u.review.footnoteText.focus();
    await expect(sup).toHaveClass(/\bhot\b/);
  });

  test('Backspace after the superscript removes [^1] and its definition in one step; Ctrl+Z restores both', async ({ page }) => {
    const u = await openAnnotated(page);
    await setCaret(page, ANNOTATED_BODY.indexOf('[^1]') + 4);
    await expect(u.editor).toBeFocused();
    await page.keyboard.press('Backspace');
    const want = ANNOTATED_BODY.replace('eighty-nine[^1],', 'eighty-nine,').replace(/\n\n\[\^1\]: [^\n]*\n$/, '\n');
    expect(want.endsWith('caught.\n') && !want.includes('[^1]'), 'the expectation itself').toBe(true);
    const doc = await cmDoc(page);
    expect(doc).toBe(want);
    await onDisk(page, want);
    await page.keyboard.press('Control+z');
    expect(await cmDoc(page)).toBe(ANNOTATED_BODY);
  });
});

test.describe('no margin (1,180 px)', () => {
  test.use({ viewport: { width: 1180, height: 900 } });

  test('Ctrl+Alt+F puts the caret in the new definition at the scene\'s end, in view; typing writes it there', async ({ page }) => {
    const u = await openMockup(page);
    await expect(u.marginNotes).toBeHidden();
    await setCaret(page, after(MOCKUP_BODY, NINE));
    await page.keyboard.press('Control+Alt+f');
    await expect(u.review.footnoteNote).toHaveCount(0);
    const doc = await cmDoc(page);
    expect(doc).toBe(MOCKUP_BODY.replace(`${NINE},`, `${NINE}[^1],`) + '\n[^1]: \n');
    const sel = await cmSelection(page);
    expect(sel.from).toBe(sel.to);
    expect(sel.from, 'inside the definition, at its end').toBe(doc.length - 1);
    const box = await u.review.footnoteDef.last().boundingBox();
    expect(box, 'the definition line is drawn').not.toBeNull();
    expect(box!.y).toBeGreaterThanOrEqual(0);
    expect(box!.y + box!.height).toBeLessThanOrEqual(900);
    await page.keyboard.type('X', { delay: 15 });
    await onDisk(page, MOCKUP_BODY.replace(`${NINE},`, `${NINE}[^1],`) + '\n[^1]: X\n');
  });
});

test.describe('Indonesian', () => {
  test.use({ mockConfig: { seed: 'mockup', settings: { hintsSeen: ['bubble'], locale: 'id' } } });

  test('the note is a Catatan kaki; the flow writes the same bytes', async ({ page }) => {
    const u = await openMockup(page);
    await setCaret(page, after(MOCKUP_BODY, NINE));
    await page.keyboard.press('Control+Alt+f');
    await expect(u.review.footnoteNote).toContainText('Catatan kaki');
    await expect(u.review.footnoteText).toHaveAttribute('aria-label', /catatan kaki/i);
    await page.keyboard.type(TEXT, { delay: 15 });
    await page.keyboard.press('Enter');
    await onDisk(page, FIRST);
  });
});

for (const scheme of ['dark', 'light'] as const) {
  test.describe(`axe (${scheme})`, () => {
    test.use({ mockConfig: { seed: 'annotated', settings: { hintsSeen: ['bubble'] } }, colorScheme: scheme });

    test('the footnote note: at rest, hot, editing', async ({ page }) => {
      const u = await openAnnotated(page);
      await notesSettled(page);
      expect(await axe(page), 'at rest').toEqual([]);
      await u.review.footnoteRef.first().hover();
      await expect(u.review.footnoteNote).toHaveAttribute('data-hot', 'true');
      await notesSettled(page);
      expect(await axe(page), 'hot').toEqual([]);
      await u.review.footnoteText.click();
      await expect(u.review.footnoteText).toBeFocused();
      expect(await axe(page), 'editing').toEqual([]);
    });
  });
}
