import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { cleanup, fireEvent, render } from '@testing-library/svelte';
import { tick } from 'svelte';
import { clearMocks } from '@tauri-apps/api/mocks';
import '../lib/test/dom';
import '../lib/test/resize-observer';
import { TestBackend } from '../lib/test/mock-adapter';
import { setLocale } from '../lib/i18n';
import { binder } from '../lib/stores/binder.svelte';
import { codex } from '../lib/stores/codex.svelte';
import { editorSession } from '../lib/stores/editorSession.svelte';
import { project } from '../lib/stores/project.svelte';
import { ui } from '../lib/stores/ui.svelte';
import Plan from './Plan.svelte';

const settle = async () => {
  for (let i = 0; i < 12; i++) await Promise.resolve();
  await tick();
};
const q = <T extends HTMLElement = HTMLElement>(sel: string, root: ParentNode = document) => root.querySelector<T>(sel);
const all = <T extends HTMLElement = HTMLElement>(sel: string, root: ParentNode = document) => [...root.querySelectorAll<T>(sel)];
const tid = (id: string) => `[data-testid="${id}"]`;
let backend: TestBackend;
const since = (mark: number) => backend.calls.slice(mark).map((c) => c.cmd);

async function typeInto(el: HTMLElement, text: string) {
  el.focus();
  (el as HTMLInputElement).value = text;
  await fireEvent.input(el);
}
const press = (el: HTMLElement, key: string, init: KeyboardEventInit = {}) => fireEvent.keyDown(el, { key, ...init });

async function open() {
  render(Plan);
  await settle();
}
const step = () => Number(q(tid('plan-view'))?.dataset.step);
const states = () => all(tid('plan-step')).map((b) => `${b.dataset.step}:${b.dataset.state}:${b.querySelector(tid('plan-step-count'))?.textContent ?? ''}`);

beforeEach(async () => {
  setLocale('en');
  vi.spyOn(console, 'debug').mockImplementation(() => {});
  vi.spyOn(console, 'warn').mockImplementation(() => {});
  backend = new TestBackend().install();
  backend.addEntry('mara0001', 'character', 'Mara Kisaragi', [], { summary: 'Back for Obon.', meta: { age: '34', role: 'Protagonist' } });
  backend.addEntry('kai00001', 'character', 'Kai Asano', [{ text: 'Kai', case: 'auto', disabled: false }], { meta: { age: '35', role: '' } });
  backend.addEntry('pier0001', 'place', 'The Pier', [], { summary: 'Wood.' });
  ui.reset();
  await project.open('/home/me/lantern');
  await codex.load();
  await settle();
});

afterEach(() => {
  cleanup();
  editorSession.reset();
  binder.reset();
  codex.reset();
  project.info = null;
  ui.reset();
  clearMocks();
  vi.restoreAllMocks();
});

describe('Plan view: the rail and moving (DoD #8)', () => {
  it('opens on the first step not done, with the rail states and counts; no IPC', async () => {
    const mark = backend.calls.length;
    await open();
    const main = q(tid('plan-view'))!;
    expect(main.tagName).toBe('SECTION');
    expect(main.dataset.page).toBe('plan');
    expect(step()).toBe(1);
    expect(states()).toEqual(['1:empty:', '2:empty:', '3:partial:1 of 2', '4:empty:0 of 2', '5:partial:1 of 2', '6:done:4 scenes', '7:empty:0 of 4']);
    expect(q(tid('plan-step') + '[aria-current="step"]')?.dataset.step).toBe('1');
    expect(q(tid('plan-panel'))?.getAttribute('role')).toBe('region');
    expect(q(tid('plan-panel-title'))?.textContent).toBe('One sentence');
    expect(q(tid('plan-rail'))?.tagName).toBe('NAV');
    expect(document.activeElement).toBe(q(tid('plan-logline')));
    expect(since(mark)).toEqual([]);
  });

  it('opens on step 3 when the book is written', async () => {
    await backend.call('book_set', { patch: { logline: 'A woman waits.', synopsis: 'One paragraph.' } });
    await project.open('/home/me/lantern');
    await codex.load();
    await open();
    expect(step()).toBe(3);
  });

  it('Next, Back and a rail click move; aria-current follows, the keys on the first field; no IPC', async () => {
    await open();
    const mark = backend.calls.length;
    await fireEvent.click(q(tid('plan-next'))!);
    await settle();
    expect(step()).toBe(2);
    expect(q(tid('plan-panel'))?.dataset.step).toBe('2');
    expect(q(tid('plan-step') + '[aria-current="step"]')?.dataset.step).toBe('2');
    expect(document.activeElement).toBe(q(tid('plan-synopsis')));
    expect(q(tid('plan-announce'))?.textContent).toBe('Step 2 of 7: One paragraph');
    await fireEvent.click(all(tid('plan-step'))[3]);
    await settle();
    expect(step()).toBe(4);
    expect(document.activeElement).toBe(all(tid('plan-folder-synopsis'))[0]);
    await fireEvent.click(q(tid('plan-back'))!);
    await settle();
    expect(step()).toBe(3);
    expect(document.activeElement).toBe(all(tid('plan-character-summary'))[0]);
    expect(since(mark)).toEqual([]);
  });

  it('step 7 Next reads "Back to the grid" and opens Plot; plan-close too', async () => {
    await open();
    await fireEvent.click(all(tid('plan-step'))[6]);
    await settle();
    expect(q(tid('plan-next'))?.textContent?.trim()).toBe('Back to the grid');
    const seq = ui.plotShowSeq;
    await fireEvent.click(q(tid('plan-next'))!);
    expect(ui.view).toBe('plot');
    expect(ui.plotShowSeq).toBe(seq + 1);
    ui.view = 'plan';
    await fireEvent.click(q(tid('plan-close'))!);
    expect(ui.view).toBe('plot');
  });

  it('the rail is one Tab stop; ↑/↓ move between its steps', async () => {
    await open();
    const steps = all(tid('plan-step'));
    expect(steps.map((s) => s.tabIndex)).toEqual([0, -1, -1, -1, -1, -1, -1]);
    steps[0].focus();
    await press(steps[0], 'ArrowDown');
    expect(document.activeElement).toBe(steps[1]);
    await press(steps[1], 'End');
    expect(document.activeElement).toBe(steps[6]);
  });
});

describe('Plan view: steps 1 and 2 (DoD #9)', () => {
  it('Enter commits one book_set { logline }; the project info follows; the words count', async () => {
    await open();
    const field = q(tid('plan-logline'))!;
    await typeInto(field, 'A woman waits for a ferry that stopped running.');
    expect(q(tid('plan-logline-words'))?.textContent).toBe('9 words');
    const mark = backend.calls.length;
    await press(field, 'Enter');
    await settle();
    expect(backend.calls.slice(mark).map((c) => [c.cmd, c.args])).toEqual([['book_set', { patch: { logline: 'A woman waits for a ferry that stopped running.' } }]]);
    expect(project.info?.logline).toBe('A woman waits for a ferry that stopped running.');
    await fireEvent.blur(field);
    await settle();
    expect(since(mark)).toEqual(['book_set']);
  });

  it('blur commits; Esc reverts with nothing sent; an IME Enter never commits', async () => {
    await open();
    const field = q<HTMLTextAreaElement>(tid('plan-logline'))!;
    const mark = backend.calls.length;
    await typeInto(field, 'Draft one');
    await press(field, 'Escape');
    await settle();
    expect(field.value).toBe('');
    await fireEvent.blur(field);
    await settle();
    expect(since(mark)).toEqual([]);
    await typeInto(field, 'Typed with an IME');
    await press(field, 'Enter', { isComposing: true });
    await settle();
    expect(since(mark)).toEqual([]);
    await fireEvent.blur(field);
    await settle();
    expect(backend.callsOf('book_set').at(-1)).toEqual({ patch: { logline: 'Typed with an IME' } });
    expect(since(mark)).toEqual(['book_set']);
  });

  it('line breaks become spaces', async () => {
    await open();
    const field = q<HTMLTextAreaElement>(tid('plan-logline'))!;
    await typeInto(field, 'Line one\nline two');
    expect(field.value).toBe('Line one line two');
    await fireEvent.blur(field);
    await settle();
    expect(backend.callsOf('book_set')).toEqual([{ patch: { logline: 'Line one line two' } }]);
  });

  it('a busy keeps the draft and the next blur tries again', async () => {
    await open();
    const field = q<HTMLTextAreaElement>(tid('plan-logline'))!;
    backend.bookQueue.push({ kind: 'busy', message: 'busy' });
    await typeInto(field, 'Kept through a busy file');
    await fireEvent.blur(field);
    await settle();
    expect(field.value).toBe('Kept through a busy file');
    expect(project.info?.logline).toBeNull();
    await fireEvent.blur(field);
    await settle();
    expect(backend.callsOf('book_set')).toHaveLength(2);
    expect(project.info?.logline).toBe('Kept through a busy file');
  });

  it('a value from outside refreshes the field unless a draft is being typed', async () => {
    await open();
    const field = q<HTMLTextAreaElement>(tid('plan-logline'))!;
    project.info = { ...project.info!, logline: 'From another device.' };
    await settle();
    expect(field.value).toBe('From another device.');
    await typeInto(field, 'Mine');
    project.info = { ...project.info!, logline: 'Again from outside.' };
    await settle();
    expect(field.value).toBe('Mine');
  });

  it('a draft is kept when the view goes away mid-edit (Ctrl+5)', async () => {
    await open();
    await typeInto(q(tid('plan-logline'))!, 'Typed, then Ctrl+5');
    cleanup();
    await settle();
    expect(backend.callsOf('book_set')).toEqual([{ patch: { logline: 'Typed, then Ctrl+5' } }]);
  });

  it('step 2 shows the sentence and writes synopsis', async () => {
    await backend.call('book_set', { patch: { logline: 'A woman waits.' } });
    await project.open('/home/me/lantern');
    await open();
    await fireEvent.click(all(tid('plan-step'))[1]);
    await settle();
    expect(q(tid('plan-ref'))?.textContent).toBe('A woman waits.');
    const field = q(tid('plan-synopsis'))!;
    await typeInto(field, 'Mara comes home.');
    await press(field, 'Enter');
    await settle();
    expect(backend.callsOf('book_set')).toEqual([{ patch: { synopsis: 'Mara comes home.' } }]);
  });
});

describe('Plan view: steps 3–7 (DoD #10–#14)', () => {
  const go = async (n: number) => {
    await open();
    await fireEvent.click(all(tid('plan-step'))[n - 1]);
    await settle();
  };

  it('step 3: one row per character; a summary commit is one codex_set; Add a character makes one and focuses its summary', async () => {
    await go(3);
    expect(all(tid('plan-character')).map((r) => r.dataset.entryId)).toEqual(['kai00001', 'mara0001']);
    const sum = q(tid('plan-character') + '[data-entry-id="kai00001"] ' + tid('plan-character-summary'))!;
    const mark = backend.calls.length;
    await typeInto(sum, 'Left Shiomi in 1978.');
    await fireEvent.blur(sum);
    await settle();
    expect(backend.calls.slice(mark).map((c) => [c.cmd, c.args])).toEqual([['codex_set', { id: 'kai00001', patch: { summary: 'Left Shiomi in 1978.' } }]]);
    const add = q(tid('plan-character-add'))!;
    await typeInto(add, 'Ren');
    await press(add, 'Enter');
    await settle();
    await settle();
    expect(backend.callsOf('codex_create').at(-1)).toEqual({ kind: 'character', customKind: null, title: 'Ren', aliases: [], template: null });
    const ren = all(tid('plan-character')).find((r) => r.querySelector(tid('plan-character-name'))?.textContent === 'Ren')!;
    expect(document.activeElement).toBe(ren.querySelector(tid('plan-character-summary')));
  });

  it('step 3: Family… opens the family panel with the entry as the person', async () => {
    await go(3);
    const btn = q(tid('plan-character') + '[data-entry-id="mara0001"] ' + tid('plan-character-family'))!;
    await fireEvent.click(btn);
    expect(ui.familyPanel?.entry).toBe('mara0001');
    expect(ui.familyPanel?.person.parts.map((p) => [p.kind, p.text])).toEqual([
      ['given', 'Mara'],
      ['family', 'Kisaragi'],
    ]);
    expect(ui.familyPanel?.opener).toBe(btn);
  });

  it('step 4: folders in pre-order with depth; a commit is one doc_set_meta; Enter moves on; Add a chapter', async () => {
    await go(4);
    expect(all(tid('plan-folder')).map((f) => `${f.dataset.id}:${f.dataset.depth}`)).toEqual(['ch1:0', 'ch2:0']);
    const [a, b] = all(tid('plan-folder-synopsis'));
    const mark = backend.calls.length;
    await typeInto(a, 'The festival night.');
    await press(a, 'Enter');
    await settle();
    expect(document.activeElement).toBe(b);
    expect(backend.calls.slice(mark).map((c) => [c.cmd, c.args])).toEqual([['doc_set_meta', { id: 'ch1', patch: { synopsis: 'The festival night.' } }]]);
    const add = q(tid('plan-folder-add'))!;
    await typeInto(add, 'Chapter 3');
    await press(add, 'Enter');
    await settle();
    await settle();
    const created = backend.calls.filter((c) => c.cmd === 'node_create').at(-1)!;
    expect(created.args).toEqual({ parent: 'root0000', kind: 'folder', title: 'Chapter 3', index: null, template: null });
    const last = all(tid('plan-folder')).at(-1)!;
    expect(document.activeElement).toBe(last.querySelector(tid('plan-folder-synopsis')));
  });

  it('step 5: one box per meta key; a commit is one doc_set_meta; tabbing through sends nothing; clearing writes ""', async () => {
    await go(5);
    const kai = q(tid('plan-chart') + '[data-entry-id="kai00001"]')!;
    expect(all(tid('plan-chart-field'), kai).map((f) => f.dataset.key)).toEqual(['age', 'role']);
    const mark = backend.calls.length;
    for (const f of all(tid('plan-chart-field'))) {
      f.focus();
      await fireEvent.blur(f);
    }
    await settle();
    expect(since(mark)).toEqual([]);
    const role = q(tid('plan-chart-field') + '[data-key="role"]', kai)!;
    await typeInto(role, 'Ferry mechanic');
    await press(role, 'Enter');
    await settle();
    expect(backend.calls.slice(mark).map((c) => [c.cmd, c.args])).toEqual([['doc_set_meta', { id: 'kai00001', patch: { meta: { role: 'Ferry mechanic' } } }]]);
    await typeInto(role, '');
    await fireEvent.blur(role);
    await settle();
    expect(backend.calls.at(-1)?.args).toEqual({ id: 'kai00001', patch: { meta: { role: '' } } });
  });

  it('step 5 with no character: the empty state links to step 3', async () => {
    backend.mock.externalCodexEdit('codex/characters/Mara Kisaragi.md', null);
    backend.mock.externalCodexEdit('codex/characters/Kai Asano.md', null);
    backend.mock.externalCodexEdit('codex/places/The Pier.md', null);
    await codex.load();
    await go(5);
    expect(q(tid('plan-empty'))?.dataset.step).toBe('5');
    await fireEvent.click(q(tid('plan-empty') + ' button')!);
    await settle();
    expect(step()).toBe(3);
  });

  it('step 6: groups as the grid columns; a retitle renames the scene file; the POV Select sends one doc_set_meta', async () => {
    await go(6);
    expect(all(tid('plan-scene-group')).map((g) => `${g.dataset.folder}:${all(tid('plan-scene'), g).map((s) => s.dataset.id)}`)).toEqual(['root0000:s4', 'ch1:s1,s2', 'ch2:s3']);
    expect(q(tid('plan-scene-group-title'))?.textContent).toBe('Loose scenes');
    const title = q(tid('plan-scene') + '[data-id="s1"] ' + tid('plan-scene-title'))!;
    const mark = backend.calls.length;
    await typeInto(title, 'Platform at Dusk');
    await press(title, 'Enter');
    await settle();
    expect(backend.calls.slice(mark).map((c) => [c.cmd, c.args])).toEqual([
      ['node_rename', { id: 's1', title: 'Platform at Dusk' }],
      ['node_rename_file', { id: 's1' }],
    ]);
    const pov = q(tid('plan-scene') + '[data-id="s1"] ' + tid('plan-scene-pov'))!;
    expect(pov.dataset.value).toBe('none');
    await fireEvent.click(pov);
    await settle();
    const opt = all(tid('plan-scene-pov-option')).find((o) => o.dataset.value === 'kai00001')!;
    await fireEvent.click(opt);
    await settle();
    expect(backend.calls.at(-1)).toEqual({ cmd: 'doc_set_meta', args: { id: 's1', patch: { meta: { pov: 'kai00001' } } } });
    expect(q(tid('plan-scene') + '[data-id="s1"] ' + tid('plan-scene-pov'))?.dataset.value).toBe('kai00001');
  });

  it('step 6: a POV written as a name shows its character', async () => {
    backend.editMetaOnDisk('s2', { meta: { pov: 'Kai' } });
    await binder.refresh();
    await go(6);
    const pov = q(tid('plan-scene') + '[data-id="s2"] ' + tid('plan-scene-pov'))!;
    expect(pov.dataset.value).toBe('kai00001');
    expect(pov.textContent?.trim()).toBe('Kai Asano');
  });

  it('step 6: three titles typed fast land in order, the box stays focused and empty', async () => {
    await go(6);
    const add = all(tid('plan-scene-add'))[1];
    for (const t of ['The pier at night', 'Second', 'Third']) {
      await typeInto(add, t);
      await press(add, 'Enter');
      expect((add as HTMLInputElement).value).toBe('');
      expect(document.activeElement).toBe(add);
    }
    for (let i = 0; i < 5; i++) await settle();
    expect(backend.callsOf('node_create').map((a) => [a.parent, a.title, a.meta])).toEqual([
      ['ch1', 'The pier at night', { status: 'idea' }],
      ['ch1', 'Second', { status: 'idea' }],
      ['ch1', 'Third', { status: 'idea' }],
    ]);
    const ch1 = q(tid('plan-scene-group') + '[data-folder="ch1"]')!;
    expect(all(tid('plan-scene-title'), ch1).map((i) => (i as HTMLInputElement).value)).toEqual(['Platform', 'Lanterns', 'The pier at night', 'Second', 'Third']);
  });

  it('step 7: one note per scene in binder order; a commit is one doc_set_meta { synopsis }', async () => {
    await go(7);
    expect(all(tid('plan-note')).map((n) => n.dataset.id)).toEqual(['s4', 's1', 's2', 's3']);
    const syn = q(tid('plan-note') + '[data-id="s2"] ' + tid('plan-note-synopsis'))!;
    const mark = backend.calls.length;
    await typeInto(syn, 'Lanterns drift.');
    await fireEvent.blur(syn);
    await settle();
    expect(backend.calls.slice(mark).map((c) => [c.cmd, c.args])).toEqual([['doc_set_meta', { id: 's2', patch: { synopsis: 'Lanterns drift.' } }]]);
    expect(binder.find('s2')?.node.synopsis).toBe('Lanterns drift.');
  });

  it('in Indonesian: the step names and the add box', async () => {
    setLocale('id');
    await go(6);
    expect(all(tid('plan-step-name')).map((n) => n.textContent)).toEqual(['Satu kalimat', 'Satu paragraf', 'Tokoh', 'Satu halaman', 'Lembar tokoh', 'Daftar adegan', 'Catatan adegan']);
    expect(q(tid('plan-scene-add'))?.getAttribute('placeholder')).toBe('Tambah adegan');
  });
});
