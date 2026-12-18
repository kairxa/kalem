<script lang="ts">
  import { t } from '../i18n';
  import { sprint } from '../stores/sprint.svelte';
  import { stats } from '../stores/stats.svelte';

  let {
    sessionDisplay,
    progressPct,
    showBar = false,
    splitWhen = false,
    disabled = false,
    interactive = true,
  }: {
    sessionDisplay: string;
    progressPct: number;
    showBar?: boolean;
    splitWhen?: boolean;
    disabled?: boolean;
    interactive?: boolean;
  } = $props();

  const sprintActive = $derived(sprint.status !== 'idle');
  const pct = $derived(sprintActive ? Math.round(sprint.progress * 100) : progressPct);
  const display = $derived(sprintActive ? sprint.pillText : sessionDisplay);
  const when = $derived(!sprintActive && splitWhen ? stats.sessionWhen : '');
  const splitIdx = $derived(when ? display.lastIndexOf(when) : -1);
</script>

{#if showBar}
  <div class="m-bar" aria-hidden="true"><span style:width="{pct}%"></span></div>
{/if}
{#if interactive}
  <button
    type="button"
    class="m-sess"
    data-testid="mobile-session-count"
    tabindex={disabled ? -1 : undefined}
    aria-haspopup="dialog"
    title={t('sprint.meterTooltip')}
    onclick={() => {
      if (!disabled) sprint.togglePopover('mobile');
    }}
  >
    {#if splitIdx > 0}
      <span class="m-sess-num">{display.slice(0, splitIdx)}</span><span class="m-sess-when">{when}</span>
    {:else}
      {display}
    {/if}
  </button>
{:else}
  <span class="m-sess m-sess-static" data-testid="mobile-session-count">
    {#if splitIdx > 0}
      <span class="m-sess-num">{display.slice(0, splitIdx)}</span><span class="m-sess-when">{when}</span>
    {:else}
      {display}
    {/if}
  </span>
{/if}

<style>
  .m-bar {
    width: 100%;
    max-width: 140px;
    height: 1px;
    border-radius: 2px;
    background: color-mix(in oklch, var(--ink-3) 35%, transparent);
    overflow: visible;
    pointer-events: none;
  }
  .m-bar span {
    display: block;
    height: 2px;
    margin-top: -0.5px;
    border-radius: 2px;
    background: var(--akari);
  }
  .m-sess {
    position: relative;
    pointer-events: auto;
    border: 0;
    background: transparent;
    padding: 0;
    margin: 0;
    font-family: var(--sans);
    font-size: 11px;
    line-height: 14px;
    color: var(--ink-3);
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
    max-width: 100%;
    overflow: hidden;
    text-overflow: ellipsis;
    cursor: pointer;
    border-radius: var(--radius-sm);
  }
  .m-sess::after {
    content: '';
    position: absolute;
    inset: -6px -4px -24px -4px;
  }
  .m-sess-static {
    pointer-events: none;
    cursor: default;
  }
  .m-sess-static::after {
    display: none;
  }
  .m-sess:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 2px;
  }
</style>
