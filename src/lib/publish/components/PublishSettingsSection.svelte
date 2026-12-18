<script lang="ts">
  import { onMount } from 'svelte';
  import { ui } from '../../stores/ui.svelte';
  import { formatPublishBytes, publishErrorText, tp } from '../i18n';
  import { publishStore } from '../store.svelte';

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
    void publishStore.refreshStatus();
  });

  function openPublishSheet() {
    ui.settingsOpen = false;
    publishStore.openSheet();
  }
</script>

<section class="pub-settings" data-testid="settings-publish" aria-labelledby="publish-settings-heading">
  <h3 id="publish-settings-heading" tabindex="-1">{tp('publish.settings.heading')}</h3>

  <div class="compare-grid" data-testid="publish-sync-comparison">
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
        <span class="pill accent">{tp('publish.settings.publishCardBadge')}</span>
      </div>
      <p>{tp('publish.settings.publishCardBody')}</p>
    </div>
  </div>

  <div class="block">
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
      <div class="row">
        {#if status?.sync_signed_in}
          <button
            type="button"
            class="btn-primary"
            disabled={publishStore.signingIn || status?.keychain_ok === false}
            onclick={() => void publishStore.signInSync()}
          >
            {tp('publish.auth.continueSync')}
          </button>
        {/if}
        <button
          type="button"
          class="btn-secondary"
          disabled={publishStore.signingIn || status?.keychain_ok === false}
          onclick={() => void publishStore.signInBrowser()}
        >
          {tp('publish.auth.signInBrowser')}
        </button>
      </div>
    {/if}
  </div>

  <div class="block">
    <h4>{tp('publish.settings.studioSectionTitle')}</h4>
    <p class="note">{tp('publish.settings.studioSectionBody')}</p>
    <div class="row">
      <button
        type="button"
        class="btn-primary"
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
</section>

<style>
  .pub-settings {
    display: flex;
    flex-direction: column;
    gap: 16px;
  }
  h3 {
    margin: 0;
    font-family: var(--serif);
    font-size: 18px;
    font-weight: 400;
  }
  h4 {
    margin: 0 0 6px;
    font-size: 13px;
    font-weight: 600;
    color: var(--ink);
  }
  .compare-grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(210px, 1fr));
    gap: 10px;
  }
  .card {
    padding: 11px 13px;
    border: 1px solid var(--line);
    border-radius: var(--radius-card);
    background: var(--bg-raise);
  }
  .card-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    margin-bottom: 6px;
    font-size: 12.5px;
  }
  .pill {
    padding: 1px 7px;
    border: 1px solid var(--line);
    border-radius: var(--radius-pill);
    font-size: 10.5px;
    color: var(--ink-3);
    white-space: nowrap;
  }
  .pill.accent {
    border-color: color-mix(in srgb, var(--akari) 55%, transparent);
    color: var(--ink);
  }
  .card p,
  .meta,
  .note {
    margin: 0 0 6px;
    font-size: 12.5px;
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
  .block {
    padding-top: 10px;
    border-top: 1px solid var(--line-soft);
  }
  .row {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    margin-top: 8px;
  }
  .btn-primary,
  .btn-secondary {
    padding: 5px 12px;
    min-height: 30px;
    border-radius: var(--radius-btn);
    font: inherit;
    font-size: 12.5px;
    cursor: pointer;
  }
  .btn-primary {
    border: 1px solid color-mix(in srgb, var(--akari) 55%, transparent);
    background: color-mix(in srgb, var(--akari) 12%, transparent);
    color: var(--ink);
    font-weight: 500;
  }
  .btn-secondary {
    border: 1px solid var(--line);
    background: transparent;
    color: var(--ink-2);
  }
  button:disabled {
    opacity: 0.45;
    cursor: not-allowed;
  }
</style>
