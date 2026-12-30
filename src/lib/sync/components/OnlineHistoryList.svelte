<script lang="ts">
  import { dayLabel, timeOf } from '../../components/history/labels';
  import Icon from '../../components/ui/Icon.svelte';
  import Select from '../../components/ui/Select.svelte';
  import type { SelectOption } from '../../components/ui/select';
  import { localDay } from '../../stores/history';
  import { ui } from '../../stores/ui.svelte';
  import type { SyncOnlineHistoryEntry } from '../../ipc/types/SyncOnlineHistoryEntry';
  import type { SyncVaultStatus } from '../../ipc/types/SyncVaultStatus';
  import { historyStatus } from '../derive';
  import { formatSyncSize, ts } from '../i18n';
  import { browseFailMessage, entryKey, isSnapshotEntry, onlineEntryLabel, onlineHistory } from '../onlineHistory.svelte';
  import { syncStatus } from '../status.svelte';

  let { book }: { book: SyncVaultStatus | null } = $props();
  const uid = $props.id();

  interface OnlineDayGroup {
    dayKey: string;
    items: (
      | { kind: 'standalone'; entry: SyncOnlineHistoryEntry }
      | { kind: 'fold'; key: string; entries: SyncOnlineHistoryEntry[] }
    )[];
  }

  const list = $derived(onlineHistory.list);
  const publication = $derived(book?.history_publication ?? null);
  const confirmed = $derived(book?.history_inventory.confirmed ?? false);
  const freshness = $derived(list?.freshness ?? book?.history_inventory.freshness ?? 'unknown');
  const totalCount = $derived(list?.total_count ?? 0);
  const offline = $derived(Boolean(list?.offline || syncStatus.snapshot?.offline));
  const enabled = $derived(publication?.enabled ?? false);
  const statusLines = $derived(publication ? historyStatus(publication, confirmed) : []);
  const readyEntries = $derived((list?.items ?? []).filter((e) => e.status === 'ready' && e.time !== null));
  const unopenedEntries = $derived((list?.items ?? []).filter((e) => e.status !== 'ready' || e.time === null));
  const unopenedTotal = $derived(unopenedEntries.length + (list?.unopened_devices ?? 0));
  const hasRetriableUnopened = $derived(
    (list?.unopened_devices ?? 0) > 0 ||
      unopenedEntries.some((e) => e.status !== 'needs_update' && e.status !== 'oversize'),
  );
  const hasDamagedDevice = $derived((list?.devices ?? []).some((d) => d.damaged));

  const deviceOptions = $derived.by<SelectOption[]>(() => {
    const devs = list?.devices ?? [];
    if (devs.length <= 1) return [];
    return [
      { value: '', label: ts('sync.onlineHistory.allDevices') },
      ...devs.map((d) => {
        const base = d.is_this_device
          ? ts('sync.devices.thisDevice')
          : ts('sync.onlineHistory.otherDevice', { tag: d.device_tag });
        const when = d.latest_time ? ` · ${dayLabel(localDay(new Date(d.latest_time).toISOString()))}` : '';
        return { value: d.device, label: `${base}${when}` };
      }),
    ];
  });

  const days = $derived.by<OnlineDayGroup[]>(() => {
    const byDay = new Map<string, SyncOnlineHistoryEntry[]>();
    for (const entry of readyEntries) {
      const iso = new Date(entry.time!).toISOString();
      const key = localDay(iso);
      const bucket = byDay.get(key);
      if (bucket) bucket.push(entry);
      else byDay.set(key, [entry]);
    }
    const groups: OnlineDayGroup[] = [];
    for (const [dayKey, entries] of byDay) {
      const items: OnlineDayGroup['items'] = [];
      let auto: SyncOnlineHistoryEntry[] = [];
      const flush = () => {
        if (auto.length === 1) items.push({ kind: 'standalone', entry: auto[0] });
        else if (auto.length > 1) items.push({ kind: 'fold', key: `${dayKey}:${auto[0].device}:${auto[0].counter}`, entries: auto });
        auto = [];
      };
      for (const entry of entries) {
        if (isSnapshotEntry(entry)) {
          flush();
          items.push({ kind: 'standalone', entry });
        } else {
          auto.push(entry);
        }
      }
      flush();
      groups.push({ dayKey, items });
    }
    return groups;
  });

  const year = $derived(days.length ? Number(days[0].dayKey.slice(0, 4)) : undefined);

  function deviceBadge(entry: SyncOnlineHistoryEntry): string {
    return entry.is_this_device
      ? ts('sync.devices.thisDevice')
      : ts('sync.onlineHistory.otherDevice', { tag: entry.device_tag });
  }

  function entryTime(entry: SyncOnlineHistoryEntry): string {
    return entry.time ? timeOf(new Date(entry.time).toISOString()) : '';
  }

  function exclusionReason(): string {
    const ex = publication?.exclusion;
    if (ex?.reasons.includes('too_large')) {
      return ts('sync.history.reasonTooLarge', { limit: formatSyncSize(ex.file_max) });
    }
    return ts('sync.onlineHistory.excludedGeneric');
  }
</script>

<div class="olist" data-testid="online-history-list">
  <div class="controls">
    {#if deviceOptions.length > 0}
      <div class="dev-filter">
        <span class="visually-hidden" id="{uid}-dev">{ts('sync.onlineHistory.filterDevice')}</span>
        <Select
          testid="online-history-device-filter"
          labelledby="{uid}-dev"
          value={onlineHistory.deviceFilter ?? ''}
          options={deviceOptions}
          disabled={onlineHistory.restoring}
          onchange={(val) => void onlineHistory.setDeviceFilter(val || null)}
        />
      </div>
    {/if}
    <button
      type="button"
      class="act"
      data-testid="online-history-refresh"
      disabled={onlineHistory.loading || onlineHistory.restoring}
      onclick={() => void onlineHistory.refresh()}
    >
      {ts('sync.onlineHistory.refresh')}
    </button>
  </div>

  {#if offline}
    <p class="banner" role="status" data-testid="online-history-offline-banner">
      {ts('sync.onlineHistory.offlineBanner')}
    </p>
  {/if}

  {#if totalCount > 0 && !enabled}
    <p class="banner" role="status" data-testid="online-history-off-banner">
      {ts('sync.onlineHistory.offWithVersions')}
    </p>
  {/if}

  {#if list?.inventory_overflow}
    <p class="banner" role="status" data-testid="online-history-overflow-banner">
      {ts('sync.onlineHistory.inventoryOverflow')}
    </p>
  {/if}

  {#if hasDamagedDevice}
    <p class="banner" role="status" data-testid="online-history-damaged-banner">
      {ts('sync.onlineHistory.deviceDamaged')}
    </p>
  {/if}

  {#if !offline && (freshness === 'cached' || (totalCount > 0 && freshness === 'unknown'))}
    <div class="banner row-banner" role="status" data-testid="online-history-cached-banner">
      <span>{ts('sync.onlineHistory.cachedNote')}</span>
      <button type="button" class="link-btn" disabled={onlineHistory.restoring} onclick={() => void onlineHistory.refresh()}>
        {ts('sync.onlineHistory.refresh')}
      </button>
    </div>
  {/if}

  {#if onlineHistory.cursorExpired}
    <div class="banner row-banner" role="status" data-testid="online-history-cursor-expired">
      <span>{ts('sync.onlineHistory.cursorExpired')}</span>
      <button type="button" class="link-btn" disabled={onlineHistory.restoring} onclick={() => void onlineHistory.load()}>
        {ts('sync.onlineHistory.reloadList')}
      </button>
    </div>
  {/if}

  {#if onlineHistory.listError && !list}
    <div class="empty-box" data-testid="online-history-error">
      <p>{browseFailMessage(onlineHistory.listError)}</p>
      <button type="button" class="act" onclick={() => void onlineHistory.load()}>
        {ts('sync.onlineHistory.retry')}
      </button>
    </div>
  {:else if onlineHistory.loading && !list}
    <p class="muted" data-testid="online-history-loading">{ts('sync.generic.loading')}</p>
  {:else if totalCount === 0 && freshness === 'unknown'}
    <div class="empty-box" data-testid="online-history-unknown">
      <p>{ts('sync.onlineHistory.notCheckedYet')}</p>
      <button type="button" class="act" onclick={() => void onlineHistory.refresh()}>
        {ts('sync.onlineHistory.refresh')}
      </button>
    </div>
  {:else if totalCount === 0 && !enabled}
    <div class="empty-box" data-testid="online-history-off-empty">
      <p>{ts('sync.onlineHistory.offEmpty')}</p>
      <button type="button" class="act" data-testid="online-history-open-settings" onclick={() => ui.openSettings?.('sync')}>
        {ts('sync.onlineHistory.openSyncSettings')}
      </button>
    </div>
  {:else if totalCount === 0 && enabled}
    <div class="empty-box" data-testid="online-history-empty">
      {#if statusLines.length > 0}
        {#each statusLines as key (key)}
          <p>{ts(key, key === 'sync.history.statusExcluded' ? { reason: exclusionReason() } : undefined)}</p>
        {/each}
      {:else}
        <p>{ts('sync.onlineHistory.noVersionsYet')}</p>
      {/if}
    </div>
  {:else}
    <div class="days" role="group" aria-label={ts('sync.onlineHistory.listLabel')}>
      {#each days as group (group.dayKey)}
        <section class="day" aria-label={dayLabel(group.dayKey, year)}>
          <h2 class="dayh">{dayLabel(group.dayKey, year)}</h2>
          <ul>
            {#each group.items as item (item.kind === 'standalone' ? entryKey(item.entry.device, item.entry.counter) : item.key)}
              {#if item.kind === 'standalone'}
                {@const e = item.entry}
                {@const k = entryKey(e.device, e.counter)}
                <li>
                  <button
                    type="button"
                    class="row"
                    class:snap={isSnapshotEntry(e)}
                    class:sel={onlineHistory.selectedKey === k}
                    data-testid="online-version-row"
                    data-entry-key={k}
                    aria-current={onlineHistory.selectedKey === k ? 'true' : undefined}
                    disabled={onlineHistory.restoring}
                    onclick={() => void onlineHistory.selectEntry(e.device, e.counter)}
                  >
                    <span class="mark" aria-hidden="true">
                      <Icon name={isSnapshotEntry(e) ? 'snapshot' : 'history'} size={13} />
                    </span>
                    <span class="body">
                      <span class="name">{onlineEntryLabel(e)}</span>
                      <span class="meta">
                        <span>{entryTime(e)}</span>
                        <span>{deviceBadge(e)}</span>
                      </span>
                    </span>
                  </button>
                </li>
              {:else}
                {@const isOpen = onlineHistory.openFolds.has(item.key)}
                <li class="fold" data-testid="online-version-fold" data-open={isOpen}>
                  <button
                    type="button"
                    class="row foldh"
                    aria-expanded={isOpen}
                    onclick={() => onlineHistory.toggleFold(item.key)}
                  >
                    <span class="mark" aria-hidden="true"><Icon name="chev" size={10} class={isOpen ? 'down' : ''} /></span>
                    <span class="body">
                      <span class="name">{ts('sync.onlineHistory.foldCount', { n: item.entries.length })}</span>
                      <span class="meta">
                        <span>{entryTime(item.entries[item.entries.length - 1])}–{entryTime(item.entries[0])}</span>
                      </span>
                    </span>
                  </button>
                  {#if isOpen}
                    <ul class="inner">
                      {#each item.entries as e (entryKey(e.device, e.counter))}
                        {@const k = entryKey(e.device, e.counter)}
                        <li>
                          <button
                            type="button"
                            class="row small"
                            class:sel={onlineHistory.selectedKey === k}
                            data-testid="online-version-row"
                            data-entry-key={k}
                            aria-current={onlineHistory.selectedKey === k ? 'true' : undefined}
                            disabled={onlineHistory.restoring}
                            onclick={() => void onlineHistory.selectEntry(e.device, e.counter)}
                          >
                            <span class="body">
                              <span class="name">{onlineEntryLabel(e)}</span>
                              <span class="meta">
                                <span>{entryTime(e)}</span>
                                <span>{deviceBadge(e)}</span>
                              </span>
                            </span>
                          </button>
                        </li>
                      {/each}
                    </ul>
                  {/if}
                </li>
              {/if}
            {/each}
          </ul>
        </section>
      {/each}

      {#if unopenedTotal > 0}
        <div class="unopened" role="status" data-testid="online-history-unopened">
          <span>{ts('sync.onlineHistory.unopenedSummary', { n: unopenedTotal })}</span>
          {#if hasRetriableUnopened && !(list?.has_more && list.next_cursor)}
            <button
              type="button"
              class="link-btn"
              disabled={onlineHistory.restoring}
              onclick={() => void onlineHistory.refresh()}
            >
              {ts('sync.onlineHistory.retry')}
            </button>
          {/if}
        </div>
      {/if}

      {#if list?.has_more && list.next_cursor}
        <button
          type="button"
          class="load-more"
          data-testid="online-history-load-more"
          disabled={onlineHistory.loadingMore || onlineHistory.restoring}
          onclick={() => void onlineHistory.loadMore()}
        >
          {onlineHistory.loadingMore ? ts('sync.generic.loading') : ts('sync.onlineHistory.loadOlder')}
        </button>
      {/if}
    </div>
  {/if}
</div>

<style>
  .olist,
  .days {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .olist {
    padding-bottom: 24px;
  }
  .days {
    gap: 14px;
  }
  .controls {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
  }
  .dev-filter {
    flex: 1 1 160px;
    min-width: 0;
  }
  .act,
  .load-more {
    padding: 6px 10px;
    border: 1px solid var(--line);
    border-radius: var(--radius-btn);
    background: transparent;
    color: var(--ink-2);
    font-size: 12px;
    cursor: pointer;
  }
  .act:hover:not(:disabled),
  .load-more:hover:not(:disabled) {
    background: var(--bg-raise);
    color: var(--ink);
  }
  .load-more {
    width: 100%;
    margin-top: 4px;
  }
  .banner {
    margin: 0;
    padding: 8px 10px;
    border: 1px solid var(--line);
    border-radius: var(--radius-btn);
    background: var(--bg-drawer);
    color: var(--ink-2);
    font-size: 12px;
    line-height: 1.45;
  }
  .row-banner,
  .unopened {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    flex-wrap: wrap;
  }
  .unopened {
    padding: 8px 10px;
    border: 1px dashed var(--line);
    border-radius: var(--radius-btn);
    color: var(--ink-3);
    font-size: 12px;
  }
  .link-btn {
    border: 0;
    padding: 2px 4px;
    background: transparent;
    color: var(--akari);
    font-size: 12px;
    text-decoration: underline;
    cursor: pointer;
  }
  .empty-box {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 10px;
    padding: 12px 0;
    color: var(--ink-2);
    font-size: 13px;
    line-height: 1.5;
  }
  .empty-box p,
  .muted {
    margin: 0;
    color: var(--ink-3);
    font-size: 13px;
  }
  .dayh {
    margin: 0 0 6px;
    font-size: 11px;
    font-weight: 600;
    letter-spacing: 0.04em;
    text-transform: uppercase;
    color: var(--ink-3);
  }
  ul {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .inner {
    padding-inline-start: 16px;
    margin-top: 2px;
  }
  .row {
    width: 100%;
    display: flex;
    align-items: flex-start;
    gap: 8px;
    padding: 7px 10px;
    border: 1px solid transparent;
    border-radius: var(--radius-btn);
    background: transparent;
    color: var(--ink);
    text-align: start;
    cursor: pointer;
  }
  .row:hover { background: var(--bg-drawer); }
  .row.sel { background: var(--bg-raise); border-color: var(--line); }
  .mark { flex: 0 0 auto; color: var(--ink-3); padding-top: 2px; }
  .body { flex: 1 1 auto; min-width: 0; display: flex; flex-direction: column; gap: 2px; }
  .name { font-size: 13px; line-height: 1.35; color: var(--ink); overflow-wrap: anywhere; }
  .row.snap .name { font-weight: 600; }
  .meta { display: flex; gap: 8px; flex-wrap: wrap; font-size: 11px; color: var(--ink-3); }
  .mark :global(svg.down) { transform: rotate(90deg); }
  :global(:is([data-platform='android'], [data-platform='ios'])) :global([data-testid='online-history-device-filter']),
  :global(:is([data-platform='android'], [data-platform='ios'])) .row,
  :global(:is([data-platform='android'], [data-platform='ios'])) .act,
  :global(:is([data-platform='android'], [data-platform='ios'])) .load-more,
  :global(:is([data-platform='android'], [data-platform='ios'])) .link-btn {
    min-height: 44px;
    display: inline-flex;
    align-items: center;
  }
  :global(:is([data-platform='android'], [data-platform='ios'])) .row {
    display: flex;
    align-items: center;
  }
</style>
