import type { SyncHistoryInventory } from '../ipc/types/SyncHistoryInventory';
import type { SyncVaultStatus } from '../ipc/types/SyncVaultStatus';

export function openBookBinding(book: SyncVaultStatus | null | undefined, instance: string | null): string | null {
  return instance !== null && book?.book_instance === instance ? book.binding_nonce : null;
}

export function onlineHistoryKey({ freshness, bytes, confirmed }: SyncHistoryInventory) {
  if (freshness === 'none' || freshness === 'complete' && !confirmed) return 'sync.storage.historyNone';
  if (!confirmed || bytes === null || freshness === 'unknown') return 'sync.storage.historyUnknown';
  return freshness === 'cached' ? 'sync.storage.historyAtLeastCached' : 'sync.storage.historyAtLeast';
}
