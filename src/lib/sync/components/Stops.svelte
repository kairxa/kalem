<script lang="ts">
  import { tick } from 'svelte';
  import { formatDate } from '../../i18n/dates';
  import { localeState } from '../../i18n/locale.svelte';
  import { sync } from '../../ipc/sync';
  import { isMobileOs } from '../../platform';
  import { project } from '../../stores/project.svelte';
  import { ui } from '../../stores/ui.svelte';
  import { update } from '../../update/update.svelte';
  import { formatTime } from '../ago';
  import type { StopScreen } from '../derive';
  import { focusSyncHeading } from '../focus';
  import { ts } from '../i18n';
  import { createOpener } from '../openers.svelte';
  import { syncStatus } from '../status.svelte';
  import ReportOffer from './ReportOffer.svelte';
  import SignIn from './SignIn.svelte';

  let {
    screens,
    checkout,
    onJumpRedeem,
    refreshAccount,
  }: {
    screens: StopScreen[];
    checkout: boolean;
    onJumpRedeem: () => void;
    refreshAccount: () => Promise<void>;
  } = $props();

  const uid = $props.id();
  let redeemButton = $state<HTMLButtonElement | null>(null);
  const subscribe = createOpener('checkout', {
    refreshAccount: () => refreshAccount(),
    focusFallback: () => redeemButton,
  });

  const version = $derived(update.version);

  function clears(reason: string): string {
    return `${ts('sync.clears.label')} ${reason}`;
  }

  let reopening = $state(false);
  let downloadOpenFailed = $state(false);

  async function openDownload(): Promise<void> {
    downloadOpenFailed = false;
    const answer = await sync.syncLegalOpen('download', localeState.current === 'id').catch(() => null);
    downloadOpenFailed = answer?.kind !== 'opened';
  }

  async function retry(): Promise<void> {
    if (syncStatus.retryBusy) return;
    try {
      await syncStatus.retry();
    } catch (e) {
      ui.report(e);
    }
  }

  async function reopenBook(): Promise<void> {
    if (reopening || project.busy) return;
    const root = project.info?.root;
    if (!root) return;
    reopening = true;
    try {
      await project.close();
      if (project.info !== null) return;
      await project.open(root);
      await tick();
      const active = document.activeElement;
      if (active === null || active === document.body || !active.isConnected) {
        focusSyncHeading();
      }
    } finally {
      reopening = false;
    }
  }
</script>

{#each screens as screen (screen.kind)}
  <section class="group" data-testid="sync-stop-{screen.kind === 'paused410' ? '410' : screen.kind === 'dayBudget' ? 'day' : screen.kind === 'stateError' ? 'state' : screen.kind === 'flushRefused' ? 'flush-refused' : screen.kind === 'noResend' ? 'noresend' : screen.kind === 'clockExhausted' ? 'clock' : screen.kind}">
    {#if screen.kind === 'update'}
      <h4>{ts('sync.stop.updatePill')}</h4>
      <p>{ts('sync.stop.updateScreen')}</p>
      {#if version}<p class="hint">{ts('sync.stop.updateVersion', { version })}</p>{/if}
      {#if isMobileOs()}
        <p class="download">
          <button type="button" class="link" data-testid="sync-update-download" onclick={() => void openDownload()}>
            {ts('sync.stop.updateDownload')}
          </button>
        </p>
        {#if downloadOpenFailed}
          <p class="note" role="alert">{ts('sync.openers.refused')}</p>
        {/if}
      {:else}
        <p class="download">{ts('sync.stop.updateDownload')}</p>
      {/if}
      <p class="hint">{clears(ts('sync.clears.update'))}</p>
    {:else if screen.kind === 'auth'}
      <h4>{ts('sync.stop.authPill')}</h4>
      {#if screen.deletedOn === null}
        <p>{ts('sync.stop.authScreen')}</p>
        <p class="hint">{clears(ts('sync.clears.signin'))}</p>
      {:else}
        <p>{ts('sync.stop.authDeleted', { day: formatDate(new Date(screen.deletedOn)) })}</p>
        <p class="hint">{clears(ts('sync.clears.signinOther'))}</p>
      {/if}
      <SignIn showBack={false} onback={() => {}} />
    {:else if screen.kind === 'payment'}
      <h4>{ts('sync.stop.paymentPill')}</h4>
      <p id="{uid}-payment-still">{ts('sync.stop.paymentStill')}</p>
      <p class="hint">{clears(ts('sync.clears.payment'))}</p>
      <div class="actions">
        {#if checkout}
          <button
            type="button"
            class="act"
            data-testid="sync-402-subscribe"
            aria-describedby="{uid}-payment-still"
            aria-disabled={subscribe.busy}
            aria-busy={subscribe.busy}
            onclick={() => void subscribe.open()}
          >
            {ts('sync.billing.subscribe')}
          </button>
        {/if}
        <button
          type="button"
          class="link"
          data-testid="sync-402-redeem"
          aria-describedby="{uid}-payment-still"
          bind:this={redeemButton}
          onclick={onJumpRedeem}
        >
          {ts('sync.billing.redeem')}
        </button>
      </div>
      {#if subscribe.busy}
        <p class="note">{ts('sync.busy.opening')}</p>
      {/if}
      {#if subscribe.line}
        <p class="note" data-testid="sync-402-line">{ts(subscribe.line)}</p>
      {/if}
      <p class="visually-hidden" role="status" data-testid="sync-402-announce">
        {subscribe.busy
          ? ts('sync.busy.opening')
          : subscribe.announced
            ? ts(subscribe.announced)
            : subscribe.line
              ? ts(subscribe.line)
              : ''}
      </p>
    {:else if screen.kind === 'held'}
      <h4>{ts('sync.stop.heldPill')}</h4>
      <p>{ts('sync.stop.heldScreen')}</p>
      <p>{ts('sync.stop.heldStill')}</p>
      <p class="hint">{clears(ts('sync.clears.message'))}</p>
    {:else if screen.kind === 'paused410'}
      <h4>{ts('sync.stop.paused410Pill')}</h4>
      <p id="{uid}-paused410">{ts('sync.stop.paused410Screen')}</p>
      <p class="hint">{clears(ts('sync.clears.retryStart'))}</p>
      <button type="button" class="retry" data-testid="sync-retry" aria-disabled={syncStatus.retryBusy} aria-busy={syncStatus.retryBusy} onclick={retry}>
        {syncStatus.retryBusy ? ts('sync.retrying') : ts('sync.retry')}
      </button>
      <ReportOffer class="retry" target="sync-report-paused410" description="{uid}-paused410" />
    {:else if screen.kind === 'dayBudget'}
      <h4>{ts('sync.stop.dayPill')}</h4>
      <p id="{uid}-dayBudget">{ts('sync.stop.dayScreen', { time: formatTime(screen.until) })}</p>
      <p class="hint">{clears(ts('sync.clears.midnight'))}</p>
      <button type="button" class="retry" data-testid="sync-retry" aria-disabled={syncStatus.retryBusy} aria-busy={syncStatus.retryBusy} onclick={retry}>
        {syncStatus.retryBusy ? ts('sync.retrying') : ts('sync.retry')}
      </button>
      <ReportOffer class="retry" target="sync-report-dayBudget" description="{uid}-dayBudget" />
    {:else if screen.kind === 'stateError'}
      <h4>{ts('sync.stop.statePill')}</h4>
      <p>{ts('sync.stop.stateScreen', { error: ts(screen.error === 'disk_full' ? 'sync.stop.stateErrFull' : screen.error === 'denied' ? 'sync.stop.stateErrDenied' : 'sync.stop.stateErrOther') })}</p>
      <p class="hint">{clears(ts('sync.clears.disk'))}</p>
      <button type="button" class="retry" data-testid="sync-retry" aria-disabled={syncStatus.retryBusy} aria-busy={syncStatus.retryBusy} onclick={retry}>
        {syncStatus.retryBusy ? ts('sync.retrying') : ts('sync.retry')}
      </button>
    {:else if screen.kind === 'flushRefused'}
      <h4>{ts('sync.stop.flushRefusedPill')}</h4>
      <p id="{uid}-flush-refused">{ts('sync.stop.flushRefusedScreen')}</p>
      <p class="hint">{ts('sync.stop.flushRefusedBackup')}</p>
      <button
        type="button"
        class="retry"
        data-testid="sync-reopen-book"
        aria-describedby="{uid}-flush-refused"
        aria-disabled={reopening}
        aria-busy={reopening}
        onclick={() => void reopenBook()}
      >
        {ts('sync.stop.reopenBook')}
      </button>
    {:else if screen.kind === 'noResend'}
      <h4>{ts('sync.stop.noResendPill')}</h4>
      <p>{ts('sync.row.needsUpdate')}</p>
      {#if isMobileOs()}
        <p class="download">
          <button type="button" class="link" data-testid="sync-update-download" onclick={() => void openDownload()}>
            {ts('sync.stop.updateDownload')}
          </button>
        </p>
        {#if downloadOpenFailed}
          <p class="note" role="alert">{ts('sync.openers.refused')}</p>
        {/if}
      {:else}
        <p class="download">{ts('sync.stop.updateDownload')}</p>
      {/if}
      <p class="hint">{clears(ts('sync.clears.update'))}</p>
    {:else if screen.kind === 'offline'}
      <h4>{ts('sync.pill.offline')}</h4>
      <p>{ts('sync.stop.noAnswerScreen')}</p>
      <p class="hint">{ts('sync.stop.noAnswerClears')}</p>
    {:else if screen.kind === 'clockExhausted'}
      <h4>{ts('sync.stop.clockPill')}</h4>
      <p>{ts('sync.stop.clockScreen')}</p>
    {/if}
  </section>
{/each}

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
  .group p {
    margin: 0 0 8px;
    font-size: 13px;
    line-height: 1.5;
    color: var(--ink-2);
  }
  .group p.hint {
    font-size: 12px;
    color: var(--ink-3);
  }
  .group p.note {
    font-size: 12px;
    color: var(--ink-2);
  }
  .actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px 14px;
    margin-top: 6px;
  }
  .act {
    padding: 4px 12px;
    border: 1px solid color-mix(in oklch, var(--akari) 45%, transparent);
    border-radius: var(--radius-btn);
    font-size: 13px;
    color: var(--akari);
  }
  .act:hover:not([aria-disabled='true']) {
    background: var(--bg-raise);
  }
  .act[aria-disabled='true'] {
    color: var(--ink-3);
    border-color: var(--line);
    cursor: default;
  }
  .link {
    padding: 3px 0;
    font-size: 13px;
    color: var(--ink-2);
    text-decoration: underline;
    text-decoration-color: var(--line);
    text-underline-offset: 4px;
  }
  .link:hover {
    color: var(--ink);
    text-decoration-color: var(--ink-3);
  }
  .download {
    user-select: text;
    overflow-wrap: anywhere;
  }
  .group :global(button.retry) {
    flex: none;
    margin: 4px 0 8px;
    padding: 3px 10px;
    border: 1px solid var(--line);
    border-radius: var(--radius-btn);
    font-size: 12px;
    color: var(--ink-2);
  }
  .group :global(button.retry:hover:not([aria-disabled='true'])) {
    color: var(--ink);
    border-color: var(--ink-3);
  }
  .group :global(button.retry[aria-disabled='true']) {
    opacity: 0.5;
    cursor: default;
  }
</style>
