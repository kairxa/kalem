<script lang="ts">
  import { onMount, tick } from 'svelte';
  import { isImeKey } from '../../editor/ime';
  import { t } from '../../i18n';
  import { localeState } from '../../i18n/locale.svelte';
  import { sync } from '../../ipc/sync';
  import type { SyncLoginKind } from '../../ipc/types/SyncLoginKind';
  import { later } from '../../timers';
  import { focusSyncHeading } from '../focus';
  import { ts } from '../i18n';
  import { keysHold, type KeysHoldAnswer } from '../keysHold.svelte';
  import { kitGateFocus } from '../kitGateFocus';
  import { createSignup, signupReduce, type SignupEvent } from '../flows/signup';
  import { displayNumber, mintNumber } from '../flows/shared';
  import CopyValue from './CopyValue.svelte';
  import NewPassword from './NewPassword.svelte';

  const CHALLENGE_POLL_MS = 2000;

  let { onback }: { onback: () => void } = $props();

  const uid = $props.id();
  let flow = $state(createSignup(displayNumber(mintNumber())));
  let stepHead = $state<HTMLElement | null>(null);
  let numberKindInput = $state<HTMLInputElement | null>(null);
  let lastStep = $state('');
  let newBox = $state<{ scoreNow: () => Promise<void> } | null>(null);
  let newValue = $state('');
  let newStrong = $state(false);
  let newScored = $state(false);
  let legalOpenFailed = $state(false);
  let legalOpenRequest = 0;
  const legalParts = $derived(ts('sync.signup.legalBody').split(/(\{terms\}|\{privacy\})/));
  const legalBase = $derived(localeState.current === 'id' ? 'https://kalem.ink/id' : 'https://kalem.ink');
  let cancelPoll: (() => void) | null = null;
  let pollArmed = false;
  let destroyed = false;

  function dispatch(event: SignupEvent): void {
    const was = flow.done;
    flow = signupReduce(flow, event);
    if (!was && flow.done) {
      focusSyncHeading();
      kitGateFocus.want();
    }
    syncPollTimer();
  }

  function syncPollTimer(): void {
    if (destroyed) return;
    if (flow.polling && !pollArmed) {
      pollArmed = true;
      cancelPoll = later('sync.challengePoll', CHALLENGE_POLL_MS, () => {
        cancelPoll = null;
        pollArmed = false;
        if (!destroyed) void doPoll();
      });
    } else if (!flow.polling && pollArmed) {
      cancelPoll?.();
      cancelPoll = null;
      pollArmed = false;
    }
  }

  async function doPoll(): Promise<void> {
    try {
      const poll = await sync.syncChallengePoll();
      if (destroyed) return;
      const was = flow.finishing;
      dispatch({ type: 'pollArrived', poll });
      if (poll.kind === 'passed' && !was && flow.finishing) void finish();
    } catch (e) {
      if (destroyed) return;
      dispatch({ type: 'pollFailed', error: e, hold: keysHold.stands });
    }
  }

  async function loadNotices(): Promise<void> {
    try {
      const answer = await sync.syncNotices();
      dispatch({ type: 'noticesArrived', notices: answer.notices });
    } catch {
      dispatch({ type: 'noticesFailed' });
    }
  }

  async function openLegal(event: MouseEvent, document: 'terms' | 'privacy'): Promise<void> {
    event.preventDefault();
    const request = ++legalOpenRequest;
    legalOpenFailed = false;
    const answer = await sync.syncLegalOpen(document, localeState.current === 'id').catch(() => null);
    if (request === legalOpenRequest) legalOpenFailed = answer?.kind !== 'opened';
  }

  function loginFor(kind: SyncLoginKind): { kind: SyncLoginKind; value: string } {
    return kind === 'number' ? { kind, value: flow.number.replace(/ /g, '') } : { kind, value: flow.username.trim() };
  }

  const scoreLogin = $derived(flow.loginKind === 'number' ? flow.number.replace(/ /g, '') : flow.username.trim());

  let challenging = false;

  async function toChallenge(): Promise<void> {
    if (challenging) return;
    challenging = true;
    try {
      if (!newScored && newValue.trim() !== '') await newBox?.scoreNow();
      dispatch({ type: 'challengePassword', password: newValue, strong: newStrong, scored: newScored });
    } finally {
      challenging = false;
    }
  }

  async function toBrowser(): Promise<void> {
    if (flow.openingBusy || flow.finishing) return;
    dispatch({ type: 'toBrowser' });
    if (!flow.openingBusy) return;
    if (flow.challenge !== 'kept') {
      try {
        await sync.syncSignupStart();
      } catch (e) {
        dispatch({ type: 'startFailed', error: e, hold: keysHold.stands });
        return;
      }
      dispatch({ type: 'startArrived' });
      if (!flow.openingBusy) return;
    }
    try {
      dispatch({ type: 'openArrived', open: await sync.syncChallengeOpen() });
    } catch (e) {
      dispatch({ type: 'openFailed', error: e, hold: keysHold.stands });
    }
  }

  async function openAgain(): Promise<void> {
    if (flow.openingBusy || flow.finishing) return;
    dispatch({ type: 'openAgain' });
    if (!flow.openingBusy) return;
    try {
      dispatch({ type: 'openArrived', open: await sync.syncChallengeOpen() });
    } catch (e) {
      dispatch({ type: 'openFailed', error: e, hold: keysHold.stands });
    }
  }

  const onkeys: KeysHoldAnswer = (outcome, orphaned) => {
    dispatch({ type: 'keysClosed', outcome, orphaned });
  };

  async function finish(): Promise<void> {
    try {
      const reply = await sync.syncSignupFinish(loginFor(flow.loginKind), flow.password);
      if (reply.kind === 'keys_not_saved') keysHold.raise('signup', onkeys);
      dispatch({ type: 'finishArrived', reply, freshNumber: displayNumber(mintNumber()) });
    } catch (e) {
      dispatch({ type: 'finishFailed', error: e, hold: keysHold.stands });
    }
  }

  function back(): void {
    if (flow.step === 'legal') {
      if (flow.noticesBusy) return;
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

  const busyAny = $derived(flow.noticesBusy || flow.openingBusy || flow.polling || flow.finishing);
  const announce = $derived(
    flow.finishing
      ? ts('sync.busy.creatingAccount')
      : flow.openingBusy
        ? ts('sync.busy.opening')
        : flow.announced
          ? ts(flow.announced)
          : '',
  );

  function pollOnResume(): void {
    if (destroyed || !flow.polling || !pollArmed) return;
    if (document.hidden) return;
    cancelPoll?.();
    cancelPoll = null;
    pollArmed = false;
    void doPoll();
  }

  onMount(() => {
    void loadNotices();
    document.addEventListener('visibilitychange', pollOnResume);
    window.addEventListener('focus', pollOnResume);
    return () => {
      destroyed = true;
      document.removeEventListener('visibilitychange', pollOnResume);
      window.removeEventListener('focus', pollOnResume);
      cancelPoll?.();
      cancelPoll = null;
      pollArmed = false;
      keysHold.release(onkeys);
    };
  });
</script>

{#if !flow.done}
  <div class="flow" data-testid="sync-signup">
    <button type="button" class="back" data-testid="sync-signup-back" aria-disabled={busyAny} onclick={back}>
      {t('plan.back')}
    </button>
    {#if flow.step === 'legal'}
      <h4 bind:this={stepHead} tabindex="-1" data-testid="sync-signup-legal">{ts('sync.signup.legalHeading')}</h4>
      <p class="note" data-testid="sync-signup-legal-body">{#each legalParts as part}{#if part === '{terms}'}<a
        href="{legalBase}/terms" onclick={(event) => void openLegal(event, 'terms')}>{ts('sync.signup.legalTerms')}</a>{:else if part === '{privacy}'}<a
        href="{legalBase}/privacy" onclick={(event) => void openLegal(event, 'privacy')}>{ts('sync.signup.legalPrivacy')}</a>{:else}{part}{/if}{/each}</p>
      <p class="note age" data-testid="sync-signup-age">{ts('sync.signup.legalAge')}</p>
      {#if flow.notices === null && !flow.line}
        <p class="note">{ts('sync.generic.loading')}</p>
      {:else}
        <ul class="notices">
          {#each flow.notices ?? [] as notice (notice.id)}
            <li>
              <p class="title">{localeState.current === 'id' ? notice.title_id : notice.title_en}</p>
              <p class="body">{localeState.current === 'id' ? notice.body_id : notice.body_en}</p>
            </li>
          {/each}
        </ul>
      {/if}
      {#if legalOpenFailed}
        <p class="error" role="alert">{ts('sync.openers.refused')}</p>
      {/if}
      {#if flow.line}
        <p class="error" role="alert" data-testid="sync-signup-line">{ts(flow.line.key, flow.line.vars)}</p>
        <button
          type="button"
          class="retry"
          data-testid="sync-signup-retry"
          onclick={() => {
            dispatch({ type: 'retryNotices' });
            void loadNotices();
          }}
        >
          {t('clip.retry')}
        </button>
      {:else}
        <button
          type="button"
          class="act"
          data-testid="sync-signup-continue"
          aria-disabled={flow.notices === null}
          onclick={() => dispatch({ type: 'continueLegal' })}
        >
          {ts('sync.signup.continue')}
        </button>
      {/if}
    {:else if flow.step === 'login'}
      <h4 bind:this={stepHead} tabindex="-1" data-testid="sync-signup-login">{ts('sync.signup.loginHeading')}</h4>
      <div class="kinds" role="radiogroup" aria-labelledby="{uid}-login">
        <span class="visually-hidden" id="{uid}-login">{ts('sync.signup.loginHeading')}</span>
        <label class="choice">
          <input
            type="radio"
            name="{uid}-kind"
            value="username"
            checked={flow.loginKind === 'username'}
            data-testid="sync-signup-username-kind"
            onchange={() => dispatch({ type: 'chooseKind', kind: 'username' })}
          />
          {ts('sync.signup.loginUsername')}
        </label>
        <label class="choice">
          <input
            bind:this={numberKindInput}
            type="radio"
            name="{uid}-kind"
            value="number"
            checked={flow.loginKind === 'number'}
            data-testid="sync-signup-number-kind"
            onchange={() => dispatch({ type: 'chooseKind', kind: 'number' })}
          />
          {ts('sync.signup.loginNumber')}
        </label>
      </div>
      {#if flow.loginKind === 'username'}
        <div class="field">
          <label for="{uid}-username">{ts('sync.field.username')}</label>
          <input
            id="{uid}-username"
            class="text"
            type="text"
            autocomplete="username"
            spellcheck="false"
            data-testid="sync-signup-username"
            aria-invalid={flow.line !== null}
            value={flow.username}
            oninput={(e) => dispatch({ type: 'username', value: e.currentTarget.value })}
            onkeydown={(e) => {
              if (e.key !== 'Enter' || isImeKey(e)) return;
              e.preventDefault();
              dispatch({ type: 'toPassword' });
            }}
          />
        </div>
        <p class="note" data-testid="sync-signup-username-hint">
          {ts('sync.signup.usernameHint')}
          <button
            type="button"
            class="link inline-link"
            data-testid="sync-signup-use-number"
            onclick={() => {
              dispatch({ type: 'chooseKind', kind: 'number' });
              void tick().then(() => numberKindInput?.focus());
            }}
          >
            {ts('sync.signup.useNumber')}
          </button>
        </p>
      {:else}
        <p class="note">{ts('sync.signup.numberNote')}</p>
        <p class="number-label">{ts('sync.signup.yourNumber')}</p>
        <div class="actions">
          <p class="number" data-testid="sync-signup-number">{flow.number}</p>
          <CopyValue value={flow.number} />
          <button
            type="button"
            class="link"
            data-testid="sync-signup-new-number"
            onclick={() => dispatch({ type: 'newNumber', value: displayNumber(mintNumber()) })}
          >
            {ts('sync.signup.newNumber')}
          </button>
        </div>
        <p class="note">{ts('sync.signup.numberMade')}</p>
      {/if}
      {#if flow.line}
        <p class="error" role="alert" data-testid="sync-signup-line">{ts(flow.line.key, flow.line.vars)}</p>
      {/if}
      <button
        type="button"
        class="act"
        data-testid="sync-signup-continue"
        aria-disabled={flow.loginKind === 'username' && flow.username.trim() === ''}
        onclick={() => dispatch({ type: 'toPassword' })}
      >
        {ts('sync.signup.continue')}
      </button>
    {:else if flow.step === 'password'}
      <h4 bind:this={stepHead} tabindex="-1" data-testid="sync-signup-password-head">{ts('sync.field.password')}</h4>
      <NewPassword
        bind:this={newBox}
        login={scoreLogin}
        testidPrefix="sync-signup-pass"
        hideLabel
        copyable
        bind:value={newValue}
        bind:strong={newStrong}
        bind:scored={newScored}
      />
      {#if flow.line}
        <p class="error" role="alert" data-testid="sync-signup-line">{ts(flow.line.key, flow.line.vars)}</p>
      {/if}
      <button
        type="button"
        class="act"
        data-testid="sync-signup-continue"
        aria-disabled={newValue.trim() === ''}
        onclick={() => void toChallenge()}
      >
        {ts('sync.signup.continue')}
      </button>
    {:else}
      <h4 bind:this={stepHead} tabindex="-1" data-testid="sync-signup-challenge-head">{ts('sync.signup.browserHeading')}</h4>
      <p class="note" data-testid="sync-signup-browser-body">{ts('sync.signup.browserBody')}</p>
      {#if flow.challenge === 'waiting'}
        <p class="note" data-testid="sync-signup-waiting">{ts('sync.signup.waiting')}</p>
        <div class="actions">
          <button
            type="button"
            class="link"
            data-testid="sync-signup-open-again"
            aria-disabled={flow.finishing || flow.openingBusy}
            onclick={() => void openAgain()}
          >
            {ts('sync.signup.openAgain')}
          </button>
          <button
            type="button"
            class="link"
            data-testid="sync-signup-cancel"
            aria-disabled={flow.finishing}
            onclick={() => dispatch({ type: 'cancelChallenge' })}
          >
            {t('confirm.cancel')}
          </button>
        </div>
      {:else}
        <button
          type="button"
          class="act"
          data-testid="sync-signup-continue"
          aria-disabled={flow.openingBusy || flow.finishing}
          aria-busy={flow.openingBusy || flow.finishing}
          onclick={() => void toBrowser()}
        >
          {ts('sync.signup.toBrowser')}
        </button>
      {/if}
      {#if flow.openingBusy}
        <p class="note">{ts('sync.busy.opening')}</p>
      {/if}
      {#if flow.finishing}
        <p class="note">{ts('sync.busy.creatingAccount')}</p>
      {/if}
      {#if flow.line}
        <p class="error" role="alert" data-testid="sync-signup-line">{ts(flow.line.key, flow.line.vars)}</p>
      {/if}
    {/if}
    <p class="visually-hidden" role="status" data-testid="sync-signup-announce">{announce}</p>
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
  .notices {
    margin: 0 0 8px;
    padding: 0;
    list-style: none;
  }
  .notices li {
    margin: 0 0 10px;
  }
  .notices .title {
    margin: 0 0 2px;
    font-size: 13px;
    font-weight: 500;
    color: var(--ink);
  }
  .notices .body {
    margin: 0;
    font-size: 13px;
    line-height: 1.5;
    color: var(--ink-2);
  }
  .kinds {
    display: flex;
    flex-direction: column;
    gap: 2px;
    margin: 0 0 8px;
  }
  .choice {
    display: flex;
    align-items: center;
    gap: 9px;
    padding: 2px 0;
    font-size: 13px;
    color: var(--ink);
    cursor: pointer;
  }
  .choice input {
    margin: 0;
    width: 14px;
    height: 14px;
    accent-color: var(--akari);
    cursor: inherit;
  }
  .field {
    display: flex;
    flex-direction: column;
    margin: 8px 0 0;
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
  .text:focus-visible {
    outline: none;
    border-color: color-mix(in oklch, var(--akari) 60%, transparent);
  }
  .text[aria-invalid='true'] {
    border-color: var(--shu);
  }
  .number-label {
    margin: 10px 0 2px;
    font-size: 13px;
    color: var(--ink-2);
  }
  .number {
    margin: 0;
    font-size: 15px;
    letter-spacing: 0.02em;
    color: var(--ink);
  }
  .note {
    margin: 10px 0 0;
    font-size: 12px;
    line-height: 1.5;
    color: var(--ink-2);
  }
  .note a {
    color: var(--akari);
    text-decoration: underline;
    text-underline-offset: 3px;
  }
  .age {
    margin: 6px 0 10px;
  }
  .error {
    margin: 10px 0 0;
    font-size: 12px;
    line-height: 1.4;
    color: var(--shu);
  }
  .actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px 14px;
    margin-top: 6px;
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
  .inline-link {
    padding: 0;
    margin-left: 4px;
    font-size: inherit;
  }
  .retry {
    flex: none;
    margin: 10px 0 8px;
    padding: 3px 10px;
    border: 1px solid var(--line);
    border-radius: var(--radius-btn);
    font-size: 12px;
    color: var(--ink-2);
  }
  .retry:hover {
    color: var(--ink);
    border-color: var(--ink-3);
  }
</style>
