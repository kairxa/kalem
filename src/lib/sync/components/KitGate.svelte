<script lang="ts">
  import { onMount } from 'svelte';
  import { sync } from '../../ipc/sync';
  import type { SyncKit } from '../../ipc/types/SyncKit';
  import { t } from '../../i18n';
  import { ui } from '../../stores/ui.svelte';
  import { ts, type SyncMessageKey } from '../i18n';
  import { focusKitGate } from '../focus';
  import { kitGroups, normaliseGroup } from '../flows/shared';
  import { kitGateFocus } from '../kitGateFocus';
  import KitPaper from './KitPaper.svelte';

  let { onMakeNew }: { onMakeNew: (opener: HTMLElement) => void } = $props();

  const uid = $props.id();
  let kit = $state<SyncKit | null | undefined>(undefined);
  let loading = $state(false);
  let confirming = $state(false);
  let typed = $state('');
  let line = $state<SyncMessageKey | null>(null);
  let groupIndex = $state(0);

  async function load(): Promise<void> {
    if (loading) return;
    loading = true;
    line = null;
    try {
      const answer = await sync.syncKit();
      kit = answer;
      if (answer) groupIndex = Math.floor(Math.random() * kitGroups(answer.key).length);
    } catch {
      kit = undefined;
      line = 'sync.kit.readFailed';
    } finally {
      loading = false;
    }
  }

  async function confirm(): Promise<void> {
    if (confirming) return;
    confirming = true;
    line = null;
    try {
      await sync.syncKitDone();
      typed = '';
      ui.toast(ts('sync.kit.savedToast'), 'info');
    } catch {
      line = 'sync.kit.confirmFailed';
    } finally {
      confirming = false;
    }
  }

  function checkTyped(): void {
    if (confirming || !kit) return;
    const want = kitGroups(kit.key)[groupIndex];
    const group = normaliseGroup(typed);
    if (group !== '' && group === normaliseGroup(want)) {
      void confirm();
    } else {
      line = 'sync.kit.groupMismatch';
    }
  }

  onMount(() => {
    void load();
    if (kitGateFocus.take()) focusKitGate();
  });
</script>

<div class="gate">
  {#if kit === undefined && !line}
    <p class="note">{ts('sync.generic.loading')}</p>
  {:else if line === 'sync.kit.readFailed'}
    <p class="error" role="alert" data-testid="sync-kit-line">{ts(line)}</p>
    <button type="button" class="retry" data-testid="sync-kit-retry" onclick={() => void load()}>
      {t('clip.retry')}
    </button>
  {:else if kit === null || kit === undefined}
    <p class="note" data-testid="sync-kit-line">{ts('sync.kit.noneWaiting')}</p>
  {:else if kit.unconfirmed}
    <p class="note" data-testid="sync-kit-line">{ts('sync.kit.unconfirmed')}</p>
    <button type="button" class="quiet" data-testid="sync-kit-make" onclick={(e) => onMakeNew(e.currentTarget)}>
      {ts('sync.kit.makeNew')}
    </button>
  {:else}
    <KitPaper login={kit.login} key={kit.key} />
    <p class="warn" data-testid="sync-kit-warning">{ts('sync.kit.gateWarning')}</p>
    <form
      class="typeback"
      onsubmit={(e) => {
        e.preventDefault();
        checkTyped();
      }}
    >
      <label for="{uid}-group">{ts('sync.kit.typeGroup', { n: groupIndex + 1 })}</label>
      <input
        id="{uid}-group"
        class="text"
        type="text"
        autocomplete="off"
        spellcheck="false"
        enterkeyhint="done"
        aria-describedby="{uid}-hint"
        data-testid="sync-kit-typeback"
        aria-invalid={line === 'sync.kit.groupMismatch'}
        readonly={confirming}
        bind:value={typed}
      />
      <p class="hint" id="{uid}-hint">{ts('sync.kit.typeHint')}</p>
    </form>
    {#if confirming}
      <p class="note">{ts('sync.busy.finishing')}</p>
    {/if}
    {#if line}
      <p class="error" role="alert" data-testid="sync-kit-line">{ts(line)}</p>
    {/if}
  {/if}
  <p class="visually-hidden" role="status" data-testid="sync-kit-announce">{confirming ? ts('sync.busy.finishing') : ''}</p>
</div>

<style>
  .gate {
    margin: 0 0 8px;
  }
  .note {
    margin: 0 0 8px;
    font-size: 13px;
    line-height: 1.5;
    color: var(--ink-2);
  }
  .warn {
    margin: 0 0 8px;
    font-size: 12px;
    line-height: 1.5;
    color: var(--ink-2);
  }
  .error {
    margin: 6px 0 0;
    font-size: 12px;
    line-height: 1.4;
    color: var(--shu);
  }
  .typeback {
    display: flex;
    flex-direction: column;
    margin: 8px 0 0;
  }
  .typeback label {
    padding: 0;
    margin-bottom: 6px;
    font-size: 13px;
    color: var(--ink-2);
  }
  .text {
    width: 100%;
    max-width: 220px;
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
  .hint {
    margin: 6px 0 0;
    font-size: 12px;
    line-height: 1.5;
    color: var(--ink-2);
  }
  .quiet,
  .retry {
    flex: none;
    margin: 10px 0 8px;
    padding: 3px 10px;
    border: 1px solid var(--line);
    border-radius: var(--radius-btn);
    font-size: 12px;
    color: var(--ink-2);
  }
  .quiet:hover,
  .retry:hover {
    color: var(--ink);
    border-color: var(--ink-3);
  }
</style>
