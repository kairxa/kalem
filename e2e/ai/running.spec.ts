import { expect, test } from '../fixtures';
import { ai, aiCalls, aiText } from '../helpers/ai';
import { diskBody, expectEstimate, json, openSceneWithModel, openTask, panelOf, taskRequests } from '../helpers/aiTasks';
import { ipcMark } from '../helpers/ipc';
import { cmDoc } from '../helpers/ui';

test.use({ mockConfig: { seed: 'ai-memory' } });

const NOTE = json([{ quote: 'Rain drummed', note: 'A strong opening.' }]);

for (const at of [0, 1] as const) {
  test(`Stop ${at === 0 ? 'before the request' : 'after the reply came'}: cancelled, one ai_task_cancel, nothing placed`, async ({ page }) => {
    await openSceneWithModel(page, 'Platform at Dusk');
    const before = await diskBody(page, 'Platform at Dusk');
    await ai(page).reply(NOTE);
    await openTask(page, 'ai-feedback');
    await expectEstimate(page);
    await ai(page).hold('task', at);
    const mark = await ipcMark(page);
    await page.getByTestId('ai-panel-go').click();
    const panel = panelOf(page);
    await expect(panel).toHaveAttribute('data-phase', 'running');
    await expect(panel).toContainText(aiText('ai.run.scene').replace('{title}', 'Platform at Dusk'));
    const elapsed = page.getByTestId('ai-elapsed');
    await expect(elapsed).toBeVisible();
    await expect.poll(async () => Number(await elapsed.getAttribute('data-seconds')), { timeout: 4_000 }).toBeGreaterThanOrEqual(1);
    await page.getByTestId('ai-panel-stop').click();
    if (at === 1) await ai(page).release();
    await expect(page.getByTestId('ai-result')).toHaveAttribute('data-state', 'cancelled');
    await expect(page.getByTestId('ai-result')).toContainText(aiText('ai.result.cancelled'));
    const calls = (await aiCalls(page, mark)).map((c) => c.cmd);
    expect(calls.filter((c) => c === 'ai_task_cancel')).toHaveLength(1);
    expect(calls).not.toContain('ai_place');
    expect(await diskBody(page, 'Platform at Dusk')).toBe(before);
    expect(await cmDoc(page)).toBe(before);
    expect((await taskRequests(page)).length).toBe(at);
    await expect(page.getByTestId('ai-panel-go')).toBeEnabled();
  });
}
