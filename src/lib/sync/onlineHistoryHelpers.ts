import { t } from '../i18n';
import type { SyncHistoryExclusionReason } from '../ipc/types/SyncHistoryExclusionReason';
import type { SyncOnlineBrowseFail } from '../ipc/types/SyncOnlineBrowseFail';
import type { SyncOnlineFileKind } from '../ipc/types/SyncOnlineFileKind';
import type { SyncOnlineHistoryEntry } from '../ipc/types/SyncOnlineHistoryEntry';
import type { SyncOnlineRestoreFail } from '../ipc/types/SyncOnlineRestoreFail';
import { ts } from './i18n';

export function entryKey(device: string, counter: number): string {
  return `${device}:${counter}`;
}

export function isSnapshotEntry(entry: { reason?: string | null }): boolean {
  return entry.reason === 'snapshot';
}

const CHECKPOINT_REASONS: Record<string, Parameters<typeof t>[0]> = {
  idle: 'history.reason.idle',
  interval: 'history.reason.interval',
  blur: 'history.reason.blur',
  close: 'history.reason.close',
  before_replace: 'history.reason.before_replace',
  before_restore: 'history.reason.before_restore',
  before_resolve: 'history.reason.before_resolve',
  manual: 'history.reason.manual',
  before_delete: 'history.reason.before_delete',
  before_revision_end: 'history.reason.before_revision_end',
  before_research_remove: 'history.reason.before_research_remove',
  before_apply: 'history.reason.before_apply',
  before_sync: 'history.reason.before_sync',
  scene_split: 'history.reason.scene_split',
  scene_merge: 'history.reason.scene_merge',
};

export function onlineEntryLabel(entry: { title?: string | null; reason?: string | null }): string {
  const reason = entry.reason ?? '';
  const title = entry.title?.trim() ?? '';
  if (reason === 'snapshot') {
    return title || t('history.untitledSnapshot');
  }
  if (reason === 'restore') {
    return title ? t('history.restoredTo', { title }) : t('history.restored');
  }
  if (reason === 'replace') return t('history.replaced');
  if (reason === 'resolve') return t('history.resolved');
  if (reason === 'apply') return t('history.kind.apply');
  const reasonKey = CHECKPOINT_REASONS[reason];
  if (reasonKey) {
    return ts('sync.onlineHistory.checkpointWithReason', {
      checkpoint: t('history.checkpoint'),
      reason: t(reasonKey),
    });
  }
  return title || ts('sync.onlineHistory.versionFallback');
}

const BROWSE_FAIL_KEY: Record<SyncOnlineBrowseFail, Parameters<typeof ts>[0]> = {
  offline: 'sync.onlineHistory.errorOffline',
  rate_limited: 'sync.onlineHistory.errorRateLimited',
  needs_update: 'sync.onlineHistory.errorNeedsUpdate',
  stopped_client_too_old: 'sync.onlineHistory.errorNeedsUpdate',
  stopped_unauthorized: 'sync.onlineHistory.errorSignedOut',
  signed_out: 'sync.onlineHistory.errorSignedOut',
  stopped_held: 'sync.onlineHistory.errorHeld',
  cursor_expired: 'sync.onlineHistory.cursorExpired',
  blob_missing: 'sync.onlineHistory.errorBlobMissing',
  too_large: 'sync.onlineHistory.errorTooLarge',
  binary_or_invalid_utf8: 'sync.onlineHistory.errorBinary',
  chain_broken: 'sync.onlineHistory.errorChainBroken',
  chain_too_long: 'sync.onlineHistory.errorChainBroken',
  stale_inventory: 'sync.onlineHistory.errorStaleInventory',
  timed_out: 'sync.onlineHistory.errorTimedOut',
  not_found: 'sync.onlineHistory.errorNotFound',
  stale_binding: 'sync.onlineHistory.errorStaleBinding',
  superseded: 'sync.onlineHistory.errorSuperseded',
};

export function browseFailMessage(reason: SyncOnlineBrowseFail): string {
  return ts(BROWSE_FAIL_KEY[reason]);
}

export function restoreFailMessage(reason: SyncOnlineRestoreFail): string {
  switch (reason.kind) {
    case 'browse':
      return browseFailMessage(reason.reason);
    case 'changed_since_compare':
      return ts('sync.onlineHistory.changedSinceCompare');
    case 'unprotected_target':
      return ts('sync.onlineHistory.unprotectedTarget');
    case 'target_trashed_or_missing':
      return ts('sync.onlineHistory.targetTrashedOrMissing');
    case 'sync_paused':
      return ts('sync.onlineHistory.syncPaused');
    case 'checkpoint_required':
      return ts('sync.onlineHistory.checkpointRequired');
    case 'invalid_scene':
      return ts('sync.onlineHistory.invalidScene');
    case 'io':
      return ts('sync.onlineHistory.restoreIoError');
    default: {
      const unreachable: never = reason;
      return unreachable;
    }
  }
}

const FILE_KIND_KEY: Record<SyncOnlineFileKind, Parameters<typeof ts>[0]> = {
  scene: 'sync.onlineHistory.kindScene',
  codex: 'sync.onlineHistory.kindCodex',
  research: 'sync.onlineHistory.kindResearch',
  other: 'sync.onlineHistory.kindOther',
};

export function onlineFileKindLabel(kind: SyncOnlineFileKind): string {
  return ts(FILE_KIND_KEY[kind]);
}

const OMISSION_KEY: Record<SyncHistoryExclusionReason, Parameters<typeof ts>[0]> = {
  too_large: 'sync.onlineHistory.omitTooLarge',
  excluded: 'sync.onlineHistory.omitExcluded',
  unsupported: 'sync.onlineHistory.omitUnsupported',
  unknown: 'sync.onlineHistory.omitUnsupported',
};

export function omissionReasonLabel(reason: SyncHistoryExclusionReason): string {
  return ts(OMISSION_KEY[reason]);
}

export function mergeOnlineEntries(
  existing: readonly SyncOnlineHistoryEntry[],
  incoming: readonly SyncOnlineHistoryEntry[],
): SyncOnlineHistoryEntry[] {
  const byKey = new Map<string, SyncOnlineHistoryEntry>();
  for (const item of existing) {
    if (item.status === 'ready') byKey.set(entryKey(item.device, item.counter), item);
  }
  for (const item of incoming) {
    const k = entryKey(item.device, item.counter);
    const prev = byKey.get(k);
    if (!prev || prev.status !== 'ready' || item.status === 'ready') {
      byKey.set(k, item);
    }
  }
  const merged = [...byKey.values()];
  merged.sort((a, b) => {
    const aReady = a.status === 'ready' ? 1 : 0;
    const bReady = b.status === 'ready' ? 1 : 0;
    if (aReady !== bReady) return bReady - aReady;
    const ta = a.time ?? -1;
    const tb = b.time ?? -1;
    if (ta !== tb) return tb - ta;
    if (a.counter !== b.counter) return b.counter - a.counter;
    return a.device.localeCompare(b.device);
  });
  return merged;
}
