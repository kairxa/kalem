<script lang="ts">
  import { t } from '../../i18n';
  import { project } from '../../stores/project.svelte';
  import { settings } from '../../stores/settings.svelte';
  import { sprint } from '../../stores/sprint.svelte';
  import { stats } from '../../stores/stats.svelte';

  const activeSprint = $derived(sprint.status !== 'idle');
  const progress = $derived(activeSprint ? sprint.progress : stats.sessionProgress);
  const label = $derived.by(() => {
    if (sprint.status === 'running') {
      return t('sprint.focusRunning', { left: sprint.remainingLabel, delta: sprint.deltaLabel });
    }
    if (sprint.status === 'reached') {
      return t('sprint.focusReached', { min: sprint.durationMin, delta: sprint.deltaLabel });
    }
    return stats.sessionText;
  });
</script>

{#if project.info && (settings.showTargets || activeSprint)}
  <div class="fprog" data-testid="focus-progress">
    {#if progress !== null}
      <div class="bar" aria-hidden="true" style:--p={progress}></div>
    {/if}
    {label}
  </div>
{/if}

<style>
  .fprog {
    min-width: 180px;
    text-align: center;
    white-space: nowrap;
    font-size: 12px;
    color: var(--ink-3);
    font-variant-numeric: tabular-nums;
    letter-spacing: 0.02em;
  }
  .bar {
    height: 1px;
    background: var(--line-soft);
    margin-bottom: 9px;
    position: relative;
  }
  .bar::after {
    content: '';
    position: absolute;
    left: 0;
    top: 0;
    height: 1px;
    width: calc(var(--p) * 100%);
    background: color-mix(in oklch, var(--akari) 70%, transparent);
  }
</style>
