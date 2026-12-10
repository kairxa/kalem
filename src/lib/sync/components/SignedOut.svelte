<script lang="ts">
  import { tick } from 'svelte';
  import { os } from '../../platform';
  import { ts } from '../i18n';
  import { syncStatus } from '../status.svelte';
  import Recover from './Recover.svelte';
  import SignIn from './SignIn.svelte';
  import SignUp from './SignUp.svelte';

  const keychainOk = $derived(syncStatus.snapshot?.keychain_ok ?? true);

  let flow = $state<'buttons' | 'signup' | 'signin' | 'recover'>('buttons');

  function backToButtons(opened: 'signup' | 'signin' | 'recover'): void {
    flow = 'buttons';
    const testid = opened === 'signup' ? 'sync-signup-open' : opened === 'signin' ? 'sync-signin-open' : 'sync-recover-open';
    void tick().then(() => document.querySelector<HTMLElement>(`[data-testid="${testid}"]`)?.focus());
  }
</script>

<div class="group blurb" data-testid="sync-signedout">
  {#if flow === 'buttons'}
    <p>{ts('sync.signedOut.line1')}</p>
    <p>{ts('sync.signedOut.line2')}</p>
  {/if}
  {#if !keychainOk}
    <p class="blocked" data-testid="sync-blocked-line">{ts('sync.signedOut.keychainBlocked')}</p>
    {#if os === 'linux'}
      <p data-testid="sync-keychain-linux">{ts('sync.signedOut.keychainLinux')}</p>
    {/if}
  {:else if flow === 'buttons'}
    <div class="actions">
      <button type="button" class="act" data-testid="sync-signup-open" onclick={() => (flow = 'signup')}>
        {ts('sync.signedOut.signup')}
      </button>
      <button type="button" class="quiet" data-testid="sync-signin-open" onclick={() => (flow = 'signin')}>
        {ts('sync.signedOut.signin')}
      </button>
      <button type="button" class="link" data-testid="sync-recover-open" onclick={() => (flow = 'recover')}>
        {ts('sync.signedOut.recover')}
      </button>
    </div>
  {:else if flow === 'signup'}
    <SignUp onback={() => backToButtons('signup')} />
  {:else if flow === 'signin'}
    <SignIn showBack={true} onback={() => backToButtons('signin')} onrecover={() => (flow = 'recover')} />
  {:else}
    <Recover onback={() => backToButtons('recover')} />
  {/if}
</div>

<style>
  .group {
    padding: 4px 0 6px;
  }
  .blurb p {
    margin: 0 0 8px;
    font-size: 13px;
    line-height: 1.5;
    color: var(--ink-2);
  }
  .blocked {
    color: var(--shu);
  }
  .actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px 12px;
    margin: 12px 0 8px;
  }
  .act {
    padding: 4px 12px;
    border: 1px solid color-mix(in oklch, var(--akari) 45%, transparent);
    border-radius: var(--radius-btn);
    font-size: 13px;
    color: var(--akari);
  }
  .act:hover {
    background: var(--bg-raise);
  }
  .quiet {
    padding: 4px 12px;
    border: 1px solid var(--line);
    border-radius: var(--radius-btn);
    font-size: 13px;
    color: var(--ink-2);
  }
  .quiet:hover {
    color: var(--ink);
    border-color: var(--ink-3);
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
</style>
