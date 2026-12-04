import type { Page } from '@playwright/test';

import { ANNOTATED_BODY, ANNOTATED_COMMENT, paragraph } from '../../src/dev/mock-annotated';
import { MOCKUP_BODY } from '../../src/dev/mock-mockup-prose';
import { expect, test } from '../fixtures';
import { axe } from '../helpers/axe';
import { placedNote } from '../helpers/notes';
import { expectSameColour, resolveColour } from '../helpers/colour';
import { diffLines, mock, waitForIpc } from '../helpers/ipc';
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
  pointOfText,
  sceneWith,
  selectByDrag,
  setCaret,
  setFormattingMarks,
  lineShown,
  ui,
} from '../helpers/ui';

const SCENE = 'Lanterns on the Water';
const PICK = 'not quite anything';
const WANT = MOCKUP_BODY.replace(PICK, `{==${PICK}==}{>>Check this<<}`);

test.use({ mockConfig: { seed: 'mockup', settings: { hintsSeen: ['bubble'] } }, viewport: { width: 1440, height: 900 } });

const onDisk = (page: Page, body: string, title = SCENE) =>
  expect.poll(() => mock.body(page, title), { timeout: 6_000, message: `the body of ${title} on disk` }).toBe(body);

const activeIs = (page: Page, selector: string) => page.evaluate((s) => document.activeElement?.matches(s) ?? false, selector);

async function openMockup(page: Page) {
  const u = await openSample(page);
  await openScene(page, SCENE);
  await expect(u.editor).toBeVisible();
  return u;
}

async function fresh(page: Page) {
  return openMockup(page);
}

type Route = 'bubble' | 'bubble keys' | 'editor menu' | 'Format menu' | 'Ctrl+Alt+M';

async function startComment(page: Page, route: Route) {
  const u = ui(page);
  const e = await selectByDrag(page, PICK);
  if (route === 'bubble') {
    await expect(u.format.bubble).toBeVisible();
    await u.review.bubbleItem('comment').click();
  } else if (route === 'bubble keys') {
    await expect(u.format.bubble).toBeVisible();
    await page.keyboard.press('Tab');
    await expect(u.format.btn('bold')).toBeFocused();
    await page.keyboard.press('c');
  } else if (route === 'editor menu') {
    await page.mouse.click(e.from.x + 6, e.from.y, { button: 'right' });
    await expect(u.format.editorMenu).toBeVisible();
    await u.review.editorMenuItem('comment').click();
  } else if (route === 'Format menu') {
    await u.format.menuOpen.click();
    await u.review.menuItem('comment').click();
  } else {
    await page.keyboard.press('Control+Alt+m');
  }
}

for (const mode of ['active-line', 'never'] as const) {
  test.describe(`comment note (${mode})`, () => {
    test.use({ mockConfig: { seed: 'mockup', settings: { hintsSeen: ['bubble'], formattingMarks: mode } } });

    test('Comment on a selection: the note is placed within 2 frames, level with the highlight, leader in shu, focus in the note; typing + Enter writes the bytes', { tag: '@motion' }, async ({ page }) => {
      const u = await openMockup(page);
      await selectByDrag(page, PICK);
      await expect(u.format.bubble).toBeVisible();
      await u.review.bubbleItem('comment').click();
      await frames(page, 2);
      expect(await u.review.commentNote.isVisible(), 'comment-note after 2 frames').toBe(true);
      const doc = await cmDoc(page);
      const hl = doc.indexOf(`{==${PICK}`);
      expect(hl).toBeGreaterThan(0);
      const middle = await lineMiddleOfPos(page, hl);
      const early = await placedNote(page, '[data-testid="comment-note"]');
      expect(early.shown, 'placed after 2 frames').toBe(true);
      expect(Math.abs(early.top - (middle - 12)), `note top after 2 frames ${early.top} vs line middle ${middle} − 12`).toBeLessThanOrEqual(4);
      await notesSettled(page);
      const geo = await notesGeometry(page);
      const note = geo.notes.find((n) => n.kind === 'comment')!;
      expect(Math.abs(note.box.y - (middle - 12)), `note top ${note.box.y} vs line middle ${middle} − 12`).toBeLessThanOrEqual(4);
      const leader = geo.leaders.find((l) => l.id === note.id)!;
      expectSameColour(leader.stroke, await resolveColour(page, 'var(--shu)'), 'comment-leader stroke');
      expect(leader.dot, 'the leader dot').not.toBeNull();
      await expect(u.review.commentLeader).toHaveCount(1);
      await expect(u.review.commentLeaderDot).toHaveCount(1);
      await expect(u.review.commentText).toBeFocused();
      expect(await activeIs(page, '[data-testid="comment-text"]')).toBe(true);
      await expect(u.format.bubble, 'the bubble gives way to the note').toBeHidden();

      await page.keyboard.type('Check this', { delay: 15 });
      await expect(u.review.commentText).toHaveValue('Check this');
      await page.keyboard.press('Enter');
      await expect(u.editor).toBeFocused();
      expect(await activeIs(page, '.cm-content')).toBe(true);
      const after = await cmDoc(page);
      expect(after).toBe(WANT);
      expect((await cmSelection(page)).from, 'caret right after the comment').toBe(after.indexOf('<<}') + 3);
      await onDisk(page, WANT);
      expect(await mock.body(page, SCENE)).not.toMatch(/Check this<<\}\n/);
    });
  });
}

test.describe('every route writes the same bytes', () => {
  for (const route of ['bubble', 'bubble keys', 'editor menu', 'Format menu', 'Ctrl+Alt+M'] as const) {
    test(`via the ${route}`, async ({ page }) => {
      await fresh(page);
      await startComment(page, route);
      await expect(ui(page).review.commentText).toBeFocused();
      await page.keyboard.type('Check this', { delay: 15 });
      await page.keyboard.press('Enter');
      await expect(ui(page).editor).toBeFocused();
      await onDisk(page, WANT);
    });
  }
});

test.describe('leaving and undoing', () => {
  test('Esc in a fresh note gives back the exact bytes and no note stays', async ({ page }) => {
    const u = await openMockup(page);
    await startComment(page, 'bubble');
    await expect(u.review.commentText).toBeFocused();
    await expect.poll(() => cmDoc(page)).toContain('{>><<}');
    await page.keyboard.press('Escape');
    await expect(u.review.commentNote).toHaveCount(0);
    expect(await cmDoc(page)).toBe(MOCKUP_BODY);
    await expect(u.editor).toBeFocused();
    await onDisk(page, MOCKUP_BODY);
  });

  test('a note left empty when it loses focus is removed', async ({ page }) => {
    const u = await openMockup(page);
    await startComment(page, 'bubble');
    await expect(u.review.commentText).toBeFocused();
    await u.editor.click({ position: { x: 5, y: 5 } });
    await expect(u.review.commentNote).toHaveCount(0);
    expect(await cmDoc(page)).toBe(MOCKUP_BODY);
  });

  test('Ctrl+Z in the editor after Comment + typing: the text goes first, then the comment', async ({ page }) => {
    const u = await openMockup(page);
    await startComment(page, 'bubble');
    await page.keyboard.type('Check this', { delay: 15 });
    await page.keyboard.press('Enter');
    await expect(u.editor).toBeFocused();
    await page.keyboard.press('Control+z');
    expect(await cmDoc(page)).toBe(MOCKUP_BODY.replace(PICK, `{==${PICK}==}{>><<}`));
    await page.keyboard.press('Control+z');
    expect(await cmDoc(page)).toBe(MOCKUP_BODY);
  });

  test('a point comment: Comment with the caret in blank space writes {>><<} and shows its anchor', async ({ page }) => {
    const u = await openMockup(page);
    const at = MOCKUP_BODY.indexOf('\n\n') + 1;
    await setCaret(page, at);
    await page.keyboard.press('Control+Alt+m');
    await expect(u.review.commentText).toBeFocused();
    await page.keyboard.type('Cut?', { delay: 15 });
    await page.keyboard.press('Enter');
    const doc = await cmDoc(page);
    expect(doc.slice(at, at + '{>>Cut?<<}'.length)).toBe('{>>Cut?<<}');
    await expect(u.review.point).toHaveCount(1);
    await expect(u.line('Cut?')).toHaveCount(0);
    await setCaret(page, 0);
    await expect(u.review.point).toHaveCount(1);
    await expect(u.review.commentNote).toHaveAttribute('data-point', /^(true|1)$/);
  });
});

test.describe('an existing comment (seed annotated)', () => {
  test.use({ mockConfig: { seed: 'annotated', settings: { hintsSeen: ['bubble'] } } });

  test('its note shows the text; editing it in the note changes only that line on disk', async ({ page }) => {
    const u = await openAnnotated(page);
    await expect(u.review.commentNote).toHaveCount(1);
    await expect(u.review.commentText).toHaveValue(ANNOTATED_COMMENT);
    await u.review.commentText.click();
    await expect(u.review.commentText).toBeFocused();
    await page.keyboard.press('End');
    await page.keyboard.type(' Or blue?', { delay: 15 });
    await page.keyboard.press('Tab');
    const want = ANNOTATED_BODY.replace(ANNOTATED_COMMENT, `${ANNOTATED_COMMENT} Or blue?`);
    await onDisk(page, want);
    const d = diffLines(ANNOTATED_BODY, want);
    expect(d.removed).toHaveLength(1);
    expect(d.added).toHaveLength(1);
    expect(d.added[0]).toContain('{>>Decide the colour; echo it in ch. 4? Or blue?<<}');
  });

  test('typing in the note while an autosave is in flight loses nothing (slow disk)', async ({ page }) => {
    const u = await openAnnotated(page);
    await mock.latency(page, 50);
    await u.review.commentText.click();
    await page.keyboard.press('End');
    await page.keyboard.type(' and then some more words', { delay: 40 });
    await page.keyboard.press('Enter');
    await expect(u.editor).toBeFocused();
    await onDisk(page, ANNOTATED_BODY.replace(ANNOTATED_COMMENT, `${ANNOTATED_COMMENT} and then some more words`));
  });

  test('Resolve keeps the text, removes the marks, the note and its leader, and gives the focus to the editor', async ({ page }) => {
    const u = await openAnnotated(page);
    await u.review.commentResolve.click();
    await expect(u.review.commentNote).toHaveCount(0);
    await expect(u.review.commentLeader).toHaveCount(0);
    await expect(u.editor).toBeFocused();
    const doc = await cmDoc(page);
    expect(doc).toBe(ANNOTATED_BODY.replace(`{==a colour that was not quite orange==}{>>${ANNOTATED_COMMENT}<<}`, 'a colour that was not quite orange'));
    await onDisk(page, doc);
    expect(paragraph(8, (await mock.body(page, SCENE)) ?? undefined)).toContain('burning a colour that was not quite orange and not quite anything else.');
    expect(await mock.body(page, SCENE)).not.toContain('{==');
  });

  test('hot from both ends: the highlight lights the note; the note and its text box light the highlight', async ({ page }) => {
    const u = await openAnnotated(page);
    const hl = page.locator('.cm-critic-highlight[data-note-id]').first();
    await page.mouse.move(2, 2);
    await expect(u.review.commentNote).toHaveAttribute('data-hot', 'false');
    await hl.hover();
    await expect(u.review.commentNote).toHaveAttribute('data-hot', 'true');
    await expect(hl).toHaveClass(/\bhot\b/);
    await page.mouse.move(2, 2);
    await expect(u.review.commentNote).toHaveAttribute('data-hot', 'false');
    await expect(hl).not.toHaveClass(/\bhot\b/);
    await u.review.commentNote.hover();
    await expect(hl).toHaveClass(/\bhot\b/);
    await page.mouse.move(2, 2);
    await expect(hl).not.toHaveClass(/\bhot\b/);
    await u.review.commentText.focus();
    await expect(u.review.commentText).toBeFocused();
    await expect(hl).toHaveClass(/\bhot\b/);
  });
});

test.describe('disabled across paragraphs', () => {
  test('a selection from paragraph 7 into 8: the bubble item and the editor-menu item are disabled with a reason; nothing changes', async ({ page }) => {
    const u = await openMockup(page);
    const a = await pointOfText(page, 'a lot of things');
    const b = await pointOfText(page, 'one lantern had stopped');
    await page.mouse.move(a.x, a.y);
    await page.mouse.down();
    await page.mouse.move(b.x, b.y, { steps: 8 });
    await page.mouse.up();
    const sel = await cmSelection(page);
    expect(sel.text).toContain('\n\n');
    const item = u.review.bubbleItem('comment');
    await expect(item).toHaveAttribute('aria-disabled', 'true');
    const reason = await item.getAttribute('title');
    expect(reason).toBe("A comment can't span paragraphs.");
    await item.click({ force: true });
    expect(await cmDoc(page)).toBe(MOCKUP_BODY);
    await expect(u.review.commentNote).toHaveCount(0);
    await page.mouse.click((a.x + b.x) / 2, a.y, { button: 'right' });
    await page.keyboard.press('Escape');
    await page.keyboard.press('Shift+F10');
    await expect(u.format.editorMenu).toBeVisible();
    await expect(u.review.editorMenuItem('comment')).toHaveAttribute('aria-disabled', 'true');
    await expect(u.format.editorMenu).toContainText("A comment can't span paragraphs.");
    await u.review.editorMenuItem('comment').click({ force: true });
    expect(await cmDoc(page)).toBe(MOCKUP_BODY);
  });
});

test.describe('bytes that must not be touched', () => {
  test('a CRLF scene keeps its CRLF', async ({ page }) => {
    await openSample(page);
    const u = await sceneWith(page, 'Crlf', 'a b c\r\n\r\nd\r\n');
    await setCaret(page, 2, 3);
    await page.keyboard.press('Control+Alt+m');
    await expect(u.review.commentText).toBeFocused();
    await page.keyboard.type('x', { delay: 15 });
    await page.keyboard.press('Enter');
    await onDisk(page, 'a {==b==}{>>x<<} c\r\n\r\nd\r\n', 'Crlf');
  });
});

test.describe('Indonesian', () => {
  test.use({ mockConfig: { seed: 'annotated', settings: { hintsSeen: ['bubble'], locale: 'id' } } });

  test('the note reads Komentar, Resolve is "Selesaikan komentar"; the flow works', async ({ page }) => {
    const u = await openAnnotated(page);
    await expect(u.review.commentNote).toContainText('Komentar');
    await expect(u.review.commentResolve).toHaveAttribute('aria-label', 'Selesaikan komentar');
    await selectByDrag(page, 'Tokio says');
    await expect(u.format.bubble).toBeVisible();
    await expect(u.review.bubbleItem('comment')).toHaveAttribute('aria-label', /Komentar/);
    await u.review.bubbleItem('comment').click();
    await expect(u.review.commentNote).toHaveCount(2);
    await expect(page.locator('[data-note-id="comment-1"] [data-testid="comment-text"]')).toBeFocused();
    await page.keyboard.type('Cek ini', { delay: 15 });
    await page.keyboard.press('Enter');
    await expect.poll(() => mock.body(page, SCENE)).toContain('{==Tokio says==}{>>Cek ini<<}');
  });
});

for (const scheme of ['dark', 'light'] as const) {
  test.describe(`axe (${scheme})`, () => {
    test.use({ mockConfig: { seed: 'annotated', settings: { hintsSeen: ['bubble'] } }, colorScheme: scheme });

    test('the annotated scene with the comment note: at rest, hot, editing', async ({ page }) => {
      const u = await openAnnotated(page);
      await notesSettled(page);
      expect(await axe(page), 'at rest').toEqual([]);
      await page.locator('.cm-critic-highlight[data-note-id]').first().hover();
      await expect(u.review.commentNote).toHaveAttribute('data-hot', 'true');
      await notesSettled(page);
      expect(await axe(page), 'hot').toEqual([]);
      await u.review.commentText.click();
      await expect(u.review.commentText).toBeFocused();
      expect(await axe(page), 'editing').toEqual([]);
    });
  });
}

test('the note survives a switch of the marks mode', async ({ page }) => {
  await openMockup(page);
  await startComment(page, 'Ctrl+Alt+M');
  await page.keyboard.type('Check this', { delay: 15 });
  await page.keyboard.press('Enter');
  await waitForIpc(page, 'doc_write');
  await onDisk(page, WANT);
  await setFormattingMarks(page, 'never');
  await expect(ui(page).review.commentNote).toHaveCount(1);
});

const textIn = (page: Page, id: string) => page.locator(`[data-note-id="${id}"] [data-testid="comment-text"]`);

const paste = (page: Page, text: string) =>
  page.evaluate((t) => {
    const dt = new DataTransfer();
    dt.setData('text/plain', t);
    document.activeElement!.dispatchEvent(new ClipboardEvent('paste', { clipboardData: dt, bubbles: true, cancelable: true }));
  }, text);

test.describe('the note session follows its own comment', () => {
  test('Ctrl+Z in the note: the box shows what the file holds, and the next key never brings the undone text back', async ({ page }) => {
    const u = await openMockup(page);
    await startComment(page, 'Ctrl+Alt+M');
    await expect(u.review.commentText).toBeFocused();
    await page.keyboard.type('Check this', { delay: 15 });
    await page.keyboard.press('Control+z');
    const empty = MOCKUP_BODY.replace(PICK, `{==${PICK}==}{>><<}`);
    expect(await cmDoc(page)).toBe(empty);
    await expect(u.review.commentText).toHaveValue('');
    await expect(u.review.commentText).toBeFocused();
    await page.keyboard.type('!', { delay: 15 });
    expect(await cmDoc(page)).toBe(MOCKUP_BODY.replace(PICK, `{==${PICK}==}{>>!<<}`));
    await page.keyboard.press('Enter');
    await onDisk(page, MOCKUP_BODY.replace(PICK, `{==${PICK}==}{>>!<<}`));
  });

  test('Ctrl+Z in a fresh untouched note undoes the comment: the focus goes to the editor first (no error, never <body>)', async ({ page }) => {
    const u = await openMockup(page);
    await startComment(page, 'Ctrl+Alt+M');
    await expect(u.review.commentText).toBeFocused();
    await page.keyboard.press('Control+z');
    await expect(u.review.commentNote).toHaveCount(0);
    await expect(u.editor).toBeFocused();
    expect(await cmDoc(page)).toBe(MOCKUP_BODY);
    await frames(page, 4);
    expect(await activeIs(page, '.cm-content'), 'the focus is in the editor, not on <body>').toBe(true);
  });

  test('Ctrl+. right after Comment: the focus goes to the editor before the margin hides (no error); the fresh comment goes', async ({ page }) => {
    const u = await openMockup(page);
    await startComment(page, 'Ctrl+Alt+M');
    await expect(u.review.commentText).toBeFocused();
    await page.keyboard.press('Control+.');
    await expect(u.app).toHaveAttribute('data-focus', 'true');
    await expect(u.editor).toBeFocused();
    expect(await cmDoc(page)).toBe(MOCKUP_BODY);
    await frames(page, 4);
    expect(await activeIs(page, '.cm-content'), 'the focus is in the editor, not on <body>').toBe(true);
  });

  test('the window narrows below 1,181 px while a note is written in: the focus goes to the editor before the margin hides, the text stays', async ({ page }) => {
    const u = await openMockup(page);
    await startComment(page, 'Ctrl+Alt+M');
    await expect(u.review.commentText).toBeFocused();
    await page.keyboard.type('Kept', { delay: 15 });
    await page.setViewportSize({ width: 1180, height: 900 });
    await expect(u.marginNotes).toBeHidden();
    await expect(u.editor).toBeFocused();
    await frames(page, 4);
    expect(await activeIs(page, '.cm-content'), 'the focus is in the editor, not on <body>').toBe(true);
    await onDisk(page, MOCKUP_BODY.replace(PICK, `{==${PICK}==}{>>Kept<<}`));
  });

  test('Tab out of a fresh empty note: the comment goes, nothing errors', async ({ page }) => {
    const u = await openMockup(page);
    await startComment(page, 'Ctrl+Alt+M');
    await expect(u.review.commentText).toBeFocused();
    await page.keyboard.press('Tab');
    await expect(u.review.commentNote).toHaveCount(0);
    expect(await cmDoc(page)).toBe(MOCKUP_BODY);
  });

  test('Shift+Tab from a fresh empty note to its own Resolve button: the comment goes and the focus goes to the editor, never <body>', async ({ page }) => {
    const u = await openMockup(page);
    await startComment(page, 'Ctrl+Alt+M');
    await expect(u.review.commentText).toBeFocused();
    await page.keyboard.press('Shift+Tab');
    await expect(u.review.commentNote).toHaveCount(0);
    expect(await cmDoc(page)).toBe(MOCKUP_BODY);
    await expect(u.editor).toBeFocused();
  });

  test('a pasted line break shows as a space in the box too (the file holds one line)', async ({ page }) => {
    const u = await openMockup(page);
    await startComment(page, 'Ctrl+Alt+M');
    await expect(u.review.commentText).toBeFocused();
    await paste(page, 'one\ntwo\r\n\tthree');
    await expect(u.review.commentText).toHaveValue('one two three');
    await page.keyboard.press('Enter');
    await onDisk(page, MOCKUP_BODY.replace(PICK, `{==${PICK}==}{>>one two three<<}`));
  });
});

test.describe('the note session follows its own comment (seed annotated)', () => {
  test.use({ mockConfig: { seed: 'annotated', settings: { hintsSeen: ['bubble'], formattingMarks: 'never' } } });
  const SEED_HL = `{==a colour that was not quite orange==}{>>${ANNOTATED_COMMENT}<<}`;

  test('an undo that brings back an earlier comment while another note is written in: no comment is overwritten', async ({ page }) => {
    const u = await openAnnotated(page);
    await selectByDrag(page, 'grandmother');
    await page.keyboard.press('Control+Alt+m');
    await expect(textIn(page, 'comment-1')).toBeFocused();
    await page.keyboard.type('First', { delay: 15 });
    await page.keyboard.press('Enter');
    const two = ANNOTATED_BODY.replace('grandmother', '{==grandmother==}{>>First<<}');
    await onDisk(page, two);
    await page.locator('[data-note-id="comment-1"] [data-testid="comment-resolve"]').click();
    await expect(u.review.commentNote).toHaveCount(1);
    await textIn(page, 'comment-1').click();
    await expect(textIn(page, 'comment-1')).toHaveValue(ANNOTATED_COMMENT);
    await page.keyboard.press('End');
    await page.keyboard.press('Control+z');
    expect(await cmDoc(page)).toBe(two);
    await expect(u.editor, 'the session ended: the focus is back in the editor').toBeFocused();
    await frames(page, 4);
    expect(await activeIs(page, '.cm-content')).toBe(true);
    await expect(u.review.commentNote).toHaveCount(2);
    await expect(textIn(page, 'comment-1')).toHaveValue('First');
    await expect(textIn(page, 'comment-2')).toHaveValue(ANNOTATED_COMMENT);
    await textIn(page, 'comment-2').click();
    await page.keyboard.press('End');
    await page.keyboard.type('X', { delay: 15 });
    await page.keyboard.press('Enter');
    await onDisk(page, two.replace(`${ANNOTATED_COMMENT}<<}`, `${ANNOTATED_COMMENT}X<<}`));
  });

  test('Comment with the caret touching a comment (its highlight\'s start, right after it) opens its note, never a second comment', async ({ page }) => {
    const u = await openAnnotated(page);
    for (const at of [ANNOTATED_BODY.indexOf(SEED_HL), ANNOTATED_BODY.indexOf(SEED_HL) + SEED_HL.length]) {
      await setCaret(page, at);
      await page.keyboard.press('Control+Alt+m');
      await expect(u.review.commentText).toBeFocused();
      expect(await cmDoc(page)).toBe(ANNOTATED_BODY);
      await expect(u.review.commentNote).toHaveCount(1);
      await page.keyboard.press('Escape');
      await expect(u.editor).toBeFocused();
      expect(await cmDoc(page)).toBe(ANNOTATED_BODY);
    }
  });
});

test.describe('the note being written in stays while the desk scrolls (seed perf-annotated)', () => {
  test.use({ mockConfig: { seed: 'perf-annotated', settings: { paragraphStyle: 'book', formattingMarks: 'never', hintsSeen: ['bubble'] } } });
  const LONG = 'Long Night (annotated)';

  test('scroll far from the comment mid-sentence and back: the box keeps the focus and every key', async ({ page }) => {
    const u = await openSample(page);
    await openScene(page, LONG);
    await notesSettled(page);
    const box = u.review.commentText.first();
    await expect(box).toBeVisible();
    const id = await u.review.commentNote.first().getAttribute('data-note-id');
    const before = await box.inputValue();
    await box.click();
    await page.keyboard.press('End');
    await page.keyboard.type(' abc', { delay: 15 });
    const desk = await u.editor.boundingBox();
    await page.mouse.move(desk!.x + desk!.width / 2, desk!.y + 300);
    for (let i = 0; i < 12; i++) await page.mouse.wheel(0, 1000);
    await frames(page, 6);
    expect(await activeIs(page, '[data-testid="comment-text"]'), 'still writing in the note').toBe(true);
    for (let i = 0; i < 12; i++) await page.mouse.wheel(0, -1000);
    await frames(page, 6);
    await page.keyboard.type('def', { delay: 15 });
    await expect(page.locator(`[data-note-id="${id}"] [data-testid="comment-text"]`)).toHaveValue(`${before} abcdef`);
    await page.keyboard.press('Enter');
    await expect(u.editor).toBeFocused();
    await expect.poll(async () => (await mock.body(page, LONG)) ?? '', { timeout: 6_000 }).toContain(`{>>${before} abcdef<<}`);
  });
});

test.describe('a comment ending its line (never mode)', () => {
  test.use({ mockConfig: { seed: 'mockup', settings: { hintsSeen: ['bubble'], formattingMarks: 'never' } } });
  const LAST = 'a voice behind her.';
  const COMMENTED = MOCKUP_BODY.replace(LAST, `{==${LAST}==}{>>Who?<<}`);
  const lineOfLast = async (page: Page) => (await lineShown(page)).find((l) => l.doc.includes('said '))!;

  async function commentAtLineEnd(page: Page) {
    const u = await openMockup(page);
    await selectByDrag(page, LAST);
    await expect(u.format.bubble).toBeVisible();
    await u.review.bubbleItem('comment').click();
    await expect(u.review.commentText).toBeFocused();
    await page.keyboard.type('Who?', { delay: 15 });
    await page.keyboard.press('Enter');
    await expect(u.editor).toBeFocused();
    expect(await cmDoc(page)).toBe(COMMENTED);
    expect((await cmSelection(page)).from, 'the caret after the comment').toBe(COMMENTED.indexOf('Who?<<}') + 'Who?<<}'.length);
    return u;
  }

  async function intact(page: Page, u: ReturnType<typeof ui>, shown: string) {
    const l = await lineOfLast(page);
    expect(l.shown).toBe(shown);
    for (const m of ['{==', '==}', '{>>', '<<}', '>>', '<<', '{', '}']) expect(l.shown, `the line shows ${m}`).not.toContain(m);
    await expect(u.review.commentNote).toHaveCount(1);
    await expect(u.review.commentText).toHaveValue('Who?');
    await expect(u.review.point, 'no point comment split off').toHaveCount(0);
  }

  test('End, then Space and a word: typed after the comment, the marks stay hidden, the note stays; one Ctrl+Z gives the bytes back', async ({ page }) => {
    const u = await commentAtLineEnd(page);
    await page.keyboard.press('End');
    const want = COMMENTED.replace('{>>Who?<<}', '{>>Who?<<} She');
    await page.keyboard.press('Space');
    await page.keyboard.type('She', { delay: 15 });
    expect(await cmDoc(page)).toBe(want);
    await intact(page, u, '“You’re holding it wrong,” said a voice behind her. She');
    await onDisk(page, want);
    await page.keyboard.press('Control+z');
    expect(await cmDoc(page)).toBe(COMMENTED);
    await onDisk(page, COMMENTED);
  });

  test('to the line end by ArrowLeft/ArrowRight, or a click past the line end, then Space: after the comment', async ({ page }) => {
    const u = await commentAtLineEnd(page);
    await page.keyboard.press('ArrowLeft');
    await page.keyboard.press('ArrowLeft');
    await page.keyboard.press('ArrowRight');
    await page.keyboard.press('ArrowRight');
    const end = COMMENTED.indexOf('Who?<<}') + 'Who?<<}'.length;
    expect((await cmSelection(page)).from, 'ArrowRight onto the last letter: after the comment').toBe(end);
    await page.keyboard.press('Space');
    const want = COMMENTED.replace('{>>Who?<<}', '{>>Who?<<} ');
    expect(await cmDoc(page)).toBe(want);
    await intact(page, u, '“You’re holding it wrong,” said a voice behind her. ');
    await onDisk(page, want);
    await page.keyboard.press('Control+z');
    expect(await cmDoc(page)).toBe(COMMENTED);
    const hl = page.locator('.cm-critic-highlight[data-note-id]').first();
    const box = (await hl.boundingBox())!;
    const right = (await page.locator('.cm-line', { hasText: 'said a voice' }).first().boundingBox())!;
    await page.mouse.click(Math.min(right.x + right.width - 4, box.x + box.width + 200), box.y + box.height / 2);
    await expect(u.editor).toBeFocused();
    expect((await cmSelection(page)).from, 'a click past the line end: after the comment').toBe(end);
    await page.keyboard.type('!', { delay: 15 });
    expect(await cmDoc(page)).toBe(COMMENTED.replace('{>>Who?<<}', '{>>Who?<<}!'));
    await intact(page, u, '“You’re holding it wrong,” said a voice behind her.!');
  });

  test('the report’s step 4: after End and Space, Backspace from the line end deletes the space, then the highlighted text’s last letter, never a mark or the comment; one Ctrl+Z gives the letter back', async ({ page }) => {
    const u = await commentAtLineEnd(page);
    await page.keyboard.press('End');
    await page.keyboard.press('Space');
    const spaced = COMMENTED.replace('{>>Who?<<}', '{>>Who?<<} ');
    expect(await cmDoc(page)).toBe(spaced);
    await page.keyboard.press('End');
    await page.keyboard.press('Backspace');
    expect(await cmDoc(page)).toBe(COMMENTED);
    await page.keyboard.press('Backspace');
    const want = COMMENTED.replace(`${LAST}==}`, `${LAST.slice(0, -1)}==}`);
    expect(await cmDoc(page)).toBe(want);
    await intact(page, u, '“You’re holding it wrong,” said a voice behind her');
    await onDisk(page, want);
    await page.keyboard.press('Control+z');
    expect(await cmDoc(page)).toBe(COMMENTED);
    await onDisk(page, COMMENTED);
  });

  test('mid-line: typing right after a comment goes after its `<<}`', async ({ page }) => {
    const u = await openMockup(page);
    await selectByDrag(page, 'holding it');
    await page.keyboard.press('Control+Alt+m');
    await expect(u.review.commentText).toBeFocused();
    await page.keyboard.type('Hm', { delay: 15 });
    await page.keyboard.press('Enter');
    await expect(u.editor).toBeFocused();
    await page.keyboard.type('!', { delay: 15 });
    const want = MOCKUP_BODY.replace('holding it wrong', '{==holding it==}{>>Hm<<}! wrong');
    expect(await cmDoc(page)).toBe(want);
    await onDisk(page, want);
    await page.keyboard.press('Control+z');
    expect(await cmDoc(page)).toBe(MOCKUP_BODY.replace('holding it', '{==holding it==}{>>Hm<<}'));
  });
});
