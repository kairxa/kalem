<script lang="ts">
  import { isMobileOs } from '../../platform';
  import { binder } from '../../stores/binder.svelte';
  import { editorSession } from '../../stores/editorSession.svelte';
  import { project } from '../../stores/project.svelte';
  import { ui } from '../../stores/ui.svelte';
  import { sync } from '../../ipc/sync';
  import { bookJobs } from '../bookJobs.svelte';
  import type { AttentionRow } from '../derive';
  import { ts } from '../i18n';
  import { syncStatus } from '../status.svelte';
  import { openBookBinding } from '../storage';
  import ReportOffer from './ReportOffer.svelte';
  import BookSheet from './sheets/BookSheet.svelte';

  let {
    rows,
    checkout,
    onJumpSubscribe,
    onJumpRedeem,
  }: { rows: AttentionRow[]; checkout: boolean; onJumpSubscribe: () => void; onJumpRedeem: () => void } = $props();

  const uid = $props.id();
  const snapshot = $derived(syncStatus.snapshot);
  const binding = $derived(openBookBinding(snapshot?.book, project.openContext?.instance ?? null));
  const canRestart = $derived(binding !== null && snapshot?.book?.history_restart && !snapshot.ask && !snapshot.stop);
  let restart = $state<{ binding: string; session: number; account: number } | null>(null);
  let restartFailed = $state(false);
  let restartOpener: HTMLElement | null = null;
  const restartCurrent = $derived(canRestart && restart !== null && restart.binding === binding &&
    restart.session === project.session && restart.account === syncStatus.accountEpoch);
  $effect(() => {
    if (!restartCurrent) {
      restart = null;
      restartFailed = false;
    }
  });

  function offerRestart(event: MouseEvent): void {
    if (!canRestart || binding === null || bookJobs.busy) return;
    restartOpener = event.currentTarget as HTMLElement;
    restartFailed = false;
    restart = { binding, session: project.session, account: syncStatus.accountEpoch };
  }

  async function confirmRestart(): Promise<void> {
    const target = restart;
    const instance = project.openContext?.instance ?? null;
    function current(): boolean {
      return target !== null && syncStatus.accountEpoch === target.account && project.session === target.session &&
        openBookBinding(syncStatus.snapshot?.book, instance) === target.binding;
    }
    if (!restartCurrent || !current() || target === null || bookJobs.busy) return;
    restartFailed = false;
    await bookJobs.run(ts('sync.history.restartAction'), 'sync.flow.io', async () => {
      try {
        await sync.syncRestartHistory(target.binding);
        if (current()) restart = null;
      } catch {
        if (current()) restartFailed = true;
      }
    }, true);
  }

  function resolvable(nodeId: string | null): nodeId is string {
    if (!nodeId) return false;
    const at = binder.find(nodeId);
    return !!at && at.node.kind === 'doc' && !at.inTrash;
  }

  async function openFile(nodeId: string, review: boolean): Promise<void> {
    if (!resolvable(nodeId)) return;
    ui.settingsOpen = false;
    ui.view = 'write';
    if (review) {
      binder.selectedId = nodeId;
      await editorSession.select(nodeId, 0, 0);
    } else {
      await binder.select(nodeId, { holdInput: true });
      editorSession.focus();
    }
  }

  async function retry(): Promise<void> {
    if (syncStatus.retryBusy) return;
    try {
      await syncStatus.retry();
    } catch (e) {
      ui.report(e);
    }
  }
</script>

<section class="group" aria-labelledby="sync-attention-head" data-testid="sync-attention">
  <h4 id="sync-attention-head">{ts('sync.rows.heading')}</h4>
  {#if rows.length === 0}
    <p class="empty">{ts('sync.rows.empty')}</p>
  {:else}
    <ul>
      {#each rows as row, i (row.id)}
        <li data-testid="sync-row" data-kind={row.kind}>
          <p id="{uid}-row-{i}">{ts(row.line, row.vars)}</p>
          {#if row.download}
            <p class="download">{ts(isMobileOs() ? 'sync.stop.updatePlay' : 'sync.stop.updateDownload')}</p>
          {/if}
          {#if row.nodeId && row.navigate && resolvable(row.nodeId)}
            {@const id = row.nodeId}
            {@const review = row.navigate === 'review'}
            <button
              type="button"
              class="act"
              data-testid={review ? 'sync-row-review' : 'sync-row-open'}
              aria-describedby="{uid}-row-{i}"
              onclick={() => void openFile(id, review)}
            >
              {review ? ts('sync.rows.review') : ts('sync.rows.open')}
            </button>
          {/if}
          {#if row.retry}
            <button
              type="button"
              class="act"
              data-testid="sync-row-retry"
              aria-describedby="{uid}-row-{i}"
              aria-disabled={syncStatus.retryBusy}
              aria-busy={syncStatus.retryBusy}
              onclick={retry}
            >
              {syncStatus.retryBusy ? ts('sync.retrying') : ts('sync.retry')}
            </button>
          {/if}
          {#if row.kind === 'failed_apply' || row.kind === 'unopenable'}
            <ReportOffer class="act" target={`sync-report-row-${row.id}`} description="{uid}-row-{i}" />
          {/if}
          {#if row.billing}
            {#if checkout}
              <button
                type="button"
                class="act"
                data-testid="sync-row-subscribe"
                aria-describedby="{uid}-row-{i}"
                onclick={onJumpSubscribe}
              >
                {ts('sync.billing.subscribe')}
              </button>
            {/if}
            <button type="button" class="act" data-testid="sync-row-redeem" aria-describedby="{uid}-row-{i}" onclick={onJumpRedeem}>
              {ts('sync.billing.redeem')}
            </button>
          {/if}
          {#if row.kind === 'history_reserve' && row.retry}
            <p class="download">{ts('sync.clears.label')} {ts('sync.clears.reserve')}</p>
          {/if}
          {#if row.kind === 'history_damaged' && canRestart}
            <button type="button" class="act" data-testid="sync-history-restart" aria-describedby="{uid}-row-{i}"
              aria-disabled={bookJobs.busy} aria-busy={bookJobs.busy} onclick={offerRestart}>
              {ts('sync.history.restartAction')}
            </button>
          {/if}
        </li>
      {/each}
    </ul>
  {/if}
</section>

{#if restartCurrent}
  <BookSheet testid="sync-history-restart-sheet" title={ts('sync.history.restartAction')}
    body={ts('sync.history.restartBody')} action={ts('sync.history.restartAction')}
    busy={bookJobs.busy} line={restartFailed ? ts('sync.flow.io') : ''}
    onconfirm={() => void confirmRestart()} oncancel={() => { restart = null; restartFailed = false; }}
    returnFocus={() => { if (restartOpener?.isConnected) restartOpener.focus(); }} />
{/if}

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
  .group ul {
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .group li {
    margin: 0 0 14px;
  }
  .group li:last-child {
    margin-bottom: 8px;
  }
  .group p {
    margin: 0 0 6px;
    font-size: 13px;
    line-height: 1.5;
    color: var(--ink-2);
  }
  .group p.empty {
    color: var(--ink-3);
  }
  .download {
    user-select: text;
    overflow-wrap: anywhere;
  }
  .group :global(button.act) {
    width: auto;
    height: 20px;
    padding: 0 6px;
    margin: 2px 6px 4px -6px;
    font-size: 13px;
    color: var(--akari);
    white-space: nowrap;
  }
  .group :global(button.act:hover:not([aria-disabled='true'])) {
    text-decoration: underline;
  }
  .group :global(button.act[aria-disabled='true']) {
    opacity: 0.6;
    cursor: default;
  }
</style>
