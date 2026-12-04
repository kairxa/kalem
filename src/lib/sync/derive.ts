import type { SyncSaveStamp } from '../ipc/types/SyncSaveStamp';
import { assertNever } from './assertNever';
import type { SyncKeyKind } from '../ipc/types/SyncKeyKind';
import type { SyncKeyNotice } from '../ipc/types/SyncKeyNotice';
import type { SyncKeysWait } from '../ipc/types/SyncKeysWait';
import type { SyncHistoryPublication } from '../ipc/types/SyncHistoryPublication';
import type { SyncRoundKind } from '../ipc/types/SyncRoundKind';
import type { SyncSnapshot } from '../ipc/types/SyncSnapshot';
import type { SyncStateError } from '../ipc/types/SyncStateError';
import type { SyncVaultStatus } from '../ipc/types/SyncVaultStatus';
import { formatDate } from '../i18n/dates';
import { formatTime, waitText } from './ago';
import { ts, type SyncMessageKey } from './i18n';

export const SYNCING_DELAY_MS = 1500;

export type Pill =
  | { kind: 'none' }
  | { kind: 'off'; reason: 'other_window' | 'no_lock_support' }
  | { kind: 'update' }
  | { kind: 'ask' }
  | { kind: 'auth'; deleted: boolean }
  | { kind: 'held' }
  | { kind: 'payment' }
  | { kind: 'paused410' }
  | { kind: 'dayBudget' }
  | { kind: 'stateError'; error: SyncStateError }
  | { kind: 'flushRefused' }
  | { kind: 'noResend' }
  | { kind: 'offline' }
  | { kind: 'quota' }
  | { kind: 'keys'; wait: SyncKeysWait }
  | { kind: 'provisional' }
  | { kind: 'historyDamaged' }
  | { kind: 'historyUpdate' }
  | { kind: 'historyCapacity' }
  | { kind: 'thinning'; remaining: number }
  | { kind: 'clockExhausted' }
  | { kind: 'syncing'; n: number | null }
  | { kind: 'synced'; settledAt: number | null; held: number };

export type PillTone = 'ok' | 'busy' | 'warn' | 'bad' | 'neutral';

export function pillState(snapshot: SyncSnapshot | null, nowMs: number, roundActiveSinceMs: number | null, saved?: SyncSaveStamp): Pill {
  if (!snapshot) return { kind: 'none' };
  if (snapshot.run.kind === 'off') {
    if (!snapshot.bound) return { kind: 'none' };
    if (snapshot.run.reason === 'other_window' || snapshot.run.reason === 'no_lock_support')
      return { kind: 'off', reason: snapshot.run.reason };
    return { kind: 'none' };
  }
  if (snapshot.ask?.kind === 'join_existing' && snapshot.stop !== 'client_too_old') return { kind: 'ask' };
  const book = snapshot.book;
  if (snapshot.stop === 'client_too_old' && (book || snapshot.ask)) return { kind: 'update' };
  if (!book) return { kind: 'none' };
  if (snapshot.ask !== null || book.pause?.kind === 'different_book') return { kind: 'ask' };
  if (snapshot.stop === 'unauthorized') return { kind: 'auth', deleted: snapshot.deleted_on !== null };
  if (snapshot.stop === 'held') return { kind: 'held' };
  if (snapshot.stop === 'read_only') return { kind: 'payment' };
  if (book.paused_410) return { kind: 'paused410' };
  if (snapshot.limits_now?.day_paused_until != null) return { kind: 'dayBudget' };
  if (book.state_not_saved) return { kind: 'stateError', error: book.state_error ?? 'other' };
  if (book.flush_refused) return { kind: 'flushRefused' };
  if (book.pause?.kind === 'no_resend') return { kind: 'noResend' };
  if (snapshot.offline) return { kind: 'offline' };
  if (snapshot.limits_now?.quota === true) return { kind: 'quota' };
  if (book.keys === 'waiting' && book.keys_wait !== null) return { kind: 'keys', wait: book.keys_wait };
  const historyWait = book.history_wait;
  if (historyWait !== null && historyWait !== 'damaged') {
    switch (historyWait) {
      case 'reading':
        return book.provisional ? { kind: 'provisional' } : { kind: 'syncing', n: null };
      case 'needs_update': return { kind: 'historyUpdate' };
      case 'capacity': return { kind: 'historyCapacity' };
      default: return assertNever(historyWait);
    }
  }
  if (book.write_stop === 'clock_exhausted') return { kind: 'clockExhausted' };
  if (book.thinning_until !== null && book.thinning_until > nowMs)
    return { kind: 'thinning', remaining: book.thinning_until - nowMs };
  if (historyWait === 'damaged') return { kind: 'historyDamaged' };
  const pause = book.pause;
  const counted = pause?.kind === 'first_sync' || pause?.kind === 'bulk_delete' ? pause.n : null;
  const observed = book.observed_save;
  const awaitingSnapshot = saved !== undefined &&
    (saved.instance !== observed?.instance || saved.generation > observed.generation);
  if (counted !== null || book.local_pending || book.last_settled === null || awaitingSnapshot || book.stage !== 'idle' && roundActiveSinceMs !== null && nowMs - roundActiveSinceMs >= SYNCING_DELAY_MS)
    return { kind: 'syncing', n: counted };
  return { kind: 'synced', settledAt: book.last_settled, held: heldCount(book) };
}

export function heldCount(book: SyncVaultStatus): number {
  const keys = book.counts.filter((c) => c.home === 'row' || c.home === 'row_and_pill').reduce((n, c) => n + c.n, 0);
  const rounds = book.round_notices.filter(
    (n) => (n.home === 'row' || n.home === 'row_and_pill') && ROUND_ROWS[n.kind] !== null,
  ).length;
  return keys + rounds;
}

export function pillTone(pill: Pill): PillTone {
  switch (pill.kind) {
    case 'none':
    case 'off':
      return 'neutral';
    case 'syncing':
    case 'provisional':
      return 'busy';
    case 'synced':
      return pill.held > 0 ? 'warn' : 'ok';
    case 'noResend':
    case 'offline':
    case 'historyDamaged':
    case 'thinning':
      return 'warn';
    case 'keys':
      return pill.wait === 'signed_out' ? 'neutral' : 'bad';
    case 'update':
    case 'ask':
    case 'auth':
    case 'held':
    case 'payment':
    case 'paused410':
    case 'dayBudget':
    case 'stateError':
    case 'flushRefused':
    case 'quota':
    case 'historyUpdate':
    case 'historyCapacity':
    case 'clockExhausted':
      return 'bad';
    default: return assertNever(pill);
  }
}

export function pillProblem(pill: Pill): boolean {
  return pillTone(pill) === 'warn' || pillTone(pill) === 'bad';
}

export function pillKeys(pill: Pill): { text: SyncMessageKey; textVars: Record<string, string | number>; desc: SyncMessageKey; descVars: Record<string, string | number> } {
  switch (pill.kind) {
    case 'none':
      return { text: 'sync.pill.off', textVars: {}, desc: 'sync.pill.off', descVars: {} };
    case 'off':
      return { text: 'sync.pill.off', textVars: {}, desc: pill.reason === 'other_window' ? 'sync.off.otherWindow' : 'sync.off.noLock', descVars: {} };
    case 'update':
      return { text: 'sync.stop.updatePill', textVars: {}, desc: 'sync.stop.updateScreen', descVars: {} };
    case 'ask':
      return { text: 'sync.pill.ask', textVars: {}, desc: 'sync.pill.ask', descVars: {} };
    case 'auth':
      return { text: 'sync.stop.authPill', textVars: {}, desc: pill.deleted ? 'sync.stop.authDeleted' : 'sync.stop.authScreen', descVars: {} };
    case 'held':
      return { text: 'sync.stop.heldPill', textVars: {}, desc: 'sync.stop.heldScreen', descVars: {} };
    case 'payment':
      return { text: 'sync.stop.paymentPill', textVars: {}, desc: 'sync.stop.paymentStill', descVars: {} };
    case 'paused410':
      return { text: 'sync.stop.paused410Pill', textVars: {}, desc: 'sync.stop.paused410Screen', descVars: {} };
    case 'dayBudget':
      return { text: 'sync.stop.dayPill', textVars: {}, desc: 'sync.stop.dayScreen', descVars: {} };
    case 'stateError':
      return { text: 'sync.stop.statePill', textVars: {}, desc: 'sync.stop.stateScreen', descVars: {} };
    case 'flushRefused':
      return { text: 'sync.stop.flushRefusedPill', textVars: {}, desc: 'sync.stop.flushRefusedScreen', descVars: {} };
    case 'noResend':
      return { text: 'sync.stop.noResendPill', textVars: {}, desc: 'sync.row.needsUpdate', descVars: {} };
    case 'offline':
      return { text: 'sync.pill.offline', textVars: {}, desc: 'sync.pill.offlineSentence', descVars: {} };
    case 'quota':
      return { text: 'sync.pill.quota', textVars: {}, desc: 'sync.row.quota', descVars: {} };
    case 'keys':
      return {
        text: pill.wait === 'signed_out' ? 'sync.keys.signedOut' : pill.wait === 'other_account' ? 'sync.keys.otherAccount' : 'sync.keys.store',
        textVars: {},
        desc: pill.wait === 'signed_out' ? 'sync.keys.signedOut' : pill.wait === 'other_account' ? 'sync.keys.otherAccount' : 'sync.keys.store',
        descVars: {},
      };
    case 'provisional':
      return { text: 'sync.pill.syncing', textVars: {}, desc: 'sync.history.provisional', descVars: {} };
    case 'historyDamaged':
      return { text: 'sync.history.damagedPill', textVars: {}, desc: 'sync.history.damaged', descVars: {} };
    case 'historyUpdate':
      return { text: 'sync.stop.noResendPill', textVars: {}, desc: 'sync.row.needsUpdate', descVars: {} };
    case 'historyCapacity':
      return { text: 'sync.stop.paused410Pill', textVars: {}, desc: 'sync.row.historyEvidenceCapacity', descVars: {} };
    case 'thinning':
      return { text: 'sync.stop.paused410Pill', textVars: {}, desc: 'sync.history.thinningWait', descVars: { time: waitText(pill.remaining) } };
    case 'clockExhausted':
      return { text: 'sync.stop.clockPill', textVars: {}, desc: 'sync.stop.clockScreen', descVars: {} };
    case 'syncing':
      if (pill.n === null) return { text: 'sync.pill.syncing', textVars: {}, desc: 'sync.pill.syncing', descVars: {} };
      if (pill.n === 1) return { text: 'sync.pill.syncingOne', textVars: {}, desc: 'sync.pill.syncingOne', descVars: {} };
      return { text: 'sync.pill.syncingN', textVars: { n: pill.n }, desc: 'sync.pill.syncingN', descVars: { n: pill.n } };
    case 'synced':
      if (pill.held === 0) return { text: 'sync.pill.syncedAgo', textVars: {}, desc: 'sync.pill.syncedSentence', descVars: {} };
      if (pill.held === 1)
        return { text: 'sync.pill.syncedAgo', textVars: {}, desc: 'sync.pill.syncedExceptOne', descVars: {} };
      return { text: 'sync.pill.syncedAgo', textVars: {}, desc: 'sync.pill.syncedExcept', descVars: { n: pill.held } };
    default: return assertNever(pill);
  }
}

export function pillVisible(pill: Pill, ago: string): string {
  const k = pillKeys(pill);
  if (pill.kind !== 'synced') return ts(k.text, k.textVars);
  const base = ts(k.text, { ago });
  if (pill.held === 0) return base;
  const count = pill.held === 1 ? ts('sync.rows.countOne') : ts('sync.rows.countN', { n: pill.held });
  return `${base} · ${count}`;
}

export function pillSentence(pill: Pill, snapshot: SyncSnapshot | null): string {
  const k = pillKeys(pill);
  if (pill.kind === 'dayBudget') {
    const until = snapshot?.limits_now?.day_paused_until ?? null;
    return ts(k.desc, { time: until === null ? '' : formatTime(until) });
  }
  if (pill.kind === 'auth' && pill.deleted) {
    const day = snapshot?.deleted_on ?? null;
    return ts(k.desc, { day: day === null ? '' : formatDate(new Date(day)) });
  }
  if (pill.kind === 'stateError') {
    const error = pill.error === 'disk_full' ? ts('sync.stop.stateErrFull') : pill.error === 'denied' ? ts('sync.stop.stateErrDenied') : ts('sync.stop.stateErrOther');
    return ts(k.desc, { error });
  }
  return ts(k.desc, k.descVars);
}

export type StopScreen =
  | { kind: 'update' }
  | { kind: 'auth'; deletedOn: number | null }
  | { kind: 'payment' }
  | { kind: 'held' }
  | { kind: 'paused410' }
  | { kind: 'dayBudget'; until: number }
  | { kind: 'stateError'; error: SyncStateError }
  | { kind: 'flushRefused' }
  | { kind: 'noResend' }
  | { kind: 'offline' }
  | { kind: 'clockExhausted' };

export function stops(snapshot: SyncSnapshot | null): StopScreen[] {
  if (!snapshot) return [];
  const out: StopScreen[] = [];
  if (snapshot.stop === 'client_too_old') out.push({ kind: 'update' });
  if (snapshot.stop === 'unauthorized') out.push({ kind: 'auth', deletedOn: snapshot.deleted_on });
  if (snapshot.stop === 'held') out.push({ kind: 'held' });
  if (snapshot.stop === 'read_only') out.push({ kind: 'payment' });
  const book = snapshot.book;
  if (book?.paused_410) out.push({ kind: 'paused410' });
  const until = snapshot.limits_now?.day_paused_until;
  if (until != null) out.push({ kind: 'dayBudget', until });
  if (book?.state_not_saved) out.push({ kind: 'stateError', error: book.state_error ?? 'other' });
  if (book?.flush_refused) out.push({ kind: 'flushRefused' });
  if (book?.pause?.kind === 'no_resend') out.push({ kind: 'noResend' });
  if (snapshot.offline) out.push({ kind: 'offline' });
  if (book?.write_stop === 'clock_exhausted') out.push({ kind: 'clockExhausted' });
  return out;
}

export function historyStatus(publication: SyncHistoryPublication, confirmed: boolean): SyncMessageKey[] {
  if (!publication.enabled) return [];
  const lines: SyncMessageKey[] = [];
  if (publication.reserve || publication.first_blocked) lines.push('sync.history.pausePill');
  if (publication.unprovable_signing_key) lines.push('sync.history.statusUnprovable');
  if (publication.parked_oid) lines.push('sync.history.statusParked');
  if (lines.length === 0) {
    if (publication.pending_uploads > 0) lines.push('sync.history.statusWaiting');
    else if (confirmed) lines.push(publication.exclusion?.reasons.length ? 'sync.history.statusExcluded' : 'sync.history.statusSaved');
  }
  if (publication.gap) lines.push('sync.history.statusGap');
  return lines;
}

type RowNavigate = 'review' | 'open';

interface RowMap {
  line: SyncMessageKey;
  noname: SyncMessageKey | null;
  navigate: RowNavigate | null;
  retry: boolean;
  download: boolean;
}

const KEY_ROWS: Record<SyncKeyKind, RowMap | null> = {
  held_rewrite: { line: 'sync.row.heldRewrite', noname: 'sync.row.heldRewriteNoname', navigate: 'review', retry: true, download: false },
  held_rewrite_own: { line: 'sync.row.heldRewriteOwn', noname: 'sync.row.heldRewriteOwnNoname', navigate: 'review', retry: true, download: false },
  broken_local: { line: 'sync.row.brokenLocal', noname: 'sync.row.brokenLocalNoname', navigate: 'review', retry: false, download: false },
  unparseable: { line: 'sync.row.brokenLocal', noname: 'sync.row.brokenLocalNoname', navigate: 'review', retry: false, download: false },
  repaired_from_vault: null,
  unsafe_name: { line: 'sync.row.unsafeName', noname: 'sync.row.unsafeNameNoname', navigate: 'open', retry: false, download: false },
  case_twins: { line: 'sync.row.caseTwins', noname: 'sync.row.caseTwinsNoname', navigate: 'open', retry: false, download: false },
  folder_merge: { line: 'sync.row.folderMerge', noname: null, navigate: 'open', retry: false, download: false },
  renamed_to_free: { line: 'sync.row.renamedToFree', noname: 'sync.row.renamedToFreeNoname', navigate: 'open', retry: false, download: false },
  case_folder: { line: 'sync.row.caseFolder', noname: 'sync.row.caseFolderNoname', navigate: 'open', retry: false, download: false },
  held_normaliser: { line: 'sync.row.heldNormaliser', noname: 'sync.row.heldNormaliserNoname', navigate: 'open', retry: true, download: false },
  locked_path: { line: 'sync.row.lockedPath', noname: 'sync.row.lockedPathNoname', navigate: 'open', retry: false, download: false },
  unreadable_file: { line: 'sync.row.unreadable', noname: 'sync.row.unreadableNoname', navigate: 'open', retry: false, download: false },
  frozen_behind_held: { line: 'sync.row.waitBehind', noname: 'sync.row.waitBehindNoname', navigate: 'open', retry: true, download: false },
  occupied_target: { line: 'sync.row.waitBehind', noname: 'sync.row.waitBehindNoname', navigate: 'open', retry: true, download: false },
  claim_waits_held: { line: 'sync.row.waitBehind', noname: 'sync.row.waitBehindNoname', navigate: 'open', retry: true, download: false },
  merge_waits_held: { line: 'sync.row.waitBehind', noname: 'sync.row.waitBehindNoname', navigate: 'open', retry: true, download: false },
  rename_waits_held: { line: 'sync.row.waitBehind', noname: 'sync.row.waitBehindNoname', navigate: 'open', retry: true, download: false },
  unplaced: { line: 'sync.row.unplaced', noname: 'sync.row.unplacedNoname', navigate: 'open', retry: true, download: false },
  deferred: { line: 'sync.row.unplaced', noname: 'sync.row.unplacedNoname', navigate: 'open', retry: true, download: false },
  shadowed: { line: 'sync.row.unplaced', noname: 'sync.row.unplacedNoname', navigate: 'open', retry: true, download: false },
  unopenable: { line: 'sync.row.unopenable', noname: 'sync.row.unopenableNoname', navigate: 'open', retry: false, download: false },
  blob_parked: { line: 'sync.row.parked413', noname: 'sync.row.parked413Noname', navigate: 'open', retry: false, download: false },
  parked_sends_nothing: null,
  different_book: null,
  remote_lost_object: null,
  kept_file_waits_bytes: null,
  stash_to_kept: { line: 'sync.row.stashKept', noname: null, navigate: null, retry: false, download: false },
  edit_beat_delete: null,
  kept_over_delete: null,
  kept_ours_copy: null,
  kept_synced: null,
  kept_old_id: null,
  claim_waits_layout: null,
  rename_waits_key: null,
  merge_waits_bytes: null,
  merge_waits_parked: null,
  delete_waits_behind: null,
  contradicted_waits_fetch: null,
  stash_home: null,
  placed_after_grace: null,
  ident_joined: null,
  uploaded_again: null,
  first_sync_info: null,
  old_copy: null,
  first_sync_protection: { line: 'sync.first.protectionFailed', noname: null, navigate: null, retry: true, download: false },
  failed_apply: { line: 'sync.row.failedApply', noname: 'sync.row.failedApplyNoname', navigate: 'open', retry: true, download: false },
  needs_update: { line: 'sync.row.needsUpdate', noname: null, navigate: null, retry: false, download: true },
  history_wait: { line: 'sync.row.unplaced', noname: 'sync.row.unplacedNoname', navigate: 'open', retry: true, download: false },
  older_copy: { line: 'sync.row.olderCopy', noname: 'sync.older.title', navigate: 'open', retry: false, download: false },
};

const ROUND_ROWS: Record<SyncRoundKind, RowMap | null> = {
  stale_version: null,
  old_copy: null,
  fetch412: null,
  key_missed_fetch: null,
  file_stale_rescan: null,
  lost_write_resend: null,
  push_failed_retry: null,
  apply_failed_retry: null,
  seal_failed: null,
  failed_apply: { line: 'sync.row.failedApplyNoname', noname: null, navigate: null, retry: true, download: false },
  edge_paused: null,
  writes_parked413: { line: 'sync.row.parked413Noname', noname: null, navigate: null, retry: false, download: false },
  reads_parked_update: { line: 'sync.row.needsUpdate', noname: null, navigate: null, retry: false, download: true },
  history_evidence_capacity: { line: 'sync.row.historyEvidenceCapacity', noname: null, navigate: null, retry: false, download: false },
  relist_pause: null,
};

export interface AttentionRow {
  id: string;
  kind: SyncKeyKind | SyncRoundKind | 'quota' | 'near_cap' | 'history_damaged' | 'history_provisional' | 'history_reserve';
  line: SyncMessageKey;
  vars: Record<string, string | number>;
  nodeId: string | null;
  navigate: RowNavigate | null;
  retry: boolean;
  download: boolean;
  billing: boolean;
}

export function attention(snapshot: SyncSnapshot | null, view = snapshot?.account?.view): AttentionRow[] {
  const book = snapshot?.book;
  const out: AttentionRow[] = [];
  book?.key_notices.forEach((n, i) => {
    if (n.kind === 'history_wait' && book.history_wait != null) return;
    const row = keyRow(n, `key:${i}:${n.kind}`);
    if (row) out.push(row);
  });
  book?.round_notices.forEach((n, i) => {
    if (n.home !== 'row' && n.home !== 'row_and_pill') return;
    const map = ROUND_ROWS[n.kind];
    if (!map) return;
    out.push({ id: `round:${i}:${n.kind}`, kind: n.kind, line: map.line, vars: {}, nodeId: null, navigate: null, retry: map.retry, download: map.download, billing: false });
  });
  if (book?.history_wait === 'needs_update' && !out.some((row) => row.line === 'sync.row.needsUpdate' && row.download))
    out.push({ id: 'history:update', kind: 'reads_parked_update', line: 'sync.row.needsUpdate', vars: {}, nodeId: null, navigate: null, retry: false, download: true, billing: false });
  if (book?.history_wait === 'damaged')
    out.push({ id: 'history:damaged', kind: 'history_damaged', line: 'sync.history.damaged', vars: {}, nodeId: null, navigate: null, retry: false, download: false, billing: false });
  if (book?.history_wait != null && book.provisional)
    out.push({ id: 'history:provisional', kind: 'history_provisional', line: 'sync.history.provisional', vars: {}, nodeId: null, navigate: null, retry: false, download: false, billing: false });
  const publication = book?.history_publication;
  if (publication?.enabled && (publication.reserve || publication.first_blocked)) {
    const resource = publication.reserve?.resource;
    const until = publication.reserve?.until;
    const line = resource === 'writes' ? (until == null ? 'sync.history.reserveWritesNoTime' : 'sync.history.reserveWrites')
      : resource === 'objects' ? 'sync.history.reserveObjects'
        : publication.first_blocked ? 'sync.history.firstBlocked' : 'sync.history.reserveBytes';
    const retry = resource !== 'writes';
    out.push({
      id: 'history:reserve', kind: 'history_reserve', line,
      vars: resource === 'writes' && until != null ? { time: formatTime(until) } : {},
      nodeId: null, navigate: null, retry, download: false,
      billing: retry && (view?.state === 'trial' || view?.state === 'none'),
    });
  }
  if (snapshot?.limits_now?.quota === true)
    out.push({ id: 'limits:quota', kind: 'quota', line: 'sync.row.quota', vars: {}, nodeId: null, navigate: null, retry: false, download: false, billing: true });
  if (snapshot?.limits_now?.near_cap === true)
    out.push({ id: 'limits:near_cap', kind: 'near_cap', line: 'sync.row.nearCap', vars: {}, nodeId: null, navigate: null, retry: false, download: false, billing: true });
  return out;
}

function keyRow(n: SyncKeyNotice, id: string): AttentionRow | null {
  if (n.home !== 'row' && n.home !== 'row_and_pill') return null;
  const map = KEY_ROWS[n.kind];
  if (!map) return null;
  if (n.kind === 'case_twins') {
    return {
      id,
      kind: n.kind,
      line: map.noname ?? map.line,
      vars: {},
      nodeId: n.node_id,
      navigate: n.node_id ? map.navigate : null,
      retry: map.retry,
      download: map.download,
      billing: false,
    };
  }
  if (n.name === null && map.noname) return { id, kind: n.kind, line: map.noname, vars: {}, nodeId: null, navigate: null, retry: map.retry, download: map.download, billing: false };
  return {
    id,
    kind: n.kind,
    line: map.line,
    vars: n.name === null ? {} : { file: n.name },
    nodeId: n.node_id,
    navigate: n.node_id ? map.navigate : null,
    retry: map.retry,
    download: map.download,
    billing: false,
  };
}

function toastLine(n: { kind: SyncKeyKind; name: string | null }): { line: SyncMessageKey; vars: Record<string, string | number> } | null {
  if (n.kind !== 'repaired_from_vault') return null;
  if (n.name === null) return { line: 'sync.row.repairedToastNoname', vars: {} };
  return { line: 'sync.row.repairedToast', vars: { file: n.name } };
}

export interface ToastNotice {
  key: string;
  line: SyncMessageKey;
  vars: Record<string, string | number>;
}

export function toastNotices(book: SyncVaultStatus | null): ToastNotice[] {
  if (!book) return [];
  const out: ToastNotice[] = [];
  for (const n of book.key_notices) {
    if (n.home !== 'toast') continue;
    const line = toastLine(n);
    if (line) out.push({ key: `${n.kind}:${n.name ?? ''}`, line: line.line, vars: line.vars });
  }
  return out;
}
