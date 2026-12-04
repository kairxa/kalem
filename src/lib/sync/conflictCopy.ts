import { t } from '../i18n';
import { sourceName } from '../components/history/labels';
import type { ConflictPresentation } from '../stores/conflictPresentation';
import { ts } from './i18n';

export function conflictPresentation(): ConflictPresentation {
  return {
    filter: ts('sync.conflict.filter'),
    all: ts('sync.conflict.all'),
    gone: ts('sync.conflict.gone'),
    order: ts('sync.conflict.order'),
    itemUnavailable: ts('sync.conflict.itemUnavailable'),
    emptyOrder: ts('sync.conflict.emptyOrder'),
    invalidOrder: ts('sync.conflict.invalidOrder'),
    metadata: ts('sync.conflict.metadata'),
    stale: ts('sync.conflict.stale'),
    failed: ts('sync.conflict.failed'),
    cleanup: ts('sync.conflict.cleanup'),
    retryCleanup: ts('sync.conflict.retryCleanup'),
    prepared: (choice) => ts('sync.conflict.prepared', { choice }),
    finishPrepared: ts('sync.conflict.finishPrepared'),
    discardPrepared: ts('sync.conflict.discardPrepared'),
    firstPending: ts('sync.conflict.firstPending'),
    unsafe: ts('sync.conflict.unsafe'),
    position: (title, position, total) => ts('sync.conflict.position', { title, position, total }),
    labels(info, recoveryOnly) {
      const source = sourceName(info.source);
      const own = info.owner === 'earlier_local';
      const other = info.owner === 'other' || (info.source !== 'kalem-sync' && !own);
      return {
        current: own ? ts('sync.conflict.syncedColumn') : other ? t('conflict.mine') : ts('sync.conflict.bookColumn'),
        saved: own ? ts('sync.conflict.earlierColumn') : other ? t('conflict.theirs', { source }) : ts('sync.conflict.savedColumn'),
        keep: recoveryOnly ? ts('sync.conflict.recover') :
          own ? ts('sync.conflict.keepSynced') : other ? t('conflict.keepMine') : ts('sync.conflict.keepBook'),
        take: own ? ts('sync.conflict.restoreEarlier') : other ? t('conflict.takeTheirs') : ts('sync.conflict.useSaved'),
        confirmKeep: recoveryOnly ? ts('sync.conflict.recoverAsk') : own ? ts('sync.conflict.keepSyncedAsk') :
          other ? t('conflict.keepMineAsk', { source }) : ts('sync.conflict.keepBookAsk'),
        confirmTake: ts(own ? 'sync.conflict.restoreEarlierAsk' : 'sync.conflict.useSavedAsk'),
        kept: recoveryOnly ? ts('sync.conflict.recovered') :
          own ? ts('sync.conflict.keptSynced') : other ? t('conflict.keptMine') : ts('sync.conflict.keptBook'),
        taken: own ? ts('sync.conflict.restoredEarlier') : other ? t('conflict.tookTheirs') : ts('sync.conflict.usedSaved'),
        intro: own ? ts('sync.conflict.earlierIntro') : other ? t('conflict.lede') : ts('sync.conflict.savedIntro'),
      };
    },
  };
}
