import type { Page } from '@playwright/test';

import { expect, test } from '../fixtures';
import { axe } from '../helpers/axe';
import {
  addButton,
  addSlot,
  candidateParts,
  chooseCandidate,
  familyPairs,
  lastSuggest,
  onlyCulture,
  openFamilyFromRow,
  panel,
  personParts,
  slot,
  suggestCount,
  tid,
} from '../helpers/family';
import { t } from '../helpers/i18n';
import { appCalls, callsSince, diffLines, ipcMark, mock, waitForIpc } from '../helpers/ipc';
import { openPlan, toStep } from '../helpers/plan';
import { openEntry, openNames, openSample, ui } from '../helpers/ui';
import { namesData } from '../helpers/resources';
import { optionsOf, pickOption, selectedValue } from '../helpers/select';

test.use({ mockConfig: { seed: 'mockup', settings: { hintsSeen: ['bubble'] } } });

const PARENT = { m: 'father', f: 'mother', u: 'parent' } as const;

const namesPage = async (page: Page, culture: string) => {
  await openSample(page);
  await openNames(page);
  return onlyCulture(page, culture);
};

test.describe('from a generated name (#16)', () => {
  test('name-family opens the panel with that person: the parts equal the row\'s', async ({ page }) => {
    const u = ui(page);
    const list = await namesPage(page, 'es');
    const row = u.names.rows.first();
    const rowParts = await row.getByTestId('name-part').evaluateAll((els) => els.map((e) => ({ part: e.getAttribute('data-part'), text: e.querySelector('button')!.childNodes[0].textContent!.trim() })));
    await openFamilyFromRow(page, row);
    await expect(panel(page)).toHaveAttribute('role', 'dialog');
    await expect(panel(page)).toHaveAttribute('aria-modal', 'true');
    await expect(tid(page, 'family-person')).toHaveAttribute('data-display', list[0].display);
    await expect(tid(page, 'family-person')).toHaveAttribute('data-culture', 'es');
    expect((await personParts(page)).map(({ part, text }) => ({ part, text }))).toEqual(rowParts);
    expect(rowParts.map((p) => p.part)).toEqual(['given', 'family', 'family']);
  });

  test('the whole flow: father, mother, spouse, child, a lock and Reroll, ★, Esc, Create all', async ({ page }) => {
    const u = ui(page);
    const list = await namesPage(page, 'es');
    const person = list[0];
    const row = u.names.rows.first();
    await openFamilyFromRow(page, row);
    const pParts = await personParts(page);
    const pFamily = pParts.filter((p) => p.part === 'family');
    expect(pFamily).toHaveLength(2);

    const father = await addSlot(page, 'father');
    await expect(father.getByTestId('family-candidate')).toHaveCount(5);
    const fatherCands = father.getByTestId('family-candidate');
    for (let i = 0; i < 5; i++) {
      const parts = await candidateParts(fatherCands.nth(i));
      const fam = parts.filter((p) => p.part === 'family');
      expect(fam, `father candidate ${i + 1}`).toHaveLength(2);
      expect(fam[0].text, `candidate ${i + 1}: first family`).toBe(pFamily[0].text);
      expect(fam[0].derived).toBe(true);
      expect(fam[0].locks).toBe(0);
      expect(fam[1].derived).toBe(false);
      expect(fam[1].text).not.toBe(pFamily[0].text);
      expect(parts.find((p) => p.part === 'given')!.locks).toBe(1);
    }
    expect(await father.getByTestId('family-slot-gender').count()).toBe(0);
    await chooseCandidate(father, 0);
    await expect(tid(page, 'family-member')).toHaveCount(1);
    await expect(tid(page, 'family-member')).toHaveAttribute('data-role', 'father');

    const mother = await addSlot(page, 'mother');
    for (let i = 0; i < 5; i++) {
      const fam = (await candidateParts(mother.getByTestId('family-candidate').nth(i))).filter((p) => p.part === 'family');
      expect(fam[0].text, `mother candidate ${i + 1}`).toBe(pFamily[1].text);
      expect(fam[0].derived).toBe(true);
    }
    await chooseCandidate(mother, 0);

    const spouse = await addSlot(page, 'spouse');
    const spouseParts = await chooseCandidate(spouse, 0);
    const spouseName = (await lastSuggest(page)).result.names.find((n) => n.display === spouseParts.map((p) => p.text).join(' '))!;

    const personIsFather = person.gender !== 'f';
    const childFather = personIsFather ? pFamily[0].text : spouseParts.filter((p) => p.part === 'family')[0].text;
    const childMother = personIsFather ? spouseParts.filter((p) => p.part === 'family')[0].text : pFamily[0].text;
    const child = await addSlot(page, 'child');
    for (let i = 0; i < 5; i++) {
      const fam = (await candidateParts(child.getByTestId('family-candidate').nth(i))).filter((p) => p.part === 'family');
      expect(fam.map((p) => p.text), `child candidate ${i + 1}`).toEqual([childFather, childMother]);
      expect(fam.every((p) => p.derived)).toBe(true);
    }

    const first = child.getByTestId('family-candidate').first();
    const given = first.locator('[data-testid="family-candidate-part"][data-part="given"]');
    const lockedText = (await given.getAttribute('data-text'))!;
    await given.getByTestId('family-part-lock').click();
    await expect(given.getByTestId('family-part-lock')).toHaveAttribute('aria-pressed', 'true');
    const asked = await suggestCount(page);
    await child.getByTestId('family-reroll').click();
    await expect.poll(() => suggestCount(page)).toBe(asked + 1);
    expect((await lastSuggest(page)).request.fixed.given.text).toBe(lockedText);
    await expect(child.getByTestId('family-candidate').first().locator('[data-part="given"]')).toHaveAttribute('data-text', lockedText);

    const mark = await ipcMark(page);
    await child.getByTestId('family-candidate').first().getByTestId('family-candidate-star').click();
    await waitForIpc(page, 'names_shortlist_toggle', { since: mark });
    expect(await callsSince(page, 'names_shortlist_toggle', mark)).toHaveLength(1);
    await expect(child.getByTestId('family-candidate').first().getByTestId('family-candidate-star')).toHaveAttribute('aria-pressed', 'true');
    await chooseCandidate(child, 0);

    const sibling = await addSlot(page, 'sibling');
    await sibling.getByTestId('family-candidates').focus();
    await page.keyboard.press('Escape');
    await expect(slot(page, 'sibling')).toHaveCount(0);
    await expect(panel(page)).toBeVisible();

    const before = await mock.disk(page);
    const mark2 = await ipcMark(page);
    await tid(page, 'family-create-all').click();
    const made = await waitForIpc(page, 'family_create', { since: mark2 });
    expect(await callsSince(page, 'family_create', mark2)).toHaveLength(1);
    await expect(panel(page)).toBeHidden();
    await expect(tid(page, 'toast').first()).toBeVisible();
    const created = made.result as { ids: string[]; entries: { id: string; path: string }[] };
    expect(created.ids).toHaveLength(5);
    const [P, F, M, S, C] = created.ids;
    const after = await mock.disk(page);
    const pathOf = (id: string) => created.entries.find((e) => e.id === id)!.path;
    const newFiles = Object.keys(after).filter((p) => p.startsWith('codex/') && !(p in before));
    expect(newFiles.sort()).toEqual(created.ids.map(pathOf).sort());
    const spouseParent = PARENT[spouseName.gender as 'm' | 'f' | 'u'];
    const want: Record<string, [string, string][]> = {
      [P]: [['child', F], ['child', M], ['spouse', S], [PARENT[person.gender as 'm' | 'f' | 'u'], C]],
      [F]: [['father', P], ['spouse', M]],
      [M]: [['mother', P], ['spouse', F]],
      [S]: [['spouse', P], [spouseParent, C]],
      [C]: [['child', P], ['child', S]],
    };
    for (const id of created.ids) expect(familyPairs(after[pathOf(id)]), `family: of ${pathOf(id)}`).toEqual(want[id]);
    expect(await mock.familyWrites(page)).toHaveLength(5);
    await u.spineTile('codex').click();
    for (const id of created.ids) await expect(u.codexRowId(id)).toBeVisible();
  });

  test('the focus is trapped in the panel and comes back to name-family on close', async ({ page }) => {
    const u = ui(page);
    await namesPage(page, 'es');
    const row = u.names.rows.first();
    await openFamilyFromRow(page, row);
    for (let i = 0; i < 40; i++) {
      await page.keyboard.press('Tab');
      expect(await page.evaluate(() => !!document.activeElement?.closest('[data-testid="family-panel"]')), `Tab ${i + 1} left the panel`).toBe(true);
    }
    for (let i = 0; i < 12; i++) {
      await page.keyboard.press('Shift+Tab');
      expect(await page.evaluate(() => !!document.activeElement?.closest('[data-testid="family-panel"]'))).toBe(true);
    }
    await page.keyboard.press('Escape');
    await expect(panel(page)).toBeHidden();
    await expect(row.getByTestId('name-family')).toBeFocused();
  });

  test('Create all is disabled with no member and two quick clicks send one family_create', async ({ page }) => {
    const u = ui(page);
    await namesPage(page, 'es');
    await openFamilyFromRow(page, u.names.rows.first());
    await expect(tid(page, 'family-create-all')).toHaveAttribute('aria-disabled', 'true');
    const mark = await ipcMark(page);
    await tid(page, 'family-create-all').click({ force: true });
    expect(await callsSince(page, 'family_create', mark)).toHaveLength(0);
    await chooseCandidate(await addSlot(page, 'father'), 0);
    await mock.latency(page, 200);
    await tid(page, 'family-create-all').dblclick();
    await expect.poll(async () => (await callsSince(page, 'family_create', mark)).length, { timeout: 8_000 }).toBe(1);
    await mock.latency(page, 0);
    await page.waitForTimeout(400);
    expect(await callsSince(page, 'family_create', mark)).toHaveLength(1);
  });

  test('Enter during an IME composition does not choose a candidate', async ({ page }) => {
    const u = ui(page);
    await namesPage(page, 'es');
    await openFamilyFromRow(page, u.names.rows.first());
    const s = await addSlot(page, 'sibling');
    const list = s.getByTestId('family-candidates');
    await list.focus();
    await list.evaluate((el) => el.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', isComposing: true, bubbles: true, cancelable: true })));
    await expect(s).toHaveAttribute('data-state', 'choosing');
    await page.keyboard.press('Enter');
    await expect(s).toHaveAttribute('data-state', 'chosen');
  });

  test('axe finds nothing on the panel while choosing and with members chosen', async ({ page }) => {
    const u = ui(page);
    await namesPage(page, 'es');
    await openFamilyFromRow(page, u.names.rows.first());
    await chooseCandidate(await addSlot(page, 'father'), 0);
    await addSlot(page, 'mother');
    expect(await axe(page, '[data-testid="family-panel"]'), 'family panel choosing').toEqual([]);
    await chooseCandidate(slot(page, 'mother'), 0);
    expect(await axe(page, '[data-testid="family-panel"]'), 'family panel chosen').toEqual([]);
  });
});

test.describe('Names with its Family buttons (#25)', () => {
  test('axe finds nothing in the Names view with its Family… buttons and a starred row', async ({ page }) => {
    const u = ui(page);
    await namesPage(page, 'es');
    await expect(u.names.rows.first().getByTestId('name-family')).toHaveCount(1);
    expect(await u.names.rows.evaluateAll((els) => els.map((e) => e.querySelectorAll('[data-testid="name-family"]').length))).toEqual(Array(20).fill(1));
    await u.names.rows.first().getByTestId('name-star').click();
    await expect(page.getByTestId('shortlist-family').first()).toBeVisible();
    expect(await axe(page, '[data-testid="names-view"]')).toEqual([]);
  });

  test('a shortlist row opens the panel with that name as the person', async ({ page }) => {
    const u = ui(page);
    const list = await namesPage(page, 'es');
    await u.names.rows.first().getByTestId('name-star').click();
    const row = page.getByTestId('shortlist-row').first();
    await row.hover();
    await row.getByTestId('shortlist-family').click();
    await expect(tid(page, 'family-person')).toHaveAttribute('data-display', list[0].display);
    await page.keyboard.press('Escape');
    await expect(row.getByTestId('shortlist-family')).toBeFocused();
  });
});

test.describe('culture rules (#17)', () => {
  const ruleIds = (page: Page) => tid(page, 'family-rules').locator('[data-testid^="family-rule-"]').evaluateAll((els) => els.map((e) => e.getAttribute('data-testid')!.replace('family-rule-', '')).sort());

  const CASES: [string, string[]][] = [
    ['es', []],
    ['en', ['keep-surname']],
    ['ja', ['birth-order', 'keep-surname', 'reading']],
    ['ko', ['generation']],
    ['zh', ['generation']],
    ['ar', ['nasab']],
    ['id', ['line']],
    ['jv', ['line']],
  ];
  for (const [code, want] of CASES) {
    test(`the rules strip of a ${code} person shows exactly ${want.join(', ') || 'no control'}`, async ({ page }) => {
      const u = ui(page);
      await namesPage(page, code);
      await openFamilyFromRow(page, u.names.rows.first());
      expect(await ruleIds(page)).toEqual(want);
      if (code === 'id' || code === 'jv') {
        const values = (await optionsOf(page, tid(page, 'family-rule-line'))).map((o) => o.value);
        expect(values).toEqual(code === 'id' ? ['none', 'clan', 'patronym'] : ['none', 'patronym']);
      }
    });
  }

  test('ko with Generation "first": a person whose first syllable six other names share: every sibling candidate shares it, and no note', async ({ page }) => {
    const u = ui(page);
    const ko = namesData().cultures.ko.given!;
    const first = (n: string | null | undefined) => (n ? [...n][0] : undefined);
    const shared = (native: string | null | undefined) => !!native && [...native].length === 2 && ko.filter((g) => g.n && [...g.n].length === 2 && first(g.n) === first(native)).length >= 7;
    let list = await namesPage(page, 'ko');
    let at = list.findIndex((n) => shared(n.parts.find((p) => p.kind === 'given')?.native));
    for (let tries = 0; at < 0 && tries < 5; tries++) {
      list = await onlyCulture(page, 'ko');
      at = list.findIndex((n) => shared(n.parts.find((p) => p.kind === 'given')?.native));
    }
    expect(at, 'a ko row with a shared first syllable').toBeGreaterThanOrEqual(0);
    await openFamilyFromRow(page, u.names.rows.nth(at));
    const person = (await personParts(page)).find((p) => p.part === 'given')!;
    expect(shared(person.native)).toBe(true);
    await pickOption(page, tid(page, 'family-rule-generation'), 'first');
    const s = await addSlot(page, 'sibling');
    await expect(s.getByTestId('family-candidates')).toHaveAttribute('aria-busy', 'false');
    await expect(s.getByTestId('family-note')).toHaveCount(0);
    await expect(s.getByTestId('family-candidate')).toHaveCount(5);
    for (let i = 0; i < 5; i++) {
      const g = (await candidateParts(s.getByTestId('family-candidate').nth(i))).find((p) => p.part === 'given')!;
      expect([...g.native][0], `candidate ${i + 1}`).toBe([...person.native][0]);
    }
  });

  test('ar with Nasab "bin / binti": a son\'s patronym reads bin + the father\'s given, a daughter\'s binti', async ({ page }) => {
    const u = ui(page);
    await namesPage(page, 'ar');
    await openFamilyFromRow(page, u.names.rows.first());
    await pickOption(page, tid(page, 'family-rule-nasab'), 'bin');
    const fatherParts = await chooseCandidate(await addSlot(page, 'father'), 0);
    const fatherGiven = fatherParts.find((p) => p.part === 'given')!.text;
    for (const [gender, particle] of [['m', 'bin'], ['f', 'binti']] as const) {
      const s = await addSlot(page, 'sibling');
      await s.getByTestId('family-slot-gender').locator(`input[value="${gender}"]`).check();
      await expect.poll(async () => (await candidateParts(s.getByTestId('family-candidate').first())).length).toBeGreaterThan(0);
      await expect(s.getByTestId('family-candidates')).toHaveAttribute('aria-busy', 'false');
      const n = await s.getByTestId('family-candidate').count();
      expect(n).toBeGreaterThan(0);
      for (let i = 0; i < n; i++) {
        const patronym = (await candidateParts(s.getByTestId('family-candidate').nth(i))).find((p) => p.part === 'patronym');
        expect(patronym?.text, `${gender} candidate ${i + 1}`).toBe(`${particle} ${fatherGiven}`);
      }
      await s.getByTestId('family-slot-cancel').click();
    }
  });

  test('id with Line "Father\'s name" (a male person): each child\'s patronym part is the person\'s given name', async ({ page }) => {
    const u = ui(page);
    const list = await namesPage(page, 'id');
    const at = list.findIndex((n) => n.gender === 'm');
    expect(at, 'a male id row in the list').toBeGreaterThanOrEqual(0);
    await openFamilyFromRow(page, u.names.rows.nth(at));
    const given = (await personParts(page)).find((p) => p.part === 'given')!.text;
    await pickOption(page, tid(page, 'family-rule-line'), 'patronym');
    const s = await addSlot(page, 'child');
    await expect(s.getByTestId('family-candidate')).toHaveCount(5);
    for (let i = 0; i < 5; i++) {
      const patronym = (await candidateParts(s.getByTestId('family-candidate').nth(i))).find((p) => p.part === 'patronym');
      expect(patronym?.text, `child candidate ${i + 1}`).toBe(given);
    }
  });

  test('a mixed family: an id person with a ja spouse shows "Children follow"; choosing Japanese is in the next request', async ({ page }) => {
    const u = ui(page);
    await namesPage(page, 'id');
    await openFamilyFromRow(page, u.names.rows.first());
    expect(await tid(page, 'family-rule-child-culture').count()).toBe(0);
    const spouse = await addSlot(page, 'spouse');
    await pickOption(page, spouse.getByTestId('family-slot-culture'), 'ja');
    await expect.poll(async () => (await lastSuggest(page)).request.culture).toBe('ja');
    await expect(spouse.getByTestId('family-candidates')).toHaveAttribute('aria-busy', 'false');
    await chooseCandidate(spouse, 0);
    await expect(tid(page, 'family-rule-child-culture')).toBeVisible();
    await pickOption(page, tid(page, 'family-rule-child-culture'), 'ja');
    await addSlot(page, 'child');
    expect((await lastSuggest(page)).request.rules.child_culture).toBe('ja');
  });

  test('a rule change asks again only the open slots: one new request, for the open one', async ({ page }) => {
    const u = ui(page);
    await namesPage(page, 'ja');
    await openFamilyFromRow(page, u.names.rows.first());
    await chooseCandidate(await addSlot(page, 'father'), 0);
    const open = await addSlot(page, 'sibling');
    await expect(open.getByTestId('family-candidate').first()).toBeVisible();
    const asked = await suggestCount(page);
    const checkbox = tid(page, 'family-rule-reading');
    await checkbox.click();
    await expect.poll(() => suggestCount(page)).toBe(asked + 1);
    await page.waitForTimeout(300);
    expect(await suggestCount(page)).toBe(asked + 1);
    expect((await lastSuggest(page)).request.role).toBe('sibling');
    expect(await slot(page, 'father').getAttribute('data-state')).toBe('chosen');
  });

  test('axe finds nothing on a panel with a rules strip and a note (ja)', async ({ page }) => {
    const u = ui(page);
    await namesPage(page, 'ja');
    await openFamilyFromRow(page, u.names.rows.first());
    await addSlot(page, 'sibling');
    expect(await axe(page, '[data-testid="family-panel"]'), 'family panel ja rules').toEqual([]);
  });
});

test.describe('from a Codex entry (#18)', () => {
  const MARA = 'codex/characters/Mara Kisaragi.md';

  test('Mara Kisaragi: + Mother with "Keep own surname" off: every candidate is Kisaragi; Create all links both ways', async ({ page }) => {
    const u = await openSample(page);
    await u.spineTile('codex').click();
    await openEntry(page, 'Mara Kisaragi');
    const before = (await mock.disk(page))[MARA];
    expect(before).not.toContain('name:');
    await tid(page, 'entry-family').click();
    await expect(panel(page)).toBeVisible();
    await expect(tid(page, 'family-person')).toHaveAttribute('data-display', 'Mara Kisaragi');
    expect((await personParts(page)).map(({ part, text }) => ({ part, text }))).toEqual([{ part: 'given', text: 'Mara' }, { part: 'family', text: 'Kisaragi' }]);
    expect(await selectedValue(page, tid(page, 'family-person-culture'))).toBe('en');
    await expect(tid(page, 'family-rule-keep-surname')).not.toBeChecked();
    const mother = await addSlot(page, 'mother');
    for (let i = 0; i < 5; i++) {
      const fam = (await candidateParts(mother.getByTestId('family-candidate').nth(i))).filter((p) => p.part === 'family');
      expect(fam.map((p) => [p.text, p.derived]), `candidate ${i + 1}`).toEqual([['Kisaragi', true]]);
    }
    await chooseCandidate(mother, 0);
    const mark = await ipcMark(page);
    await tid(page, 'family-create-all').click();
    const made = await waitForIpc(page, 'family_create', { since: mark });
    const [, newId] = (made.result as { ids: string[] }).ids;
    expect((made.args as { plan: { person: { entry: string } } }).plan.person.entry).toBe('maraksrg');
    const after = (await mock.disk(page))[MARA];
    expect(diffLines(before, after)).toEqual({ removed: [], added: [`family: [{ relation: child, of: ${newId} }]`] });
    const mom = Object.entries(await mock.disk(page)).find(([, text]) => text.includes(`id: ${newId}\n`))!;
    expect(mom[1]).toContain('family: [{ relation: mother, of: maraksrg }]\n');
    expect(mom[1]).not.toContain('Kisaragi]');
    await u.spineTile('codex').click();
    await u.codexRowId(newId).click();
    await expect(u.deskEntry).toBeVisible();
    const rel = tid(page, 'entry-relation');
    await expect(rel).toHaveCount(1);
    await expect(rel).toHaveAttribute('data-relation', 'mother');
    await expect(rel).toHaveAttribute('data-of', 'maraksrg');
    await expect(rel).toContainText(t('en', 'family.of', { name: 'Mara Kisaragi', relation: t('en', 'family.rel.mother') }));
    await rel.click();
    await expect(u.sceneTitle).toHaveText('Mara Kisaragi');
    const back = tid(page, 'entry-relation');
    await expect(back).toHaveAttribute('data-relation', 'child');
    await expect(back).toHaveAttribute('data-of', newId);
    const motherTitle = (made.result as { entries: { id: string; title: string }[] }).entries.find((e) => e.id === newId)!.title;
    await expect(back).toContainText(t('en', 'family.of', { name: motherTitle, relation: t('en', 'family.rel.child') }));
    expect(await axe(page, '[data-testid="write-view"]'), "Mara's desk with a relation").toEqual([]);
  });

  test('no Family… on a place or an item entry', async ({ page }) => {
    const u = await openSample(page);
    await u.spineTile('codex').click();
    await openEntry(page, 'Shiomi Harbour');
    await expect(tid(page, 'entry-family')).toHaveCount(0);
    await openEntry(page, 'The Brass Lantern');
    await expect(tid(page, 'entry-family')).toHaveCount(0);
    await openEntry(page, 'Kai Asano');
    await expect(tid(page, 'entry-family')).toHaveCount(1);
  });

});

test.describe('review fixes: a family being built is kept, a person has a gender, an existing entry is used', () => {
  test('Esc with a member chosen asks first: Cancel keeps the family, Discard closes it; the scrim asks too', async ({ page }) => {
    const u = ui(page);
    await namesPage(page, 'es');
    const row = u.names.rows.first();
    await openFamilyFromRow(page, row);
    await chooseCandidate(await addSlot(page, 'father'), 0);
    await expect(tid(page, 'family-member-change')).toBeFocused();
    await page.keyboard.press('Escape');
    await expect(tid(page, 'confirm-sheet')).toBeVisible();
    await expect(tid(page, 'confirm-title')).toHaveText(t('en', 'family.discardTitle'));
    await expect(panel(page)).toBeVisible();
    await expect(tid(page, 'confirm-cancel')).toBeFocused();
    await page.keyboard.press('Escape');
    await expect(tid(page, 'confirm-sheet')).toBeHidden();
    await expect(tid(page, 'family-member')).toHaveCount(1);
    await expect(tid(page, 'family-member-change')).toBeFocused();
    await page.mouse.click(20, 420);
    await expect(tid(page, 'confirm-sheet')).toBeVisible();
    await expect(tid(page, 'family-member')).toHaveCount(1);
    const mark = await ipcMark(page);
    await tid(page, 'confirm-ok').click();
    await expect(panel(page)).toBeHidden();
    await expect(tid(page, 'confirm-sheet')).toBeHidden();
    await expect(row.getByTestId('name-family')).toBeFocused();
    expect(await callsSince(page, 'family_create', mark)).toHaveLength(0);
  });

  test('a person from an entry: gender "not set" when the given name is in no list; set to female, she is no father to her children', async ({ page }) => {
    const u = await openSample(page);
    await u.spineTile('codex').click();
    await openEntry(page, 'Mara Kisaragi');
    await tid(page, 'entry-family').click();
    await expect(panel(page)).toBeVisible();
    await expect.poll(() => selectedValue(page, tid(page, 'family-person-gender'))).toBe('u');
    expect(await axe(page, '[data-testid="family-panel"]'), 'the person block with culture and gender').toEqual([]);
    await pickOption(page, tid(page, 'family-person-culture'), 'ar');
    await pickOption(page, tid(page, 'family-rule-nasab'), 'bin');
    await pickOption(page, tid(page, 'family-person-gender'), 'f');
    const child = await addSlot(page, 'child');
    await child.getByTestId('family-slot-gender').locator('input[value="m"]').check();
    await expect.poll(async () => (await lastSuggest(page)).request.gender).toBe('m');
    await expect(child.getByTestId('family-candidates')).toHaveAttribute('aria-busy', 'false');
    expect((await lastSuggest(page)).request.person.gender).toBe('f');
    const n = await child.getByTestId('family-candidate').count();
    expect(n).toBeGreaterThan(0);
    for (let i = 0; i < n; i++) {
      const pat = (await candidateParts(child.getByTestId('family-candidate').nth(i))).find((p) => p.part === 'patronym');
      expect(pat?.text ?? null, `son ${i + 1}: no "bin Mara" (she is the mother; no father chosen yet)`).toBeNull();
    }
    await expect(child.locator('[data-testid="family-note"][data-note="no_father"]')).toHaveText(t('en', 'family.note.spouse_first'));
    await pickOption(page, tid(page, 'family-person-gender'), 'u');
    await expect.poll(async () => (await lastSuggest(page)).request.person.gender).toBe('u');
    await expect(child.getByTestId('family-candidates')).toHaveAttribute('aria-busy', 'false');
    const pat = (await candidateParts(child.getByTestId('family-candidate').first())).find((p) => p.part === 'patronym');
    expect(pat?.text).toBe('bin Mara');
  });

  test('a generated name already in the Codex: the panel says so and Create all adds the family to that entry, no second one', async ({ page }) => {
    const u = ui(page);
    const list = await namesPage(page, 'en');
    let at = -1;
    for (let i = 0; i < list.length && at < 0; i++) if (list[i].gender === 'f' && !(await u.names.rows.nth(i).getByTestId('name-clash').count())) at = i;
    expect(at, 'a female en row with no clash').toBeGreaterThanOrEqual(0);
    const row = u.names.rows.nth(at);
    const display = list[at].display;
    let mark = await ipcMark(page);
    await row.hover();
    await row.getByTestId('name-create-entry').click();
    const made = await waitForIpc(page, 'codex_from_name', { since: mark });
    const id = (made.result as { id: string }).id;
    await openFamilyFromRow(page, row);
    await expect(tid(page, 'family-person-existing')).toHaveAttribute('data-entry-id', id);
    await expect(tid(page, 'family-person-use-existing')).toBeChecked();
    expect(await axe(page, '[data-testid="family-panel"]'), 'the panel saying the name is in the Codex').toEqual([]);
    await chooseCandidate(await addSlot(page, 'father'), 0);
    mark = await ipcMark(page);
    await tid(page, 'family-create-all').click();
    const created = await waitForIpc(page, 'family_create', { since: mark });
    expect((created.args as { plan: { person: { entry: string | null } } }).plan.person.entry).toBe(id);
    expect((created.result as { ids: string[] }).ids[0]).toBe(id);
    await u.spineTile('codex').click();
    await expect(u.codexRows.filter({ hasText: display })).toHaveCount(1);
    await openEntry(page, display);
    await expect(tid(page, 'entry-relation')).toHaveAttribute('data-relation', 'child');
    await tid(page, 'entry-family').click();
    await expect.poll(() => selectedValue(page, tid(page, 'family-person-gender'))).toBe('f');
    await expect(tid(page, 'family-person-existing')).toHaveCount(0);
  });

  test('switched off, the existing entry is left alone and the person becomes a new entry', async ({ page }) => {
    const u = ui(page);
    const list = await namesPage(page, 'es');
    let at = 0;
    while (await u.names.rows.nth(at).getByTestId('name-clash').count()) at++;
    const row = u.names.rows.nth(at);
    let mark = await ipcMark(page);
    await row.hover();
    await row.getByTestId('name-create-entry').click();
    await waitForIpc(page, 'codex_from_name', { since: mark });
    await openFamilyFromRow(page, row);
    await tid(page, 'family-person-use-existing').uncheck();
    await chooseCandidate(await addSlot(page, 'father'), 0);
    mark = await ipcMark(page);
    await tid(page, 'family-create-all').click();
    const created = await waitForIpc(page, 'family_create', { since: mark });
    expect((created.args as { plan: { person: { entry: string | null } } }).plan.person.entry).toBeNull();
    await u.spineTile('codex').click();
    await expect(u.codexRows.filter({ hasText: list[at].display })).toHaveCount(2);
  });
});

test.describe('from step 3 of the Plan (#18)', () => {
  test.use({ mockConfig: { seed: 'plan', settings: { hintsSeen: ['bubble'] } } });
  const MARA = 'codex/characters/Mara Kisaragi.md';

  test('the same panel from step 3 of the Plan (seed plan): the person is the entry', async ({ page }) => {
    await openPlan(page);
    await toStep(page, 3);
    const mara = page.locator('[data-testid="plan-character"][data-entry-id="maraksrg"]');
    await mara.getByTestId('plan-character-family').click();
    await expect(tid(page, 'family-person')).toHaveAttribute('data-display', 'Mara Kisaragi');
    const mother = await addSlot(page, 'mother');
    await chooseCandidate(mother, 0);
    const before = (await mock.disk(page))[MARA];
    const mark = await ipcMark(page);
    await tid(page, 'family-create-all').click();
    const made = await waitForIpc(page, 'family_create', { since: mark });
    const [, newId] = (made.result as { ids: string[] }).ids;
    expect(diffLines(before, (await mock.disk(page))[MARA]).added).toEqual([`family: [{ relation: child, of: ${newId} }]`]);
    await expect(panel(page)).toBeHidden();
  });
});

test.describe('relations stay true (#19)', () => {
  const KAI = 'codex/characters/Kai Asano.md';

  test('an external family line shows with no reload; trash hides it, restore shows it; a rename renames the text; Kai\'s line stays byte for byte', async ({ page }) => {
    const u = await openSample(page);
    await u.spineTile('codex').click();
    await openEntry(page, 'Kai Asano');
    await expect(tid(page, 'entry-relation')).toHaveCount(0);
    const disk0 = (await mock.disk(page))[KAI];
    const lines = disk0.split('\n');
    const metaAt = lines.indexOf('meta:');
    const familyLine = 'family: [{ relation: sibling, of: maraksrg }]';
    const text = [...lines.slice(0, metaAt), familyLine, ...lines.slice(metaAt)].join('\n');
    await mock.externalCodexEdit(page, KAI, text);
    const rel = tid(page, 'entry-relation');
    await expect(rel).toHaveCount(1);
    await expect(rel).toHaveAttribute('data-relation', 'sibling');
    await expect(rel).toHaveText(t('en', 'family.of', { name: 'Mara Kisaragi', relation: t('en', 'family.rel.sibling') }));
    expect(await axe(page, '[data-testid="write-view"]'), 'Kai\'s desk with a relation').toEqual([]);
    await u.codexMenu('Mara Kisaragi').click();
    await u.menuItem('Move to trash').click();
    await waitForIpc(page, 'node_trash');
    await expect(rel).toHaveCount(0);
    await u.codexRow('Kai Asano').click();
    await expect(rel).toHaveCount(0);
    await u.restore('Mara Kisaragi').click();
    await expect(tid(page, 'entry-relation')).toHaveCount(1);
    await u.codexRow('Mara Kisaragi').click();
    await expect(u.sceneTitle).toHaveText('Mara Kisaragi');
    const mark = await ipcMark(page);
    await u.codexRow('Mara Kisaragi').focus();
    await page.keyboard.press('F2');
    await page.keyboard.press('Control+a');
    await page.keyboard.type('Mara Sato');
    await page.keyboard.press('Enter');
    await waitForIpc(page, 'node_rename', { since: mark });
    await u.codexRow('Kai Asano').click();
    await expect(tid(page, 'entry-relation')).toHaveText(t('en', 'family.of', { name: 'Mara Sato', relation: t('en', 'family.rel.sibling') }));
    expect((await mock.disk(page))[KAI]).toBe(text);
    expect((await appCalls(page)).map((c) => c.cmd)).not.toContain('family_create');
  });
});

test.describe('Indonesian', () => {
  test.use({ mockConfig: { seed: 'mockup', settings: { locale: 'id', hintsSeen: ['bubble'] } } });

  test('a Create all in Indonesian: the panel title, the button and the toast speak Indonesian', async ({ page }) => {
    const u = ui(page);
    await namesPage(page, 'es');
    await openFamilyFromRow(page, u.names.rows.first());
    await expect(panel(page).getByRole('heading', { name: t('id', 'family.title') })).toBeVisible();
    await expect(addButton(page, 'father')).toContainText(t('id', 'family.role.father'));
    await expect(tid(page, 'family-create-all')).toHaveText(t('id', 'family.createAll'));
    await expect(tid(page, 'family-create-all')).toHaveText('Buat semua');
    await chooseCandidate(await addSlot(page, 'father'), 0);
    await tid(page, 'family-create-all').click();
    await waitForIpc(page, 'family_create');
    await expect(tid(page, 'toast').first()).toContainText(t('id', 'family.created', { n: 2 }));
  });
});
