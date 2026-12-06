import type { Page } from '@playwright/test';

import { expect, test } from '../fixtures';
import { axe } from '../helpers/axe';
import { callsSince, ipcMark, mock, waitForIpc } from '../helpers/ipc';
import { openCreateEntry, openRowMenu, openSample, openScene, openTemplatePicker, selectText } from '../helpers/ui';

const FOLDER = 'Chapter 1: The Last Ferry';

async function nightTemplate(page: Page) {
  await page.evaluate(async () => {
    const b = window.__kalemMock!.backend;
    const id = b.findId('Kai Returns')!;
    const r = (await b.handle('doc_read', { id })) as { hash: string };
    await b.handle('doc_write', { id, body: '## {{title}}\n\nWritten on {{date}}.\n\n## Beats\n', baseHash: r.hash });
    await b.handle('template_save', { from: id, title: 'Night scene' });
  });
}

test.describe('the template picker for scenes (M4 #18)', () => {
  test('P1.5-margin #19: with no scene open, the picker hides editor-empty; closing it brings it back centred', async ({ page }) => {
    const u = await openSample(page);
    await expect(u.editorEmpty).toBeVisible();
    await openTemplatePicker(page, FOLDER);
    await expect(u.editorEmpty).toBeHidden();
    await page.keyboard.press('Escape');
    await expect(u.templatePicker).toBeHidden();
    await expect(u.editorEmpty).toBeVisible();
    await expect(async () => {
      const w = (await u.write.boundingBox())!;
      const e = (await u.editorEmpty.boundingBox())!;
      const dx = e.x + e.width / 2 - (w.x + w.width / 2);
      const fy = (e.y + e.height / 2 - w.y) / w.height;
      expect(Math.abs(dx), `horizontal offset ${dx.toFixed(1)} px`).toBeLessThanOrEqual(4);
      expect(fy).toBeGreaterThanOrEqual(0.4);
      expect(fy).toBeLessThanOrEqual(0.6);
    }).toPass({ timeout: 3_000 });
  });

  test('no scene template yet: template-picker-empty explains "Save as template"; Esc returns focus', async ({ page }) => {
    const u = await openSample(page);
    await openTemplatePicker(page, FOLDER);
    await expect(u.templatePickerEmpty).toBeVisible();
    await expect(u.templatePickerEmpty).toContainText('Save as template');
    await expect(u.templateOptions).toHaveCount(0);
    await expect(u.templatePickerEmpty.getByRole('heading', { name: "Reuse a scene you've set up once" })).toBeVisible();
    await expect(u.templatePickerEmpty.locator('ul li')).toHaveCount(3);
    await expect(u.templatePickerEmpty.locator('ol li')).toHaveCount(3);
    await expect(u.templateSaveOpen).toHaveCount(0);
    await expect(u.templatePickerMore).toHaveCount(0);
    expect(await axe(page, '[data-testid="template-picker"]')).toEqual([]);
    await page.keyboard.press('Escape');
    await expect(u.templatePicker).toBeHidden();
    await expect(page.locator(':focus')).toBeVisible();
  });

  test('the explainer saves the open scene as the first template, then lists it with the keys on the list', async ({ page }) => {
    const u = await openSample(page);
    await openScene(page, 'Cap Pos');
    await openTemplatePicker(page, FOLDER);
    await expect(u.templateSaveOpen).toHaveText('Save “Cap Pos” as a template');
    const mark = await ipcMark(page);
    await u.templateSaveOpen.click();
    await expect(u.templateOptions).toHaveCount(1);
    await expect(u.templateOption('templates/Cap Pos.md')).toContainText('Cap Pos');
    expect(await callsSince(page, 'template_save', mark)).toHaveLength(1);
    await expect(u.templatePickerEmpty).toHaveCount(0);
    await expect(u.templatePickerMore).toContainText('Save as template');
    await expect(u.templatePicker.getByRole('listbox')).toBeFocused();
    await page.keyboard.press('Enter');
    const made = await waitForIpc(page, 'node_create', { since: mark });
    expect(made.args).toMatchObject({ kind: 'doc', template: 'templates/Cap Pos.md' });
    await expect(u.templatePicker).toBeHidden();
  });

  test('options show title, headings and fields; arrows, Enter creates the scene from it and opens it in Write', async ({ page }) => {
    const u = await openSample(page);
    await nightTemplate(page);
    await page.evaluate(() => window.__kalemMock!.backend.handle('template_save', { from: window.__kalemMock!.findId('Cap Pos')!, title: 'Letter' }));
    await openTemplatePicker(page, FOLDER);
    await expect(u.templateOptions).toHaveCount(2);
    const night = u.templateOption('templates/Night scene.md');
    await expect(night).toContainText('Night scene');
    await expect(night).toContainText('Beats');
    await expect(u.templateOption('templates/Letter.md')).toContainText(/pov|location|mood|plotlines/i);
    await expect(u.templatePicker.getByRole('listbox')).toBeVisible();
    const selected = () => u.templateOptions.evaluateAll((els) => els.findIndex((e) => e.getAttribute('aria-selected') === 'true'));
    const first = await selected();
    await page.keyboard.press('ArrowDown');
    await expect.poll(selected).toBe((first + 1) % 2);
    await page.keyboard.press('ArrowUp');
    await expect.poll(selected).toBe(first);
    for (let i = 0; i < 4; i++) {
      await page.keyboard.press('Tab');
      expect(await u.templatePicker.evaluate((el) => el.contains(document.activeElement))).toBe(true);
    }
    while ((await night.getAttribute('aria-selected')) !== 'true') await page.keyboard.press('ArrowDown');
    await u.templatePicker.getByRole('listbox').focus();
    const mark = await ipcMark(page);
    await page.keyboard.press('Enter');
    const made = await waitForIpc(page, 'node_create', { since: mark });
    expect(made.args).toMatchObject({ parent: await mock.findId(page, FOLDER), kind: 'doc', template: 'templates/Night scene.md' });
    await expect(u.templatePicker).toBeHidden();
    const id = (made.result as { id: string }).id;
    const title = await page.evaluate((i) => window.__kalemMock!.backend.open!.nodes.get(i)!.title, id);
    await expect(u.write).toBeVisible();
    await expect(u.editor).toBeFocused();
    const file = Object.entries(await mock.disk(page)).find(([, t]) => t.includes(`id: ${id}\n`))![1];
    expect(file).toContain(`## ${title}\n\nWritten on 2026-10-22.\n`);
    expect(file).toContain('synopsis: "Kai comes back to Shiomi');
    expect(file).toContain('  pov: "Kai"');
    expect(file).toContain('status: todo');
    expect(file).not.toContain('template_for');
  });

  test('the picker looks like the Settings sheet and is axe-clean in both themes', async ({ page }) => {
    const u = await openSample(page);
    await nightTemplate(page);
    await openTemplatePicker(page, FOLDER);
    await expect(u.templateOptions).toHaveCount(1);
    expect(await axe(page, '[data-testid="template-picker"]')).toEqual([]);
    await page.keyboard.press('Escape');
    await page.emulateMedia({ colorScheme: 'light' });
    await openTemplatePicker(page, FOLDER);
    expect(await axe(page, '[data-testid="template-picker"]')).toEqual([]);
  });
});

test.describe('the template picker for entries (M4 #18)', () => {
  test('from codex-create: the kind\'s templates (the built-in sheet before templates/ exists)', async ({ page }) => {
    const u = await openSample(page);
    await openScene(page, 'Platform at Dusk');
    await selectText(page, 'clerk');
    await openCreateEntry(page);
    await u.codexCreateTemplate.click();
    await expect(u.templatePicker).toBeVisible();
    await expect(u.templateOptions).toHaveCount(2);
    await expect(u.templateOptions.first()).toHaveAttribute('data-template-id', '');
    await expect(u.templateOptions.first()).toContainText('No template');
    await expect(u.templateOption('builtin:character')).toContainText('Character sheet');
    await expect(u.templateOption('builtin:character')).toContainText(/Appearance/);
    await page.keyboard.press('Escape');
    await expect(u.templatePicker).toBeHidden();
    await expect(u.codexCreate).toBeVisible();
  });

  test('review fix: the popover is inert and under the picker\'s scrim while it is open; "No template" makes a blank entry', async ({ page }) => {
    const u = await openSample(page);
    await openScene(page, 'Platform at Dusk');
    await selectText(page, 'clerk');
    await openCreateEntry(page);
    await u.codexCreateTemplate.click();
    await expect(u.templatePicker).toBeVisible();
    await expect(u.codexCreate).toHaveAttribute('inert', '');
    const save = (await u.codexCreateSave.boundingBox())!;
    const top = await page.evaluate(([x, y]) => document.elementFromPoint(x, y)?.closest('[data-testid="codex-create"]') !== null, [save.x + save.width / 2, save.y + save.height / 2] as const);
    expect(top, 'the popover is under the scrim').toBe(false);
    await u.templateOptions.first().click();
    await expect(u.templatePicker).toBeHidden();
    await expect(u.codexCreate).not.toHaveAttribute('inert', '');
    await expect(u.codexCreateTemplate).toContainText('No template');
    const mark = await ipcMark(page);
    await u.codexCreateSave.click();
    const made = await waitForIpc(page, 'codex_create', { since: mark });
    expect(made.args).toMatchObject({ kind: 'character', title: 'clerk', template: '' });
    const id = (made.result as { id: string }).id;
    expect((await mock.disk(page))['codex/characters/clerk.md']).toBe(`---\nid: ${id}\ntitle: clerk\nkind: character\n---\n`);
  });

  test('New entry › From a template…: the entry templates; Enter creates an entry with its fields', async ({ page }) => {
    const u = await openSample(page);
    await page.evaluate(() => window.__kalemMock!.backend.handle('template_save', { from: 'kaiasano', title: 'Sailor' }));
    await u.codexNew.click();
    await page.getByTestId('codex-new-template').click();
    await expect(u.templatePicker).toBeVisible();
    await expect(u.templateOption('templates/Sailor.md')).toBeVisible();
    await expect(u.templateOption('templates/character.md')).toBeVisible();
    await expect(page.locator('[data-testid="template-option"][data-template-id="templates/Night scene.md"]')).toHaveCount(0);
    while ((await u.templateOption('templates/Sailor.md').getAttribute('aria-selected')) !== 'true') await page.keyboard.press('ArrowDown');
    const mark = await ipcMark(page);
    await page.keyboard.press('Enter');
    const made = await waitForIpc(page, 'codex_create', { since: mark });
    expect(made.args).toMatchObject({ kind: 'character', template: 'templates/Sailor.md' });
    const id = (made.result as { id: string }).id;
    expect((await mock.codex(page)).find((e) => e.id === id)?.meta).toMatchObject({ occupation: 'Ferry mechanic' });
    expect(await callsSince(page, 'node_create', mark)).toEqual([]);
  });

  test('the binder row menu offers "New scene from template…" on folders, not on scenes', async ({ page }) => {
    const u = await openSample(page);
    await openRowMenu(page, FOLDER);
    await expect(u.menuNewFromTemplate).toBeVisible();
    await page.keyboard.press('Escape');
    await openRowMenu(page, 'Cap Pos');
    await expect(u.menuNewFromTemplate).toHaveCount(0);
  });
});
