import { ipc, type CountUnit, type Counts, type SessionStatus } from '../ipc';
import { intlTag, t } from '../i18n';
import { binder } from './binder.svelte';
import { project } from './project.svelte';
import { settings } from './settings.svelte';
import { later } from '../timers';

export const STATS_REFRESH_MS = 300;

class StatsStore {
  status = $state.raw<SessionStatus | null>(null);
  #token = 0;
  #timer: (() => void) | null = null;

  get unit(): CountUnit {
    return project.info?.targets.unit ?? 'words';
  }

  pick(c: Counts | null | undefined): number {
    return c ? c[this.unit] : 0;
  }

  get projectCount(): number {
    return this.pick(binder.tree?.manuscript.counts ?? this.status?.project);
  }

  get sessionCount(): number {
    return this.pick(this.status?.session);
  }

  get projectTarget(): number | null {
    return project.info?.targets.project ?? null;
  }

  get sessionTarget(): number | null {
    return project.info?.targets.session ?? null;
  }

  get projectProgress(): number | null {
    return ratio(this.projectCount, this.projectTarget);
  }

  get sessionProgress(): number | null {
    return ratio(this.sessionCount, this.sessionTarget);
  }

  get sessionWhen(): string {
    const mode = this.status?.mode ?? settings.sessionMode;
    return t(mode === 'midnight' ? 'targets.sessionMidnight' : 'targets.sessionAppOpened');
  }

  get sessionText(): string {
    const done = formatNumber(this.sessionCount);
    const target = this.sessionTarget;
    return target
      ? t('targets.sessionProgress', { done, target: formatNumber(target), when: this.sessionWhen })
      : t('targets.sessionNoTarget', { done, when: this.sessionWhen });
  }

  get mobileSessionText(): string {
    if (this.sessionTarget) return this.sessionText;
    return t('targets.sessionNoTarget', { done: formatCount(this.sessionCount, this.unit), when: this.sessionWhen });
  }

  async refresh(): Promise<void> {
    this.#cancelSoon();
    const token = ++this.#token;
    if (!project.info) {
      this.status = null;
      return;
    }
    try {
      const status = await ipc.sessionStatus(settings.sessionMode);
      if (token === this.#token && project.info) this.status = status;
    } catch (e) {
      console.warn('[kalem] session_status', e);
    }
  }

  refreshSoon(): void {
    this.#cancelSoon();
    this.#timer = later('stats.refresh', STATS_REFRESH_MS, () => {
      this.#timer = null;
      void this.refresh();
    });
  }

  reset(): void {
    this.#cancelSoon();
    this.#token++;
    this.status = null;
  }

  #cancelSoon(): void {
    this.#timer?.();
    this.#timer = null;
  }
}

function ratio(done: number, target: number | null): number | null {
  return target ? Math.min(1, done / target) : null;
}

const numberFormats = new Map<string, Intl.NumberFormat>();

export function formatNumber(n: number): string {
  const tag = intlTag();
  let f = numberFormats.get(tag);
  if (!f) numberFormats.set(tag, (f = new Intl.NumberFormat(tag)));
  return f.format(n);
}

export function formatCount(n: number, unit: CountUnit): string {
  return countText(formatNumber(n), Math.abs(n) === 1, unit);
}

export function countText(n: string, one: boolean, unit: CountUnit): string {
  if (unit === 'words') return t(one ? 'count.word1' : 'count.words', { n });
  return t(one ? 'count.char1' : 'count.chars', { n });
}

export const stats = new StatsStore();
