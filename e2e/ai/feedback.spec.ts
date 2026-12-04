import { MOCKUP_SCENE } from '../../src/dev/mock-backend';
import { expect, test } from '../fixtures';
import { ai, aiText } from '../helpers/ai';
import { cmds, diskBody, expectEstimate, json, openSceneWithModel, openTask, panelOf, sendAndWait, taggedNotes, taskRequests } from '../helpers/aiTasks';
import { ipcMark } from '../helpers/ipc';
import { selectText } from '../helpers/ui';

test.use({ mockConfig: { seed: 'tagged' } });

const PASSAGE = 'Below her, the harbour was filling with light.';

test('a selection with a focus line: the request holds both; the notes sit inside the selection, a point note at its end', async ({ page }) => {
  await openSceneWithModel(page, MOCKUP_SCENE);
  const sel = await selectText(page, PASSAGE);
  await ai(page).reply(json([{ quote: 'filling with light', note: 'Lovely image.' }, { quote: '', note: 'The paragraph could end here.' }]));
  const panel = await openTask(page, 'ai-feedback', 'bubble');
  await expect(panel).toHaveAttribute('data-scope', 'selection');
  await expectEstimate(page);
  await expect(page.locator('[data-testid="ai-send-row"][data-send="scene_text"]')).toContainText(aiText('ai.row.selection').split('{words}')[0]);
  await page.getByTestId('ai-panel-prompt').fill('imagery');
  const mark = await ipcMark(page);
  await sendAndWait(page, 'done');
  const [r] = await taskRequests(page);
  expect(r.task).toBe('feedback');
  expect(r.text).toBe(`Title: ${MOCKUP_SCENE}\n\n${PASSAGE}\n\nFocus: imagery`);
  expect((await cmds(page, mark)).filter((c) => c === 'ai_task_run' || c === 'ai_place')).toEqual(['ai_task_run', 'ai_place']);
  const body = await diskBody(page, MOCKUP_SCENE);
  const start = body.indexOf('Below her');
  await expect(taggedNotes(page).filter({ has: page.locator('textarea[data-testid="comment-text"]') })).not.toHaveCount(0);
  expect(body.slice(start)).toMatch(/^Below her, the harbour was \{==filling with light==\}\{>>@ai: Lovely image\.<<\}\.\{>>@ai: The paragraph could end here\.<<\}/);
  expect(sel.to).toBeGreaterThan(sel.from);
  await expect(panelOf(page)).toHaveAttribute('data-phase', 'result');
});
