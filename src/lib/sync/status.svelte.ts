import { onSyncAccountChange, onSyncStatus, sync } from '../ipc/sync';
import type { SyncSnapshot } from '../ipc/types/SyncSnapshot';
import { later } from '../timers';
import { SYNCING_DELAY_MS } from './derive';

export const RETRY_BUSY_MS = 5_000;

export interface StatusDeps {
  read: () => Promise<SyncSnapshot>;
  listen: (cb: (snapshot: SyncSnapshot) => void) => Promise<() => void>;
}

const live: StatusDeps = { read: () => sync.syncStatus(), listen: (cb) => onSyncStatus(cb) };

class SyncStatusStore {
  snapshot = $state.raw<SyncSnapshot | null>(null);
  roundActiveSince = $state<number | null>(null);
  retryBusy = $state(false);
  retryThrottled = $state(false);
  #started = false;
  accountEpoch = $state(0);
  #signedIn = false;
  #offAccount: (() => void) | null = null;
  #observers = new Set<(snapshot: SyncSnapshot) => void>();
  #heard = 0;
  #off: (() => void) | null = null;
  #cancelBusy: (() => void) | null = null;
  #cancelDelay: (() => void) | null = null;

  async start(deps: StatusDeps = live): Promise<void> {
    if (this.#started) return;
    this.#started = true;
    try {
      this.#off = await deps.listen((s) => this.#event(s));
    } catch (e) {
      console.warn('[kalem] onSyncStatus', e);
      this.#started = false;
      return;
    }
    this.#offAccount = onSyncAccountChange(() => { this.accountEpoch++; });
    const heard = this.#heard;
    try {
      const s = await deps.read();
      if (this.#heard === heard) this.#apply(s);
    } catch (e) {
      console.warn('[kalem] sync_status', e);
    }
  }

  observe(observer: (snapshot: SyncSnapshot) => void): () => void {
    this.#observers.add(observer);
    return () => { this.#observers.delete(observer); };
  }

  stop(): void {
    this.#off?.();
    this.#off = null;
    this.#offAccount?.();
    this.#offAccount = null;
    this.#started = false;
  }

  async retry(): Promise<void> {
    this.retryThrottled = false;
    this.retryBusy = true;
    this.#cancelBusy?.();
    this.#cancelBusy = later('sync.retryBusy', RETRY_BUSY_MS, () => {
      this.#cancelBusy = null;
      this.retryBusy = false;
    });
    try {
      await sync.syncRetry();
    } catch (e) {
      this.#cancelBusy?.();
      this.#cancelBusy = null;
      this.retryBusy = false;
      throw e;
    }
  }

  reset(): void {
    this.stop();
    this.#cancelBusy?.();
    this.#cancelDelay?.();
    this.#cancelBusy = this.#cancelDelay = null;
    this.snapshot = null;
    this.#signedIn = false;
    this.roundActiveSince = null;
    this.retryThrottled = false;
    this.retryBusy = false;
    this.#heard = 0;
  }

  #event(s: SyncSnapshot): void {
    this.#heard++;
    if (this.snapshot && s.worker_session < this.snapshot.worker_session) return;
    this.#apply(s);
    for (const observer of this.#observers) observer(s);
  }

  #apply(s: SyncSnapshot): void {
    const active = s.book !== null && s.book.stage !== 'idle';
    if (active && this.roundActiveSince === null) {
      this.roundActiveSince = Date.now();
      this.#cancelDelay?.();
      this.#cancelDelay = later('sync.syncingDelay', SYNCING_DELAY_MS, () => {
        this.#cancelDelay = null;
        if (this.roundActiveSince !== null) this.roundActiveSince = 0;
      });
    } else if (!active) {
      this.#cancelDelay?.();
      this.#cancelDelay = null;
      this.roundActiveSince = null;
    }
    if (s.run.kind === 'running') {
      if (this.#signedIn && !s.account) this.accountEpoch++;
      this.#signedIn = s.account !== null;
    }
    const before = this.snapshot;
    if (!s.account || before?.worker_session !== s.worker_session) this.retryThrottled = false;
    else if (s.retry_throttled !== undefined && s.retry_throttled !== before.retry_throttled) this.retryThrottled = true;
    this.snapshot = s;
    this.#cancelBusy?.();
    this.#cancelBusy = null;
    this.retryBusy = false;
  }
}

export const syncStatus = new SyncStatusStore();
