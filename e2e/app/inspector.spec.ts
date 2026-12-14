import type { Page } from '@playwright/test';

import { expect, test } from '../fixtures';
import { appCalls, diffLines, diskFile, ipcMark, mock, waitForIpc } from '../helpers/ipc';
import { optionsOf, pickOption } from '../helpers/select';
import { t } from '../helpers/i18n';
import { builtinTemplate } from '../helpers/plot';
import { openSample, openScene, showField, ui } from '../helpers/ui';

const FILE = '/Platform at Dusk.md';

test.use({ mockConfig: { settings: { detailsOpen: true } } });

async function inspect(page: Page, title = 'Platform at Dusk') {
  await openSample(page);
  const u = await openScene(page, title);
  await expect(u.inspector).toBeVisible();
  return { u, id: (await mock.findId(page, title))! };
}

async function patches(page: Page, since: number) {
  return (await appCalls(page, since)).filter((c) => c.cmd === 'doc_set_meta').map((c) => (c.args as { patch: unknown }).patch);
}

async function commit(page: Page, act: () => Promise<unknown>, file = FILE) {
  const before = (await diskFile(page, file))!;
  const mark = await ipcMark(page);
  await act();
  const call = await waitForIpc(page, 'doc_set_meta', { since: mark });
  await expect.poll(async () => (await diskFile(page, file)) !== before).toBe(true);
  const after = (await diskFile(page, file))!;
  expect(after.split('\n---\n')[1], 'the body never changes').toBe(before.split('\n---\n')[1]);
  return { patch: (call.args as { patch: unknown }).patch, diff: diffLines(before, after), mark };
}

test.describe('the Inspector shows the open scene (DoD 5)', () => {
  test('synopsis, keywords and one control per field, typed', async ({ page }) => {
    const { u } = await inspect(page);
    await expect(u.inspectorSynopsis).toHaveValue('Mara waits for the last ferry. Kai never shows.');
    await expect(u.keywordChips).toHaveText(['night', 'rain']);
    const primary = await page
      .getByTestId('inspector-field')
      .evaluateAll((els) => els.map((e) => `${e.getAttribute('data-key')}:${e.getAttribute('data-type')}`));
    expect(primary).toEqual([
      'pov:codex-ref', 'story_date:text', 'location:text', 'plotlines:plotlines',
      'mood:choice', 'tension:number', 'revised_on:date',
    ]);
    await page.getByTestId('inspector-advanced-toggle').click();
    const types = await page
      .getByTestId('inspector-field')
      .evaluateAll((els) => els.map((e) => `${e.getAttribute('data-key')}:${e.getAttribute('data-type')}`));
    expect(types).toEqual([
      'pov:codex-ref', 'story_date:text', 'location:text', 'plotlines:plotlines',
      'mood:choice', 'tension:number', 'revised_on:date', 'story_sort:sort-key',
    ]);
    await expect(u.fieldInput('pov')).toHaveValue('Mara');
    await expect(u.fieldInput('story_date')).toHaveValue('14 Aug 1989, dusk');
    await expect(u.fieldInput('story_sort')).toHaveValue('1989-08-14T18');
    await expect(u.fieldInput('location')).toHaveValue('Shiomi Harbour');
    await expect(u.fieldInput('mood')).toHaveAttribute('data-value', 'Sendu');
    await expect(u.fieldInput('tension')).toHaveValue('3');
    await expect(u.fieldInput('revised_on')).toHaveValue('20 Oct 2026');
    await expect(u.fieldInput('revised_on')).toHaveAttribute('data-date-iso', '2026-10-20');
    await expect(u.fieldInput('revised_on')).toHaveAttribute('type', 'text');
    await expect(u.plotline('main')).toHaveAttribute('aria-pressed', 'true');
    await expect(u.plotline('kai-letters')).toHaveAttribute('aria-pressed', 'false');
    const list = await u.fieldInput('pov').getAttribute('list');
    expect(await page.locator(`datalist#${list} option`).evaluateAll((os) => os.map((o) => (o as HTMLOptionElement).value))).toEqual(['Kai', 'Mara']);
    await expect(u.inspectorExtra).toHaveCount(0);
  });

  test('the colophon under the title: POV · When · Where · Keywords', async ({ page }) => {
    const { u, id } = await inspect(page);
    await expect(u.colophon).toBeVisible();
    await expect(u.colophonItem('pov')).toContainText('Mara');
    await expect(u.colophonItem('story_date')).toContainText('14 Aug 1989, dusk');
    await expect(u.colophonItem('location')).toContainText('Shiomi Harbour');
    await expect(u.colophonItem('keywords')).toContainText('night');
    await mock.externalMetaEdit(page, id, { meta: { story_date: null, location: null } });
    await expect(u.colophonItem('story_date')).toHaveCount(0);
    await expect(u.colophonItem('location')).toHaveCount(0);
    await expect(u.colophonItem('pov')).toBeVisible();
  });

  test('meta keys with no definition show as read-only rows', async ({ page }) => {
    const { u, id } = await inspect(page);
    await mock.externalMetaEdit(page, id, { meta: { weather: 'hujan' } });
    await expect(u.inspectorExtra).toHaveCount(1);
    await expect(u.inspectorExtra).toContainText('weather');
    await expect(u.inspectorExtra).toContainText('hujan');
    await expect(u.inspectorExtra.locator('input, select, textarea')).toHaveCount(0);
  });

  test('hidden in focus mode', async ({ page }) => {
    const { u } = await inspect(page);
    await page.keyboard.press('Control+Period');
    await expect(u.app).toHaveAttribute('data-focus', 'true');
    await expect(u.inspector).toBeHidden();
    await page.keyboard.press('Escape');
    await expect(u.inspector).toBeVisible();
  });
});

test.describe('each commit is one doc_set_meta with one key and one changed line (DoD 4, 5)', () => {
  test('synopsis: saved on blur and Ctrl+Enter, Esc reverts', async ({ page }) => {
    const { u } = await inspect(page);
    let r = await commit(page, async () => {
      await u.inspectorSynopsis.fill('Mara waits. The ferry is late.');
      await u.keywordInput.focus();
    });
    expect(r.patch).toEqual({ synopsis: 'Mara waits. The ferry is late.' });
    expect(r.diff).toEqual({
      removed: ['synopsis: "Mara waits for the last ferry. Kai never shows."'],
      added: ['synopsis: "Mara waits. The ferry is late."'],
    });
    r = await commit(page, async () => {
      await u.inspectorSynopsis.fill('Mara waits at dusk.');
      await u.inspectorSynopsis.press('Control+Enter');
    });
    expect(r.patch).toEqual({ synopsis: 'Mara waits at dusk.' });
    const mark = await ipcMark(page);
    await u.inspectorSynopsis.fill('Never mind.');
    await u.inspectorSynopsis.press('Escape');
    await expect(u.inspectorSynopsis).toHaveValue('Mara waits at dusk.');
    await u.keywordInput.focus();
    expect(await patches(page, mark)).toEqual([]);
  });

  test('keywords: Enter and comma add, duplicates drop, Backspace and × remove', async ({ page }) => {
    const { u } = await inspect(page);
    let r = await commit(page, async () => {
      await u.keywordInput.fill('ferry');
      await u.keywordInput.press('Enter');
    });
    expect(r.patch).toEqual({ keywords: ['night', 'rain', 'ferry'] });
    expect(r.diff).toEqual({ removed: ['keywords: [night, rain]'], added: ['keywords: [night, rain, ferry]'] });
    r = await commit(page, () => u.keywordInput.pressSequentially('  peron ,'));
    expect(r.patch).toEqual({ keywords: ['night', 'rain', 'ferry', 'peron'] });
    const mark = await ipcMark(page);
    await u.keywordInput.fill('RAIN');
    await u.keywordInput.press('Enter');
    await page.waitForTimeout(200);
    expect(await patches(page, mark)).toEqual([]);
    await expect(u.keywordChips).toHaveText(['night', 'rain', 'ferry', 'peron']);
    r = await commit(page, () => u.keywordInput.press('Backspace'));
    expect(r.patch).toEqual({ keywords: ['night', 'rain', 'ferry'] });
    r = await commit(page, () => page.getByRole('button', { name: 'Remove keyword night' }).click());
    expect(r.patch).toEqual({ keywords: ['rain', 'ferry'] });
    await expect(u.keywordChips).toHaveText(['rain', 'ferry']);
  });

  test('text and codex-ref fields: Enter commits that meta key; clearing sends null', async ({ page }) => {
    const { u } = await inspect(page);
    let r = await commit(page, async () => {
      await u.fieldInput('pov').fill('Kai');
      await u.fieldInput('pov').press('Enter');
    });
    expect(r.patch).toEqual({ meta: { pov: 'Kai' } });
    expect(r.diff).toEqual({ removed: ['  pov: "Mara"'], added: ['  pov: "Kai"'] });
    r = await commit(page, async () => {
      await u.fieldInput('location').fill('');
      await u.fieldInput('location').press('Enter');
    });
    expect(r.patch).toEqual({ meta: { location: null } });
    expect(r.diff).toEqual({ removed: ['  location: "Shiomi Harbour"'], added: [] });
    await expect(u.colophonItem('pov')).toContainText('Kai');
  });

  test('number: anything else is rejected inline; a number is stored as a number', async ({ page }) => {
    const { u } = await inspect(page);
    const mark = await ipcMark(page);
    await u.fieldInput('tension').fill('banyak');
    await u.fieldInput('tension').press('Enter');
    await expect(u.fieldInput('tension')).toHaveAttribute('aria-invalid', 'true');
    expect(await patches(page, mark)).toEqual([]);
    const r = await commit(page, async () => {
      await u.fieldInput('tension').fill('5');
      await u.fieldInput('tension').press('Enter');
    });
    expect(r.patch).toEqual({ meta: { tension: 5 } });
    expect(r.diff).toEqual({ removed: ['  tension: 3'], added: ['  tension: 5'] });
    await expect(u.fieldInput('tension')).not.toHaveAttribute('aria-invalid', 'true');
  });

  test('date: stored as YYYY-MM-DD', async ({ page }) => {
    const { u } = await inspect(page);
    const r = await commit(page, async () => {
      await u.fieldInput('revised_on').fill('2026-11-01');
      await u.fieldInput('revised_on').press('Enter');
    });
    expect(r.patch).toEqual({ meta: { revised_on: '2026-11-01' } });
    expect(r.diff).toEqual({ removed: ['  revised_on: "2026-10-20"'], added: ['  revised_on: "2026-11-01"'] });
  });

  test('choice: a Select with "—" to clear; a stored value outside the options is shown', async ({ page }) => {
    const { u, id } = await inspect(page);
    let r = await commit(page, () => pickOption(page, u.fieldInput('mood'), 'Tegang'));
    expect(r.patch).toEqual({ meta: { mood: 'Tegang' } });
    expect(r.diff).toEqual({ removed: ['  mood: "Sendu"'], added: ['  mood: "Tegang"'] });
    r = await commit(page, () => pickOption(page, u.fieldInput('mood'), ''));
    expect(r.patch).toEqual({ meta: { mood: null } });
    await mock.externalMetaEdit(page, id, { meta: { mood: 'Riang' } });
    await expect(u.fieldInput('mood')).toHaveAttribute('data-value', 'Riang');
    expect((await optionsOf(page, u.fieldInput('mood'))).map((o) => o.label)).toEqual(['—', 'Tenang', 'Tegang', 'Sendu', 'Riang']);
  });

  test('plotlines: toggle chips; unknown ids are kept and shown', async ({ page }) => {
    const { u, id } = await inspect(page);
    let r = await commit(page, () => u.plotline('kai-letters').click());
    expect(r.patch).toEqual({ meta: { plotlines: ['main', 'kai-letters'] } });
    expect(r.diff).toEqual({ removed: ['  plotlines: [main]'], added: ['  plotlines: [main, kai-letters]'] });
    await expect(u.plotline('kai-letters')).toHaveAttribute('aria-pressed', 'true');
    r = await commit(page, () => u.plotline('main').click());
    expect(r.patch).toEqual({ meta: { plotlines: ['kai-letters'] } });
    await mock.externalMetaEdit(page, id, { meta: { plotlines: ['kai-letters', 'harbour'] } });
    await expect(u.plotline('harbour')).toHaveAttribute('aria-pressed', 'true');
  });

  test('a first meta key adds meta: and its line', async ({ page }) => {
    await openSample(page);
    const u = ui(page);
    const id = (await mock.findId(page, 'Kai Returns'))!;
    await mock.externalMetaEdit(page, id, { meta: { pov: null } });
    await openScene(page, 'Kai Returns');
    await showField(page, 'location');
    const r = await commit(
      page,
      async () => {
        await u.fieldInput('location').fill('Dermaga');
        await u.fieldInput('location').press('Enter');
      },
      '/Kai Returns.md',
    );
    expect(r.patch).toEqual({ meta: { location: 'Dermaga' } });
    expect(r.diff).toEqual({ removed: [], added: ['meta:', '  location: "Dermaga"'] });
  });
});

test.describe('one paragraph, drafts and slow saves (review fixes)', () => {
  test('the synopsis is one paragraph: Enter saves, pasted line breaks become spaces', async ({ page }) => {
    const { u } = await inspect(page);
    const r = await commit(page, async () => {
      await u.inspectorSynopsis.fill('Kai leaves.\nNext morning he returns.');
      await expect(u.inspectorSynopsis).toHaveValue('Kai leaves. Next morning he returns.');
      await u.inspectorSynopsis.press('Enter');
    });
    expect(r.patch).toEqual({ synopsis: 'Kai leaves. Next morning he returns.' });
    await expect(u.inspectorSynopsis).toBeFocused();
    await expect(u.inspectorSynopsis).toHaveValue('Kai leaves. Next morning he returns.');
  });

  test('a stored multi-line synopsis is never rewritten by opening and closing an editor', async ({ page }) => {
    const { u, id } = await inspect(page);
    await mock.externalMetaEdit(page, id, { synopsis: 'Line one.\nLine two.' });
    await expect(u.inspectorSynopsis).toHaveValue('Line one. Line two.');
    const mark = await ipcMark(page);
    await u.inspectorSynopsis.focus();
    await u.keywordInput.focus();
    await page.keyboard.press('Control+2');
    await u.card('Platform at Dusk').focus();
    await page.keyboard.press('F2');
    await expect(u.cardSynopsisInput).toHaveValue('Line one. Line two.');
    await page.keyboard.press('Enter');
    await expect(u.cardSynopsisInput).toHaveCount(0);
    await u.card('Platform at Dusk').getByTestId('card-synopsis').click();
    await expect(u.cardSynopsisInput).toBeVisible();
    await u.boardTitle.click();
    await expect(u.cardSynopsisInput).toHaveCount(0);
    await page.keyboard.press('Control+3');
    await u.cell(id, 'synopsis').click();
    await page.keyboard.press('Enter');
    await expect(u.outlinerEditor.locator('textarea')).toHaveValue('Line one. Line two.');
    await page.keyboard.press('Enter');
    await expect(u.outlinerEditor).toHaveCount(0);
    await page.keyboard.press('Enter');
    await expect(u.corkboard).toHaveCount(0);
    await u.boardTitle.click();
    await expect(u.outlinerEditor).toHaveCount(0);
    await page.waitForTimeout(300);
    expect(await patches(page, mark)).toEqual([]);
    expect(await diskFile(page, FILE)).toContain('Line one.');
  });

  test('a failed save keeps the draft (not shown as saved) and the next blur retries', async ({ page, guard }) => {
    guard.allow(/injected io/);
    const { u } = await inspect(page);
    await mock.failNext(page, 'doc_set_meta', 'io', 'injected io');
    const mark = await ipcMark(page);
    await u.inspectorSynopsis.fill('Belum tersimpan.');
    await u.keywordInput.focus();
    await waitForIpc(page, 'doc_set_meta', { since: mark, allowError: true });
    await expect(u.toasts.filter({ hasText: 'injected io' })).toBeVisible();
    await expect(u.inspectorSynopsis).toHaveValue('Belum tersimpan.');
    expect(await diskFile(page, FILE)).not.toContain('Belum tersimpan.');
    const r = await commit(page, async () => {
      await u.inspectorSynopsis.focus();
      await u.keywordInput.focus();
    });
    expect(r.patch).toEqual({ synopsis: 'Belum tersimpan.' });
  });

  test('quick keyword and plotline edits on a slow disk never overwrite each other', async ({ page }) => {
    const { u } = await inspect(page);
    await mock.latency(page, 200);
    await u.keywordInput.pressSequentially('kai,ruth,');
    await page.getByRole('button', { name: 'Remove keyword night' }).click();
    await u.plotline('kai-letters').click();
    await u.plotline('main').click();
    await expect.poll(async () => (await diskFile(page, FILE))!.match(/^keywords: .*$/m)?.[0], { timeout: 5000 }).toBe('keywords: [rain, kai, ruth]');
    await expect.poll(async () => (await diskFile(page, FILE))!.match(/^ {2}plotlines: .*$/m)?.[0], { timeout: 5000 }).toBe('  plotlines: [kai-letters]');
    await expect(u.keywordChips).toHaveText(['rain', 'kai', 'ruth']);
  });

  test('a committed field shows the new value at once, never the old one while saving', async ({ page }) => {
    const { u } = await inspect(page);
    await mock.latency(page, 300);
    await u.fieldInput('pov').fill('Kai');
    await startSampling(page, '[data-testid="inspector-input"][id$="-f-pov"]');
    await u.fieldInput('location').focus();
    await page.waitForTimeout(500);
    const seen = await page.evaluate(() => (window as unknown as { __seen: string[] }).__seen);
    expect(seen.length).toBeGreaterThan(5);
    expect(new Set(seen)).toEqual(new Set(['Kai']));
    await expect.poll(async () => diskFile(page, FILE)).toContain('  pov: "Kai"');
  });

  test('a number with a thousands separator is refused inline, never stored as a decimal', async ({ page }) => {
    const { u } = await inspect(page);
    const mark = await ipcMark(page);
    for (const typed of ['12,000', '1.840']) {
      await u.fieldInput('tension').fill(typed);
      await u.fieldInput('tension').press('Enter');
      await expect(u.fieldInput('tension')).toHaveAttribute('aria-invalid', 'true');
    }
    await page.waitForTimeout(200);
    expect(await patches(page, mark)).toEqual([]);
  });
});

async function startSampling(page: Page, selector: string) {
  await page.evaluate((sel) => {
    const w = window as unknown as { __seen: string[] };
    w.__seen = [];
    const tick = () => {
      const el = document.querySelector<HTMLInputElement>(sel);
      if (el) w.__seen.push(el.value);
      if (w.__seen.length < 600) requestAnimationFrame(tick);
    };
    requestAnimationFrame(tick);
  }, selector);
}

test.describe('in-place updates and external edits (DoD 6)', () => {
  test('edits patch the tree in place: no binder_tree, the binder and the colophon update', async ({ page }) => {
    const { u } = await inspect(page);
    const mark = await ipcMark(page);
    await u.fieldInput('pov').fill('Sumi');
    await u.fieldInput('pov').press('Enter');
    await u.inspectorSynopsis.fill('Sumi menunggu.');
    await u.inspectorSynopsis.press('Control+Enter');
    await expect(u.colophonItem('pov')).toContainText('Sumi');
    await page.keyboard.press('Control+2');
    await expect(u.card('Platform at Dusk').getByTestId('card-synopsis')).toHaveText('Sumi menunggu.');
    await expect(u.card('Platform at Dusk').getByTestId('card-pov')).toHaveText('Sumi');
    expect((await appCalls(page, mark)).map((c) => c.cmd)).not.toContain('binder_tree');
  });

  test('an external frontmatter edit refreshes every field except the one being typed in', async ({ page }) => {
    const { u, id } = await inspect(page);
    await u.fieldInput('location').fill('Draf saya');
    await expect(u.fieldInput('location')).toBeFocused();
    await mock.externalMetaEdit(page, id, {
      synopsis: 'Diubah di ponsel.',
      keywords: ['ponsel'],
      meta: { pov: 'Kai', location: 'Dari ponsel', tension: 4 },
    });
    await expect(u.inspectorSynopsis).toHaveValue('Diubah di ponsel.');
    await expect(u.keywordChips).toHaveText(['ponsel']);
    await expect(u.fieldInput('pov')).toHaveValue('Kai');
    await expect(u.fieldInput('tension')).toHaveValue('4');
    await expect(u.fieldInput('location')).toHaveValue('Draf saya');
    const r = await commit(page, () => u.fieldInput('location').press('Enter'));
    expect(r.patch).toEqual({ meta: { location: 'Draf saya' } });
  });
});

test.describe('keyboard (DoD 20)', () => {
  test('Tab walks through every Inspector control', async ({ page }) => {
    const { u } = await inspect(page);
    await page.getByTestId('inspector-advanced-toggle').click();
    await u.inspectorSynopsis.focus();
    const seen: string[] = [];
    for (let i = 0; i < 24; i++) {
      const at = await page.evaluate(() => {
        const el = document.activeElement as HTMLElement | null;
        const field = el?.closest('[data-testid="inspector-field"]');
        return el?.closest('[data-testid="inspector"]')
          ? `${el.getAttribute('data-testid') ?? el.tagName.toLowerCase()}${field ? `@${field.getAttribute('data-key')}` : ''}`
          : null;
      });
      if (!at) break;
      seen.push(at);
      await page.keyboard.press('Tab');
    }
    for (const want of [
      'inspector-synopsis',
      'inspector-keyword-input',
      'inspector-input@pov',
      'inspector-input@story_date',
      'inspector-input@story_sort',
      'inspector-input@location',
      'inspector-plotline@plotlines',
      'inspector-input@mood',
      'inspector-input@tension',
      'inspector-input@revised_on',
    ]) {
      expect(seen, want).toContain(want);
    }
  });
});

test.describe('the Beat field (M7a #16)', () => {
  test.use({ mockConfig: { seed: 'plot', settings: { detailsOpen: true } } });

  const NAMES = builtinTemplate('save-the-cat').map((b) => t('en', `beat.save-the-cat.${b.id}`));

  test('Details lists the beat names in template order, plus "—"', async ({ page }) => {
    const { u } = await inspect(page, 'Toko Alat Tulis Kisaragi');
    await showField(page, 'beat');
    const keys = await page.getByTestId('inspector-field').evaluateAll((els) => els.map((e) => e.getAttribute('data-key')));
    expect(keys[keys.length - 1]).toBe('beat');
    await expect(u.field('beat')).toContainText(t('en', 'field.beat'));
    const labels = (await optionsOf(page, u.fieldInput('beat'))).map((o) => o.label);
    expect(labels.filter((l) => l !== '—')).toEqual(NAMES);
    expect(labels).toContain('—');
  });

  test('choosing Midpoint writes exactly the beat line, and "—" takes it out', async ({ page }) => {
    const { u } = await inspect(page, 'Toko Alat Tulis Kisaragi');
    await showField(page, 'beat');
    const file = '/Toko Alat Tulis Kisaragi.md';
    const set = await commit(page, () => pickOption(page, u.fieldInput('beat'), { label: t('en', 'beat.save-the-cat.midpoint') }), file);
    expect(set.diff).toEqual({ removed: [], added: ['  beat: midpoint'] });
    expect(set.patch).toEqual({ meta: { beat: 'midpoint' } });
    const clear = await commit(page, () => pickOption(page, u.fieldInput('beat'), { label: '—' }), file);
    expect(clear.diff).toEqual({ removed: ['  beat: midpoint'], added: [] });
    expect(clear.patch).toEqual({ meta: { beat: null } });
  });

  test('a stored id the structure lacks shows as written', async ({ page }) => {
    const { u, id } = await inspect(page, 'Toko Alat Tulis Kisaragi');
    await mock.externalMetaEdit(page, id, { meta: { beat: 'climax' } });
    await expect(u.fieldInput('beat')).toContainText('climax');
  });
});

test.describe('without a structure (seed mockup) there is no Beat field (M7a #16)', () => {
  test.use({ mockConfig: { seed: 'mockup', settings: { detailsOpen: true } } });
  test('Details has no Beat row', async ({ page }) => {
    const { u } = await inspect(page, 'Lanterns on the Water');
    await expect(u.field('beat')).toHaveCount(0);
  });
});
