<script lang="ts">
  import { t } from '../../i18n';
  import { planProgress } from '../../plan/progress';
  import { binder } from '../../stores/binder.svelte';
  import { codex } from '../../stores/codex.svelte';
  import { project } from '../../stores/project.svelte';
  import { formatNumber } from '../../stores/stats.svelte';

  let { room, onswitch }: { room: 'grid' | 'plan'; onswitch: () => void } = $props();

  const progress = $derived(planProgress(binder.tree, project.info, codex.entries));
  const done = $derived(progress.filter((p) => p.state === 'done').length);
  const count = $derived(`${formatNumber(done)}/${formatNumber(progress.length)}`);
  const said = $derived(t('plan.switchDone', { done: formatNumber(done), total: formatNumber(progress.length) }));
</script>

<div class="switch" role="group" aria-label={t('plan.switch')} data-testid="plan-switch" data-room={room}>
  {#if room === 'grid'}
    <span class="opt on" aria-current="page">{t('plan.switchGrid')}</span>
    <span class="dot" aria-hidden="true">·</span>
    <button class="opt" data-testid="plot-plan" data-tip={t('plan.openHint')} onclick={onswitch}>
      {t('plan.open')}<span class="n" aria-hidden="true">{count}</span><span class="visually-hidden">{said}</span>
    </button>
  {:else}
    <button class="opt" data-testid="plan-close" data-tip={t('plan.closeHint')} onclick={onswitch}>{t('plan.switchGrid')}</button>
    <span class="dot" aria-hidden="true">·</span>
    <span class="opt on" aria-current="page">
      {t('plan.open')}<span class="n" aria-hidden="true">{count}</span><span class="visually-hidden">{said}</span>
    </span>
  {/if}
</div>

<style>
  .switch {
    display: inline-flex;
    align-items: baseline;
    gap: 9px;
    text-transform: none;
    letter-spacing: 0;
    font-size: 13px;
  }
  .dot {
    color: var(--ink-3);
    user-select: none;
  }
  .opt {
    position: relative;
    display: inline-flex;
    align-items: baseline;
    gap: 5px;
    padding: 1px 0 4px;
    color: var(--ink-3);
    line-height: 1.45;
    white-space: nowrap;
    transition: color 0.16s var(--ease);
  }
  button.opt:hover {
    color: var(--ink-2);
  }
  button.opt:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 3px;
    border-radius: 2px;
  }
  .opt.on {
    color: var(--ink);
  }
  .opt.on::after {
    content: '';
    position: absolute;
    left: 0;
    right: 0;
    bottom: 0;
    height: 1.5px;
    background: var(--akari);
  }
  .n {
    font-size: 11.5px;
    color: var(--ink-3);
    font-variant-numeric: tabular-nums;
  }
  .opt.on .n {
    color: var(--akari);
  }
  :global(:is([data-platform='android'], [data-platform='ios'])) .opt {
    min-height: 44px;
    min-width: 44px;
    align-items: center;
    justify-content: center;
    padding-top: 0;
    padding-bottom: 0;
  }
  :global(:is([data-platform='android'], [data-platform='ios'])) .opt.on::after {
    bottom: 9px;
  }
  @media (prefers-reduced-motion: reduce) {
    .opt {
      transition: none;
    }
  }
</style>
