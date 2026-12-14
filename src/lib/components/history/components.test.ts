import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { cleanup, fireEvent, render } from '@testing-library/svelte';
import { tick } from 'svelte';
import { clearMocks } from '@tauri-apps/api/mocks';
import '../../test/dom';
import '../../test/resize-observer';
import type { DayStat, Version } from '../../ipc';
import { setLocale } from '../../i18n';
import { TestBackend } from '../../test/mock-adapter';
import { binder } from '../../stores/binder.svelte';
import { conflicts } from '../../stores/conflicts.svelte';
import { editorSession } from '../../stores/editorSession.svelte';
import { history } from '../../stores/history.svelte';
import { project } from '../../stores/project.svelte';
import { ui } from '../../stores/ui.svelte';
import Spine from '../binder/Spine.svelte';
import ConflictsTab from './ConflictsTab.svelte';
import SnapshotSheet from './SnapshotSheet.svelte';
import StatsChart from './StatsChart.svelte';
import WritingTab from './WritingTab.svelte';
import { reasonLabel, restoreWhat, timeSpan, versionLabel } from './labels';

let backend: TestBackend;
const q = <T extends HTMLElement = HTMLElement>(sel: string) => document.querySelector<T>(sel);
const qa = (sel: string) => [...document.querySelectorAll<HTMLElement>(sel)];
const tid = (id: string) => `[data-testid="${id}"]`;
const settle = async () => {
  for (let i = 0; i < 10; i++) await Promise.resolve();
  await tick();
};

const DAYS: DayStat[] = [
  { date: '2026-10-19', words: 200, chars: 1000 },
  { date: '2026-10-20', words: 0, chars: 0 },
  { date: '2026-10-21', words: -50, chars: -300 },
  { date: '2026-10-22', words: 400, chars: 2100 },
];

beforeEach(async () => {
  vi.spyOn(console, 'debug').mockImplementation(() => {});
  backend = new TestBackend();
  backend.series = { days: DAYS, today: '2026-10-22', streak: { current: 1, longest: 5 }, devices: 2 };
  backend.install();
  ui.reset();
  await project.open('/home/me/lantern');
});

afterEach(() => {
  cleanup();
  setLocale('en');
  history.reset();
  conflicts.reset();
  editorSession.reset();
  binder.reset();
  project.info = null;
  clearMocks();
  vi.restoreAllMocks();
});

const height = (el: Element) => {
  const d = el.getAttribute('d')!;
  if (!d) return 0;
  const [, zero] = /^M-?[\d.]+ (-?[\d.]+)/.exec(d)!;
  const ys = [...d.matchAll(/Q-?[\d.]+ (-?[\d.]+)/g)].map((m) => +m[1]);
  return Math.abs(+zero - ys[0]);
};

describe('labels', () => {
  const v = (kind: Version['kind'], title: string | null): Version => ({
    id: 'x', kind, reason: kind === 'checkpoint' ? 'idle' : null, title, at: '2026-10-20T11:05:00+07:00',
    counts: { words: 0, chars: 0 }, delta: { words: 0, chars: 0 }, files: 1, device: null, absent: false, origin: null,
  });
  it('M9b: an applied change and its restore point are named in plain words (its title beside it)', () => {
    expect(versionLabel(v('apply', 'Proposed edits'))).toBe('Applied changes');
    expect(reasonLabel(v('apply', 'Proposed edits'))).toBe('Proposed edits');
    expect(reasonLabel(v('apply', null))).toBeNull();
    expect(reasonLabel({ ...v('checkpoint', null), reason: 'before_apply' })).toBe('before applying changes');
    setLocale('id');
    expect(versionLabel(v('apply', null))).toBe('Perubahan diterapkan');
    expect(reasonLabel({ ...v('checkpoint', null), reason: 'before_apply' })).toBe('sebelum menerapkan perubahan');
    setLocale('en');
  });
  it('E4 2b: the checkpoint before a sync batch is named in plain words', () => {
    expect(reasonLabel({ ...v('checkpoint', null), reason: 'before_sync' })).toBe('before syncing');
    setLocale('id');
    expect(reasonLabel({ ...v('checkpoint', null), reason: 'before_sync' })).toBe('sebelum menyinkronkan');
    setLocale('en');
  });
  it('a restore names a snapshot by its title and any other version by its time', () => {
    expect(restoreWhat(v('snapshot', 'Before rooftop'))).toBe('“Before rooftop”');
    expect(restoreWhat(v('checkpoint', null))).toMatch(/^the version from 20 Oct, \d\d:\d\d$/);
    expect(restoreWhat(v('snapshot', '  '))).toMatch(/^the version from /);
    setLocale('id');
    expect(restoreWhat(v('checkpoint', null))).toMatch(/^versi 20 Okt/);
  });
  it('a fold of one time shows that time once', () => {
    expect(timeSpan('2026-10-22T08:09:00Z', '2026-10-22T08:09:30Z')).not.toContain('–');
    expect(timeSpan('2026-10-22T08:09:00Z', '2026-10-22T08:41:00Z')).toContain('–');
  });
});

describe('StatsChart', () => {
  it('one bar per day with its numbers; heights proportional; negatives below the baseline', () => {
    render(StatsChart, { props: { days: DAYS, today: '2026-10-22', unit: 'words', target: null } });
    const bars = qa(tid('stats-bar'));
    expect(bars.map((b) => b.dataset.date)).toEqual(DAYS.map((d) => d.date));
    expect(bars.map((b) => +b.dataset.words!)).toEqual([200, 0, -50, 400]);
    expect(bars.map((b) => +b.dataset.chars!)).toEqual([1000, 0, -300, 2100]);
    expect(height(bars[3]) / height(bars[0])).toBeCloseTo(2, 1);
    expect(bars[1].getAttribute('d')).toBe('');
    expect(bars[2].classList).toContain('neg');
    const svg = q(tid('stats-chart'))!;
    expect(svg.getAttribute('role')).toBe('img');
    expect(svg.querySelector('title')?.textContent).toContain('550 words in all');
    const rows = qa(`${tid('stats-table')} tbody tr`);
    expect(rows).toHaveLength(4);
    expect(rows[3].textContent).toContain('2,100');
  });

  it('follows the unit, and draws the daily target as one hairline', () => {
    render(StatsChart, { props: { days: DAYS, today: '2026-10-22', unit: 'chars', target: 1000 } });
    const bars = qa(tid('stats-bar'));
    expect(height(bars[3]) / height(bars[0])).toBeCloseTo(2.1, 1);
    expect(qa(tid('stats-target'))).toHaveLength(1);
  });

  it('groups numbers the Indonesian way', () => {
    setLocale('id');
    render(StatsChart, { props: { days: DAYS, today: '2026-10-22', unit: 'chars', target: null } });
    expect(q(tid('stats-table'))?.textContent).toContain('2.100');
  });
});

describe('WritingTab', () => {
  it('reads 30 days, switches range, shows the streaks and the progress', async () => {
    render(WritingTab);
    await vi.waitFor(() => expect(qa(tid('stats-bar'))).toHaveLength(4));
    expect(backend.callsOf('stats_series')).toEqual([{ days: 30 }]);
    expect(q(tid('stats-streak-current'))?.textContent).toBe('1 day');
    expect(q(tid('stats-streak-longest'))?.textContent).toBe('5 days');
    const progress = q(tid('stats-progress'))!;
    expect(progress.textContent).toContain('of 90,000 words');
    expect(progress.textContent).toContain('Chapter 1');
    expect(progress.textContent).toContain('Chapter 2');
    const radios = qa(`${tid('stats-range')} input`) as HTMLInputElement[];
    expect(radios.map((r) => r.value)).toEqual(['30', '90', '365']);
    await fireEvent.click(radios[1]);
    await vi.waitFor(() => expect(backend.callsOf('stats_series').at(-1)).toEqual({ days: 90 }));
  });
});

describe('SnapshotSheet', () => {
  it('Enter saves (flush first, then the snapshot), toasts quietly, and closes', async () => {
    const opener = document.createElement('button');
    document.body.append(opener);
    opener.focus();
    render(SnapshotSheet);
    ui.snapshotOpen = true;
    await settle();
    const input = q<HTMLInputElement>(tid('snapshot-title'))!;
    expect(document.activeElement).toBe(input);
    await fireEvent.input(input, { target: { value: '  Before edit ' } });
    await fireEvent.keyDown(input, { key: 'Enter' });
    await vi.waitFor(() => expect(ui.snapshotOpen).toBe(false));
    expect(backend.callsOf('history_snapshot')).toEqual([{ title: 'Before edit' }]);
    expect(ui.toasts.at(-1)).toMatchObject({ kind: 'info', text: 'Snapshot saved' });
    await settle();
    expect(document.activeElement).toBe(opener);
    opener.remove();
  });

  it('a blank title is null; Esc cancels without a snapshot', async () => {
    render(SnapshotSheet);
    ui.snapshotOpen = true;
    await settle();
    await fireEvent.keyDown(q(tid('snapshot-sheet'))!, { key: 'Escape' });
    await settle();
    expect(ui.snapshotOpen).toBe(false);
    expect(backend.callsOf('history_snapshot')).toHaveLength(0);
    ui.snapshotOpen = true;
    await settle();
    await fireEvent.click(q(tid('snapshot-save'))!);
    await vi.waitFor(() => expect(backend.callsOf('history_snapshot')).toEqual([{ title: null }]));
  });

  it('traps Tab inside', async () => {
    render(SnapshotSheet);
    ui.snapshotOpen = true;
    await settle();
    const stops = qa(`${tid('snapshot-sheet')} button, ${tid('snapshot-sheet')} input`);
    stops.at(-1)!.focus();
    await fireEvent.keyDown(stops.at(-1)!, { key: 'Tab' });
    expect(document.activeElement).toBe(stops[0]);
  });
});

describe('conflicts', () => {
  const syncthing = {
    id: 'c1',
    path: 'manuscript/s1.md',
    doc_id: 's1',
    title: 'Platform',
    kind: 'doc' as const,
    source: 'syncthing' as const,
    found_at: '2026-10-22T21:20:00+07:00',
  };

  it('the spine badge says how many wait ("2 sync conflicts") and goes at 0', async () => {
    render(Spine);
    expect(q(tid('spine-conflicts-badge'))).toBeNull();
    conflicts.replace([syncthing, { ...syncthing, id: 'c2', source: 'dropbox' }]);
    await settle();
    const badge = q(tid('spine-conflicts-badge'))!;
    expect(badge.getAttribute('role')).toBe('img');
    expect(badge.getAttribute('aria-label')).toBe('2 sync conflicts');
    conflicts.replace([syncthing]);
    await settle();
    expect(q(tid('spine-conflicts-badge'))?.getAttribute('aria-label')).toBe('1 sync conflict');
    conflicts.replace([]);
    await settle();
    expect(q(tid('spine-conflicts-badge'))).toBeNull();
  });

  it('lists them; one opens side by side; take theirs resolves it; merge by hand edits', async () => {
    backend.mock.setOneDrive(true);
    const copy1 = backend.mock.conflictCopy('s1', 'syncthing', 'Their ferry.');
    backend.mock.dropConflict(copy1.path, copy1.text);
    const copy2 = backend.mock.conflictCopy('s3', 'onedrive', 'Their postmark.');
    backend.mock.dropConflict(copy2.path, copy2.text);
    await conflicts.load();
    const id1 = conflicts.list[0].id;
    render(ConflictsTab);
    await settle();
    const rows = qa(tid('conflict-row'));
    expect(rows.map((r) => r.dataset.source)).toEqual(['syncthing', 'onedrive']);
    expect(rows[0].textContent).toContain('Syncthing');
    await fireEvent.click(rows[0]);
    await vi.waitFor(() => expect(q(tid('conflict-view'))).not.toBeNull());
    expect(q(tid('conflict-view'))!.querySelector('ins')?.textContent).toBe('Their');
    await fireEvent.click(q(tid('conflict-merge'))!);
    await settle();
    const text = q<HTMLTextAreaElement>(tid('conflict-merge-text'))!;
    expect(text.value).toBe('The ferry was late.');
    expect(document.activeElement).toBe(text);
    expect([text.selectionStart, text.selectionEnd]).toEqual([0, 0]);
    await fireEvent.input(text, { target: { value: 'Merged ferry.' } });
    const realResolve = backend.handle.bind(backend);
    let releaseResolve!: () => void;
    const held = new Promise<void>((r) => (releaseResolve = r));
    vi.spyOn(backend, 'handle').mockImplementation(async (cmd, args) => {
      if (cmd === 'conflict_resolve') await held;
      return realResolve(cmd, args);
    });
    const saveClick = fireEvent.click(q(tid('conflict-merge-save'))!);
    await vi.waitFor(() => expect(text.readOnly).toBe(true));
    releaseResolve();
    await saveClick;
    vi.restoreAllMocks();
    await vi.waitFor(() => expect(backend.callsOf('conflict_resolve')).toEqual([{ id: id1, instance: project.openContext?.instance, resolution: { kind: 'merged', text: 'Merged ferry.' } }]));
    await settle();
    expect(qa(tid('conflict-row'))).toHaveLength(1);
    await vi.waitFor(() => expect(document.activeElement).toBe(qa(tid('conflict-row'))[0]));
    await fireEvent.click(qa(tid('conflict-row'))[0]);
    await vi.waitFor(() => expect(q(tid('conflict-take-theirs'))).not.toBeNull());
    await fireEvent.click(q(tid('conflict-take-theirs'))!);
    await vi.waitFor(() => expect(q(tid('conflict-take-theirs-confirm'))).not.toBeNull());
    await fireEvent.click(q(tid('conflict-take-theirs-confirm'))!);
    await vi.waitFor(() => expect(qa(tid('conflict-row'))).toHaveLength(0));
    expect(backend.bodies.get('s3')).toBe('Their postmark.');
  });
});
