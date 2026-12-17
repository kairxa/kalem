import { SAMPLE_TITLE } from '../../src/dev/mock-backend';
import { expect, test } from '../fixtures';
import { MOCK_SCRIV_SOURCE } from '../helpers/importOutline';
import { ipcMark, mock, waitForIpc } from '../helpers/ipc';
import { openMobileContents, openMobileSample, openMobileScene, openMobileSettings, openMobileView } from '../helpers/mobile';
import { gotoWelcome, selectText } from '../helpers/ui';

type MobileWindow = Window & {
  __kalemAndroidBack?: { press: () => boolean; isRegistered: () => boolean };
  __kalemOnImeInset?: (imePx: number, nativeResized?: boolean, fullHeightDp?: number) => void;
};

test.describe('Android phone layout and touch flows', () => {
  test('renders Android phone shell with 44px touch targets and no desktop titlebar', async ({ page }) => {
    await openMobileSample(page);
    await expect(page.locator('html')).toHaveAttribute('data-platform', 'android');
    await expect(page.locator('html')).toHaveAttribute('data-mobile-form', 'phone');
    await expect(page.getByTestId('titlebar')).toHaveCount(0);
    await expect(page.getByTestId('window-close')).toHaveCount(0);
    const spine = page.getByTestId('mobile-spine');
    await expect(spine).toBeVisible();
    await expect(spine).toHaveAttribute('data-mode', 'bar');

    await expect(page.getByTestId('mobile-timeline-toggle')).toHaveCount(0);
    for (const id of ['contents-toggle', 'mobile-room-toggle', 'focus-toggle', 'mobile-margin-toggle']) {
      const box = await page.getByTestId(id).boundingBox();
      expect(box, `${id} bounding box`).not.toBeNull();
      expect(box!.width, `${id} width >= 44`).toBeGreaterThanOrEqual(44);
      expect(box!.height, `${id} height >= 44`).toBeGreaterThanOrEqual(44);
    }

    await openMobileScene(page, 'Platform at Dusk');
    const viewport = page.viewportSize()!;
    const midBox = await spine.locator('.m-mid').boundingBox();
    const saveBox = await spine.getByTestId('save-state').boundingBox();
    expect(midBox, 'mobile spine .m-mid bounding box').not.toBeNull();
    expect(saveBox, 'mobile spine save-state bounding box').not.toBeNull();
    expect(Math.abs(midBox!.x + midBox!.width / 2 - viewport.width / 2)).toBeLessThanOrEqual(4);
    expect(Math.abs(saveBox!.x + saveBox!.width / 2 - viewport.width / 2)).toBeLessThanOrEqual(4);
  });

  test.describe('narrow Indonesian phone spine with Sync pill', () => {
    test.use({ mockConfig: { capabilities: { sync: true }, settings: { locale: 'id' }, sync: { book: 'synced', account: 'trial' } } });

    test('at 320px and 360px, Sync pill stays readable, never clips to zero width, and never intercepts Focus taps', async ({ page }) => {
      for (const width of [320, 360]) {
        await page.setViewportSize({ width, height: 740 });
        await openMobileSample(page);
        await openMobileScene(page, 'Platform at Dusk');

        const spine = page.getByTestId('mobile-spine');
        const syncPill = spine.getByTestId('sync-state');
        const focusBtn = spine.getByTestId('focus-toggle');
        await expect(syncPill).toBeVisible();

        const pillBox = (await syncPill.boundingBox())!;
        const focusBox = (await focusBtn.boundingBox())!;
        expect(pillBox.width, `sync pill width at ${width}px`).toBeGreaterThan(36);
        expect(pillBox.x + pillBox.width, `sync pill right edge clears focus at ${width}px`).toBeLessThanOrEqual(focusBox.x + 1);

        const hitAtFocusLeft = await page.evaluate(({ x, y }) => {
          const el = document.elementFromPoint(x, y);
          return el?.closest('[data-testid]')?.getAttribute('data-testid') ?? null;
        }, { x: focusBox.x + 2, y: focusBox.y + focusBox.height / 2 });
        expect(hitAtFocusLeft, `left edge of Focus at ${width}px hits Focus, not sync-state`).toBe('focus-toggle');

        const pillOverflow = await syncPill.evaluate((el) => getComputedStyle(el).overflow);
        expect(pillOverflow, `sync pill keeps overflow visible for touch target at ${width}px`).toBe('visible');

        const pillEdges = await page.evaluate(({ cx, topY, bottomY }) => {
          const hitAt = (y: number) => document.elementFromPoint(cx, y)?.closest('[data-testid]')?.getAttribute('data-testid') ?? null;
          return { top: hitAt(topY), bottom: hitAt(bottomY), bottomInViewport: bottomY < window.innerHeight };
        }, { cx: pillBox.x + pillBox.width / 2, topY: pillBox.y - 14, bottomY: pillBox.y + pillBox.height + 12 });
        expect(pillEdges.bottomInViewport, `sync pill 44px target stays inside viewport at ${width}px`).toBe(true);
        expect(pillEdges.top, `top edge of 44px sync target hits sync-state at ${width}px`).toBe('sync-state');
        expect(pillEdges.bottom, `bottom edge of 44px sync target hits sync-state at ${width}px`).toBe('sync-state');
      }

      await page.setViewportSize({ width: 320, height: 640 });
      await openMobileScene(page, 'Platform at Dusk');
      await selectText(page, 'ferry');
      const bar = page.getByTestId('mobile-format-bar');
      await expect(bar).toBeVisible();
      const bounds = await bar.locator('button').evaluateAll((els) =>
        els.map((el) => {
          const r = el.getBoundingClientRect();
          return { id: el.getAttribute('data-testid'), left: r.left, right: r.right };
        }),
      );
      expect(bounds.length).toBeGreaterThan(0);
      for (const b of bounds) {
        expect(b.left, `320px format button ${b.id} left >= 0`).toBeGreaterThanOrEqual(0);
        expect(b.right, `320px format button ${b.id} right <= 320`).toBeLessThanOrEqual(320);
      }
    });
  });

  test('Contents sheet switches scenes, shows touch drag handles, and opens row menus', async ({ page }) => {
    const u = await openMobileSample(page);
    await openMobileContents(page);
    await expect(page.locator('[data-testid="contents"] [data-sortable-handle]').first()).toBeVisible();
    await u.node('Platform at Dusk').click();
    await expect(u.sceneTitle).toHaveText('Platform at Dusk');
    await expect(page.getByTestId('contents')).toHaveCount(0);

    await openMobileContents(page);
    await u.nodeMenu('Platform at Dusk').click();
    await expect(u.menuItem('Rename')).toBeVisible();
    await page.keyboard.press('Escape');
  });

  test('selection turns the bottom spine into a format bar and comment composer keeps Saved visible', async ({ page }) => {
    const u = await openMobileSample(page);
    await openMobileScene(page, 'Platform at Dusk');

    await selectText(page, 'platform');
    await expect(page.getByTestId('mobile-format-bar')).toBeVisible();
    await expect(page.getByTestId('format-bubble')).toHaveCount(0);
    await page.getByTestId('mobile-fmt-bold').tap();
    await expect(u.editor).toContainText('platform');

    await selectText(page, 'ferry');
    await expect(page.getByTestId('mobile-format-bar')).toBeVisible();
    await page.getByTestId('mobile-fmt-comment').tap();
    const composer = page.getByTestId('mobile-comment-composer');
    await expect(composer).toBeVisible();
    await expect(composer.getByTestId('save-state')).toBeVisible();
    await page.getByTestId('mobile-comment-composer-input').fill('Check lighting cue');
    await page.getByTestId('mobile-comment-submit').tap();

    const marginSheet = page.getByTestId('mobile-margin-sheet');
    await expect(marginSheet).toBeVisible();
    const noteInput = marginSheet.locator('textarea').last();
    await expect(noteInput).toHaveValue('Check lighting cue');
    await noteInput.fill('Check lighting cue updated');
    await page.getByTestId('mobile-margin-close').tap();
    await expect(marginSheet).toHaveCount(0);
    await expect(page.getByTestId('mobile-margin-dot')).toBeVisible();
    await page.getByTestId('mobile-margin-toggle').tap();
    await expect(page.getByTestId('mobile-margin-sheet').locator('textarea').last()).toHaveValue('Check lighting cue updated');
    await page.getByTestId('mobile-margin-close').tap();

    await selectText(page, 'lantern');
    await page.getByTestId('mobile-fmt-comment').tap();
    await page.getByTestId('mobile-comment-composer-input').fill('Second note');
    await page.getByTestId('mobile-comment-submit').tap();
    await expect(marginSheet).toBeVisible();
    await page.getByTestId('mobile-margin-close').tap();
    await page.getByTestId('mobile-margin-toggle').tap();
    const secondInput = marginSheet.getByTestId('mobile-note-comment').nth(1).locator('textarea');
    await secondInput.tap();
    await expect(secondInput).toBeFocused();
    await page.keyboard.type(' edited');
    await expect(secondInput).toHaveValue('Second note edited');
    await page.getByTestId('mobile-margin-close').tap();
  });

  test('Notes under the line toggle works in both Margin sheet header and Settings General', async ({ page }) => {
    await openMobileSample(page);
    await openMobileScene(page, 'Platform at Dusk');

    await selectText(page, 'ferry');
    await page.getByTestId('mobile-fmt-comment').tap();
    await page.getByTestId('mobile-comment-composer-input').fill('Inline slip note');
    await page.getByTestId('mobile-comment-submit').tap();
    await expect(page.getByTestId('mobile-margin-sheet')).toBeVisible();

    const toggle = page.getByTestId('notes-inline-toggle');
    await expect(toggle).toHaveAttribute('aria-pressed', 'false');
    await toggle.tap();
    await expect(toggle).toHaveAttribute('aria-pressed', 'true');
    await page.getByTestId('mobile-margin-close').tap();

    const slip = page.locator('.cm-inline-slip');
    await expect(slip).toHaveCount(1);
    await expect(slip.locator('.cm-inline-slip-input')).toHaveValue('Inline slip note');
    await page.locator('.cm-critic-highlight').first().tap();
    await expect(slip).not.toHaveClass(/is-open/);
    await expect(slip).toContainText('Inline slip note');
    await page.locator('.cm-critic-highlight').first().tap();
    await expect(slip).toHaveClass(/is-open/);

    await openMobileSettings(page, 'general');
    const settingsToggle = page.getByTestId('settings-notes-inline');
    await expect(settingsToggle).toBeChecked();
    await settingsToggle.uncheck();
    await expect(settingsToggle).not.toBeChecked();
    await page.keyboard.press('Escape');
    await expect(page.locator('.cm-inline-slip')).toHaveCount(0);
  });

  test('comment composer focuses input without overwriting prose, preserves drafts, and supports footnotes', async ({ page }) => {
    const u = await openMobileSample(page);
    await openMobileScene(page, 'Platform at Dusk');

    const pressBack = () => page.evaluate(() => (window as MobileWindow).__kalemAndroidBack?.press() ?? false);

    await selectText(page, 'ferry');
    await page.getByTestId('mobile-fmt-comment').click();
    const composer = page.getByTestId('mobile-comment-composer');
    await expect(composer).toBeVisible();
    await expect(page.getByTestId('mobile-comment-submit')).toBeDisabled();

    await page.keyboard.type('Keep the lantern amber');
    await expect(page.getByTestId('mobile-comment-composer-input')).toHaveValue('Keep the lantern amber');
    await expect(u.editor).toContainText('ferry');

    await page.getByTestId('mobile-comment-scrim').click({ position: { x: 20, y: 20 }, force: true });
    await expect(composer).toBeVisible();

    expect(await pressBack()).toBe(true);
    await expect(composer).toHaveCount(0);

    await selectText(page, 'ferry');
    await page.getByTestId('mobile-fmt-comment').click();
    await expect(page.getByTestId('mobile-comment-composer-input')).toHaveValue('Keep the lantern amber');
    await page.getByTestId('mobile-comment-cancel').click();
    await expect(composer).toHaveCount(0);

    await selectText(page, 'ferry');
    await page.getByTestId('mobile-fmt-comment').click();
    await expect(page.getByTestId('mobile-comment-composer-input')).toHaveValue('');
    await expect(page.getByTestId('mobile-comment-submit')).toBeDisabled();
    await page.getByTestId('mobile-comment-cancel').click();

    await selectText(page, 'ferry');
    await page.getByTestId('mobile-fmt-footnote').click();
    await expect(composer).toHaveAttribute('data-kind', 'footnote');
    await page.keyboard.type('Old ferry timetable');
    await page.getByTestId('mobile-comment-submit').click();

    const marginSheet = page.getByTestId('mobile-margin-sheet');
    await expect(marginSheet).toBeVisible();
    await page.getByTestId('notes-inline-toggle').click();
    await page.getByTestId('mobile-margin-close').click();

    const fnSlip = page.locator('.cm-inline-slip.footnote');
    await expect(fnSlip).toHaveCount(1);
    await expect(fnSlip.getByTestId('inline-note-delete')).toHaveText('Delete footnote 1');

    const longText =
      'This note grows well past one hundred and sixty characters while the writer keeps typing steadily so the inline slip must stay open without dropping a single word or widening the manuscript column.';
    const fnInput = fnSlip.getByTestId('inline-note-input');
    await fnInput.click();
    await fnInput.fill('');
    await page.keyboard.type(longText);
    await expect(fnSlip).toHaveClass(/is-open/);
    await expect(fnInput).toHaveValue(longText);

    await fnSlip.getByTestId('inline-note-toggle').click();
    await expect(fnSlip).not.toHaveClass(/is-open/);
    const cmRight = await page.evaluate(
      () => document.querySelector('[data-testid="editor-host"] .cm-content')?.getBoundingClientRect().right ?? 0,
    );
    expect(cmRight).toBeLessThanOrEqual(412);
  });

  test('typing after Add never corrupts prose, swipe on Codex mention scrolls instead of opening, and drafts survive edits', async ({
    page,
  }) => {
    const u = await openMobileSample(page);
    await openMobileScene(page, 'Platform at Dusk');

    const pressBack = () => page.evaluate(() => (window as MobileWindow).__kalemAndroidBack?.press() ?? false);

    const mention = page.locator('[data-testid="editor-host"] .cm-codex-mention').first();
    const mBox = await mention.boundingBox();
    expect(mBox).not.toBeNull();
    await page.mouse.move(mBox!.x + mBox!.width / 2, mBox!.y + mBox!.height / 2);
    await page.mouse.down();
    await page.mouse.move(mBox!.x + mBox!.width / 2, mBox!.y + mBox!.height / 2 - 48, { steps: 4 });
    await page.mouse.up();
    await expect(page.getByTestId('mobile-codex-card')).toHaveCount(0);

    await selectText(page, 'ferry');
    await page.getByTestId('mobile-fmt-comment').click();
    await page.keyboard.type('Check dusk bell');
    expect(await pressBack()).toBe(true);
    await expect(page.getByTestId('mobile-comment-composer')).toHaveCount(0);

    await page.evaluate(() => {
      const view = (document.querySelector('[data-testid="editor-host"] .cm-content') as { cmTile?: { root?: { view?: { dispatch: (t: unknown) => void } } } } | null)?.cmTile?.root?.view;
      view?.dispatch({ changes: { from: 0, insert: 'Soft ' }, selection: { anchor: 5, head: 5 } });
    });

    await page.getByTestId('mobile-margin-toggle').click();
    await expect(page.getByTestId('mobile-resume-draft')).toBeVisible();
    await page.getByTestId('mobile-resume-draft').click();
    await expect(page.getByTestId('mobile-comment-composer-input')).toHaveValue('Check dusk bell');
    await page.getByTestId('mobile-comment-submit').click();
    await expect(page.getByTestId('mobile-margin-sheet')).toBeVisible();

    const proseBefore = await u.editor.innerText();
    await page.keyboard.type('QQ');
    expect(await u.editor.innerText()).toBe(proseBefore);
    await page.getByTestId('mobile-margin-close').tap();

    await selectText(page, 'platform');
    await page.getByTestId('mobile-fmt-comment').tap();
    await page.keyboard.type('Draft A stays safe');
    expect(await pressBack()).toBe(true);
    expect(await pressBack()).toBe(true);

    await selectText(page, 'lantern');
    await page.getByTestId('mobile-fmt-comment').tap();
    await page.keyboard.type('Posted comment B');
    await page.getByTestId('mobile-comment-submit').tap();
    await expect(page.getByTestId('mobile-margin-sheet')).toBeVisible();
    await expect(page.getByTestId('mobile-margin-draft')).toHaveCount(1);
    await expect(page.getByTestId('mobile-margin-draft')).toContainText('Draft A stays safe');
    const persisted = await page.evaluate(() =>
      Object.keys(localStorage).some((k) => k.startsWith('kalem.mobileDrafts.') && (localStorage.getItem(k) ?? '').includes('Draft A stays safe')),
    );
    expect(persisted).toBe(true);
  });

  test('tapping a Codex mention opens the Codex card at the thumb and opens the entry', async ({ page }) => {
    const u = await openMobileSample(page);
    await openMobileScene(page, 'Platform at Dusk');
    const mention = page.locator('[data-testid="editor-host"] .cm-codex-mention').first();
    await expect(mention).toBeVisible();
    await mention.tap();

    const card = page.getByTestId('mobile-codex-card');
    await expect(card).toBeVisible();
    await page.waitForTimeout(900);
    await expect(card).toBeVisible();
    await expect(page.getByTestId('codex-hover')).toHaveCount(0);
    await expect(card).toHaveAttribute('data-placement', 'thumb');
    await page.getByTestId('mobile-codex-open').tap();
    await expect(card).toHaveCount(0);
    await expect(page.getByTestId('codex-hover')).toHaveCount(0);
    await expect(page.getByTestId('entry-kicker')).toBeVisible();
    await expect(u.write).toHaveAttribute('data-desk', 'entry');
  });

  test('retyped anchor blocks corruption and Select new words rescues orphaned drafts', async ({ page }) => {
    const u = await openMobileSample(page);
    await openMobileScene(page, 'Platform at Dusk');

    const pressBack = () => page.evaluate(() => (window as MobileWindow).__kalemAndroidBack?.press() ?? false);

    await selectText(page, 'ferry');
    await page.getByTestId('mobile-fmt-comment').tap();
    await page.keyboard.type('Rescue this draft');
    expect(await pressBack()).toBe(true);
    expect(await pressBack()).toBe(true);

    await page.evaluate(() => {
      const view = (document.querySelector('[data-testid="editor-host"] .cm-content') as { cmTile?: { root?: { view?: { state: { doc: { toString: () => string } }; dispatch: (t: unknown) => void } } } } | null)?.cmTile?.root?.view;
      if (!view) return;
      const text = view.state.doc.toString();
      const idx = text.indexOf('ferry');
      if (idx !== -1) {
        view.dispatch({ changes: { from: idx, to: idx + 5, insert: 'launch' } });
      }
    });

    await page.getByTestId('mobile-margin-toggle').tap();
    await expect(page.getByTestId('mobile-margin-draft')).toContainText('Comment draft');
    await page.getByTestId('mobile-resume-draft').tap();
    await expect(page.getByTestId('mobile-comment-anchor-missing')).toBeVisible();
    await expect(page.getByTestId('mobile-comment-submit')).toBeDisabled();

    await page.getByRole('button', { name: 'Select new words' }).tap();
    await expect(page.getByTestId('mobile-comment-composer')).toHaveCount(0);
    await expect(page.getByTestId('mobile-reanchor-bar')).toBeVisible();

    await selectText(page, 'launch');
    await page.getByTestId('mobile-fmt-comment').tap();
    await expect(page.getByTestId('mobile-reanchor-bar')).toHaveCount(0);
    await expect(page.getByTestId('mobile-comment-composer-input')).toHaveValue('Rescue this draft');
    await expect(page.getByTestId('mobile-comment-submit')).toBeEnabled();
    await page.getByTestId('mobile-comment-submit').tap();
    await expect(page.getByTestId('mobile-margin-sheet')).toBeVisible();
    await expect(page.getByTestId('mobile-margin-sheet').locator('textarea').last()).toHaveValue('Rescue this draft');
    await expect(u.editor).toContainText('launch');
  });

  test('long selections (>180 chars) keep full range and repeated/substring words never hijack orphaned drafts', async ({ page }) => {
    const u = await openMobileSample(page);
    await openMobileScene(page, 'Platform at Dusk');

    const pressBack = () => page.evaluate(() => (window as MobileWindow).__kalemAndroidBack?.press() ?? false);

    const longSentence =
      'Rain misted the iron awning while the ferryman coiled the wet hemp rope around the rusted bollard beside the timetable, counting down the last crossing before midnight settled over Shiomi Harbour.';
    await page.evaluate((s) => {
      const view = (document.querySelector('[data-testid="editor-host"] .cm-content') as { cmTile?: { root?: { view?: { state: { doc: { length: number } }; dispatch: (t: unknown) => void } } } } | null)?.cmTile?.root?.view;
      if (!view) return;
      const end = view.state.doc.length;
      view.dispatch({ changes: { from: end, insert: `\n\n${s}\n\nAnother ferry waited far down the quay beside a second timetable.` } });
    }, longSentence);

    await selectText(page, longSentence);
    await page.getByTestId('mobile-fmt-comment').tap();
    await page.keyboard.type('Full paragraph note');
    await page.getByTestId('mobile-comment-submit').tap();
    await expect(page.getByTestId('mobile-margin-sheet')).toBeVisible();
    const rawAfterComment = await page.evaluate(() =>
      (document.querySelector('[data-testid="editor-host"] .cm-content') as { cmTile?: { root?: { view?: { state: { doc: { toString: () => string } } } } } } | null)?.cmTile?.root?.view?.state.doc.toString() ?? '',
    );
    expect(rawAfterComment).toContain(`{==${longSentence}==}{>>Full paragraph note<<}`);
    await page.getByTestId('mobile-margin-close').tap();

    await selectText(page, 'ferry');
    await page.getByTestId('mobile-fmt-comment').tap();
    await page.keyboard.type('Do not move to ferryman or distant ferry');
    expect(await pressBack()).toBe(true);
    expect(await pressBack()).toBe(true);

    await page.evaluate(() => {
      const view = (document.querySelector('[data-testid="editor-host"] .cm-content') as { cmTile?: { root?: { view?: { state: { doc: { toString: () => string } }; dispatch: (t: unknown) => void } } } } | null)?.cmTile?.root?.view;
      if (!view) return;
      const text = view.state.doc.toString();
      const idx = text.indexOf('ferry');
      if (idx !== -1) view.dispatch({ changes: { from: idx, to: idx + 5, insert: 'ferryboat' } });
    });

    await page.getByTestId('mobile-margin-toggle').tap();
    await page.getByTestId('mobile-resume-draft').tap();
    await expect(page.getByTestId('mobile-comment-anchor-missing')).toBeVisible();
    await expect(page.getByTestId('mobile-comment-submit')).toBeDisabled();

    await page.getByRole('button', { name: 'Select new words' }).tap();
    await expect(page.getByTestId('mobile-reanchor-bar')).toBeVisible();
    expect(await pressBack()).toBe(true);
    await expect(page.getByTestId('mobile-reanchor-bar')).toHaveCount(0);

    await selectText(page, 'ferryboat');
    await page.getByTestId('mobile-fmt-footnote').tap();
    await expect(page.getByTestId('mobile-comment-composer-input')).toHaveValue('');
    await page.getByTestId('mobile-comment-cancel').tap();
    await expect(u.editor).toContainText('ferryboat');
  });

  test('part-word, CJK, >40-char undo, identical consecutive lines, and Focus clear re-anchor behave safely', async ({
    page,
  }) => {
    const u = await openMobileSample(page);
    await openMobileScene(page, 'Platform at Dusk');

    const pressBack = () => page.evaluate(() => (window as MobileWindow).__kalemAndroidBack?.press() ?? false);

    await page.evaluate(() => {
      const view = (document.querySelector('[data-testid="editor-host"] .cm-content') as { cmTile?: { root?: { view?: { state: { doc: { length: number } }; dispatch: (t: unknown) => void } } } } | null)?.cmTile?.root?.view;
      if (!view) return;
      const end = view.state.doc.length;
      view.dispatch({
        changes: {
          from: end,
          insert:
            '\n\n雨が桟橋の屋根を叩いた。\n\nThe ferry leaves at dusk.\nThe ferry leaves at dusk.\nThe ferry leaves at dusk.\n\nA forty-eight character passage for undo testing.',
        },
      });
    });

    await selectText(page, 'ferr');
    await page.getByTestId('mobile-fmt-comment').tap();
    await expect(page.getByTestId('mobile-comment-anchor-missing')).toHaveCount(0);
    await page.keyboard.type('Part-word note');
    await expect(page.getByTestId('mobile-comment-submit')).toBeEnabled();
    await page.getByTestId('mobile-comment-cancel').tap();

    await selectText(page, '桟橋');
    await page.getByTestId('mobile-fmt-footnote').tap();
    await expect(page.getByTestId('mobile-comment-anchor-missing')).toHaveCount(0);
    await page.keyboard.type('Pier note');
    await page.getByTestId('mobile-comment-submit').tap();
    await page.getByTestId('mobile-margin-close').tap();

    const longUndoText = 'A forty-eight character passage for undo testing.';
    await selectText(page, longUndoText);
    await page.getByTestId('mobile-fmt-comment').tap();
    await page.keyboard.type('Undo long quote draft');
    expect(await pressBack()).toBe(true);
    expect(await pressBack()).toBe(true);
    await page.evaluate((needle) => {
      const view = (document.querySelector('[data-testid="editor-host"] .cm-content') as { cmTile?: { root?: { view?: { state: { doc: { toString: () => string } }; dispatch: (t: unknown) => void; focus: () => void } } } } | null)?.cmTile?.root?.view;
      if (!view) return;
      const idx = view.state.doc.toString().indexOf(needle);
      if (idx >= 0) {
        view.focus();
        view.dispatch({ changes: { from: idx, to: idx + needle.length, insert: '' } });
      }
    }, longUndoText);
    await page.keyboard.press('Control+z');
    await page.getByTestId('mobile-margin-toggle').tap();
    await page.getByTestId('mobile-resume-draft').tap();
    await expect(page.getByTestId('mobile-comment-anchor-missing')).toHaveCount(0);
    await expect(page.getByTestId('mobile-comment-submit')).toBeEnabled();
    await page.getByTestId('mobile-comment-cancel').tap();

    await page.evaluate(() => {
      const view = (document.querySelector('[data-testid="editor-host"] .cm-content') as { cmTile?: { root?: { view?: { state: { doc: { toString: () => string } }; dispatch: (t: unknown) => void; focus: () => void } } } } | null)?.cmTile?.root?.view;
      if (!view) return;
      const lineIdx = view.state.doc.toString().indexOf('The ferry leaves at dusk.');
      if (lineIdx >= 0) {
        view.focus();
        view.dispatch({ selection: { anchor: lineIdx + 4, head: lineIdx + 9 }, userEvent: 'select' });
      }
    });
    await page.getByTestId('mobile-fmt-comment').tap();
    await page.keyboard.type('Line one only');
    expect(await pressBack()).toBe(true);
    expect(await pressBack()).toBe(true);
    await page.evaluate(() => {
      const view = (document.querySelector('[data-testid="editor-host"] .cm-content') as { cmTile?: { root?: { view?: { state: { doc: { toString: () => string } }; dispatch: (t: unknown) => void } } } } | null)?.cmTile?.root?.view;
      if (!view) return;
      const lineIdx = view.state.doc.toString().indexOf('The ferry leaves at dusk.');
      if (lineIdx >= 0) view.dispatch({ changes: { from: lineIdx + 4, to: lineIdx + 9, insert: 'launch' } });
    });
    await page.getByTestId('mobile-margin-toggle').tap();
    await page.getByTestId('mobile-resume-draft').tap();
    await expect(page.getByTestId('mobile-comment-anchor-missing')).toBeVisible();
    await expect(page.getByTestId('mobile-comment-submit')).toBeDisabled();

    await page.getByRole('button', { name: 'Select new words' }).tap();
    await expect(page.getByTestId('mobile-reanchor-bar')).toBeVisible();
    await page.getByTestId('focus-toggle').tap();
    await expect(u.app).toHaveAttribute('data-focus', 'true');
    expect(await pressBack()).toBe(true);
    await expect(u.app).toHaveAttribute('data-focus', 'false');
    await expect(page.getByTestId('mobile-reanchor-bar')).toHaveCount(0);
  });

  test('outer-range recovery handles full-line Backspace + Undo, repeated openers, and trailing-space undo', async ({
    page,
  }) => {
    await openMobileSample(page);
    await openMobileScene(page, 'Platform at Dusk');

    const pressBack = () => page.evaluate(() => (window as MobileWindow).__kalemAndroidBack?.press() ?? false);

    await page.evaluate(() => {
      const view = (document.querySelector('[data-testid="editor-host"] .cm-content') as { cmTile?: { root?: { view?: { state: { doc: { length: number } }; dispatch: (t: unknown) => void } } } } | null)?.cmTile?.root?.view;
      if (!view) return;
      const end = view.state.doc.length;
      view.dispatch({
        changes: {
          from: end,
          insert:
            '\n\nShe left without the ticket. She cried on the boat.\n\nThe heron lifted above the water.\n\nThe ferry leaves at dusk.\nThe ferry leaves at dusk.\nThe ferry leaves at dusk.',
        },
      });
    });

    await page.evaluate(() => {
      const view = (document.querySelector('[data-testid="editor-host"] .cm-content') as { cmTile?: { root?: { view?: { state: { doc: { toString: () => string } }; dispatch: (t: unknown) => void; focus: () => void } } } } | null)?.cmTile?.root?.view;
      if (!view) return;
      const idx = view.state.doc.toString().indexOf('She left without the ticket.');
      if (idx >= 0) {
        view.focus();
        view.dispatch({ selection: { anchor: idx, head: idx + 3 }, userEvent: 'select' });
      }
    });
    await page.getByTestId('mobile-fmt-comment').tap();
    await page.keyboard.type('First She only');
    expect(await pressBack()).toBe(true);
    expect(await pressBack()).toBe(true);
    await page.evaluate(() => {
      const view = (document.querySelector('[data-testid="editor-host"] .cm-content') as { cmTile?: { root?: { view?: { state: { doc: { toString: () => string } }; dispatch: (t: unknown) => void } } } } | null)?.cmTile?.root?.view;
      if (!view) return;
      const idx = view.state.doc.toString().indexOf('She left without the ticket. ');
      if (idx >= 0) view.dispatch({ changes: { from: idx, to: idx + 'She left without the ticket. '.length, insert: '' } });
    });
    await page.getByTestId('mobile-margin-toggle').tap();
    await page.getByTestId('mobile-resume-draft').tap();
    await expect(page.getByTestId('mobile-comment-anchor-missing')).toBeVisible();
    await expect(page.getByTestId('mobile-comment-submit')).toBeDisabled();
    await page.getByTestId('mobile-comment-cancel').tap();

    await selectText(page, 'heron');
    await page.getByTestId('mobile-fmt-comment').tap();
    await page.keyboard.type('Trailing space undo');
    expect(await pressBack()).toBe(true);
    expect(await pressBack()).toBe(true);
    await page.evaluate(() => {
      const view = (document.querySelector('[data-testid="editor-host"] .cm-content') as { cmTile?: { root?: { view?: { state: { doc: { toString: () => string } }; dispatch: (t: unknown) => void; focus: () => void } } } } | null)?.cmTile?.root?.view;
      if (!view) return;
      const idx = view.state.doc.toString().indexOf('heron ');
      if (idx >= 0) {
        view.focus();
        view.dispatch({ changes: { from: idx, to: idx + 'heron '.length, insert: '' } });
      }
    });
    await page.keyboard.press('Control+z');
    await page.getByTestId('mobile-margin-toggle').tap();
    await page.getByTestId('mobile-resume-draft').tap();
    await expect(page.getByTestId('mobile-comment-anchor-missing')).toHaveCount(0);
    await expect(page.getByTestId('mobile-comment-submit')).toBeEnabled();
    await page.getByTestId('mobile-comment-cancel').tap();

    await page.evaluate(() => {
      const view = (document.querySelector('[data-testid="editor-host"] .cm-content') as { cmTile?: { root?: { view?: { state: { doc: { toString: () => string } }; dispatch: (t: unknown) => void; focus: () => void } } } } | null)?.cmTile?.root?.view;
      if (!view) return;
      const idx = view.state.doc.toString().indexOf('The ferry leaves at dusk.\n');
      if (idx >= 0) {
        view.focus();
        view.dispatch({ selection: { anchor: idx + 4, head: idx + 9 }, userEvent: 'select' });
      }
    });
    await page.getByTestId('mobile-fmt-comment').tap();
    await page.keyboard.type('First repeated line');
    expect(await pressBack()).toBe(true);
    expect(await pressBack()).toBe(true);
    await page.evaluate(() => {
      const view = (document.querySelector('[data-testid="editor-host"] .cm-content') as { cmTile?: { root?: { view?: { state: { doc: { toString: () => string } }; dispatch: (t: unknown) => void; focus: () => void } } } } | null)?.cmTile?.root?.view;
      if (!view) return;
      const needle = 'The ferry leaves at dusk.\n';
      const idx = view.state.doc.toString().indexOf(needle);
      if (idx >= 0) {
        view.focus();
        view.dispatch({ changes: { from: idx, to: idx + needle.length, insert: '' } });
      }
    });
    await page.getByTestId('mobile-margin-toggle').tap();
    await page.getByTestId('mobile-resume-draft').tap();
    await expect(page.getByTestId('mobile-comment-anchor-missing')).toBeVisible();
    await expect(page.getByTestId('mobile-comment-submit')).toBeDisabled();
    expect(await pressBack()).toBe(true);

    await page.evaluate(() => {
      const view = (document.querySelector('[data-testid="editor-host"] .cm-content') as { cmTile?: { root?: { view?: { focus: () => void } } } } | null)?.cmTile?.root?.view;
      view?.focus();
    });
    await page.keyboard.press('Control+z');
    await page.getByTestId('mobile-margin-toggle').tap();
    await page.getByTestId('mobile-resume-draft').tap();
    await expect(page.getByTestId('mobile-comment-anchor-missing')).toHaveCount(0);
    await expect(page.getByTestId('mobile-comment-submit')).toBeEnabled();
    await page.getByTestId('mobile-comment-submit').tap();
    const docAfter = await page.evaluate(() =>
      (document.querySelector('[data-testid="editor-host"] .cm-content') as { cmTile?: { root?: { view?: { state: { doc: { toString: () => string } } } } } } | null)?.cmTile?.root?.view?.state.doc.toString() ?? '',
    );
    expect(docAfter).toContain('The {==ferry==}{>>First repeated line<<} leaves at dusk.\nThe ferry leaves at dusk.\nThe ferry leaves at dusk.');
  });

  test('dialogs focus first control and trap Shift+Tab away from background spine', async ({ page }) => {
    await openMobileSample(page);
    await openMobileScene(page, 'Platform at Dusk');

    await page.getByTestId('contents-toggle').tap();
    await expect(page.getByTestId('contents')).toBeVisible();
    const focusedInContents = await page.evaluate(() => !!document.activeElement?.closest('[data-testid="contents"]'));
    expect(focusedInContents).toBe(true);
    await page.keyboard.press('Shift+Tab');
    const inContents = await page.evaluate(() => !!document.activeElement?.closest('[data-testid="contents"]'));
    expect(inContents).toBe(true);
    await page.keyboard.press('Escape');

    await page.getByTestId('mobile-room-toggle').tap();
    await expect(page.getByTestId('mobile-room-menu')).toBeVisible();
    await expect(page.getByTestId('mobile-room-menu').getByTestId('view-tab-write')).toBeFocused();
    await page.keyboard.press('Shift+Tab');
    const inRooms = await page.evaluate(() => !!document.activeElement?.closest('[data-testid="mobile-room-menu"]'));
    expect(inRooms).toBe(true);
    await page.keyboard.press('Escape');

    await page.getByTestId('mobile-margin-toggle').tap();
    await expect(page.getByTestId('mobile-margin-sheet')).toBeVisible();
    await expect(page.getByTestId('mobile-margin-close')).toBeFocused();
    await page.keyboard.press('Shift+Tab');
    const inMargin = await page.evaluate(() => !!document.activeElement?.closest('[data-testid="mobile-margin-sheet"]'));
    expect(inMargin).toBe(true);
    await page.keyboard.press('Escape');

    await page.locator('[data-testid="editor-host"] .cm-codex-mention').first().tap();
    await expect(page.getByTestId('mobile-codex-card')).toBeVisible();
    await expect(page.getByTestId('mobile-codex-close')).toBeFocused();
    await page.keyboard.press('Shift+Tab');
    const inCodex = await page.evaluate(() => !!document.activeElement?.closest('[data-testid="mobile-codex-card"]'));
    expect(inCodex).toBe(true);
    await page.keyboard.press('Escape');
  });

  test('Focus mode shows touch exit button and conditional Android Back pops layers in order', async ({ page }) => {
    const u = await openMobileSample(page);
    await openMobileScene(page, 'Platform at Dusk');

    const backState = () =>
      page.evaluate(() => ({
        armed: (window as MobileWindow).__kalemAndroidBack?.isRegistered() ?? false,
      }));
    const pressBack = () => page.evaluate(() => (window as MobileWindow).__kalemAndroidBack?.press() ?? false);

    await expect.poll(async () => (await backState()).armed).toBe(false);
    expect(await pressBack()).toBe(false);

    await page.getByTestId('focus-toggle').click();
    await expect(u.app).toHaveAttribute('data-focus', 'true');
    await expect(page.getByTestId('mobile-spine')).toHaveCount(0);
    await expect(page.getByTestId('focus-exit')).toBeVisible();
    await expect.poll(async () => (await backState()).armed).toBe(true);

    await page.getByTestId('focus-exit').click();
    await expect(u.app).toHaveAttribute('data-focus', 'false');
    await expect(page.getByTestId('mobile-spine')).toBeVisible();
    await expect.poll(async () => (await backState()).armed).toBe(false);

    await page.getByTestId('focus-toggle').click();
    await expect(u.app).toHaveAttribute('data-focus', 'true');
    expect(await pressBack()).toBe(true);
    await expect(u.app).toHaveAttribute('data-focus', 'false');

    await openMobileContents(page);
    await expect.poll(async () => (await backState()).armed).toBe(true);
    expect(await pressBack()).toBe(true);
    await expect(page.getByTestId('contents')).toHaveCount(0);
    await expect.poll(async () => (await backState()).armed).toBe(false);
  });

  test('Plot and Outliner open natively from Contents on phone without computer placeholder and return on Back', async ({ page }) => {
    const u = await openMobileSample(page);
    for (const [view, testid] of [
      ['plot', 'plot-view'],
      ['outliner', 'outliner'],
    ] as const) {
      await openMobileView(page, view);
      await expect(page.getByTestId('mobile-not-yet')).toHaveCount(0);
      await expect(page.getByTestId(testid)).toBeVisible();
      expect(await page.evaluate(() => (window as MobileWindow).__kalemAndroidBack?.press() ?? false)).toBe(true);
      await expect(u.app).toHaveAttribute('data-view', 'write');
    }
  });

  test('IME inset bridge updates --kb and --kb-inset without double-shrinking native resizes', async ({ page }) => {
    await openMobileSample(page);
    await openMobileScene(page, 'Platform at Dusk');

    await page.evaluate(() => (window as MobileWindow).__kalemOnImeInset?.(310, false));
    await expect(page.locator('html')).toHaveAttribute('data-kb', 'open');
    const browserKb = await page.evaluate(() => ({
      kb: getComputedStyle(document.documentElement).getPropertyValue('--kb').trim(),
      inset: getComputedStyle(document.documentElement).getPropertyValue('--kb-inset').trim(),
    }));
    expect(browserKb).toEqual({ kb: '310px', inset: '310px' });

    await page.evaluate(() => (window as MobileWindow).__kalemOnImeInset?.(350, true, 839));
    await page.setViewportSize({ width: 412, height: 400 });
    await expect(page.locator('html')).toHaveAttribute('data-mobile-form', 'phone');
    const nativeKb = await page.evaluate(() => ({
      kb: getComputedStyle(document.documentElement).getPropertyValue('--kb').trim(),
      inset: getComputedStyle(document.documentElement).getPropertyValue('--kb-inset').trim(),
    }));
    expect(nativeKb).toEqual({ kb: '0px', inset: '350px' });

    await page.evaluate(() => (window as MobileWindow).__kalemOnImeInset?.(0, true, 839));
    await page.setViewportSize({ width: 412, height: 839 });
    await expect(page.locator('html')).toHaveAttribute('data-kb', 'closed');
  });

  test('phone landscape with keyboard fits left rail and right cluster cleanly; 360px overflow pops on Back', async ({ page }) => {
    await openMobileSample(page);
    await openMobileScene(page, 'Platform at Dusk');

    await page.setViewportSize({ width: 360, height: 800 });
    await selectText(page, 'platform');
    await page.getByTestId('mobile-fmt-more').click();
    await expect(page.getByTestId('mobile-fmt-overflow')).toBeVisible();
    expect(await page.evaluate(() => (window as MobileWindow).__kalemAndroidBack?.press() ?? false)).toBe(true);
    await expect(page.getByTestId('mobile-fmt-overflow')).toHaveCount(0);
    expect(await page.evaluate(() => (window as MobileWindow).__kalemAndroidBack?.press() ?? false)).toBe(true);
    await expect(page.getByTestId('mobile-format-bar')).toHaveCount(0);

    await page.setViewportSize({ width: 1067, height: 493 });
    await expect(page.locator('html')).toHaveAttribute('data-mobile-form', 'phone-land');
    await page.evaluate(() => (window as MobileWindow).__kalemOnImeInset?.(240, false));
    await expect(page.locator('html')).toHaveAttribute('data-kb', 'open');
    await expect(page.getByTestId('mobile-timeline-toggle')).toHaveCount(0);
    for (const id of ['contents-toggle', 'mobile-room-toggle', 'focus-toggle', 'mobile-margin-toggle']) {
      const box = await page.getByTestId(id).boundingBox();
      expect(box, `${id} visible above landscape keyboard`).not.toBeNull();
      expect(box!.y, `${id} top >= 0`).toBeGreaterThanOrEqual(0);
      expect(box!.y + box!.height, `${id} bottom <= 253`).toBeLessThanOrEqual(253);
    }
    await page.evaluate(() => (window as MobileWindow).__kalemOnImeInset?.(0, false));
  });

  test('pagehide flushes open edits via project_flush and phone landscape uses left rail', async ({ page }) => {
    const u = await openMobileSample(page);
    await openMobileScene(page, 'Platform at Dusk');

    await u.editor.click();
    await page.keyboard.type(' Saved on hide.', { delay: 10 });
    const since = await ipcMark(page);
    await page.evaluate(() => {
      window.dispatchEvent(new Event('pagehide'));
    });
    await waitForIpc(page, 'project_flush', { since });

    await page.setViewportSize({ width: 1067, height: 493 });
    await expect(page.locator('html')).toHaveAttribute('data-mobile-form', 'phone-land');
    await expect(page.getByTestId('mobile-spine')).toHaveAttribute('data-mode', 'rail');
    await expect(page.getByTestId('mobile-right-cluster')).toBeVisible();
  });
});

test.describe('Android Back with Sync modal sheets', () => {
  test.use({ mockConfig: { capabilities: { sync: true }, sync: { book: 'synced', account: 'trial' } } });

  test('Android Back swallows non-dismissible KeysSheet and busy PasswordSheet without closing Settings', async ({ page }) => {
    await openMobileSample(page);
    await openMobileSettings(page, 'sync');
    const pressBack = () => page.evaluate(() => (window as MobileWindow).__kalemAndroidBack?.press() ?? false);

    await page.getByTestId('sync-signout-button').click();
    await page.getByTestId('confirm-ok').click();
    await page.getByTestId('sync-signin-open').click();
    const form = page.getByTestId('sync-signin');
    await form.getByTestId('sync-signin-login').fill('layang-layang');
    await form.getByTestId('sync-signin-password').fill('hujan-gerimis-pagi-42');
    await mock.syncFailKeys(page, 1);
    await form.getByTestId('sync-signin-submit').click();

    const keysSheet = page.getByTestId('sync-keys-sheet');
    await expect(keysSheet).toBeVisible();
    expect(await pressBack()).toBe(true);
    await expect(keysSheet).toBeVisible();
    await expect(page.getByTestId('settings-sheet')).toBeVisible();

    await keysSheet.getByTestId('sync-keys-retry').click();
    await expect(keysSheet).toHaveCount(0);

    await page.getByTestId('sync-password-change-open').click();
    const passSheet = page.getByTestId('sync-password-sheet');
    await expect(passSheet).toBeVisible();

    await mock.syncHold(page, 'sync_password_change');
    await passSheet.getByTestId('sync-password-current').fill('hujan-gerimis-pagi-42');
    await passSheet.getByTestId('sync-password-action').click();
    await expect(passSheet).toHaveAttribute('data-modal-locked', 'true');

    expect(await pressBack()).toBe(true);
    await expect(passSheet).toBeVisible();
    await expect(page.getByTestId('settings-sheet')).toBeVisible();

    await mock.syncRelease(page);
    await expect(passSheet).toHaveCount(0);
    await expect(page.getByTestId('settings-sheet')).toBeVisible();
  });

  test('Settings font picker keeps name and chevron aligned with a full-card touch target', async ({ page }) => {
    await openMobileSample(page);
    await openMobileContents(page);
    await page.getByTestId('settings-open').click();
    await expect(page.getByTestId('settings-sheet')).toBeVisible();

    const btn = page.getByTestId('settings-font-button');
    await expect(btn).toBeVisible();
    const metrics = await btn.evaluate((el) => {
      const card = el.closest('.card')!.getBoundingClientRect();
      const name = el.querySelector('.name')!.getBoundingClientRect();
      const chev = el.querySelector('.chev')!.getBoundingClientRect();
      return {
        cardHeight: card.height,
        nameCenterY: name.top + name.height / 2,
        chevCenterY: chev.top + chev.height / 2,
      };
    });
    expect(metrics.cardHeight).toBeGreaterThanOrEqual(44);
    expect(Math.abs(metrics.nameCenterY - metrics.chevCenterY)).toBeLessThanOrEqual(4);

    const previewBox = await page.getByTestId('settings-font-preview').boundingBox();
    expect(previewBox).not.toBeNull();
    await page.mouse.click(previewBox!.x + 20, previewBox!.y + previewBox!.height / 2);
    await expect(page.getByTestId('settings-font-popup')).toBeVisible();
  });
});

test.describe('Android Back with ImportSheet', () => {
  test.use({ mockConfig: { seed: 'empty' } });

  test('Android Back stays locked while import runs and dismisses the finished report cleanly', async ({ page }) => {
    const u = await gotoWelcome(page);
    const pressBack = () => page.evaluate(() => (window as MobileWindow).__kalemAndroidBack?.press() ?? false);

    await u.import.open.click();
    await expect(u.import.sheet).toBeVisible();
    await mock.dialog(page, MOCK_SCRIV_SOURCE);
    await u.import.choose.click();
    await expect(u.import.sourcePath).toHaveText(MOCK_SCRIV_SOURCE);

    await mock.dialog(page, '/mock/projects');
    await mock.holdImport(page, 1);
    await u.import.run.click();
    await expect(u.import.progress).toBeVisible();

    expect(await pressBack()).toBe(true);
    await expect(u.import.sheet).toBeVisible();
    await expect(u.import.progress).toBeVisible();

    await mock.releaseImport(page);
    await expect(u.import.report).toBeVisible();

    expect(await pressBack()).toBe(true);
    await expect(u.import.sheet).toBeHidden();
    await expect(u.editor).toBeVisible();
    await expect.poll(() => page.evaluate(() => !!document.activeElement?.closest('[data-testid="write-view"]'))).toBe(true);
    expect(await page.evaluate(() => document.activeElement === document.body)).toBe(false);
  });
});

test.describe('Android phone non-Write view bottom geometry', () => {
  test.use({ mockConfig: { seed: 'research' } });

  test('non-Write views extend down to the top edge of the bottom spine without double-inset clipping', async ({ page }) => {
    await page.setViewportSize({ width: 360, height: 740 });
    await openMobileSample(page);
    await page.evaluate(() => {
      document.documentElement.style.setProperty('--safe-bottom', '24px');
    });

    const assertReachesSpine = async (testid: string) => {
      const view = page.getByTestId(testid);
      await expect(view).toBeVisible();
      const metrics = await page.evaluate((id) => {
        const el = document.querySelector<HTMLElement>(`[data-testid="${id}"]`)!.getBoundingClientRect();
        const desk = document.querySelector<HTMLElement>('main.desk')!.getBoundingClientRect();
        const spine = document.querySelector<HTMLElement>('[data-testid="mobile-spine"]')!.getBoundingClientRect();
        return { viewBottom: el.bottom, deskBottom: desk.bottom, spineTop: spine.top };
      }, testid);
      expect(Math.abs(metrics.viewBottom - metrics.spineTop), `${testid} bottom meets mobile-spine top`).toBeLessThanOrEqual(2);
      expect(Math.abs(metrics.viewBottom - metrics.deskBottom), `${testid} bottom matches main.desk bottom`).toBeLessThanOrEqual(1);
    };

    for (const [tab, testid] of [
      ['corkboard', 'corkboard'],
      ['outliner', 'outliner'],
      ['plot', 'plot-view'],
      ['codex', 'codex-view'],
      ['names', 'names-view'],
      ['plan', 'plan-view'],
      ['history', 'history-view'],
    ] as const) {
      await openMobileView(page, tab);
      await assertReachesSpine(testid);
    }

    await openMobileContents(page);
    await page.getByTestId('research-row').first().click();
    await assertReachesSpine('research-view');
  });

  test('phone auto-opens last/first scene without IME focus, falls back on trash, and opens Help from Contents footer', async ({ page }) => {
    const u = await openMobileSample(page);
    await expect(u.sceneTitle).toHaveText('Platform at Dusk');
    await expect(u.editor).toBeVisible();
    const editorFocused = await page.evaluate(() => !!document.activeElement?.closest('.cm-content'));
    expect(editorFocused, 'auto-open must not focus editor / open Android IME').toBe(false);

    await openMobileScene(page, 'Toko Alat Tulis Kisaragi');
    await page.getByTestId('mobile-room-toggle').click();
    await expect(page.getByTestId('mobile-room-menu').locator('[data-testid^="view-tab-"]')).toHaveCount(5);
    await page.getByTestId('mobile-room-close').click();
    await openMobileContents(page);
    await page.getByTestId('mobile-contents-footer').getByTestId('help-open').click();
    await expect(u.settingsSheet).toBeVisible();
    await expect(page.getByTestId('settings-page')).toHaveAttribute('data-page', 'help');
    await page.getByTestId('settings-close').click();

    await openMobileContents(page);
    await page.getByTestId('project-close').click();
    await expect(u.welcome).toBeVisible();

    await u.recent(SAMPLE_TITLE).click();
    await expect(u.sceneTitle).toHaveText('Toko Alat Tulis Kisaragi');
    const editorFocusedAfterReopen = await page.evaluate(() => !!document.activeElement?.closest('.cm-content'));
    expect(editorFocusedAfterReopen, 'reopen last scene must not focus editor / open Android IME').toBe(false);

    await openMobileContents(page);
    await u.nodeMenu('Toko Alat Tulis Kisaragi').click();
    await page.getByTestId('binder-menu-trash').click();
    await page.getByTestId('mobile-contents-close').click();
    await expect(page.getByTestId('mobile-margin-toggle')).toBeDisabled();

    await openMobileView(page, 'timeline');
    await expect(page.getByTestId('timeline-view')).toBeVisible();
    await expect(page.getByTestId('mobile-margin-toggle')).toBeEnabled();

    await openMobileContents(page);
    await page.getByTestId('project-close').click();
    await expect(u.welcome).toBeVisible();
    await u.recent(SAMPLE_TITLE).click();
    await expect(u.sceneTitle).toHaveText('Platform at Dusk');

    await page.setViewportSize({ width: 360, height: 740 });
    await page.evaluate(() => document.documentElement.style.setProperty('--safe-bottom-eff', '24px'));
    const safeCheck = await page.evaluate(() => {
      const btn = document.querySelector<HTMLElement>('[data-testid="focus-toggle"]')!.getBoundingClientRect();
      return { btnBottom: Math.round(btn.bottom), limit: window.innerHeight - 24 };
    });
    expect(safeCheck.btnBottom, '360px labeled button clears bottom safe area').toBeLessThanOrEqual(safeCheck.limit + 1);
  });
});
