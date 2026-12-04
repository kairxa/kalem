<script lang="ts">
  import { t } from '../../i18n';
  import type { CountUnit, DayStat } from '../../ipc';
  import { formatCount, formatNumber } from '../../stores/stats.svelte';
  import { barLayout, barPath, summarise, valueScale } from '../../stores/statsChart';
  import { deltaText, shortDay } from './labels';

  let { days, today, unit, target }: { days: DayStat[]; today: string; unit: CountUnit; target: number | null } = $props();

  const uid = $props.id();
  const H = 202;
  const TOP = 20;
  const BOTTOM = 28;
  let measured = $state(640);
  const width = $derived(measured || 640);
  let hover = $state<number | null>(null);

  const plotH = H - TOP - BOTTOM;
  const values = $derived(days.map((d) => d[unit]));
  const hasData = $derived(values.some((v) => v !== 0));
  const scale = $derived(valueScale(values, plotH, target));
  const bars = $derived(barLayout(days.length, width));
  const sum = $derived(summarise(days, (d) => d[unit]));
  const zeroY = $derived(TOP + scale.zero);
  const unitWord = $derived(t(unit === 'words' ? 'count.wordsUnit' : 'count.charsUnit'));
  const summary = $derived(
    t('stats.summary', {
      unit: unitWord,
      days: formatNumber(days.length),
      total: formatCount(sum.total, unit),
      best: sum.best ? t('stats.bestDay', { day: shortDay(sum.best.date), count: formatCount(sum.best[unit], unit) }) : t('stats.noBest'),
    }),
  );
  const readout = $derived(hover !== null && days[hover] ? `${shortDay(days[hover].date)} · ${deltaText({ words: days[hover].words, chars: days[hover].chars }, unit)}` : null);
</script>

<figure class="chart">
  <figcaption class="cap" aria-hidden="true">
    {#if readout}<span class="read">{readout}</span>{:else}<span>{t('stats.caption', { total: formatCount(sum.total, unit), days: formatNumber(days.length) })}</span>{/if}
  </figcaption>
  <div class="plot" bind:clientWidth={measured}>
    {#if !hasData}
      <p class="empty" data-testid="stats-empty">{t('stats.empty')}</p>
    {/if}
    <svg
      role="img"
      aria-labelledby="{uid}-sum"
      width="100%"
      height={H}
      viewBox="0 0 {width} {H}"
      data-testid="stats-chart"
      data-unit={unit}
      data-max={scale.max}
      onpointerleave={() => (hover = null)}
    >
      <title id="{uid}-sum">{summary}</title>
      {#if values.some((v) => v !== 0) && (!target || target > scale.max || scale.y(target) > 16)}
        <text class="tick" x="0" y={TOP - 6}>{formatNumber(scale.max)}</text>
      {/if}
      {#if target && target <= scale.max}
        {@const ty = TOP + scale.y(target)}
        <line class="target" x1="0" x2={width} y1={ty} y2={ty} data-testid="stats-target" />
        <text class="tick" x={width} y={ty - 5} text-anchor="end">{t('stats.target', { n: formatNumber(target) })}</text>
      {/if}
      {#each days as d, i (d.date)}
        {@const v = d[unit]}
        <path
          class="bar"
          class:neg={v < 0}
          class:hot={hover === i}
          class:now={d.date === today}
          d={barPath(bars.x(i), bars.bar, zeroY, TOP + scale.y(v))}
          data-testid="stats-bar"
          data-date={d.date}
          data-words={d.words}
          data-chars={d.chars}
        />
        <!-- svelte-ignore a11y_no_static_element_interactions (pointer readout only; the table holds every value) -->
        <rect class="hit" x={i * bars.slot} y="0" width={bars.slot} height={H} onpointerenter={() => (hover = i)} />
      {/each}
      <line class="base" x1="0" x2={width} y1={zeroY} y2={zeroY} />
      {#if days.length && days[days.length - 1].date === today}
        <circle class="today" cx={bars.x(days.length - 1) + bars.bar / 2} cy={H - BOTTOM + 7} r="2" />
      {/if}
      {#if days.length}
        <text class="tick" x="0" y={H - 3}>{shortDay(days[0].date)}</text>
        <text class="tick" x={width} y={H - 3} text-anchor="end">{t('stats.today')}</text>
      {/if}
    </svg>
  </div>
  <table class="visually-hidden" data-testid="stats-table">
    <caption>{summary}</caption>
    <thead>
      <tr><th scope="col">{t('stats.colDate')}</th><th scope="col">{t('stats.colWords')}</th><th scope="col">{t('stats.colChars')}</th></tr>
    </thead>
    <tbody>
      {#each days as d (d.date)}
        <tr><th scope="row">{shortDay(d.date)}</th><td>{formatNumber(d.words)}</td><td>{formatNumber(d.chars)}</td></tr>
      {/each}
    </tbody>
  </table>
</figure>

<style>
  .chart {
    margin: 0;
    position: relative;
  }
  .cap {
    min-height: 20px;
    margin-bottom: 8px;
    font-size: 13px;
    color: var(--ink-3);
    font-variant-numeric: tabular-nums;
  }
  .read {
    color: var(--ink);
  }
  .plot {
    position: relative;
    width: 100%;
  }
  .empty {
    position: absolute;
    left: 0;
    right: 0;
    top: 42%;
    transform: translateY(-50%);
    margin: 0;
    text-align: center;
    font-family: var(--serif);
    font-style: italic;
    font-size: 16px;
    color: var(--ink-3);
    pointer-events: none;
  }
  svg {
    display: block;
    overflow: visible;
  }
  .bar {
    fill: var(--chart-ink);
    transition: fill 0.15s;
  }
  .bar.neg {
    fill: var(--chart-neg);
  }
  .bar.now,
  .bar.hot {
    fill: var(--ai);
  }
  .bar.neg.now,
  .bar.neg.hot {
    fill: var(--nezumi);
  }
  .hit {
    fill: transparent;
  }
  .base {
    stroke: var(--line);
    stroke-width: 1;
    shape-rendering: crispEdges;
  }
  .target {
    stroke: var(--ink-3);
    stroke-width: 1;
    stroke-opacity: 0.6;
    shape-rendering: crispEdges;
  }
  .today {
    fill: var(--ink-2);
  }
  .tick {
    fill: var(--ink-3);
    font-size: 12px;
    font-family: var(--sans);
    font-variant-numeric: tabular-nums;
  }
  @media (prefers-reduced-motion: reduce) {
    .bar {
      transition: none;
    }
  }
</style>
