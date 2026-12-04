<script lang="ts">
  import { tick, untrack } from 'svelte';
  import { t } from '../../../i18n';
  import { KalemError } from '../../../ipc';
  import { sync } from '../../../ipc/sync';
  import { ui } from '../../../stores/ui.svelte';
  import { portal, sheetKeys, viewModal, viewModalLock } from '../../../components/ui/sheet';
  import { ts } from '../../i18n';
  import { keysHold, type KeysHoldAnswer, type KeysHoldFlow } from '../../keysHold.svelte';

  let {
    flow,
    opener = null,
    ondone,
  }: {
    flow: KeysHoldFlow;
    opener?: HTMLElement | null;
    ondone: KeysHoldAnswer;
  } = $props();

  const uid = $props.id();
  let sheet = $state<HTMLElement | null>(null);
  let retrying = $state(false);
  let givingUp = $state(false);
  let line = $state<string | null>(null);

  const busy = $derived(retrying || givingUp);
  const consequence = $derived(flow === 'signin' ? ts('sync.keys.giveUpSignin') : ts('sync.keys.giveUpSignup'));

  $effect(() => {
    if (!sheet) return;
    const back = untrack(() => opener ?? (document.activeElement as HTMLElement | null));
    untrack(() => {
      sheet?.querySelector<HTMLElement>('[data-testid="sync-keys-retry"]')?.focus();
    });
    return () => {
      void tick().then(() => {
        const lost = !document.activeElement || document.activeElement === document.body;
        if (lost && !ui.hasViewModal && back?.isConnected) back.focus();
      });
    };
  });

  function failed(error: unknown): string {
    const kind = error instanceof KalemError ? error.kind : (error as { kind?: unknown } | null)?.kind;
    if (kind === 'busy') return ts('sync.flow.busy');
    if (kind === 'io') return ts('sync.flow.io');
    return ts('sync.generic.unreachable');
  }

  async function retry(): Promise<void> {
    if (busy) return;
    retrying = true;
    line = null;
    try {
      const answer = await sync.syncKeysRetry('retry');
      if (answer.kind === 'retried') {
        keysHold.clear();
        ondone('retried', false);
      } else if (answer.kind === 'invalid') {
        keysHold.clear();
        ondone('invalid', flow !== 'signin');
      } else {
        line = ts('sync.flow.kitPendingAdopt');
      }
    } catch (e) {
      line = failed(e);
    } finally {
      retrying = false;
    }
  }

  async function giveUp(): Promise<void> {
    if (busy) return;
    givingUp = true;
    line = null;
    try {
      const answer = await sync.syncKeysRetry('discard');
      if (answer.kind === 'discarded') {
        keysHold.clear();
        ondone('discarded', answer.orphaned);
      } else if (answer.kind === 'invalid') {
        keysHold.clear();
        ondone('invalid', flow !== 'signin');
      } else {
        line = ts('sync.flow.kitPendingAdopt');
      }
    } catch (e) {
      line = failed(e);
    } finally {
      givingUp = false;
    }
  }

  function stay(): void {}
</script>

<div class="layer" {@attach portal}>
  <div class="scrim" role="presentation" onclick={stay}></div>
  <div
    class="sheet"
    role="dialog"
    data-chrome="sheet"
    aria-modal="true"
    aria-labelledby="{uid}-title"
    aria-describedby="{uid}-body"
    tabindex="-1"
    data-testid="sync-keys-sheet"
    bind:this={sheet}
    {@attach viewModal}
    {@attach viewModalLock(true)}
    onkeydown={(e) => sheetKeys(e, sheet, stay)}
  >
    <h2 id="{uid}-title">{ts('sync.keys.saveFailed')}</h2>
    <p class="body" id="{uid}-body">{consequence}</p>
    {#if retrying}
      <p class="note">{ts('sync.retrying')}</p>
    {:else if givingUp}
      <p class="note">{ts('sync.busy.givingUp')}</p>
    {/if}
    {#if line}
      <p class="error" role="alert" data-testid="sync-keys-line">{line}</p>
    {/if}
    <p class="visually-hidden" role="status" data-testid="sync-keys-announce">
      {retrying ? ts('sync.retrying') : givingUp ? ts('sync.busy.givingUp') : (line ?? '')}
    </p>
    <div class="sheet-actions">
      <button
        type="button"
        class="btn-cancel"
        data-testid="sync-keys-giveup"
        aria-disabled={busy}
        onclick={() => void giveUp()}
      >
        {ts('sync.keys.giveUp')}
      </button>
      <button
        type="button"
        class="btn-action"
        data-testid="sync-keys-retry"
        aria-disabled={busy}
        aria-busy={busy}
        onclick={() => void retry()}
      >
        {t('clip.retry')}
      </button>
    </div>
  </div>
</div>

<style>
  .scrim {
    position: fixed;
    inset: var(--titlebar-h) 0 0 0;
    background: color-mix(in oklch, var(--bg) 60%, transparent);
    z-index: 44;
    animation: fade 0.2s var(--ease);
  }
  .sheet {
    position: fixed;
    top: var(--titlebar-h);
    right: 0;
    bottom: 0;
    width: min(380px, 100vw);
    overflow-y: auto;
    background: var(--bg-drawer);
    border-left: 1px solid var(--line-soft);
    box-shadow: -12px 0 32px -24px var(--shadow);
    padding: 16px 22px 32px;
    z-index: 45;
    color: var(--ink);
    animation: slide 0.18s var(--ease);
    scrollbar-width: thin;
  }
  h2 {
    margin: 0 0 18px;
    padding: 4px 0 14px;
    border-bottom: 1px solid var(--line-soft);
    font-family: var(--serif);
    font-weight: 400;
    font-size: 21px;
    line-height: 1.3;
    letter-spacing: -0.005em;
    color: var(--ink);
    overflow-wrap: anywhere;
  }
  .body {
    margin: 0 0 8px;
    font-size: 13px;
    line-height: 1.55;
    color: var(--ink-2);
  }
  .note {
    margin: 10px 0 0;
    font-size: 12px;
    color: var(--ink-2);
  }
  .error {
    margin: 10px 0 0;
    font-size: 12px;
    line-height: 1.4;
    color: var(--shu);
    overflow-wrap: anywhere;
  }
  @keyframes slide {
    from {
      transform: translateX(16px);
      opacity: 0;
    }
  }
  @keyframes fade {
    from {
      opacity: 0;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .sheet,
    .scrim {
      animation: none;
    }
  }
</style>
