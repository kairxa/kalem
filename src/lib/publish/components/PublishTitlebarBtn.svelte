<script lang="ts">
  import { ui } from '../../stores/ui.svelte';
  import { tp } from '../i18n';
  import { publishStore } from '../store.svelte';

  let { inert = false, tabindex }: { inert?: boolean; tabindex?: number } = $props();
</script>

{#if publishStore.isLinked}
  <button
    type="button"
    class="tb-btn publish-tb"
    class:active={ui.publishOpen}
    data-testid="publish-open"
    {inert}
    {tabindex}
    title={tp('publish.titlebar.tooltip')}
    aria-label={tp('publish.titlebar.tooltip')}
    aria-haspopup="dialog"
    aria-expanded={ui.publishOpen}
    onclick={() => publishStore.openSheet()}
  >
    <span class="pub-dot" class:offline={publishStore.status?.site?.state === 'unpublished'} aria-hidden="true"></span>
    <span class="txt">{tp('publish.titlebar.label')}</span>
  </button>
{/if}

<style>
  .publish-tb {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    padding: 3px 9px;
    border-radius: var(--radius-btn);
    border: 1px solid transparent;
    background: transparent;
    color: var(--ink-2);
    font: inherit;
    font-size: 12px;
    cursor: pointer;
    white-space: nowrap;
  }
  .publish-tb:hover {
    background: var(--bg-hover);
    color: var(--ink);
  }
  .publish-tb.active {
    background: color-mix(in oklch, var(--akari) 12%, transparent);
    border-color: color-mix(in srgb, var(--akari) 55%, transparent);
    color: var(--ink);
  }
  .pub-dot {
    width: 6px;
    height: 6px;
    border-radius: var(--radius-pill);
    background: var(--akari);
    flex: none;
  }
  .pub-dot.offline {
    background: transparent;
    border: 1px solid var(--ink-3);
  }
</style>
