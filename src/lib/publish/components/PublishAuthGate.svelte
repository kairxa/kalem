<script lang="ts">
  import { tp } from '../i18n';
  import { publishStore } from '../store.svelte';

  const status = $derived(publishStore.status);
  const syncSignedIn = $derived(status?.sync_signed_in ?? false);
  const keychainOk = $derived(status?.keychain_ok ?? true);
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
    {/if}
    <button
      type="button"
      class={syncSignedIn ? 'btn-secondary' : 'btn-primary'}
      data-testid="publish-signin-browser"
      disabled={publishStore.signingIn || !keychainOk}
      onclick={() => void publishStore.signInBrowser()}
    >
      {publishStore.signingIn ? tp('publish.auth.signingIn') : tp('publish.auth.signInBrowser')}
    </button>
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
  .notice-body {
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
  .btn-primary,
  .btn-secondary {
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
  }
  .btn-primary {
    border: 1px solid color-mix(in srgb, var(--akari) 55%, transparent);
    background: color-mix(in srgb, var(--akari) 12%, transparent);
    color: var(--ink);
  }
  .btn-primary:hover:not(:disabled) {
    background: color-mix(in srgb, var(--akari) 20%, transparent);
    border-color: var(--akari);
  }
  .btn-secondary {
    border: 1px solid var(--line);
    background: transparent;
    color: var(--ink-2);
  }
  .btn-secondary:hover:not(:disabled) {
    background: var(--bg-hover);
    color: var(--ink);
  }
  button:disabled {
    opacity: 0.45;
    cursor: not-allowed;
  }
</style>
