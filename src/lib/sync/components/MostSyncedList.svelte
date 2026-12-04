<script lang="ts">
  import { intlTag } from '../../i18n';
  import type { SyncMostSynced } from '../../ipc/types/SyncMostSynced';
  import { ts } from '../i18n';
  import { mostSyncedCountKey, selectMostSynced } from '../mostSynced';

  let {
    data,
    testid,
    showEmpty = false,
  }: { data: SyncMostSynced | null; testid: string; showEmpty?: boolean } = $props();

  const picked = $derived(selectMostSynced(data));
  const numbers = $derived(new Intl.NumberFormat(intlTag()));
</script>

{#if picked !== null}
  <div class="most-synced" data-testid={testid}>
    <h5>{ts('sync.mostSynced.heading')}</h5>
    <ul>
      {#each picked.rows as row}
        {@const label = row.book.trim() ? ts('sync.mostSynced.item', { book: row.book, file: row.file }) : row.file}
        {@const countKey = mostSyncedCountKey(picked.period, row.count)}
        <li>
          <span class="name">{label}</span>
          <span class="count">{ts(countKey, { n: numbers.format(row.count) })}</span>
        </li>
      {/each}
    </ul>
  </div>
{:else if showEmpty && data !== null}
  <div class="most-synced" data-testid={testid}>
    <h5>{ts('sync.mostSynced.heading')}</h5>
    <p class="empty">{ts('sync.mostSynced.empty')}</p>
  </div>
{/if}

<style>
  .most-synced {
    margin: 12px 0 8px;
  }
  .most-synced h5 {
    margin: 0 0 6px;
    font-size: 13px;
    font-weight: 500;
    color: var(--ink);
  }
  .most-synced ul {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .most-synced li {
    display: flex;
    justify-content: space-between;
    align-items: baseline;
    gap: 12px;
    font-size: 12px;
    line-height: 1.5;
    color: var(--ink-2);
  }
  .most-synced .name {
    min-width: 0;
    overflow-wrap: anywhere;
  }
  .most-synced .count {
    flex: none;
    color: var(--ink-3);
    font-variant-numeric: tabular-nums;
  }
  .most-synced .empty {
    margin: 0;
    font-size: 12px;
    line-height: 1.5;
    color: var(--ink-2);
  }
</style>
