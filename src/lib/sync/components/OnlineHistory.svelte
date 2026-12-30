<script lang="ts">
  import { t } from '../../i18n';
  import { sync } from '../../ipc/sync';
  import type { SyncVaultStatus } from '../../ipc/types/SyncVaultStatus';
  import { history } from '../../stores/history.svelte';
  import { project } from '../../stores/project.svelte';
  import { ui } from '../../stores/ui.svelte';
  import { bookJobs } from '../bookJobs.svelte';
  import { historyStatus } from '../derive';
  import { formatSyncSize, ts } from '../i18n';
  import { syncStatus } from '../status.svelte';
  import { openBookBinding } from '../storage';
  import BookSheet from './sheets/BookSheet.svelte';

  let { book, blocked, enableBlocked }: { book: SyncVaultStatus; blocked: boolean; enableBlocked: boolean } = $props();
  const uid = $props.id();
  const publication = $derived(book.history_publication);
  const lines = $derived(historyStatus(publication, book.history_inventory.confirmed));
  let prompt = $state<boolean | null>(null);
  let failed = $state(false);
  let opener: HTMLElement | null = null;

  function open(on: boolean, event: MouseEvent): void {
    if (blocked || bookJobs.busy || on && enableBlocked) return;
    opener = event.currentTarget as HTMLElement;
    failed = false;
    prompt = on;
  }

  function exclusionReason(): string {
    const exclusion = publication.exclusion;
    if (exclusion?.reasons.includes('too_large')) return ts('sync.history.reasonTooLarge', { limit: formatSyncSize(exclusion.file_max) });
    return t(exclusion?.reasons.includes('unsupported') ? 'import.issue.unsupported' : 'import.issue.skipped');
  }

  async function confirm(on: boolean): Promise<void> {
    const binding = book.binding_nonce;
    const instance = project.openContext?.instance ?? null;
    const epoch = syncStatus.accountEpoch;
    function current(): boolean {
      return binding !== null && syncStatus.accountEpoch === epoch && project.openContext?.instance === instance &&
        openBookBinding(syncStatus.snapshot?.book, instance) === binding;
    }
    if (blocked || bookJobs.busy || on && enableBlocked || !current() || binding === null) return;
    failed = false;
    const action = ts(on ? 'sync.history.enableAction' : 'sync.history.disableAction');
    await bookJobs.run(action, 'sync.flow.io', async () => {
      try {
        await sync.syncHistoryConsent(binding, on);
        if (current()) prompt = null;
      } catch {
        if (current()) failed = true;
      }
    }, true);
  }
  function openOnlineHistory(): void {
    ui.settingsOpen = false;
    history.tab = 'online';
    ui.view = 'history';
  }
</script>

<div class="history" data-testid="sync-online-history">
  <button type="button" role="switch" aria-checked={publication.enabled} aria-describedby="{uid}-status"
    class="act" data-testid="sync-history-toggle" aria-disabled={blocked || bookJobs.busy || !publication.enabled && enableBlocked}
    onclick={(event) => open(!publication.enabled, event)}>
    {ts('sync.history.heading')}<span aria-hidden="true" class="toggle"></span>
  </button>
  {#if publication.enabled && publication.unprovable_signing_key}
    <button type="button" class="act" data-testid="sync-history-renew" aria-disabled={blocked || bookJobs.busy || enableBlocked}
      onclick={(event) => open(true, event)}>{ts('sync.history.enableAction')}</button>
  {/if}
  <div id="{uid}-status" role="status" data-testid="sync-history-status">
    {#each lines as key (key)}
      <p>{ts(key, key === 'sync.history.statusExcluded' ? { reason: exclusionReason() } : undefined)}</p>
    {/each}
  </div>
  {#if book.history_inventory.confirmed}
    <button type="button" class="act" data-testid="sync-history-open" onclick={openOnlineHistory}>
      {ts('sync.history.openOnline')}
    </button>
  {/if}
  <p>{ts('sync.history.localOnlyNote')}</p>
</div>

{#if prompt !== null}
  {@const on = prompt}
  {#snippet details()}
    {#if on}<p>{ts('sync.history.resumeNote')}</p>{/if}
  {/snippet}
  <BookSheet testid={on ? 'sync-history-on-sheet' : 'sync-history-off-sheet'}
    title={ts(on ? 'sync.history.enableTitle' : 'sync.history.disableTitle')}
    body={ts(on ? 'sync.history.enableBody' : 'sync.history.disableBody')} {details}
    action={ts(on ? 'sync.history.enableAction' : 'sync.history.disableAction')}
    busy={bookJobs.busy} line={failed ? ts('sync.flow.io') : ''}
    onconfirm={() => void confirm(on)} oncancel={() => { prompt = null; }}
    returnFocus={() => { if (opener?.isConnected) opener.focus(); }} />
{/if}

<style>
  .history { margin-top: 12px; }
  p {
    margin: 0 0 6px;
    font-size: 13px;
    line-height: 1.5;
    color: var(--ink-2);
  }
  .act {
    margin: 0 8px 6px 0;
    padding: 4px 10px;
    border: 1px solid var(--line);
    border-radius: var(--radius-btn);
    color: var(--ink-2);
  }
  .act:hover:not([aria-disabled='true']) { background: var(--bg-raise); }
  .act[aria-disabled='true'] { cursor: default; }
  .toggle {
    display: inline-block;
    vertical-align: middle;
    margin-inline-start: 8px;
    width: 24px;
    height: 14px;
    border: 1px solid var(--ink-3);
    border-radius: 8px;
    color: var(--ink-3);
  }
  .toggle::before {
    display: block;
    content: '';
    margin: 2px;
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: currentColor;
  }
  [aria-checked='true'] .toggle { color: var(--akari); border-color: currentColor; }
  [aria-checked='true'] .toggle::before { margin-inline-start: 12px; }
</style>
