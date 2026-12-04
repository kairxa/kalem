<script lang="ts">
  import { onMount } from 'svelte';
  import { frameProbe, type FrameStats } from '../../editor/perf';
  import { t } from '../../i18n';

  let stats = $state<FrameStats>(frameProbe.stats());

  onMount(() => {
    const stop = frameProbe.start();
    const timer = setInterval(() => (stats = frameProbe.stats()), 500);
    return () => {
      stop();
      clearInterval(timer);
    };
  });

  const ms = (v: number) => v.toFixed(1);
</script>

<div class="perf" class:bad={stats.p95 >= 16} data-testid="perf-overlay" data-p95={stats.p95.toFixed(2)}>
  <div class="h">{t('perf.title')}</div>
  <div><b>{t('perf.p95', { ms: ms(stats.p95) })}</b></div>
  <div>{t('perf.p50max', { p50: ms(stats.p50), max: ms(stats.max) })}</div>
  <div>{t('perf.samples', { n: stats.n, last: ms(stats.last) })}</div>
  <button onclick={() => (frameProbe.clear(), (stats = frameProbe.stats()))}>{t('perf.reset')}</button>
</div>

<style>
  .perf {
    position: fixed;
    left: 72px;
    bottom: 14px;
    z-index: 60;
    padding: 8px 10px;
    background: color-mix(in oklch, var(--bg-rail) 92%, transparent);
    border: 1px solid var(--line);
    border-radius: 6px;
    font: 12px/1.5 ui-monospace, monospace;
    color: var(--ink-2);
    font-variant-numeric: tabular-nums;
  }
  .h {
    color: var(--ink-3);
  }
  b {
    color: var(--koke);
    font-weight: 500;
  }
  .bad b {
    color: var(--shu);
  }
  button {
    margin-top: 4px;
    color: var(--ink-3);
    text-decoration: underline;
  }
</style>
