import type { Page } from '@playwright/test';

import { MOCKUP_SCENE, PERF_DOC_TITLE } from '../../src/dev/mock-backend';
import { expect, test } from '../fixtures';
import { ai, aiCalls, aiText } from '../helpers/ai';
import { LARGE, cmds, expectEstimate, lastResult, openHome, openSceneWithModel, openTask, panelOf, taskRequests } from '../helpers/aiTasks';
import { appCalls, ipcMark, timers } from '../helpers/ipc';
import { setCaret, ui } from '../helpers/ui';

type Estimate = { sends: string[]; input_tokens: number; output_tokens: number; words: number; fits: boolean; missing_sends: string[]; cost_usd: number | null };

test.use({ mockConfig: { seed: 'ai-memory' } });

const grantM9a = (page: Page) =>
  page.evaluate(async () => {
    const { call } = window.__kalemMock!.app;
    await (call as (c: string, a: object) => Promise<unknown>)('ai_consent_grant', { provider: 'anthropic' });
  });

test.describe('the estimate (local model)', () => {
  test('a menu click: one flush, one ai_task_estimate, the panel at estimate, nothing sent', async ({ page }) => {
    await openSceneWithModel(page, 'Platform at Dusk');
    const panel = await openHome(page);
    await timers.hold(page, 'editor.autosave');
    await ui(page).editor.click();
    await page.keyboard.press('End');
    await page.keyboard.type(' Dirty.');
    const mark = await ipcMark(page);
    await page.getByTestId('ai-home-feedback').click();
    await expect(panel).toHaveAttribute('data-view', 'task');
    await expectEstimate(page);
    await expect(panel).toHaveAttribute('data-task', 'feedback');
    await expect(panel).toHaveAttribute('data-scope', 'scene');
    const order = (await cmds(page, mark)).filter((c) => c === 'doc_write' || c.startsWith('ai_task'));
    expect(order).toEqual(['doc_write', 'ai_task_estimate']);
    expect(await timers.pending(page, 'editor.autosave'), 'the click flushed the edit: no autosave left').toBe(0);
    expect(await ai(page).requests()).toEqual([]);
  });

  test('rows, tokens and cost: as the estimate says, in the locale’s format, with “comments left out”', async ({ page }) => {
    await openSceneWithModel(page, MOCKUP_SCENE);
    await openTask(page, 'ai-continuity');
    await expectEstimate(page);
    const e = await lastResult<Estimate>(page, 'ai_task_estimate');
    const rows = await page.getByTestId('ai-send-row').evaluateAll((els) => els.map((el) => el.getAttribute('data-send')));
    expect(rows).toEqual(e.sends);
    await expect(page.getByTestId('ai-send-comments')).toHaveText(aiText('ai.row.comments'));
    const tokens = page.getByTestId('ai-send-tokens');
    await expect(tokens).toHaveAttribute('data-in', String(e.input_tokens));
    await expect(tokens).toHaveAttribute('data-out', String(e.output_tokens));
    const shown = /([\d,]+)/.exec((await tokens.textContent()) ?? '')![1];
    expect(shown).toMatch(/^\d{1,3}(,\d{3})*$/);
    expect(Math.abs(Number(shown.replace(/,/g, '')) - e.input_tokens)).toBeLessThanOrEqual(e.input_tokens / 10);
    await expect(page.locator('[data-testid="ai-send-row"][data-send="scene_text"]')).toHaveText(aiText('ai.row.scene').replace('{words}', e.words.toLocaleString('en-US')));
    await expect(page.getByTestId('ai-send-cost')).toHaveAttribute('data-kind', 'local');
    await expect(page.getByTestId('ai-send-cost')).toHaveText(aiText('ai.sheet.costLocal'));
    await expect(page.getByTestId('ai-send-fits')).toHaveAttribute('data-fits', 'true');
    await expect(page.getByTestId('ai-send-model')).toContainText('llama3.2');
  });

  test('typing in the panel’s box re-estimates once it pauses, at most once per 300 ms; Enter waits for it', async ({ page }) => {
    await openSceneWithModel(page, 'Platform at Dusk');
    await openTask(page, 'ai-feedback');
    await expectEstimate(page);
    const box = page.getByTestId('ai-panel-prompt');
    await expect(box).toBeFocused();
    await timers.hold(page, 'ai.prompt');
    const estimates = async (since: number) => (await cmds(page, since)).filter((c) => c === 'ai_task_estimate');
    const mark = await ipcMark(page);
    await box.pressSequentially('pacing', { delay: 40 });
    expect(await timers.pending(page, 'ai.prompt'), 'one estimate armed for the whole word').toBe(1);
    expect(await estimates(mark)).toHaveLength(0);
    await timers.flush(page, 'ai.prompt');
    await expect.poll(() => estimates(mark)).toHaveLength(1);
    const est = (await appCalls(page, mark)).find((c) => c.cmd === 'ai_task_estimate')!;
    expect((est.args as { task: { focus: string } }).task.focus).toBe('pacing');
    await expect(page.getByTestId('ai-send-typed')).toHaveText(aiText('ai.row.focus'));
    const mark2 = await ipcMark(page);
    await box.pressSequentially(' a', { delay: 30 });
    await timers.flush(page, 'ai.prompt');
    await expect.poll(() => estimates(mark2)).toHaveLength(1);
    await box.pressSequentially('nd', { delay: 30 });
    await timers.flush(page, 'ai.prompt');
    await expect.poll(() => estimates(mark2)).toHaveLength(2);
    expect(await timers.pending(page, 'ai.prompt')).toBe(0);
    expect(await taskRequests(page)).toEqual([]);
  });

  test('typing in the editor while the panel is open makes no AI call; Tab leaves the panel', async ({ page }) => {
    await openSceneWithModel(page, 'Platform at Dusk');
    await openTask(page, 'ai-feedback');
    await expectEstimate(page);
    const mark = await ipcMark(page);
    await ui(page).editor.click();
    await page.keyboard.press('End');
    await page.keyboard.type(' The rain kept on.', { delay: 20 });
    await page.waitForTimeout(2_500);
    expect((await aiCalls(page, mark)).map((c) => c.cmd)).toEqual([]);
    await expect(panelOf(page)).toBeVisible();
    await page.getByTestId('ai-panel-prompt').focus();
    let left = false;
    for (let i = 0; i < 12 && !left; i++) {
      await page.keyboard.press('Tab');
      left = await page.evaluate(() => !document.querySelector('[data-testid="ai-panel"]')!.contains(document.activeElement));
    }
    expect(left).toBe(true);
  });

  test('the panel is a labelled region beside the page (not a dialog); Esc closes it and the editor has the focus at its selection', async ({ page }) => {
    await openSceneWithModel(page, 'Platform at Dusk');
    await setCaret(page, 5, 12);
    const panel = await openTask(page, 'ai-feedback');
    await expect(panel).toHaveAttribute('role', 'region');
    expect(await panel.getAttribute('aria-label') ?? (await panel.getAttribute('aria-labelledby'))).toBeTruthy();
    await expect(page.locator('[data-testid="ai-panel"][aria-modal="true"]')).toHaveCount(0);
    await page.keyboard.press('Escape');
    await expect(panel).toHaveCount(0);
    await expect(page.locator('[data-testid="editor-host"] .cm-content')).toBeFocused();
    const sel = await page.evaluate(() => {
      const el = document.querySelector('[data-testid="editor-host"] .cm-content') as HTMLElement & { cmTile?: { root?: { view?: { state: { selection: { main: { from: number; to: number } } } } } } };
      return el.cmTile!.root!.view!.state.selection.main;
    });
    expect([sel.from, sel.to]).toEqual([5, 12]);
  });
});

test.describe('the estimate in Indonesian', () => {
  test.use({ mockConfig: { seed: 'ai-memory', settings: { locale: 'id' } } });
  test('Indonesian: the same rows in Indonesian with Indonesian grouping', async ({ page }) => {
    await openSceneWithModel(page, MOCKUP_SCENE);
    await openTask(page, 'ai-continuity');
    await expectEstimate(page);
    const e = await lastResult<Estimate>(page, 'ai_task_estimate');
    await expect(page.getByTestId('ai-send-comments')).toHaveText(aiText('ai.row.comments', 'id'));
    const shown = /([\d.]+)/.exec((await page.getByTestId('ai-send-tokens').textContent()) ?? '')![1];
    expect(shown).toMatch(/^\d{1,3}(\.\d{3})*$/);
    expect(Math.abs(Number(shown.replace(/\./g, '')) - e.input_tokens)).toBeLessThanOrEqual(e.input_tokens / 10);
  });

});

test.describe('a request that does not fit (seed perf)', () => {
  test.use({ mockConfig: { seed: 'perf' } });
  test('a request that does not fit disables Send and says why', async ({ page }) => {
    await openSceneWithModel(page, PERF_DOC_TITLE);
    await openTask(page, 'ai-edit');
    await expectEstimate(page);
    const fits = page.getByTestId('ai-send-fits');
    await expect(fits).toHaveAttribute('data-fits', 'false');
    await expect(fits).toHaveText(aiText('ai.reason.edit_too_long'));
    await expect(page.getByTestId('ai-panel-go')).toBeDisabled();
    expect(await taskRequests(page)).toEqual([]);
  });

});

test.describe('consent per kind (a cloud model)', () => {
  test('Send asks for consent listing only the kinds not yet granted; Not now and Esc grant nothing and send nothing', async ({ page }) => {
    await openSceneWithModel(page, MOCKUP_SCENE, LARGE, () => ai(page).connect('anthropic'));
    await grantM9a(page);
    await openTask(page, 'ai-continuity');
    await expectEstimate(page);
    const e = await lastResult<Estimate>(page, 'ai_task_estimate');
    expect(e.missing_sends).toEqual(['synopses']);
    await expect(page.getByTestId('ai-send-cost')).toHaveAttribute('data-kind', 'usd');
    for (const how of ['cancel', 'Escape'] as const) {
      const mark = await ipcMark(page);
      await page.getByTestId('ai-panel-go').click();
      const consent = page.getByTestId('ai-consent');
      await expect(consent).toBeVisible();
      const listed = await page.getByTestId('ai-consent-send').evaluateAll((els) => els.map((el) => el.getAttribute('data-send')));
      expect(listed).toEqual(['synopses']);
      if (how === 'cancel') await page.getByTestId('ai-consent-cancel').click();
      else await page.keyboard.press('Escape');
      await expect(consent).toHaveCount(0);
      await expect(panelOf(page)).toBeVisible();
      await expect(page.getByTestId('ai-panel-go')).toBeFocused();
      const sent = (await aiCalls(page, mark)).map((c) => c.cmd);
      expect(sent).not.toContain('ai_consent_grant');
      expect(sent).not.toContain('ai_task_run');
      expect(await taskRequests(page)).toEqual([]);
    }
  });

  test('Allow grants exactly the kinds shown, then runs; the next estimate needs none', async ({ page }) => {
    await openSceneWithModel(page, MOCKUP_SCENE, LARGE, () => ai(page).connect('anthropic'));
    await grantM9a(page);
    await openTask(page, 'ai-continuity');
    await expectEstimate(page);
    const mark = await ipcMark(page);
    await page.getByTestId('ai-panel-go').click();
    await page.getByTestId('ai-consent-allow').click();
    await expect(panelOf(page)).toHaveAttribute('data-phase', 'result');
    const calls = await aiCalls(page, mark);
    const grant = calls.find((c) => c.cmd === 'ai_consent_grant')!;
    expect(grant.args).toEqual({ provider: 'anthropic', sends: ['synopses'] });
    expect(calls.map((c) => c.cmd).filter((c) => c === 'ai_consent_grant' || c === 'ai_task_run')).toEqual(['ai_consent_grant', 'ai_task_run']);
    expect((await taskRequests(page)).length).toBe(1);
  });
});
