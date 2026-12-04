import type { CDPSession, Page } from '@playwright/test';

import { MOCKUP_SCENE } from '../../src/dev/mock-backend';
import { expect, test } from '../fixtures';
import { ai, aiCalls, aiText } from '../helpers/ai';
import { diskBody, expectEstimate, historyOf, json, openSceneWithModel, openTask, panelOf, sendAndWait } from '../helpers/aiTasks';
import { ipcMark, mock } from '../helpers/ipc';
import { cmDoc, setCaret, showView, ui } from '../helpers/ui';

test.use({ mockConfig: { seed: 'ai-memory', settings: { hintsSeen: ['bubble'] } }, viewport: { width: 1440, height: 900 } });

const EDITS = [
  { old: 'close enough', new: 'near enough', why: 'Avoids “close” twice.' },
  { old: 'like it owed him money', new: 'as if it owed him money', why: 'Matches “as if” above.' },
];
const SUB0 = '{~~close enough~>near enough~~}{>>@ai: Avoids “close” twice.<<}';
const SUB1 = '{~~like it owed him money~>as if it owed him money~~}{>>@ai: Matches “as if” above.<<}';

const onDisk = (page: Page, body: string) => expect.poll(() => mock.body(page, MOCKUP_SCENE), { timeout: 6_000 }).toBe(body);

async function propose(page: Page, edits = EDITS): Promise<string> {
  await openSceneWithModel(page, MOCKUP_SCENE);
  const before = await diskBody(page, MOCKUP_SCENE);
  await ai(page).reply(json(edits));
  await openTask(page, 'ai-edit');
  await expectEstimate(page);
  return before;
}

test('placed in an Apply version; Accept: the new text, no follower, one more Apply version; Reject: the old bytes, no version', async ({ page }) => {
  const before = await propose(page);
  await sendAndWait(page, 'done');
  await expect(page.getByTestId('ai-result')).toContainText(aiText('ai.result.edits').replace('{n}', '2'));
  const placed = before.replace('close enough', SUB0).replace('like it owed him money', SUB1);
  await onDisk(page, placed);
  let h = await historyOf(page);
  expect(h.at(-1)).toMatchObject({ kind: 'apply', origin: 'ai', title: aiText('ai.version.edit') });
  const versions = h.length;

  await showView(page, 'history');
  const row = page.locator('[data-testid="version-row"][data-kind="apply"]').first();
  if (!(await row.isVisible())) await ui(page).versionDayToggle.first().click();
  await expect(row).toContainText('Applied changes');
  await expect(row).toContainText(aiText('ai.version.edit'));
  await showView(page, 'write');

  await setCaret(page, (await cmDoc(page)).indexOf('near enough') + 2);
  await expect(ui(page).review.suggestionBar).toBeVisible();
  const mark = await ipcMark(page);
  await ui(page).review.suggestionAccept.click();
  const accepted = placed.replace(SUB0, 'near enough');
  await onDisk(page, accepted);
  expect(await cmDoc(page)).toBe(accepted);
  const resolves = (await aiCalls(page, mark)).filter((c) => c.cmd === 'ai_resolve');
  expect(resolves).toHaveLength(1);
  expect(resolves[0].args).toMatchObject({ accepted: true, title: aiText('ai.version.accepted') });
  h = await historyOf(page);
  expect(h.length).toBe(versions + 1);
  expect(h.at(-1)).toMatchObject({ kind: 'apply', origin: 'ai', title: aiText('ai.version.accepted') });

  await setCaret(page, (await cmDoc(page)).indexOf('as if it owed') + 2, undefined, { scrollIntoView: true });
  await expect(ui(page).review.suggestionBar).toBeVisible();
  await ui(page).review.suggestionReject.click();
  await onDisk(page, before.replace('close enough', 'near enough'));
  expect((await historyOf(page)).length).toBe(versions + 1);
});

test('restoring the version before the first Apply gives the pre-AI bytes', async ({ page }) => {
  const before = await propose(page);
  await sendAndWait(page, 'done');
  const h = await historyOf(page);
  const i = h.findIndex((v) => v.kind === 'apply');
  const target = h[i - 1];
  await page.evaluate(async ([id, version]) => {
    const { call } = window.__kalemMock!.app;
    await (call as (c: string, a: object) => Promise<unknown>)('history_restore', { id, version });
  }, [await page.evaluate((t) => window.__kalemMock!.findId(t)!, MOCKUP_SCENE), target.id] as const);
  expect(await diskBody(page, MOCKUP_SCENE)).toBe(before);
});

test('a quote the writer removed during the reply is stale; the rest is placed; typing elsewhere stays', async ({ page }) => {
  const before = await propose(page);
  await ai(page).hold('task', 1);
  await page.getByTestId('ai-panel-go').click();
  await expect(panelOf(page)).toHaveAttribute('data-phase', 'running');
  const doc = await cmDoc(page);
  const at = doc.indexOf('like it owed him money');
  await setCaret(page, at, at + 'like it owed him money'.length);
  await page.keyboard.type('as though it owed him');
  await page.keyboard.press('Control+End');
  await page.keyboard.type(' The end.');
  await ai(page).release();
  await expect(panelOf(page)).toHaveAttribute('data-phase', 'result');
  const outcomes = await page.getByTestId('ai-result-item').evaluateAll((els) => els.map((e) => e.getAttribute('data-outcome')));
  expect(outcomes).toEqual(['placed', 'stale']);
  const want = before.replace('close enough', SUB0).replace('like it owed him money', 'as though it owed him') + ' The end.';
  await onDisk(page, want);
  expect(await cmDoc(page)).toBe(want);
});

test('an IME composition is never interrupted: the placement waits for its end', async ({ page }) => {
  const before = await propose(page, [EDITS[0]]);
  await ai(page).hold('task', 1);
  await page.getByTestId('ai-panel-go').click();
  await expect(panelOf(page)).toHaveAttribute('data-phase', 'running');
  await ui(page).editor.click();
  await page.keyboard.press('Control+End');
  const cdp: CDPSession = await page.context().newCDPSession(page);
  await cdp.send('Input.imeSetComposition', { text: 'あ', selectionStart: 1, selectionEnd: 1 });
  await ai(page).release();
  await page.waitForTimeout(800);
  expect(await cmDoc(page)).not.toContain('{~~');
  await cdp.send('Input.insertText', { text: 'あい' });
  await expect.poll(() => cmDoc(page), { timeout: 5_000 }).toContain(SUB0);
  const doc = await cmDoc(page);
  expect(doc).toContain('あい');
  expect(doc.replace(SUB0, 'close enough').replace('あい', '')).toBe(before);
});
