import { ipc, onTimelineChanged } from '../ipc';
import type { CalendarConfig } from '../ipc/types/CalendarConfig';
import type { ContinuityIssue } from '../ipc/types/ContinuityIssue';
import type { TimelineCodexPatch } from '../ipc/types/TimelineCodexPatch';
import type { TimelineEvent } from '../ipc/types/TimelineEvent';
import type { TimelineEventPatch } from '../ipc/types/TimelineEventPatch';
import type { TimelineItem } from '../ipc/types/TimelineItem';
import type { TimelineScenePatch } from '../ipc/types/TimelineScenePatch';
import type { TimelineSnapshot } from '../ipc/types/TimelineSnapshot';
import { getLocale, t } from '../i18n';
import { NO_FILTER, type Filter, type LaneMode } from '../timeline/layout';
import { canonicalOf, reason } from '../timeline/text';
import { binder } from './binder.svelte';
import { codex } from './codex.svelte';
import { project } from './project.svelte';
import { ui } from './ui.svelte';

type TimelineDrawer = 'filter' | 'unscheduled' | 'add' | null;
type TimelineSheet = 'calendar' | 'guide' | null;

interface UndoStep {
  label: string;
  run: () => Promise<TimelineSnapshot | null>;
  session: number;
}

const UNDO_DEPTH = 30;

function eventOf(item: TimelineItem): TimelineEvent {
  return {
    id: item.id,
    title: item.title,
    when: item.start.circa ? item.when.replace(/^~/, '') : item.when,
    when_end: item.when_end,
    circa: item.start.circa,
    plotlines: [...item.plotlines],
    participants: item.cast.map((c) => c.name),
    location: item.location,
    notes: item.notes,
    is_memory: item.is_memory,
  };
}

function inverseOf(item: TimelineItem, patch: TimelineEventPatch): TimelineEventPatch {
  const was = eventOf(item);
  const back: TimelineEventPatch = {};
  for (const key of Object.keys(patch) as (keyof TimelineEventPatch)[]) {
    if (key === 'title') back.title = was.title;
    else if (key === 'when') {
      back.when = was.when;
      back.circa = was.circa;
    } else if (key === 'circa') back.circa = was.circa;
    else if (key === 'when_end') back.when_end = was.when_end;
    else if (key === 'plotlines') back.plotlines = was.plotlines;
    else if (key === 'participants') back.participants = was.participants;
    else if (key === 'location') back.location = was.location;
    else if (key === 'notes') back.notes = was.notes;
    else if (key === 'is_memory') back.is_memory = was.is_memory;
  }
  return back;
}

const SCENE_KEYS: Record<keyof TimelineScenePatch, string[]> = {
  when: ['when', 'story_date', 'story_sort'],
  when_end: ['when_end'],
  is_memory: ['is_memory'],
  participants: ['participants'],
  plotlines: ['plotlines'],
  location: ['location'],
  synopsis: [],
};

function sceneUndoKeys(patch: TimelineScenePatch): string[] {
  const keys = (Object.keys(patch) as (keyof TimelineScenePatch)[]).flatMap((k) => SCENE_KEYS[k] ?? []);
  if ('when' in patch && !patch.when?.trim()) keys.push('when_end');
  return [...new Set(keys)];
}

export function shiftedEnd(item: TimelineItem, startDay: number, startMinute: number | null, hpd: number): string | null {
  const end = item.end;
  if (!end || !item.when_end) return null;
  const dayMin = hpd * 60;
  const delta = (startDay - item.start.day) * dayMin + ((startMinute ?? 0) - (item.start.minute ?? 0));
  if (end.minute === null) return canonicalOf(end.day + Math.ceil(delta / dayMin), null, end.precision, false);
  const at = end.day * dayMin + end.minute + delta;
  const day = Math.floor(at / dayMin);
  const minute = at - day * dayMin;
  return canonicalOf(day, minute, end.precision === 'hour' && minute % 60 !== 0 ? 'minute' : end.precision, false);
}

class TimelineStore {
  snap = $state.raw<TimelineSnapshot | null>(null);
  loading = $state(false);
  selected = $state<string | null>(null);
  laneMode = $state<LaneMode>('plotline');
  lifespans = $state(true);
  unfolded = $state.raw<ReadonlySet<string>>(new Set());
  focusSeg = $state<string | null>(null);
  filter = $state.raw<Filter>(NO_FILTER);
  drawer = $state<TimelineDrawer>(null);
  sheet = $state<TimelineSheet>(null);
  hover = $state<string | null>(null);
  spot = $state<string | null>(null);
  preview = $state<number | null>(null);
  undoLabel = $state<string | null>(null);
  announce = $state('');
  error = $state<string | null>(null);
  forProject: string | null = null;
  #undo: UndoStep[] = [];
  #epoch = 0;

  constructor() {
    project.onSession(() => {
      this.reset();
      this.forProject = null;
    });
  }

  get issuesByItem(): Map<string, ContinuityIssue[]> {
    const map = new Map<string, ContinuityIssue[]>();
    for (const i of this.snap?.issues ?? []) map.set(i.item, [...(map.get(i.item) ?? []), i]);
    return map;
  }

  item(id: string | null): TimelineItem | null {
    if (!id) return null;
    return this.snap?.items.find((i) => i.id === id) ?? null;
  }

  reset(): void {
    this.#epoch++;
    this.snap = null;
    this.selected = null;
    this.unfolded = new Set();
    this.focusSeg = null;
    this.filter = NO_FILTER;
    this.drawer = null;
    this.sheet = null;
    this.hover = null;
    this.spot = null;
    this.preview = null;
    this.#undo = [];
    this.undoLabel = null;
    this.loading = false;
    this.error = null;
    this.announce = '';
  }

  async load(): Promise<void> {
    const epoch = ++this.#epoch;
    this.loading = true;
    try {
      const snap = await ipc.timelineSnapshot(getLocale());
      if (epoch === this.#epoch) this.snap = snap;
    } catch (e) {
      if (epoch === this.#epoch) ui.report(e);
    } finally {
      if (epoch === this.#epoch) this.loading = false;
    }
  }

  #take(snap: TimelineSnapshot | null): void {
    if (!snap) return;
    this.#epoch++;
    this.snap = snap;
    if (this.selected && !snap.items.some((i) => i.id === this.selected) && !snap.unscheduled.some((u) => u.id === this.selected)) this.selected = null;
  }

  #push(label: string, run: UndoStep['run'], session: number): void {
    if (session !== project.session) return;
    this.#undo.push({ label, run, session });
    if (this.#undo.length > UNDO_DEPTH) this.#undo.shift();
    this.undoLabel = label;
  }

  async #do(work: () => Promise<TimelineSnapshot>, after?: () => Promise<unknown>): Promise<boolean> {
    const session = project.session;
    this.error = null;
    try {
      const snap = await work();
      if (session !== project.session) return false;
      this.#take(snap);
      await after?.();
      return session === project.session;
    } catch (e) {
      if (session !== project.session) return false;
      this.error = reason(e);
      ui.report(e);
      return false;
    }
  }

  async externalChanged(): Promise<void> {
    if (this.snap) await this.load();
  }

  follow(): Promise<() => void> {
    return onTimelineChanged(() => void this.externalChanged()).catch(() => () => {});
  }

  async undo(): Promise<boolean> {
    const step = this.#undo.pop();
    this.undoLabel = this.#undo.at(-1)?.label ?? null;
    if (!step) return false;
    if (step.session !== project.session) {
      this.#undo = [];
      this.undoLabel = null;
      return false;
    }
    try {
      const snap = await step.run();
      if (step.session !== project.session) return false;
      this.#take(snap);
      await binder.refresh();
      if (step.session !== project.session) return false;
      this.announce = t('timeline.undone', { what: step.label });
      return true;
    } catch (e) {
      if (step.session === project.session) ui.report(e);
      return false;
    }
  }

  get canUndo(): boolean {
    return this.undoLabel !== null;
  }

  async setCalendar(calendar: CalendarConfig, secondary: CalendarConfig | null): Promise<boolean> {
    const before = this.snap;
    const session = project.session;
    const ok = await this.#do(() => ipc.timelineCalendarSet(calendar, secondary), () => binder.refresh());
    if (ok && before) this.#push(t('timeline.undo.calendar'), () => ipc.timelineCalendarSet(before.calendar, before.secondary), session);
    return ok;
  }

  async setScene(id: string, patch: TimelineScenePatch, label = t('timeline.undo.date')): Promise<boolean> {
    const node = binder.find(id)?.node;
    const old = node ? { ...node.meta } : null;
    const synopsis = node?.synopsis ?? null;
    const session = project.session;
    const ok = await this.#do(() => ipc.timelineSceneSet(id, patch), () => binder.refresh());
    if (ok && old) {
      const keys = sceneUndoKeys(patch);
      this.#push(label, async () => {
        const meta: Record<string, NonNullable<typeof old>[string] | null> = {};
        for (const k of keys) meta[k] = k in old ? old[k] : null;
        await ipc.docSetMeta(id, { ...(keys.length ? { meta } : {}), ...('synopsis' in patch ? { synopsis } : {}) });
        return ipc.timelineSnapshot(getLocale());
      }, session);
    }
    return ok;
  }

  async setCodex(id: string, patch: TimelineCodexPatch, label = t('timeline.undo.date')): Promise<boolean> {
    const entry = codex.entries.find((e) => e.id === id);
    const old: TimelineCodexPatch = {};
    for (const k of Object.keys(patch) as (keyof TimelineCodexPatch)[]) {
      const v = entry?.meta[k];
      old[k] = typeof v === 'string' ? v : null;
    }
    const session = project.session;
    const ok = await this.#do(() => ipc.timelineCodexSet(id, patch), () => codex.load());
    if (ok) this.#push(label, () => ipc.timelineCodexSet(id, old), session);
    return ok;
  }

  async createEvent(ev: TimelineEvent): Promise<string | null> {
    const before = new Set(this.snap?.items.map((i) => i.id) ?? []);
    const session = project.session;
    const ok = await this.#do(() => ipc.timelineEventCreate(ev));
    if (!ok) return null;
    const made = this.snap?.items.find((i) => i.source === 'event' && !before.has(i.id)) ?? null;
    if (made) {
      this.#push(t('timeline.undo.add'), () => ipc.timelineEventDelete(made.id), session);
      this.selected = made.id;
    }
    return made?.id ?? null;
  }

  async updateEvent(id: string, patch: TimelineEventPatch, label = t('timeline.undo.date')): Promise<boolean> {
    const old = this.item(id);
    const session = project.session;
    const ok = await this.#do(() => ipc.timelineEventUpdate(id, patch));
    if (ok && old) {
      const back = inverseOf(old, patch);
      this.#push(label, () => ipc.timelineEventUpdate(id, back), session);
    }
    return ok;
  }

  async deleteEvent(id: string): Promise<boolean> {
    const old = this.item(id);
    const session = project.session;
    const ok = await this.#do(() => ipc.timelineEventDelete(id));
    if (ok && old) {
      if (this.selected === id) this.selected = null;
      this.#push(t('timeline.undo.delete'), () => ipc.timelineEventRestore(id), session);
    }
    return ok;
  }

  async setWhen(item: TimelineItem, when: string | null, label?: string): Promise<boolean> {
    if (item.source === 'scene') return this.setScene(item.id, { when }, label);
    if (item.source === 'event') return when ? this.updateEvent(item.id, { when, circa: when.startsWith('~') }, label) : false;
    if (item.entry && item.codex_field) return this.setCodex(item.entry, { [item.codex_field]: when }, label);
    return false;
  }

  async moveTo(item: TimelineItem, when: string, end: string | null, label?: string): Promise<boolean> {
    const start = item.start.circa ? `~${when}` : when;
    if (!item.when_end || end === null) return this.setWhen(item, start, label);
    if (item.source === 'scene') return this.setScene(item.id, { when: start, when_end: end }, label);
    if (item.source === 'event') return this.updateEvent(item.id, { when: start, circa: item.start.circa, when_end: end }, label);
    if (item.entry && item.codex_field === 'date') return this.setCodex(item.entry, { date: start, date_end: end }, label);
    return false;
  }

  async markMemory(item: TimelineItem, on = true): Promise<boolean> {
    const label = on ? t('timeline.undo.memory') : t('timeline.undo.unmemory');
    if (item.source === 'scene') return this.setScene(item.id, { is_memory: on }, label);
    if (item.source === 'event') return this.updateEvent(item.id, { is_memory: on }, label);
    return false;
  }

  async shiftDate(item: TimelineItem, issue: ContinuityIssue): Promise<boolean> {
    const life = this.snap?.lives.find((l) => l.entry === issue.entry);
    if (!life) return false;
    const minute = item.start.minute;
    const pad = (n: number) => String(n).padStart(2, '0');
    const clock = minute !== null && minute !== undefined ? `T${pad(Math.floor(minute / 60))}:${pad(minute % 60)}` : '';
    const target = issue.kind === 'after_death' ? life.died_when : life.born_when;
    if (!target) return false;
    const day = target.replace(/^~/, '').replace(/T.*$/, '');
    const when = /^-?\d{4,}-\d{2}-\d{2}$/.test(day) ? `${day}${clock}` : day;
    return this.setWhen(item, when, t('timeline.undo.shift'));
  }

  toggleFold(id: string): void {
    const next = new Set(this.unfolded);
    if (next.has(id)) next.delete(id);
    else next.add(id);
    this.unfolded = next;
  }

  foldAll(): void {
    this.unfolded = new Set();
  }

  setFilter(f: Partial<Filter>): void {
    this.filter = { ...this.filter, ...f };
  }

  clearFilter(): void {
    this.filter = NO_FILTER;
  }
}

export const timeline = new TimelineStore();
