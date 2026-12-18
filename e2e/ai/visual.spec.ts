import type { Locator, Page } from '@playwright/test';

import { expect, test } from '../fixtures';
import { ai, openAiSettings, openMemorySheet, openSampleWith } from '../helpers/ai';
import { PANEL_VIEWS, showAiView, showPanelView, showSheetView, showTaggedWrite, type PanelView } from '../helpers/aiViews';
import { distinctFrames, frameContrast, frameStrip, startProbe, stopProbe } from '../helpers/frameStrip';
import { chooseTheme, openAppearance } from '../helpers/themes';
import { settled, ui } from '../helpers/ui';

test.use({ mockConfig: { seed: 'ai-memory' } });

const dynamic = (page: Page) => [page.locator('[data-testid="recent-item"] .rd'), ui(page).saveState, ui(page).toasts];

async function settle(page: Page, target?: Locator) {
  await page.evaluate(() => document.fonts.ready);
  await page.mouse.move(0, 0);
  await page.waitForTimeout(450);
  await settled(page);
  await page.evaluate(() => {
    for (const el of document.querySelectorAll<HTMLElement>('*')) {
      if (el.scrollLeft) el.scrollTo({ left: 0, behavior: 'instant' });
    }
  });
  if (target) await target.evaluate((el) => el.scrollIntoView({ block: 'start', inline: 'nearest', behavior: 'instant' }));
  await page.evaluate(() => new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(() => r(null)))));
  await page.waitForTimeout(150);
}

const shot = async (page: Page, name: string) => expect(page).toHaveScreenshot(name, { mask: dynamic(page) });
const states = (page: Page) => page.getByTestId('ai-provider').evaluateAll((els) => els.map((e) => `${e.getAttribute('data-provider')}:${e.getAttribute('data-state')}`));

test.describe('Settings › AI', () => {
  test('ai-settings.png: nothing connected, the section at the top of the sheet', async ({ page }) => {
    const section = await showAiView(page, 'nothing');
    expect(await states(page)).toEqual(['anthropic:off', 'openai:off', 'gemini:off', 'openrouter:off', 'chatgpt:off', 'ollama:connected', 'custom:off']);
    await expect(page.getByTestId('ai-memory-status')).toHaveAttribute('data-built', '3');
    await settle(page, section);
    await shot(page, 'ai-settings.png');
  });

  test('ai-settings-connected.png: Anthropic and ChatGPT set up, Claude chosen, the story memory half built', async ({ page }) => {
    await openSampleWith(page, async () => {
      await ai(page).connect('anthropic');
      await ai(page).connect('chatgpt', { account: 'writer@example.com' });
      await ai(page).model({ provider: 'anthropic', model: 'anthropic-large' });
    });
    const section = await openAiSettings(page);
    expect(await states(page)).toEqual(['anthropic:connected', 'openai:off', 'gemini:off', 'openrouter:off', 'chatgpt:connected', 'ollama:connected', 'custom:off']);
    await expect(page.getByTestId('ai-model-select')).toHaveAttribute('data-value', 'anthropic:anthropic-large');
    await settle(page, section);
    await shot(page, 'ai-settings-connected.png');
  });

  test.describe('light', () => {
    test.use({ colorScheme: 'light' });
    test('ai-settings-light.png: nothing connected, Utsuwa Light', async ({ page }) => {
      const section = await showAiView(page, 'nothing');
      await expect(page.locator('html')).toHaveAttribute('data-theme', 'light');
      await settle(page, section);
      await shot(page, 'ai-settings-light.png');
    });
  });

  test.describe('Indonesian', () => {
    test.use({ mockConfig: { seed: 'ai-memory', settings: { locale: 'id' } } });
    test('ai-settings-id.png: the section in Indonesian', async ({ page }) => {
      await openSampleWith(page);
      const section = await openAiSettings(page);
      await expect(page.getByTestId('ai-settings-title')).toBeVisible();
      await expect(section).toContainText('Tambah API key');
      await expect(page.getByTestId('ai-chatgpt-continue')).toHaveText('Continue with ChatGPT');
      await settle(page, section);
      await shot(page, 'ai-settings-id.png');
    });
  });

  test('ai-endpoint-form.png: Set up… on your own endpoint, typed, the address it would call shown (§14 #40)', async ({ page }) => {
    await openSampleWith(page);
    const section = await openAiSettings(page);
    const row = page.locator('[data-testid="ai-provider"][data-provider="custom"]');
    await row.getByTestId('ai-endpoint-setup').click();
    await page.getByTestId('ai-endpoint-name').fill('Studio server');
    await page.getByTestId('ai-endpoint-url').fill('http://192.168.1.5:1234');
    await expect(page.getByTestId('ai-endpoint-http-note')).toBeVisible();
    void section;
    await settle(page, row);
    await shot(page, 'ai-endpoint-form.png');
  });

  test('ai-settings-endpoint.png: your own endpoint saved and chosen, a cloud gateway with no list, the model id typed (§14 #40)', async ({ page }) => {
    await openSampleWith(page, async () => {
      await ai(page).endpoint({ name: 'Gateway', baseUrl: 'https://llm.example.org/v1', format: 'anthropic_messages' });
      await ai(page).models('custom', []);
      await ai(page).model({ provider: 'custom', model: 'gateway-model' });
    });
    const section = await openAiSettings(page);
    const row = page.locator('[data-testid="ai-provider"][data-provider="custom"]');
    await expect(row).toHaveAttribute('data-state', 'connected');
    void section;
    await settle(page, row);
    await shot(page, 'ai-settings-endpoint.png');
  });

  test('ai-key-form.png: the key form open on Anthropic, empty', async ({ page }) => {
    const section = await showAiView(page, 'key-form');
    await expect(page.getByTestId('ai-key-input')).toHaveValue('');
    await expect(page.getByTestId('ai-key-input')).toHaveAttribute('type', 'password');
    await settle(page, section);
    await shot(page, 'ai-key-form.png');
  });

  test('ai-chatgpt-waiting.png: waiting for the browser, with Cancel', async ({ page }) => {
    const section = await showAiView(page, 'chatgpt-waiting');
    await expect(page.getByTestId('ai-signin-cancel')).toBeVisible();
    await settle(page, section);
    await shot(page, 'ai-chatgpt-waiting.png');
  });

  test('ai-mcp.png: the kalem-mcp block scrolled into view', async ({ page }) => {
    await showAiView(page, 'nothing');
    const mcp = page.getByTestId('ai-mcp');
    await expect(page.getByTestId('ai-mcp-snippet')).toContainText('mcpServers');
    await settle(page, mcp);
    await shot(page, 'ai-mcp.png');
  });
});

test.describe('the sheets', () => {
  test('ai-consent.png: asking before sending to Anthropic', async ({ page }) => {
    const consent = await showSheetView(page, 'consent');
    await expect(consent).toHaveAttribute('aria-modal', 'true');
    await expect(page.getByTestId('ai-consent-send').first()).toBeVisible();
    await settle(page);
    await shot(page, 'ai-consent.png');
  });

  test.describe('light', () => {
    test.use({ colorScheme: 'light' });
    test('ai-consent-light.png and ai-memory-light.png: the same sheets in Utsuwa Light', async ({ page }) => {
      const consent = await showSheetView(page, 'consent');
      await expect(page.locator('html')).toHaveAttribute('data-theme', 'light');
      await settle(page);
      await shot(page, 'ai-consent-light.png');
      await consent.getByTestId('ai-consent-cancel').click();
      await expect(page.getByTestId('ai-memory-sheet')).toHaveAttribute('data-phase', 'estimate');
      await expect(page.getByTestId('ai-memory-estimate-scenes')).toBeVisible();
      await settle(page);
      await shot(page, 'ai-memory-light.png');
    });
  });

  test('ai-memory-estimate.png: the estimate for Ollama, changed scenes', async ({ page }) => {
    await showSheetView(page, 'estimate');
    await expect(page.getByTestId('ai-memory-estimate-cost')).toHaveAttribute('data-kind', 'local');
    await expect(page.locator('[data-testid="ai-memory-scope"][value="stale"]')).toBeChecked();
    await settle(page);
    await shot(page, 'ai-memory-estimate.png');
  });

  test('ai-memory-progress.png: held with one of two scenes done', async ({ page }) => {
    await showSheetView(page, 'running');
    await expect(page.getByTestId('ai-memory-progress')).toHaveAttribute('aria-valuemax', '2');
    await settle(page);
    await shot(page, 'ai-memory-progress.png');
    await ai(page).release();
  });

  test('ai-memory-done.png: "Remembered 2 scenes"', async ({ page }) => {
    await openSampleWith(page, () => ai(page).model({ provider: 'ollama', model: 'llama3.2' }));
    await openMemorySheet(page);
    await page.getByTestId('ai-memory-start').click();
    await expect(page.getByTestId('ai-memory-result')).toHaveAttribute('data-state', 'done');
    await settle(page);
    await shot(page, 'ai-memory-done.png');
  });
});

test.describe('themes', () => {
  for (const id of ['paper', 'high-contrast', 'glass'] as const) {
    test(`theme-${id}-ai-settings.png: Settings › AI under ${id}`, async ({ page }) => {
      await openSampleWith(page);
      await openAppearance(page);
      await chooseTheme(page, id);
      const section = await openAiSettings(page);
      await expect(page.locator('html')).toHaveAttribute('data-theme-id', id);
      await expect(section).toBeVisible();
      await settle(page, section);
      await shot(page, `theme-${id}-ai-settings.png`);
    });
  }
});

test.describe('motion', { tag: '@motion' }, () => {
  test('the progress bar fills in steps of at most 300 ms, never blank, ends still (ai-memory-progress strip)', async ({ page }, testInfo) => {
    await openSampleWith(page, async () => {
      await ai(page).model({ provider: 'ollama', model: 'llama3.2' });
      await ai(page).holdBuild(1);
      await ai(page).sceneDelay(140);
    });
    await openMemorySheet(page);
    await page.locator('[data-testid="ai-memory-scope"][value="all"]').check();
    await expect(page.getByTestId('ai-memory-estimate-scenes')).toContainText('5');
    await page.getByTestId('ai-memory-start').click();
    const bar = page.getByTestId('ai-memory-progress');
    await expect(bar).toHaveAttribute('aria-valuenow', '1');
    await expect(bar).toHaveAttribute('aria-valuemax', '5');
    await settle(page);
    const box = (await bar.boundingBox())!;
    const fill = `document.querySelector('[data-testid="ai-memory-progress"] i')?.getBoundingClientRect().width ?? null`;
    await startProbe(page, fill);
    const region = { x: box.x - 8, y: box.y - 8, width: box.width + 16, height: box.height + 16 };
    const result = page.getByTestId('ai-memory-result');
    const strip = await frameStrip(page, testInfo, 'ai-memory-progress', () => ai(page).release(), {
      frames: 10,
      intervalMs: 30,
      region,
      settle: async () => {
        await expect(result).toHaveAttribute('data-state', 'done');
        await settled(page);
      },
    });
    const widths = (await stopProbe<number | null>(page)).filter((w): w is number => w !== null);
    expect(widths.length).toBeGreaterThan(3);
    expect(widths).toEqual([...widths].sort((a, b) => a - b));
    const between = new Set(widths.filter((w) => w > widths[0] + 1 && w < Math.max(...widths) - 1).map((w) => Math.round(w)));
    expect(between.size, 'in-between widths').toBeGreaterThanOrEqual(2);
    expect(distinctFrames(strip)).toBeGreaterThanOrEqual(3);
    expect((await frameContrast(page, strip.frames)).every((c) => c > 0.005)).toBe(true);
    const later = await page.screenshot({ animations: 'allow', caret: 'initial', scale: 'css', clip: region });
    expect(later.equals(strip.frames.at(-1)!)).toBe(true);
  });

  test('every animation on the fill is at most 300 ms', async ({ page }) => {
    await openSampleWith(page, async () => {
      await ai(page).model({ provider: 'ollama', model: 'llama3.2' });
      await ai(page).holdBuild(1);
    });
    await openMemorySheet(page);
    await page.getByTestId('ai-memory-start').click();
    await expect(page.getByTestId('ai-memory-progress')).toHaveAttribute('aria-valuenow', '1');
    await ai(page).release();
    const longest = await page.evaluate(
      () =>
        new Promise<number>((done) => {
          let longest = 0;
          const end = performance.now() + 400;
          const tick = () => {
            for (const a of document.getAnimations()) if (a.effect && (a.effect as KeyframeEffect).target?.closest?.('[data-testid="ai-memory-progress"]')) longest = Math.max(longest, Number(a.effect.getComputedTiming().duration));
            if (performance.now() < end) requestAnimationFrame(tick);
            else done(longest);
          };
          tick();
        }),
    );
    expect(longest).toBeLessThanOrEqual(300);
  });

  test.describe('reduced motion', () => {
    test('during the build nothing animates', async ({ page }) => {
      await page.emulateMedia({ reducedMotion: 'reduce' });
      await openSampleWith(page, async () => {
        await ai(page).model({ provider: 'ollama', model: 'llama3.2' });
        await ai(page).holdBuild(1);
      });
      await openMemorySheet(page);
      await settle(page);
      await page.getByTestId('ai-memory-start').click();
      await expect(page.getByTestId('ai-memory-progress')).toHaveAttribute('aria-valuenow', '1');
      const running = async () => page.evaluate(() => document.getAnimations().map((a) => `${(a.effect as KeyframeEffect | null)?.target?.className ?? '?'}|${(a as CSSTransition).transitionProperty ?? (a as CSSAnimation).animationName ?? ''}|${a.playState}`));
      expect(await running()).toEqual([]);
      await ai(page).release();
      await expect(page.getByTestId('ai-memory-result')).toBeVisible();
      expect(await running()).toEqual([]);
    });
  });
});

const panelShot = async (page: Page, name: string) => expect(page).toHaveScreenshot(name, { mask: [...dynamic(page), page.getByTestId('ai-elapsed')] });

async function expectPanel(page: Page, view: PanelView): Promise<void> {
  const panel = page.getByTestId('ai-panel');
  if (view === 'home') {
    await expect(panel).toHaveAttribute('data-view', 'home');
    await expect(page.getByTestId('ai-home-uses')).toHaveAttribute('data-uses', 'scene');
    return;
  }
  const phase = view === 'estimate' ? 'estimate' : view === 'running' ? 'running' : 'result';
  await expect(panel).toHaveAttribute('data-phase', phase);
  if (view === 'estimate') await expect(page.getByTestId('ai-send-row')).not.toHaveCount(0);
  if (view === 'notes') await expect(page.locator('[data-testid="ai-result-item"][data-outcome="placed"]')).toHaveCount(3);
  if (view === 'edits') await expect(page.locator('[data-testid="ai-result-item"][data-outcome="placed"]')).toHaveCount(2);
  if (view === 'synopsis') await expect(page.getByTestId('ai-synopsis-proposal')).toHaveAttribute('data-state', 'open');
  if (view === 'answer') await expect(page.getByTestId('ai-ask-cite')).toHaveCount(2);
  if (view === 'codex') await expect(page.getByTestId('ai-codex-suggestion')).toHaveCount(3);
}

for (const scheme of ['dark', 'light'] as const) {
  test.describe(`M9b: the task panel, Utsuwa ${scheme}`, () => {
    test.use({ colorScheme: scheme });
    for (const view of PANEL_VIEWS) {
      const name = `ai-panel-${view}${scheme === 'light' ? '-light' : ''}.png`;
      test(`${name}`, async ({ page }) => {
        await showPanelView(page, view);
        await expect(page.locator('html')).toHaveAttribute('data-theme', scheme);
        await expectPanel(page, view);
        await settle(page);
        await panelShot(page, name);
        if (view === 'running') await ai(page).release();
      });
    }
  });
}

test.describe('M9b: a Write view with AI notes (seed tagged)', () => {
  test.use({ mockConfig: { seed: 'tagged' } });
  test('ai-write-notes.png: "AI note" headers, no prefix, quieter ink than the writer’s comment', async ({ page }) => {
    await showTaggedWrite(page);
    const human = page.locator('[data-testid="comment-note"]:not([data-tag])');
    await expect(human).toHaveCount(1);
    await expect(page.locator('[data-testid="comment-note"][data-tag="ai"] [data-testid="comment-text"]').first()).not.toHaveValue(/^@ai:/);
    await settle(page);
    await panelShot(page, 'ai-write-notes.png');
  });
});

test('M9b: the running panel’s frame strip: the elapsed seconds tick, nothing goes blank', { tag: '@motion' }, async ({ page }, testInfo) => {
  await showPanelView(page, 'running');
  await settle(page);
  const box = (await page.getByTestId('ai-panel').boundingBox())!;
  const region = { x: box.x, y: box.y, width: box.width, height: Math.min(box.height, 400) };
  const strip = await frameStrip(page, testInfo, 'ai-panel-running', async () => undefined, { frames: 6, intervalMs: 500, columns: 3, tileWidth: 360, region });
  expect((await frameContrast(page, strip.frames)).every((c) => c > 0.005)).toBe(true);
  expect(distinctFrames(strip)).toBeGreaterThanOrEqual(2);
  await ai(page).release();
});
