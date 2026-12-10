<script lang="ts">
  import { untrack } from 'svelte';
  import { intlTag, t } from '../../i18n';
  import { sync } from '../../ipc/sync';
  import type { SyncAccountView } from '../../ipc/types/SyncAccountView';
  import type { SyncMostSynced } from '../../ipc/types/SyncMostSynced';
  import type { SyncSizes } from '../../ipc/types/SyncSizes';
  import type { SyncVaultStatus } from '../../ipc/types/SyncVaultStatus';
  import { project } from '../../stores/project.svelte';
  import { KEYS_STORE_KEYS, sizesKey } from '../account';
  import { formatSyncSize, ts } from '../i18n';
  import { watchMostSyncedRefresh } from '../mostSynced';
  import { syncStatus } from '../status.svelte';
  import { onlineHistoryKey, openBookBinding } from '../storage';
  import MostSyncedList from './MostSyncedList.svelte';

  let { view }: { view: SyncAccountView | null } = $props();
  const uid = $props.id();

  const incoming = $derived(syncStatus.snapshot?.book ?? null);
  const instance = $derived(project.openContext?.instance ?? null);
  const session = $derived(`${project.session}:${syncStatus.accountEpoch}`);
  let last = $state.raw<{ session: string; book: SyncVaultStatus } | null>(null);
  const foreign = $derived(incoming?.book_instance != null && incoming.book_instance !== instance);
  const book = $derived(foreign ? (last?.session === session ? last.book : null) : incoming);
  const binding = $derived(openBookBinding(book, instance));
  const scope = $derived(binding === null ? null : `${session}:${binding}`);
  $effect(() => {
    if (!foreign) last = incoming && openBookBinding(incoming, instance) !== null ? { session, book: incoming } : null;
  });
  let reply = $state.raw<{ scope: string; sizes: SyncSizes | null } | null>(null);
  let tallyReply = $state.raw<{ scope: string; data: SyncMostSynced | null } | null>(null);
  const sizes = $derived(scope === null ? { book: null, history: null } : reply?.scope === scope ? reply.sizes : null);
  const mostSynced = $derived(scope !== null && tallyReply?.scope === scope ? tallyReply.data : null);
  const failed = $derived(scope !== null && reply?.scope === scope && reply.sizes === null);
  let request = 0;
  let tallyRequest = 0;

  const keysStore = $derived(syncStatus.snapshot?.account?.keys_store ?? 'keychain');
  const key = $derived(sizes === null ? null : sizesKey(sizes.book, sizes.history));

  async function load(forScope: string): Promise<void> {
    const nonce = binding;
    if (nonce === null) return;
    const mine = ++request;
    reply = null;
    let result: SyncSizes | null = null;
    try {
      result = await sync.syncSizes(nonce);
    } catch {
    }
    if (scope === forScope && mine === request) reply = { scope: forScope, sizes: result };
  }

  async function loadMostSynced(forScope: string, clearFirst = false): Promise<void> {
    const nonce = binding;
    if (nonce === null) return;
    const mine = ++tallyRequest;
    if (clearFirst) tallyReply = null;
    let result: SyncMostSynced | null = null;
    try {
      result = await sync.syncMostSynced(nonce);
    } catch {
    }
    if (scope === forScope && mine === tallyRequest) tallyReply = { scope: forScope, data: result };
  }

  $effect(() => {
    const current = scope;
    if (current !== null) {
      const stopWatch = untrack(() => {
        void load(current);
        void loadMostSynced(current, true);
        return watchMostSyncedRefresh(() => {
          if (scope === current) void loadMostSynced(current);
        });
      });
      return () => {
        stopWatch();
        request++;
        tallyRequest++;
      };
    }
    return () => {
      request++;
      tallyRequest++;
    };
  });

  const numbers = $derived(new Intl.NumberFormat(intlTag()));
  const observed = $derived(new Intl.DateTimeFormat(intlTag(), { dateStyle: 'medium', timeStyle: 'short' }));
</script>

<section class="group" aria-labelledby="{uid}-storage-head" data-testid="sync-storage">
  <h4 id="{uid}-storage-head">{ts('sync.storage.heading')}</h4>
  <h5>{ts('sync.storage.onlineHeading')}</h5>
  {#if binding !== null && book && book.keys === 'ok'}
    {@const total = book.hosted_usage}
    {@const inventory = book.history_inventory}
    <p>{total ? ts('sync.storage.onlineTotal', { total: formatSyncSize(total.bytes), time: observed.format(total.observed_at) }) : ts('sync.storage.onlineTotalUnknown')}</p>
    <p>{ts('sync.storage.bookEstimate', { book: formatSyncSize(book.book_bytes) })}</p>
    <p>{ts(onlineHistoryKey(inventory), inventory.bytes === null ? undefined : { history: formatSyncSize(inventory.bytes) })}</p>
    <p class="note">{ts('sync.storage.basisNote')}</p>
  {:else}
    <p>{ts('sync.storage.onlineTotalUnknown')}</p>
  {/if}
  <div data-testid="sync-storage-local">
    <h5>{ts('sync.storage.localHeading')}</h5>
    {#if failed}
      <p class="error" role="alert">{ts('sync.generic.unreachable')}</p>
      <button type="button" class="retry" data-testid="sync-storage-retry" onclick={() => { if (scope !== null) void load(scope); }}>{t('clip.retry')}</button>
    {:else if sizes === null || key === null}
      <p class="note">{ts('sync.generic.loading')}</p>
    {:else if key === 'sync.storage.sizes'}
      <p>{ts(key, { book: formatSyncSize(sizes.book ?? 0), history: formatSyncSize(sizes.history ?? 0) })}</p>
    {:else if key === 'sync.storage.bookUnknown'}
      <p>{ts(key, { history: formatSyncSize(sizes.history ?? 0) })}</p>
    {:else if key === 'sync.storage.localHistoryUnknown'}
      <p>{ts(key, { book: formatSyncSize(sizes.book ?? 0) })}</p>
    {:else}
      <p>{ts(key)}</p>
    {/if}
  </div>
  {#if view && view.limits.objects > 0}
    <p class="note">{ts('sync.account.objectsUsage', { used: numbers.format(view.usage.objects), limit: numbers.format(view.limits.objects) })}</p>
  {/if}
  {#if binding !== null && mostSynced !== null}
    <MostSyncedList data={mostSynced} testid="sync-storage-most-synced" showEmpty={true} />
  {/if}
</section>

<section class="group" aria-labelledby="{uid}-keys-head" data-testid="sync-keys">
  <h4 id="{uid}-keys-head">{ts('sync.keys.heading')}</h4>
  <p>{ts(KEYS_STORE_KEYS[keysStore])}</p>
</section>

<style>
  .group {
    border-top: 1px solid var(--line-soft);
    padding: 18px 0 6px;
  }
  .group h4 {
    margin: 0 0 12px;
    font-size: var(--ui-small);
    font-weight: 400;
    letter-spacing: 0.09em;
    text-transform: uppercase;
    color: var(--ink-3);
  }
  .group h5 {
    margin: 12px 0 6px;
    font-size: 13px;
    font-weight: 500;
    color: var(--ink);
  }
  .group p {
    margin: 0 0 8px;
    font-size: 13px;
    line-height: 1.5;
    color: var(--ink-2);
  }
  .group p.note {
    font-size: 12px;
  }
  .group p.error {
    font-size: 12px;
    color: var(--shu);
  }
  .retry {
    flex: none;
    margin: 4px 0 8px;
    padding: 3px 10px;
    border: 1px solid var(--line);
    border-radius: var(--radius-btn);
    font-size: 12px;
    color: var(--ink-2);
  }
  .retry:hover {
    color: var(--ink);
    border-color: var(--ink-3);
  }
</style>
