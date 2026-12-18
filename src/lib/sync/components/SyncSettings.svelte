<script lang="ts">
  import { onMount, untrack } from 'svelte';
  import { ui } from '../../stores/ui.svelte';
  import { project } from '../../stores/project.svelte';
  import { isMobileOs } from '../../platform';
  import { later } from '../../timers';
  import { waitText } from '../ago';

  import { sync } from '../../ipc/sync';
  import type { SyncAccount } from '../../ipc/types/SyncAccount';
  import { bookJobs } from '../bookJobs.svelte';
  import { focusReturningReportOffer, focusSyncHeading } from '../focus';
  import { syncHooks } from '../hooks';
  import { attention, pillSentence, pillState, stops } from '../derive';
  import { ts } from '../i18n';
  import { keysHold } from '../keysHold.svelte';
  import { capabilities } from '../capabilities.svelte';
  import { kitGateFocus } from '../kitGateFocus';
  import { syncStatus } from '../status.svelte';
  import { openBookBinding } from '../storage';
  import Attention from './Attention.svelte';
  import SignedIn from './SignedIn.svelte';
  import SignedOut from './SignedOut.svelte';
  import Stops from './Stops.svelte';
  import KeysSheet from './sheets/KeysSheet.svelte';

  onMount(focusReturningReportOffer);

  const snapshot = $derived(syncStatus.snapshot);
  let account = $state<SyncAccount | null>(null);
  let accountFailed = $state(false);
  let accountLoading = $state(false);
  let accountSeq = 0;

  async function loadAccount(): Promise<void> {
    if (accountLoading) return;
    accountLoading = true;
    accountFailed = false;
    const mine = ++accountSeq;
    let reply: SyncAccount | null = null;
    let ok = true;
    try {
      reply = await sync.syncAccount();
    } catch {
      ok = false;
    }
    accountLoading = false;
    if (mine !== accountSeq || !snapshot?.account) return;
    if (!ok || !reply) {
      account = null;
      accountFailed = true;
      return;
    }
    account = reply;
  }

  $effect(() => {
    if (!snapshot?.account) {
      account = null;
      accountFailed = false;
      accountSeq++;
    } else if (!account && !accountFailed && !accountLoading) {
      void loadAccount();
    }
  });

  let wasSignedIn = false;
  $effect(() => {
    const signedIn = snapshot?.account != null;
    if (wasSignedIn !== signedIn) {
      const active = document.activeElement;
      if (
        (active === null || active === document.body || !active.isConnected) &&
        (wasSignedIn || !kitGateFocus.pending())
      ) {
        focusSyncHeading();
      }
    }
    wasSignedIn = signedIn;
  });

  const view = $derived(snapshot?.account?.view ?? account?.view ?? null);
  const checkout = $derived(!capabilities.preview && !isMobileOs() && (snapshot?.account?.view?.checkout ?? account?.view?.checkout ?? false));
  const unavailable = $derived(account?.unavailable ?? null);
  const gone = $derived(account?.present === false);

  let billingHeading = $state<HTMLElement | null>(null);
  let redeemInput = $state<HTMLInputElement | null>(null);
  let subscribeButton = $state<HTMLButtonElement | null>(null);

  function jumpToBilling(which: 'subscribe' | 'redeem'): void {
    const el = which === 'subscribe' ? (subscribeButton ?? billingHeading) : (redeemInput ?? billingHeading);
    el?.scrollIntoView({ block: 'nearest' });
    el?.focus({ preventScroll: true });
  }
  const offReason = $derived.by(() => {
    const run = snapshot?.run;
    if (run?.kind !== 'off') return null;
    if (run.reason === 'other_window' || run.reason === 'no_lock_support') return run.reason;
    return null;
  });
  let now = $state(Date.now());
  const pill = $derived(pillState(bookJobs.pillSnapshot, now, syncStatus.roundActiveSince, bookJobs.localSave));
  const status = $derived(pill.kind === 'none' ? '' : pillSentence(pill, snapshot));
  const screens = $derived(stops(snapshot));
  const binding = $derived(openBookBinding(snapshot?.book, project.openContext?.instance ?? null));
  const rows = $derived(attention(snapshot, view).filter((row) => row.kind !== 'history_reserve' || binding !== null));
  const backoffUntil = $derived(snapshot?.backoff_until);
  const wait = $derived(backoffUntil === undefined ? 0 : Math.max(0, backoffUntil - now));
  $effect(() => {
    snapshot;
    syncStatus.roundActiveSince;
    now = Date.now();
  });
  $effect(() => {
    const remaining = pill.kind === 'thinning' ? pill.remaining : wait;
    if (remaining > 0) return untrack(() => later('sync.backoffCountdown', Math.min(remaining, 1_000), () => { now = Date.now(); }));
  });

  async function retry(): Promise<void> {
    if (syncStatus.retryBusy) return;
    try {
      await syncStatus.retry();
    } catch (error) {
      ui.report(error);
    }
  }
</script>

<section class="sync" data-testid="settings-sync">
  <h3 class="label-caps" id="sync-settings-heading" tabindex="-1">{syncHooks.settingsLabel}</h3>
  <p class="status worker-line" role="status" data-testid="sync-books-stopped-line">{bookJobs.stoppedLine}</p>
  <p class="status" class:visually-hidden={!syncStatus.retryThrottled} role="status" data-testid="sync-retry-announce">
    {syncStatus.retryThrottled ? ts('sync.retryThrottled') : syncStatus.retryBusy ? ts('sync.retrying') : ''}
  </p>
  {#if capabilities.previewCopy && (!capabilities.preview?.ready || !snapshot?.account || gone || offReason !== null)}
    <p class="status" data-testid="sync-preview-account">{capabilities.previewCopy.account}</p>
  {/if}
  {#if capabilities.preview && !capabilities.preview.ready && capabilities.previewCopy}
    <div class="group" data-testid="sync-preview-off">
      <p role="status">{capabilities.previewCopy.off}</p>
    </div>
  {:else if snapshot !== null && !(snapshot.run.kind === 'off' && snapshot.run.reason === 'not_started')}
    {#if offReason !== null}
      <div class="group" data-testid="sync-off">
        <p>{offReason === 'other_window' ? ts('sync.off.otherWindow') : ts('sync.off.noLock')}</p>
      </div>
    {:else if snapshot.account === null || gone}
      <SignedOut />
    {:else}
      {#if status !== '' && screens.length === 0}
        <p class="status" data-testid="sync-status">{status}</p>
      {/if}
      {#if wait > 0 && !snapshot.ask && (screens.length === 0 || screens.every((screen) => screen.kind === 'offline'))}
        <div class="backoff">
          <p class="status" id="sync-backoff-line" data-testid="sync-backoff-line">{ts('sync.backoff.wait', { time: waitText(wait) })}</p>
          <button type="button" class="retry" data-testid="sync-retry" aria-describedby="sync-backoff-line"
            aria-disabled={syncStatus.retryBusy} aria-busy={syncStatus.retryBusy} onclick={retry}>
            {ts(syncStatus.retryBusy ? 'sync.retrying' : 'sync.retry')}
          </button>
        </div>
      {/if}
      <div data-testid="sync-stops">
        <Stops {screens} {checkout} onJumpRedeem={() => jumpToBilling('redeem')} refreshAccount={loadAccount} />
      </div>
      {#if snapshot.book !== null || rows.length > 0}
        <Attention
          {rows}
          {checkout}
          onJumpSubscribe={() => jumpToBilling('subscribe')}
          onJumpRedeem={() => jumpToBilling('redeem')}
        />
      {/if}
      <SignedIn
        {view}
        {unavailable}
        failed={accountFailed}
        {checkout}
        onRetry={() => void loadAccount()}
        refreshAccount={loadAccount}
        registerRedeem={(el) => (redeemInput = el)}
        registerSubscribe={(el) => (subscribeButton = el)}
        registerBilling={(el) => (billingHeading = el)}
      />
    {/if}
  {/if}
</section>
{#if keysHold.stands}
  <KeysSheet
    flow={keysHold.flow ?? 'signin'}
    opener={keysHold.opener}
    ondone={(outcome, orphaned) => {
      keysHold.take()?.(outcome, orphaned);
    }}
  />
{/if}

<style>
  .sync {
    padding: 18px 0 6px;
  }
  .sync h3 {
    margin: 0 0 14px;
    font-weight: 400;
  }
  .sync h3:focus {
    outline: none;
  }
  .group {
    border-top: 1px solid var(--line-soft);
    padding: 18px 0 6px;
  }
  .status {
    margin: 0 0 14px;
    font-size: 13px;
    color: var(--ink-2);
  }
  .backoff {
    margin-bottom: 14px;
  }
  .backoff .status {
    margin-bottom: 6px;
  }
  .retry {
    padding: 4px 10px;
    border: 1px solid var(--line);
    border-radius: var(--radius-btn);
    color: var(--ink-2);
  }
  .retry:hover:not([aria-disabled='true']) {
    border-color: var(--ink-3);
    color: var(--ink);
  }
  .worker-line:empty {
    margin: 0;
  }
</style>
