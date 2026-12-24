<script lang="ts">
  import { onMount } from 'svelte';
  import { ui } from '../../stores/ui.svelte';
  import { publishCapabilities } from '../capabilities.svelte';
  import { formatPublishBytes, publishErrorText, tp } from '../i18n';
  import { publishStore } from '../store.svelte';
  import Icon from '../../components/ui/Icon.svelte';

  const status = $derived(publishStore.status);
  const account = $derived(status?.account ?? null);
  const site = $derived(status?.site ?? null);
  const err = $derived(publishStore.error);

  function planLabel(plan: string): string {
    switch (plan.toLowerCase()) {
      case 'free':
        return tp('publish.plan.free');
      case 'paid':
      case 'publish':
        return tp('publish.plan.paid');
      case 'founder':
        return tp('publish.plan.founder');
      case 'bundle':
      case 'creator':
      case 'creator_bundle':
        return tp('publish.plan.bundle');
      default:
        return plan;
    }
  }

  onMount(() => {
    void publishStore.refreshStatus().then(() => {
      if (publishStore.signedIn) void publishStore.refreshAccount();
    });
  });

  function openPublishSheet() {
    ui.settingsOpen = false;
    publishStore.openSheet();
  }
</script>

<section class="group pub-settings" data-testid="settings-publish" aria-labelledby="publish-settings-heading">
  <h3 class="label-caps" id="publish-settings-heading" tabindex="-1">{tp('publish.settings.heading')}</h3>

  <div class="block first">
    <h4>{tp('publish.settings.accountTitle')}</h4>
    {#if err}
      <p class="err" role="alert" data-testid="publish-settings-error">{publishErrorText(err.code, err.message, err.chapter_titles)}</p>
    {/if}
    {#if status?.keychain_ok === false}
      <p class="err" role="alert" data-testid="publish-settings-keychain-error">{tp('publish.auth.keychainError')}</p>
    {/if}
    {#if publishStore.signedIn}
      {#if account}
        <p class="meta">
          {tp('publish.settings.plan', {
            plan: planLabel(account.plan),
            sites: account.sites_used,
            maxSites: account.sites_limit,
          })}
        </p>
        <p class="meta">
          {tp('publish.settings.storage', {
            used: formatPublishBytes(account.storage_bytes),
            limit: formatPublishBytes(account.storage_limit_bytes),
          })}
        </p>
      {/if}
      <p class="note">{tp('publish.settings.coupledNote')}</p>
      <div class="row">
        <button
          type="button"
          class="btn-secondary"
          data-testid="publish-settings-signout"
          disabled={publishStore.busy}
          onclick={() => void publishStore.signOut()}
        >
          {tp('publish.settings.signOut')}
        </button>
      </div>
    {:else}
      <p class="meta">{tp('publish.settings.signedOut')}</p>
      {#if !status?.sync_signed_in && status?.keychain_ok !== false}
        <p class="note">{publishCapabilities.syncEnabled ? tp('publish.auth.syncRequired') : tp('publish.err.sync_unavailable')}</p>
      {/if}
      <div class="row">
        {#if status?.sync_signed_in}
          <button
            type="button"
            class="btn-action"
            data-testid="publish-settings-signin-sync"
            disabled={publishStore.signingIn || status?.keychain_ok === false}
            onclick={() => void publishStore.signInSync()}
          >
            {publishStore.signingIn ? tp('publish.auth.signingIn') : tp('publish.auth.continueSync')}
          </button>
        {:else if publishCapabilities.syncEnabled}
          <button
            type="button"
            class="btn-secondary"
            data-testid="publish-settings-open-sync"
            onclick={() => ui.openSettings?.('sync')}
          >
            {tp('publish.auth.openSyncSettings')}
          </button>
        {/if}
      </div>
    {/if}
  </div>

  <div class="block">
    <h4>{tp('publish.settings.studioSectionTitle')}</h4>
    <p class="note">{tp('publish.settings.studioSectionBody')}</p>
    <div class="row">
      <button
        type="button"
        class="btn-action"
        data-testid="publish-settings-open-studio"
        disabled={!publishStore.signedIn}
        onclick={() => void publishStore.openStudio()}
      >
        {tp('publish.openStudio')}
      </button>
      <button
        type="button"
        class="btn-secondary"
        data-testid="publish-settings-copy-studio"
        onclick={() => void publishStore.copyStudioBaseUrl()}
      >
        {tp('publish.copyStudioUrl')}
      </button>
    </div>
  </div>

  <div class="block">
    <h4>{tp('publish.settings.bookSectionTitle')}</h4>
    {#if site}
      <p class="meta">{site.live_url}</p>
      <div class="row">
        <button type="button" class="btn-secondary" onclick={openPublishSheet}>
          {tp('publish.settings.openPublishSheet')}
        </button>
      </div>
    {:else}
      <p class="note">{tp('publish.settings.bookNotLinked')}</p>
    {/if}
  </div>

  <details class="compare-box" data-testid="publish-sync-comparison">
    <summary class="compare-sum">
      <span class="chev" aria-hidden="true"><Icon name="chev" size={10} /></span>
      <span>{tp('publish.settings.compareSummary')}</span>
    </summary>
    <div class="compare-grid">
      <div class="card">
        <div class="card-head">
          <strong>{tp('publish.settings.syncCardTitle')}</strong>
          <span class="pill">{tp('publish.settings.syncCardBadge')}</span>
        </div>
        <p>{tp('publish.settings.syncCardBody')}</p>
      </div>
      <div class="card">
        <div class="card-head">
          <strong>{tp('publish.settings.publishCardTitle')}</strong>
          <span class="pill">{tp('publish.settings.publishCardBadge')}</span>
        </div>
        <p>{tp('publish.settings.publishCardBody')}</p>
      </div>
    </div>
  </details>
</section>

<style>
  .group {
    border-top: 1px solid var(--line-soft);
    padding: 18px 0 6px;
  }
  .pub-settings {
    display: flex;
    flex-direction: column;
    gap: 14px;
  }
  h3 {
    margin: 0;
    font-weight: 400;
  }
  h4 {
    margin: 0 0 6px;
    font-size: 13px;
    font-weight: 500;
    color: var(--ink);
  }
  .block {
    padding-top: 12px;
    border-top: 1px solid var(--line-soft);
  }
  .block.first {
    padding-top: 2px;
    border-top: 0;
  }
  .compare-box {
    padding-top: 12px;
    border-top: 1px solid var(--line-soft);
  }
  .compare-sum {
    display: flex;
    align-items: center;
    gap: 6px;
    min-height: 28px;
    cursor: pointer;
    list-style: none;
    font-size: 13px;
    color: var(--ink-2);
  }
  .compare-sum::-webkit-details-marker {
    display: none;
  }
  .compare-sum:hover {
    color: var(--ink);
  }
  .compare-sum .chev {
    display: grid;
    place-items: center;
    width: 12px;
    height: 12px;
    color: var(--ink-3);
    transition: transform 0.16s var(--ease);
  }
  .compare-box[open] > .compare-sum .chev {
    transform: rotate(90deg);
  }
  .compare-grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(190px, 1fr));
    gap: 10px;
    margin-top: 10px;
  }
  .card {
    padding: 11px 13px;
    border: 1px solid var(--line);
    border-radius: var(--radius-card);
    background: var(--bg);
  }
  .card-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    margin-bottom: 6px;
    font-size: 13px;
  }
  .pill {
    padding: 1px 7px;
    border: 1px solid var(--line);
    border-radius: var(--radius-pill);
    font-size: 12px;
    color: var(--ink-2);
    white-space: nowrap;
  }
  .card p,
  .meta,
  .note {
    margin: 0 0 6px;
    font-size: 13px;
    line-height: 1.45;
    color: var(--ink-2);
  }
  .note {
    font-size: 12px;
    color: var(--ink-3);
  }
  .err {
    margin: 0 0 8px;
    font-size: 12px;
    line-height: 1.45;
    color: var(--shu);
  }
  .row {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    margin-top: 8px;
  }
  .btn-action,
  .btn-secondary {
    padding: 5px 12px;
    min-height: 30px;
    border-radius: var(--radius-btn);
    font: inherit;
    font-size: 13px;
    cursor: pointer;
  }
  .btn-secondary {
    border: 1px solid var(--line);
    background: transparent;
    color: var(--ink-2);
  }
  .btn-secondary:hover:not(:disabled) {
    background: var(--bg-raise);
    color: var(--ink);
  }
  button:disabled {
    opacity: 0.45;
    cursor: not-allowed;
  }
  @media (prefers-reduced-motion: reduce) {
    .compare-sum .chev {
      transition: none;
    }
  }
</style>
