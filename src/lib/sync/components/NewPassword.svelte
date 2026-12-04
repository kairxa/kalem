<script lang="ts">
  import { onMount, tick } from 'svelte';
  import { sync } from '../../ipc/sync';
  import { later } from '../../timers';
  import { ts, type SyncMessageKey } from '../i18n';
  import { meterKey } from '../flows/shared';
  import CopyValue from './CopyValue.svelte';

  const STRENGTH_DEBOUNCE_MS = 250;

  let {
    login,
    testidPrefix,
    fieldLabel = 'sync.field.password',
    hideLabel = false,
    copyable = false,
    value = $bindable(''),
    strong = $bindable(false),
    scored = $bindable(false),
  }: {
    login: string;
    testidPrefix: string;
    fieldLabel?: SyncMessageKey;
    hideLabel?: boolean;
    copyable?: boolean;
    value: string;
    strong: boolean;
    scored: boolean;
  } = $props();

  const uid = $props.id();
  let mode = $state<'words' | 'own'>('words');
  let words = $state<string[] | null>(null);
  let wordsBusy = $state(false);
  let own = $state('');
  let show = $state(false);
  let meter = $state<{ score: number; strong: boolean; scored: string } | null>(null);
  let seq = 0;
  let cancelScore: (() => void) | null = null;

  const text = $derived(mode === 'words' ? (words?.join(' ') ?? '') : own);
  const word = $derived(meter ? ts(meterKey(meter.score)) : '');

  $effect(() => {
    value = text;
    const fresh = meter !== null && meter.scored === text;
    strong = meter !== null && meter.scored === text && meter.strong;
    scored = fresh;
  });

  function stopScore(): void {
    cancelScore?.();
    cancelScore = null;
  }

  async function score(scored: string, mine: number): Promise<void> {
    if (scored.trim() === '') {
      if (mine === seq) meter = null;
      return;
    }
    try {
      const verdict = await sync.syncStrength(login, scored);
      if (mine === seq) meter = { score: verdict.score, strong: verdict.strong, scored };
    } catch {
      try {
        const verdict = await sync.syncStrength(login, scored);
        if (mine === seq) meter = { score: verdict.score, strong: verdict.strong, scored };
      } catch {
        if (mine === seq) meter = null;
      }
    }
  }

  function rearm(): void {
    stopScore();
    const mine = ++seq;
    const scored = text;
    cancelScore = later('sync.strength', STRENGTH_DEBOUNCE_MS, () => {
      cancelScore = null;
      void score(scored, mine);
    });
  }

  export function scoreNow(): Promise<void> {
    stopScore();
    const mine = ++seq;
    return score(text, mine);
  }

  async function loadWords(): Promise<void> {
    if (wordsBusy) return;
    wordsBusy = true;
    try {
      const offer = await sync.syncPassphrase();
      words = [...offer.words];
      rearm();
    } catch {
      mode = 'own';
      void tick().then(() => document.getElementById(`${uid}-own`)?.focus());
    } finally {
      wordsBusy = false;
    }
  }

  function useOwn(): void {
    mode = 'own';
    rearm();
    void tick().then(() => document.getElementById(`${uid}-own`)?.focus());
  }

  function useWords(): void {
    mode = 'words';
    if (!words) void loadWords();
    else rearm();
  }

  onMount(() => {
    void loadWords();
    return () => stopScore();
  });
</script>

<div class="newpass">
  {#if mode === 'words'}
    <p class="words-label" class:visually-hidden={hideLabel} id="{uid}-words-label" data-testid="{testidPrefix}-words-label">{ts(fieldLabel)}</p>
    <div class="row">
      <p class="words" aria-labelledby="{uid}-words-label" data-testid="{testidPrefix}-words">{text}</p>
      {#if copyable}<CopyValue value={text} />{/if}
    </div>
    <div class="actions">
      <button
        type="button"
        class="link"
        data-testid="{testidPrefix}-new-words"
        aria-disabled={wordsBusy}
        onclick={() => void loadWords()}
      >
        {ts('sync.signup.newWords')}
      </button>
      <button type="button" class="link" data-testid="{testidPrefix}-write-own" onclick={useOwn}>
        {ts('sync.signup.writeOwn')}
      </button>
    </div>
  {:else}
    <div class="field">
      <label class:visually-hidden={hideLabel} for="{uid}-own" id="{uid}-own-label">{ts(fieldLabel)}</label>
      <div class="row">
        <input
          id="{uid}-own"
          class="text"
          type={show ? 'text' : 'password'}
          autocomplete="new-password"
          spellcheck="false"
          data-testid="{testidPrefix}-field"
          aria-describedby={meter ? `${uid}-meter` : undefined}
          bind:value={own}
          oninput={rearm}
        />
        <button
          type="button"
          class="link"
          data-testid="{testidPrefix}-show"
          aria-controls="{uid}-own"
          aria-describedby="{uid}-own-label"
          onclick={() => (show = !show)}
        >
          {show ? ts('sync.signup.hide') : ts('sync.signup.show')}
        </button>
        {#if copyable}<CopyValue value={text} />{/if}
      </div>
    </div>
    <div class="actions">
      <button type="button" class="link" data-testid="{testidPrefix}-five-words" onclick={useWords}>
        {ts('sync.signup.fiveWords')}
      </button>
    </div>
  {/if}
  <p class="warn">{ts('sync.password.noReset')}</p>
  {#if meter}
    <p class="meter" id="{uid}-meter" data-testid="{testidPrefix}-meter">{word}</p>
  {/if}
  <p class="visually-hidden" role="status" data-testid="{testidPrefix}-announce">{word}</p>
</div>

<style>
  .newpass {
    margin: 14px 0 0;
  }
  .words-label {
    margin: 0 0 4px;
    font-size: 13px;
    color: var(--ink-2);
  }
  .words {
    min-width: 0;
    margin: 0;
    font-size: 14px;
    line-height: 1.6;
    color: var(--ink);
    overflow-wrap: anywhere;
  }
  .field {
    display: flex;
    flex-direction: column;
  }
  .field label {
    padding: 0;
    margin-bottom: 6px;
    font-size: 13px;
    color: var(--ink-2);
  }
  .row {
    display: flex;
    flex-wrap: wrap;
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
    font: inherit;
    font-size: 13px;
  }
  .text:focus-visible {
    outline: none;
    border-color: color-mix(in oklch, var(--akari) 60%, transparent);
  }
  .actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px 14px;
    margin-top: 6px;
  }
  .link {
    padding: 3px 0;
    font-size: 13px;
    color: var(--ink-2);
    text-decoration: underline;
    text-decoration-color: var(--line);
    text-underline-offset: 4px;
  }
  .link:hover:not([aria-disabled='true']) {
    color: var(--ink);
    text-decoration-color: var(--ink-3);
  }
  .link[aria-disabled='true'] {
    color: var(--ink-3);
    text-decoration-color: transparent;
    cursor: default;
  }
  .warn {
    margin: 10px 0 0;
    font-size: 12px;
    line-height: 1.5;
    color: var(--ink-2);
  }
  .meter {
    margin: 6px 0 0;
    font-size: 12px;
    color: var(--ink-2);
  }
</style>
