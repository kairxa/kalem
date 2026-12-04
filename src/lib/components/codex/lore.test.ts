import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { cleanup, fireEvent, render } from '@testing-library/svelte';
import { tick } from 'svelte';
import { clearMocks } from '@tauri-apps/api/mocks';
import '../../test/dom';
import '../../test/resize-observer';
import { TestBackend } from '../../test/mock-adapter';
import { setLocale } from '../../i18n';
import { codex } from '../../stores/codex.svelte';
import { editorSession } from '../../stores/editorSession.svelte';
import { project } from '../../stores/project.svelte';
import { ui } from '../../stores/ui.svelte';
import CodexSection from './CodexSection.svelte';
import EntryFields from './EntryFields.svelte';

const settle = async () => {
  for (let i = 0; i < 12; i++) await Promise.resolve();
  await tick();
};
const tid = (id: string) => `[data-testid="${id}"]`;
const q = <T extends HTMLElement = HTMLElement>(sel: string, root: ParentNode = document) => root.querySelector<T>(sel);
const all = <T extends HTMLElement = HTMLElement>(sel: string, root: ParentNode = document) => [...root.querySelectorAll<T>(sel)];
let backend: TestBackend;

beforeEach(async () => {
  setLocale('en');
  vi.spyOn(console, 'warn').mockImplementation(() => {});
  backend = new TestBackend().install();
  backend.addEntry('maraksrg', 'character', 'Mara Kisaragi', [], { family: [{ relation: 'child', of: 'mother01' }] });
  backend.addEntry('mother01', 'character', 'Rose Kisaragi', [], { family: [{ relation: 'mother', of: 'maraksrg' }, { relation: 'spouse', of: 'gone0001' }] });
  backend.addEntry('pier0001', 'place', 'The Pier');
  backend.addEntry('lorefest', 'lore', 'Lantern festival', [{ text: 'festival', case: 'auto', disabled: false }], { summary: 'Every August.', meta: { category: 'Event', applies_to: 'Shiomi' } });
  backend.addEntry('loreferr', 'lore', 'The ferry stopped in 1978', [{ text: 'last ferry', case: 'auto', disabled: false }], { link: false });
  ui.reset();
  await project.open('/home/me/lantern');
  await codex.load();
  await settle();
});

afterEach(() => {
  cleanup();
  editorSession.reset();
  codex.reset();
  project.info = null;
  ui.reset();
  clearMocks();
  vi.restoreAllMocks();
});

describe('Contents: Lore and the filter (DoD #20)', () => {
  it('a Lore group after Items, its rows tiled with the lore glyph', () => {
    render(CodexSection);
    expect(all(tid('codex-group')).map((g) => g.dataset.kind)).toEqual(['character', 'place', 'lore']);
    const lore = all(tid('codex-row') + '[data-kind="lore"]');
    expect(lore.map((r) => r.dataset.entryId)).toEqual(['lorefest', 'loreferr']);
    expect(q('[data-icon]', lore[0])?.getAttribute('data-icon')).toBe('lore');
  });

  it('pressing a sub-heading shows only that group; Show all brings back the rest; no IPC', async () => {
    render(CodexSection);
    const mark = backend.calls.length;
    const filters = all(tid('codex-filter'));
    expect(filters.map((f) => `${f.dataset.kind}:${f.getAttribute('aria-pressed')}`)).toEqual(['character:false', 'place:false', 'lore:false']);
    expect(q(tid('codex-filter-all'))).toBeNull();
    await fireEvent.click(q(tid('codex-filter') + '[data-kind="lore"]')!);
    expect(all(tid('codex-group')).map((g) => g.dataset.kind)).toEqual(['lore']);
    expect(q(tid('codex-filter') + '[data-kind="lore"]')?.getAttribute('aria-pressed')).toBe('true');
    expect(q(tid('codex-filter') + '[data-kind="lore"]')?.getAttribute('title')).toBe('Show all');
    await fireEvent.click(q(tid('codex-filter-all'))!);
    expect(all(tid('codex-group'))).toHaveLength(3);
    expect(q(tid('codex-filter') + '[data-kind="place"]')?.getAttribute('title')).toBe('Show only Places');
    await fireEvent.click(q(tid('codex-filter') + '[data-kind="place"]')!);
    await fireEvent.click(q(tid('codex-filter') + '[data-kind="place"]')!);
    expect(all(tid('codex-group'))).toHaveLength(3);
    expect(backend.calls.length).toBe(mark);
  });

  it('a project open resets the filter', async () => {
    codex.filter = 'lore';
    codex.reset();
    expect(codex.filter).toBeNull();
  });
});

describe('the Entry desk (DoD #18, #19, #21, #23)', () => {
  const desk = (id: string) => render(EntryFields, { entry: codex.find(id)! });

  it('a lore entry has the switch; turning linking on is one codex_set { link: true }', async () => {
    desk('loreferr');
    await settle();
    const sw = q(tid('entry-link'))!;
    expect(sw.getAttribute('role')).toBe('switch');
    expect(sw.getAttribute('aria-checked')).toBe('false');
    expect(q(tid('appears-off'))?.textContent).toBe('Linking is off for this entry');
    expect(all(tid('appears-row'))).toEqual([]);
    expect(backend.callsOf('mentions')).toEqual([]);
    expect(codex.patterns.some((p) => p.entry_id === 'loreferr')).toBe(false);
    await fireEvent.click(sw);
    await settle();
    expect(backend.callsOf('codex_set')).toEqual([{ id: 'loreferr', patch: { link: true } }]);
    expect(codex.patterns.some((p) => p.entry_id === 'loreferr')).toBe(true);
  });

  it('turning linking off hides Appears in and the patterns', async () => {
    const r = desk('lorefest');
    await settle();
    expect(q(tid('entry-link'))?.getAttribute('aria-checked')).toBe('true');
    expect(q(tid('appears-off'))).toBeNull();
    await fireEvent.click(q(tid('entry-link'))!);
    await settle();
    await r.rerender({ entry: codex.find('lorefest')! });
    expect(q(tid('entry-link'))?.getAttribute('aria-checked')).toBe('false');
    expect(backend.callsOf('codex_set')).toEqual([{ id: 'lorefest', patch: { link: false } }]);
    expect(q(tid('appears-off'))).not.toBeNull();
    expect(codex.patterns.some((p) => p.entry_id === 'lorefest')).toBe(false);
  });

  it('the lore fields carry their labels', async () => {
    desk('lorefest');
    await settle();
    expect(all(tid('entry-field')).map((f) => f.querySelector('label')?.textContent)).toEqual(['Category', 'Applies to']);
  });

  it('"Family…" on characters only', async () => {
    for (const [id, has] of [
      ['maraksrg', true],
      ['pier0001', false],
      ['lorefest', false],
    ] as const) {
      cleanup();
      desk(id);
      await settle();
      expect(!!q(tid('entry-family')), id).toBe(has);
      expect(!!q(tid('entry-link')), id).toBe(id === 'lorefest');
    }
  });

  it('Family… opens the panel with the entry as the person', async () => {
    desk('maraksrg');
    await settle();
    await fireEvent.click(q(tid('entry-family'))!);
    expect(ui.familyPanel?.entry).toBe('maraksrg');
    expect(ui.familyPanel?.person.display).toBe('Mara Kisaragi');
  });

  it('relations: the live links, in file order, as words; a click opens that entry', async () => {
    desk('mother01');
    await settle();
    const rels = all(tid('entry-relation'));
    expect(rels.map((r) => [r.dataset.relation, r.dataset.of, r.textContent])).toEqual([['mother', 'maraksrg', "Mara Kisaragi's mother"]]);
    await fireEvent.click(rels[0]);
    await settle();
    expect(editorSession.activeId).toBe('maraksrg');
  });

  it('a relation follows a rename of the other entry', async () => {
    desk('maraksrg');
    await settle();
    expect(q(tid('entry-relation'))?.textContent).toBe("Rose Kisaragi's child");
    await codex.rename('mother01', 'Rose K.');
    await settle();
    expect(q(tid('entry-relation'))?.textContent).toBe("Rose K.'s child");
  });
});
