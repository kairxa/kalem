import { MOCKUP_SCENE } from '../../src/dev/mock-backend';
import { expect, test } from '../fixtures';
import { ai, aiText } from '../helpers/ai';
import { cmds, diskBody, expectEstimate, historyOf, json, openSceneWithModel, openTask, panelOf, sendAndWait, taggedNotes, taskRequests } from '../helpers/aiTasks';
import { ipcMark, timers } from '../helpers/ipc';
import { cmDoc, ui } from '../helpers/ui';

const NOTES = [
  { quote: 'The ferry was late', problem: 'Chapter 1 says the ferry stopped running.', entries: ['The ferry stopped in 1978'] },
  { quote: 'brass lantern', problem: 'The lantern is paper in the Codex.', entries: ['brasslnt'] },
  { quote: 'Eleven years', problem: 'Kai left in 1978: that is more than eleven years.', entries: ['Kai'] },
];

test.describe('one scene (seed lore)', () => {
  test.use({ mockConfig: { seed: 'lore' } });

  test('flush, run, flush, place; three AI notes in one transaction; a stale quote is listed', async ({ page }) => {
    await openSceneWithModel(page, MOCKUP_SCENE);
    await ai(page).replies([json([...NOTES, { quote: 'a sentence that is not in the scene', problem: 'x', entries: [] }])]);
    await openTask(page, 'ai-continuity');
    await expectEstimate(page);
    await ai(page).hold('task');
    await timers.hold(page, 'editor.autosave');
    await ui(page).editor.click();
    await page.keyboard.press('Control+End');
    await page.keyboard.type(' Later.');
    const mark = await ipcMark(page);
    await page.getByTestId('ai-panel-go').click();
    await expect(panelOf(page)).toHaveAttribute('data-phase', 'running');
    await ui(page).editor.click();
    await page.keyboard.press('Control+End');
    await page.keyboard.type(' More.');
    await ai(page).release();
    await expect(panelOf(page)).toHaveAttribute('data-phase', 'result');
    await expect(page.getByTestId('ai-result')).toHaveAttribute('data-state', 'done');
    expect(await timers.pending(page, 'editor.autosave'), 'no save left to come').toBe(0);
    const order = (await cmds(page, mark)).filter((c) => c === 'doc_write' || c === 'ai_task_run' || c === 'ai_place');
    expect(order).toEqual(['doc_write', 'ai_task_run', 'doc_write', 'ai_place']);

    const notes = taggedNotes(page);
    await expect(notes).toHaveCount(3);
    for (let i = 0; i < 3; i++) {
      const n = notes.nth(i);
      await expect(n).toHaveAttribute('data-point', 'false');
      await expect(n.locator('.nh span')).toHaveText(aiText('ai.note.label'));
      const box = n.getByTestId('comment-text');
      await expect(box).toHaveAttribute('readonly', '');
      await expect(box).not.toHaveValue(/^@ai:/);
    }
    await expect(notes.first().getByTestId('comment-text')).toHaveValue('Chapter 1 says the ferry stopped running. (The ferry stopped in 1978)');
    const body = await diskBody(page, MOCKUP_SCENE);
    expect(body).toContain('{==The ferry was late==}{>>@ai: Chapter 1 says the ferry stopped running. (The ferry stopped in 1978)<<}');
    expect(body).toContain('More.');
    const outcomes = await page.getByTestId('ai-result-item').evaluateAll((els) => els.map((e) => e.getAttribute('data-outcome')));
    expect(outcomes.filter((o) => o === 'placed')).toHaveLength(3);
    expect(outcomes).toContain('stale');
    const h = await historyOf(page);
    expect(h.at(-1)).toMatchObject({ kind: 'apply', origin: 'ai' });

    await ui(page).editor.click();
    await page.keyboard.press('Control+z');
    await expect(notes).toHaveCount(0);
    const doc = await cmDoc(page);
    expect(doc).not.toContain('@ai:');
    expect(doc).toContain('More.');
  });

  test('the request: the scene without comments, then the entries block with every Codex and Lore entry, link: false too', async ({ page }) => {
    await openSceneWithModel(page, MOCKUP_SCENE);
    await openTask(page, 'ai-continuity');
    await expectEstimate(page);
    await expect(page.locator('[data-testid="ai-send-row"][data-send="lore_entries"]')).toHaveCount(1);
    await sendAndWait(page);
    const [r] = await taskRequests(page);
    expect(r.task).toBe('continuity');
    expect(r.shared).toContain('### loreferr\tlore\tThe ferry stopped in 1978\n');
    expect(r.shared).toContain('### lorefest\tlore\t');
    expect(r.shared).toContain('### maraksrg\tcharacter\tMara Kisaragi\nAliases: Mara; Kisaragi\n');
    expect(r.text!.startsWith(`Scene id: `)).toBe(true);
    expect(r.text).not.toContain('{>>');
  });
});

test.describe('a chapter (seed ai-memory)', () => {
  test.use({ mockConfig: { seed: 'ai-memory' } });

  test('progress and Stop while it runs; a failed scene is listed and the others are kept (partial)', async ({ page }) => {
    await openSceneWithModel(page, 'Platform at Dusk');
    await openTask(page, 'ai-continuity');
    await expectEstimate(page);
    await page.locator('[data-testid="ai-panel-scope"] input[value="chapter"]').check();
    await expect(panelOf(page)).toHaveAttribute('data-scope', 'chapter');
    await expect.poll(async () => Number(await page.getByTestId('ai-send-tokens').getAttribute('data-in'))).toBeGreaterThan(0);
    await ai(page).replies([json([{ quote: 'Rain drummed', problem: 'It rains in every scene.', entries: [] }]), { text: 'Sorry, I cannot.' }, json([])]);
    await ai(page).hold('task', 1);
    await page.getByTestId('ai-panel-go').click();
    const progress = page.getByTestId('ai-progress');
    await expect(progress).toBeVisible();
    await expect(progress).toHaveAttribute('data-total', '3');
    await expect(progress).toHaveAttribute('data-done', '1');
    await expect(page.getByTestId('ai-panel-stop')).toBeVisible();
    await ai(page).release();
    await expect(page.getByTestId('ai-result')).toHaveAttribute('data-state', 'partial');
    await expect(page.getByTestId('ai-result-failed')).toContainText('Toko Alat Tulis Kisaragi');
    expect(await diskBody(page, 'Platform at Dusk')).toContain('{==Rain drummed==}{>>@ai: It rains in every scene.<<}');
    expect((await taskRequests(page)).map((r) => r.sceneId)).toHaveLength(3);
  });
});
