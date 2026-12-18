<script lang="ts">
  import { onMount } from 'svelte';
  import { t } from '../../i18n';
  import { formatDate } from '../../i18n/dates';
  import { sync } from '../../ipc/sync';
  import { isMobileOs } from '../../platform';
  import type { SyncAccountView } from '../../ipc/types/SyncAccountView';
  import type { SyncBillingRow } from '../../ipc/types/SyncBillingRow';
  import { billingStatusInfo, redeemLine } from '../account';
  import { ts, type SyncMessageKey } from '../i18n';
  import { createOpener } from '../openers.svelte';

  const uid = $props.id();

  let {
    view,
    checkout,
    refreshAccount,
    registerRedeem,
    registerSubscribe,
    registerBilling,
  }: {
    view: SyncAccountView | null;
    checkout: boolean;
    refreshAccount: () => Promise<void>;
    registerRedeem: (el: HTMLInputElement | null) => void;
    registerSubscribe: (el: HTMLButtonElement | null) => void;
    registerBilling: (el: HTMLElement | null) => void;
  } = $props();

  let rows = $state<SyncBillingRow[] | null>(null);
  let failed = $state(false);
  let keysDown = $state(false);
  let code = $state('');
  let redeeming = $state(false);
  let redeemNote = $state<{ key: SyncMessageKey; vars: Record<string, string | number>; ok: boolean } | null>(null);

  let heading = $state<HTMLElement | null>(null);
  let codeInput = $state<HTMLInputElement | null>(null);
  let portalButton = $state<HTMLButtonElement | null>(null);
  let subscribeButton = $state<HTMLButtonElement | null>(null);
  const mobileStore = $derived(isMobileOs());
  const showCheckout = $derived(checkout && !mobileStore);
  const subscribePrimary = $derived(showCheckout && view?.state !== 'active');
  $effect(() => registerBilling(heading));
  $effect(() => registerRedeem(codeInput));
  $effect(() => registerSubscribe(subscribeButton));

  const portal = createOpener('portal', { refreshAccount: () => refreshAccount(), focusFallback: () => heading });
  const subscribe = createOpener('checkout', {
    refreshAccount: () => refreshAccount(),
    focusFallback: () => portalButton ?? heading,
  });

  async function load(): Promise<void> {
    failed = false;
    keysDown = false;
    try {
      const answer = await sync.syncBilling();
      if (answer.kind === 'keys_unavailable') {
        rows = null;
        keysDown = true;
        return;
      }
      rows = answer.rows;
    } catch {
      rows = null;
      failed = true;
    }
  }

  onMount(() => void load());

  async function redeem(): Promise<void> {
    if (redeeming) return;
    redeeming = true;
    redeemNote = null;
    try {
      const answer = await sync.syncRedeem(code);
      if (answer.kind === 'redeemed') {
        const line = redeemLine(view, answer.account);
        redeemNote = { key: line.key, vars: { day: formatDate(new Date(line.millis)) }, ok: true };
        code = '';
        void refreshAccount();
      } else if (answer.kind === 'code_unknown') {
        redeemNote = { key: 'sync.billing.codeUnknown', vars: {}, ok: false };
      } else if (answer.kind === 'code_used') {
        redeemNote = { key: 'sync.billing.codeUsed', vars: {}, ok: false };
      } else if (answer.kind === 'not_applicable') {
        redeemNote = { key: 'sync.billing.codeNotApplicable', vars: {}, ok: false };
      } else {
        redeemNote = { key: 'sync.keys.unavailable', vars: {}, ok: false };
      }
    } catch {
      redeemNote = { key: 'sync.generic.unreachable', vars: {}, ok: false };
    } finally {
      redeeming = false;
    }
  }
</script>

<section class="group" aria-labelledby="{uid}-head" data-testid="sync-billing">
  <h4 id="{uid}-head" bind:this={heading} tabindex="-1">{ts('sync.billing.heading')}</h4>
  {#if failed}
    <p class="error" role="alert">{ts('sync.generic.unreachable')}</p>
    <button type="button" class="retry" data-testid="sync-billing-retry" onclick={() => void load()}>{t('clip.retry')}</button>
  {:else if keysDown}
    <p class="note">{ts('sync.keys.unavailable')}</p>
    <button type="button" class="retry" data-testid="sync-billing-retry" onclick={() => void load()}>{t('clip.retry')}</button>
  {:else if rows === null}
    <p class="note">{ts('sync.generic.loading')}</p>
  {:else if rows.length === 0}
    <p class="note">{ts('sync.billing.empty')}</p>
  {:else}
    <ul>
      {#each rows as row, i (i)}
        {@const info = billingStatusInfo(row.status)}
        {@const statusLabel = info.labelKey ? ts(info.labelKey) : info.fallback}
        <li data-testid="sync-billing-row">
          {#if row.ended_at !== null}
            <p class="row-line">
              <span class="dot {info.tone}" aria-hidden="true"></span>
              <span class="row-text"><span class="row-status">{statusLabel}</span><span class="sep" aria-hidden="true"> — </span>{ts('sync.billing.rowEnded', { day: formatDate(new Date(row.ended_at)) })}</span>
            </p>
            <p class="hint ended">{ts('sync.billing.rowOriginalUntil', { day: formatDate(new Date(row.until)) })}</p>
          {:else}
            <p class="row-line">
              <span class="dot {info.tone}" aria-hidden="true"></span>
              <span class="row-text"><span class="row-status">{statusLabel}</span><span class="sep" aria-hidden="true"> — </span>{ts(info.untilKey, { day: formatDate(new Date(row.until)) })}</span>
            </p>
          {/if}
        </li>
      {/each}
    </ul>
  {/if}
  {#if mobileStore}
    <p class="note" data-testid="sync-billing-web-note">{ts('sync.billing.manageOnWeb')}</p>
  {:else}
    <div class="actions">
      <button
        type="button"
        class="quiet"
        data-testid="sync-portal-open"
        aria-disabled={portal.busy}
        aria-busy={portal.busy}
        bind:this={portalButton}
        onclick={() => void portal.open()}
      >
        {ts('sync.billing.manage')}
      </button>
      {#if showCheckout}
        <button
          type="button"
          class={subscribePrimary ? 'act' : 'quiet'}
          data-testid="sync-checkout-open"
          aria-disabled={subscribe.busy}
          aria-busy={subscribe.busy}
          bind:this={subscribeButton}
          onclick={() => void subscribe.open()}
        >
          {ts('sync.billing.subscribe')}
        </button>
      {/if}
    </div>
  {/if}
  {#if portal.busy}
    <p class="note">{ts('sync.busy.opening')}</p>
  {/if}
  {#if portal.line}
    <p class="note" data-testid="sync-billing-line">{ts(portal.line)}</p>
  {/if}
  {#if subscribe.busy}
    <p class="note">{ts('sync.busy.opening')}</p>
  {/if}
  {#if subscribe.line}
    <p class="note" data-testid="sync-billing-line">{ts(subscribe.line)}</p>
  {/if}
  <form
    class="redeem"
    data-testid="sync-redeem"
    onsubmit={(e) => {
      e.preventDefault();
      void redeem();
    }}
  >
    <h5 class="sub">{ts('sync.billing.redeemTitle')}</h5>
    <label class="small" for="{uid}-code">{ts('sync.billing.codeLabel')}</label>
    <input
      id="{uid}-code"
      class="text"
      type="text"
      autocomplete="off"
      autocapitalize="off"
      spellcheck="false"
      data-testid="sync-redeem-code"
      aria-invalid={redeemNote !== null && !redeemNote.ok}
      aria-describedby={redeemNote ? `${uid}-redeem-note` : undefined}
      bind:this={codeInput}
      bind:value={code}
    />
    {#if redeemNote}
      {#if redeemNote.ok}
        <p class="note" id="{uid}-redeem-note" data-testid="sync-redeem-note">{ts(redeemNote.key, redeemNote.vars)}</p>
      {:else}
        <p class="error" id="{uid}-redeem-note" role="alert" data-testid="sync-redeem-note">{ts(redeemNote.key, redeemNote.vars)}</p>
      {/if}
    {/if}
    {#if redeeming}
      <p class="note">{ts('sync.busy.redeeming')}</p>
    {/if}
    <p class="visually-hidden" role="status" data-testid="sync-redeem-announce">
      {redeeming ? ts('sync.busy.redeeming') : redeemNote?.ok ? ts(redeemNote.key, redeemNote.vars) : ''}
    </p>
    <div class="actions">
      <button
        type="submit"
        class={subscribePrimary ? 'quiet' : 'act'}
        data-testid="sync-redeem-go"
        aria-disabled={redeeming}
        aria-busy={redeeming}
      >
        {ts('sync.billing.redeem')}
      </button>
    </div>
  </form>
  <p class="visually-hidden" role="status" data-testid="sync-portal-announce">
    {portal.busy ? ts('sync.busy.opening') : portal.announced ? ts(portal.announced) : portal.line ? ts(portal.line) : ''}
  </p>
  <p class="visually-hidden" role="status" data-testid="sync-checkout-announce">
    {subscribe.busy
      ? ts('sync.busy.opening')
      : subscribe.announced
        ? ts(subscribe.announced)
        : subscribe.line
          ? ts(subscribe.line)
          : ''}
  </p>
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
  .group h4:focus {
    outline: none;
  }
  .sub {
    margin: 0 0 8px;
    font-size: 13px;
    font-weight: 500;
    color: var(--ink);
  }
  .group ul {
    margin: 10px 0 6px;
    padding: 0;
    list-style: none;
    border-top: 1px solid var(--line-soft);
  }
  .group li {
    padding: 9px 0 10px;
    border-bottom: 1px solid var(--line-soft);
  }
  .group li p {
    margin: 0;
    font-size: 13px;
    line-height: 1.5;
    color: var(--ink-2);
    overflow-wrap: anywhere;
  }
  .row-line {
    display: flex;
    align-items: baseline;
    gap: 8px;
  }
  .row-text {
    min-width: 0;
  }
  .dot {
    display: inline-block;
    width: 6px;
    height: 6px;
    border-radius: 50%;
    transform: translateY(-1px);
    flex: none;
    background: var(--nezumi);
  }
  .dot.active {
    background: var(--koke);
  }
  .dot.trial {
    background: var(--akari);
  }
  .dot.warn {
    background: var(--shu);
  }
  .dot.muted {
    background: var(--kuchiba);
  }
  .row-status {
    color: var(--ink);
    font-weight: 500;
  }
  .sep {
    color: var(--ink-3);
    padding: 0 4px;
  }
  .group p.hint {
    font-size: 12px;
    color: var(--ink-3);
  }
  .group p.hint.ended {
    margin-top: 2px;
    padding-left: 14px;
  }
  .group p.note {
    margin: 6px 0 8px;
    font-size: 12px;
    color: var(--ink-2);
  }
  .group p.error {
    margin: 6px 0 0;
    font-size: 12px;
    line-height: 1.4;
    color: var(--shu);
  }
  .actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px 12px;
    margin: 10px 0 6px;
  }
  .redeem {
    margin-top: 14px;
    padding-top: 12px;
    border-top: 1px solid var(--line-soft);
    margin-bottom: 4px;
  }
  .quiet,
  .retry {
    flex: none;
    margin: 4px 0 8px;
    padding: 3px 10px;
    border: 1px solid var(--line);
    border-radius: var(--radius-btn);
    font-size: 12px;
    color: var(--ink-2);
  }
  .actions .quiet {
    margin: 0;
    padding: 4px 12px;
    font-size: 13px;
  }
  .quiet:hover:not([aria-disabled='true']),
  .retry:hover {
    color: var(--ink);
    border-color: var(--ink-3);
  }
  .quiet[aria-disabled='true'] {
    opacity: 0.5;
    cursor: default;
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
  .small {
    display: block;
    padding: 0;
    margin: 0 0 5px;
    font-size: 12px;
    color: var(--ink-2);
  }
  .text {
    width: 100%;
    padding: 5px 8px;
    background: var(--bg);
    border: 1px solid var(--line);
    border-radius: 4px;
    color: var(--ink);
    font-size: 13px;
  }
  .text:focus-visible {
    outline: none;
    border-color: color-mix(in oklch, var(--akari) 60%, transparent);
    box-shadow: 0 0 0 calc(var(--focus-ring-width, 1px) - 1px) var(--focus-ring, transparent);
  }
  .text[aria-invalid='true'] {
    border-color: var(--shu);
  }
</style>
