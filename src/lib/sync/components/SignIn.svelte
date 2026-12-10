<script lang="ts">
  import { assertNever } from '../assertNever';
  import { onMount } from 'svelte';
  import { t } from '../../i18n';
  import { formatIsoDate } from '../../i18n/dates';
  import { sync } from '../../ipc/sync';
  import type { SyncLimitDevice } from '../../ipc/types/SyncLimitDevice';
  import { PLATFORM_KEYS } from '../account';
  import { focusSyncHeading } from '../focus';
  import { ts, type SyncMessageKey } from '../i18n';
  import { keysHold, type KeysHoldAnswer } from '../keysHold.svelte';
  import { rejectionKey, stripLogin } from '../flows/shared';
  import DeviceLimitSheet from './sheets/DeviceLimitSheet.svelte';

  let {
    showBack,
    onback,
    onrecover,
  }: {
    showBack: boolean;
    onback: () => void;
    onrecover?: () => void;
  } = $props();

  const uid = $props.id();
  let login = $state('');
  let password = $state('');
  let show = $state(false);
  let busy = $state(false);
  let line = $state<SyncMessageKey | null>(null);
  let limit = $state<SyncLimitDevice[] | null>(null);
  let done = $state(false);
  let submitButton = $state<HTMLButtonElement | null>(null);

  const blank = $derived(login.trim() === '' || password === '');

  function adopt(): void {
    done = true;
    focusSyncHeading();
  }

  async function submit(): Promise<void> {
    if (busy || blank) return;
    busy = true;
    line = null;
    try {
      const reply = await sync.syncSignin(stripLogin(login), password);
      switch (reply.kind) {
        case 'signed_in':
          adopt();
          break;
        case 'bad_credentials':
          line = 'sync.flow.badLoginPassword';
          break;
        case 'device_limit':
          limit = reply.devices;
          break;
        case 'kdf_refused':
          line = 'sync.flow.kdfRefused';
          break;
        case 'kit_pending':
          line = 'sync.flow.kitPendingAdopt';
          break;
        case 'keys_not_saved':
          keysHold.raise('signin', keysClosed, submitButton);
          break;
        case 'keys_unavailable':
          line = 'sync.keys.unavailable';
          break;
        case 'invalid':
          line = 'sync.generic.unreachable';
          break;
        default: return assertNever(reply);
      }
    } catch (e) {
      line = rejectionKey(e, keysHold.stands);
    } finally {
      busy = false;
    }
  }

  const keysClosed: KeysHoldAnswer = (outcome, orphaned) => {
    if (outcome === 'retried') adopt();
    else if (outcome === 'invalid') line = orphaned ? 'sync.keys.discardOrphaned' : 'sync.keysRetry.invalid';
    else line = orphaned ? 'sync.keys.discardOrphaned' : 'sync.keys.discarded';
  };

  function limitDone(outcome: 'signedIn' | 'expired' | 'keys'): void {
    limit = null;
    if (outcome === 'signedIn') adopt();
    else if (outcome === 'keys') keysHold.raise('signin', keysClosed, submitButton);
    else line = 'sync.signin.limitExpired';
  }

  onMount(() => {
    document.getElementById(`${uid}-login`)?.focus();
    return () => keysHold.release(keysClosed);
  });

  function detail(row: SyncLimitDevice): string {
    return ts('sync.devices.detail', {
      platform: ts(PLATFORM_KEYS[row.platform]),
      added: formatIsoDate(row.added_day) ?? row.added_day,
      seen: formatIsoDate(row.seen_day) ?? row.seen_day,
    });
  }
</script>

{#if !done}
  <div class="flow" data-testid="sync-signin">
    {#if showBack}
      <button
        type="button"
        class="back"
        data-testid="sync-signin-back"
        aria-disabled={busy}
        onclick={() => {
          if (!busy) onback();
        }}
      >
        {t('plan.back')}
      </button>
    {/if}
    <form
      class="form"
      onsubmit={(e) => {
        e.preventDefault();
        void submit();
      }}
    >
      <div class="field">
        <label for="{uid}-login">{ts('sync.field.login')}</label>
        <input
          id="{uid}-login"
          class="text"
          type="text"
          autocomplete="username"
          spellcheck="false"
          placeholder={ts('sync.signin.loginHint')}
          data-testid="sync-signin-login"
          aria-invalid={line !== null}
          readonly={busy}
          bind:value={login}
        />
      </div>
      <div class="field">
        <label for="{uid}-password" id="{uid}-password-label">{ts('sync.field.password')}</label>
        <div class="row">
          <input
            id="{uid}-password"
            class="text"
            type={show ? 'text' : 'password'}
            autocomplete="current-password"
            spellcheck="false"
            data-testid="sync-signin-password"
            aria-invalid={line !== null}
            readonly={busy}
            bind:value={password}
          />
          <button
            type="button"
            class="link"
            data-testid="sync-signin-show"
            aria-controls="{uid}-password"
            aria-describedby="{uid}-password-label"
            onclick={() => (show = !show)}
          >
            {show ? ts('sync.signup.hide') : ts('sync.signup.show')}
          </button>
        </div>
      </div>
      {#if busy}
        <p class="note">{ts('sync.busy.signingIn')}</p>
      {/if}
      {#if line}
        <p class="error" role="alert" data-testid="sync-signin-line">{ts(line)}</p>
      {/if}
      <p class="visually-hidden" role="status" data-testid="sync-signin-announce">{busy ? ts('sync.busy.signingIn') : ''}</p>
      <div class="actions">
        <button type="submit" class="act" data-testid="sync-signin-submit" bind:this={submitButton} aria-disabled={busy || blank} aria-busy={busy}>
          {ts('sync.signedOut.signin')}
        </button>
        {#if onrecover}
          <button
            type="button"
            class="link"
            data-testid="sync-signin-recover"
            aria-disabled={busy}
            onclick={() => {
              if (!busy) onrecover();
            }}
          >
            {ts('sync.signin.recover')}
          </button>
        {/if}
      </div>
    </form>
  </div>
{/if}
{#if limit}
  <DeviceLimitSheet
    devices={limit}
    {detail}
    opener={submitButton}
    onclose={() => (limit = null)}
    onrefresh={(devices) => (limit = devices)}
    ondone={limitDone}
  />
{/if}

<style>
  .back {
    padding: 3px 0;
    font-size: 13px;
    color: var(--ink-2);
  }
  .back:hover:not([aria-disabled='true']) {
    color: var(--ink);
  }
  .back[aria-disabled='true'] {
    color: var(--ink-3);
    cursor: default;
  }
  .form {
    margin-top: 8px;
  }
  .field {
    display: flex;
    flex-direction: column;
    margin: 0 0 10px;
  }
  .field label {
    padding: 0;
    margin-bottom: 6px;
    font-size: 13px;
    color: var(--ink-2);
  }
  .row {
    display: flex;
    align-items: center;
    gap: 10px;
  }
  .text {
    flex: 1;
    min-width: 0;
    padding: 5px 8px;
    background: var(--bg);
    border: 1px solid var(--line);
    border-radius: 4px;
    color: var(--ink);
    font-size: 13px;
  }
  .text::placeholder {
    color: var(--ink-3);
  }
  .text:focus-visible {
    outline: none;
    border-color: color-mix(in oklch, var(--akari) 60%, transparent);
  }
  .text[aria-invalid='true'] {
    border-color: var(--shu);
  }
  .note {
    margin: 6px 0 0;
    font-size: 12px;
    color: var(--ink-2);
  }
  .error {
    margin: 6px 0 0;
    font-size: 12px;
    line-height: 1.4;
    color: var(--shu);
  }
  .actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px 14px;
    margin-top: 10px;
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
</style>
