import { expect, test } from '../fixtures';
import { ai, aiText, openAiSettings, openMemorySheet, openSampleWith } from '../helpers/ai';
import { AI_VIEWS, PANEL_VIEWS, showAiView, showPanelView, showSheetView, showTaggedWrite, type SheetView } from '../helpers/aiViews';
import { openSceneWithModel, panelOf } from '../helpers/aiTasks';
import { cmSelection, selectText } from '../helpers/ui';
import { axe } from '../helpers/axe';
import { BUILTIN_IDS, chooseTheme, openAppearance } from '../helpers/themes';

test.use({ mockConfig: { seed: 'ai-memory' } });

for (const scheme of ['dark', 'light'] as const) {
  test.describe(`axe, Utsuwa ${scheme}`, () => {
    test.use({ colorScheme: scheme });

    for (const view of AI_VIEWS) {
      test(`Settings › AI (${view}) has no violations`, async ({ page }) => {
        await showAiView(page, view);
        await expect(page.locator('html')).toHaveAttribute('data-theme', scheme);
        expect(await axe(page, '[data-testid="ai-settings"]')).toEqual([]);
      });
    }

    for (const view of ['consent', 'estimate', 'running', 'partial'] as SheetView[]) {
      test(`the ${view === 'consent' ? 'consent sheet' : `memory sheet (${view})`} has no violations`, async ({ page }) => {
        const sheet = await showSheetView(page, view);
        await expect(page.locator('html')).toHaveAttribute('data-theme', scheme);
        const testid = view === 'consent' ? 'ai-consent' : 'ai-memory-sheet';
        await expect(sheet).toHaveAttribute('data-testid', testid);
        expect(await axe(page, `[data-testid="${testid}"]`)).toEqual([]);
      });
    }
  });
}

test.describe('axe under every built-in theme', () => {
  for (const id of BUILTIN_IDS) {
    test(`${id}: Settings › AI and the memory sheet have no violations`, async ({ page }) => {
      await openSampleWith(page, () => ai(page).model({ provider: 'ollama', model: 'llama3.2' }));
      await openAppearance(page);
      await chooseTheme(page, id);
      await openAiSettings(page);
      expect(await axe(page, '[data-testid="ai-settings"]')).toEqual([]);
      await openMemorySheet(page);
      expect(await axe(page, '[data-testid="ai-memory-sheet"]')).toEqual([]);
    });
  }
});

test.describe('Indonesian', () => {
  test.use({ mockConfig: { seed: 'ai-memory', settings: { locale: 'id' } } });

  test('Settings › AI speaks Indonesian, and "Continue with ChatGPT" stays English', async ({ page }) => {
    await openSampleWith(page);
    const section = await openAiSettings(page);
    await expect(page.locator('html')).toHaveAttribute('lang', 'id');
    await expect(section).toContainText(aiText('ai.key.add', 'id'));
    await expect(section).toContainText('Tambah API key');
    await expect(section).toContainText('Uji koneksi');
    await expect(section).toContainText('Memori cerita');
    await expect(section).toContainText(aiText('ai.state.off', 'id'));
    await expect(page.getByTestId('ai-chatgpt-continue')).toHaveText('Continue with ChatGPT');
    expect(await axe(page, '[data-testid="ai-settings"]')).toEqual([]);
  });

  test('the consent and memory sheets speak Indonesian', async ({ page }) => {
    await openSampleWith(page, async () => {
      await ai(page).connect('anthropic');
      await ai(page).model({ provider: 'anthropic', model: 'anthropic-large' });
    });
    await openAiSettings(page);
    await expect(page.getByTestId('ai-memory-build')).toHaveText('Buat memori cerita…');
    await page.getByTestId('ai-memory-build').click();
    await expect(page.getByTestId('ai-memory-estimate-scenes')).toBeVisible();
    await page.getByTestId('ai-memory-start').click();
    await expect(page.getByTestId('ai-consent-allow')).toHaveText('Izinkan untuk proyek ini');
    await expect(page.getByTestId('ai-consent-cancel')).toHaveText('Nanti dulu');
    await page.getByTestId('ai-consent-allow').click();
    const result = page.getByTestId('ai-memory-result');
    await expect(result).toHaveAttribute('data-state', 'done');
    await expect(result).toContainText(aiText('ai.sheet.done', 'id').replace('{n}', '2'));
  });
});

for (const scheme of ['dark', 'light'] as const) {
  test.describe(`M9b: axe on the task panel, Utsuwa ${scheme}`, () => {
    test.use({ colorScheme: scheme });
    for (const view of PANEL_VIEWS) {
      test(`the panel (${view}) has no violations`, async ({ page }) => {
        const panel = await showPanelView(page, view);
        await expect(page.locator('html')).toHaveAttribute('data-theme', scheme);
        await expect(panel).toHaveAttribute('role', 'region');
        expect(await panel.getAttribute('aria-label') ?? (await panel.getAttribute('aria-labelledby'))).toBeTruthy();
        expect(await axe(page, '[data-testid="ai-panel"]')).toEqual([]);
        if (view === 'running') await ai(page).release();
      });
    }
  });
}

test.describe('M9b: a Write view with AI notes (seed tagged)', () => {
  test.use({ mockConfig: { seed: 'tagged' } });
  for (const scheme of ['dark', 'light'] as const) {
    test(`axe on the margin's AI notes, Utsuwa ${scheme}`, async ({ page }) => {
      await page.emulateMedia({ colorScheme: scheme });
      await showTaggedWrite(page);
      expect(await axe(page, '[data-testid="margin-notes"]')).toEqual([]);
    });
  }
});

test.describe('M9b: the keyboard', () => {
  test('the items by Shift+F10 (the editor menu) and Alt+F10 (the bubble)', async ({ page }) => {
    await openSceneWithModel(page, 'Platform at Dusk');
    await selectText(page, 'Rain drummed');
    await page.keyboard.press('Shift+F10');
    await expect(page.getByTestId('editor-menu')).toBeVisible();
    const item = page.getByTestId('editor-menu-ai-feedback');
    await expect(item).toBeVisible();
    let focused = false;
    for (let i = 0; i < 40 && !focused; i++) {
      await page.keyboard.press('ArrowDown');
      focused = await item.evaluate((el) => el === document.activeElement);
    }
    expect(focused).toBe(true);
    await page.keyboard.press('Enter');
    await expect(panelOf(page)).toHaveAttribute('data-task', 'feedback');
    await page.keyboard.press('Escape');
    await expect(panelOf(page)).toHaveCount(0);
    await selectText(page, 'Rain drummed');
    await expect(page.getByTestId('format-bubble')).toBeVisible();
    await page.keyboard.press('Alt+F10');
    const edit = page.getByTestId('format-ai-edit');
    let on = false;
    for (let i = 0; i < 20 && !on; i++) {
      on = await edit.evaluate((el) => el === document.activeElement);
      if (!on) await page.keyboard.press('ArrowRight');
    }
    expect(on).toBe(true);
    await page.keyboard.press('Enter');
    await expect(panelOf(page)).toHaveAttribute('data-task', 'edit');
  });

  test('the result is announced once (aria-live polite)', async ({ page }) => {
    await showPanelView(page, 'notes');
    const announce = page.getByTestId('ai-announce');
    await expect(announce).toHaveAttribute('aria-live', 'polite');
    await expect(announce).not.toHaveText('');
    const said = await announce.textContent();
    const changes = await announce.evaluate(
      (el) =>
        new Promise<number>((done) => {
          let n = 0;
          const o = new MutationObserver(() => n++);
          o.observe(el, { childList: true, characterData: true, subtree: true });
          setTimeout(() => (o.disconnect(), done(n)), 1_500);
        }),
    );
    expect(changes).toBe(0);
    await expect(announce).toHaveText(said!);
  });

  test('a cite works by keyboard', async ({ page }) => {
    await showPanelView(page, 'answer');
    await page.getByTestId('ai-ask-cite').first().focus();
    await page.keyboard.press('Enter');
    await expect.poll(async () => (await cmSelection(page)).text).toBe('stood at the end of the pier');
  });

  test('the Codex buttons work by keyboard', async ({ page }) => {
    await showPanelView(page, 'codex');
    const dismiss = page.getByTestId('ai-codex-suggestion').first().getByTestId('ai-codex-suggestion-dismiss');
    await dismiss.focus();
    await page.keyboard.press('Enter');
    await expect(page.getByTestId('ai-codex-suggestion')).toHaveCount(2);
    await page.getByTestId('ai-codex-suggestion').first().getByTestId('ai-codex-suggestion-create').focus();
    await page.keyboard.press('Space');
    await expect(page.getByTestId('ai-codex-suggestion')).toHaveCount(1);
  });
});
