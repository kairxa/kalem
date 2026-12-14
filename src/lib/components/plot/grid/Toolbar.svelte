<script lang="ts">
  import { t } from '../../../i18n';
  import type { PlotOrder } from '../../../plot/grid';
  import Icon from '../../ui/Icon.svelte';

  let {
    order,
    synopses,
    onorder,
    onaddplotline,
    onaddcolumn,
    onsynopses,
    ontimeline,
    overviewOpen = null,
    overviewMode = 'overview',
    onoverview,
    bare = false,
  }: {
    order: PlotOrder;
    synopses: boolean;
    onorder: (order: PlotOrder) => void;
    onaddplotline: () => void;
    onaddcolumn: () => void;
    onsynopses: () => void;
    ontimeline: () => void;
    overviewOpen?: boolean | null;
    overviewMode?: 'overview' | 'pacing';
    onoverview?: () => void;
    bare?: boolean;
  } = $props();

  const uid = $props.id();
  const ORDERS: PlotOrder[] = ['manuscript', 'story'];
  const story = $derived(order === 'story');

  function onOrderKey(e: KeyboardEvent, i: number) {
    if (e.key !== 'ArrowLeft' && e.key !== 'ArrowRight') return;
    e.preventDefault();
    const next = ORDERS[(i + (e.key === 'ArrowRight' ? 1 : -1) + ORDERS.length) % ORDERS.length];
    onorder(next);
    requestAnimationFrame(() => document.querySelector<HTMLElement>(`[data-testid="plot-order-${next}"]`)?.focus());
  }
</script>

<div class="tools" role="toolbar" aria-label={t('plot.toolbar')} data-testid="plot-toolbar" data-bare={bare ? 'true' : undefined}>
  {#if bare}
    <div class="right">
      <button class="tool" data-testid="plot-add-plotline" aria-label={t('plot.addPlotlineLabel')} data-tip={t('plot.addPlotlineTip')} onclick={onaddplotline}><Icon name="plus" size={12} />{t('plot.addPlotline')}</button>
    </div>
  {:else}
    <div class="left">
      <div class="order" role="radiogroup" aria-labelledby="{uid}-order" data-testid="plot-order">
        <span class="lbl" id="{uid}-order">{t('plot.orderLabel')}</span>
        {#each ORDERS as o, i (o)}
          <button
            class="opt"
            role="radio"
            aria-checked={order === o}
            tabindex={order === o ? 0 : -1}
            data-testid="plot-order-{o}"
            data-tip={t(o === 'manuscript' ? 'plot.order.manuscriptTip' : 'plot.order.storyTip')}
            onclick={() => onorder(o)}
            onkeydown={(e) => onOrderKey(e, i)}
          >
            {t(o === 'manuscript' ? 'plot.order.manuscript' : 'plot.order.story')}
          </button>
        {/each}
      </div>
    </div>
    <div class="right">
      <button class="tool" aria-pressed={synopses} data-testid="plot-synopses" data-tip={t('plot.synopsesTip')} onclick={onsynopses}>
        <span class="syn" aria-hidden="true"><i></i><i></i></span>{t('plot.synopses')}
      </button>
      <span class="sep" aria-hidden="true"></span>
      <button class="tool" data-testid="plot-add-plotline" aria-label={t('plot.addPlotlineLabel')} data-tip={t('plot.addPlotlineTip')} onclick={onaddplotline}><Icon name="plus" size={12} />{t('plot.addPlotline')}</button>
      <span class="sep" aria-hidden="true"></span>
      {#if story}
        <button class="tool link" data-testid="plot-open-timeline" data-tip={t('plot.timelineTip')} onclick={ontimeline}>{t('plot.openTimeline')}</button>
      {:else}
        <button class="tool" data-testid="plot-add-column" aria-label={t('plot.addColumnLabel')} data-tip={t('plot.addColumnTip')} onclick={onaddcolumn}><Icon name="plus" size={12} />{t('plot.addColumn')}</button>
      {/if}
      {#if onoverview && overviewOpen !== null}
        {@const hideKey = overviewMode === 'pacing' ? 'plot.margin.pacingHide' : 'plot.margin.overviewHide'}
        {@const showKey = overviewMode === 'pacing' ? 'plot.margin.pacingShow' : 'plot.margin.overviewShow'}
        {@const labelKey = overviewMode === 'pacing' ? 'plot.pacing' : 'plot.margin.overviewToggle'}
        <span class="sep" aria-hidden="true"></span>
        <button
          class="tool"
          aria-pressed={overviewOpen}
          data-testid="plot-overview-toggle"
          data-tip={overviewOpen ? t(hideKey) : t(showKey)}
          onclick={onoverview}
        >
          <Icon name="aside" size={13} />{t(labelKey)}
        </button>
      {/if}
    </div>
  {/if}
</div>

<style>
  .tools {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 6px 18px;
    margin-top: 12px;
    padding-top: 8px;
    border-top: 1px solid var(--line-soft);
    font-size: 13px;
    color: var(--ink-3);
  }
  .tools[data-bare] {
    justify-content: flex-end;
  }
  .left,
  .right {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 6px 14px;
  }
  .order {
    display: inline-flex;
    align-items: center;
    gap: 14px;
  }
  .lbl {
    margin-right: -6px;
    font-family: var(--serif);
    font-style: italic;
    font-size: 13.5px;
    color: var(--ink-3);
  }
  .opt,
  .tool {
    position: relative;
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 2px 0 4px;
    font-size: 13px;
    white-space: nowrap;
    transition: color 0.16s var(--ease);
  }
  .opt {
    color: var(--ink-3);
  }
  .opt + .opt::before {
    content: '·';
    position: absolute;
    left: -9px;
    color: var(--ink-3);
    pointer-events: none;
  }
  .opt:hover {
    color: var(--ink-2);
  }
  .opt[aria-checked='true'] {
    color: var(--ink);
  }
  .opt[aria-checked='true']::after,
  .tool[aria-pressed='true']::after {
    content: '';
    position: absolute;
    left: 0;
    right: 0;
    bottom: 0;
    height: 1.5px;
    background: var(--akari);
  }
  .tool {
    color: var(--ink-2);
  }
  .tool:hover,
  .tool[aria-pressed='true'] {
    color: var(--ink);
  }
  .tool :global(svg) {
    color: var(--ink-3);
    transition: color 0.16s var(--ease);
  }
  .tool:hover :global(svg) {
    color: var(--akari);
  }
  .tool.link {
    font-family: var(--serif);
    font-style: italic;
    font-size: 14px;
    color: var(--akari);
    padding-bottom: 1px;
    border-bottom: 1px solid color-mix(in oklch, var(--akari) 45%, transparent);
  }
  .tool.link:hover {
    color: var(--ink);
    border-bottom-color: var(--ink);
  }
  .syn {
    display: inline-flex;
    flex-direction: column;
    gap: 2.5px;
    width: 12px;
  }
  .syn i {
    display: block;
    height: 1.25px;
    background: var(--ink-3);
    transition: background-color 0.16s var(--ease);
  }
  .syn i:last-child {
    width: 8px;
  }
  .tool[aria-pressed='true'] .syn i {
    background: var(--akari);
  }
  .sep {
    width: 1px;
    height: 12px;
    background: var(--line-soft);
  }
  .opt:focus-visible,
  .tool:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 3px;
    border-radius: 2px;
  }
  :global(:is([data-platform='android'], [data-platform='ios'])) .opt,
  :global(:is([data-platform='android'], [data-platform='ios'])) .tool {
    min-height: 44px;
    min-width: 44px;
    justify-content: center;
    padding-top: 0;
    padding-bottom: 0;
  }
  :global(:is([data-platform='android'], [data-platform='ios'])) .order {
    gap: 0;
  }
  :global(:is([data-platform='android'], [data-platform='ios'])) .lbl {
    margin-right: 8px;
  }
  :global(:is([data-platform='android'], [data-platform='ios'])) .opt + .opt {
    margin-left: 20px;
  }
  :global(:is([data-platform='android'], [data-platform='ios'])) .opt + .opt::before {
    left: -10px;
    transform: translateX(-50%);
  }
  :global(:is([data-platform='android'], [data-platform='ios'])) .opt:first-of-type {
    justify-content: flex-end;
  }
  :global(:is([data-platform='android'], [data-platform='ios'])) .opt:last-of-type {
    justify-content: flex-start;
  }
  :global(:is([data-platform='android'], [data-platform='ios'])) .right {
    column-gap: 0;
  }
  :global(:is([data-platform='android'], [data-platform='ios'])) .sep {
    margin-inline: 8px;
  }
  :global(:is([data-platform='android'], [data-platform='ios'])) .opt[aria-checked='true']::after,
  :global(:is([data-platform='android'], [data-platform='ios'])) .tool[aria-pressed='true']::after {
    bottom: 9px;
  }
  :global(:is([data-platform='android'], [data-platform='ios'])) .tool.link {
    border-bottom: 0;
    text-decoration: underline;
    text-decoration-color: color-mix(in oklch, var(--akari) 45%, transparent);
    text-underline-offset: 4px;
  }
  @media (prefers-reduced-motion: reduce) {
    .opt,
    .tool,
    .tool :global(svg),
    .syn i {
      transition: none;
    }
  }
</style>
