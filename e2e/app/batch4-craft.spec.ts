import { expect, test } from '../fixtures';
import { axe } from '../helpers/axe';
import { openSample, openScene } from '../helpers/ui';

test.describe('Batch 4: Scene Craft, Cuttings, Chapter Flow & Desktop Read-Aloud', () => {
  test.use({ viewport: { width: 1440, height: 900 } });

  test('splits a scene, handles Escape & heading refusal, merges, uses Cuttings, Chapter Flow, and Read-Aloud', async ({ page, guard }) => {
    guard.allow(/scene_split rejected/);
    await page.addInitScript(() => {
      const fakeVoice = {
        voiceURI: 'local-en-1',
        name: 'Offline English',
        lang: 'en-US',
        localService: true,
        default: true,
      };
      const synth = {
        getVoices: () => [fakeVoice],
        speak: () => {},
        cancel: () => {},
        addEventListener: () => {},
        removeEventListener: () => {},
      };
      Object.defineProperty(window, 'speechSynthesis', {
        value: synth,
        configurable: true,
      });
      Object.defineProperty(window, 'SpeechSynthesisUtterance', {
        value: class {
          text: string;
          voice: unknown = null;
          lang = '';
          rate = 1;
          onend: (() => void) | null = null;
          onerror: ((ev: { error: string }) => void) | null = null;
          constructor(t: string) {
            this.text = t;
          }
        },
        configurable: true,
      });
    });

    const u = await openSample(page);
    await openScene(page, 'Platform at Dusk');

    await u.editor.click();
    await page.keyboard.press('Control+Home');
    await page.keyboard.press('ArrowDown');
    await page.keyboard.press('ArrowDown');

    await page.getByTestId('project-menu-open').click();
    await page.getByTestId('project-split-scene').click();
    const splitModal = page.getByTestId('split-scene-modal');
    await expect(splitModal).toBeVisible();
    await page.keyboard.press('Escape');
    await expect(splitModal).toBeHidden();

    await page.getByTestId('project-menu-open').click();
    await page.getByTestId('project-split-scene').click();
    await expect(splitModal).toBeVisible();
    expect(await axe(page)).toEqual([]);
    await page.getByTestId('split-scene-title').fill('Second Half');
    await page.getByTestId('split-scene-confirm').click();
    await expect(splitModal).toBeHidden();
    await expect(page.getByTestId('binder-node').filter({ hasText: 'Second Half' })).toBeVisible();

    const undoBtn = page.getByTestId('toast').getByRole('button', { name: 'Undo' }).first();
    await expect(undoBtn).toBeVisible();
    await undoBtn.click();
    await expect(page.getByTestId('binder-node').filter({ hasText: 'Second Half' })).toHaveCount(0);

    await u.editor.click();
    await page.keyboard.press('Control+Home');
    await page.keyboard.type('# Heading Line\n\n');
    await page.keyboard.press('Control+Home');
    await page.keyboard.press('ArrowRight');
    await page.keyboard.press('ArrowRight');
    await page.keyboard.press('ArrowRight');
    await page.getByTestId('project-menu-open').click();
    await page.getByTestId('project-split-scene').click();
    await expect(splitModal).toBeVisible();
    await page.getByTestId('split-scene-confirm').click();
    const errAlert = page.getByTestId('split-scene-error');
    await expect(errAlert).toBeVisible();
    await expect(errAlert).not.toContainText('split_inside_markup');
    await page.keyboard.press('Escape');
    await expect(splitModal).toBeHidden();

    await u.editor.click();
    await page.keyboard.press('Control+a');
    await page.getByTestId('format-menu-open').click();
    await page.getByTestId('format-menu-copy-to-cuttings').click();

    await page.getByTestId('project-menu-open').click();
    await page.getByTestId('project-cuttings').click();
    const drawer = page.getByTestId('cuttings-drawer');
    await expect(drawer).toBeVisible();
    await expect(page.getByTestId('cutting-item')).toHaveCount(1);
    expect(await axe(page)).toEqual([]);
    await page.getByTestId('cuttings-close').click();
    await expect(drawer).toBeHidden();

    await page.getByTestId('write-chapter-flow-btn').click();
    const flow = page.getByTestId('chapter-flow-view');
    await expect(flow).toBeVisible();
    await expect(page.getByTestId('chapter-flow-scene').first()).toBeVisible();
    expect(await axe(page)).toEqual([]);

    await page.setViewportSize({ width: 1440, height: 320 });
    await page.getByTestId('chapter-flow-read-aloud').click();
    const flowAloudBar = page.getByTestId('read-aloud-bar');
    await expect(flowAloudBar).toBeVisible();
    const flowScroll = flow.locator('.flow-scroll');
    for (let i = 0; i < 6; i++) {
      await page.getByTestId('read-aloud-next').click();
      const top = await flowScroll.evaluate((el) => el.scrollTop);
      if (top > 0) break;
    }
    const scrolledTop = await flowScroll.evaluate((el) => el.scrollTop);
    expect(scrolledTop).toBeGreaterThan(0);
    await page.getByTestId('read-aloud-stop').click();
    await page.setViewportSize({ width: 1440, height: 900 });

    await page.keyboard.press('Control+2');
    await expect(flow).toBeHidden();
    await page.keyboard.press('Control+1');

    await page.getByTestId('write-chapter-flow-btn').click();
    await expect(flow).toBeVisible();
    await page.keyboard.press('Control+Shift+T');
    await expect(flow).toBeHidden();
    await page.keyboard.press('Control+1');

    await page.getByTestId('write-chapter-flow-btn').click();
    await expect(flow).toBeVisible();
    await page.getByTestId('binder-node').filter({ hasText: 'Platform at Dusk' }).first().click();
    await expect(flow).toBeHidden();

    await page.getByTestId('project-menu-open').click();
    await page.getByTestId('project-read-aloud').click();
    const aloudBar = page.getByTestId('read-aloud-bar');
    await expect(aloudBar).toBeVisible();
    expect(await axe(page)).toEqual([]);

    await u.editor.click();
    await page.keyboard.type(' ');
    await expect(page.getByTestId('read-aloud-toggle')).toHaveAttribute('aria-label', 'Play');
    await page.getByTestId('read-aloud-stop').click();
    await expect(aloudBar).toBeHidden();
  });
});
