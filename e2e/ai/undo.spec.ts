import { ANNOTATED_BODY, TAGGED_BODY, TAGGED_SUGGESTIONS } from '../../src/dev/mock-annotated';
import { MOCKUP_SCENE } from '../../src/dev/mock-backend';
import { expect, test } from '../fixtures';
import { aiText } from '../helpers/ai';
import { cmds, diskBody, historyOf, openSceneWithModel, openTask, panelOf, taggedNotes } from '../helpers/aiTasks';
import { ipcMark } from '../helpers/ipc';
import { cmDoc } from '../helpers/ui';

test.use({ mockConfig: { seed: 'tagged' } });

const UNMARKED = TAGGED_SUGGESTIONS.reduce((b, s) => b.replace(s.old, `{~~${s.old}~>${s.new}~~}`), ANNOTATED_BODY);

for (const scope of ['scene', 'chapter'] as const) {
  test(`Remove AI notes (${scope}): only the tagged notes and their highlights go, one Apply version`, async ({ page }) => {
    await openSceneWithModel(page, MOCKUP_SCENE);
    expect(await diskBody(page, MOCKUP_SCENE)).toBe(TAGGED_BODY);
    await expect(taggedNotes(page)).not.toHaveCount(0);
    const before = (await historyOf(page)).length;
    await openTask(page, 'ai-unmark');
    if (scope === 'chapter') {
      await page.locator('[data-testid="ai-panel-scope"] input[value="chapter"]').check();
      await expect(panelOf(page)).toHaveAttribute('data-scope', 'chapter');
    }
    const mark = await ipcMark(page);
    await page.getByTestId('ai-panel-go').click();
    await expect(page.getByTestId('ai-result')).toHaveAttribute('data-state', 'done');
    await expect(page.getByTestId('ai-result')).toContainText(aiText('ai.result.removed').replace('{n}', '4'));
    expect((await cmds(page, mark)).filter((c) => c === 'ai_unmark')).toHaveLength(1);
    expect(await diskBody(page, MOCKUP_SCENE)).toBe(UNMARKED);
    expect(await cmDoc(page)).toBe(UNMARKED);
    await expect(taggedNotes(page)).toHaveCount(0);
    const h = await historyOf(page);
    expect(h.length).toBe(before + 1);
    expect(h.at(-1)).toMatchObject({ kind: 'apply', origin: 'ai', title: aiText('ai.version.unmark') });
    const prev = h.at(-2)!;
    await page.evaluate(async ([id, version]) => {
      const { call } = window.__kalemMock!.app;
      await (call as (c: string, a: object) => Promise<unknown>)('history_restore', { id, version });
    }, [await page.evaluate((t) => window.__kalemMock!.findId(t)!, MOCKUP_SCENE), prev.id] as const);
    expect(await diskBody(page, MOCKUP_SCENE)).toBe(TAGGED_BODY);
  });
}
