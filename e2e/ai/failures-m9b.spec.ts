import { MOCKUP_SCENE } from '../../src/dev/mock-backend';
import { expect, test } from '../fixtures';
import { ai, aiFailureKinds, aiText } from '../helpers/ai';
import { LARGE, diskBody, expectEstimate, openSceneWithModel, openTask, panelOf } from '../helpers/aiTasks';
import { ipcMark } from '../helpers/ipc';
import { appCalls } from '../helpers/ipc';

test.use({ mockConfig: { seed: 'ai-memory' } });

const STOPS = ['no_credentials', 'auth_failed', 'signin_expired', 'plan_usage_disabled', 'not_eligible', 'usage_limit', 'consent_required', 'not_available_yet', 'out_of_room', 'no_route', 'endpoint_not_found'];

test('every failure kind: its sentence and data-failure, nothing placed, Send still usable', async ({ page }) => {
  test.setTimeout(90_000);
  await openSceneWithModel(page, MOCKUP_SCENE);
  const before = await diskBody(page, MOCKUP_SCENE);
  await openTask(page, 'ai-feedback');
  await expectEstimate(page);
  const kinds = aiFailureKinds();
  expect(kinds.length).toBeGreaterThanOrEqual(18);
  for (const kind of kinds) {
    await ai(page).reply({ failure: kind as never, detail: kind === 'rate_limited' ? 'retry after 30 s' : null });
    const mark = await ipcMark(page);
    await page.getByTestId('ai-panel-go').click();
    const result = page.getByTestId('ai-result');
    await expect(panelOf(page)).toHaveAttribute('data-phase', 'result');
    if (kind === 'cancelled') {
      await expect(result, kind).toHaveAttribute('data-state', 'cancelled');
    } else {
      await expect(result, kind).toHaveAttribute('data-state', STOPS.includes(kind) ? 'stopped' : 'failed');
      await expect(result, kind).toHaveAttribute('data-failure', kind);
      await expect(result, kind).toContainText(aiText(`ai.failure.${kind}`));
    }
    expect((await appCalls(page, mark)).map((c) => c.cmd), kind).not.toContain('ai_place');
    await expect(page.getByTestId('ai-panel-go'), kind).toBeEnabled();
  }
  expect(await diskBody(page, MOCKUP_SCENE)).toBe(before);
});

test('a cloud model: a provider failure shows the same way (usage_limit stops)', async ({ page }) => {
  await openSceneWithModel(page, MOCKUP_SCENE, LARGE, () => ai(page).connect('anthropic'));
  await page.evaluate(async () => {
    const { call } = window.__kalemMock!.app;
    await (call as (c: string, a: object) => Promise<unknown>)('ai_consent_grant', { provider: 'anthropic', sends: ['scene_titles', 'scene_text'] });
  });
  await openTask(page, 'ai-feedback');
  await expectEstimate(page);
  await ai(page).reply({ failure: 'usage_limit', detail: '429' });
  await page.getByTestId('ai-panel-go').click();
  await expect(page.getByTestId('ai-result')).toHaveAttribute('data-failure', 'usage_limit');
});

test('an Ollama that cannot be reached: network', async ({ page }) => {
  await openSceneWithModel(page, MOCKUP_SCENE);
  await openTask(page, 'ai-feedback');
  await expectEstimate(page);
  await ai(page).reply({ failure: 'network', detail: 'connection refused' });
  await page.getByTestId('ai-panel-go').click();
  await expect(page.getByTestId('ai-result')).toHaveAttribute('data-failure', 'network');
  await expect(page.getByTestId('ai-result')).toContainText(aiText('ai.failure.network'));
});
