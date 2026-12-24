<script lang="ts">
  import { ui } from '../../stores/ui.svelte';
  import { publishCapabilities } from '../capabilities.svelte';
  import { tp } from '../i18n';
  import { publishStore } from '../store.svelte';

  const status = $derived(publishStore.status);
  const syncSignedIn = $derived(status?.sync_signed_in ?? false);
  const syncAvailable = $derived(publishCapabilities.syncEnabled);
  const keychainOk = $derived(status?.keychain_ok ?? true);

  function openSyncSettings() {
    ui.publishOpen = false;
    ui.openSettings?.('sync');
  }
</script>

<div class="auth-gate" data-testid="publish-auth-gate">
  <h3>{tp('publish.auth.heading')}</h3>
  <div class="notice" data-testid="publish-public-notice">
    <p class="notice-title">{tp('publish.auth.noticeTitle')}</p>
    <p class="notice-body">{tp('publish.auth.noticeBody')}</p>
  </div>

  {#if !keychainOk}
    <p class="err" data-testid="publish-keychain-error">{tp('publish.auth.keychainError')}</p>
  {/if}

  <div class="actions">
    {#if syncSignedIn}
      <button
        type="button"
        class="btn-primary"
        data-testid="publish-signin-sync"
        disabled={publishStore.signingIn || !keychainOk}
        onclick={() => void publishStore.signInSync()}
      >
        {publishStore.signingIn ? tp('publish.auth.signingIn') : tp('publish.auth.continueSync')}
      </button>
    {:else if syncAvailable}
      {#if keychainOk}
        <p class="sync-note" data-testid="publish-sync-required">{tp('publish.auth.syncRequired')}</p>
      {/if}
      <button
        type="button"
        class="btn-primary"
        data-testid="publish-open-sync-settings"
        onclick={openSyncSettings}
      >
        {tp('publish.auth.openSyncSettings')}
      </button>
    {:else}
      <p class="sync-note" data-testid="publish-sync-unavailable">{tp('publish.err.sync_unavailable')}</p>
    {/if}
  </div>
</div>

<style>
  .auth-gate {
    display: flex;
    flex-direction: column;
    gap: 12px;
    padding: 4px 0;
  }
  h3 {
    margin: 0;
    font-family: var(--serif);
    font-size: 16px;
    font-weight: 500;
    color: var(--ink);
  }
  .notice {
    padding: 10px 12px;
    border: 1px solid var(--line);
    border-radius: var(--radius-card);
    background: var(--bg-raise);
  }
  .notice-title {
    margin: 0 0 4px;
    font-size: 12.5px;
    font-weight: 600;
    color: var(--ink);
  }
  .notice-body,
  .sync-note {
    margin: 0;
    font-size: 12px;
    line-height: 1.45;
    color: var(--ink-2);
  }
  .err {
    margin: 0;
    font-size: 12px;
    color: var(--shu);
  }
  .actions {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .btn-primary {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    padding: 6px 13px;
    min-height: 32px;
    border-radius: var(--radius-btn);
    font: inherit;
    font-size: 12.5px;
    font-weight: 500;
    cursor: pointer;
    border: 1px solid color-mix(in srgb, var(--akari) 55%, transparent);
    background: color-mix(in srgb, var(--akari) 12%, transparent);
    color: var(--ink);
  }
  .btn-primary:hover:not(:disabled) {
    background: color-mix(in srgb, var(--akari) 20%, transparent);
    border-color: var(--akari);
  }
  button:disabled {
    opacity: 0.45;
    cursor: not-allowed;
  }
</style>
