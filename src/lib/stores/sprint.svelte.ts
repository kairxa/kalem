import { t } from '../i18n';
import type { Counts } from '../ipc';
import { later } from '../timers';
import { drafting } from './drafting.svelte';
import { editorSession } from './editorSession.svelte';
import { registerDocCountDeltaListener } from './editorSessionHelpers';
import { project } from './project.svelte';
import { formatCount, stats } from './stats.svelte';
import { ui } from './ui.svelte';

export type SprintStatus = 'idle' | 'running' | 'reached';
export const SPRINT_PRESETS = [10, 15, 25] as const;
export const SPRINT_MIN_MINUTES = 1;
export const SPRINT_MAX_MINUTES = 180;

export interface StartSprintOptions {
  durationMin: number;
  enterFocus?: boolean;
  veilDuringSprint?: boolean;
}

class SprintStore {
  status = $state<SprintStatus>('idle');
  durationMin = $state(15);
  startedAtMs = $state(0);
  endAtMs = $state(0);
  remainingMs = $state(0);
  netWords = $state(0);
  netChars = $state(0);
  overflow = $state(false);
  reachedDeltaLabel = $state('');
  announcement = $state('');
  starting = $state(false);
  #gen = 0;
  #cancelTick: (() => void) | null = null;
  #visibilityBound = false;

  constructor() {
    registerDocCountDeltaListener((_id, prev, next) => {
      this.#recordDelta(prev, next);
    });
    project.onSession(() => {
      this.reset();
    });
    this.#bindVisibility();
  }

  #bindVisibility(): void {
    if (this.#visibilityBound || typeof document === 'undefined') return;
    this.#visibilityBound = true;
    document.addEventListener('visibilitychange', () => {
      if (document.visibilityState === 'visible') this.reconcileNow();
    });
  }

  #recordDelta(prev: Counts, next: Counts): void {
    if (this.status === 'idle') return;
    this.netWords += next.words - prev.words;
    this.netChars += next.chars - prev.chars;
  }

  #clearTick(): void {
    this.#cancelTick?.();
    this.#cancelTick = null;
  }

  get deltaCount(): number {
    return Math.max(0, stats.unit === 'chars' ? this.netChars : this.netWords);
  }

  get deltaLabel(): string {
    return `+${formatCount(this.deltaCount, stats.unit)}`;
  }

  get deltaCompact(): string {
    return `+${this.deltaCount}${stats.unit === 'chars' ? t('sprint.charShort') : t('sprint.wordShort')}`;
  }

  get progress(): number {
    const total = Math.max(1, this.endAtMs - this.startedAtMs);
    if (this.status === 'reached') return 1;
    if (this.status !== 'running') return 0;
    return Math.min(1, Math.max(0, (total - this.remainingMs) / total));
  }

  get remainingLabel(): string {
    if (this.status === 'reached') return t('sprint.reachedShort', { min: this.durationMin });
    if (this.remainingMs <= 60_000) return t('sprint.underMinute');
    return t('sprint.minutesShort', { min: Math.ceil(this.remainingMs / 60_000) });
  }

  get pillText(): string {
    if (this.status === 'running') return `${this.remainingLabel} · ${this.deltaCompact}`;
    if (this.status === 'reached') return `${t('sprint.reachedShort', { min: this.durationMin })} · ${this.deltaCompact}`;
    return t('sprint.label');
  }

  openPopover(anchor: 'focus' | 'meter' | 'mobile' | 'center'): void {
    ui.veilPopoverOpen = false;
    ui.sprintAnchor = anchor;
    ui.sprintPopoverOpen = true;
  }

  togglePopover(anchor: 'focus' | 'meter' | 'mobile' | 'center'): void {
    if (ui.sprintPopoverOpen) {
      ui.sprintPopoverOpen = false;
      return;
    }
    this.openPopover(anchor);
  }

  async start(opts: StartSprintOptions): Promise<boolean> {
    if (!project.info) return false;
    const clamped = Math.max(SPRINT_MIN_MINUTES, Math.min(SPRINT_MAX_MINUTES, Math.round(opts.durationMin)));
    if (!Number.isFinite(clamped)) return false;
    const gen = ++this.#gen;
    const session = project.session;
    this.#clearTick();
    this.starting = true;
    ui.sprintPopoverOpen = false;
    try {
      await editorSession.flushAll().catch(() => false);
      if (project.session !== session || this.#gen !== gen || !project.info) return false;
      const now = Date.now();
      this.durationMin = clamped;
      this.startedAtMs = now;
      this.endAtMs = now + clamped * 60_000;
      this.remainingMs = clamped * 60_000;
      this.netWords = 0;
      this.netChars = 0;
      this.overflow = false;
      this.reachedDeltaLabel = '';
      this.announcement = '';
      this.status = 'running';
      const wantFocus = Boolean(opts.enterFocus || opts.veilDuringSprint);
      if (wantFocus && !ui.focus) {
        if (ui.requestFocus) await ui.requestFocus(true);
        else {
          ui.view = 'write';
          ui.setFocus(true);
        }
      } else if (ui.view === 'write') {
        editorSession.focus();
      }
      if (project.session !== session || this.#gen !== gen || !project.info) return false;
      if (opts.veilDuringSprint && ui.focus) drafting.claimVeilForSprint();
      this.#armTick(gen, session);
      return true;
    } finally {
      if (this.#gen === gen) this.starting = false;
    }
  }

  #armTick(gen: number, session: number): void {
    this.#clearTick();
    if (this.status !== 'running') return;
    const rem = Math.max(0, this.endAtMs - Date.now());
    this.remainingMs = rem;
    if (rem <= 0) {
      void this.#reach(gen, session);
      return;
    }
    const delay = rem > 60_000 ? rem % 60_000 || 60_000 : rem;
    this.#cancelTick = later('sprint.tick', delay, () => {
      this.#cancelTick = null;
      if (this.#gen !== gen || project.session !== session || this.status !== 'running') return;
      this.reconcileNow();
    });
  }

  reconcileNow(): void {
    if (this.status !== 'running') return;
    const rem = Math.max(0, this.endAtMs - Date.now());
    this.remainingMs = rem;
    if (rem <= 0) {
      void this.#reach(this.#gen, project.session);
      return;
    }
    this.#armTick(this.#gen, project.session);
  }

  async #reach(gen: number, session: number): Promise<void> {
    if (this.status !== 'running' || this.#gen !== gen || project.session !== session) return;
    this.#clearTick();
    this.remainingMs = 0;
    await editorSession.flushAll().catch(() => false);
    if (this.#gen !== gen || project.session !== session || this.status !== 'running') return;
    const frozen = this.deltaLabel;
    this.reachedDeltaLabel = frozen;
    this.status = 'reached';
    this.announcement = t('sprint.reachedAnnouncement', { min: this.durationMin, delta: frozen });
  }

  keepGoing(): void {
    if (this.status !== 'reached') return;
    this.overflow = true;
  }

  async finish(): Promise<void> {
    if (this.status === 'idle') return;
    const gen = ++this.#gen;
    const session = project.session;
    this.#clearTick();
    await editorSession.flushAll().catch(() => false);
    if (this.#gen !== gen || project.session !== session) return;
    this.status = 'idle';
    this.remainingMs = 0;
    this.overflow = false;
    this.reachedDeltaLabel = '';
    this.announcement = '';
    ui.sprintPopoverOpen = false;
    drafting.releaseVeilFromSprint();
  }

  cancel(): void {
    this.#gen++;
    this.#clearTick();
    this.status = 'idle';
    this.remainingMs = 0;
    this.netWords = 0;
    this.netChars = 0;
    this.overflow = false;
    this.reachedDeltaLabel = '';
    this.announcement = '';
    this.starting = false;
    ui.sprintPopoverOpen = false;
    drafting.releaseVeilFromSprint();
  }

  reset(): void {
    this.#gen++;
    this.#clearTick();
    this.status = 'idle';
    this.startedAtMs = 0;
    this.endAtMs = 0;
    this.remainingMs = 0;
    this.netWords = 0;
    this.netChars = 0;
    this.overflow = false;
    this.reachedDeltaLabel = '';
    this.announcement = '';
    this.starting = false;
    ui.sprintPopoverOpen = false;
  }
}

export const sprint = new SprintStore();
