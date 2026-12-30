import type { Page } from '@playwright/test';

import { expect, test } from '../fixtures';
import { axe } from '../helpers/axe';
import { mock } from '../helpers/ipc';
import { openSample, openScene, openSettings, openWriting } from '../helpers/ui';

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

test.describe('language packs in Settings › Writing', () => {
  test('downloads, fails cleanly, removes packs, and toggles grammar options with clean axe', async ({ page }) => {
    await openSample(page);
    await openScene(page, 'Platform at Dusk');
    await openWriting(page);

    const section = page.getByTestId('settings-language-packs');
    await expect(section).toBeVisible();
    await expect(page.getByTestId('pack-row-en-thesaurus')).toHaveAttribute('data-state', 'not_installed');
    await expect(page.getByTestId('pack-row-en-grammar')).toHaveAttribute('data-state', 'not_installed');
    await expect(page.getByTestId('settings-grammar-enabled')).toHaveCount(0);

    await page.evaluate(() => window.__kalemMock?.packs.failDownload('en-thesaurus', 'offline'));
    await page.getByTestId('pack-download-en-thesaurus').click();
    await expect(page.getByTestId('pack-row-en-thesaurus')).toHaveAttribute('data-state', 'failed');
    await expect(page.getByTestId('pack-row-en-thesaurus')).toContainText('Check your connection');
    await expect(page.getByTestId('pack-download-en-thesaurus')).toHaveText('Try again');

    await page.evaluate(() => window.__kalemMock?.packs.failDownload('en-thesaurus', null));
    await page.getByTestId('pack-download-en-thesaurus').click();
    await expect(page.getByTestId('pack-row-en-thesaurus')).toHaveAttribute('data-state', 'installed');

    await page.getByTestId('pack-download-en-grammar').click();
    await expect(page.getByTestId('pack-row-en-grammar')).toHaveAttribute('data-state', 'installed');
    await expect(page.getByTestId('settings-grammar-enabled')).toBeEnabled();
    await expect(page.getByTestId('settings-grammar-enabled')).not.toBeChecked();

    await page.getByTestId('settings-grammar-enabled').check();
    await expect(page.getByTestId('settings-grammar-enabled')).toBeChecked();

    await page.getByTestId('settings-grammar-dialect').click();
    await page.getByRole('option', { name: 'British' }).click();
    await expect(page.getByTestId('settings-grammar-dialect')).toContainText('British');

    await page.getByTestId('settings-grammar-preset').click();
    await page.getByRole('option', { name: 'Standard' }).click();
    await expect(page.getByTestId('settings-grammar-preset')).toContainText('Standard');

    expect(await axe(page, '[data-testid="settings-language-packs"]')).toEqual([]);

    await page.getByTestId('pack-remove-en-grammar').click();
    await expect(page.getByTestId('confirm-sheet')).toBeVisible();
    await page.getByTestId('confirm-ok').click();
    await expect(page.getByTestId('pack-row-en-grammar')).toHaveAttribute('data-state', 'not_installed');
    await expect(page.getByTestId('settings-grammar-enabled')).toHaveCount(0);
  });

  test.describe('light theme axe', () => {
    test.use({
      colorScheme: 'light',
      mockConfig: {
        packs: { installed: ['en-thesaurus', 'en-grammar'], customWords: ['Kairxa'], ignoredRules: ['VeryStyle'] },
        settings: { grammarEnabled: true },
      },
    });

    test('Language packs, thesaurus popover, and grammar popover are axe-clean in light theme', async ({ page }) => {
      await openSample(page);
      await openScene(page, 'Platform at Dusk');
      await openWriting(page);
      expect(await axe(page, '[data-testid="settings-language-packs"]')).toEqual([]);
      await page.keyboard.press('Escape');

      await replaceSceneText(page, 'Quiet lanterns glow near an test.');
      await placeCaretInWord(page, 'Quiet');
      await page.keyboard.press('Shift+F7');
      await expect(page.getByTestId('thesaurus-popover')).toBeVisible();
      expect(await axe(page, '[data-testid="thesaurus-popover"]')).toEqual([]);
      await page.keyboard.press('Escape');

      const marks = page.locator('[data-testid="editor-host"] .cm-grammar-mark');
      await expect(marks).toHaveCount(1, { timeout: 10000 });
      await marks.first().click();
      await expect(page.getByTestId('grammar-popover')).toBeVisible();
      expect(await axe(page, '[data-testid="grammar-popover"]')).toEqual([]);
    });
  });

  test('About › Sources lists Open English WordNet, Princeton WordNet, Wordnet Bahasa, and Harper', async ({ page }) => {
    await openSample(page);
    await openSettings(page, 'about');
    await page.locator('[data-testid="about-sources-packs"] summary').click();
    await expect(page.locator('[data-testid="about-pack"][data-pack-id="oewn-2025"]')).toBeVisible();
    await expect(page.locator('[data-testid="about-pack"][data-pack-id="princeton-wordnet"]')).toBeVisible();
    await expect(page.locator('[data-testid="about-pack"][data-pack-id="wordnet-bahasa"]')).toBeVisible();
    await expect(page.locator('[data-testid="about-pack"][data-pack-id="harper"]')).toBeVisible();
  });
});

test.describe('English dictionary & thesaurus popover', () => {
  test('prompts to download when pack is missing and opens Language packs', async ({ page }) => {
    await openSample(page);
    await openScene(page, 'Platform at Dusk');
    await replaceSceneText(page, 'The quiet platform waited.');
    await placeCaretInWord(page, 'quiet');
    await page.keyboard.press('Shift+F7');

    const pop = page.getByTestId('thesaurus-popover');
    await expect(pop).toBeVisible();
    await expect(page.getByTestId('thesaurus-not-installed')).toBeVisible();
    await page.getByTestId('thesaurus-open-settings').click();
    await expect(page.getByTestId('settings-language-packs')).toBeVisible();
  });

  test.describe('with thesaurus pack installed', () => {
    test.use({ mockConfig: { packs: { installed: ['en-thesaurus'] } } });

    test('looks up lemma, folds long senses, replaces preserving case, and supports undo', async ({ page }) => {
      await openSample(page);
      await openScene(page, 'Platform at Dusk');
      await replaceSceneText(page, 'Quiet lanterns glow while walking near a run of petrichor.');

      await placeCaretInWord(page, 'Quiet');
      await page.keyboard.press('Shift+F7');
      const pop = page.getByTestId('thesaurus-popover');
      await expect(pop).toBeVisible();
      await expect(page.getByTestId('thesaurus-word')).toHaveText('Quiet');
      await expect(page.getByTestId('thesaurus-syn').first()).toHaveText('hushed');
      await expect(page.getByTestId('thesaurus-syn').first()).toBeFocused();
      expect(await axe(page, '[data-testid="thesaurus-popover"]')).toEqual([]);

      await page.getByTestId('thesaurus-syn').first().click();
      await expect(pop).toHaveCount(0);
      await expect(page.locator('[data-testid="editor-host"] .cm-content')).toContainText('Hushed lanterns glow');

      await page.keyboard.press('Control+z');
      await expect(page.locator('[data-testid="editor-host"] .cm-content')).toContainText('Quiet lanterns glow');

      await placeCaretInWord(page, 'walking');
      await page.keyboard.press('Shift+F7');
      await expect(page.getByTestId('thesaurus-lemma')).toHaveText('walk');
      await page.keyboard.press('Escape');

      await placeCaretInWord(page, 'run');
      await page.keyboard.press('Shift+F7');
      await expect(page.getByTestId('thesaurus-sense')).toHaveCount(3);
      await page.getByTestId('thesaurus-more').click();
      await expect(page.getByTestId('thesaurus-sense')).toHaveCount(6);
      await page.keyboard.press('Escape');

      await placeCaretInWord(page, 'petrichor');
      await page.keyboard.press('Shift+F7');
      await expect(page.getByTestId('thesaurus-sense')).toHaveCount(1);
      await expect(page.getByTestId('thesaurus-syn')).toHaveCount(0);
      await page.keyboard.press('Escape');
    });
  });
});

test.describe('English grammar checker', () => {
  test.use({
    mockConfig: {
      packs: { installed: ['en-grammar'] },
      settings: { grammarEnabled: true },
    },
  });

  test('underlines issues, skips Codex names and Indonesian, applies fixes, adds words, ignores rules, and pauses scene', async ({ page }) => {
    await openSample(page);
    await openScene(page, 'Platform at Dusk');

    const text = [
      'Mara held an test near teh lantern on the the pier.',
      '',
      'Dia berjalan pelan di stasiun yang sangat sepi dan tidak ada orang di sana.',
    ].join('\n');
    await replaceSceneText(page, text);

    const marks = page.locator('[data-testid="editor-host"] .cm-grammar-mark');
    await expect(marks).toHaveCount(3, { timeout: 10000 });
    await expect(marks.filter({ hasText: 'Mara' })).toHaveCount(0);
    await expect(marks.filter({ hasText: 'stasiun' })).toHaveCount(0);

    await marks.filter({ hasText: /^an$/ }).click();
    const pop = page.getByTestId('grammar-popover');
    await expect(pop).toBeVisible();
    await expect(pop).toHaveAttribute('data-kind', 'grammar');
    expect(await axe(page, '[data-testid="grammar-popover"]')).toEqual([]);

    await page.getByTestId('grammar-fix').first().click();
    await expect(pop).toHaveCount(0);
    await expect(page.locator('[data-testid="editor-host"] .cm-content')).toContainText('Mara held a test');
    await expect(marks).toHaveCount(2, { timeout: 10000 });

    await placeCaretInWord(page, 'teh');
    await page.keyboard.press('Alt+Enter');
    await expect(pop).toBeVisible();
    await expect(pop).toHaveAttribute('data-kind', 'spelling');
    await expect(page.getByTestId('grammar-ignore-rule')).toHaveCount(0);
    await expect(page.getByTestId('grammar-fix').first()).toBeFocused();
    await page.getByTestId('grammar-add-word').click();
    await expect(pop).toHaveCount(0);
    await expect(marks).toHaveCount(1, { timeout: 10000 });

    await marks.first().click();
    await expect(pop).toBeVisible();
    await page.getByTestId('grammar-ignore-rule').click();
    await expect(pop).toHaveCount(0);
    await expect(marks).toHaveCount(0, { timeout: 10000 });
    await expect(page.getByTestId('toast').getByRole('button', { name: 'Undo' })).toBeVisible();

    await openWriting(page);
    await expect(page.getByTestId('settings-custom-words')).toBeVisible();
    await expect(page.getByTestId('settings-ignored-rules')).toBeVisible();
    await page.getByTestId('settings-ignored-rules').locator('summary').click();
    await page.getByTestId('settings-ignored-rules').locator('button').click();
    await page.keyboard.press('Escape');

    await expect(marks).toHaveCount(1, { timeout: 10000 });
    await marks.first().click();
    await expect(pop).toBeVisible();
    await page.getByTestId('grammar-pause-scene').click();
    await expect(marks).toHaveCount(0, { timeout: 5000 });
    await page.getByTestId('toast').getByRole('button', { name: 'Resume' }).click();
    await expect(marks).toHaveCount(1, { timeout: 10000 });

    await page.getByTestId('focus-toggle').click();
    await expect(page.getByTestId('app')).toHaveAttribute('data-focus', 'true');
    const focusStyle = await marks.first().evaluate((el) => getComputedStyle(el).textDecorationColor);
    expect(focusStyle).toBeTruthy();
  });

  test('local pack import rejects bad signature and accepts valid zip', async ({ page, guard }) => {
    guard.allow(/pack_import|signature/i);
    await openSample(page);
    await openWriting(page);

    await mock.dialog(page, '/tmp/en-thesaurus-bad-sig.zip');
    await page.getByTestId('pack-import-en-thesaurus').click();
    await expect(page.getByTestId('pack-row-en-thesaurus')).toHaveAttribute('data-state', 'not_installed');

    await mock.dialog(page, '/tmp/en-thesaurus-2025.1.zip');
    await page.getByTestId('pack-import-en-thesaurus').click();
    await expect(page.getByTestId('pack-row-en-thesaurus')).toHaveAttribute('data-state', 'installed');
  });
});

test.describe('Indonesian Writer’s Pack', () => {
  test.use({
    mockConfig: {
      packs: { installed: ['id-thesaurus', 'id-grammar'] },
      settings: { grammarEnabled: true },
    },
  });

  test('shows Indonesian packs, curated register/nuance thesaurus, and EYD V grammar rules', async ({ page }) => {
    await openSample(page);
    await openWriting(page);

    await expect(page.getByTestId('pack-row-id-thesaurus')).toHaveAttribute('data-state', 'installed');
    await expect(page.getByTestId('pack-row-id-grammar')).toHaveAttribute('data-state', 'installed');
    await expect(page.getByTestId('settings-grammar-dialect')).toHaveCount(0);
    await expect(page.getByTestId('settings-grammar-preset')).toHaveCount(0);
    expect(await axe(page, '[data-testid="settings-language-packs"]')).toEqual([]);
    await page.keyboard.press('Escape');

    await openScene(page, 'Platform at Dusk');
    const text = [
      'Dia menatap hujan dari beranda yang sunyi dan berjalan pelan-pelan.',
      '',
      'Dia duduk dirumah sambil menimbang resiko roti yang di makan kucing itu. "Aku tidak peduli soal resiko," katanya.',
    ].join('\n');
    await replaceSceneText(page, text);

    await placeCaretInWord(page, 'menatap');
    await page.keyboard.press('Shift+F7');
    const tpop = page.getByTestId('thesaurus-popover');
    await expect(tpop).toBeVisible();
    await expect(tpop.getByTestId('thesaurus-register').first()).toBeVisible();
    await expect(tpop.getByTestId('thesaurus-nuance').first()).toBeVisible();
    expect(await axe(page, '[data-testid="thesaurus-popover"]')).toEqual([]);
    await tpop.getByTestId('thesaurus-syn').filter({ hasText: 'memandang' }).first().click();
    await expect(tpop).toHaveCount(0);
    await expect(page.locator('[data-testid="editor-host"] .cm-content')).toContainText('Dia memandang hujan');

    const marks = page.locator('[data-testid="editor-host"] .cm-grammar-mark');
    await expect(marks).toHaveCount(3, { timeout: 10000 });
    await expect(marks.filter({ hasText: 'pelan-pelan' })).toHaveCount(0);
    await expect(marks.filter({ hasText: 'resiko' })).toHaveCount(1);

    await marks.filter({ hasText: 'dirumah' }).click();
    const gpop = page.getByTestId('grammar-popover');
    await expect(gpop).toBeVisible();
    await expect(gpop).toHaveAttribute('data-kind', 'spelling');
    expect(await axe(page, '[data-testid="grammar-popover"]')).toEqual([]);
    await page.getByTestId('grammar-fix').first().click();
    await expect(gpop).toHaveCount(0);
    await expect(page.locator('[data-testid="editor-host"] .cm-content')).toContainText('duduk di rumah');
    await expect(marks).toHaveCount(2, { timeout: 10000 });
  });
});
