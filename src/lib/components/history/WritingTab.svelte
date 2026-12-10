<script lang="ts">
  import { t, type MessageKey } from '../../i18n';
  import { ipc, type StatsSeries } from '../../ipc';
  import { history } from '../../stores/history.svelte';
  import { binder } from '../../stores/binder.svelte';
  import { project } from '../../stores/project.svelte';
  import { settings } from '../../stores/settings.svelte';
  import { formatCount, formatNumber, stats } from '../../stores/stats.svelte';
  import StatsChart from './StatsChart.svelte';

  const uid = $props.id();
  const RANGES: { days: 30 | 90 | 365; label: MessageKey }[] = [
    { days: 30, label: 'stats.range30' },
    { days: 90, label: 'stats.range90' },
    { days: 365, label: 'stats.range365' },
  ];

  let series = $state.raw<StatsSeries | null>(null);
  let failed = $state(false);
  let token = 0;

  const unit = $derived(stats.unit);
  const target = $derived(settings.sessionMode === 'midnight' ? stats.sessionTarget : null);
  const total = $derived(stats.projectCount);
  const goal = $derived(stats.projectTarget);
  const parts = $derived((binder.tree?.manuscript.children ?? []).filter((n) => n.kind === 'folder'));
  const biggest = $derived(Math.max(1, ...parts.map((p) => p.counts[unit])));

  $effect(() => {
    const days = history.range;
    void project.info?.id;
    const mine = ++token;
    ipc.statsSeries(days).then(
      (s) => {
        if (mine !== token) return;
        series = s;
        failed = false;
      },
      (e) => {
        if (mine !== token) return;
        console.warn('[kalem] stats_series', e);
        failed = true;
      },
    );
  });

  const daysText = (n: number) => (n === 1 ? t('stats.day1') : t('stats.days', { n: formatNumber(n) }));
</script>

<div class="writing">
  <div class="main">
    <div class="row">
      <fieldset class="seg" data-testid="stats-range">
        <legend class="visually-hidden">{t('stats.range')}</legend>
        {#each RANGES as r (r.days)}
          <label class="opt" class:on={history.range === r.days}>
            <input type="radio" name="{uid}-range" value={String(r.days)} checked={history.range === r.days} onchange={() => (history.range = r.days)} />
            {t(r.label)}
          </label>
        {/each}
      </fieldset>
      {#if series && series.devices > 1}
        <span class="devices">{t('stats.devices', { n: formatNumber(series.devices) })}</span>
      {/if}
    </div>
    {#if series}
      <StatsChart days={series.days} today={series.today} {unit} {target} />
    {:else if failed}
      <p class="empty">{t('stats.unavailable')}</p>
    {/if}
  </div>

  <aside class="side">
    <dl class="streaks">
      <div>
        <dt>{t('stats.streakCurrent')}</dt>
        <dd data-testid="stats-streak-current" data-days={series?.streak.current ?? 0}>{daysText(series?.streak.current ?? 0)}</dd>
      </div>
      <div>
        <dt>{t('stats.streakLongest')}</dt>
        <dd data-testid="stats-streak-longest" data-days={series?.streak.longest ?? 0}>{daysText(series?.streak.longest ?? 0)}</dd>
      </div>
    </dl>

    <section class="progress" data-testid="stats-progress" aria-labelledby="{uid}-prog">
      <h3 class="label-caps" id="{uid}-prog">{t('stats.progress')}</h3>
      <p class="total">
        {#if goal}
          {t('targets.of', { done: formatNumber(total), target: formatCount(goal, unit) })}
        {:else}
          {formatCount(total, unit)}
        {/if}
      </p>
      {#if goal}
        <div class="track" aria-hidden="true"><i style:width="{Math.min(100, (total / goal) * 100)}%"></i></div>
      {/if}
      {#if parts.length}
        <ul class="parts">
          {#each parts as p (p.id)}
            <li data-part-id={p.id}>
              <span class="pt">{p.title}</span>
              <span class="pc">{formatNumber(p.counts[unit])}</span>
              <span class="pbar" aria-hidden="true"><i style:width="{(p.counts[unit] / biggest) * 100}%"></i></span>
            </li>
          {/each}
        </ul>
      {/if}
    </section>
  </aside>
</div>

<style>
  .writing {
    height: 100%;
    overflow-y: auto;
    display: grid;
    grid-template-columns: minmax(0, 1fr) 260px;
    align-content: start;
    gap: 56px;
    padding: 26px 8px 48px 4px;
    scrollbar-width: thin;
    scrollbar-color: var(--line) transparent;
  }
  .main {
    min-width: 0;
  }
  .row {
    display: flex;
    align-items: center;
    gap: 16px;
    margin-bottom: 22px;
  }
  .seg {
    display: inline-flex;
    margin: 0;
    padding: 2px;
    border: 1px solid var(--line);
    border-radius: var(--radius-lg);
    min-width: 0;
  }
  .opt {
    position: relative;
    padding: 3px 12px;
    border-radius: var(--radius-btn);
    font-size: 12px;
    color: var(--ink-3);
    cursor: pointer;
  }
  .opt input {
    position: absolute;
    inset: 0;
    margin: 0;
    opacity: 0;
    cursor: inherit;
  }
  .opt.on {
    background: var(--bg-raise);
    color: var(--ink);
  }
  .opt:has(input:focus-visible) {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 1px;
  }
  .devices {
    font-size: 12px;
    color: var(--ink-3);
  }
  .empty {
    font-family: var(--serif);
    font-style: italic;
    color: var(--ink-3);
  }
  .side {
    display: flex;
    flex-direction: column;
    gap: 34px;
  }
  .streaks {
    margin: 0;
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 16px;
  }
  dt {
    font-size: 12px;
    color: var(--ink-3);
  }
  dd {
    margin: 4px 0 0;
    font-size: 22px;
    color: var(--ink);
    font-variant-numeric: tabular-nums;
  }
  .progress h3 {
    margin: 0 0 10px;
    font-weight: 400;
  }
  .total {
    margin: 0 0 8px;
    font-size: 14px;
    color: var(--ink-2);
    font-variant-numeric: tabular-nums;
  }
  .track,
  .pbar {
    display: block;
    height: 2px;
    background: var(--line-soft);
    border-radius: 2px;
    overflow: hidden;
  }
  .track i,
  .pbar i {
    display: block;
    height: 100%;
    background: var(--akari);
    border-radius: 2px;
  }
  .pbar i {
    background: var(--ink-3);
  }
  .parts {
    list-style: none;
    margin: 22px 0 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  .parts li {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto;
    gap: 4px 12px;
    font-size: 13px;
  }
  .pt {
    color: var(--ink-2);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .pc {
    color: var(--ink-3);
    font-variant-numeric: tabular-nums;
  }
  .pbar {
    grid-column: 1 / -1;
  }
  @media (max-width: 1000px) {
    .writing {
      grid-template-columns: minmax(0, 1fr);
      gap: 32px;
    }
  }
  @container history (max-width: 780px) {
    .writing {
      grid-template-columns: minmax(0, 1fr);
      gap: 32px;
    }
  }
</style>
