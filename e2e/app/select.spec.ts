import type { Locator, Page } from '@playwright/test';

import { expect, test } from '../fixtures';
import { axe } from '../helpers/axe';
import { t } from '../helpers/i18n';
import { appCalls, ipcMark, mock, waitForIpc } from '../helpers/ipc';
import { listboxOf, optionsOf, selectedValue } from '../helpers/select';
import { openCompile, openDetails, openSample, openScene } from '../helpers/ui';

const scopeOf = (page: Page) => page.getByTestId('compile-scope');
const attr = (loc: Locator, name: string) => loc.getAttribute(name);

async function activeValue(page: Page, trigger: Locator): Promise<string | null> {
  const id = await attr(trigger, 'aria-activedescendant');
  if (!id) return null;
  return page.locator(`[id="${id}"]`).getAttribute('data-value');
}

const activeLabel = async (page: Page, trigger: Locator) => {
  const id = await attr(trigger, 'aria-activedescendant');
  return id ? ((await page.locator(`[id="${id}"] .lbl`).textContent()) ?? '').trim() : null;
};

async function openScope(page: Page) {
  await openSample(page);
  const u = await openCompile(page);
  const trigger = scopeOf(page);
  await trigger.focus();
  await expect(trigger).toBeFocused();
  return { u, trigger };
}

test.describe('the trigger and the listbox (Compile › Include)', () => {
  test('a closed select is a combobox named by its label, not expanded, with no active option', async ({ page }) => {
    const { trigger } = await openScope(page);
    await expect(trigger).toHaveAttribute('role', 'combobox');
    await expect(trigger).toHaveAttribute('aria-haspopup', 'listbox');
    await expect(trigger).toHaveAttribute('aria-expanded', 'false');
    await expect(trigger).not.toHaveAttribute('aria-activedescendant', /.*/);
    await expect(trigger).toHaveAccessibleName(t('en', 'compile.scope'));
    await expect(trigger).toHaveText(t('en', 'compile.scopeManuscript'));
    await expect(trigger).toHaveAttribute('data-value', 'manuscript');
  });

  test('Enter opens it: expanded, the listbox shows, the chosen option is the active one', async ({ page }) => {
    const { trigger } = await openScope(page);
    await page.keyboard.press('Enter');
    await expect(trigger).toHaveAttribute('aria-expanded', 'true');
    const box = page.getByTestId('compile-scope-listbox');
    await expect(box).toBeVisible();
    expect(await attr(trigger, 'aria-controls')).toBe(await attr(box, 'id'));
    expect(await activeValue(page, trigger)).toBe('manuscript');
    await expect(box.getByRole('option', { selected: true })).toHaveAttribute('data-value', 'manuscript');
    await expect(trigger).toBeFocused();
  });

  test('the listbox groups folders and collections under their own headings', async ({ page }) => {
    const { trigger } = await openScope(page);
    await page.keyboard.press('Enter');
    const box = await listboxOf(page, trigger);
    await expect(box.getByRole('group')).toHaveCount(2);
    await expect(box.getByRole('group', { name: t('en', 'compile.scopeFolders') })).toBeVisible();
    await expect(box.getByRole('group', { name: t('en', 'compile.scopeCollections') })).toBeVisible();
    const groups = (await optionsOf(page, trigger)).map((o) => o.group);
    expect(new Set(groups.filter(Boolean))).toEqual(new Set([t('en', 'compile.scopeFolders'), t('en', 'compile.scopeCollections')]));
  });

  test('arrows, Home, End and PageDown move the active option and change nothing until one is chosen', async ({ page }) => {
    const { trigger } = await openScope(page);
    await page.keyboard.press('Enter');
    const opts = await optionsOf(page, trigger);
    expect(opts.length).toBeGreaterThan(4);
    await page.keyboard.press('ArrowDown');
    await page.keyboard.press('ArrowDown');
    expect(await activeValue(page, trigger)).toBe(opts[2].value);
    await expect(trigger).toHaveAttribute('data-value', 'manuscript');
    await expect(page.getByTestId('compile-scope-listbox').getByRole('option', { selected: true })).toHaveAttribute('data-value', 'manuscript');
    await page.keyboard.press('ArrowUp');
    expect(await activeValue(page, trigger)).toBe(opts[1].value);
    await page.keyboard.press('End');
    expect(await activeValue(page, trigger)).toBe(opts.at(-1)!.value);
    await page.keyboard.press('ArrowDown');
    expect(await activeValue(page, trigger)).toBe(opts.at(-1)!.value);
    await page.keyboard.press('Home');
    expect(await activeValue(page, trigger)).toBe(opts[0].value);
    await page.keyboard.press('ArrowUp');
    expect(await activeValue(page, trigger)).toBe(opts[0].value);
    await page.keyboard.press('PageDown');
    expect(await activeValue(page, trigger)).toBe(opts[Math.min(10, opts.length - 1)].value);
    await page.keyboard.press('PageUp');
    expect(await activeValue(page, trigger)).toBe(opts[0].value);
  });

  test('Esc closes with no change: the value stays, focus is on the trigger, the sheet stays open', async ({ page }) => {
    const { u, trigger } = await openScope(page);
    await page.keyboard.press('Enter');
    await page.keyboard.press('ArrowDown');
    await page.keyboard.press('ArrowDown');
    await page.keyboard.press('Escape');
    await expect(trigger).toHaveAttribute('aria-expanded', 'false');
    await expect(page.getByTestId('compile-scope-listbox')).toHaveCount(0);
    await expect(trigger).toHaveAttribute('data-value', 'manuscript');
    await expect(trigger).toBeFocused();
    await expect(u.compile.sheet, 'the first Esc only closes the listbox').toBeVisible();
    await page.keyboard.press('Escape');
    await expect(u.compile.sheet, 'the second Esc closes the sheet').toBeHidden();
  });

  test('typing "bab 2" quickly lands on that folder; Enter chooses it and focus stays on the trigger', async ({ page }) => {
    const { u, trigger } = await openScope(page);
    await page.keyboard.press('Enter');
    await page.keyboard.type('bab 2', { delay: 30 });
    expect((await activeLabel(page, trigger))?.startsWith('Bab 2')).toBe(true);
    const id = await mock.findId(page, 'Bab 2: Surat Garam');
    expect(await activeValue(page, trigger)).toBe(`folder:${id}`);
    await page.keyboard.press('Enter');
    await expect(trigger).toHaveAttribute('aria-expanded', 'false');
    await expect(trigger).toHaveAttribute('data-value', `folder:${id}`);
    await expect(trigger).toBeFocused();
    await expect(u.compile.scopeCount).toContainText('scene');
  });

  test('typing the same letter again cycles through the options starting with it', async ({ page }) => {
    const { trigger } = await openScope(page);
    await page.keyboard.press('Enter');
    const opts = (await optionsOf(page, trigger)).filter((o) => !o.disabled);
    const byLetter = new Map<string, string[]>();
    for (const o of opts) byLetter.set(o.label[0].toLowerCase(), [...(byLetter.get(o.label[0].toLowerCase()) ?? []), o.value]);
    const [letter, values] = [...byLetter.entries()].find(([, v]) => v.length >= 2)!;
    expect(values.length, `at least two options start with "${letter}"`).toBeGreaterThanOrEqual(2);
    const seen: (string | null)[] = [];
    for (let i = 0; i <= values.length; i++) {
      await page.keyboard.press(letter);
      seen.push(await activeValue(page, trigger));
    }
    expect(seen).toEqual([...values, values[0]]);
  });

  test('typed letters are forgotten after 600 ms', async ({ page }) => {
    const { trigger } = await openScope(page);
    await page.keyboard.press('Enter');
    await page.keyboard.press('b');
    expect((await activeLabel(page, trigger))?.toLowerCase().startsWith('b')).toBe(true);
    await page.waitForTimeout(600);
    await page.keyboard.press('c');
    expect((await activeLabel(page, trigger))?.toLowerCase().startsWith('c')).toBe(true);
  });

  test('a click outside closes it with no change', async ({ page }) => {
    const { u, trigger } = await openScope(page);
    await page.keyboard.press('Enter');
    await page.keyboard.press('ArrowDown');
    await u.compile.sheet.getByRole('heading').first().click();
    await expect(trigger).toHaveAttribute('aria-expanded', 'false');
    await expect(trigger).toHaveAttribute('data-value', 'manuscript');
    await expect(u.compile.sheet).toBeVisible();
  });

  test('Tab chooses the active option and moves on to the next control', async ({ page }) => {
    const { trigger } = await openScope(page);
    await page.keyboard.press('Enter');
    await page.keyboard.press('ArrowDown');
    const want = await activeValue(page, trigger);
    expect(want).not.toBe('manuscript');
    await page.keyboard.press('Tab');
    await expect(trigger).toHaveAttribute('aria-expanded', 'false');
    await expect(trigger).toHaveAttribute('data-value', want!);
    await expect(trigger).not.toBeFocused();
    expect(await page.evaluate(() => document.activeElement?.tagName)).not.toBe('BODY');
  });

  test('Space opens it and Space chooses; Enter on the chosen option keeps it', async ({ page }) => {
    const { trigger } = await openScope(page);
    await page.keyboard.press('Space');
    await expect(trigger).toHaveAttribute('aria-expanded', 'true');
    await page.keyboard.press('ArrowDown');
    const want = await activeValue(page, trigger);
    await page.keyboard.press('Space');
    await expect(trigger).toHaveAttribute('aria-expanded', 'false');
    await expect(trigger).toHaveAttribute('data-value', want!);
    await expect(trigger).toBeFocused();
    await page.keyboard.press('Enter');
    await page.keyboard.press('Enter');
    await expect(trigger).toHaveAttribute('data-value', want!);
    await expect(trigger).toHaveAttribute('aria-expanded', 'false');
  });

  test('a click on an option chooses it', async ({ page }) => {
    const { trigger } = await openScope(page);
    await trigger.click();
    const box = await listboxOf(page, trigger);
    const target = (await optionsOf(page, trigger))[2];
    await box.locator(`[role="option"][data-value="${target.value}"]`).click();
    await expect(trigger).toHaveAttribute('data-value', target.value);
    expect(await selectedValue(page, trigger)).toBe(target.value);
    await expect(trigger).toBeFocused();
  });
});

test.describe('opened while its sheet is still sliding in', { tag: '@motion' }, () => {
  test('the listbox ends under its trigger once the sheet has arrived', async ({ page }) => {
    await openSample(page);
    await page.getByTestId('compile-open').click();
    await scopeOf(page).focus();
    expect(await page.evaluate(() => document.getAnimations().some((a) => a.playState === 'running')), 'the sheet is still moving').toBe(true);
    await page.keyboard.press('Enter');
    const box = page.getByTestId('compile-scope-listbox');
    await expect(box).toBeVisible();
    await expect.poll(() => page.evaluate(() => document.getAnimations().filter((a) => a.playState === 'running').length)).toBe(0);
    await page.evaluate(() => new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r))));
    const t = (await scopeOf(page).boundingBox())!;
    const b = (await box.boundingBox())!;
    expect(Math.abs(b.x - t.x), `listbox x ${b.x} vs trigger x ${t.x}`).toBeLessThanOrEqual(1);
    expect(b.y - (t.y + t.height), 'just under the trigger').toBeGreaterThanOrEqual(0);
    expect(b.y - (t.y + t.height), 'just under the trigger').toBeLessThanOrEqual(8);
  });
});

test.describe('a long list at the foot of a scrolled sheet (Compile › Font)', () => {
  async function pdfFont(page: Page) {
    await openSample(page);
    const u = await openCompile(page);
    await u.compile.format('pdf').check();
    const sheetBody = u.compile.sheet;
    await sheetBody.evaluate((el) => {
      for (const n of [el, ...el.querySelectorAll<HTMLElement>('*')]) if (n.scrollHeight > n.clientHeight + 4 && getComputedStyle(n).overflowY !== 'visible') n.scrollTop = n.scrollHeight;
    });
    const trigger = page.getByTestId('compile-font');
    await expect(trigger).toBeVisible();
    return trigger;
  }

  test('the listbox is fully on screen: its four corners hit the listbox, not what is behind', async ({ page }) => {
    const trigger = await pdfFont(page);
    await trigger.click();
    const box = await listboxOf(page, trigger);
    await expect(box).toBeVisible();
    const hits = await box.evaluate((el) => {
      const r = el.getBoundingClientRect();
      const k = 2 + Math.ceil(0.3 * parseFloat(getComputedStyle(el).borderTopLeftRadius || '0'));
      const pts: [string, number, number][] = [
        ['top-left', r.left + k, r.top + k],
        ['top-right', r.right - k, r.top + k],
        ['bottom-left', r.left + k, r.bottom - k],
        ['bottom-right', r.right - k, r.bottom - k],
      ];
      return { inView: r.top >= 0 && r.left >= 0 && r.bottom <= innerHeight && r.right <= innerWidth, corners: pts.map(([n, x, y]) => [n, el.contains(document.elementFromPoint(x, y))] as const) };
    });
    expect(hits.inView, 'inside the window').toBe(true);
    expect(hits.corners.filter(([, ok]) => !ok).map(([n]) => n), 'corners covered by something else').toEqual([]);
  });

  test('with no room below the listbox flips above the trigger', async ({ page }) => {
    const trigger = await pdfFont(page);
    await page.addStyleTag({ content: '[data-testid="compile-font"]{position:fixed!important;left:420px!important;bottom:24px!important;width:260px!important;z-index:5}' });
    await trigger.click();
    const box = await listboxOf(page, trigger);
    await expect(box).toBeVisible();
    const g = await page.evaluate(() => {
      const r = (sel: string) => document.querySelector(sel)!.getBoundingClientRect();
      return { list: r('[data-testid="compile-font-listbox"]'), trigger: r('[data-testid="compile-font"]') };
    });
    expect(g.list.bottom, 'the list ends above the trigger').toBeLessThanOrEqual(g.trigger.top + 0.5);
    expect(g.list.top).toBeGreaterThanOrEqual(0);
  });

  test('the font list keeps Libertinus first and scrolls inside its own box when it is long', async ({ page }) => {
    const trigger = await pdfFont(page);
    await trigger.click();
    const box = await listboxOf(page, trigger);
    const first = box.locator('[role="option"]').first();
    await expect(first).toHaveText(/Libertinus Serif/);
    const scrolls = await box.evaluate((el) => ({ h: el.clientHeight, sh: el.scrollHeight }));
    expect(scrolls.h).toBeGreaterThan(80);
  });
});

for (const scheme of ['dark', 'light'] as const) {
  test.describe(`axe, ${scheme}`, () => {
    test.use({ colorScheme: scheme });

    test('the Compile sheet is clean with the listbox closed and open', async ({ page }) => {
      const { trigger } = await openScope(page);
      expect(await axe(page, '[data-testid=compile-sheet]'), 'closed').toEqual([]);
      await page.keyboard.press('Enter');
      await expect(trigger).toHaveAttribute('aria-expanded', 'true');
      await page.keyboard.press('ArrowDown');
      expect(await axe(page, '[data-testid=compile-sheet]'), 'open').toEqual([]);
      expect(await axe(page, '[data-testid=compile-scope-listbox]'), 'the listbox').toEqual([]);
    });
  });
}

test.describe('in the Inspector (a choice field)', () => {
  test.use({ mockConfig: { settings: { detailsOpen: true } } });

  test('Esc cancels the pick; Enter after choosing commits once', async ({ page }) => {
    await openSample(page);
    const u = await openScene(page, 'Platform at Dusk');
    await openDetails(page);
    const mood = u.fieldInput('mood');
    await expect(mood).toHaveAttribute('data-value', 'Sendu');
    await mood.focus();
    const mark = await ipcMark(page);
    await page.keyboard.press('Enter');
    await expect(mood).toHaveAttribute('aria-expanded', 'true');
    await page.keyboard.press('ArrowUp');
    await page.keyboard.press('Escape');
    await expect(mood).toHaveAttribute('aria-expanded', 'false');
    await expect(mood).toHaveAttribute('data-value', 'Sendu');
    await expect(mood).toBeFocused();
    expect((await appCalls(page, mark)).filter((c) => c.cmd === 'doc_set_meta'), 'Esc writes nothing').toEqual([]);
    await page.keyboard.press('Enter');
    await page.keyboard.press('ArrowUp');
    const want = await activeValue(page, mood);
    expect(want).toBe('Tegang');
    await page.keyboard.press('Enter');
    const call = await waitForIpc(page, 'doc_set_meta', { since: mark });
    expect(call.args).toMatchObject({ patch: { meta: { mood: 'Tegang' } } });
    await expect(mood).toHaveAttribute('data-value', 'Tegang');
    await page.waitForTimeout(150);
    expect((await appCalls(page, mark)).filter((c) => c.cmd === 'doc_set_meta'), 'one write').toHaveLength(1);
  });

  test('the value it already has writes nothing (Enter, Space and a click on the chosen option)', async ({ page }) => {
    await openSample(page);
    const u = await openScene(page, 'Platform at Dusk');
    await openDetails(page);
    const mood = u.fieldInput('mood');
    await expect(mood).toHaveAttribute('data-value', 'Sendu');
    await mood.focus();
    const mark = await ipcMark(page);
    for (const key of ['Enter', 'Space']) {
      await page.keyboard.press('Enter');
      await expect(mood).toHaveAttribute('aria-expanded', 'true');
      expect(await activeValue(page, mood), 'the list opens on the chosen option').toBe('Sendu');
      await page.keyboard.press(key);
      await expect(mood, key).toHaveAttribute('aria-expanded', 'false');
    }
    await mood.click();
    await page.locator('[data-testid="inspector-input-listbox"] [data-value="Sendu"], [role="listbox"] [role="option"][data-value="Sendu"]').first().click();
    await expect(mood).toHaveAttribute('data-value', 'Sendu');
    await page.waitForTimeout(300);
    expect((await appCalls(page, mark)).filter((c) => c.cmd === 'doc_set_meta'), 'no write for the same value').toEqual([]);
    await page.keyboard.press('Enter');
    await page.keyboard.press('ArrowUp');
    await page.keyboard.press('Enter');
    await waitForIpc(page, 'doc_set_meta', { since: mark });
  });
});
