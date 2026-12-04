<script lang="ts">
  import { onMount, tick } from 'svelte';
  import { t } from '../../i18n';
  import type { ConfirmRequest } from '../../stores/ui.svelte';
  import IconTile from './IconTile.svelte';

  let { request, onclose, onreturn }: { request: ConfirmRequest; onclose: () => void; onreturn?: () => void } = $props();

  const uid = $props.id();
  let sheet = $state<HTMLElement | null>(null);
  let cancelButton = $state<HTMLButtonElement | null>(null);

  let running: Promise<unknown> | null = null;

  onMount(() => {
    const opener = document.activeElement as HTMLElement | null;
    cancelButton?.focus();
    const restore = () => {
      if (opener?.isConnected && opener !== document.body) opener.focus();
      else onreturn?.();
    };
    return () => {
      if (running) void running.then(() => tick()).then(request.afterRun ?? restore);
      else restore();
    };
  });

  function ok() {
    const run = request.run;
    running = Promise.resolve()
      .then(run)
      .catch(() => {});
    onclose();
  }

  function tabbables(): HTMLElement[] {
    return sheet ? [...sheet.querySelectorAll<HTMLElement>('button:not(:disabled)')] : [];
  }

  function onkeydown(e: KeyboardEvent) {
    if (e.isComposing || e.keyCode === 229) return;
    if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      onclose();
    } else if (e.key === 'Tab') {
      const list = tabbables();
      if (!list.length) return;
      const first = list[0];
      const last = list[list.length - 1];
      const active = document.activeElement;
      if (e.shiftKey && (active === first || !sheet?.contains(active))) {
        e.preventDefault();
        last.focus();
      } else if (!e.shiftKey && (active === last || !sheet?.contains(active))) {
        e.preventDefault();
        first.focus();
      }
    }
  }
</script>

<div class="scrim" role="presentation" onclick={onclose}></div>
<div
  class="sheet"
  role="alertdialog" data-chrome="sheet"
  aria-modal="true"
  aria-labelledby="{uid}-title"
  aria-describedby="{uid}-note"
  tabindex="-1"
  data-testid="confirm-sheet"
  bind:this={sheet}
  {onkeydown}
>
  <h2 id="{uid}-title" data-testid="confirm-title">{request.title}</h2>
  {#if request.items.length}
    <ul class="list" data-testid="confirm-list" aria-label={t('confirm.listLabel')}>
      {#each request.items as item (item.id)}
        <li class="item" data-testid="confirm-item" data-kind={item.kind}>
          <IconTile icon={item.icon} tint={item.tint} />
          <span class="name">{item.title}</span>
          {#if item.detail}<span class="detail">{item.detail}</span>{/if}
        </li>
      {/each}
    </ul>
  {/if}
  {#if request.more > 0}
    <p class="more" data-testid="confirm-more">{t('confirm.more', { count: request.more })}</p>
  {/if}
  <p class="note" id="{uid}-note" data-testid="confirm-note">{request.note}</p>
  <div class="sheet-actions">
    <button class="btn-cancel" data-testid="confirm-cancel" bind:this={cancelButton} onclick={onclose}>{t('confirm.cancel')}</button>
    <button class="btn-action" class:danger={request.tone !== 'plain'} data-testid="confirm-ok" onclick={ok}>{request.ok}</button>
  </div>
</div>

<style>
  .scrim {
    position: fixed;
    inset: var(--titlebar-h) 0 0 0;
    background: color-mix(in oklch, var(--bg) 60%, transparent);
    z-index: 40;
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
    z-index: 41;
    animation: slide 0.18s var(--ease);
  }
  h2 {
    margin: 0;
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
  .list {
    list-style: none;
    margin: 16px 0 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .item {
    display: flex;
    align-items: center;
    gap: 9px;
    min-height: 26px;
    font-size: 14px;
    color: var(--ink-2);
  }
  .name {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    min-width: 0;
  }
  .detail {
    flex: none;
    font-size: 12px;
    color: var(--ink-3);
  }
  .more {
    margin: 4px 0 0 29px;
    font-size: 12px;
    color: var(--ink-3);
  }
  .note {
    margin: 18px 0 20px;
    font-family: var(--serif);
    font-size: 15px;
    line-height: 1.55;
    color: var(--ink-2);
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
