import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { cleanup, fireEvent, render } from '@testing-library/svelte';
import { tick } from 'svelte';
import { clearMocks } from '@tauri-apps/api/mocks';
import '../../test/dom';
import { TestBackend } from '../../test/mock-adapter';
import { setLocale } from '../../i18n';
import type { CultureInfo, FamilyRequest, GeneratedName, NamePart } from '../../ipc';
import { codex } from '../../stores/codex.svelte';
import { names } from '../../stores/names.svelte';
import { ui } from '../../stores/ui.svelte';
import FamilyPanel from './FamilyPanel.svelte';

const settle = async () => {
  for (let i = 0; i < 12; i++) await Promise.resolve();
  await tick();
};
const tid = (id: string) => `[data-testid="${id}"]`;
const q = <T extends HTMLElement = HTMLElement>(sel: string, root: ParentNode = document) => root.querySelector<T>(sel);
const all = <T extends HTMLElement = HTMLElement>(sel: string, root: ParentNode = document) => [...root.querySelectorAll<T>(sel)];

const culture = (code: string, order: CultureInfo['order'], families: number): CultureInfo => ({ code, name: code, order, families, given: 10, family: 10, single: 0, macrons: false });
const INFO = { version: 1, sources: [], cultures: [culture('ar', 'given-family', 1), culture('en', 'given-family', 1), culture('es', 'given-family', 2), culture('id', 'single', 0), culture('ja', 'family-given', 1), culture('jv', 'single', 0), culture('ko', 'family-given', 1)] };

const part = (kind: NamePart['kind'], text: string, c: string): NamePart => ({ kind, text, native: null, culture: c });
const gen = (c: string, ...ps: NamePart[]): GeneratedName => ({ display: ps.map((p) => p.text).join(' '), culture: c, order: 'given-family', gender: 'u', parts: ps });
const ES_PERSON = gen('es', part('given', 'Ana', 'es'), part('family', 'Ruiz', 'es'), part('family', 'Vega', 'es'));
const GIVEN = ['Luis', 'Pablo', 'Tomas', 'Hugo', 'Dario', 'Ivan'];
const SECOND = ['Mora', 'Soto', 'Leal', 'Cano', 'Rey', 'Paz'];

let backend: TestBackend;
let onclose: ReturnType<typeof vi.fn<() => void>>;
const asked = () => backend.callsOf('family_suggest').map((a) => a.request as FamilyRequest);

function esSuggest(req: FamilyRequest) {
  const given = req.fixed?.given?.text;
  const names = GIVEN.slice(0, req.count).map((g, i) =>
    gen('es', part('given', given ?? g, 'es'), part('family', req.person.parts[1].text, 'es'), part('family', SECOND[i], 'es')),
  );
  return { names: given ? names.map((n, i) => ({ ...n, parts: [n.parts[0], n.parts[1], part('family', SECOND[i], 'es')] })) : names, derived: ['family' as const], notes: [] };
}

async function open(person: GeneratedName, entry: string | null = null) {
  const opener = document.createElement('button');
  document.body.append(opener);
  ui.familyPanel = { person, entry, opener };
  render(FamilyPanel, { request: ui.familyPanel, onclose });
  await settle();
}

beforeEach(async () => {
  setLocale('en');
  vi.spyOn(console, 'warn').mockImplementation(() => {});
  backend = new TestBackend().install();
  await backend.openSeed();
  backend.suggest = esSuggest;
  names.reset();
  names.info = INFO;
  codex.reset();
  ui.reset();
  onclose = vi.fn<() => void>();
});

afterEach(() => {
  cleanup();
  names.info = null;
  codex.reset();
  ui.reset();
  clearMocks();
  vi.restoreAllMocks();
  document.body.innerHTML = '';
});

describe('FamilyPanel', () => {
  it('a modal dialog with the person in the middle; the focus on the first +', async () => {
    await open(ES_PERSON);
    const panel = q(tid('family-panel'))!;
    expect(panel.getAttribute('role')).toBe('dialog');
    expect(panel.getAttribute('aria-modal')).toBe('true');
    const person = q(tid('family-person'))!;
    expect(person.dataset.display).toBe('Ana Ruiz Vega');
    expect(person.dataset.culture).toBe('es');
    expect(all(tid('family-person-part')).map((p) => `${p.dataset.part}:${p.dataset.text}`)).toEqual(['given:Ana', 'family:Ruiz', 'family:Vega']);
    expect(document.activeElement).toBe(q(tid('family-add') + '[data-role="father"]'));
    expect(all(tid('family-add')).map((b) => `${b.dataset.role}${b.dataset.side ? ':' + b.dataset.side : ''}`)).toEqual([
      'father',
      'mother',
      'sibling',
      'spouse',
      'child',
      'grandparent:paternal',
      'grandparent:maternal',
    ]);
  });

  it('the rules strip shows only what the culture knows', async () => {
    const strip = async (c: string, p: GeneratedName = gen(c, part('given', 'Aa', c), part('family', 'Bb', c))) => {
      cleanup();
      await open(p);
      const s = q(tid('family-rules'))!;
      return ['keep-surname', 'reading', 'birth-order', 'generation', 'nasab', 'line', 'child-culture'].filter((r) => q(tid(`family-rule-${r}`), s));
    };
    expect(await strip('es')).toEqual([]);
    expect(await strip('en')).toEqual(['keep-surname']);
    expect(await strip('ja')).toEqual(['keep-surname', 'reading', 'birth-order']);
    expect(await strip('ko')).toEqual(['generation']);
    expect(await strip('ar')).toEqual(['nasab']);
    expect(await strip('id', gen('id', part('single', 'Budi', 'id')))).toEqual(['line']);
    expect(await strip('jv', gen('jv', part('single', 'Joko', 'jv')))).toEqual(['line']);
  });

  it('+ Father asks for five candidates; the derived surname has no lock, the drawn ones do', async () => {
    await open(ES_PERSON);
    await fireEvent.click(q(tid('family-add') + '[data-role="father"]')!);
    await settle();
    const req = asked()[0];
    expect(req).toMatchObject({ role: 'father', side: null, gender: 'm', count: 5, seed: null, fixed: null, members: [], culture: 'es' });
    expect(req.rules).toEqual({ keep_surname: false, generation: 'off', reading: false, birth_order: false, nasab: 'off', line: 'none', child_culture: null });
    const slot = q(tid('family-slot'))!;
    expect(slot.dataset.state).toBe('choosing');
    expect(slot.dataset.index).toBe('0');
    expect(q(tid('family-slot-gender'), slot)).toBeNull();
    const cands = all(tid('family-candidate'));
    expect(cands).toHaveLength(5);
    expect(q(tid('family-candidates'))?.getAttribute('role')).toBe('listbox');
    expect(cands[0].getAttribute('role')).toBe('option');
    const ps = all(tid('family-candidate-part'), cands[0]);
    expect(ps.map((p) => `${p.dataset.part}:${p.dataset.derived}:${!!q(tid('family-part-lock'), p)}`)).toEqual(['given:false:true', 'family:true:false', 'family:false:true']);
    expect(document.activeElement).toBe(q(tid('family-candidates')));
  });

  it('a lock and Reroll send the locked part as fixed, and it stays locked', async () => {
    await open(ES_PERSON);
    await fireEvent.click(q(tid('family-add') + '[data-role="sibling"]')!);
    await settle();
    const given = all(tid('family-candidate-part'), all(tid('family-candidate'))[2])[0];
    await fireEvent.click(q(tid('family-part-lock'), given)!);
    await fireEvent.click(q(tid('family-reroll'))!);
    await settle();
    expect(asked()).toHaveLength(2);
    expect(asked()[1].fixed).toEqual({ given: part('given', 'Tomas', 'es'), family: null });
    const first = all(tid('family-candidate-part'), all(tid('family-candidate'))[0])[0];
    expect(first.dataset.text).toBe('Tomas');
    expect(q(tid('family-part-lock'), first)?.getAttribute('aria-pressed')).toBe('true');
  });

  it('★ is one names_shortlist_toggle', async () => {
    await open(ES_PERSON);
    await fireEvent.click(q(tid('family-add') + '[data-role="sibling"]')!);
    await settle();
    const star = q(tid('family-candidate-star'))!;
    await fireEvent.click(star);
    await settle();
    expect(backend.callsOf('names_shortlist_toggle')).toHaveLength(1);
    expect(q(tid('family-candidate-star'))?.getAttribute('aria-pressed')).toBe('true');
  });

  it('Enter chooses the active candidate; the next slot asks with that member', async () => {
    await open(ES_PERSON);
    await fireEvent.click(q(tid('family-add') + '[data-role="father"]')!);
    await settle();
    const list = q(tid('family-candidates'))!;
    await fireEvent.keyDown(list, { key: 'ArrowDown' });
    expect(all(tid('family-candidate'))[1].getAttribute('aria-selected')).toBe('true');
    await fireEvent.keyDown(list, { key: 'Enter' });
    await settle();
    const member = q(tid('family-member'))!;
    expect(member.dataset.role).toBe('father');
    expect(member.dataset.display).toBe('Pablo Ruiz Soto');
    expect(q(tid('family-slot'))?.dataset.state).toBe('chosen');
    await fireEvent.click(q(tid('family-add') + '[data-role="mother"]')!);
    await settle();
    expect(asked().at(-1)).toMatchObject({ role: 'mother', gender: 'f' });
    expect(asked().at(-1)!.members.map((m) => [m.role, m.name.display])).toEqual([['father', 'Pablo Ruiz Soto']]);
  });

  it('Esc in an open slot cancels it; then Esc closes the panel', async () => {
    await open(ES_PERSON);
    await fireEvent.click(q(tid('family-add') + '[data-role="child"]')!);
    await settle();
    await fireEvent.keyDown(q(tid('family-candidates'))!, { key: 'Escape' });
    await settle();
    expect(all(tid('family-slot'))).toHaveLength(0);
    expect(document.activeElement).toBe(q(tid('family-add') + '[data-role="child"]'));
    expect(onclose).not.toHaveBeenCalled();
    await fireEvent.keyDown(document.activeElement!, { key: 'Escape' });
    expect(onclose).toHaveBeenCalledOnce();
  });

  it('the focus stays in the sheet (Tab from the last control wraps)', async () => {
    await open(ES_PERSON);
    const cancel = q(tid('family-cancel'))!;
    cancel.focus();
    await fireEvent.keyDown(cancel, { key: 'Tab' });
    expect(q(tid('family-panel'))!.contains(document.activeElement)).toBe(true);
  });

  it('full roles are aria-disabled', async () => {
    await open(ES_PERSON);
    const father = q(tid('family-add') + '[data-role="father"]')!;
    await fireEvent.click(father);
    await settle();
    expect(father.getAttribute('aria-disabled')).toBe('true');
    await fireEvent.click(father);
    await settle();
    expect(all(tid('family-slot'))).toHaveLength(1);
  });

  it('a rule change asks the open slots again (chosen members stay)', async () => {
    const p = gen('en', part('given', 'Ann', 'en'), part('family', 'Hale', 'en'));
    await open(p);
    await fireEvent.click(q(tid('family-add') + '[data-role="spouse"]')!);
    await settle();
    await fireEvent.click(q(tid('family-add') + '[data-role="sibling"]')!);
    await settle();
    await fireEvent.keyDown(all(tid('family-candidates'))[1], { key: 'Enter' });
    await settle();
    const before = asked().length;
    await fireEvent.click(q(tid('family-rule-keep-surname'))!);
    await settle();
    expect(asked().slice(before).map((r) => [r.role, r.rules.keep_surname])).toEqual([['spouse', true]]);
  });

  it('a mixed family offers "Children follow"; the choice goes in rules.child_culture', async () => {
    backend.suggest = (req) => ({ names: [gen(req.culture, part('given', 'Kei', req.culture), part('family', 'Mori', req.culture))], derived: [], notes: [] });
    await open(gen('id', part('single', 'Budi', 'id')));
    expect(q(tid('family-rule-child-culture'))).toBeNull();
    await fireEvent.click(q(tid('family-add') + '[data-role="spouse"]')!);
    await settle();
    expect(q(tid('family-rule-child-culture'))).toBeNull();
    await fireEvent.click(q(tid('family-slot-culture'))!);
    await settle();
    await fireEvent.click(all(tid('family-slot-culture-option')).find((o) => o.dataset.value === 'ja')!);
    await settle();
    expect(asked().at(-1)?.culture).toBe('ja');
    const cc = q(tid('family-rule-child-culture'))!;
    expect(cc.dataset.value).toBe('id');
    await fireEvent.click(cc);
    await settle();
    await fireEvent.click(all(tid('family-rule-child-culture-option')).find((o) => o.dataset.value === 'ja')!);
    await settle();
    expect(asked().at(-1)?.rules.child_culture).toBe('ja');
    expect(q(tid('family-rule-reading'))).not.toBeNull();
  });

  it('notes show quietly, one per note', async () => {
    backend.suggest = () => ({ names: [], derived: [], notes: ['no_father', 'no_mother'] });
    await open(ES_PERSON);
    await fireEvent.click(q(tid('family-add') + '[data-role="sibling"]')!);
    await settle();
    expect(all(tid('family-note')).map((n) => [n.dataset.note, n.textContent])).toEqual([
      ['no_father', 'Choose a father first to pass his name on.'],
      ['no_mother', 'Choose a mother first to pass her name on.'],
    ]);
  });

  it("a child's missing parent is named as the spouse when the person is the other parent", async () => {
    backend.suggest = () => ({ names: [], derived: [], notes: ['no_father'] });
    await open({ ...ES_PERSON, gender: 'f' });
    await fireEvent.click(q(tid('family-add') + '[data-role="child"]')!);
    await settle();
    expect(all(tid('family-note')).map((n) => [n.dataset.note, n.textContent])).toEqual([['no_father', 'Choose a spouse first to pass the name on.']]);
  });

  it('Create all is one family_create; the Codex takes the list; a toast opens the person', async () => {
    await open(ES_PERSON);
    expect(q(tid('family-create-all'))?.getAttribute('aria-disabled')).toBe('true');
    await fireEvent.click(q(tid('family-add') + '[data-role="father"]')!);
    await settle();
    await fireEvent.click(all(tid('family-candidate-choose'))[0]);
    await settle();
    await fireEvent.click(q(tid('family-create-all'))!);
    await settle();
    const plans = backend.callsOf('family_create');
    expect(plans).toHaveLength(1);
    expect(plans[0].plan).toEqual({ person: { name: ES_PERSON, entry: null }, members: [{ role: 'father', side: null, name: esSuggest(asked()[0]).names[0] }] });
    expect(codex.entries.map((e) => e.title).sort()).toEqual(['Ana Ruiz Vega', 'Luis Ruiz Mora']);
    expect(ui.toasts.at(-1)?.text).toBe('Created 2 Codex entries');
    expect(ui.toasts.at(-1)?.action?.label).toBe('Open');
    expect(onclose).toHaveBeenCalledOnce();
  });

  it('from an entry: the person with its culture to pick; Create all names the entry', async () => {
    backend.addEntry('maraksrg', 'character', 'Mara Kisaragi');
    await codex.load();
    const person = { display: 'Mara Kisaragi', culture: 'en', order: 'given-family' as const, gender: 'u' as const, parts: [part('given', 'Mara', 'en'), part('family', 'Kisaragi', 'en')] };
    backend.suggest = () => ({ names: [gen('en', part('given', 'Rose', 'en'), part('family', 'Kisaragi', 'en'))], derived: ['family'], notes: [] });
    await open(person, 'maraksrg');
    expect(q(tid('family-person-culture'))?.dataset.value).toBe('en');
    await fireEvent.click(q(tid('family-add') + '[data-role="mother"]')!);
    await settle();
    expect(all(tid('family-candidate-part')).map((p) => `${p.dataset.text}:${p.dataset.derived}`)).toEqual(['Rose:false', 'Kisaragi:true']);
    await fireEvent.click(q(tid('family-candidate-choose'))!);
    await settle();
    await fireEvent.click(q(tid('family-create-all'))!);
    await settle();
    expect(backend.callsOf('family_create')[0].plan).toMatchObject({ person: { entry: 'maraksrg', name: { display: 'Mara Kisaragi' } } });
    expect(ui.toasts.at(-1)?.text).toBe('Created 1 Codex entry');
  });
});
