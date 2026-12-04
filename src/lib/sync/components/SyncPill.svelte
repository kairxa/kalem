<script lang="ts">
  import { untrack } from 'svelte';

  import { os } from '../../platform';
  import { ui } from '../../stores/ui.svelte';
  import { later } from '../../timers';
  import { askJobs } from '../askJobs.svelte';
  import { agoText } from '../ago';
  import { bookJobs } from '../bookJobs.svelte';
  import { pillProblem, pillSentence, pillState, pillTone, pillVisible, type Pill } from '../derive';
  import { syncStatus } from '../status.svelte';

  let { modal = false }: { modal?: boolean } = $props();

  const uid = $props.id();
  let btn = $state<HTMLButtonElement | null>(null);
  let now = $state(Date.now());
  let statusNow = $state(Date.now());
  const pill: Pill = $derived(askJobs.wrong === 'off' ? { kind: 'ask' } : pillState(bookJobs.pillSnapshot, statusNow, syncStatus.roundActiveSince, bookJobs.localSave));
  const ago = $derived(agoText(syncStatus.snapshot?.book?.last_settled ?? null, now));
  const rawText = $derived(pill.kind === 'none' ? '' : pillVisible(pill, ago));
  const text = $derived((os === 'android' || os === 'ios') && pill.kind === 'synced' ? rawText.split(' · ')[0] : rawText);
  const sentence = $derived(pill.kind === 'none' ? '' : pillSentence(pill, syncStatus.snapshot));

  $effect(() => {
    syncStatus.snapshot;
    syncStatus.roundActiveSince;
    statusNow = Date.now();
  });
  $effect(() => {
    if (pill.kind === 'thinning') {
      return later('sync.thinningCountdown', Math.min(pill.remaining, 1_000), () => { statusNow = Date.now(); });
    }
  });

  $effect(() => {
    if (pill.kind !== 'synced') return;
    now;
    return untrack(() => later('sync.ago', 30_000, () => (now = Date.now())));
  });

  let announcedQuestion: string | null = null;
  let prev: Pill | undefined = undefined;
  let polite = $state('');
  let assertive = $state('');
  let announcementVersion = $state(0);
  $effect(() => {
    const p = pill;
    const line = sentence;
    const question = askJobs.key ?? (bookJobs.join ? `join:${syncStatus.snapshot?.worker_session}:${bookJobs.join.question}` : null);
    untrack(() => {
      if (prev === undefined) {
        if (p.kind === 'ask') assertive = line;
        else if (pillProblem(p)) polite = line;
      } else if (p.kind === 'ask' && (prev.kind !== 'ask' || question !== announcedQuestion)) {
        announcementVersion++;
        assertive = line;
        polite = '';
      } else {
        if (prev.kind === 'ask' && p.kind !== 'ask') assertive = '';
        if (pillProblem(p) !== pillProblem(prev)) polite = line;
      }
      announcedQuestion = question;
      prev = p;
    });
  });

  $effect(() => {
    const b = btn;
    if (!b) return;
    ui.syncPill = b;
    return () => {
      if (ui.syncPill === b) ui.syncPill = null;
    };
  });
</script>

{#if pill.kind !== 'none'}
  <button
    bind:this={btn}
    type="button"
    class="pill"
    class:breath={pill.kind === 'syncing'}
    data-testid="sync-state"
    data-tone={pillTone(pill)}
    data-kind={pill.kind}
    inert={modal}
    aria-label={text}
    aria-describedby="{uid}-desc"
    title={sentence}
    onclick={() => { askJobs.aside = null; ui.openSettings?.('sync'); }}
  >
    <i aria-hidden="true"></i><span class="txt">{text}</span>
  </button>
  <span id="{uid}-desc" class="visually-hidden">{sentence}</span>
{/if}
<p class="visually-hidden" role="status" data-testid="sync-announce">{polite}</p>
<p class="visually-hidden" role="status" data-testid="sync-answer-announce">{askJobs.announcement}</p>
<p class="visually-hidden" role="alert" data-testid="sync-ask-announce">{#key announcementVersion}<span>{assertive}</span>{/key}</p>

<style>
  .pill {
    flex: 0 1 auto;
    min-width: 56px;
    max-width: 280px;
    display: inline-flex;
    align-items: baseline;
    gap: 6px;
    margin-left: 6px;
    padding: 0 2px;
    font-size: 12px;
    line-height: 24px;
    color: var(--ink-3);
    white-space: nowrap;
  }
  .pill:hover {
    color: var(--ink-2);
  }
  .pill i {
    align-self: center;
    flex: none;
    width: 5px;
    height: 5px;
    border-radius: 50%;
    background: var(--line);
  }
  .pill[data-tone='busy'] i {
    background: var(--ink-3);
  }
  .pill[data-tone='warn'] i {
    background: var(--ink-2);
  }
  .pill[data-tone='bad'] {
    color: var(--shu);
  }
  .pill[data-tone='bad']:hover {
    color: var(--shu);
  }
  :global(:root[data-theme='light']) .pill[data-tone='bad'],
  :global(:root[data-theme='light']) .pill[data-tone='bad']:hover {
    color: color-mix(in oklch, var(--shu) 90%, black);
  }
  .pill[data-tone='bad'] i {
    background: var(--shu);
  }
  .pill .txt {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .pill.breath i {
    animation: breathe 1.6s var(--ease) infinite alternate;
  }
  @media (prefers-reduced-motion: reduce) {
    .pill.breath i {
      animation: none;
    }
  }
</style>
