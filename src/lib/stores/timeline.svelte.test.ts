import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { clearMocks } from '@tauri-apps/api/mocks';
import { TestBackend } from '../test/mock-adapter';
import { ipc } from '../ipc';
import { binder } from './binder.svelte';
import { editorSession } from './editorSession.svelte';
import { plot } from './plot.svelte';
import { settings } from './settings.svelte';
import { project } from './project.svelte';
import { shiftedEnd, timeline } from './timeline.svelte';
import { ui } from './ui.svelte';

let backend: TestBackend;
let disconnect: (() => void) | null = null;
const settle = async () => {
  for (let i = 0; i < 12; i++) await Promise.resolve();
};
const item = (id: string) => timeline.item(id)!;
const updates = () => backend.callsOf('timeline_event_update').map((a) => a.patch);

async function addEvent(title: string, when: string, extra: Record<string, unknown> = {}): Promise<string> {
  const id = await timeline.createEvent({ id: '', title, when, when_end: null, circa: false, plotlines: [], participants: [], location: null, notes: null, is_memory: false, ...extra });
  return id!;
}

beforeEach(async () => {
  vi.spyOn(console, 'debug').mockImplementation(() => {});
  vi.spyOn(console, 'warn').mockImplementation(() => {});
  backend = new TestBackend().install();
  ui.reset();
  timeline.reset();
  await project.open('/home/me/lantern');
  await timeline.load();
});

afterEach(() => {
  disconnect?.();
  disconnect = null;
  timeline.reset();
  plot.reset();
  settings.plotOrders = {};
  editorSession.reset();
  binder.reset();
  project.info = null;
  clearMocks();
  vi.restoreAllMocks();
});

describe('timeline.yaml changed elsewhere', () => {
  it('an open timeline reloads when timeline.yaml changes outside Kalem', async () => {
    disconnect = await timeline.follow();
    const id = await addEvent('Storm', '1985-08-01', { notes: 'Old notes' });
    backend.mock.timelineFromOutside((st) => {
      st.events.find((e) => e.id === id)!.notes = 'Notes from the tablet';
    });
    await settle();
    await vi.waitFor(() => expect(item(id).notes).toBe('Notes from the tablet'));
  });

  it('a title edit sends only the title, so notes changed elsewhere stay', async () => {
    const id = await addEvent('Storm', '1985-08-01', { notes: 'Old notes' });
    backend.mock.timelineFromOutside((st) => {
      st.events.find((e) => e.id === id)!.notes = 'Notes from the tablet';
    });
    expect(await timeline.updateEvent(id, { title: 'Great storm' })).toBe(true);
    expect(updates()).toEqual([{ title: 'Great storm' }]);
    expect(item(id).title).toBe('Great storm');
    expect(item(id).notes).toBe('Notes from the tablet');
  });
});

describe('Undo', () => {
  it('add, delete, Undo, Undo: the same event comes back, then goes', async () => {
    const id = await addEvent('Storm', '1985-08-01', { notes: 'Waves' });
    expect(await timeline.deleteEvent(id)).toBe(true);
    expect(timeline.item(id)).toBeNull();
    expect(await timeline.undo()).toBe(true);
    expect(item(id).title).toBe('Storm');
    expect(item(id).notes).toBe('Waves');
    expect(await timeline.undo()).toBe(true);
    expect(timeline.item(id)).toBeNull();
    expect(timeline.snap!.counts.events).toBe(0);
  });

  it('undoing an event date leaves a later plotline edit alone', async () => {
    const id = await addEvent('Storm', '1985-08-01');
    await timeline.setWhen(item(id), '1985-09-01');
    await ipc.timelineEventUpdate(id, { plotlines: ['main'] });
    expect(await timeline.undo()).toBe(true);
    expect(updates().at(-1)).toEqual({ when: '1985-08-01', circa: false });
    expect(item(id).when).toBe('1985-08-01');
    expect(item(id).plotlines).toEqual(['main']);
  });

  it('undoing a scene date leaves later plotlines and people alone', async () => {
    await timeline.setScene('s1', { when: '1989-08-14' });
    await binder.refresh();
    await timeline.setScene('s1', { when: '1990-01-01' });
    await ipc.docSetMeta('s1', { meta: { plotlines: ['main'], participants: ['Kai'] } });
    const mark = backend.callsOf('doc_set_meta').length;
    expect(await timeline.undo()).toBe(true);
    const sent = backend.callsOf('doc_set_meta').slice(mark).map((a) => Object.keys((a.patch as { meta?: object }).meta ?? {}).sort());
    expect(sent).toEqual([['story_date', 'story_sort', 'when']]);
    expect(item('s1').when).toBe('1989-08-14');
    expect(item('s1').plotlines).toEqual(['main']);
    expect(item('s1').cast.map((c) => c.name)).toEqual(['Kai']);
  });
});

describe('ranges', () => {
  it('a start moved past the end is refused and says why', async () => {
    const id = await addEvent('Storm', '1985-08-01', { when_end: '1985-08-03' });
    expect(await timeline.setWhen(item(id), '1985-08-09')).toBe(false);
    expect(timeline.error).toMatch(/end comes before the start/);
    expect(item(id).when_end).toBe('1985-08-03');
    await timeline.setScene('s2', { when: '1989-08-14' });
    await timeline.setScene('s2', { when_end: '1989-08-16' });
    expect(await timeline.setScene('s2', { when: '1989-08-20' })).toBe(false);
    expect(item('s2').when).toBe('1989-08-14');
  });

  it('a drag moves both ends of a span by the same amount', async () => {
    const id = await addEvent('Storm', '1985-08-01T10:00', { when_end: '1985-08-03T12:00' });
    const ev = item(id);
    const end = shiftedEnd(ev, ev.start.day + 5, 11 * 60, 24);
    expect(end).toBe('1985-08-08T13:00');
    expect(await timeline.moveTo(ev, '1985-08-06T11:00', end)).toBe(true);
    expect(item(id).when).toBe('1985-08-06T11:00');
    expect(item(id).when_end).toBe('1985-08-08T13:00');
    await timeline.undo();
    expect(item(id).when).toBe('1985-08-01T10:00');
    expect(item(id).when_end).toBe('1985-08-03T12:00');

    await timeline.setScene('s3', { when: '1989-08-14' });
    await timeline.setScene('s3', { when_end: '1989-08-16' });
    const scene = item('s3');
    const sceneEnd = shiftedEnd(scene, scene.start.day + 10, null, 24);
    expect(sceneEnd).toBe('1989-08-26');
    await timeline.moveTo(scene, '1989-08-24', sceneEnd);
    expect([item('s3').when, item('s3').when_end]).toEqual(['1989-08-24', '1989-08-26']);
  });
});

describe('Plot and Timeline share one date', () => {
  it('a Story-order move or a new When in Plot moves the Timeline date too', async () => {
    await timeline.setScene('s1', { when: '1989-08-14' });
    await ipc.docSetMeta('s1', { meta: { story_sort: '1989-09-01' } });
    await timeline.load();
    expect(item('s1').when).toBe('1989-09-01');
    expect(item('s1').derived).toBe(false);

    await ipc.docSetMeta('s1', { meta: { story_date: '3 Oct 1989' } });
    await timeline.load();
    expect(item('s1').when).toBe('1989-10-03');
    await binder.refresh();
    expect(binder.find('s1')!.node.meta.story_sort).toBe('1989-10-03');

    await ipc.docSetMeta('s1', { meta: { story_sort: null } });
    await timeline.load();
    expect(timeline.item('s1')).toBeNull();
    expect(timeline.snap!.unscheduled.some((u) => u.id === 's1')).toBe(true);

    await timeline.setScene('s1', { when: '1989-08-14' });
    await ipc.docSetMeta('s1', { meta: { story_sort: 'S10' } });
    await timeline.load();
    expect(timeline.item('s1')?.when ?? null).not.toBe('1989-08-14');
  });

  it('dragging a dated card in Plot Story order, or to Unsorted, moves its Timeline date too', async () => {
    await timeline.setScene('s1', { when: '1989-08-14' });
    await timeline.setScene('s1', { when_end: '1989-08-15' });
    await timeline.setScene('s3', { when: '1990-02-01' });
    await binder.refresh();
    plot.setOrder('story');
    expect(plot.model()!.columns.map((c) => c.key)).toEqual(['sort:1989-08-14', 'sort:1990-02-01', 'unsorted']);
    expect(await plot.move({ id: 's1', row: '' }, { column: 'sort:1990-02-01', row: '' }, 'move')).toBe(true);
    await timeline.load();
    expect([item('s1').when, item('s1').when_end]).toEqual(['1990-02-01', '1990-02-02']);
    expect(item('s1').display).toBe(item('s3').display);
    expect(await plot.move({ id: 's1', row: '' }, { column: 'unsorted', row: '' }, 'move')).toBe(true);
    await timeline.load();
    expect(timeline.item('s1')).toBeNull();
    expect(timeline.snap!.unscheduled.some((u) => u.id === 's1')).toBe(true);
    expect(plot.model()!.columns.find((c) => c.key === 'unsorted')!.scenes).toContain('s1');
  });
});

describe('Undo belongs to the open book', () => {
  it('switching books or reopening the same book clears Timeline Undo', async () => {
    await timeline.setScene('s1', { when: '1989-08-14' });
    expect(timeline.canUndo).toBe(true);
    expect(await project.open('/home/me/lantern')).toBe(true);
    expect(timeline.canUndo).toBe(false);
    const sent = backend.callsOf('doc_set_meta').length;
    expect(await timeline.undo()).toBe(false);
    expect(backend.callsOf('doc_set_meta').length).toBe(sent);

    await timeline.load();
    await timeline.setScene('s2', { when: '1990-01-01' });
    expect(timeline.canUndo).toBe(true);
    expect(await project.create('/home/me/book-b', 'Book B')).toBe(true);
    expect(timeline.canUndo).toBe(false);
    expect(timeline.forProject).toBeNull();
    expect(await timeline.undo()).toBe(false);
    expect(backend.callsOf('doc_set_meta').length).toBe(sent);
  });

  it('an edit that lands after the book changed adds no Undo step and no stale snapshot', async () => {
    const editing = timeline.setScene('s1', { when: '1989-08-14' });
    expect(await project.open('/home/me/lantern')).toBe(true);
    await editing;
    expect(timeline.canUndo).toBe(false);
    expect(timeline.snap).toBeNull();
  });
});

describe('scene Undo restores only what the edit changed', () => {
  it('undoing a start-only edit keeps an end date added since', async () => {
    await timeline.setScene('s1', { when: '1989-08-14' });
    await binder.refresh();
    await timeline.setScene('s1', { when: '1989-08-15' });
    await ipc.docSetMeta('s1', { meta: { when_end: '1989-08-20' } });
    const mark = backend.callsOf('doc_set_meta').length;
    expect(await timeline.undo()).toBe(true);
    const sent = backend.callsOf('doc_set_meta').slice(mark).map((a) => (a.patch as { meta?: Record<string, unknown> }).meta ?? {});
    expect(sent).toHaveLength(1);
    expect('when_end' in sent[0]).toBe(false);
    expect([item('s1').when, item('s1').when_end]).toEqual(['1989-08-14', '1989-08-20']);
  });

  it('undoing a clear brings the end date back with the start', async () => {
    await timeline.setScene('s1', { when: '1989-08-14' });
    await timeline.setScene('s1', { when_end: '1989-08-16' });
    await binder.refresh();
    await timeline.setScene('s1', { when: null });
    expect(timeline.item('s1')).toBeNull();
    expect(await timeline.undo()).toBe(true);
    expect([item('s1').when, item('s1').when_end]).toEqual(['1989-08-14', '1989-08-16']);
  });
});

describe('quarter-hour drags', () => {
  it('a 10:00–T12 span dragged 15 minutes keeps a 12:15 end instead of cutting it to T12', async () => {
    const id = await addEvent('Storm', '1985-08-01T10:00', { when_end: '1985-08-01T12' });
    const ev = item(id);
    expect(ev.end!.precision).toBe('hour');
    const end = shiftedEnd(ev, ev.start.day, 10 * 60 + 15, 24);
    expect(end).toBe('1985-08-01T12:15');
    expect(await timeline.moveTo(ev, '1985-08-01T10:15', end)).toBe(true);
    expect([item(id).when, item(id).when_end]).toEqual(['1985-08-01T10:15', '1985-08-01T12:15']);
  });
});

describe('Story order before year 1', () => {
  it('dropping a card into a BCE Story-order column gives it that exact BCE date', async () => {
    await timeline.setScene('s1', { when: '1989-08-14' });
    await timeline.setScene('s3', { when: '-0044-03-15' });
    await binder.refresh();
    plot.setOrder('story');
    const bce = plot.model()!.columns.find((c) => c.key.startsWith('sort:0000.'));
    expect(bce).toBeDefined();
    expect(await plot.move({ id: 's1', row: '' }, { column: bce!.key, row: '' }, 'move')).toBe(true);
    await timeline.load();
    expect(item('s1').when).toBe('-0044-03-15');
    expect(item('s1').display).toBe(item('s3').display);
  });
});

describe('a same-day time move from Plot', () => {
  it('10:00–11:00 moved to 12:00 keeps its hour: 12:00–13:00', async () => {
    await timeline.setScene('s1', { when: '1989-08-14T10:00' });
    await timeline.setScene('s1', { when_end: '1989-08-14T11:00' });
    await ipc.docSetMeta('s1', { meta: { story_sort: '1989-08-14T12:00' } });
    await timeline.load();
    expect([item('s1').when, item('s1').when_end]).toEqual(['1989-08-14T12:00', '1989-08-14T13:00']);
  });
});
