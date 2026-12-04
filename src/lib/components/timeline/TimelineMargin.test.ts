import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { cleanup, fireEvent, render } from '@testing-library/svelte';
import { tick } from 'svelte';
import { clearMocks } from '@tauri-apps/api/mocks';
import '../../test/dom';
import '../../test/resize-observer';
import { TestBackend } from '../../test/mock-adapter';
import { setLocale } from '../../i18n';
import { ipc } from '../../ipc';
import type { CalendarConfig } from '../../ipc/types/CalendarConfig';
import { binder } from '../../stores/binder.svelte';
import { editorSession } from '../../stores/editorSession.svelte';
import { project } from '../../stores/project.svelte';
import { timeline } from '../../stores/timeline.svelte';
import { ui } from '../../stores/ui.svelte';
import TimelineMargin from './TimelineMargin.svelte';

let backend: TestBackend;
const settle = async () => {
  for (let i = 0; i < 20; i++) await Promise.resolve();
  await tick();
};
const tid = (id: string) => document.querySelector<HTMLInputElement>(`[data-testid="${id}"]`)!;
const dayInput = () => document.querySelector<HTMLInputElement>('[data-testid="timeline-ledger-day"]')!;

function deferred(): { promise: Promise<void>; release: () => void } {
  let release = () => {};
  const promise = new Promise<void>((r) => (release = r));
  return { promise, release };
}

async function addEvent(title: string, when: string, whenEnd: string | null = null): Promise<string> {
  const id = await timeline.createEvent({ id: '', title, when, when_end: whenEnd, circa: false, plotlines: [], participants: [], location: null, notes: null, is_memory: false });
  return id!;
}

async function change(el: HTMLInputElement, value: string) {
  el.value = value;
  await fireEvent.input(el);
  await fireEvent.change(el);
}

function show() {
  return render(TimelineMargin, { props: { snap: timeline.snap!, plotlines: [], onselect: (id: string | null) => (timeline.selected = id) } });
}

beforeEach(async () => {
  setLocale('en');
  vi.spyOn(console, 'debug').mockImplementation(() => {});
  vi.spyOn(console, 'warn').mockImplementation(() => {});
  backend = new TestBackend().install();
  ui.reset();
  timeline.reset();
  await project.open('/home/me/lantern');
  await timeline.load();
});

afterEach(() => {
  cleanup();
  timeline.reset();
  editorSession.reset();
  binder.reset();
  project.info = null;
  clearMocks();
  vi.restoreAllMocks();
});

async function twelveByThirty(): Promise<CalendarConfig> {
  const custom = (await ipc.timelinePresets()).find((c) => c.name === '12 × 30 days')!;
  return { system: 'custom', anchor: null, custom };
}

describe('the Date Ledger and the calendar', () => {
  it('switching the calendar rebuilds the date fields in the new calendar', async () => {
    const id = await addEvent('Storm', '1989-08-14');
    timeline.selected = id;
    const view = show();
    await settle();
    expect(tid('timeline-ledger-when').value).toBe('1989');
    expect(dayInput().value).toBe('14');
    await timeline.setCalendar(await twelveByThirty(), null);
    await view.rerender({ snap: timeline.snap! });
    await settle();
    const parts = timeline.item(id)!.parts!;
    expect(parts.year).not.toBe(1989);
    expect(tid('timeline-ledger-when').value).toBe(String(parts.year));
    expect(dayInput().value).toBe(String(parts.day));
    const day = timeline.item(id)!.start.day;
    const next = parts.day < 30 ? parts.day + 1 : parts.day - 1;
    await change(dayInput(), String(next));
    await settle();
    expect(timeline.item(id)!.start.day).toBe(day + (next - parts.day));
  });

  it('a date composed in the old calendar is dropped when the calendar changes mid-flight', async () => {
    const id = await addEvent('Storm', '1989-08-14');
    timeline.selected = id;
    await timeline.setCalendar(await twelveByThirty(), null);
    const view = show();
    await settle();
    const customYear = tid('timeline-ledger-when').value;
    expect(customYear).not.toBe('1989');
    const gate = deferred();
    backend.holds.set('timeline_compose', gate.promise);
    await change(dayInput(), '3');
    await settle();
    await timeline.setCalendar({ system: 'gregorian', anchor: null, custom: null }, null);
    await view.rerender({ snap: timeline.snap! });
    await settle();
    expect(tid('timeline-ledger-when').value).toBe('1989');
    const before = backend.callsOf('timeline_event_update').length;
    gate.release();
    backend.holds.delete('timeline_compose');
    await settle();
    expect(backend.callsOf('timeline_event_update').length).toBe(before);
    expect(timeline.item(id)!.when).toBe('1989-08-14');
  });
});

describe('the Date Ledger and the selection', () => {
  it('an end date still being read lands on the slip it was typed for', async () => {
    const a = await addEvent('Storm', '1989-08-14', '1989-08-20');
    const b = await addEvent('Calm', '1990-01-01');
    timeline.selected = a;
    show();
    await settle();
    const gate = deferred();
    backend.holds.set('timeline_compose', gate.promise);
    await change(tid('timeline-ledger-end'), '1990');
    await settle();
    timeline.selected = b;
    await settle();
    gate.release();
    backend.holds.delete('timeline_compose');
    await settle();
    await vi.waitFor(() => expect(timeline.item(a)!.when_end).toBe('1990-08-20'));
    expect(timeline.item(b)!.when_end).toBeNull();
    expect(backend.callsOf('timeline_event_update').map((c) => c.id)).toEqual([a]);
  });
});

describe('the Date Ledger and a refused save', () => {
  it('a preview still in flight never covers the reason a save was refused', async () => {
    const id = await addEvent('Storm', '1989-08-14', '1989-08-20');
    timeline.selected = id;
    show();
    await settle();
    const real = ipc.timelineCompose;
    const live = deferred();
    let first = true;
    vi.spyOn(ipc, 'timelineCompose').mockImplementation(async (input) => {
      if (!first) return real(input);
      first = false;
      const r = await real(input);
      await live.promise;
      return r;
    });
    const end = tid('timeline-ledger-end');
    end.value = '1980';
    await fireEvent.input(end);
    await new Promise((r) => setTimeout(r, 260));
    await settle();
    await fireEvent.change(end);
    await settle();
    await vi.waitFor(() => expect(tid('timeline-ledger-preview-end').textContent).toMatch(/end comes before/));
    live.release();
    await settle();
    await new Promise((r) => setTimeout(r, 0));
    await settle();
    expect(tid('timeline-ledger-preview-end').textContent).toMatch(/end comes before/);
    expect(timeline.item(id)!.when_end).toBe('1989-08-20');
  });
});
