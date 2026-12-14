import type { Page } from '@playwright/test';

import { expect, test } from '../fixtures';
import { axe } from '../helpers/axe';
import { t } from '../helpers/i18n';
import { appCalls, callsSince, diffLines, diskFile, ipcMark, mock, nodeIn, waitForIpc } from '../helpers/ipc';
import { FIRST_FIELD, active, fillAndEnter, openPlan, openPlanEmpty, openPlanFromPlot, planPanel, planView, rail, railStep, tid, toStep, typeAndEnter, type StepNo } from '../helpers/plan';
import { card, openPlot, openPlotEmpty, orderLine, rootId, kalemYaml, WRITE_COMMANDS } from '../helpers/plot';
import { pickOption, selectedValue } from '../helpers/select';
import { openScene, openSample, showView, ui } from '../helpers/ui';

test.use({ mockConfig: { seed: 'plan', settings: { hintsSeen: ['bubble'] } }, permissions: ['clipboard-read', 'clipboard-write'] });

const count = (done: number, total: number) => t('en', 'plan.count', { done, total });

const RAIL: { step: StepNo; state: string; count: string }[] = [
  { step: 1, state: 'done', count: '' },
  { step: 2, state: 'done', count: '' },
  { step: 3, state: 'partial', count: count(3, 4) },
  { step: 4, state: 'partial', count: count(2, 4) },
  { step: 5, state: 'partial', count: count(1, 4) },
  { step: 6, state: 'done', count: t('en', 'plan.scenes', { n: 6 }) },
  { step: 7, state: 'partial', count: count(5, 6) },
];

const CHARACTERS = [
  { id: 'kaiasano', name: 'Kai Asano' },
  { id: 'maraksrg', name: 'Mara Kisaragi' },
  { id: 'sumiksrg', name: 'Sumi Kisaragi' },
  { id: 'tokiofry', name: 'Tokio' },
];
const FOLDERS = [
  { title: 'Part One: Low Tide', depth: 0 },
  { title: 'Chapter 1: The Last Ferry', depth: 1 },
  { title: 'Bab 2: Surat Garam', depth: 1 },
  { title: 'Part Two: Undertow', depth: 0 },
];
const GROUPS = [
  { title: 'Chapter 1: The Last Ferry', scenes: ['Platform at Dusk', 'Toko Alat Tulis Kisaragi', 'Lanterns on the Water'] },
  { title: 'Bab 2: Surat Garam', scenes: ['Cap Pos', 'Kai Returns', 'Letters in the Tide'] },
];
const SCENES = GROUPS.flatMap((g) => g.scenes);

const writes = async (page: Page, mark: number) => (await appCalls(page, mark)).map((c) => c.cmd).filter((c) => WRITE_COMMANDS.includes(c) || c === 'codex_set' || c === 'codex_create' || c === 'book_set');

const group = (page: Page, folder: string) => page.locator(`[data-testid="plan-scene-group"][data-folder="${folder}"]`);

test.describe('opening and moving (#8)', () => {
  test('plot-plan opens the Plan on the first step not done; the rail shows the seed\'s states and counts', async ({ page }) => {
    const u = await openPlan(page);
    await expect(u.app).toHaveAttribute('data-view', 'plan');
    await expect(u.spineRoom('plot')).toHaveAttribute('aria-current', 'page');
    await expect(planView(page)).toHaveAttribute('data-step', '3');
    expect(await rail(page)).toEqual(RAIL.map((r) => ({ ...r, current: r.step === 3 })));
    await expect(railStep(page, 3)).toHaveAttribute('aria-current', 'step');
    await expect(planPanel(page)).toHaveAttribute('data-step', '3');
    await expect(page.getByRole('region', { name: t('en', 'plan.step.3') })).toBeVisible();
    await expect(tid(page, 'plan-panel-hint')).toHaveText(t('en', 'plan.hint.3'));
    for (const n of [1, 2, 3, 4, 5, 6, 7] as const) await expect(railStep(page, n).getByTestId('plan-step-name')).toHaveText(t('en', `plan.step.${n}`));
  });

  test('a rail click, Back and Next move the step; the focus lands on the new panel\'s first field', async ({ page }) => {
    await openPlan(page);
    for (const n of [4, 5, 6, 7] as const) {
      await tid(page, 'plan-next').click();
      await expect(planView(page)).toHaveAttribute('data-step', String(n));
      await expect(railStep(page, n)).toHaveAttribute('aria-current', 'step');
      await expect(page.getByTestId(FIRST_FIELD[n]).first()).toBeFocused();
    }
    for (const n of [6, 5, 4, 3, 2, 1] as const) {
      await tid(page, 'plan-back').click();
      await expect(planView(page)).toHaveAttribute('data-step', String(n));
      await expect(page.getByTestId(FIRST_FIELD[n]).first()).toBeFocused();
    }
    expect((await rail(page)).filter((r) => r.current).map((r) => r.step)).toEqual([1]);
    await railStep(page, 6).click();
    await expect(planView(page)).toHaveAttribute('data-step', '6');
    await expect(page.getByTestId(FIRST_FIELD[6]).first()).toBeFocused();
    expect((await rail(page)).filter((r) => r.current).map((r) => r.step)).toEqual([6]);
  });

  test('on step 7 Next reads "Back to the grid" and opens the Plot view', async ({ page }) => {
    const u = await openPlan(page);
    await toStep(page, 7);
    await expect(tid(page, 'plan-next')).toHaveText(t('en', 'plan.close'));
    await tid(page, 'plan-next').click();
    await expect(u.app).toHaveAttribute('data-view', 'plot');
    await expect(tid(page, 'plot-grid')).toBeVisible();
  });

  test('opening the view and moving between the steps send no IPC at all', async ({ page }) => {
    await openSample(page);
    await openPlot(page);
    const mark = await ipcMark(page);
    await openPlanFromPlot(page);
    for (const n of [4, 5, 6, 7, 1, 2] as const) await toStep(page, n);
    await tid(page, 'plan-next').click();
    await tid(page, 'plan-back').click();
    expect((await appCalls(page, mark)).map((c) => c.cmd)).toEqual([]);
  });

  test('Tab walks the rail, each field, Back and Next in order', async ({ page }) => {
    await openPlan(page);
    await tid(page, 'plan-close').focus();
    const seen: { tid: string; current: boolean }[] = [];
    for (let i = 0; i < 40; i++) {
      await page.keyboard.press('Tab');
      const a = await page.evaluate(() => {
        const e = document.activeElement as HTMLElement | null;
        return { tid: e?.dataset.testid ?? '', current: e?.getAttribute('aria-current') === 'step' };
      });
      seen.push(a);
      if (a.tid === 'plan-next') break;
    }
    expect(seen[0], 'plan follows plan-close in the room switch').toEqual({ tid: 'plot-plan', current: false });
    expect(seen[1], 'timeline follows plan in the room switch').toEqual({ tid: 'plot-timeline', current: false });
    expect(seen[2], 'the guide button follows the room switch').toEqual({ tid: 'plan-guide-open', current: false });
    expect(seen[3], 'then the rail').toEqual({ tid: 'plan-step', current: true });
    expect(seen.filter((x) => x.tid === 'plan-step'), 'one stop for the whole rail').toHaveLength(1);
    const row = ['plan-character-family', 'plan-character-open', 'plan-character-summary'];
    expect(seen.slice(4).map((x) => x.tid)).toEqual([...row, ...row, ...row, ...row, 'plan-character-add', 'plan-back', 'plan-next']);
    await railStep(page, 3).focus();
    await page.keyboard.press('Shift+Tab');
    await expect(tid(page, 'plan-guide-open')).toBeFocused();
    await page.keyboard.press('Shift+Tab');
    await expect(tid(page, 'plot-timeline')).toBeFocused();
    await page.keyboard.press('Shift+Tab');
    await expect(tid(page, 'plot-plan')).toBeFocused();
    await page.keyboard.press('Shift+Tab');
    await expect(tid(page, 'plan-close')).toBeFocused();
  });

  test('Ctrl+5 and plan-close return to the grid with its focus as it was', async ({ page }) => {
    const u = await openSample(page);
    await openPlot(page);
    await card(page, 'Cap Pos', 'kai-letters').focus();
    const before = await active(page);
    expect(before.tid).toBe('plot-card');
    await openPlanFromPlot(page);
    await page.keyboard.press('Control+5');
    await expect(u.app).toHaveAttribute('data-view', 'plot');
    await expect(tid(page, 'plot-grid')).toBeVisible();
    expect(await active(page)).toMatchObject({ tid: before.tid, id: before.id });
    await openPlanFromPlot(page);
    await tid(page, 'plan-close').click();
    await expect(u.app).toHaveAttribute('data-view', 'plot');
    expect(await active(page)).toMatchObject({ tid: before.tid, id: before.id });
  });

  test('Ctrl+1 shows the editor and the undo of an edit made before is kept', async ({ page }) => {
    const u = await openSample(page);
    await openScene(page, 'Kai Returns');
    await u.editor.click();
    await page.keyboard.type('Kai pulang.');
    await expect(u.editor).toContainText('Kai pulang.');
    await openPlot(page);
    await openPlanFromPlot(page);
    await page.keyboard.press('Control+1');
    await expect(u.app).toHaveAttribute('data-view', 'write');
    await u.editor.click();
    await page.keyboard.press('Control+z');
    await expect(u.editor).not.toContainText('Kai pulang.');
  });

  test('the spine marks Plot while the Plan is open', async ({ page }) => {
    const u = await openPlan(page);
    await expect(u.spineRoom('plot')).toHaveAttribute('aria-current', 'page');
    await expect(u.spineCurrentRoom).toHaveCount(1);
  });

  test('a step change fades the panel in and under reduced motion nothing animates', { tag: '@motion' }, async ({ page }) => {
    await openPlan(page);
    await page.emulateMedia({ reducedMotion: 'reduce' });
    await tid(page, 'plan-next').click();
    await expect(planView(page)).toHaveAttribute('data-step', '4');
    expect(await page.evaluate(() => document.getAnimations().filter((a) => a.effect && (a.effect as KeyframeEffect).getTiming().iterations !== Infinity).length)).toBe(0);
  });
});

test.describe('steps 1 and 2 (#9)', () => {
  const LOGLINE = 'A woman waits for a ferry that stopped running.';
  const SYNOPSIS = 'Mara comes home for Obon and waits at the pier. Kai finds her there.';
  test.use({ mockConfig: { seed: 'plan-empty', settings: { hintsSeen: ['bubble'] } }, permissions: ['clipboard-read', 'clipboard-write'] });

  test('typing the sentence and Enter is one book_set and one logline line right after title', async ({ page }) => {
    await openPlanEmpty(page);
    const before = await kalemYaml(page);
    const mark = await ipcMark(page);
    const field = tid(page, 'plan-logline');
    await expect(field).toBeFocused();
    await page.keyboard.type(LOGLINE);
    await expect(tid(page, 'plan-logline-words')).toContainText('9');
    await page.keyboard.press('Enter');
    await waitForIpc(page, 'book_set', { since: mark });
    expect((await callsSince(page, 'book_set', mark)).map((e) => e.args)).toEqual([{ patch: { logline: LOGLINE } }]);
    const after = await kalemYaml(page);
    expect(diffLines(before, after)).toEqual({ removed: [], added: [`logline: ${LOGLINE}`] });
    const lines = after.split('\n');
    expect(lines.indexOf(`logline: ${LOGLINE}`)).toBe(lines.findIndex((l) => l.startsWith('title:')) + 1);
    await expect(field).toBeFocused();
  });

  test('leaving the field commits the same way; an unchanged value and Escape send nothing', async ({ page }) => {
    await openPlanEmpty(page);
    const field = tid(page, 'plan-logline');
    let mark = await ipcMark(page);
    await expect(field).toBeFocused();
    await page.keyboard.type('First draft.');
    await page.keyboard.press('Tab');
    await waitForIpc(page, 'book_set', { since: mark });
    expect((await kalemYaml(page)).split('\n')).toContain('logline: First draft.');
    mark = await ipcMark(page);
    await field.click();
    await page.keyboard.press('Enter');
    await page.keyboard.press('Tab');
    expect(await callsSince(page, 'book_set', mark)).toHaveLength(0);
    await field.click();
    await page.keyboard.type(' And more words');
    await page.keyboard.press('Escape');
    await expect(field).toHaveValue('First draft.');
    await page.keyboard.press('Tab');
    expect(await callsSince(page, 'book_set', mark)).toHaveLength(0);
    expect((await kalemYaml(page)).split('\n')).toContain('logline: First draft.');
  });

  test('an Enter during an IME composition does not commit', async ({ page }) => {
    await openPlanEmpty(page);
    const field = tid(page, 'plan-logline');
    await expect(field).toBeFocused();
    await page.keyboard.type('Draft');
    const mark = await ipcMark(page);
    await field.evaluate((el) => el.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', isComposing: true, bubbles: true, cancelable: true })));
    expect(await callsSince(page, 'book_set', mark)).toHaveLength(0);
    await page.keyboard.press('Escape');
    await expect(field).toHaveValue('');
  });

  test('a pasted two-line text arrives as one line', async ({ page }) => {
    await openPlanEmpty(page);
    await page.evaluate(() => navigator.clipboard.writeText('One.\nTwo.'));
    const mark = await ipcMark(page);
    await expect(tid(page, 'plan-logline')).toBeFocused();
    await page.keyboard.press('Control+v');
    await page.keyboard.press('Enter');
    await waitForIpc(page, 'book_set', { since: mark });
    expect((await callsSince(page, 'book_set', mark)).map((e) => e.args)).toEqual([{ patch: { logline: 'One. Two.' } }]);
    expect((await kalemYaml(page)).split('\n')).toContain('logline: One. Two.');
  });

  test('a 300-character paste stays one line in the file', async ({ page }) => {
    await openPlanEmpty(page);
    const long = Array.from({ length: 60 }, (_, i) => `word${i}`).join(' ');
    await page.evaluate((s) => navigator.clipboard.writeText(s), long.slice(0, 40) + '\n' + long.slice(41, 300));
    await expect(tid(page, 'plan-logline')).toBeFocused();
    await page.keyboard.press('Control+v');
    await page.keyboard.press('Enter');
    await expect.poll(async () => (await kalemYaml(page)).split('\n').filter((l) => l.startsWith('logline:')).length).toBe(1);
    const line = (await kalemYaml(page)).split('\n').find((l) => l.startsWith('logline:'))!;
    expect(line.length).toBeGreaterThan(280);
  });

  test('a busy answer keeps the draft and the next blur retries it', async ({ page, guard }) => {
    guard.allow(/book_set rejected/);
    guard.allow(/book_set: injected busy/);
    await openPlanEmpty(page);
    const field = tid(page, 'plan-logline');
    await expect(field).toBeFocused();
    await mock.failNext(page, 'book_set', 'busy');
    const mark = await ipcMark(page);
    await page.keyboard.type('Held for later.');
    await page.keyboard.press('Enter');
    await expect.poll(async () => (await appCalls(page, mark)).filter((c) => c.cmd === 'book_set').length).toBe(1);
    await expect(field).toHaveValue('Held for later.');
    expect((await kalemYaml(page)).split('\n').some((l) => l.startsWith('logline:'))).toBe(false);
    await page.keyboard.press('Tab');
    await expect.poll(async () => (await kalemYaml(page)).split('\n')).toContain('logline: Held for later.');
    expect((await appCalls(page, mark)).filter((c) => c.cmd === 'book_set')).toHaveLength(2);
  });

  test('step 2 shows the sentence read-only and writes synopsis right after logline', async ({ page }) => {
    await openPlanEmpty(page);
    await fillAndEnter(page, tid(page, 'plan-logline'), LOGLINE);
    await waitForIpc(page, 'book_set');
    await tid(page, 'plan-next').click();
    await expect(planView(page)).toHaveAttribute('data-step', '2');
    await expect(tid(page, 'plan-ref')).toContainText(LOGLINE);
    await expect(tid(page, 'plan-synopsis')).toBeFocused();
    const before = await kalemYaml(page);
    const mark = await ipcMark(page);
    await page.keyboard.type(SYNOPSIS);
    await page.keyboard.press('Enter');
    await waitForIpc(page, 'book_set', { since: mark });
    expect((await callsSince(page, 'book_set', mark)).map((e) => e.args)).toEqual([{ patch: { synopsis: SYNOPSIS } }]);
    const after = await kalemYaml(page);
    expect(diffLines(before, after)).toEqual({ removed: [], added: [`synopsis: ${SYNOPSIS}`] });
    const lines = after.split('\n');
    expect(lines.indexOf(`synopsis: ${SYNOPSIS}`)).toBe(lines.indexOf(`logline: ${LOGLINE}`) + 1);
  });

  test('an external logline refreshes the field when it is not being edited and never overwrites a draft', async ({ page }) => {
    await openPlanEmpty(page);
    const field = tid(page, 'plan-logline');
    const yaml = await kalemYaml(page);
    const withLine = (s: string) => yaml.replace(/^(title: .*)$/m, `$1\nlogline: ${s}`);
    await page.locator('body').click({ position: { x: 5, y: 5 } });
    await mock.externalProjectFile(page, withLine('Written elsewhere.'));
    await expect(field).toHaveValue('Written elsewhere.');
    await field.click();
    await page.keyboard.press('End');
    await page.keyboard.type(' My draft');
    await mock.externalProjectFile(page, withLine('Written elsewhere again.'));
    await page.waitForTimeout(150);
    await expect(field).toHaveValue('Written elsewhere. My draft');
    await page.keyboard.press('Escape');
  });

});

test.describe('step 3: characters (#10)', () => {
  test('one row per character entry in codex_list order, with its summary', async ({ page }) => {
    await openPlan(page);
    const ids = await page.getByTestId('plan-character').evaluateAll((els) => els.map((e) => e.getAttribute('data-entry-id')));
    expect(ids).toEqual(CHARACTERS.map((c) => c.id));
    expect((await mock.codex(page)).filter((e) => e.kind === 'character').map((e) => e.id)).toEqual(ids);
    for (const c of CHARACTERS) {
      const row = page.locator(`[data-testid="plan-character"][data-entry-id="${c.id}"]`);
      await expect(row.getByTestId('plan-character-name')).toHaveText(c.name);
    }
    const summaries = await page.getByTestId('plan-character-summary').evaluateAll((els) => els.map((e) => (e as HTMLInputElement).value));
    expect(summaries).toEqual(['Mara’s childhood friend; left Shiomi in 1978.', 'Sumi’s granddaughter. Back in Shiomi for the first time in eleven years.', 'Mara’s grandmother. Kept the stationery shop; carried the brass lantern every Obon.', '']);
  });

  test('a summary commit is one codex_set and one added summary line (Tokio\'s)', async ({ page }) => {
    await openPlan(page);
    const file = 'codex/characters/Tokio.md';
    const before = (await mock.disk(page))[file];
    const mark = await ipcMark(page);
    const row = page.locator('[data-testid="plan-character"][data-entry-id="tokiofry"]');
    const text = 'Runs the ferry and remembers every crossing.';
    await row.getByTestId('plan-character-summary').click();
    await typeAndEnter(page, row.getByTestId('plan-character-summary'), text);
    await waitForIpc(page, 'codex_set', { since: mark });
    expect((await callsSince(page, 'codex_set', mark)).map((e) => e.args)).toEqual([{ id: 'tokiofry', patch: { summary: text } }]);
    expect(diffLines(before, (await mock.disk(page))[file])).toEqual({ removed: [], added: [`summary: ${text}`] });
    await expect(page.getByTestId('plan-character-summary').last()).toBeFocused();
  });

  test('Enter in a summary moves to the next character\'s summary; an unchanged value sends nothing', async ({ page }) => {
    await openPlan(page);
    const mark = await ipcMark(page);
    const first = page.getByTestId('plan-character-summary').first();
    await first.click();
    await page.keyboard.press('Enter');
    await expect(page.getByTestId('plan-character-summary').nth(1)).toBeFocused();
    expect(await writes(page, mark)).toEqual([]);
  });

  test('Add a character "Ren" + Enter is one codex_create, a file from the sheet, a row in Contents and the focus in its summary', async ({ page }) => {
    const u = await openPlan(page);
    const mark = await ipcMark(page);
    const add = tid(page, 'plan-character-add');
    await add.click();
    await typeAndEnter(page, add, 'Ren');
    const made = await waitForIpc(page, 'codex_create', { since: mark });
    expect(made.args).toEqual({ kind: 'character', customKind: null, title: 'Ren', aliases: [], template: null });
    const id = (made.result as { id: string }).id;
    expect(Object.keys(await mock.disk(page))).toContain('codex/characters/Ren.md');
    expect((await mock.disk(page))['codex/characters/Ren.md']).toContain('## Appearance');
    await expect(page.locator(`[data-testid="plan-character"][data-entry-id="${id}"]`)).toBeVisible();
    await expect(page.locator(`[data-testid="plan-character"][data-entry-id="${id}"]`).getByTestId('plan-character-summary')).toBeFocused();
    await u.spineTile('codex').click();
    await expect(u.codexRow('Ren')).toBeVisible();
  });

  test('an empty add input sends nothing, and an IME Enter does not add', async ({ page }) => {
    await openPlan(page);
    const add = tid(page, 'plan-character-add');
    await add.click();
    const mark = await ipcMark(page);
    await page.keyboard.press('Enter');
    await page.keyboard.type('Ko');
    await add.evaluate((el) => el.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', isComposing: true, bubbles: true, cancelable: true })));
    expect(await callsSince(page, 'codex_create', mark)).toHaveLength(0);
    await page.keyboard.press('Escape');
  });

  test('Open sheet opens the Entry desk; Family… opens the panel with that entry as the person', async ({ page }) => {
    const u = await openPlan(page);
    const sumi = page.locator('[data-testid="plan-character"][data-entry-id="sumiksrg"]');
    await sumi.getByTestId('plan-character-family').click();
    await expect(tid(page, 'family-panel')).toBeVisible();
    await expect(tid(page, 'family-person')).toHaveAttribute('data-display', 'Sumi Kisaragi');
    await page.keyboard.press('Escape');
    await expect(tid(page, 'family-panel')).toBeHidden();
    await expect(sumi.getByTestId('plan-character-family')).toBeFocused();
    await sumi.getByTestId('plan-character-open').click();
    await expect(u.deskEntry).toBeVisible();
    await expect(u.sceneTitle).toHaveText('Sumi Kisaragi');
  });
});

test.describe('step 4: one page (#11)', () => {
  test('one row per live manuscript folder in binder pre-order with its depth, the root never', async ({ page }) => {
    await openPlan(page);
    await toStep(page, 4);
    const tree = await mock.tree(page);
    const rows = await page.getByTestId('plan-folder').evaluateAll((els) => els.map((e) => ({ id: e.getAttribute('data-id'), depth: Number(e.getAttribute('data-depth')) })));
    expect(rows).toEqual(FOLDERS.map((f) => ({ id: nodeIn(tree, f.title).id, depth: f.depth })));
    expect(rows.map((r) => r.id)).not.toContain(tree.manuscript.id);
    await expect(tid(page, 'plan-ref')).toContainText('Mara comes home to Shiomi for Obon');
  });

  test('a synopsis commit is one doc_set_meta and one changed _folder.yaml line; Enter moves to the next folder', async ({ page }) => {
    await openPlan(page);
    await toStep(page, 4);
    const tree = await mock.tree(page);
    const ch1 = nodeIn(tree, 'Chapter 1: The Last Ferry').id;
    const file = 'Chapter 1 The Last Ferry/_folder.yaml';
    const before = (await diskFile(page, file))!;
    const mark = await ipcMark(page);
    const box = page.locator(`[data-testid="plan-folder"][data-id="${ch1}"]`).getByTestId('plan-folder-synopsis');
    const text = 'The ferry does not run on the festival night.';
    await box.click();
    await typeAndEnter(page, box, text);
    await waitForIpc(page, 'doc_set_meta', { since: mark });
    expect((await callsSince(page, 'doc_set_meta', mark)).map((e) => e.args)).toEqual([{ id: ch1, patch: { synopsis: text } }]);
    const d = diffLines(before, (await diskFile(page, file))!);
    expect(d.removed).toEqual(['synopsis: The festival night; the ferry that never comes.']);
    expect(d.added).toEqual([`synopsis: ${text}`]);
    await expect(page.getByTestId('plan-folder-synopsis').nth(2)).toBeFocused();
  });

  test('Add a chapter "Chapter 3" + Enter is one node_create at the end of the manuscript, the focus in its synopsis, and the context stack shows the edit', async ({ page }) => {
    await openPlan(page);
    await toStep(page, 4);
    const root = await rootId(page);
    const mark = await ipcMark(page);
    const add = tid(page, 'plan-folder-add');
    await add.click();
    await typeAndEnter(page, add, 'Chapter 3');
    const made = await waitForIpc(page, 'node_create', { since: mark });
    expect(made.args).toEqual({ parent: root, kind: 'folder', title: 'Chapter 3', index: null, template: null });
    const id = (made.result as { id: string }).id;
    const last = page.getByTestId('plan-folder').last();
    await expect(last).toHaveAttribute('data-id', id);
    await expect(last).toHaveAttribute('data-depth', '0');
    await expect(last.getByTestId('plan-folder-synopsis')).toBeFocused();
    expect((await mock.tree(page)).manuscript.children.map((c) => c.title).at(-1)).toBe('Chapter 3');
    const ch1 = nodeIn(await mock.tree(page), 'Chapter 1: The Last Ferry').id;
    const box = page.locator(`[data-testid="plan-folder"][data-id="${ch1}"]`).getByTestId('plan-folder-synopsis');
    await box.click();
    await typeAndEnter(page, box, 'Edited in the plan.');
    await waitForIpc(page, 'doc_set_meta');
    await tid(page, 'plan-close').click();
    await showView(page, 'write');
    await openScene(page, 'Lanterns on the Water');
    const toggle = tid(page, 'context-stack-toggle');
    if ((await toggle.getAttribute('aria-expanded')) !== 'true') await toggle.click();
    await expect(tid(page, 'context-item').filter({ has: page.locator('[data-level="chapter"]') }).or(page.locator('[data-testid="context-item"][data-level="chapter"]')).first()).toBeVisible();
    await expect(page.locator('[data-testid="context-item"][data-level="chapter"] textarea[data-testid="context-item-text"]')).toHaveValue('Edited in the plan.');
  });
});

test.describe('the add boxes (#10, #11: keys typed during a create, a blur outside the Plan)', () => {
  for (const c of [
    { step: 4 as StepNo, testid: 'plan-folder-add', cmd: 'node_create', first: 'Chapter 3', next: ['Chap', 'ter 4'], field: (id: string) => `[data-testid="plan-folder"][data-id="${id}"] [data-testid="plan-folder-synopsis"]` },
    { step: 3 as StepNo, testid: 'plan-character-add', cmd: 'codex_create', first: 'Ren', next: ['Ha', 'ru'], field: (id: string) => `[data-testid="plan-character"][data-entry-id="${id}"] [data-testid="plan-character-summary"]` },
  ]) {
    test(`step ${c.step}: keys typed while "${c.first}" is created stay in the box and make the next one; nothing is split or added twice`, async ({ page }) => {
      await openPlan(page);
      await toStep(page, c.step);
      const add = tid(page, c.testid);
      await add.click();
      await mock.latency(page, 150);
      const mark = await ipcMark(page);
      await page.keyboard.type(c.first);
      await page.keyboard.press('Enter');
      await page.keyboard.type(c.next[0]);
      await expect.poll(async () => (await callsSince(page, c.cmd, mark)).length).toBe(1);
      await page.waitForTimeout(100);
      await page.keyboard.type(c.next[1]);
      await expect(add).toBeFocused();
      await expect(add).toHaveValue(c.next.join(''));
      await page.keyboard.press('Enter');
      await expect.poll(async () => (await callsSince(page, c.cmd, mark)).length).toBe(2);
      const made = await callsSince(page, c.cmd, mark);
      expect(made.map((e) => (e.args as { title: string }).title)).toEqual([c.first, c.next.join('')]);
      await expect(page.locator(c.field((made[1].result as { id: string }).id))).toBeFocused();
      await mock.latency(page, 0);
      expect(await writes(page, mark), 'no stray entry or folder, no synopsis or summary written').toEqual([c.cmd, c.cmd]);
    });
  }

  test('a blur outside the Plan (the window losing focus) keeps the text and adds nothing; Tab to Back adds it', async ({ page }) => {
    await openPlan(page);
    await toStep(page, 4);
    const add = tid(page, 'plan-folder-add');
    await add.click();
    await page.keyboard.type('Chapter 9');
    const mark = await ipcMark(page);
    await add.evaluate((el) => (el as HTMLElement).blur());
    await expect(add).not.toBeFocused();
    await page.waitForTimeout(200);
    expect(await writes(page, mark)).toEqual([]);
    await expect(add).toHaveValue('Chapter 9');
    await add.focus();
    await page.keyboard.press('Tab');
    await expect(tid(page, 'plan-back')).toBeFocused();
    const made = await waitForIpc(page, 'node_create', { since: mark });
    expect((made.args as { title: string }).title).toBe('Chapter 9');
    await expect(add).toHaveValue('');
    await expect(tid(page, 'plan-back')).toBeFocused();
  });
});

test.describe('step 5: character charts (#12)', () => {
  test('Kai Asano\'s boxes follow the entry\'s meta keys in order, with their labels', async ({ page }) => {
    await openPlan(page);
    await toStep(page, 5);
    const chart = page.locator('[data-testid="plan-chart"][data-entry-id="kaiasano"]');
    const fields = chart.getByTestId('plan-chart-field');
    expect(await fields.evaluateAll((els) => els.map((e) => e.getAttribute('data-key')))).toEqual(['age', 'occupation', 'origin', 'role']);
    for (const key of ['age', 'occupation', 'origin', 'role']) {
      const label = t('en', `codex.field.${key}`);
      await expect(chart.locator(`[data-testid="plan-chart-field"][data-key="${key}"]`)).toHaveAccessibleName(new RegExp(`^${label}( of Kai Asano)?$`));
    }
    expect(await fields.evaluateAll((els) => els.map((e) => (e as HTMLInputElement).value))).toEqual(['35', 'Ferry mechanic', 'Shiomi', '']);
  });

  test('typing a role is one doc_set_meta and one changed line; clearing it keeps the key as ""; tabbing through sends nothing', async ({ page }) => {
    await openPlan(page);
    await toStep(page, 5);
    const file = 'codex/characters/Kai Asano.md';
    const before = (await mock.disk(page))[file];
    const role = page.locator('[data-testid="plan-chart"][data-entry-id="kaiasano"] [data-testid="plan-chart-field"][data-key="role"]');
    let mark = await ipcMark(page);
    await role.click();
    await typeAndEnter(page, role, 'Ferry mechanic');
    await waitForIpc(page, 'doc_set_meta', { since: mark });
    expect((await callsSince(page, 'doc_set_meta', mark)).map((e) => e.args)).toEqual([{ id: 'kaiasano', patch: { meta: { role: 'Ferry mechanic' } } }]);
    const typed = (await mock.disk(page))[file];
    expect(diffLines(before, typed)).toEqual({ removed: ['  role: ""'], added: ['  role: Ferry mechanic'] });
    mark = await ipcMark(page);
    await role.click();
    await page.keyboard.press('Control+a');
    await page.keyboard.press('Delete');
    await page.keyboard.press('Enter');
    await waitForIpc(page, 'doc_set_meta', { since: mark });
    expect(diffLines(typed, (await mock.disk(page))[file])).toEqual({ removed: ['  role: Ferry mechanic'], added: ['  role: ""'] });
    mark = await ipcMark(page);
    await page.getByTestId('plan-chart-field').first().focus();
    for (let i = 0; i < 20; i++) {
      await page.keyboard.press('Tab');
      if ((await active(page)).tid === 'plan-next') break;
    }
    expect(await writes(page, mark)).toEqual([]);
  });

});

test.describe('step 6: scene list (#13)', () => {
  test('the groups equal the grid\'s chapter columns; each scene shows its title and POV', async ({ page }) => {
    await openPlan(page);
    await toStep(page, 6);
    const tree = await mock.tree(page);
    const groups = await page.getByTestId('plan-scene-group').evaluateAll((els) =>
      els.map((g) => ({
        folder: g.getAttribute('data-folder'),
        title: g.querySelector('[data-testid="plan-scene-group-title"]')?.textContent?.trim() ?? '',
        scenes: [...g.querySelectorAll('[data-testid="plan-scene"]')].map((s) => (s.querySelector('[data-testid="plan-scene-title"]') as HTMLInputElement).value),
      })),
    );
    expect(groups.map((g) => g.folder)).toEqual(GROUPS.map((g) => nodeIn(tree, g.title).id));
    expect(groups.map((g) => g.scenes)).toEqual(GROUPS.map((g) => g.scenes));
    GROUPS.forEach((g, i) => expect(groups[i].title).toContain(g.title));
    await tid(page, 'plan-close').click();
    const heads = await page.getByTestId('plot-column-title').allInnerTexts();
    expect(heads.filter((h) => GROUPS.some((g) => g.title === h))).toEqual(GROUPS.map((g) => g.title));
  });

  test('scenes with a POV show the character; the others show none', async ({ page }) => {
    await openPlan(page);
    await toStep(page, 6);
    const tree = await mock.tree(page);
    const pov = (title: string) => page.locator(`[data-testid="plan-scene"][data-id="${nodeIn(tree, title).id}"]`).getByTestId('plan-scene-pov');
    await expect(pov('Platform at Dusk')).toContainText('Mara Kisaragi');
    await expect(pov('Cap Pos')).toContainText('Kai Asano');
    expect(await selectedValue(page, pov('Letters in the Tide'))).toBe('none');
  });

  test('a title commit changes the title and the file name', async ({ page }) => {
    await openPlan(page);
    await toStep(page, 6);
    const tree = await mock.tree(page);
    const id = nodeIn(tree, 'Kai Returns').id;
    const input = page.locator(`[data-testid="plan-scene"][data-id="${id}"]`).getByTestId('plan-scene-title');
    const mark = await ipcMark(page);
    await input.click();
    await typeAndEnter(page, input, 'Kai comes back');
    await waitForIpc(page, 'node_rename', { since: mark });
    expect((await callsSince(page, 'node_rename', mark)).map((e) => e.args)).toEqual([{ id, title: 'Kai comes back' }]);
    expect((await mock.tree(page)).manuscript.children.length).toBeGreaterThan(0);
    await waitForIpc(page, 'node_rename_file', { since: mark });
    const renamed = nodeIn(await mock.tree(page), 'Kai comes back');
    expect(renamed.id).toBe(id);
    expect(renamed.path).toMatch(/\/Kai comes back\.md$/);
  });

  test('choosing Kai Asano is one doc_set_meta and one changed line; "none" removes the line', async ({ page }) => {
    await openPlan(page);
    await toStep(page, 6);
    const id = nodeIn(await mock.tree(page), 'Toko Alat Tulis Kisaragi').id;
    const trigger = page.locator(`[data-testid="plan-scene"][data-id="${id}"]`).getByTestId('plan-scene-pov');
    const file = '/Toko Alat Tulis Kisaragi.md';
    const before = (await diskFile(page, file))!;
    let mark = await ipcMark(page);
    await pickOption(page, trigger, 'kaiasano');
    await waitForIpc(page, 'doc_set_meta', { since: mark });
    expect((await callsSince(page, 'doc_set_meta', mark)).map((e) => e.args)).toEqual([{ id, patch: { meta: { pov: 'kaiasano' } } }]);
    const chosen = (await diskFile(page, file))!;
    expect(diffLines(before, chosen)).toEqual({ removed: ['  pov: Mara'], added: ['  pov: kaiasano'] });
    mark = await ipcMark(page);
    await pickOption(page, trigger, 'none');
    await waitForIpc(page, 'doc_set_meta', { since: mark });
    expect((await callsSince(page, 'doc_set_meta', mark)).map((e) => e.args)).toEqual([{ id, patch: { meta: { pov: null } } }]);
    expect(diffLines(chosen, (await diskFile(page, file))!)).toEqual({ removed: ['  pov: kaiasano'], added: [] });
  });

  test('a POV chosen in the Plan (an entry id) reads as the character\'s name in the colophon, on the card and in the outliner', async ({ page }) => {
    const u = await openPlan(page);
    await toStep(page, 6);
    const id = nodeIn(await mock.tree(page), 'Letters in the Tide').id;
    const mark = await ipcMark(page);
    await pickOption(page, page.locator(`[data-testid="plan-scene"][data-id="${id}"]`).getByTestId('plan-scene-pov'), 'kaiasano');
    await waitForIpc(page, 'doc_set_meta', { since: mark });
    expect((await diskFile(page, '/Letters in the Tide.md'))!).toContain('  pov: kaiasano\n');
    await tid(page, 'plan-close').click();
    await showView(page, 'write');
    await openScene(page, 'Letters in the Tide');
    await expect(u.colophonItem('pov')).toContainText('Kai Asano');
    await expect(u.colophon).not.toContainText('kaiasano');
    await showView(page, 'corkboard');
    await u.node('Bab 2: Surat Garam').click();
    await expect(u.card('Letters in the Tide').getByTestId('card-pov')).toHaveText('Kai Asano');
    await showView(page, 'outliner');
    await expect(page.locator(`tr[data-node-id="${id}"] td[data-col="meta.pov"]`)).toHaveText('Kai Asano');
  });

  test('Add a scene in Chapter 1: one node_create with status idea, the exact stub file, the input focused and empty', async ({ page }) => {
    await openPlan(page);
    await toStep(page, 6);
    const ch1 = nodeIn(await mock.tree(page), 'Chapter 1: The Last Ferry').id;
    const add = group(page, ch1).getByTestId('plan-scene-add');
    const mark = await ipcMark(page);
    await add.click();
    await typeAndEnter(page, add, 'The pier at night');
    const made = await waitForIpc(page, 'node_create', { since: mark });
    expect(made.args).toEqual({ parent: ch1, kind: 'doc', title: 'The pier at night', index: null, template: null, meta: { status: 'idea' } });
    const id = (made.result as { id: string }).id;
    expect((await diskFile(page, '/The pier at night.md'))!).toBe(`---\nid: ${id}\ntitle: The pier at night\nstatus: idea\n---\n`);
    await expect(add).toBeFocused();
    await expect(add).toHaveValue('');
    await expect(group(page, ch1).locator(`[data-testid="plan-scene"][data-id="${id}"]`)).toBeVisible();
  });

  for (const latency of [0, 200]) {
    test(`three titles typed with no delay land in order (latency ${latency} ms), the grid shows them as stubs under No plotline`, async ({ page }) => {
      await openPlan(page);
      await toStep(page, 6);
      if (latency) await mock.latency(page, latency);
      const ch1 = nodeIn(await mock.tree(page), 'Chapter 1: The Last Ferry').id;
      const add = group(page, ch1).getByTestId('plan-scene-add');
      const mark = await ipcMark(page);
      await add.click();
      const titles = ['Alpha scene', 'Beta scene', 'Gamma scene'];
      for (const title of titles) {
        await page.keyboard.type(title);
        await page.keyboard.press('Enter');
      }
      await expect.poll(async () => (await callsSince(page, 'node_create', mark)).length, { timeout: 10_000 }).toBe(3);
      const calls = await callsSince(page, 'node_create', mark);
      expect(calls.map((c) => (c.args as { title: string }).title)).toEqual(titles);
      const ids = calls.map((c) => (c.result as { id: string }).id);
      const order = (await orderLine(page, 'Chapter 1 The Last Ferry/_folder.yaml')).replace(/^order: \[|\]$/g, '').split(', ');
      expect(order.slice(-3)).toEqual(ids);
      await expect(add).toBeFocused();
      await expect(add).toHaveValue('');
      if (latency) await mock.latency(page, 0);
      await page.keyboard.press('Control+5');
      for (const title of titles) {
        await expect(card(page, title, '')).toHaveCount(1);
        await expect(card(page, title, '')).toHaveAttribute('data-stub', 'true');
      }
      const u = ui(page);
      for (const title of titles) await expect(u.node(title)).toBeVisible();
    });
  }

});

test.describe('step 7: scene notes (#14)', () => {
  test('one note per scene in binder order', async ({ page }) => {
    await openPlan(page);
    await toStep(page, 7);
    const tree = await mock.tree(page);
    const ids = await page.getByTestId('plan-note').evaluateAll((els) => els.map((e) => e.getAttribute('data-id')));
    expect(ids).toEqual(SCENES.map((s) => nodeIn(tree, s).id));
    expect(await page.getByTestId('plan-note-title').allInnerTexts()).toEqual(SCENES);
  });

  test('a commit is one doc_set_meta and one changed line, and the corkboard card shows it', async ({ page }) => {
    const u = await openPlan(page);
    await toStep(page, 7);
    const id = nodeIn(await mock.tree(page), 'Letters in the Tide').id;
    const box = page.locator(`[data-testid="plan-note"][data-id="${id}"]`).getByTestId('plan-note-synopsis');
    const before = (await diskFile(page, '/Letters in the Tide.md'))!;
    expect(before).not.toContain('synopsis:');
    const mark = await ipcMark(page);
    const text = 'Kai writes to the sea.';
    await box.click();
    await typeAndEnter(page, box, text);
    await waitForIpc(page, 'doc_set_meta', { since: mark });
    expect((await callsSince(page, 'doc_set_meta', mark)).map((e) => e.args)).toEqual([{ id, patch: { synopsis: text } }]);
    const after = (await diskFile(page, '/Letters in the Tide.md'))!;
    expect(diffLines(before, after)).toEqual({ removed: [], added: [`synopsis: ${text}`] });
    await tid(page, 'plan-close').click();
    await showView(page, 'corkboard');
    await u.node('Bab 2: Surat Garam').click();
    await expect(u.card('Letters in the Tide')).toContainText(text);
  });
});

test.describe('the Write view reads what the Plan wrote (#9)', () => {
  test('the Write view\'s context stack reads the new sentence with no reload and no binder_tree call', async ({ page }) => {
    await openPlan(page);
    await toStep(page, 1);
    const text = 'A ferry that never came, and the woman who waited.';
    await fillAndEnter(page, tid(page, 'plan-logline'), text);
    await waitForIpc(page, 'book_set');
    await tid(page, 'plan-close').click();
    await showView(page, 'write');
    await openScene(page, 'Lanterns on the Water');
    const mark = await ipcMark(page);
    const toggle = tid(page, 'context-stack-toggle');
    if ((await toggle.getAttribute('aria-expanded')) !== 'true') await toggle.click();
    await expect(tid(page, 'context-item').first()).toHaveAttribute('data-level', 'book');
    await expect(tid(page, 'context-item-text').first()).toHaveText(text);
    expect(await callsSince(page, 'binder_tree', mark)).toHaveLength(0);
  });
});

test.describe('seed plan-empty', () => {
  test.use({ mockConfig: { seed: 'plan-empty', settings: { hintsSeen: ['bubble'] } } });

  test('an empty add input sends nothing and an IME Enter adds nothing, in steps 3, 4 and 6', async ({ page }) => {
    await openPlanEmpty(page);
    for (const [step, testid] of [[3, 'plan-character-add'], [4, 'plan-folder-add'], [6, 'plan-scene-add']] as const) {
      await toStep(page, step as StepNo);
      const add = tid(page, testid).first();
      await add.click();
      const mark = await ipcMark(page);
      await page.keyboard.press('Enter');
      await page.keyboard.type('Draft');
      await add.evaluate((el) => el.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', isComposing: true, bubbles: true, cancelable: true })));
      expect(await writes(page, mark), `step ${step}`).toEqual([]);
      await page.keyboard.press('Escape');
      await expect(add).toHaveValue('');
    }
  });

  test('on seed plan-empty the hint\'s link opens step 1 and every step is empty', async ({ page }) => {
    await openPlotEmpty(page);
    const u = await openPlot(page);
    const link = tid(page, 'plot-empty-plan');
    await expect(link).toBeVisible();
    await expect(tid(page, 'plot-empty').getByTestId('plot-empty-plan')).toHaveCount(1);
    await expect(u.app).toHaveAttribute('data-view', 'plot');
    await link.click();
    await expect(u.app).toHaveAttribute('data-view', 'plan');
    await expect(u.spineRoom('plot')).toHaveAttribute('aria-current', 'page');
    await expect(planView(page)).toHaveAttribute('data-step', '1');
    expect((await rail(page)).map((r) => [r.step, r.state, r.current])).toEqual([1, 2, 3, 4, 5, 6, 7].map((n) => [n, 'empty', n === 1]));
  });

  test('on seed plan-empty the empty state links to step 3', async ({ page }) => {
    await openPlanEmpty(page);
    await toStep(page, 5);
    await expect(page.locator('[data-testid="plan-empty"][data-step="5"]')).toBeVisible();
    await page.getByRole('button', { name: t('en', 'plan.toStep3') }).or(page.getByRole('link', { name: t('en', 'plan.toStep3') })).click();
    await expect(planView(page)).toHaveAttribute('data-step', '3');
  });
  test('on seed plan-empty "Loose scenes" takes the first scene at the root', async ({ page }) => {
    await openPlanEmpty(page);
    await toStep(page, 6);
    const root = await rootId(page);
    const g = group(page, root);
    await expect(g).toHaveCount(1);
    await expect(g.getByTestId('plan-scene-group-title')).toHaveText(t('en', 'plot.loose'));
    const mark = await ipcMark(page);
    const add = g.getByTestId('plan-scene-add');
    await add.click();
    await typeAndEnter(page, add, 'First light');
    const made = await waitForIpc(page, 'node_create', { since: mark });
    expect(made.args).toEqual({ parent: root, kind: 'doc', title: 'First light', index: null, template: null, meta: { status: 'idea' } });
    await expect(g.getByTestId('plan-scene')).toHaveCount(1);
  });
});

for (const theme of ['dark', 'light'] as const) {
  test.describe(`axe: the Plan (${theme})`, () => {
    test.use({ colorScheme: theme, mockConfig: { seed: 'plan', settings: { hintsSeen: ['bubble'], theme } } });

    test(`every step of seed plan has no violations (${theme})`, async ({ page }) => {
      await openPlan(page);
      await expect(page.locator('html')).toHaveAttribute('data-theme', theme);
      for (const n of [1, 2, 3, 4, 5, 6, 7] as const) {
        await toStep(page, n);
        expect(await axe(page, '[data-testid="plan-view"]'), `step ${n}`).toEqual([]);
      }
    });
  });

  test.describe(`axe: the empty Plan (${theme})`, () => {
    test.use({ colorScheme: theme, mockConfig: { seed: 'plan-empty', settings: { hintsSeen: ['bubble'], theme } } });

    test(`step 1 and the empty states of plan-empty have no violations (${theme})`, async ({ page }) => {
      await openPlanEmpty(page);
      expect(await axe(page, '[data-testid="plan-view"]'), 'step 1').toEqual([]);
      for (const n of [3, 4, 5, 7] as const) {
        await toStep(page, n);
        expect(await axe(page, '[data-testid="plan-view"]'), `step ${n} (empty)`).toEqual([]);
      }
    });
  });
}

test.describe('alpha.2: the Grid · Plan switch (U15), the empty grid (U19)', () => {
  test('the switch names the face on show and counts the Plan\'s steps done; each side opens the other', async ({ page }) => {
    await openSample(page);
    await openPlot(page);
    const sw = tid(page, 'plot-view').getByTestId('plan-switch');
    await expect(sw).toHaveAttribute('data-room', 'grid');
    await expect(sw.locator('[aria-current="page"]')).toHaveText('Grid');
    await expect(tid(page, 'plot-plan')).toContainText(/Plan\s*\d+\/7/);
    await expect(tid(page, 'plot-plan')).toContainText(/\d+ of 7 steps done/);
    await tid(page, 'plot-plan').click();
    await expect(tid(page, 'plan-view')).toBeVisible();
    const inPlan = tid(page, 'plan-view').getByTestId('plan-switch');
    await expect(inPlan).toHaveAttribute('data-room', 'plan');
    await expect(inPlan.locator('[aria-current="page"]')).toContainText(/Plan\s*\d+\/7/);
    await expect(tid(page, 'plan-close')).toHaveText('Grid');
    const done = await tid(page, 'plan-view').locator('[data-testid="plan-step"][data-state="done"]').count();
    await expect(inPlan.locator('[aria-current="page"]')).toContainText(`${done}/7`);
    await expect(inPlan).toContainText(`${done} of 7 steps done`);
    expect(await axe(page, '[data-testid="plan-view"] [data-testid="plan-switch"]')).toEqual([]);
    await tid(page, 'plan-close').click();
    await expect(tid(page, 'plot-view')).toBeVisible();
  });

  test.describe('seed plan-empty', () => {
  test.use({ mockConfig: { seed: 'plan-empty', settings: { hintsSeen: ['bubble'] } } });
  test('an empty grid: Add plotline alone (and the switch); a plotline brings the rest of the toolbar', async ({ page }) => {
    await openPlotEmpty(page);
    await openPlot(page);
    await expect(tid(page, 'plot-toolbar')).toHaveAttribute('data-bare', 'true');
    await expect(tid(page, 'plot-add-plotline')).toBeVisible();
    for (const gone of ['plot-order', 'plot-add-column', 'plot-structure']) await expect(tid(page, gone)).toHaveCount(0);
    await expect(tid(page, 'plan-switch')).toBeVisible();
    await tid(page, 'plot-add-plotline').click();
    await page.keyboard.type('Main plot');
    await page.keyboard.press('Enter');
    await expect(tid(page, 'plot-add-column')).toBeVisible();
    await expect(tid(page, 'plot-toolbar')).not.toHaveAttribute('data-bare', 'true');
  });
  });
});
