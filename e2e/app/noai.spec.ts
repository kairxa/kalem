import type { Page, Response } from '@playwright/test';

import { TAGGED_BODY, TAGGED_FOLLOWERS, TAGGED_NOTES, TAGGED_SUGGESTIONS } from '../../src/dev/mock-annotated';
import { MOCKUP_SCENE } from '../../src/dev/mock-backend';
import { expect, test } from '../fixtures';
import { mock } from '../helpers/ipc';
import { cmDoc, openScene, openSample, openSettings, selectText, setCaret, showView, ui } from '../helpers/ui';

function collectScripts(page: Page): { scripts: { url: string; body: string }[]; done: () => Promise<void> } {
  const scripts: { url: string; body: string }[] = [];
  const pending: Promise<void>[] = [];
  page.on('response', (res: Response) => {
    if (res.request().resourceType() !== 'script') return;
    pending.push(res.text().then((body) => void scripts.push({ url: res.url(), body }), () => undefined));
  });
  return { scripts, done: () => Promise.all(pending).then(() => undefined) };
}

test('the plain flavour: data-flavour is plain, Settings has no AI section and no served script mentions AI', async ({ page }) => {
  const served = collectScripts(page);
  await openSample(page);
  await expect(page.locator('html')).toHaveAttribute('data-flavour', 'plain');
  await openSettings(page);
  await expect(ui(page).settingsSheet).toBeVisible();
  await page.waitForTimeout(500);
  await expect(page.getByTestId('ai-settings')).toHaveCount(0);
  expect(await page.getByTestId('settings-tabs').locator('[role="tab"]').evaluateAll((els) => els.map((e) => e.getAttribute('data-testid')))).toEqual(['settings-tab-general', 'settings-tab-sync', 'settings-tab-help', 'settings-tab-about']);
  await page.keyboard.press('Escape');

  await served.done();
  expect(served.scripts.length).toBeGreaterThan(5);
  const found = served.scripts.flatMap((s) => ['ai_overview', 'ai_place', 'ai_task_run', 'data-testid="ai-', 'ChatGPT'].filter((m) => s.body.includes(m)).map((m) => `${s.url} holds ${m}`));
  expect(found).toEqual([]);
});

test('M9b: no extension-group item in the bubble, the editor menu or the Format menu; ai_task_run is an unknown command', async ({ page }) => {
  await openSample(page);
  await openScene(page, 'Platform at Dusk');
  await selectText(page, 'Rain drummed');
  await expect(page.getByTestId('format-bubble')).toBeVisible();
  await expect(page.locator('[data-testid="format-bubble"] [data-group="extension"]')).toHaveCount(0);
  await expect(page.locator('[data-testid^="format-ai-"]')).toHaveCount(0);
  await page.keyboard.press('Shift+F10');
  await expect(page.getByTestId('editor-menu')).toBeVisible();
  await expect(page.locator('[data-testid^="editor-menu-ai-"]')).toHaveCount(0);
  await page.keyboard.press('Escape');
  await page.getByTestId('format-menu-open').click();
  await expect(page.getByTestId('format-menu')).toBeVisible();
  await expect(page.locator('[data-testid^="format-menu-ai-"]')).toHaveCount(0);
  await page.keyboard.press('Escape');
  const message = await page.evaluate(() =>
    (window as unknown as { __TAURI_INTERNALS__: { invoke(cmd: string, a?: object): Promise<unknown> } }).__TAURI_INTERNALS__.invoke('ai_task_run', { task: { kind: 'codex' }, job: 1 }).then(
      () => 'resolved',
      (e: unknown) => String(e),
    ),
  );
  expect(message).toContain('command ai_task_run not found');
});

test.describe('M9b: seed tagged in the plain flavour', () => {
  test.use({ mockConfig: { seed: 'tagged', settings: { hintsSeen: ['bubble'] } }, viewport: { width: 1440, height: 900 } });

  test('the @ai notes are plain comments with the raw prefix; accepting the suggestion leaves its follower', async ({ page }) => {
    await openSample(page);
    await openScene(page, MOCKUP_SCENE);
    expect(await cmDoc(page)).toBe(TAGGED_BODY);
    const notes = page.getByTestId('comment-note');
    const texts = await notes.getByTestId('comment-text').evaluateAll((els) => els.map((e) => (e as HTMLTextAreaElement).value));
    for (const t of [...TAGGED_NOTES, ...TAGGED_FOLLOWERS]) expect(texts).toContain(t);
    const tagged = page.locator('[data-testid="comment-note"][data-tag="ai"]');
    expect(await tagged.count()).toBe(4);
    for (const n of await tagged.all()) {
      await expect(n.locator('.nh span')).toHaveText('Comment');
      await expect(n.getByTestId('comment-text')).not.toHaveAttribute('readonly', /.*/);
    }
    await setCaret(page, (await cmDoc(page)).indexOf(TAGGED_SUGGESTIONS[0].new) + 2);
    await expect(ui(page).review.suggestionBar).toBeVisible();
    await ui(page).review.suggestionAccept.click();
    const accepted = TAGGED_BODY.replace(`{~~${TAGGED_SUGGESTIONS[0].old}~>${TAGGED_SUGGESTIONS[0].new}~~}`, TAGGED_SUGGESTIONS[0].new);
    await expect.poll(() => mock.body(page, MOCKUP_SCENE), { timeout: 6_000 }).toBe(accepted);
    expect(accepted).toContain(`${TAGGED_SUGGESTIONS[0].new}{>>${TAGGED_FOLLOWERS[0]}<<}`);
  });

  test('History names the tagged version plainly: "Applied changes" and "before applying changes"', async ({ page }) => {
    await openSample(page);
    await openScene(page, MOCKUP_SCENE);
    await showView(page, 'history');
    const apply = page.locator('[data-testid="version-row"][data-kind="apply"]').first();
    if (!(await apply.isVisible())) await ui(page).versionDayToggle.first().click();
    await expect(apply).toContainText('Applied changes');
    const before = page.locator('[data-testid="version-row"][data-reason="before_apply"]').first();
    await expect(before).toContainText('before applying changes');
  });
});
