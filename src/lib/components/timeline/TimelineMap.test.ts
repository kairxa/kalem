import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { cleanup, fireEvent, render } from '@testing-library/svelte';
import { tick } from 'svelte';
import { clearMocks } from '@tauri-apps/api/mocks';
import '../../test/dom';
import '../../test/resize-observer';
import { TestBackend } from '../../test/mock-adapter';
import { setLocale } from '../../i18n';
import { ipc } from '../../ipc';
import { binder } from '../../stores/binder.svelte';
import { project } from '../../stores/project.svelte';
import { timeline } from '../../stores/timeline.svelte';
import { ui } from '../../stores/ui.svelte';
import { buildLanes, buildLayout, itemTime } from '../../timeline/layout';
import TimelineMap from './TimelineMap.svelte';

const settle = async () => {
  for (let i = 0; i < 20; i++) await Promise.resolve();
  await tick();
};
const slip = (id: string) => document.querySelector<HTMLElement>(`[data-testid="timeline-slip"][data-id="${id}"]`)!;
const NAMES = { world: 'World', none: 'No plotline', scenes: 'Scenes', events: 'Events', codex: 'Codex', all: 'All', nobody: 'Nobody' };

let backend: TestBackend;

beforeEach(async () => {
  setLocale('en');
  vi.spyOn(console, 'debug').mockImplementation(() => {});
  vi.spyOn(console, 'warn').mockImplementation(() => {});
  backend = new TestBackend().install();
  backend.addEntry('kai00001', 'character', 'Kai Asano', []);
  ui.reset();
  timeline.reset();
  await project.open('/home/me/lantern');
  await ipc.timelineCodexSet('kai00001', { born: '1960-04-02' });
  await ipc.timelineEventCreate({ id: '', title: 'The year of the flood', when: '1974', when_end: null, circa: false, plotlines: [], participants: [], location: null, notes: null, is_memory: false });
  await ipc.timelineEventCreate({ id: '', title: 'Storm', when: '1985-08-01', when_end: null, circa: false, plotlines: [], participants: [], location: null, notes: null, is_memory: false });
  await timeline.load();
});

afterEach(() => {
  cleanup();
  timeline.reset();
  binder.reset();
  project.info = null;
  clearMocks();
  vi.restoreAllMocks();
});

function show(onselect: (id: string) => void) {
  const snap = timeline.snap!;
  const layout = buildLayout(
    snap.items.map((i) => itemTime(i, snap.hours_per_day)),
    snap.hours_per_day,
    snap.avg_year_days,
  );
  const lanes = buildLanes(snap.items, layout, { mode: 'type', plotlines: [], names: NAMES });
  return render(TimelineMap, {
    props: { snap, layout, lanes, ticks: [], second: [], plumbs: [], tracks: [], visible: null, flagged: new Set<string>(), collapsed: new Set<string>(), touch: false, onselect, ontogglelane: () => {} },
  });
}

describe('clicking slips on the map', () => {
  it('a Codex birth and a year-only event select on a plain click', async () => {
    const picked: string[] = [];
    show((id) => picked.push(id));
    await settle();
    const born = timeline.snap!.items.find((i) => i.source === 'codex')!;
    const flood = timeline.snap!.items.find((i) => i.title === 'The year of the flood')!;
    expect(flood.start.precision).toBe('year');
    for (const it of [born, flood]) {
      await fireEvent.pointerDown(slip(it.id), { button: 0, clientX: 40 });
      await fireEvent.pointerUp(slip(it.id), { button: 0, clientX: 40 });
      await fireEvent.click(slip(it.id));
    }
    expect(picked).toEqual([born.id, flood.id]);
  });

  it('a real drag does not also select, and the next click does', async () => {
    const picked: string[] = [];
    show((id) => picked.push(id));
    await settle();
    const storm = timeline.snap!.items.find((i) => i.title === 'Storm')!;
    const el = slip(storm.id);
    await fireEvent.pointerDown(el, { button: 0, clientX: 40 });
    await fireEvent.pointerMove(el, { button: 0, clientX: 90 });
    await fireEvent.pointerUp(el, { button: 0, clientX: 90 });
    await fireEvent.click(el);
    await settle();
    expect(picked).toEqual([]);
    await fireEvent.pointerDown(el, { button: 0, clientX: 40 });
    await fireEvent.pointerUp(el, { button: 0, clientX: 40 });
    await fireEvent.click(el);
    expect(picked).toEqual([storm.id]);
  });
});
