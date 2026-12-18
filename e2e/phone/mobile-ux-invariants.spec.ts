import { expect, test } from '../fixtures';
import { MOCK_IMAGES } from '../helpers/images';
import { mock } from '../helpers/ipc';
import { openMobileComicScene, openMobileSample, openMobileScene, openMobileSettings, openMobileView } from '../helpers/mobile';
import { attachSyntheticRough } from '../helpers/sketch';
import { selectText, ui } from '../helpers/ui';

type MobileWindow = Window & {
  __kalemOnImeInset?: (imePx: number, nativeResized?: boolean, fullHeightDp?: number) => void;
  __kalemAndroidBack?: { press: () => boolean };
};

test.describe('Mobile UX invariants (F1-F27)', () => {
  test('phone spine becomes inert behind Settings, Contents, RoomSheet, and Margin, and keeps 11px labels at 320px', async ({ page }) => {
    await page.setViewportSize({ width: 320, height: 740 });
    await openMobileSample(page);
    await openMobileScene(page, 'Platform at Dusk');

    const labelSizes = await page.evaluate(() =>
      Array.from(document.querySelectorAll<HTMLElement>('[data-testid="mobile-spine"] .m-lbl')).map((el) => ({
        text: el.textContent?.trim() ?? '',
        size: parseFloat(getComputedStyle(el).fontSize),
        display: getComputedStyle(el).display,
      })),
    );
    expect(labelSizes.length).toBeGreaterThanOrEqual(4);
    for (const lbl of labelSizes) {
      expect(lbl.display, `320px label ${lbl.text} remains visible`).not.toBe('none');
      expect(lbl.size, `320px label ${lbl.text} >= 11px`).toBeGreaterThanOrEqual(11);
    }

    const isSpineInert = () => page.evaluate(() => !!document.querySelector('[data-testid="mobile-spine"]')?.hasAttribute('inert'));

    await openMobileSettings(page, 'general');
    expect(await isSpineInert(), 'spine inert behind Settings').toBe(true);
    await page.getByTestId('settings-close').click();
    expect(await isSpineInert(), 'spine live after closing Settings').toBe(false);

    await page.getByTestId('contents-toggle').click();
    await expect(page.getByTestId('contents')).toBeVisible();
    expect(await isSpineInert(), 'spine inert behind Contents').toBe(true);
    const oneLocCheck = await page.evaluate(() => {
      const c = document.querySelector<HTMLElement>('[data-testid="contents-toggle"]');
      const r = document.querySelector<HTMLElement>('[data-testid="mobile-room-toggle"]');
      return {
        contentsBar: c ? getComputedStyle(c, '::after').display : '',
        roomBar: r ? getComputedStyle(r, '::after').display : '',
      };
    });
    expect(oneLocCheck.contentsBar, 'Contents drawer suppresses second amber bar').toBe('none');
    expect(oneLocCheck.roomBar, 'Room toggle retains sole amber location bar').not.toBe('none');
    const jumpCheck = await page.evaluate(() => {
      const jump = document.querySelector<HTMLElement>('[data-testid="contents"] .sec-jump');
      const active = document.querySelector<HTMLElement>('[data-testid="contents"] [data-testid="binder-node"][aria-selected="true"]');
      if (!jump || !active) return { ok: false, jumpText: '' };
      const jr = jump.getBoundingClientRect();
      const ar = active.getBoundingClientRect();
      return { ok: ar.top >= jr.bottom - 1, jumpText: jump.textContent?.trim() ?? '' };
    });
    expect(jumpCheck.ok, 'active scene clears sticky .sec-jump header').toBe(true);
    expect(jumpCheck.jumpText.length, '.sec-jump renders visible labels').toBeGreaterThan(0);
    await page.getByTestId('mobile-contents-close').click();
    expect(await isSpineInert()).toBe(false);

    await page.getByTestId('mobile-room-toggle').click();
    await expect(page.getByTestId('mobile-room-menu')).toBeVisible();
    expect(await isSpineInert(), 'spine inert behind RoomSheet').toBe(true);
    await page.getByTestId('mobile-room-close').click();
    expect(await isSpineInert()).toBe(false);

    await page.getByTestId('mobile-margin-toggle').click();
    await expect(page.getByTestId('mobile-margin-sheet')).toBeVisible();
    expect(await isSpineInert(), 'spine inert behind non-docked Margin').toBe(true);
    await page.getByTestId('mobile-margin-close').click();
    expect(await isSpineInert()).toBe(false);
  });

  test('room-aware phone spine hides Focus/Margin outside Write, shows Return to Write, and keeps Focus/Plan/Plot geometry clean', async ({ page }) => {
    await page.setViewportSize({ width: 320, height: 740 });
    await openMobileSample(page);
    await openMobileScene(page, 'Platform at Dusk');

    await page.getByTestId('focus-toggle').click();
    await expect(page.getByTestId('focus-exit')).toBeVisible();
    const focusOverflow = await page.evaluate(() => document.documentElement.scrollWidth - window.innerWidth);
    expect(focusOverflow, 'Focus mode zero horizontal overflow at 320px').toBeLessThanOrEqual(1);
    const focusSessAlign = await page.evaluate(() => {
      const el = document.querySelector<HTMLElement>('[data-testid="mobile-focus-bar"] .m-fsess');
      return el ? getComputedStyle(el).textAlign : null;
    });
    expect(focusSessAlign).toBe('right');
    await page.getByTestId('focus-exit').click();

    await openMobileView(page, 'corkboard');
    await expect(page.getByTestId('focus-toggle')).toHaveCount(0);
    await expect(page.getByTestId('mobile-margin-toggle')).toHaveCount(0);
    await expect(page.getByTestId('mobile-return-write')).toBeVisible();

    await openMobileView(page, 'plot');
    await expect(page.getByTestId('plot-phone')).toBeVisible();
    const plotGeom = await page.evaluate(() => ({
      headerX: Math.round(document.querySelector<HTMLElement>('.p-top')!.getBoundingClientRect().left),
      padTop: parseFloat(getComputedStyle(document.querySelector<HTMLElement>('[data-testid="plot-phone"]')!).paddingTop),
      h1Size: parseFloat(getComputedStyle(document.querySelector<HTMLElement>('[data-testid="plot-phone"] h1')!).fontSize),
    }));
    expect(plotGeom.headerX, 'PhonePlot header left-anchored').toBeLessThanOrEqual(32);
    expect(plotGeom.padTop, 'PhonePlot top inset matches 16px').toBe(16);
    expect(plotGeom.h1Size, 'PhonePlot h1 matches 26px').toBe(26);

    await openMobileView(page, 'plan');
    await expect(page.getByTestId('plan-view')).toBeVisible();
    const planGeom = await page.evaluate(() => ({
      stepNameW: Math.round(document.querySelector<HTMLElement>('.st[aria-current="step"] [data-testid="plan-step-name"]')!.getBoundingClientRect().width),
      padTop: parseFloat(getComputedStyle(document.querySelector<HTMLElement>('[data-testid="plan-view"] .sheet')!).paddingTop),
      h1Size: parseFloat(getComputedStyle(document.querySelector<HTMLElement>('[data-testid="plan-view"] h1')!).fontSize),
    }));
    expect(planGeom.stepNameW, 'Plan active step name has visible width').toBeGreaterThan(40);
    expect(planGeom.padTop, 'Plan top inset matches 16px').toBe(16);
    expect(planGeom.h1Size, 'Plan h1 matches 26px').toBe(26);
    const activeStep = page.locator('[data-testid="plan-view"] .st[aria-current="step"]');
    const initialStep = await activeStep.getAttribute('data-step');
    await activeStep.focus();
    await page.keyboard.press('ArrowRight');
    const movedStep = await page.evaluate(() => document.activeElement?.getAttribute('data-step'));
    expect(movedStep, 'Plan rail supports ArrowRight roving focus').not.toBe(initialStep);
    await page.keyboard.press('ArrowLeft');
    expect(await page.evaluate(() => document.activeElement?.getAttribute('data-step'))).toBe(initialStep);

    await openMobileView(page, 'timeline');
    await expect(page.getByTestId('timeline-view')).toBeVisible();
    const timelineGeom = await page.evaluate(() => ({
      padTop: parseFloat(getComputedStyle(document.querySelector<HTMLElement>('[data-testid="timeline-view"] .head')!).paddingTop),
      h1Size: parseFloat(getComputedStyle(document.querySelector<HTMLElement>('[data-testid="timeline-view"] h1')!).fontSize),
    }));
    expect(timelineGeom.padTop, 'Timeline top inset matches 16px').toBe(16);
    expect(timelineGeom.h1Size, 'Timeline h1 matches 26px').toBe(26);

    await page.getByTestId('mobile-return-write').click();
    await expect(page.getByTestId('editor-host')).toBeVisible();
    await expect(page.getByTestId('focus-toggle')).toBeVisible();
  });

  test('phone-land Margin is modal above rail, accepts taps inside, and closes on scrim tap', async ({ page }) => {
    await openMobileSample(page);
    await openMobileScene(page, 'Platform at Dusk');
    await page.setViewportSize({ width: 844, height: 390 });
    await expect(page.locator('html')).toHaveAttribute('data-mobile-form', 'phone-land');

    await page.getByTestId('mobile-margin-toggle').click();
    const sheet = page.getByTestId('mobile-margin-sheet');
    await expect(sheet).toBeVisible();
    await expect(sheet).toHaveAttribute('aria-modal', 'true');
    const railInert = await page.evaluate(() => !!document.querySelector('[data-testid="mobile-spine"]')?.hasAttribute('inert'));
    expect(railInert, 'phone-land rail inert behind modal Margin').toBe(true);

    const syn = page.getByTestId('mobile-margin-sheet').locator('textarea').first();
    await syn.click();
    await expect(sheet).toBeVisible();

    const scrim = page.locator('.m-scrim').first();
    await expect(scrim).toBeVisible();
    await page.mouse.click(24, 195);
    await expect(sheet).toBeHidden();
    const railInertAfter = await page.evaluate(() => !!document.querySelector('[data-testid="mobile-spine"]')?.hasAttribute('inert'));
    expect(railInertAfter).toBe(false);
  });

  test('touch Undo/Redo stays scoped strictly to focused prose and Format Bar Dismiss clears selection', async ({ page }) => {
    await page.setViewportSize({ width: 390, height: 844 });
    const u = await openMobileSample(page);
    await openMobileScene(page, 'Platform at Dusk');

    await page.evaluate(() => (window as MobileWindow).__kalemOnImeInset?.(280, false));
    await expect(page.getByTestId('mobile-undo')).toHaveCount(0);

    await u.sceneTitle.click();
    await expect(page.getByTestId('mobile-undo')).toHaveCount(0);

    await u.editor.click();
    await expect(page.getByTestId('mobile-undo')).toBeVisible();
    await expect(page.getByTestId('mobile-redo')).toBeVisible();
    await page.keyboard.type(' Lantern.');
    await expect(page.getByTestId('mobile-undo')).toBeEnabled();
    await page.getByTestId('mobile-undo').click();
    const afterUndo = await page.evaluate(() => document.querySelector('[data-testid="editor-host"] .cm-content')?.textContent ?? '');
    expect(afterUndo).not.toContain('Lantern.');
    await expect(page.getByTestId('mobile-redo')).toBeEnabled();
    await page.getByTestId('mobile-redo').click();
    const afterRedo = await page.evaluate(() => document.querySelector('[data-testid="editor-host"] .cm-content')?.textContent ?? '');
    expect(afterRedo).toContain('Lantern.');

    const enteredComposition = await page.evaluate(() => {
      const content = document.querySelector<
        HTMLElement & {
          cmTile?: {
            root?: {
              view?: {
                composing: boolean;
                inputState?: { composing: number };
                state: { selection: { main: { head: number } } };
                dispatch: (tr: { changes: { from: number; insert: string } }) => void;
              };
            };
          };
        }
      >('[data-testid="editor-host"] .cm-content')!;
      content.focus();
      const view = content.cmTile?.root?.view;
      if (!view?.inputState) return false;
      view.inputState.composing = 1;
      view.dispatch({ changes: { from: view.state.selection.main.head, insert: 'k' } });
      return view.composing;
    });
    expect(enteredComposition, 'editor entered active IME composition').toBe(true);
    await expect(page.getByTestId('mobile-undo')).toBeDisabled();
    const endedComposition = await page.evaluate(() => {
      const content = document.querySelector<
        HTMLElement & {
          editContext?: EventTarget | null;
          cmTile?: {
            root?: {
              view?: {
                composing: boolean;
                observer?: { editContext?: { editContext?: EventTarget | null } | null };
              };
            };
          };
        }
      >('[data-testid="editor-host"] .cm-content')!;
      const view = content.cmTile?.root?.view;
      const ec = content.editContext ?? view?.observer?.editContext?.editContext ?? null;
      if (ec) {
        ec.dispatchEvent(new Event('compositionend'));
      } else {
        content.dispatchEvent(new CompositionEvent('compositionend', { bubbles: true, data: 'k' }));
      }
      return view?.composing ?? true;
    });
    expect(endedComposition, 'compositionend cleared CM6 composing state without a new edit').toBe(false);
    await expect(page.getByTestId('mobile-undo')).toBeEnabled();
    await page.getByTestId('mobile-undo').click();

    await page.evaluate(() => (window as MobileWindow).__kalemOnImeInset?.(0, false));
    await selectText(page, 'ferry');
    await expect(page.getByTestId('mobile-format-bar')).toBeVisible();
    await page.getByTestId('mobile-fmt-dismiss').click();
    await expect(page.getByTestId('mobile-format-bar')).toHaveCount(0);
    await expect(page.getByTestId('mobile-room-toggle')).toBeVisible();

    await selectText(page, 'ferry');
    await page.getByTestId('mobile-fmt-footnote').click();
    await page.keyboard.type('Inline focus guard');
    await page.getByTestId('mobile-comment-submit').click();
    await expect(page.getByTestId('mobile-margin-sheet')).toBeVisible();
    await page.getByTestId('notes-inline-toggle').click();
    await page.getByTestId('mobile-margin-close').click();

    const inlineInput = page.getByTestId('inline-note-input').first();
    await expect(inlineInput).toBeVisible();
    await inlineInput.click();
    await page.evaluate(() => (window as MobileWindow).__kalemOnImeInset?.(280, false));
    await expect(page.getByTestId('mobile-undo')).toHaveCount(0);
    await page.evaluate(() => (window as MobileWindow).__kalemOnImeInset?.(0, false));
  });

  test.describe('phone-land non-Write rail shows Save and Sync status', () => {
    test.use({ mockConfig: { capabilities: { sync: true }, sync: { book: 'synced', account: 'trial' } } });

    test('renders save-state and sync-state in left rail outside Write', async ({ page }) => {
      await openMobileSample(page);
      await openMobileScene(page, 'Platform at Dusk');
      await page.setViewportSize({ width: 844, height: 390 });
      await openMobileView(page, 'corkboard');
      const railSave = page.getByTestId('mobile-rail-save');
      await expect(railSave).toBeVisible();
      await expect(railSave.getByTestId('save-state')).toBeVisible();
      await expect(railSave.getByTestId('sync-state')).toBeVisible();
    });
  });

  test('phone Storyboard bar fits 320px in EN/ID and Preview shows single-page side badge and scoped dialogue drawer', async ({ page }) => {
    await page.setViewportSize({ width: 320, height: 740 });
    await page.goto('/');
    const u = ui(page);
    await page.getByTestId('welcome-template-comic').click();
    await u.welcomeTitle.fill('Single Page Phone');
    await mock.dialog(page, '/home/writer/kalem-projects');
    await u.welcomeCreate.click();
    await openMobileComicScene(page, 'Chapter 1');

    const checkBarFit = async (label: string) => {
      const overflow = await page.evaluate(() => {
        const bar = document.querySelector<HTMLElement>('[data-testid="storyboard-bar"]');
        return bar ? bar.scrollWidth - bar.clientWidth : 0;
      });
      expect(overflow, `320px storyboard-bar fits without overflow (${label})`).toBeLessThanOrEqual(1);
    };

    await checkBarFit('en pages');
    await page.getByTestId('storyboard-mode-script').click();
    await checkBarFit('en script');

    await openMobileSettings(page, 'general');
    const idRadio = u.choice('language', 'id');
    await idRadio.scrollIntoViewIfNeeded();
    await idRadio.check();
    await expect(page.locator('html')).toHaveAttribute('lang', 'id');
    await page.evaluate(() => (window as MobileWindow).__kalemAndroidBack?.press());
    await expect(u.settingsSheet).toBeHidden();
    if (await page.getByTestId('mobile-contents-scrim').isVisible()) {
      await page.evaluate(() => (window as MobileWindow).__kalemAndroidBack?.press());
      await expect(page.getByTestId('mobile-contents-scrim')).toBeHidden();
    }
    await checkBarFit('id script');
    await page.getByTestId('storyboard-mode-board').click();
    await checkBarFit('id pages');

    await attachSyntheticRough(page, 'Chapter 1', 0, MOCK_IMAGES.lanterns.b64);
    await page.getByTestId('storyboard-mode-read').click();
    await expect(page.getByTestId('storyboard-read')).toBeVisible();
    await expect(page.getByTestId('read-page-0').getByTestId('read-side-badge')).toBeVisible();
    const navOverflow = await page.evaluate(() => {
      const nav = document.querySelector<HTMLElement>('.read-nav');
      return nav ? nav.scrollWidth - nav.clientWidth : 0;
    });
    expect(navOverflow, '320px read-nav fits without horizontal overflow').toBeLessThanOrEqual(1);
    await page.getByTestId('read-dialogue-drawer-btn').click();
    await expect(page.getByTestId('read-dialogue-drawer')).toBeVisible();
    await expect(page.locator('[data-testid="read-dialogue-drawer"] .drawer-block')).toHaveCount(1);
  });
});
