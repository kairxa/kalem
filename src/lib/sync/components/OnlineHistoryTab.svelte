<script lang="ts">
  import { onDestroy, untrack } from 'svelte';

  import { mobile } from '../../mobile/hooks.svelte';
  import { history } from '../../stores/history.svelte';
  import { project } from '../../stores/project.svelte';
  import { onlineHistory } from '../onlineHistory.svelte';
  import { syncStatus } from '../status.svelte';
  import { openBookBinding } from '../storage';
  import OnlineHistoryDetail from './OnlineHistoryDetail.svelte';
  import OnlineHistoryList from './OnlineHistoryList.svelte';

  const book = $derived(syncStatus.snapshot?.book ?? null);
  const bindingKey = $derived.by(() => {
    const instance = project.openContext?.instance ?? null;
    const nonce = openBookBinding(book, instance);
    return nonce ? `${syncStatus.accountEpoch}:${instance}:${nonce}` : null;
  });
  const inventoryKey = $derived(
    book ? `${book.history_inventory.freshness}:${book.history_inventory.confirmed}` : null,
  );

  let loadedBinding: string | null = null;
  let lastInventory: string | null = null;

  $effect(() => {
    history.onlineBack = () => onlineHistory.handleBack();
    return () => {
      history.onlineBack = null;
    };
  });

  $effect(() => {
    const key = bindingKey;
    untrack(() => {
      if (!key) {
        loadedBinding = null;
        onlineHistory.reset();
        return;
      }
      if (key !== loadedBinding) {
        loadedBinding = key;
        onlineHistory.reset();
        void onlineHistory.load();
      }
    });
  });

  $effect(() => {
    const inv = inventoryKey;
    untrack(() => {
      if (lastInventory !== null && inv !== lastInventory && onlineHistory.waitingRefresh) {
        void onlineHistory.load();
      }
      lastInventory = inv;
    });
  });

  onDestroy(() => {
    history.onlineBack = null;
    onlineHistory.reset();
  });
</script>

<div
  class="online-history"
  data-testid="online-history-tab"
  data-phone-detail={mobile.isPhone && onlineHistory.selectedKey ? 'true' : undefined}
>
  <div class="list-col">
    <OnlineHistoryList {book} />
  </div>
  <div class="compare-col">
    <OnlineHistoryDetail />
  </div>
</div>

<style>
  .online-history {
    display: grid;
    grid-template-columns: minmax(220px, 310px) minmax(0, 1fr);
    gap: 24px;
    height: 100%;
    min-height: 0;
  }
  .list-col,
  .compare-col {
    min-width: 0;
    min-height: 0;
    overflow-y: auto;
    padding: 22px 6px 48px 4px;
    scrollbar-width: thin;
    scrollbar-color: var(--line) transparent;
  }
  @media (max-width: 760px) {
    .online-history {
      grid-template-columns: minmax(190px, 240px) minmax(0, 1fr);
      gap: 16px;
    }
  }
  :global(html:is([data-platform='android'], [data-platform='ios']):is([data-mobile-form='phone'], [data-mobile-form='phone-land']))
    .online-history {
    grid-template-columns: minmax(0, 1fr);
  }
  :global(html:is([data-platform='android'], [data-platform='ios']):is([data-mobile-form='phone'], [data-mobile-form='phone-land']))
    .online-history[data-phone-detail='true']
    .list-col {
    display: none;
  }
  :global(html:is([data-platform='android'], [data-platform='ios']):is([data-mobile-form='phone'], [data-mobile-form='phone-land']))
    .online-history:not([data-phone-detail='true'])
    .compare-col {
    display: none;
  }
</style>
