<script lang="ts">
  import { assertNever } from '../../assertNever';
  import { tick, untrack } from 'svelte';
  import type { SyncLimitDevice } from '../../../ipc/types/SyncLimitDevice';
  import { sync } from '../../../ipc/sync';
  import { t } from '../../../i18n';
  import { ui } from '../../../stores/ui.svelte';
  import { portal, sheetKeys, viewModal, viewModalLock } from '../../../components/ui/sheet';
  import { ts } from '../../i18n';
  import { keysHold } from '../../keysHold.svelte';
  import { rejectionKey } from '../../flows/shared';

  let {
    devices,
    detail,
    opener = null,
    onclose,
    onrefresh,
    ondone,
  }: {
    devices: SyncLimitDevice[];
    detail: (row: SyncLimitDevice) => string;
    opener?: HTMLElement | null;
    onclose: () => void;
    onrefresh: (devices: SyncLimitDevice[]) => void;
    ondone: (outcome: 'signedIn' | 'expired' | 'keys') => void;
  } = $props();

  const uid = $props.id();
  let sheet = $state<HTMLElement | null>(null);
  let picked = $state<string | null>(null);
  let busy = $state(false);
  let line = $state<string | null>(null);

  $effect(() => {
    if (!sheet) return;
    const back = untrack(() => opener ?? (document.activeElement as HTMLElement | null));
    untrack(() => {
      sheet?.querySelector<HTMLElement>('input[type="radio"]')?.focus();
    });
    return () => {
      void tick().then(() => {
        const lost = !document.activeElement || document.activeElement === document.body;
        if (lost && !ui.hasViewModal && back?.isConnected) back.focus();
      });
    };
  });

  function close(): void {
    if (busy) return;
    onclose();
  }

  async function replace(): Promise<void> {
    if (busy || picked === null) return;
    busy = true;
    line = null;
    try {
      const reply = await sync.syncSigninReplace(picked);
      switch (reply.kind) {
        case 'signed_in':
          ondone('signedIn');
          return;
        case 'invalid':
          ondone('expired');
          return;
        case 'bad_credentials':
          ondone('expired');
          return;
        case 'device_limit':
          picked = null;
          onrefresh(reply.devices);
          break;
        case 'kdf_refused':
          line = ts('sync.flow.kdfRefused');
          break;
        case 'kit_pending':
          line = ts('sync.flow.kitPendingAdopt');
          break;
        case 'keys_not_saved':
          ondone('keys');
          return;
        case 'keys_unavailable':
          line = ts('sync.keys.unavailable');
          break;
        default: return assertNever(reply);
      }
    } catch (e) {
      line = ts(rejectionKey(e, keysHold.stands));
    } finally {
      busy = false;
    }
  }
</script>

<div class="layer" {@attach portal}>
  <div class="scrim" role="presentation" onclick={close}></div>
  <div
    class="sheet"
    role="dialog"
    data-chrome="sheet"
    aria-modal="true"
    aria-labelledby="{uid}-title"
    tabindex="-1"
    data-testid="sync-limit-sheet"
    bind:this={sheet}
    {@attach viewModal}
    {@attach viewModalLock(busy)}
    onkeydown={(e) => sheetKeys(e, sheet, close)}
  >
    <h2 id="{uid}-title" data-testid="sync-limit-heading">{ts('sync.limit.heading')}</h2>
    <p class="body">{ts('sync.limit.line')}</p>
    <div class="rows" role="radiogroup" aria-labelledby="{uid}-title">
      {#each devices as row, i (row.id)}
        <label class="row" data-testid="sync-limit-row" data-id={row.id}>
          <input
            type="radio"
            name="{uid}-device"
            value={row.id}
            checked={picked === row.id}
            aria-describedby="{uid}-row-{i}"
            data-testid="sync-limit-pick"
            onchange={() => (picked = row.id)}
          />
          <span class="detail" id="{uid}-row-{i}">{detail(row)}</span>
        </label>
      {/each}
    </div>
    {#if busy}
      <p class="note">{ts('sync.busy.replacing')}</p>
    {/if}
    {#if line}
      <p class="error" role="alert" data-testid="sync-limit-line">{line}</p>
    {/if}
    <p class="visually-hidden" role="status" data-testid="sync-limit-announce">{busy ? ts('sync.busy.replacing') : (line ?? '')}</p>
    <div class="sheet-actions">
      <button type="button" class="btn-cancel" data-testid="sync-limit-cancel" aria-disabled={busy} onclick={close}>
        {t('confirm.cancel')}
      </button>
      <button
        type="button"
        class="btn-action"
        data-testid="sync-limit-replace"
        aria-disabled={busy || picked === null}
        aria-busy={busy}
        onclick={() => void replace()}
      >
        {ts('sync.limit.replace')}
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
  .rows {
    display: flex;
    flex-direction: column;
    margin: 10px 0 0;
  }
  .row {
    display: flex;
    align-items: baseline;
    gap: 9px;
    padding: 7px 0;
    border-bottom: 1px solid var(--line-soft);
    font-size: 13px;
    color: var(--ink);
    cursor: pointer;
  }
  .row:first-child {
    border-top: 1px solid var(--line-soft);
  }
  .row input {
    margin: 0;
    width: 14px;
    height: 14px;
    flex: none;
    accent-color: var(--akari);
    cursor: inherit;
    transform: translateY(2px);
  }
  .detail {
    color: var(--ink-2);
    overflow-wrap: anywhere;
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
