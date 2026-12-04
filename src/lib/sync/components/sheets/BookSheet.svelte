<script lang="ts">
  import { tick, untrack, type Snippet } from 'svelte';
  import { portal, sheetKeys, viewModal, viewModalLock } from '../../../components/ui/sheet';
  import { t } from '../../../i18n';

  let { testid, title, body = '', action, busy = false, line = '', onconfirm, oncancel, returnFocus, details, actions, dismissWhileBusy = false }: {
    testid: string;
    title: string;
    body?: string;
    action?: string;
    details?: Snippet;
    dismissWhileBusy?: boolean;
    actions?: Snippet;
    busy?: boolean;
    line?: string;
    onconfirm?: () => void;
    oncancel: () => void;
    returnFocus: () => void;
  } = $props();

  const uid = $props.id();
  let sheet = $state<HTMLElement | null>(null);
  let cancel = $state<HTMLButtonElement | null>(null);

  $effect(() => {
    if (!sheet || !cancel) return;
    untrack(() => (sheet?.querySelector<HTMLElement>('[data-safe-choice]') ?? cancel)?.focus());
    return () => {
      void tick().then(returnFocus);
    };
  });

  function close(): void {
    if (!busy || dismissWhileBusy) oncancel();
  }
</script>

<div {@attach portal}>
  <div class="scrim" role="presentation" onclick={close}></div>
  <div
    class="sheet"
    role="dialog"
    data-chrome="sheet"
    aria-modal="true"
    aria-labelledby="{uid}-title"
    aria-describedby={body ? `${uid}-body` : undefined}
    data-testid={testid}
    tabindex="-1"
    bind:this={sheet}
    {@attach viewModal}
    {@attach viewModalLock(busy && !dismissWhileBusy)}
    onkeydown={(e) => sheetKeys(e, sheet, close)}
  >
    <h2 id="{uid}-title">{title}</h2>
    {#if body}<p class="body" id="{uid}-body">{body}</p>{/if}
    {@render details?.()}
    <p class="body" role="status">{line}</p>
    {@render actions?.()}
    <div class="sheet-actions">
      <button type="button" class="btn-cancel" data-testid="sync-book-cancel" bind:this={cancel} aria-disabled={busy && !dismissWhileBusy} onclick={close}>{t('confirm.cancel')}</button>
      {#if action}<button type="button" class="btn-action" data-testid="sync-book-confirm" aria-disabled={busy} aria-busy={busy} onclick={() => { if (!busy) onconfirm?.(); }}>{action}</button>{/if}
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
  .body:empty {
    margin: 0;
  }
</style>
