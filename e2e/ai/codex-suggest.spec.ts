import { SEED_CANDIDATES } from '../../src/dev/mock-ai-seed';
import { SAMPLE_TITLE } from '../../src/dev/mock-backend';
import { expect, test } from '../fixtures';
import { ai, aiText } from '../helpers/ai';
import { cmds, expectEstimate, historyOf, json, openSceneWithModel, openTask, panelOf, sendAndWait, taskRequests } from '../helpers/aiTasks';
import { appCalls, ipcMark } from '../helpers/ipc';
import { openScene, ui } from '../helpers/ui';

const names = (page: import('@playwright/test').Page) => page.getByTestId('ai-codex-suggestion').evaluateAll((els) => els.map((e) => e.getAttribute('data-name')));

test.describe('with story memory (seed ai-memory)', () => {
  test.use({ mockConfig: { seed: 'ai-memory' } });

  test('the candidates, with 0 requests; Create is codex_create in an Apply version, and the name links in the text', async ({ page }) => {
    await openSceneWithModel(page, 'Platform at Dusk');
    await openTask(page, 'ai-codex');
    await expect(page.getByTestId('ai-codex-suggestion')).toHaveCount(SEED_CANDIDATES.length);
    expect(await names(page)).toEqual(SEED_CANDIDATES);
    await expect(page.locator('[data-testid="ai-codex-suggestion"][data-name="ticket clerk"]')).toHaveAttribute('data-scenes', '3');
    expect(await ai(page).requests()).toEqual([]);
    const mark = await ipcMark(page);
    await page.locator('[data-testid="ai-codex-suggestion"][data-name="ticket clerk"]').getByTestId('ai-codex-suggestion-create').click();
    await expect(page.locator('[data-testid="ai-codex-suggestion"][data-name="ticket clerk"]')).toHaveCount(0);
    const order = (await cmds(page, mark)).filter((c) => ['history_checkpoint', 'codex_create', 'ai_commit'].includes(c));
    expect(order.slice(-2)).toEqual(['codex_create', 'ai_commit']);
    const created = (await appCalls(page, mark)).find((c) => c.cmd === 'codex_create')!;
    expect(JSON.stringify(created.args)).toContain('ticket clerk');
    expect((await historyOf(page)).at(-1)).toMatchObject({ kind: 'apply', origin: 'ai', title: aiText('ai.version.codex') });
    await page.getByTestId('ai-panel-close').click();
    await openScene(page, 'Platform at Dusk');
    await expect(ui(page).editor.locator('.cm-codex-mention', { hasText: 'ticket clerk' })).toHaveCount(1);
    expect(await ai(page).requests()).toEqual([]);
  });

  test('"Ask the model…" goes through the estimate; an alias idea: codex_set with the old aliases plus the new one', async ({ page }) => {
    await openSceneWithModel(page, 'Platform at Dusk');
    await openTask(page, 'ai-codex');
    await expect(page.getByTestId('ai-codex-suggestion')).toHaveCount(SEED_CANDIDATES.length);
    await page.getByTestId('ai-codex-ask').click();
    await expectEstimate(page);
    expect(await taskRequests(page)).toEqual([]);
    await ai(page).reply(json([{ name: 'shrine steps', kind: 'place', of: 'Shiomi' }, { name: 'Café Minato', kind: 'place', of: null }]));
    await sendAndWait(page, 'done');
    const [r] = await taskRequests(page);
    expect(r.task).toBe('codex');
    expect(r.text!.split('\n')[0]).toMatch(/^ticket clerk\t3\t/);
    const shrine = page.locator('[data-testid="ai-codex-suggestion"][data-name="Shrine Steps"]');
    await expect(shrine).toHaveAttribute('data-of', 'shiomihb');
    await expect(shrine).toHaveAttribute('data-kind', 'place');
    const mark = await ipcMark(page);
    await shrine.getByTestId('ai-codex-suggestion-alias').click();
    await expect(shrine).toHaveCount(0);
    const set = (await appCalls(page, mark)).find((c) => c.cmd === 'codex_set')!;
    const aliases = (set.args as { patch: { aliases: { text: string }[] } }).patch.aliases.map((a) => a.text);
    expect(aliases).toEqual(['Shiomi', 'Shrine Steps']);
    expect((await cmds(page, mark)).filter((c) => c === 'ai_commit')).toHaveLength(1);
  });

  test('Dismiss survives a reload', async ({ page }) => {
    await openSceneWithModel(page, 'Platform at Dusk');
    await openTask(page, 'ai-codex');
    await page.locator('[data-testid="ai-codex-suggestion"][data-name="Café Minato"]').getByTestId('ai-codex-suggestion-dismiss').click();
    await expect(page.locator('[data-testid="ai-codex-suggestion"][data-name="Café Minato"]')).toHaveCount(0);
    expect(await ai(page).dismissed()).toEqual(['café minato']);
    await page.reload();
    await expect(ui(page).welcome).toBeVisible();
    await ui(page).recent(SAMPLE_TITLE).click();
    await expect(ui(page).tree).toBeVisible();
    await openScene(page, 'Platform at Dusk');
    await openTask(page, 'ai-codex');
    await expect(page.getByTestId('ai-codex-suggestion')).toHaveCount(SEED_CANDIDATES.length - 1);
    expect(await names(page)).not.toContain('Café Minato');
  });
});

test.describe('without story memory (seed mockup)', () => {
  test.use({ mockConfig: { seed: 'mockup' } });

  test('the panel says to build the memory first and opens the memory sheet', async ({ page }) => {
    await openSceneWithModel(page, 'Platform at Dusk');
    await openTask(page, 'ai-codex');
    await expect(panelOf(page)).toBeVisible();
    await expect(page.getByTestId('ai-memory-needed')).toBeVisible();
    await expect(page.getByTestId('ai-memory-sheet')).toBeVisible();
    expect(await ai(page).requests()).toEqual([]);
  });
});
