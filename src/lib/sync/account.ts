import { assertNever } from './assertNever';
import type { SyncAccountNotice } from '../ipc/types/SyncAccountNotice';
import type { SyncAccountStatus } from '../ipc/types/SyncAccountStatus';
import type { SyncAccountView } from '../ipc/types/SyncAccountView';
import type { SyncKeysStore } from '../ipc/types/SyncKeysStore';
import type { SyncLoginKind } from '../ipc/types/SyncLoginKind';
import type { SyncPlatform } from '../ipc/types/SyncPlatform';
import type { SyncUnavailable } from '../ipc/types/SyncUnavailable';
import type { SyncMessageKey } from './i18n';

export const LOGIN_KEYS: Record<SyncLoginKind, SyncMessageKey> = {
  username: 'sync.account.signedInUsername',
  number: 'sync.account.signedInNumber',
};

export const STATE_KEYS: Record<SyncAccountStatus, SyncMessageKey> = {
  trial: 'sync.account.stateTrial',
  active: 'sync.account.stateActive',
  read_only: 'sync.account.stateReadOnly',
  none: 'sync.account.stateNone',
};

export const PLATFORM_KEYS: Record<SyncPlatform, SyncMessageKey> = {
  windows: 'sync.devices.platformWindows',
  mac_os: 'sync.devices.platformMacOs',
  linux: 'sync.devices.platformLinux',
  android: 'sync.devices.platformAndroid',
  ios: 'sync.devices.platformIos',
  web: 'sync.devices.platformWeb',
};

export const KEYS_STORE_KEYS: Record<SyncKeysStore, SyncMessageKey> = {
  keychain: 'sync.keys.keychain',
  prompt: 'sync.keys.prompt',
};

export const UNAVAILABLE_KEYS: Record<SyncUnavailable, SyncMessageKey> = {
  offline: 'sync.account.offline',
  stopped: 'sync.account.stopped',
  keys_unavailable: 'sync.keys.unavailable',
};

export function kitState(kitPending: boolean, savedDay: string | null): 'pending' | 'saved' | 'none' {
  if (kitPending) return 'pending';
  return savedDay === null ? 'none' : 'saved';
}

export function showTrialUntil(state: SyncAccountStatus): boolean {
  return state === 'trial';
}

export function showDeleteOn(state: SyncAccountStatus): boolean {
  return state !== 'active';
}

const DAY_MS = 86_400_000;

export function trialReminder(view: SyncAccountView, now: number): 'ending' | 'today' | 'ended' | null {
  const remaining = view.trial_until - now;
  if (view.state === 'read_only' && view.paid_until === null && remaining <= 0 && view.delete_on > now) return 'ended';
  if (view.state !== 'trial' || remaining <= 0 || remaining > 3 * DAY_MS) return null;
  return remaining <= DAY_MS ? 'today' : 'ending';
}

export function nextTrialReminder(view: SyncAccountView, now: number): number | null {
  if (view.state === 'read_only') return trialReminder(view, now) === 'ended' ? view.delete_on : null;
  if (view.state !== 'trial') return null;
  return [view.trial_until - 3 * DAY_MS, view.trial_until - DAY_MS, view.trial_until].find((at) => at > now) ?? null;
}

export function noticeLine(notice: SyncAccountNotice | null): { key: SyncMessageKey; vars: Record<string, string> } | null {
  if (!notice) return null;
  switch (notice.code.kind) {
    case 'breach_warning':
      if (notice.act_by === null) return null;
      return { key: 'sync.account.noticeBreach', vars: { act_by: notice.act_by } };
    case 'heavy_use':
      if (notice.act_by === null) return null;
      return { key: 'sync.account.noticeHeavyUse', vars: { act_by: notice.act_by } };
    case 'renewal_refund':
      return { key: 'sync.account.noticeRefund', vars: {} };
    case 'held':
      return { key: 'sync.stop.heldPill', vars: {} };
    case 'other':
      return { key: 'sync.account.noticeOther', vars: { code: notice.code.code } };
    default: return assertNever(notice.code);
  }
}

export function redeemLine(
  oldView: SyncAccountView | null,
  newView: SyncAccountView,
): { key: 'sync.billing.redeemed' | 'sync.billing.redeemedTrial'; millis: number } {
  if (oldView === null)
    return newView.paid_until !== null
      ? { key: 'sync.billing.redeemed', millis: newView.paid_until }
      : { key: 'sync.billing.redeemedTrial', millis: newView.trial_until };
  if (newView.paid_until !== oldView.paid_until && newView.paid_until !== null)
    return { key: 'sync.billing.redeemed', millis: newView.paid_until };
  if (newView.trial_until !== oldView.trial_until) return { key: 'sync.billing.redeemedTrial', millis: newView.trial_until };
  if (newView.paid_until !== null) return { key: 'sync.billing.redeemed', millis: newView.paid_until };
  return { key: 'sync.billing.redeemedTrial', millis: newView.trial_until };
}

export function signoutToast(
  revoked: boolean,
  keysRemoved: boolean,
): { first: SyncMessageKey; second: SyncMessageKey | null } {
  if (revoked && keysRemoved) return { first: 'sync.signout.done', second: null };
  if (!revoked && keysRemoved) return { first: 'sync.signout.notRevoked', second: null };
  if (revoked && !keysRemoved) return { first: 'sync.signout.keysLeft', second: null };
  return { first: 'sync.signout.notRevoked', second: 'sync.signout.keysLeftClause' };
}

export type BillingTone = 'active' | 'trial' | 'warn' | 'muted' | 'ended';

interface BillingStatusEntry {
  labelKey: SyncMessageKey;
  fallback: string;
  tone: BillingTone;
  untilKey: 'sync.billing.rowPaidUntil' | 'sync.billing.rowUntil';
}

const BILLING_STATUS_MAP: Record<string, BillingStatusEntry> = {
  active: { labelKey: 'sync.billing.statusActive', fallback: 'Active', tone: 'active', untilKey: 'sync.billing.rowPaidUntil' },
  trialing: { labelKey: 'sync.billing.statusTrial', fallback: 'Trial', tone: 'trial', untilKey: 'sync.billing.rowUntil' },
  trial: { labelKey: 'sync.billing.statusTrial', fallback: 'Trial', tone: 'trial', untilKey: 'sync.billing.rowUntil' },
  past_due: { labelKey: 'sync.billing.statusPastDue', fallback: 'Past due', tone: 'warn', untilKey: 'sync.billing.rowUntil' },
  paused: { labelKey: 'sync.billing.statusPaused', fallback: 'Paused', tone: 'muted', untilKey: 'sync.billing.rowUntil' },
  canceled: { labelKey: 'sync.billing.statusCanceled', fallback: 'Cancelled', tone: 'ended', untilKey: 'sync.billing.rowUntil' },
  cancelled: { labelKey: 'sync.billing.statusCanceled', fallback: 'Cancelled', tone: 'ended', untilKey: 'sync.billing.rowUntil' },
  refunded: { labelKey: 'sync.billing.statusRefunded', fallback: 'Refunded', tone: 'ended', untilKey: 'sync.billing.rowUntil' },
  expired: { labelKey: 'sync.billing.statusExpired', fallback: 'Expired', tone: 'ended', untilKey: 'sync.billing.rowUntil' },
};

export function billingStatusInfo(status: string): {
  labelKey: SyncMessageKey | null;
  fallback: string;
  tone: BillingTone;
  untilKey: 'sync.billing.rowPaidUntil' | 'sync.billing.rowUntil';
} {
  const norm = status.trim().toLowerCase().replace(/[\s-]+/g, '_');
  const known = Object.hasOwn(BILLING_STATUS_MAP, norm) ? BILLING_STATUS_MAP[norm] : undefined;
  if (known) return known;
  const clean = status.trim().replace(/_/g, ' ');
  const fallback = clean ? clean[0].toUpperCase() + clean.slice(1) : status;
  return { labelKey: null, fallback, tone: 'ended', untilKey: 'sync.billing.rowUntil' };
}

export function sizesKey(book: number | null, history: number | null): SyncMessageKey {
  if (book !== null && history !== null) return 'sync.storage.sizes';
  if (book === null && history !== null) return 'sync.storage.bookUnknown';
  if (book !== null) return 'sync.storage.localHistoryUnknown';
  return 'sync.storage.unknown';
}
