import { mkdir } from 'node:fs/promises';
import { join } from 'node:path';
import type { Page } from '@playwright/test';

import { expect, test } from '../fixtures';
import { mock } from '../helpers/ipc';
import { openSample, openScene, openWriting } from '../helpers/ui';

const outDir = () => process.env.KALEM_REVIEW_DIR ?? 'test-results/review-packs';

async function shot(page: Page, name: string) {
  await mkdir(outDir(), { recursive: true });
  await page.screenshot({ path: join(outDir(), `${name}.png`), animations: 'disabled' });
}

async function replaceSceneText(page: Page, text: string) {
  const editor = page.locator('[data-testid="editor-host"] .cm-content');
  await editor.click();
  await page.keyboard.press('Control+a');
  await page.keyboard.press('Backspace');
  await page.keyboard.insertText(text);
}

async function placeCaretInWord(page: Page, word: string) {
  await page.evaluate((target) => {
    const content = document.querySelector('[data-testid="editor-host"] .cm-content');
    if (!content) throw new Error('missing editor');
    const walker = document.createTreeWalker(content, NodeFilter.SHOW_TEXT);
    let node: Node | null;
    while ((node = walker.nextNode())) {
      const idx = (node.textContent ?? '').indexOf(target);
      if (idx >= 0) {
        const range = document.createRange();
        range.setStart(node, idx + 1);
        range.collapse(true);
        const sel = window.getSelection();
        sel?.removeAllRanges();
        sel?.addRange(range);
        return;
      }
    }
    throw new Error(`word not found: ${target}`);
  }, word);
}

test.describe('writing tools review captures (dark, uninstalled + failed + downloading)', () => {
  test('03 packs empty, 11 failed pack, 16 downloading pack, 06 thesaurus prompt', async ({ page }) => {
    await openSample(page);
    await openScene(page, 'Platform at Dusk');
    await openWriting(page);
    await page.getByTestId('settings-language-packs').scrollIntoViewIfNeeded();
    await shot(page, '03-packs-empty-dark');

    await page.evaluate(() => window.__kalemMock?.packs.failDownload('en-thesaurus', 'offline'));
    await page.getByTestId('pack-download-en-thesaurus').click();
    await expect(page.getByTestId('pack-row-en-thesaurus')).toHaveAttribute('data-state', 'failed');
    await shot(page, '11-packs-failed-dark');

    await page.evaluate(() => window.__kalemMock?.packs.setProgress('en-grammar', 1_850_000, 3_250_000));
    await expect(page.getByTestId('pack-row-en-grammar')).toHaveAttribute('data-state', 'downloading');
    await shot(page, '16-packs-downloading-dark');
    await page.keyboard.press('Escape');

    await replaceSceneText(page, 'The quiet platform waited beneath the rain.');
    await placeCaretInWord(page, 'quiet');
    await page.keyboard.press('Shift+F7');
    await expect(page.getByTestId('thesaurus-popover')).toBeVisible();
    await shot(page, '06-thesaurus-empty-pack-dark');
  });
});

for (const theme of ['dark', 'light'] as const) {
  test.describe(`writing tools review captures (${theme}, installed)`, () => {
    test.use({
      colorScheme: theme,
      mockConfig: {
        packs: {
          installed: ['en-thesaurus', 'en-grammar'],
          customWords: ['Kairxa', 'Shiomi'],
          ignoredRules: ['VeryStyle', 'AnA'],
        },
        settings: { grammarEnabled: true },
      },
    });

    test(`packs, thesaurus, grammar, and extra states (${theme})`, async ({ page, guard }) => {
      guard.allow(/thesaurus_lookup/);
      await openSample(page);
      await openScene(page, 'Platform at Dusk');
      await openWriting(page);
      await page.getByTestId('settings-custom-words').locator('summary').click();
      await page.getByTestId('settings-ignored-rules').locator('summary').click();
      await page.getByTestId('settings-language-packs').scrollIntoViewIfNeeded();
      await shot(page, theme === 'dark' ? '01-packs-dark' : '02-packs-light');
      await page.keyboard.press('Escape');

      await replaceSceneText(
        page,
        [
          'Quiet lanterns glowed along the harbour while Mara checked the ferry timetable.',
          '',
          'She held an lantern beside teh quay where the the dark water met the stone pier.',
          '',
          'Dia berjalan pelan di stasiun yang sangat sepi dan tidak ada orang di sana.',
        ].join('\n'),
      );

      await placeCaretInWord(page, 'Quiet');
      await page.keyboard.press('Shift+F7');
      await expect(page.getByTestId('thesaurus-popover')).toBeVisible();
      await shot(page, theme === 'dark' ? '04-thesaurus-dark' : '05-thesaurus-light');
      await page.keyboard.press('Escape');

      const marks = page.locator('[data-testid="editor-host"] .cm-grammar-mark');
      await expect(marks).toHaveCount(2, { timeout: 10000 });
      await placeCaretInWord(page, 'teh');
      await page.keyboard.press('Alt+Enter');
      await expect(page.getByTestId('grammar-popover')).toBeVisible();
      await shot(page, theme === 'dark' ? '07-grammar-dark' : '08-grammar-light');
      await page.keyboard.press('Escape');

      if (theme === 'dark') {
        await page.getByTestId('focus-toggle').click();
        await expect(page.getByTestId('app')).toHaveAttribute('data-focus', 'true');
        await shot(page, '12-focus-marks-dark');
        await page.keyboard.press('Escape');
        await expect(page.getByTestId('app')).toHaveAttribute('data-focus', 'false');

        const tall =
          Array.from({ length: 12 }, (_, i) => `Paragraph ${i + 1} drifted across the rainy harbour platform.`).join('\n\n') +
          '\n\nA quiet lantern waited while walking for a run of zyzzyva.';
        await replaceSceneText(page, tall);
        await placeCaretInWord(page, 'quiet');
        await page.keyboard.press('Shift+F7');
        await expect(page.getByTestId('thesaurus-popover')).toBeVisible();
        await shot(page, '09-thesaurus-bottom-dark');
        await page.keyboard.press('Escape');

        await placeCaretInWord(page, 'run');
        await page.keyboard.press('Shift+F7');
        await expect(page.getByTestId('thesaurus-more')).toBeVisible();
        await shot(page, '18-thesaurus-more-dark');
        await page.keyboard.press('Escape');

        await placeCaretInWord(page, 'walking');
        await page.keyboard.press('Shift+F7');
        await expect(page.getByTestId('thesaurus-lemma')).toBeVisible();
        await shot(page, '19-thesaurus-lemma-dark');
        await page.keyboard.press('Escape');

        await mock.failNext(page, 'thesaurus_lookup', 'io', 'read error');
        await placeCaretInWord(page, 'zyzzyva');
        await page.keyboard.press('Shift+F7');
        await expect(page.getByTestId('thesaurus-failed')).toBeVisible();
        await shot(page, '20-thesaurus-failed-dark');
        await page.keyboard.press('Escape');
      }
    });
  });
}

test.describe('writing tools review captures (Indonesian UI)', () => {
  test.use({
    mockConfig: {
      packs: {
        installed: ['en-thesaurus', 'en-grammar'],
        customWords: ['Kairxa'],
        ignoredRules: ['LongSentences'],
      },
      settings: { locale: 'id', grammarEnabled: true },
    },
  });

  test('10 grammar popover dark (AnA active), 13 ID thesaurus, 17 ID settings, 21 paused toast', async ({ page }) => {
    await openSample(page);
    await openScene(page, 'Platform at Dusk');
    await openWriting(page);
    await page.getByTestId('settings-ignored-rules').locator('summary').click();
    await page.getByTestId('settings-language-packs').scrollIntoViewIfNeeded();
    await shot(page, '17-packs-id-dark');
    await page.keyboard.press('Escape');

    await replaceSceneText(page, 'She held an lantern beside the quiet quay.');

    await placeCaretInWord(page, 'quiet');
    await page.keyboard.press('Shift+F7');
    await expect(page.getByTestId('thesaurus-popover')).toBeVisible();
    await shot(page, '13-thesaurus-id-dark');
    await page.keyboard.press('Escape');

    const marks = page.locator('[data-testid="editor-host"] .cm-grammar-mark');
    await expect(marks).toHaveCount(1, { timeout: 10000 });
    await placeCaretInWord(page, 'an');
    await page.keyboard.press('Alt+Enter');
    await expect(page.getByTestId('grammar-popover')).toBeVisible();
    await shot(page, '10-grammar-ana-id-dark');

    await page.getByTestId('grammar-pause-scene').click();
    await expect(page.getByTestId('toast')).toBeVisible();
    await shot(page, '21-grammar-paused-toast-dark');
  });
});

for (const theme of ['dark', 'light'] as const) {
  test.describe(`Indonesian Writer's Pack review captures (${theme})`, () => {
    test.use({
      colorScheme: theme,
      mockConfig: {
        packs: {
          installed: ['en-thesaurus', 'en-grammar', 'id-thesaurus', 'id-grammar'],
          customWords: ['Kairxa', 'Laksamana'],
          ignoredRules: ['IdPleonasm'],
        },
        settings: { locale: 'id', grammarEnabled: true },
      },
    });

    test(`Indonesian packs, curated thesaurus, and EYD V grammar (${theme})`, async ({ page }) => {
      await openSample(page);
      await openScene(page, 'Platform at Dusk');
      await openWriting(page);
      await page.getByTestId('settings-language-packs').evaluate((el) => el.scrollIntoView({ block: 'start', behavior: 'instant' }));
      await shot(page, theme === 'dark' ? '22-id-packs-dark' : '23-id-packs-light');
      await page.keyboard.press('Escape');

      await replaceSceneText(
        page,
        [
          'Rani menatap lampu dermaga yang redup sambil menunggu kapal malam.',
          '',
          'Dia berdiri dirumah tua itu dan memikirkan resiko yang sangat sekali berat, lalu naik ke atas tangga.',
        ].join('\n'),
      );

      await placeCaretInWord(page, 'menatap');
      await page.keyboard.press('Shift+F7');
      await expect(page.getByTestId('thesaurus-popover')).toBeVisible();
      await expect(page.getByTestId('thesaurus-register').first()).toBeVisible();
      await shot(page, theme === 'dark' ? '24-id-thesaurus-dark' : '25-id-thesaurus-light');
      await page.keyboard.press('Escape');

      const marks = page.locator('[data-testid="editor-host"] .cm-grammar-mark');
      await expect(marks).toHaveCount(2, { timeout: 10000 });
      await placeCaretInWord(page, 'dirumah');
      await page.keyboard.press('Alt+Enter');
      await expect(page.getByTestId('grammar-popover')).toBeVisible();
      await shot(page, theme === 'dark' ? '26-id-grammar-dark' : '27-id-grammar-light');
      await page.keyboard.press('Escape');
    });
  });
}
