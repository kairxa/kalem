import type { Page } from '@playwright/test';

import type { Locale } from '../../src/lib/i18n/locales';
import { expect, test } from '../fixtures';
import { axe } from '../helpers/axe';
import { t } from '../helpers/i18n';
import { IMPORT, MOCK_MD_SOURCE, MOCK_SCRIV_SOURCE, assertOutline, outlineNodes } from '../helpers/importOutline';
import { ipcCalls, ipcMark, mock, waitForIpc } from '../helpers/ipc';
import { gotoWelcome } from '../helpers/ui';

test.use({ mockConfig: { seed: 'empty' } });

const PARENT = '/mock/projects';
const N = outlineNodes(IMPORT.scrivener);
const dialogOpens = (page: Page) => ipcCalls(page, 'plugin:dialog|open');
const dialogOptions = (e: { args?: unknown }) => ((e.args as { options?: Record<string, unknown> }).options ?? (e.args as Record<string, unknown>)) as { directory?: boolean };

function rowText(lang: Locale, i: { kind: string; item: string; detail: string | null }): string {
  if (i.kind === 'unsupported' && /^(custom_metadata|project_targets|collections|snapshots|bookmarks)$/.test(i.item)) return t(lang, `import.feature.${i.item}`);
  return i.detail ? `${i.item} ${i.detail}` : i.item;
}

async function chosen(page: Page, source = MOCK_SCRIV_SOURCE, kind: 'scrivener' | 'markdown' = 'scrivener') {
  const u = await gotoWelcome(page);
  await u.import.open.click();
  await expect(u.import.sheet).toBeVisible();
  if (kind === 'markdown') await u.import.kindRadio('markdown').check();
  await mock.dialog(page, source);
  await u.import.choose.click();
  await expect(u.import.sourcePath).toHaveText(source);
  return u;
}

async function running(page: Page) {
  const u = await chosen(page);
  await mock.dialog(page, PARENT);
  await mock.holdImport(page, 1);
  await u.import.run.click();
  await expect(u.import.progress).toBeVisible();
  await expect(u.import.progress).toContainText(`Reading 1 of ${N}`);
  return u;
}

test.describe('the sheet (#22)', () => {
  test('Welcome offers Import… and opens a dialog with focus inside; Escape closes it and returns the focus', async ({ page }) => {
    const u = await gotoWelcome(page);
    await expect(u.import.open).toHaveText('Import…');
    await u.import.open.click();
    await expect(u.import.sheet).toBeVisible();
    await expect(u.import.sheet).toHaveAttribute('role', 'dialog');
    expect(await u.import.sheet.evaluate((el) => el.contains(document.activeElement))).toBe(true);
    for (let i = 0; i < 12; i++) {
      await page.keyboard.press('Tab');
      expect(await u.import.sheet.evaluate((el) => el.contains(document.activeElement)), `Tab #${i + 1} left the sheet`).toBe(true);
    }
    await page.keyboard.press('Escape');
    await expect(u.import.sheet).toBeHidden();
    await expect(u.import.open).toBeFocused();
    await u.import.open.click();
    await u.import.close.click();
    await expect(u.import.sheet).toBeHidden();
    await expect(u.import.open).toBeFocused();
  });

  test('offers Scrivener (checked) and Markdown; Run waits for a source and a title', async ({ page }) => {
    const u = await gotoWelcome(page);
    await u.import.open.click();
    const radios = u.import.kind.locator('input[type="radio"]');
    await expect(radios).toHaveCount(3);
    expect(await radios.evaluateAll((els) => els.map((e) => (e as HTMLInputElement).value))).toEqual(['scrivener', 'markdown', 'docx']);
    await expect(u.import.kindRadio('scrivener')).toBeChecked();
    await expect(u.import.kindRadio('markdown')).not.toBeChecked();
    await expect(u.import.kindRadio('docx')).not.toBeChecked();
    await expect(u.import.run).toBeDisabled();
  });

  test('Choose… asks for a folder, shows its path and prefills the title with the folder name', async ({ page }) => {
    const u = await gotoWelcome(page);
    await u.import.open.click();
    await mock.dialog(page, MOCK_SCRIV_SOURCE);
    await u.import.choose.click();
    const opens = await dialogOpens(page);
    expect(opens).toHaveLength(1);
    expect(dialogOptions(opens[0]).directory).toBe(true);
    await expect(u.import.sourcePath).toHaveText(MOCK_SCRIV_SOURCE);
    await expect(u.import.title).toHaveValue('Bintang');
    await expect(u.import.run).toBeEnabled();
  });

  test('a blank title disables Run; typing one enables it again', async ({ page }) => {
    const u = await chosen(page);
    await u.import.title.focus();
    await page.keyboard.press('Control+a');
    await page.keyboard.press('Backspace');
    await expect(u.import.title).toHaveValue('');
    await expect(u.import.run).toBeDisabled();
    await expect(u.import.title).toBeFocused();
    await page.keyboard.type('Bintang', { delay: 15 });
    await expect(u.import.title).toHaveValue('Bintang');
    await expect(u.import.run).toBeEnabled();
  });

  test('Run asks for the parent folder, then imports into <parent>/<title> in the UI language', async ({ page }) => {
    const u = await chosen(page);
    await mock.dialog(page, PARENT);
    const mark = await ipcMark(page);
    await u.import.run.click();
    await waitForIpc(page, 'import_project', { since: mark });
    const opens = await dialogOpens(page);
    expect(opens).toHaveLength(2);
    expect(dialogOptions(opens[1]).directory).toBe(true);
    const calls = await ipcCalls(page, 'import_project');
    expect(calls).toHaveLength(1);
    expect(calls[0].args).toEqual({ kind: 'scrivener', source: '[redacted]', dest: '[redacted]', lang: 'en' });
  });

  test('while it runs: progress follows its own job only, the sheet is locked, Escape does nothing; released it shows the report', async ({ page }) => {
    const u = await running(page);
    await expect(u.import.progress).toHaveAttribute('role', 'progressbar');
    await expect(u.import.progress).toHaveAttribute('aria-valuemax', String(N));
    await expect(u.import.run).toBeDisabled();
    await expect(u.import.close).toBeDisabled();
    await page.keyboard.press('Escape');
    await expect(u.import.sheet).toBeVisible();
    await mock.emit(page, 'kalem://import-progress', { job: 999, stage: 'reading', done: 3, total: 99 });
    await page.waitForTimeout(150);
    await expect(u.import.progress).toHaveAttribute('aria-valuemax', String(N));
    await expect(u.import.progress).toContainText(`Reading 1 of ${N}`);
    await mock.releaseImport(page);
    await expect(u.import.report).toBeVisible();
    await expect(u.import.progress).toBeHidden();
  });

  test('the report: counts, one line per issue kind of import.json, the new project behind it, Done leaves the focus on the desk', async ({ page }) => {
    const u = await running(page);
    await mock.releaseImport(page);
    await expect(u.import.report).toBeVisible();
    await expect(u.import.counts).toHaveText('7 scenes · 5 folders · 1 image · 1 in the trash');
    await expect(u.import.issues.first()).toBeVisible();
    const kinds = await u.import.issues.evaluateAll((els) => [...new Set(els.map((e) => e.getAttribute('data-kind')))].sort());
    expect(kinds).toEqual([...IMPORT.scrivener.report.issue_kinds].sort());
    const rows = await u.import.issues.evaluateAll((els) => els.map((e) => ({ kind: e.getAttribute('data-kind'), text: e.textContent!.replace(/\s+/g, ' ').trim() })));
    expect(rows.sort((a, b) => a.text.localeCompare(b.text))).toEqual(
      IMPORT.scrivener.report.issues
        .map((i) => ({ kind: i.kind, text: rowText('en', i) }))
        .sort((a, b) => a.text.localeCompare(b.text)),
    );
    const unsupported = u.import.issues.and(page.locator('[data-kind="unsupported"]'));
    await expect(unsupported).toContainText('Custom metadata');
    await expect(unsupported).not.toContainText('Bintang');
    const blocks = await u.import.report.evaluate((report) =>
      [...report.querySelectorAll('h4, [data-testid="import-issue"]')].map((el) =>
        el.tagName === 'H4'
          ? { heading: el.textContent!.trim(), kind: '', text: '' }
          : { heading: null, kind: el.getAttribute('data-kind')!, text: el.textContent!.replace(/\s+/g, ' ').trim() },
      ),
    );
    const grouped: { heading: string; rows: { kind: string; text: string }[] }[] = [];
    for (const b of blocks) {
      if (b.heading !== null) grouped.push({ heading: b.heading, rows: [] });
      else {
        expect(grouped.length, `${b.text} before any heading`).toBeGreaterThan(0);
        grouped.at(-1)!.rows.push(b);
      }
    }
    expect(new Set(grouped.map((g) => g.heading)).size, 'each heading once').toBe(grouped.length);
    for (const g of grouped) {
      const kinds = [...new Set(g.rows.map((r) => r.kind))];
      expect(kinds, `rows under "${g.heading}"`).toHaveLength(1);
      expect(g.heading).toBe(t('en', `import.issue.${kinds[0]}`));
      const want = IMPORT.scrivener.report.issues.filter((i) => i.kind === kinds[0]).map((i) => rowText('en', i));
      expect(g.rows.map((r) => r.text).sort()).toEqual(want.sort());
    }
    expect(grouped.map((g) => g.rows[0].kind).sort()).toEqual([...IMPORT.scrivener.report.issue_kinds].sort());
    await expect(u.node('Part One')).toBeVisible();
    assertOutline((await mock.tree(page)), IMPORT.scrivener);
    const imported = await mock.imported(page);
    expect(imported).toHaveLength(1);
    expect(imported[0].report.docs).toBe(7);
    await u.import.done.click();
    await expect(u.import.sheet).toBeHidden();
    expect(await page.evaluate(() => !!document.activeElement?.closest('[data-testid="write-view"]'))).toBe(true);
  });

  for (const how of ['Escape', 'the close button', 'the scrim'] as const) {
    test(`closing the report with ${how} is like Done: the first scene opens with the keys`, async ({ page }) => {
      const u = await running(page);
      await mock.releaseImport(page);
      await expect(u.import.report).toBeVisible();
      if (how === 'Escape') await page.keyboard.press('Escape');
      else if (how === 'the close button') await u.import.close.click();
      else await page.mouse.click(40, 300);
      await expect(u.import.sheet).toBeHidden();
      await expect.poll(() => page.evaluate(() => !!document.activeElement?.closest('[data-testid="write-view"]'))).toBe(true);
      await expect(u.editor).toBeVisible();
      expect(await page.evaluate(() => document.activeElement === document.body)).toBe(false);
    });
  }

  test('a Markdown folder: its counts', async ({ page }) => {
    const u = await chosen(page, MOCK_MD_SOURCE, 'markdown');
    await expect(u.import.title).toHaveValue('Hujan');
    await mock.dialog(page, PARENT);
    await u.import.run.click();
    await expect(u.import.report).toBeVisible();
    await expect(u.import.counts).toHaveText('5 scenes · 2 folders · 1 image');
    const calls = await ipcCalls(page, 'import_project');
    expect(calls[0].args).toEqual({ kind: 'markdown', source: '[redacted]', dest: '[redacted]', lang: 'en' });
    assertOutline(await mock.tree(page), IMPORT.markdown);
  });

  test('a failure shows an alert and leaves the sheet ready to run again', async ({ page, guard }) => {
    guard.allow(/import_project rejected/);
    guard.allow(/injected already_exists/);
    const u = await chosen(page);
    await mock.dialog(page, PARENT);
    await mock.failNext(page, 'import_project', 'already_exists');
    await u.import.run.click();
    await expect(u.import.error).toBeVisible();
    await expect(u.import.error).toHaveAttribute('role', 'alert');
    await expect(u.import.error).toHaveText(t('en', 'import.err.already_exists'));
    await expect(u.import.run).toBeEnabled();
    await expect(u.import.close).toBeEnabled();
    expect(await ipcCalls(page, 'import_project')).toHaveLength(1);
    await mock.dialog(page, PARENT);
    await u.import.run.click();
    await expect(u.import.report).toBeVisible();
  });

  test('a cancelled source dialog changes nothing; a cancelled parent dialog sends no import', async ({ page }) => {
    const u = await gotoWelcome(page);
    await u.import.open.click();
    await mock.dialog(page, null);
    await u.import.choose.click();
    await expect.poll(async () => (await dialogOpens(page)).length).toBe(1);
    await expect(u.import.sourcePath).not.toHaveText(MOCK_SCRIV_SOURCE);
    await expect(u.import.run).toBeDisabled();
    expect(await ipcCalls(page, 'import_project')).toEqual([]);
    await mock.dialog(page, MOCK_SCRIV_SOURCE);
    await u.import.choose.click();
    await expect(u.import.sourcePath).toHaveText(MOCK_SCRIV_SOURCE);
    await mock.dialog(page, null);
    await u.import.run.click();
    await expect.poll(async () => (await dialogOpens(page)).length).toBe(3);
    await page.waitForTimeout(300);
    expect(await ipcCalls(page, 'import_project')).toEqual([]);
    await expect(u.import.run).toBeEnabled();
    await expect(u.import.progress).toBeHidden();
  });
});

test.describe('Indonesian (#27)', () => {
  test.use({ mockConfig: { seed: 'empty', settings: { locale: 'id' } } });

  test('the button, the sheet and the report are in Indonesian and the import is asked for in "id"', async ({ page }) => {
    const u = await gotoWelcome(page);
    await expect(u.import.open).toHaveText('Impor…');
    await u.import.open.click();
    await expect(u.import.sheet).toContainText(t('id', 'import.title'));
    await expect(u.import.sheet).toContainText(t('id', 'import.kind.scrivener'));
    await mock.dialog(page, MOCK_SCRIV_SOURCE);
    await u.import.choose.click();
    await mock.dialog(page, PARENT);
    await mock.holdImport(page, 1);
    await u.import.run.click();
    await expect(u.import.progress).toContainText(t('id', 'import.reading', { done: 1, total: N }));
    await mock.releaseImport(page);
    await expect(u.import.report).toBeVisible();
    await expect(u.import.report).toContainText(t('id', 'import.reportTitle', { title: 'Bintang' }));
    await expect(u.import.counts).toContainText(t('id', 'import.count.trashed', { n: 1 }));
    for (const kind of IMPORT.scrivener.report.issue_kinds) {
      await expect(u.import.issues.and(page.locator(`[data-kind="${kind}"]`)).first(), kind).toBeVisible();
      await expect(u.import.report.getByRole('heading', { name: t('id', `import.issue.${kind}`) }), `the group heading of ${kind}`).toBeVisible();
    }
    const unsupportedId = u.import.issues.and(page.locator('[data-kind="unsupported"]'));
    await expect(unsupportedId).toContainText('Metadata khusus');
    await expect(unsupportedId).not.toContainText('Bintang');
    expect((await ipcCalls(page, 'import_project'))[0].args).toMatchObject({ lang: 'id' });
    expect((await mock.disk(page))['.kalem/import-report.md']).toContain('Laporan impor');
  });
});

for (const scheme of ['dark', 'light'] as const) {
  test.describe(`axe, ${scheme} (#28)`, () => {
    test.use({ colorScheme: scheme });

    test('Welcome with the Import button, and the sheet empty, chosen, running, with a report and with an error', async ({ page, guard }) => {
      guard.allow(/import_project rejected/);
      guard.allow(/injected invalid/);
      const u = await gotoWelcome(page);
      expect(await axe(page), 'welcome').toEqual([]);
      await u.import.open.click();
      await expect(u.import.sheet).toBeVisible();
      expect(await axe(page), 'empty').toEqual([]);
      await mock.dialog(page, MOCK_SCRIV_SOURCE);
      await u.import.choose.click();
      await expect(u.import.sourcePath).toHaveText(MOCK_SCRIV_SOURCE);
      expect(await axe(page), 'chosen').toEqual([]);
      await mock.dialog(page, PARENT);
      await mock.failNext(page, 'import_project', 'invalid');
      await u.import.run.click();
      await expect(u.import.error).toBeVisible();
      expect(await axe(page), 'error').toEqual([]);
      await mock.dialog(page, PARENT);
      await mock.holdImport(page, 1);
      await u.import.run.click();
      await expect(u.import.progress).toBeVisible();
      expect(await axe(page), 'running').toEqual([]);
      await mock.releaseImport(page);
      await expect(u.import.report).toBeVisible();
      expect(await axe(page), 'report').toEqual([]);
    });
  });
}
