import type { SyncSnapshot } from '../ipc/types/SyncSnapshot';

const MAX_RECENT = 20;

export function syncStateTokens(s: SyncSnapshot): string[] {
  const out: string[] = [];
  out.push(s.run.kind === 'running' ? 'run:running' : `run:${s.run.reason}`);
  if (s.account) {
    out.push(s.account.kit_pending ? 'account:kit_pending' : 'account:signed_in');
  } else {
    out.push('account:signed_out');
  }
  if (!s.keychain_ok) out.push('keychain:unavailable');
  if (s.offline) out.push('network:offline');
  if (s.live_off) out.push('live:off_1003');
  if (s.stop) out.push(`stop:${s.stop}`);
  if (s.notice_code) {
    out.push(s.notice_code.kind === 'other' ? 'notice:other' : `notice:${s.notice_code.kind}`);
  }
  if (s.limits_now) {
    if (s.limits_now.quota) out.push('limit:quota');
    if (s.limits_now.near_cap) out.push('limit:near_cap');
    if (s.limits_now.day_paused_until !== null) out.push('limit:day_paused');
  }
  if (s.book) {
    out.push(`stage:${s.book.stage}`);
    out.push(`keys:${s.book.keys}`);
    if (s.book.keys_wait) out.push(`keys_wait:${s.book.keys_wait}`);
    if (s.book.pause) out.push(`pause:${s.book.pause.kind}`);
    if (s.book.state_not_saved) out.push(`state_error:${s.book.state_error ?? 'other'}`);
    if (s.book.paused_410) out.push('pause:reconcile_410');
    if (s.book.flush_refused) out.push('pause:flush_refused');
    if (s.book.history_wait) out.push(`history_wait:${s.book.history_wait}`);
    if (s.book.write_stop) out.push(`write_stop:${s.book.write_stop}`);
    if (s.book.provisional) out.push('book:provisional');
  }
  if (s.ask) out.push(`ask:${s.ask.kind}`);
  return out;
}

export class SyncStateHistory {
  #tokens: string[] = [];

  record(snapshot: SyncSnapshot | null): void {
    if (!snapshot) return;
    for (const token of syncStateTokens(snapshot)) {
      const idx = this.#tokens.indexOf(token);
      if (idx !== -1) this.#tokens.splice(idx, 1);
      this.#tokens.push(token);
    }
    if (this.#tokens.length > MAX_RECENT) {
      this.#tokens.splice(0, this.#tokens.length - MAX_RECENT);
    }
  }

  read(): string[] {
    return [...this.#tokens];
  }

  clear(): void {
    this.#tokens = [];
  }
}
