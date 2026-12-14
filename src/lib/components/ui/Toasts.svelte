<script lang="ts">
  import { t } from '../../i18n';
  import { ui, type Toast } from '../../stores/ui.svelte';
  import Icon from './Icon.svelte';

  const politeToasts = $derived(ui.toasts.filter((x) => x.kind !== 'error'));
  const errorToasts = $derived(ui.toasts.filter((x) => x.kind === 'error'));
</script>

{#snippet toastItem(toast: Toast)}
  <div
    class="toast {toast.kind}"
    role={toast.kind === 'error' ? 'alert' : undefined}
    data-testid="toast"
    data-toast-id={toast.id}
    data-chrome="toast"
    data-kind={toast.kind}
    data-raw-error={toast.rawError}
    onpointerenter={() => ui.setToastPause(toast.id, 'hover', true)}
    onpointerleave={() => ui.setToastPause(toast.id, 'hover', false)}
    onfocusin={() => ui.setToastPause(toast.id, 'focus', true)}
    onfocusout={(e) => {
      if (!(e.relatedTarget instanceof Node && e.currentTarget.contains(e.relatedTarget))) {
        ui.setToastPause(toast.id, 'focus', false);
      }
    }}
  >
    <span class="dot" aria-hidden="true"></span>
    <div class="body">
      <p title={toast.title}>{toast.text}</p>
      {#if toast.action}
        {@const action = toast.action}
        <button
          class="act"
          data-testid="toast-action"
          onclick={() => {
            if (!action.keepOpen) ui.dismiss(toast.id);
            action.run();
          }}>{action.label}</button
        >
      {/if}
    </div>
    <button title={t('toast.dismiss')} aria-label={t('toast.dismiss')} data-testid="toast-dismiss" onclick={() => toast.onClose ? toast.onClose() : ui.dismiss(toast.id)}>
      <Icon name="close" size={12} />
    </button>
  </div>
{/snippet}

<div class="toasts" class:in-history={ui.view === 'history'} data-testid="toasts">
  <div class="toast-group" role="status" aria-live="polite" aria-atomic="false">
    {#each politeToasts as toast (toast.id)}
      {@render toastItem(toast)}
    {/each}
  </div>
  <div class="toast-group" aria-live="assertive" aria-atomic="false">
    {#each errorToasts as toast (toast.id)}
      {@render toastItem(toast)}
    {/each}
  </div>
</div>

<style>
  .toasts {
    position: fixed;
    right: 20px;
    bottom: 56px;
    z-index: 50;
    display: flex;
    flex-direction: column;
    max-width: min(420px, calc(100vw - 40px));
    pointer-events: none;
  }
  .toasts.in-history {
    bottom: 20px;
  }
  .toast-group {
    display: flex;
    flex-direction: column;
  }
  .toast-group > .toast {
    margin-top: 8px;
  }
  .toast {
    pointer-events: auto;
    display: flex;
    align-items: flex-start;
    gap: 10px;
    padding: 11px 10px 11px 14px;
    background: var(--bg-raise);
    border: 1px solid var(--line);
    border-radius: 8px;
    box-shadow: 0 14px 30px -18px var(--shadow);
    font-size: 13px;
    color: var(--ink);
  }
  .dot {
    flex: none;
    width: 6px;
    height: 6px;
    margin-top: 6px;
    border-radius: 50%;
    background: var(--ink-3);
  }
  .toast.warn .dot {
    background: var(--akari);
  }
  .toast.error .dot {
    background: var(--shu);
  }
  .body {
    display: flex;
    flex: 1;
    min-width: 0;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 4px 10px;
  }
  p {
    margin: 0;
    flex: 1 1 auto;
    min-width: 0;
    overflow-wrap: anywhere;
    line-height: 1.45;
  }
  button {
    width: 20px;
    height: 20px;
    display: grid;
    place-items: center;
    border-radius: var(--radius-sm);
    color: var(--ink-3);
    flex: none;
  }
  button:hover {
    background: var(--bg-hover);
    color: var(--ink);
  }
  .act {
    width: auto;
    height: auto;
    min-height: 20px;
    max-width: 100%;
    overflow-wrap: anywhere;
    padding: 1px 6px;
    margin: -1px 0 -1px -6px;
    font-size: 13px;
    color: var(--akari);
    text-decoration: underline 1px color-mix(in oklch, var(--akari) 45%, transparent);
    text-underline-offset: 3px;
  }
  .act:hover,
  .act:focus-visible {
    color: var(--ink);
    background: var(--bg-hover);
    text-decoration-color: var(--akari);
  }
  :global(html:is([data-platform='android'], [data-platform='ios'])) .toasts {
    right: calc(12px + var(--safe-right, 0px));
    bottom: calc(var(--mobile-spine-h, 56px) + var(--safe-bottom-eff, 0px) + var(--kb, 0px) + 8px);
    max-width: calc(100vw - 24px - var(--safe-left, 0px) - var(--safe-right, 0px));
  }
  :global(html:is([data-platform='android'], [data-platform='ios'])[data-mobile-form='tablet']) .toasts {
    bottom: calc(var(--mobile-spine-h, 64px) + var(--safe-bottom-eff, 0px) + var(--kb, 0px) + 8px);
  }
  :global(html:is([data-platform='android'], [data-platform='ios'])[data-mobile-form='phone-land']) .toasts {
    bottom: calc(var(--kb, 0px) + var(--safe-bottom-eff, 0px) + 12px);
    right: calc(184px + var(--safe-right, 0px));
    max-width: calc(100vw - 268px - var(--safe-left, 0px) - var(--safe-right, 0px));
  }
  @media (pointer: coarse) {
    .toast {
      align-items: center;
      padding: 6px 6px 6px 14px;
    }
    .dot {
      margin-top: 0;
    }
    .body {
      align-items: center;
    }
    .act,
    button {
      min-height: 44px;
      min-width: 44px;
    }
  }
</style>
