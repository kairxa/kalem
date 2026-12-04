import { afterEach, describe, expect, it, vi } from 'vitest';
import { cleanup, fireEvent, render, screen } from '@testing-library/svelte';
import { tick } from 'svelte';
import { setLocale } from '../../i18n';
import { formatIsoDate, isoOfDate } from '../../i18n/dates';
import type { FieldDef, JsonValue } from '../../ipc';
import FieldControl from '../inspector/FieldControl.svelte';

const def: FieldDef = { key: 'revised_on', name: 'Revised on', type: 'date', options: [], reserved: false };

const settle = async () => {
  for (let i = 0; i < 6; i++) await Promise.resolve();
  await tick();
};

function setup(value: JsonValue | undefined = '2026-10-20', onkey?: (k: string) => void) {
  const oncommit = vi.fn(async (_v: unknown) => true);
  render(FieldControl, { props: { def, value, inputId: 'f', label: 'Revised on', oncommit, onkey } });
  const box = screen.getByTestId<HTMLInputElement>('inspector-input');
  const toggle = screen.getByTestId('date-picker-toggle');
  return { oncommit, box, toggle };
}

const picker = () => screen.queryByTestId('date-picker');
const day = (iso: string) => document.querySelector<HTMLElement>(`[data-testid="date-day"][data-date="${iso}"]`)!;
const key = async (k: string, init: KeyboardEventInit = {}) => {
  await fireEvent.keyDown(document.activeElement!, { key: k, ...init });
  await settle();
};

afterEach(() => {
  cleanup();
  setLocale('en');
});

describe('DateInput', () => {
  it('is a text box showing the stored day in the UI language, with the ISO alongside', async () => {
    const { box } = setup();
    expect(box.type).toBe('text');
    expect(box.value).toBe('20 Oct 2026');
    expect(box.dataset.dateIso).toBe('2026-10-20');
    setLocale('id');
    await settle();
    expect(box.value).toBe('20 Okt 2026');
  });

  it('commits a typed day-first date on Enter, once; Esc reverts', async () => {
    const { box, oncommit } = setup();
    await fireEvent.focus(box);
    await fireEvent.input(box, { target: { value: '5.11.2026' } });
    await fireEvent.keyDown(box, { key: 'Escape' });
    expect(box.value).toBe('20 Oct 2026');
    await fireEvent.input(box, { target: { value: '5 Nov 2026' } });
    await fireEvent.keyDown(box, { key: 'Enter' });
    await settle();
    expect(oncommit.mock.calls).toEqual([['2026-11-05']]);
  });

  it('opens a month view on the stored day; arrows move by day, PageUp/PageDown by month, Enter picks', async () => {
    const { toggle, box, oncommit } = setup();
    expect(toggle.getAttribute('aria-expanded')).toBe('false');
    await fireEvent.click(toggle);
    await settle();
    const dialog = picker()!;
    expect(dialog.getAttribute('role')).toBe('dialog');
    expect(toggle.getAttribute('aria-expanded')).toBe('true');
    expect(dialog.textContent).toContain('October 2026');
    expect([...dialog.querySelectorAll('th')].map((th) => th.textContent?.trim())).toEqual(['Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat', 'Sun']);
    expect(document.activeElement).toBe(day('2026-10-20'));
    expect(day('2026-10-20').getAttribute('aria-selected')).toBe('true');
    expect(day('2026-10-21').getAttribute('aria-selected')).toBe('false');
    await key('ArrowRight');
    expect(document.activeElement).toBe(day('2026-10-21'));
    await key('ArrowDown');
    expect(document.activeElement).toBe(day('2026-10-28'));
    await key('ArrowLeft');
    await key('ArrowUp');
    expect(document.activeElement).toBe(day('2026-10-20'));
    await key('PageDown');
    expect(dialog.textContent).toContain('November 2026');
    expect(document.activeElement).toBe(day('2026-11-20'));
    await key('PageUp');
    await key('PageUp');
    expect(document.activeElement).toBe(day('2026-09-20'));
    await key('Enter');
    expect(picker()).toBeNull();
    expect(oncommit.mock.calls).toEqual([['2026-09-20']]);
    expect(box.value).toBe(formatIsoDate('2026-09-20'));
    expect(document.activeElement).toBe(box);
  });

  it('Esc closes the month view, gives focus back to its button and writes nothing', async () => {
    const outer = vi.fn();
    window.addEventListener('keydown', outer);
    const { toggle, oncommit } = setup();
    await fireEvent.click(toggle);
    await settle();
    await key('ArrowRight');
    await key('Escape');
    window.removeEventListener('keydown', outer);
    expect(picker()).toBeNull();
    expect(document.activeElement).toBe(toggle);
    expect(oncommit).not.toHaveBeenCalled();
    expect(outer).not.toHaveBeenCalled();
  });

  it('prev/next change the month; a click picks a day; Today and Clear', async () => {
    const { toggle, oncommit } = setup(null);
    await fireEvent.click(toggle);
    await settle();
    const now = new Date();
    const title = new Intl.DateTimeFormat('en-GB', { month: 'long', year: 'numeric' }).format(now);
    expect(picker()!.textContent).toContain(title);
    await fireEvent.click(screen.getByTestId('date-next'));
    await fireEvent.click(screen.getByTestId('date-prev'));
    await fireEvent.click(screen.getByTestId('date-prev'));
    await settle();
    const before = new Intl.DateTimeFormat('en-GB', { month: 'long', year: 'numeric' }).format(new Date(now.getFullYear(), now.getMonth() - 1, 1));
    expect(picker()!.textContent).toContain(before);
    await fireEvent.click(screen.getByTestId('date-today'));
    await settle();
    expect(oncommit.mock.calls.at(-1)).toEqual([isoOfDate(now)]);
    await fireEvent.click(toggle);
    await settle();
    const first = screen.getAllByTestId('date-day').find((d) => d.dataset.date?.endsWith('-15'))!;
    await fireEvent.click(first);
    await settle();
    expect(oncommit.mock.calls.at(-1)).toEqual([first.dataset.date]);
  });

  it('Clear empties the field', async () => {
    const { toggle, oncommit, box } = setup();
    await fireEvent.click(toggle);
    await settle();
    await fireEvent.click(screen.getByTestId('date-clear'));
    await settle();
    expect(oncommit.mock.calls).toEqual([[null]]);
    expect(box.value).toBe('');
  });

  it('a pointer outside closes it; Alt+↓ in the box opens it', async () => {
    const { box, toggle } = setup();
    await fireEvent.click(toggle);
    await settle();
    await fireEvent.pointerDown(document.body);
    await settle();
    expect(picker()).toBeNull();
    box.focus();
    await fireEvent.keyDown(box, { key: 'ArrowDown', altKey: true });
    await settle();
    expect(picker()).not.toBeNull();
  });

  it('names months and weekdays in Indonesian, Sunday first', async () => {
    setLocale('id');
    const { toggle } = setup();
    await fireEvent.click(toggle);
    await settle();
    expect(picker()!.textContent).toContain('Oktober 2026');
    const heads = [...picker()!.querySelectorAll('th')];
    expect(heads[0].getAttribute('abbr')).toBe('Minggu');
    expect(screen.getByTestId('date-today').textContent?.trim()).toBe('Hari ini');
  });

  it('in a cell editor, a pick ends the edit like Enter', async () => {
    const onkey = vi.fn();
    const { toggle } = setup('2026-10-20', onkey);
    await fireEvent.click(toggle);
    await settle();
    await key('ArrowRight');
    await key('Enter');
    expect(onkey).toHaveBeenCalledWith('enter');
  });
});
