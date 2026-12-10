<script lang="ts">
  import { onMount } from 'svelte';
  import { t } from '../../i18n';
  import { sync } from '../../ipc/sync';
  import { focusSyncHeading } from '../focus';
  import { ts } from '../i18n';
  import { keysHold, type KeysHoldAnswer } from '../keysHold.svelte';
  import { kitGateFocus } from '../kitGateFocus';
  import { createRecover, recoverReduce, type RecoverEvent } from '../flows/recover';
  import { stripLogin } from '../flows/shared';
  import NewPassword from './NewPassword.svelte';

  let { onback }: { onback: () => void } = $props();

  const uid = $props.id();
  let flow = $state(createRecover());
  let stepHead = $state<HTMLElement | null>(null);
  let lastStep = $state('');
  let newBox = $state<{ scoreNow: () => Promise<void> } | null>(null);
  let newValue = $state('');
  let newStrong = $state(false);
  let newScored = $state(false);

  function dispatch(event: RecoverEvent): void {
    const was = flow.done;
    flow = recoverReduce(flow, event);
    if (!was && flow.done) {
      focusSyncHeading();
      kitGateFocus.want();
    }
  }

  async function begin(): Promise<void> {
    if (flow.beginning) return;
    dispatch({ type: 'begin' });
    if (!flow.beginning) return;
    try {
      dispatch({ type: 'beginArrived', reply: await sync.syncRecoverBegin(stripLogin(flow.login), flow.key) });
    } catch (e) {
      dispatch({ type: 'beginFailed', error: e, hold: keysHold.stands });
    }
  }

  const onkeys: KeysHoldAnswer = (outcome, orphaned) => {
    dispatch({ type: 'keysClosed', outcome, orphaned });
  };

  async function finish(): Promise<void> {
    if (flow.finishing) return;
    if (!newScored && newValue.trim() !== '') await newBox?.scoreNow();
    const was = flow.finishing;
    dispatch({ type: 'finish', password: newValue, strong: newStrong, scored: newScored });
    if (was || !flow.finishing) return;
    try {
      const reply = await sync.syncRecoverFinish(flow.password);
      if (reply.kind === 'keys_not_saved') keysHold.raise('recover', onkeys);
      dispatch({ type: 'finishArrived', reply });
    } catch (e) {
      dispatch({ type: 'finishFailed', error: e, hold: keysHold.stands });
    }
  }

  function back(): void {
    if (flow.beginning || flow.finishing) return;
    if (flow.step !== 'password') {
      onback();
      return;
    }
    dispatch({ type: 'back' });
  }

  $effect(() => {
    if (flow.step !== lastStep) {
      lastStep = flow.step;
      stepHead?.focus();
    }
  });

  const busyAny = $derived(flow.beginning || flow.finishing);
  const announce = $derived(
    flow.beginning ? ts('sync.busy.checking') : flow.finishing ? ts('sync.busy.finishingRecovery') : '',
  );
  const blank = $derived(flow.login.trim() === '' || flow.key.trim() === '');

  onMount(() => {
    return () => keysHold.release(onkeys);
  });
</script>

{#if !flow.done}
  <div class="flow" data-testid="sync-recover">
    <button type="button" class="back" data-testid="sync-recover-back" aria-disabled={busyAny} onclick={back}>
      {t('plan.back')}
    </button>
    {#if flow.step === 'begin'}
      <h4 bind:this={stepHead} tabindex="-1" data-testid="sync-recover-heading">{ts('sync.signin.recover')}</h4>
      <form
        class="form"
        onsubmit={(e) => {
          e.preventDefault();
          void begin();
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
            data-testid="sync-recover-login"
            aria-invalid={flow.line !== null}
            readonly={busyAny}
            value={flow.login}
            oninput={(e) => dispatch({ type: 'login', value: e.currentTarget.value })}
          />
        </div>
        <div class="field">
          <label for="{uid}-key">{ts('sync.field.recoveryKey')}</label>
          <input
            id="{uid}-key"
            class="text"
            type="text"
            autocomplete="off"
            spellcheck="false"
            data-testid="sync-recover-key"
            aria-invalid={flow.line !== null}
            readonly={busyAny}
            value={flow.key}
            oninput={(e) => dispatch({ type: 'key', value: e.currentTarget.value })}
          />
        </div>
        {#if flow.beginning}
          <p class="note">{ts('sync.busy.checking')}</p>
        {/if}
        {#if flow.line}
          <p class="error" role="alert" data-testid="sync-recover-line">{ts(flow.line.key, flow.line.vars)}</p>
        {/if}
        <button type="submit" class="act" data-testid="sync-recover-continue" aria-disabled={busyAny || blank} aria-busy={busyAny}>
          {ts('sync.signup.continue')}
        </button>
      </form>
    {:else if flow.step === 'password'}
      <h4 bind:this={stepHead} tabindex="-1" data-testid="sync-recover-password-head">{ts('sync.field.newPassword')}</h4>
      <p class="note">{ts('sync.recover.signedOutNote')}</p>
      <NewPassword
        bind:this={newBox}
        login={stripLogin(flow.login)}
        testidPrefix="sync-recover-pass"
        fieldLabel="sync.field.newPassword"
        bind:value={newValue}
        bind:strong={newStrong}
        bind:scored={newScored}
      />
      {#if flow.finishing}
        <p class="note">{ts('sync.busy.finishingRecovery')}</p>
      {/if}
      {#if flow.line}
        <p class="error" role="alert" data-testid="sync-recover-line">{ts(flow.line.key, flow.line.vars)}</p>
      {/if}
      <button
        type="button"
        class="act"
        data-testid="sync-recover-continue"
        aria-disabled={flow.finishing || newValue.trim() === ''}
        aria-busy={flow.finishing}
        onclick={() => void finish()}
      >
        {ts('sync.signup.continue')}
      </button>
    {:else}
      <h4 bind:this={stepHead} tabindex="-1" data-testid="sync-recover-end">{ts('sync.signin.recover')}</h4>
      {#if flow.line}
        <p class="end" role="alert" data-testid="sync-recover-line">{ts(flow.line.key, flow.line.vars)}</p>
      {/if}
    {/if}
    <p class="visually-hidden" role="status" data-testid="sync-recover-announce">{announce}</p>
  </div>
{/if}

<style>
  .flow h4 {
    margin: 12px 0 8px;
    font-size: 14px;
    font-weight: 500;
    color: var(--ink);
  }
  .flow h4:focus {
    outline: none;
  }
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
  .text {
    width: 100%;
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
    margin: 10px 0 0;
    font-size: 12px;
    line-height: 1.5;
    color: var(--ink-2);
  }
  .error {
    margin: 10px 0 0;
    font-size: 12px;
    line-height: 1.4;
    color: var(--shu);
  }
  .end {
    margin: 10px 0 0;
    font-size: 13px;
    line-height: 1.5;
    color: var(--ink-2);
  }
  .act {
    margin-top: 10px;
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
</style>
