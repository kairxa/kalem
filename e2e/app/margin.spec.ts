import type { Page } from '@playwright/test';

import { expect, test } from '../fixtures';
import { axe } from '../helpers/axe';
import { appCalls, diffLines, diskFile, ipcMark, mock, waitForIpc } from '../helpers/ipc';
import { cmSelection, openDetails, openSample, openScene, ui } from '../helpers/ui';

const FILE = '/Platform at Dusk.md';

async function inspect(page: Page, title = 'Platform at Dusk') {
  await openSample(page);
  const u = await openScene(page, title);
  await expect(u.inspector).toBeVisible();
  return u;
}

test.describe('Details is folded by default (P1 #6)', () => {
  test('the synopsis and a quiet toggle show; keywords and fields are not in the DOM', async ({ page }) => {
    const u = await inspect(page);
    await expect(u.inspectorSynopsis).toBeVisible();
    await expect(u.detailsToggle).toBeVisible();
    await expect(u.detailsToggle).toHaveAttribute('aria-expanded', 'false');
    const controls = await u.detailsToggle.getAttribute('aria-controls');
    expect(controls).toBeTruthy();
    await expect(u.details).toHaveCount(0);
    await expect(page.getByTestId('inspector-field')).toHaveCount(0);
    await expect(u.keywordInput).toHaveCount(0);
    await expect(u.keywordChips).toHaveCount(0);
    expect((await mock.store(page)).detailsOpen).toBeUndefined();
  });

  test('click, Enter and Space unfold it with the M2 form; it folds again', async ({ page }) => {
    const u = await inspect(page);
    await u.detailsToggle.click();
    await expect(u.detailsToggle).toHaveAttribute('aria-expanded', 'true');
    await expect(u.details).toBeVisible();
    await expect(u.details).toHaveAttribute('id', (await u.detailsToggle.getAttribute('aria-controls'))!);
    await expect(page.getByTestId('inspector-field')).toHaveCount(7);
    await page.getByTestId('inspector-advanced-toggle').click();
    await expect(page.getByTestId('inspector-field')).toHaveCount(8);
    await expect(u.keywordChips).toHaveText(['night', 'rain']);
    await expect(u.fieldInput('pov')).toHaveValue('Mara');
    await u.detailsToggle.click();
    await expect(u.details).toHaveCount(0);
    for (const key of ['Enter', ' ']) {
      await u.detailsToggle.focus();
      await page.keyboard.press(key);
      await expect(u.details).toBeVisible();
      await expect(u.detailsToggle).toBeFocused();
      await page.keyboard.press(key);
      await expect(u.details).toHaveCount(0);
    }
  });

  test('detailsOpen persists across scene switches and a reload, with no project write', async ({ page }) => {
    const u = await inspect(page);
    const mark = await ipcMark(page);
    await u.detailsToggle.click();
    await expect.poll(async () => (await mock.store(page)).detailsOpen).toBe(true);
    await openScene(page, 'Cap Pos');
    await expect(u.details).toBeVisible();
    await expect(u.detailsToggle).toHaveAttribute('aria-expanded', 'true');
    await page.reload();
    await u.recent('Kapal Lentera').click();
    await openScene(page, 'Platform at Dusk');
    await expect(u.details).toBeVisible();
    await u.detailsToggle.click();
    await expect.poll(async () => (await mock.store(page)).detailsOpen).toBe(false);
    await openScene(page, 'Cap Pos');
    await expect(u.details).toHaveCount(0);
    expect((await appCalls(page, mark)).filter((c) => /doc_set_meta|doc_write|targets_set|fields_set/.test(c.cmd))).toEqual([]);
  });

  test('the margin stays hidden in focus mode', async ({ page }) => {
    const u = await inspect(page);
    await openDetails(page);
    await page.keyboard.press('Control+Period');
    await expect(u.app).toHaveAttribute('data-focus', 'true');
    await expect(u.inspector).toBeHidden();
    await expect(u.detailsToggle).toBeHidden();
    await page.keyboard.press('Escape');
    await expect(u.details).toBeVisible();
  });
});

test.describe('folding Details keeps unsaved drafts (P1 #6)', () => {
  for (const latency of [0, 600]) {
    test(`a failed save, folded ${latency ? 'before' : 'after'} the failure arrives: the text comes back and the next blur saves it`, async ({ page, guard }) => {
      guard.allow(/injected io/);
      const u = await inspect(page);
      await openDetails(page);
      const field = u.fieldInput('location');
      await field.click();
      await expect(field).toBeFocused();
      await page.keyboard.press('ControlOrMeta+a');
      await page.keyboard.type('Pelabuhan Lama');
      await mock.latency(page, latency);
      await mock.failNext(page, 'doc_set_meta', 'io', 'injected io');
      const mark = await ipcMark(page);
      await u.detailsToggle.click();
      await expect(u.details).toHaveCount(0);
      await waitForIpc(page, 'doc_set_meta', { since: mark, allowError: true });
      await expect(u.toasts.filter({ hasText: 'injected io' })).toBeVisible();
      expect(await diskFile(page, FILE)).not.toContain('Pelabuhan Lama');
      await mock.latency(page, 0);
      await u.detailsToggle.click();
      await expect(field).toHaveValue('Pelabuhan Lama');
      const again = await ipcMark(page);
      await field.focus();
      await u.fieldInput('pov').focus();
      const call = await waitForIpc(page, 'doc_set_meta', { since: again });
      expect((call.args as { patch: unknown }).patch).toEqual({ meta: { location: 'Pelabuhan Lama' } });
      await expect.poll(async () => diskFile(page, FILE)).toContain('Pelabuhan Lama');
    });
  }

  test('a keyword whose save failed and a date that does not parse come back unfolded', async ({ page, guard }) => {
    guard.allow(/injected io/);
    const u = await inspect(page);
    await openDetails(page);
    const date = u.fieldInput('revised_on');
    await date.click();
    await page.keyboard.press('ControlOrMeta+a');
    await page.keyboard.type('31/02/2026');
    await u.keywordInput.click();
    await expect(date).toHaveAttribute('aria-invalid', 'true');
    await page.keyboard.type('harbour');
    await mock.failNext(page, 'doc_set_meta', 'io', 'injected io');
    const mark = await ipcMark(page);
    await u.detailsToggle.click();
    await waitForIpc(page, 'doc_set_meta', { since: mark, allowError: true });
    await expect(u.details).toHaveCount(0);
    await u.detailsToggle.click();
    await expect(u.keywordInput).toHaveValue('harbour');
    await expect(u.keywordChips).toHaveText(['night', 'rain']);
    await expect(date).toHaveValue('31/02/2026');
    await expect(date).toHaveAttribute('aria-invalid', 'true');
    expect(await diskFile(page, FILE)).toContain('revised_on: "2026-10-20"');
  });
});

test.describe('the colophon opens Details (P1 #7)', () => {
  const FOCUS: [key: string, target: (u: ReturnType<typeof ui>) => ReturnType<ReturnType<typeof ui>['fieldInput']>][] = [
    ['pov', (u) => u.fieldInput('pov')],
    ['story_date', (u) => u.fieldInput('story_date')],
    ['location', (u) => u.fieldInput('location')],
    ['keywords', (u) => u.keywordInput],
  ];

  for (const [key, target] of FOCUS) {
    test(`clicking the colophon's ${key} unfolds Details and focuses its field`, async ({ page }) => {
      const u = await inspect(page);
      await expect(u.details).toHaveCount(0);
      await u.colophonItem(key).click();
      await expect(u.details).toBeVisible();
      await expect(target(u)).toBeFocused();
    });
  }

  test('a value typed there key by key saves as in M2: one doc_set_meta, one changed line', async ({ page }) => {
    const u = await inspect(page);
    await u.colophonItem('location').click();
    await expect(u.fieldInput('location')).toBeFocused();
    const before = (await diskFile(page, FILE))!;
    const mark = await ipcMark(page);
    await page.keyboard.press('ControlOrMeta+a');
    await page.keyboard.type('Pelabuhan Shiomi', { delay: 10 });
    await page.keyboard.press('Enter');
    const call = await waitForIpc(page, 'doc_set_meta', { since: mark });
    expect((call.args as { patch: unknown }).patch).toEqual({ meta: { location: 'Pelabuhan Shiomi' } });
    await expect.poll(() => diskFile(page, FILE)).not.toBe(before);
    const d = diffLines(before, (await diskFile(page, FILE))!);
    expect(d.removed).toHaveLength(1);
    expect(d.removed[0]).toMatch(/^ {2}location: "?Shiomi Harbour"?$/);
    expect(d.added).toHaveLength(1);
    expect(d.added[0]).toMatch(/^ {2}location: "?Pelabuhan Shiomi"?$/);
    expect((await appCalls(page, mark)).filter((c) => c.cmd === 'doc_set_meta')).toHaveLength(1);
    await expect(u.colophonItem('location')).toContainText('Pelabuhan Shiomi');
  });

  test('Enter on colophon-edit ("Edit details") unfolds Details at the first item\'s field', async ({ page }) => {
    const u = await inspect(page);
    await expect(u.colophonEdit).toHaveAccessibleName('Edit details');
    await u.colophonEdit.focus();
    await page.keyboard.press('Enter');
    await expect(u.details).toBeVisible();
    await expect(u.fieldInput('pov')).toBeFocused();
  });

  test.describe('below 1,181 px', () => {
    test.use({ viewport: { width: 1180, height: 820 } });
    test('the colophon is plain text and not focusable', async ({ page }) => {
      await openSample(page);
      const u = await openScene(page, 'Platform at Dusk');
      await expect(u.inspector).toBeHidden();
      await expect(u.colophon).toBeVisible();
      await expect(u.colophonEdit).toHaveCount(0);
      expect(await u.colophon.evaluate((el) => !!el.closest('[tabindex], button, [role="button"]'))).toBe(false);
      await u.colophonItem('pov').click();
      await expect(u.details).toHaveCount(0);
    });
  });

  for (const open of [false, true]) {
    test(`rename regression (084f94c): the title box keeps focus with Details ${open ? 'open' : 'folded'}`, async ({ page }) => {
      const u = await inspect(page, 'Cap Pos');
      if (open) await openDetails(page);
      await page.evaluate(() => window.__kalemMock!.latency(80));
      await u.sceneTitle.click();
      const input = page.getByTestId('scene-title-input');
      await page.waitForTimeout(300);
      await expect(input).toBeFocused();
      await page.keyboard.press('ControlOrMeta+a');
      await page.keyboard.type('Perangko Laut', { delay: 15 });
      await expect(input).toBeFocused();
      await page.keyboard.press('Enter');
      await expect(u.sceneTitle).toHaveText('Perangko Laut');
      await expect(u.node('Perangko Laut')).toHaveAttribute('data-path', /\/Perangko Laut\.md$/);
      expect(await diskFile(page, '/Perangko Laut.md')).toContain('title: "Perangko Laut"');
      await expect(u.details).toHaveCount(open ? 1 : 0);
    });
  }
});

test.describe('the empty desk is centred on write-view (P1 #8)', () => {
  for (const [width, height] of [
    [1280, 820],
    [1000, 700],
  ] as const) {
    for (const locale of ['en', 'id'] as const) {
      test.describe(`${width}×${height} ${locale}`, () => {
        test.use({ viewport: { width, height }, mockConfig: { settings: { locale } } });
        test('editor-empty sits in the middle with Contents open and folded', async ({ page }) => {
          const u = await openSample(page);
          await expect(u.editorEmpty).toBeVisible();
          const still = () => page.waitForFunction(() => document.getAnimations().every((a) => a.playState !== 'running'));
          await still();
          for (const contents of ['open', 'folded']) {
            if (contents === 'folded') {
              await page.keyboard.press('Control+Backslash');
              await expect(u.contentsToggle).toHaveAttribute('aria-expanded', 'false');
              await still();
            }
            await expect(async () => {
              const w = (await u.write.boundingBox())!;
              const e = (await u.editorEmpty.boundingBox())!;
              const dx = e.x + e.width / 2 - (w.x + w.width / 2);
              const fy = (e.y + e.height / 2 - w.y) / w.height;
              expect(Math.abs(dx), `${contents}: horizontal offset ${dx.toFixed(1)} px`).toBeLessThanOrEqual(4);
              expect(fy, `${contents}: vertical ${(fy * 100).toFixed(0)} %`).toBeGreaterThanOrEqual(0.4);
              expect(fy).toBeLessThanOrEqual(0.6);
            }).toPass({ timeout: 3_000 });
          }
        });
      });
    }
  }
});

test.describe('a11y (P1 #20)', () => {
  for (const theme of ['dark', 'light'] as const) {
    test.describe(theme, () => {
      test.use({ colorScheme: theme });
      test('the margin has no axe violations, folded and unfolded', async ({ page }) => {
        const u = await inspect(page);
        expect(await axe(page, '[data-testid="margin"]')).toEqual([]);
        await openDetails(page);
        await page.waitForTimeout(400);
        expect(await axe(page, '[data-testid="margin"]')).toEqual([]);
        expect(await axe(page, '[data-testid="colophon-edit"]')).toEqual([]);
        await expect(u.details).toBeVisible();
      });
    });
  }

  test('Tab reaches the colophon button and the Details toggle', async ({ page }) => {
    const u = await inspect(page);
    await page.getByTestId('settings-open').focus();
    const reached = new Set<string>();
    for (let i = 0; i < 60 && reached.size < 2; i++) {
      await page.keyboard.press('Tab');
      if (await u.colophonEdit.evaluate((el) => el === document.activeElement)) reached.add('colophon');
      if (await u.detailsToggle.evaluate((el) => el === document.activeElement)) reached.add('details');
    }
    expect([...reached].sort()).toEqual(['colophon', 'details']);
  });
});

test.describe('notes stay by their lines (alpha.2 U14)', () => {
  test('Details shows the fields with a value; "Add a field" lists the rest; one chosen shows, focused', async ({ page }) => {
    await openSample(page);
    await mock.externalMetaEdit(page, (await mock.findId(page, 'Platform at Dusk'))!, { meta: { location: null, story_date: null } });
    const u = await inspect(page);
    await openDetails(page, { every: false });
    const shown = await page.getByTestId('inspector-field').evaluateAll((els) => els.map((e) => e.getAttribute('data-key')));
    const add = page.getByTestId('inspector-add-field');
    await expect(add).toHaveText('Add a field');
    await add.click();
    await expect(add).toHaveAttribute('aria-expanded', 'true');
    const choices = page.getByTestId('inspector-add-field-choice');
    const hidden = await choices.evaluateAll((els) => els.map((e) => e.getAttribute('data-key')));
    expect(hidden.length).toBeGreaterThan(0);
    expect(hidden.some((k) => shown.includes(k))).toBe(false);
    await choices.first().click();
    await expect(u.fieldInput(hidden[0]!)).toBeFocused();
    expect(await axe(page, '[data-testid="margin-details"]')).toEqual([]);
    expect((await appCalls(page)).filter((c) => c.cmd === 'doc_set_meta')).toEqual([]);
  });

  test.describe('seed plot (a Context stack)', () => {
    test.use({ mockConfig: { seed: 'plot', settings: { hintsSeen: ['bubble'] } } });

    test('the first keystroke in the prose folds Details and Context (saved on this device)', async ({ page }) => {
      const u = await inspect(page, 'Lanterns on the Water');
      const context = page.getByTestId('context-stack-toggle');
      await context.click();
      await expect(context).toHaveAttribute('aria-expanded', 'true');
      await openDetails(page, { every: false });
      await u.editor.click();
      await page.keyboard.press('End');
      await page.keyboard.type('x');
      await expect(u.detailsToggle).toHaveAttribute('aria-expanded', 'false');
      await expect(context).toHaveAttribute('aria-expanded', 'false');
      await expect(u.details).toHaveCount(0);
      await expect.poll(async () => (await mock.store(page)).detailsOpen).toBe(false);
      await expect.poll(async () => (await mock.store(page)).contextOpen).toBe(false);
      await context.click();
      await openDetails(page, { every: false });
      await u.editor.focus();
      const before = await cmSelection(page);
      await page.keyboard.press('ArrowLeft');
      await expect.poll(async () => (await cmSelection(page)).from).toBe(before.from - 1);
      await expect(u.detailsToggle).toHaveAttribute('aria-expanded', 'true');
      await expect(context).toHaveAttribute('aria-expanded', 'true');
    });
  });
});
