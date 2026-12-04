import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { cleanup, fireEvent, render, screen } from '@testing-library/svelte';
import { flushSync, tick } from 'svelte';
import { setLocale } from '../../i18n';
import { ipc, type PlotConfig, type ProjectInfo } from '../../ipc';
import { project } from '../../stores/project.svelte';
import { ui } from '../../stores/ui.svelte';
import StructureSheet from './StructureSheet.svelte';

const settle = async () => {
  for (let i = 0; i < 10; i++) await Promise.resolve();
  await tick();
};

function info(plot: PlotConfig): ProjectInfo {
  return {
    id: 'p0000001',
    title: 'Hoshizora',
    format: 1,
    codex_kinds: [],
    root: '/p',
    lang: 'en',
    targets: { project: null, session: null, unit: 'words' },
    labels: [],
    statuses: [],
    fields: [],
    plotlines: [],
    logline: null,
    synopsis: null,
    plot,
  };
}

let sent: PlotConfig[];

beforeEach(() => {
  setLocale('en');
  sent = [];
  project.info = info({ structure: { template: 'save-the-cat', beats: [] }, columns: [{ id: 'ph3chapr', title: 'Chapter 3', parent: 'root', after: null }] });
  vi.spyOn(ipc, 'plotSet').mockImplementation(async (plot) => {
    sent.push(structuredClone(plot));
    return { ...project.info!, plot };
  });
});
afterEach(() => {
  cleanup();
  project.info = null;
  vi.restoreAllMocks();
  ui.reset();
});

function open(from = 'save-the-cat') {
  const onclose = vi.fn();
  render(StructureSheet, { from, onclose });
  flushSync();
  return onclose;
}

const names = () => screen.getAllByTestId('structure-name').map((e) => (e as HTMLInputElement).value);
const type = async (el: HTMLElement, value: string) => {
  (el as HTMLInputElement).value = value;
  await fireEvent.input(el);
};

describe('StructureSheet', () => {
  it('a modal dialog prefilled from the template, names translated, focus on the first name', () => {
    open();
    const sheet = screen.getByTestId('structure-sheet');
    expect(sheet.getAttribute('role')).toBe('dialog');
    expect(sheet.getAttribute('aria-modal')).toBe('true');
    expect(screen.getAllByTestId('structure-row')).toHaveLength(15);
    expect(names().slice(0, 3)).toEqual(['Opening Image', 'Theme Stated', 'Setup']);
    expect(document.activeElement).toBe(screen.getAllByTestId('structure-name')[0]);
    expect((screen.getAllByTestId('structure-end')[0] as HTMLInputElement).value).toBe('1');
    expect((screen.getAllByTestId('structure-end')[1] as HTMLInputElement).value).toBe('');
  });

  it('add a beat and Save: one plot_set with the custom beats (template ids kept, the new one slugged), columns kept', async () => {
    const onclose = open();
    await fireEvent.click(screen.getByTestId('structure-add'));
    await settle();
    const rows = screen.getAllByTestId('structure-row');
    expect(rows).toHaveLength(16);
    expect(document.activeElement).toBe(screen.getAllByTestId('structure-name')[15]);
    await type(screen.getAllByTestId('structure-name')[15], 'The twist');
    await type(screen.getAllByTestId('structure-at')[15], '62,5');
    await type(screen.getAllByTestId('structure-end')[15], '70');
    await fireEvent.click(screen.getByTestId('structure-save'));
    await settle();
    expect(sent).toHaveLength(1);
    const s = sent[0];
    expect(s.columns).toEqual([{ id: 'ph3chapr', title: 'Chapter 3', parent: 'root', after: null }]);
    expect(s.structure?.template).toBe('custom');
    expect(s.structure?.beats[0]).toEqual({ id: 'opening-image', name: 'Opening Image', at: 0, end: 1 });
    expect(s.structure?.beats[15]).toEqual({ id: 'the-twist', name: 'The twist', at: 62.5, end: 70 });
    expect(onclose).toHaveBeenCalledTimes(1);
  });

  for (const [what, fill, message] of [
    ['a blank name', async () => {}, 'Each beat needs a name.'],
    ['140', async () => {
      await type(screen.getAllByTestId('structure-name').at(-1)!, 'Too late');
      await type(screen.getAllByTestId('structure-at').at(-1)!, '140');
    }, 'A position is a number from 0 to 100.'],
    ['an end before its start', async () => {
      await type(screen.getAllByTestId('structure-name').at(-1)!, 'Backwards');
      await type(screen.getAllByTestId('structure-at').at(-1)!, '50');
      await type(screen.getAllByTestId('structure-end').at(-1)!, '40');
    }, "The end can't come before the start."],
  ] as const) {
    it(`${what}: the alert, the field marked, nothing written`, async () => {
      const onclose = open();
      await fireEvent.click(screen.getByTestId('structure-add'));
      await settle();
      await fill();
      await fireEvent.click(screen.getByTestId('structure-save'));
      await settle();
      const err = screen.getByTestId('structure-error');
      expect(err.getAttribute('role')).toBe('alert');
      expect(err.textContent).toBe(message);
      expect(document.activeElement?.getAttribute('aria-invalid')).toBe('true');
      expect(sent).toEqual([]);
      expect(onclose).not.toHaveBeenCalled();
    });
  }

  it('no rows left: "Add at least one beat"', async () => {
    open('seven-point');
    for (let i = 0; i < 7; i++) await fireEvent.click(screen.getAllByTestId('structure-remove')[0]);
    await settle();
    expect(screen.queryAllByTestId('structure-row')).toHaveLength(0);
    await fireEvent.click(screen.getByTestId('structure-save'));
    await settle();
    expect(screen.getByTestId('structure-error').textContent).toBe('Add at least one beat.');
    expect(sent).toEqual([]);
  });

  it('a current custom structure prefills the rows (its ids kept)', () => {
    project.info = info({ structure: { template: 'custom', beats: [{ id: 'hook', name: 'Hook', at: 0, end: null }, { id: 'twist', name: 'The twist', at: 62.5, end: 70 }] }, columns: [] });
    open('custom');
    expect(names()).toEqual(['Hook', 'The twist']);
    expect((screen.getAllByTestId('structure-at')[1] as HTMLInputElement).value).toBe('62.5');
  });

  it('custom beats kept from before a switch to another template prefill the rows, as "Custom" (review fix)', () => {
    project.info = info({ structure: { template: 'save-the-cat', beats: [] }, columns: [], custom_beats: [{ id: 'hook', name: 'Hook', at: 0, end: null }, { id: 'twist', name: 'The twist', at: 62.5, end: 70 }] });
    open('save-the-cat');
    expect(names()).toEqual(['Hook', 'The twist']);
    expect(screen.getByTestId('structure-from').getAttribute('data-value')).toBe('custom');
  });

  it('Tab from the last control wraps to the first, Shift+Tab from the first to the last: the focus stays in the sheet (DoD #15)', async () => {
    open('seven-point');
    const sheet = screen.getByTestId('structure-sheet');
    const tabbables = () => [...sheet.querySelectorAll<HTMLElement>('button:not(:disabled), input')];
    const first = tabbables()[0];
    const last = tabbables().at(-1)!;
    expect(first).toBe(screen.getByTestId('structure-from'));
    expect(last).toBe(screen.getByTestId('structure-save'));
    last.focus();
    await fireEvent.keyDown(last, { key: 'Tab' });
    expect(document.activeElement).toBe(first);
    await fireEvent.keyDown(first, { key: 'Tab', shiftKey: true });
    expect(document.activeElement).toBe(last);
    const mid = screen.getAllByTestId('structure-at')[2];
    mid.focus();
    expect(await fireEvent.keyDown(mid, { key: 'Tab' })).toBe(true);
    expect(sheet.contains(document.activeElement)).toBe(true);
  });

  it('Esc and Cancel close with nothing written', async () => {
    let onclose = open();
    await fireEvent.keyDown(screen.getByTestId('structure-sheet'), { key: 'Escape' });
    expect(onclose).toHaveBeenCalledTimes(1);
    cleanup();
    onclose = open();
    await fireEvent.click(screen.getByTestId('structure-cancel'));
    expect(onclose).toHaveBeenCalledTimes(1);
    expect(sent).toEqual([]);
  });
});
