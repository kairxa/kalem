import type { Page } from '@playwright/test';

import { expect, test } from '../fixtures';
import { t } from '../helpers/i18n';
import { appCalls, ipcMark, mock, waitForIpc } from '../helpers/ipc';
import { openPlanEmpty, planView, railStep, tid, toStep, typeAndEnter } from '../helpers/plan';
import { rootId } from '../helpers/plot';

test.use({ mockConfig: { seed: 'plan-empty', settings: { hintsSeen: ['bubble'] } } });

const MUTATES = /_(set|create|rename|trash|restore|move|write|delete|save|add|import|remove|empty|toggle|start|end|reveal)$|_from_name$|^(doc_set_meta|compile|web_clip)/;
const APP_ONLY = /^update_/;
const writes = async (page: Page, mark = 0) => (await appCalls(page, mark)).filter((c) => MUTATES.test(c.cmd) && !APP_ONLY.test(c.cmd));

const FRONT_KEYS = new Set(['id', 'title', 'kind', 'aliases', 'summary', 'tint', 'meta', 'status', 'synopsis', 'label', 'keywords', 'target', 'template_for', 'order']);
const PROJECT_KEYS = new Set(['format', 'id', 'title', 'lang', 'targets', 'labels', 'statuses', 'plotlines', 'fields', 'plot', 'logline', 'synopsis', 'compile']);
const ALLOWED_PATHS = [/^kalem\.yaml$/, /^manuscript\/(.+\/)?_folder\.yaml$/, /^manuscript\/.+\.md$/, /^codex\/characters\/[^/]+\.md$/, /^templates\/[^/]+\.md$/];

function topKeys(path: string, text: string): string[] {
  const body = path.endsWith('.md') ? (/^---\r?\n([\s\S]*?)\r?\n---/.exec(text)?.[1] ?? '') : text;
  return [...body.matchAll(/^([A-Za-z_][\w-]*):/gm)].map((m) => m[1]);
}

const L1 = 'A woman waits for a ferry that stopped running.';
const L2 = 'A woman waits for the ferry that never came.';
const P1 = 'Mara comes home for Obon and waits at the pier. Kai finds her there.';
const S1 = 'The festival night.';
const S2 = 'The morning after.';

test('Snowflake from nothing: the calls are exactly the oracle\'s and the disk holds nothing new', async ({ page }) => {
  await openPlanEmpty(page);
  const seedFiles = Object.keys(await mock.disk(page)).filter((p) => !p.startsWith('.kalem/'));
  const root = await rootId(page);
  const at = async () => (await writes(page)).length;
  const ids: Record<string, string> = {};
  const idOf = async (cmd: string, title: string) => {
    const entry = (await writes(page)).find((c) => c.cmd === cmd && (c.args as { title?: string }).title === title)!;
    return (entry.result as { id: string }).id;
  };

  await expect(tid(page, 'plan-logline')).toBeFocused();
  await page.keyboard.type(L1);
  await page.keyboard.press('Enter');
  await waitForIpc(page, 'book_set');

  let n = await at();
  const mark = await ipcMark(page);
  await tid(page, 'plan-next').click();
  await tid(page, 'plan-next').click();
  await expect(planView(page)).toHaveAttribute('data-step', '3');
  expect((await appCalls(page, mark)).map((c) => c.cmd)).toEqual([]);
  expect(await at()).toBe(n);

  await toStep(page, 4);
  for (const [title, syn] of [['Chapter One', S1], ['Chapter Two', S2]] as const) {
    const add = tid(page, 'plan-folder-add');
    await add.click();
    await typeAndEnter(page, add, title);
    ids[title] = await (async () => {
      await expect.poll(async () => (await writes(page)).some((c) => c.cmd === 'node_create' && (c.args as { title: string }).title === title)).toBe(true);
      return idOf('node_create', title);
    })();
    const box = page.locator(`[data-testid="plan-folder"][data-id="${ids[title]}"]`).getByTestId('plan-folder-synopsis');
    await expect(box).toBeFocused();
    await typeAndEnter(page, box, syn);
    await expect.poll(async () => (await writes(page)).some((c) => c.cmd === 'doc_set_meta' && (c.args as { id: string }).id === ids[title])).toBe(true);
  }

  await toStep(page, 2);
  await expect(tid(page, 'plan-ref')).toContainText(L1);
  await expect(tid(page, 'plan-synopsis')).toBeFocused();
  await page.keyboard.type(P1);
  await page.keyboard.press('Enter');
  await expect.poll(async () => (await writes(page)).filter((c) => c.cmd === 'book_set').length).toBe(2);

  await toStep(page, 3);
  for (const [name, summary] of [['Mina', 'The ferry pilot.'], ['Joe', 'Her brother.']] as const) {
    const add = tid(page, 'plan-character-add');
    await add.click();
    await typeAndEnter(page, add, name);
    await expect.poll(async () => (await writes(page)).some((c) => c.cmd === 'codex_create' && (c.args as { title: string }).title === name)).toBe(true);
    ids[name] = await idOf('codex_create', name);
    const box = page.locator(`[data-testid="plan-character"][data-entry-id="${ids[name]}"]`).getByTestId('plan-character-summary');
    await expect(box).toBeFocused();
    await typeAndEnter(page, box, summary);
    await expect.poll(async () => (await writes(page)).some((c) => c.cmd === 'codex_set' && (c.args as { id: string }).id === ids[name])).toBe(true);
  }

  await toStep(page, 5);
  const occ = page.locator(`[data-testid="plan-chart"][data-entry-id="${ids.Mina}"] [data-testid="plan-chart-field"][data-key="occupation"]`);
  await occ.click();
  await typeAndEnter(page, occ, 'Ferry pilot');
  await expect.poll(async () => (await writes(page)).some((c) => c.cmd === 'doc_set_meta' && (c.args as { id: string }).id === ids.Mina)).toBe(true);

  await toStep(page, 6);
  for (const [folder, title] of [['Chapter One', 'Scene A'], ['Chapter One', 'Scene B'], ['Chapter Two', 'Scene C']] as const) {
    const add = page.locator(`[data-testid="plan-scene-group"][data-folder="${ids[folder]}"]`).getByTestId('plan-scene-add');
    await add.click();
    await typeAndEnter(page, add, title);
    await expect.poll(async () => (await writes(page)).some((c) => c.cmd === 'node_create' && (c.args as { title: string }).title === title)).toBe(true);
    ids[title] = await idOf('node_create', title);
  }

  await toStep(page, 7);
  const note = page.locator(`[data-testid="plan-note"][data-id="${ids['Scene A']}"]`).getByTestId('plan-note-synopsis');
  await note.click();
  await typeAndEnter(page, note, 'Mina sees the last boat leave.');
  await expect.poll(async () => (await writes(page)).some((c) => c.cmd === 'doc_set_meta' && (c.args as { id: string }).id === ids['Scene A'])).toBe(true);

  await toStep(page, 1);
  await expect(tid(page, 'plan-logline')).toBeFocused();
  await typeAndEnter(page, tid(page, 'plan-logline'), L2);
  await expect.poll(async () => (await writes(page)).filter((c) => c.cmd === 'book_set').length).toBe(3);

  const stub = { status: 'idea' };
  const expected = [
    { cmd: 'book_set', args: { patch: { logline: L1 } } },
    { cmd: 'node_create', args: { parent: root, kind: 'folder', title: 'Chapter One', index: null, template: null } },
    { cmd: 'doc_set_meta', args: { id: ids['Chapter One'], patch: { synopsis: S1 } } },
    { cmd: 'node_create', args: { parent: root, kind: 'folder', title: 'Chapter Two', index: null, template: null } },
    { cmd: 'doc_set_meta', args: { id: ids['Chapter Two'], patch: { synopsis: S2 } } },
    { cmd: 'book_set', args: { patch: { synopsis: P1 } } },
    { cmd: 'codex_create', args: { kind: 'character', customKind: null, title: 'Mina', aliases: [], template: null } },
    { cmd: 'codex_set', args: { id: ids.Mina, patch: { summary: 'The ferry pilot.' } } },
    { cmd: 'codex_create', args: { kind: 'character', customKind: null, title: 'Joe', aliases: [], template: null } },
    { cmd: 'codex_set', args: { id: ids.Joe, patch: { summary: 'Her brother.' } } },
    { cmd: 'doc_set_meta', args: { id: ids.Mina, patch: { meta: { occupation: 'Ferry pilot' } } } },
    { cmd: 'node_create', args: { parent: ids['Chapter One'], kind: 'doc', title: 'Scene A', index: null, template: null, meta: stub } },
    { cmd: 'node_create', args: { parent: ids['Chapter One'], kind: 'doc', title: 'Scene B', index: null, template: null, meta: stub } },
    { cmd: 'node_create', args: { parent: ids['Chapter Two'], kind: 'doc', title: 'Scene C', index: null, template: null, meta: stub } },
    { cmd: 'doc_set_meta', args: { id: ids['Scene A'], patch: { synopsis: 'Mina sees the last boat leave.' } } },
    { cmd: 'book_set', args: { patch: { logline: L2 } } },
  ];
  expect((await writes(page)).map(({ cmd, args }) => ({ cmd, args }))).toEqual(expected);

  const disk = await mock.disk(page);
  const files = Object.keys(disk).filter((p) => !p.startsWith('.kalem/'));
  const stray = files.filter((p) => !seedFiles.includes(p) && !ALLOWED_PATHS.some((re) => re.test(p)));
  expect(stray).toEqual([]);
  for (const path of files.filter((p) => p !== 'kalem.yaml' && (p.endsWith('.md') || p.endsWith('_folder.yaml')))) {
    const unknown = topKeys(path, disk[path]).filter((k) => !FRONT_KEYS.has(k));
    expect(unknown, path).toEqual([]);
  }
  const projectKeys = topKeys('kalem.yaml', disk['kalem.yaml']);
  expect(projectKeys.filter((k) => !PROJECT_KEYS.has(k))).toEqual([]);
  expect(disk['kalem.yaml']).toContain(`logline: ${L2}\nsynopsis: ${P1}\n`);
  expect(files.filter((p) => p.startsWith('codex/')).sort()).toEqual(['codex/characters/Joe.md', 'codex/characters/Mina.md']);
  expect(files.filter((p) => p.startsWith('templates/')).sort()).toEqual(['templates/character.md', 'templates/item.md', 'templates/lore.md', 'templates/place.md']);
  expect(files.filter((p) => p.endsWith('.md') && p.startsWith('manuscript/')).length).toBe(3);
});

test.describe('Indonesian', () => {
  test.use({ mockConfig: { seed: 'plan-empty', settings: { locale: 'id', hintsSeen: ['bubble'] } } });

  test('steps 1 and 6 speak Indonesian: "Satu kalimat" and "Tambah adegan"', async ({ page }) => {
    await openPlanEmpty(page);
    await expect(railStep(page, 1).getByTestId('plan-step-name')).toHaveText('Satu kalimat');
    await expect(railStep(page, 1).getByTestId('plan-step-name')).toHaveText(t('id', 'plan.step.1'));
    await expect(tid(page, 'plan-panel')).toBeVisible();
    await expect(tid(page, 'plan-panel-hint')).toHaveText(t('id', 'plan.hint.1'));
    await expect(tid(page, 'plan-logline')).toBeFocused();
    await page.keyboard.type('Seorang perempuan menunggu kapal yang berhenti berlayar.');
    await page.keyboard.press('Enter');
    await waitForIpc(page, 'book_set');
    expect((await mock.disk(page))['kalem.yaml']).toContain('logline: Seorang perempuan menunggu kapal yang berhenti berlayar.\n');
    await toStep(page, 6);
    await expect(tid(page, 'plan-panel')).toHaveAttribute('data-step', '6');
    await expect(railStep(page, 6).getByTestId('plan-step-name')).toHaveText('Daftar adegan');
    await expect(tid(page, 'plan-scene-add').first()).toHaveAttribute('placeholder', 'Tambah adegan');
    await expect(tid(page, 'plan-scene-add').first()).toHaveAttribute('placeholder', t('id', 'plan.addScene'));
    await expect(tid(page, 'plan-scene-group-title').first()).toHaveText(t('id', 'plot.loose'));
    await expect(tid(page, 'plan-next')).toHaveText(t('id', 'plan.next'));
    const add = tid(page, 'plan-scene-add').first();
    await add.click();
    await typeAndEnter(page, add, 'Dermaga malam hari');
    await waitForIpc(page, 'node_create');
  });
});
