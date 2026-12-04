import { getLocale } from '../i18n';
import { isoOfDate } from '../i18n/dates';
import { KalemError } from '../ipc';
import { sync } from '../ipc/sync';
import type { SyncNotice } from '../ipc/types/SyncNotice';
import { later } from '../timers';
import type { SyncMessageKey } from './i18n';
import { syncStatus } from './status.svelte';

export function noticeText(notice: SyncNotice) {
  return getLocale() === 'id'
    ? { title: notice.title_id, body: notice.body_id }
    : { title: notice.title_en, body: notice.body_en };
}

export function noticeError(error: unknown, writing = false): SyncMessageKey {
  if (error instanceof KalemError) {
    if (error.kind === 'busy') return 'sync.flow.busy';
    if (error.kind === 'io' && (writing || error.message.endsWith("Sync's notices can't be saved right now"))) return 'sync.flow.io';
  }
  return 'sync.generic.unreachable';
}

export async function noticeCall<T>(request: Promise<T>, onSlow: () => void): Promise<T> {
  const cancel = later('sync.noticeCall', 10_000, onSlow);
  try {
    return await request;
  } finally {
    cancel();
  }
}

class Notices {
  rev = $state<string | null>(null);
  rows = $state.raw<SyncNotice[] | null>(null);
  loading = $state(false);
  error = $state<SyncMessageKey | null>(null);
  hidden = $state.raw<ReadonlySet<string>>(new Set());
  today = $state(isoOfDate(new Date()));
  #sequence = 0;
  #epoch = 0;
  #dismissals = $state.raw<ReadonlySet<string>>(new Set());

  get epoch(): number {
    return this.#epoch;
  }

  get visible(): SyncNotice[] {
    return (this.rows ?? []).filter((row) => !row.dismissed && !this.#dismissals.has(row.id));
  }

  get banner(): SyncNotice | undefined {
    return this.rows?.find((row) => row.severity === 'urgent' && this.today < row.effective_on && !this.hidden.has(row.id))
      ?? this.visible.find((row) => row.severity === 'change');
  }

  async load(): Promise<void> {
    if (!syncStatus.snapshot?.account) return;
    const sequence = ++this.#sequence;
    const current = () => sequence === this.#sequence && !!syncStatus.snapshot?.account;
    this.loading = true;
    this.error = null;
    try {
      const reply = await noticeCall(sync.syncNotices(), () => {
        if (!current()) return;
        this.loading = false;
        this.error = 'sync.generic.unreachable';
      });
      if (current()) {
        this.rev = reply.rev;
        this.rows = reply.notices;
        this.error = null;
      }
    } catch (error) {
      if (current()) this.error = noticeError(error);
    } finally {
      if (current()) this.loading = false;
    }
  }

  async dismiss(id: string, onSlow: () => void): Promise<SyncMessageKey | null> {
    if (!syncStatus.snapshot?.account || this.#dismissals.has(id)) return null;
    const epoch = this.#epoch;
    this.#dismissals = new Set([...this.#dismissals, id]);
    try {
      await noticeCall(sync.syncNoticeDismiss(id), () => {
        if (epoch === this.#epoch && syncStatus.snapshot?.account) onSlow();
      });
      return null;
    } catch (error) {
      if (epoch !== this.#epoch || !syncStatus.snapshot?.account) return null;
      this.#dismissals = new Set([...this.#dismissals].filter((known) => known !== id));
      return noticeError(error, true);
    }
  }

  hide(id: string): void {
    this.hidden = new Set([...this.hidden, id]);
  }

  reset(): void {
    this.#sequence++;
    this.#epoch++;
    this.rev = null;
    this.rows = null;
    this.loading = false;
    this.error = null;
    this.#dismissals = new Set();
  }
}

export const serviceNotices = new Notices();
