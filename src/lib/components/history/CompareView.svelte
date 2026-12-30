<script lang="ts">
  import type { Snippet } from 'svelte';
  import { t } from '../../i18n';
  import type { CountUnit, Diff, DiffGranularity } from '../../ipc';
  import { cleanDiffOps, paragraphRows } from '../../stores/history';
  import type { CompareLayout } from '../../stores/history.svelte';
  import { countText, formatNumber } from '../../stores/stats.svelte';
  import Icon from '../ui/Icon.svelte';
  import DiffText from './DiffText.svelte';

  let {
    diff,
    layout,
    granularity,
    unit,
    oldLabel,
    newLabel,
    fadeKey,
    testid = 'compare-view',
    sumLead,
    sameText,
    onlayout,
    ongranularity,
    actions,
  }: {
    diff: Diff;
    layout: CompareLayout;
    granularity: DiffGranularity;
    unit: CountUnit;
    oldLabel: string;
    newLabel: string;
    fadeKey: string | null;
    testid?: string;
    sumLead?: string;
    sameText?: string;
    onlayout: (layout: CompareLayout) => void;
    ongranularity: (g: DiffGranularity) => void;
    actions?: Snippet;
  } = $props();

  const uid = $props.id();
  const added = $derived(countText(`+${formatNumber(diff.inserted[unit])}`, diff.inserted[unit] === 1, unit));
  const removed = $derived(countText(`\u2212${formatNumber(diff.deleted[unit])}`, diff.deleted[unit] === 1, unit));
  const same = $derived(diff.ops.every((op) => op.kind === 'equal'));
  const both = $derived(!diff.inserted[unit] && !diff.deleted[unit]);
  const cleanOps = $derived(cleanDiffOps(diff.ops));
  const rows = $derived(layout === 'side' ? paragraphRows(cleanOps, { cleaned: true }) : []);

  let wordBtn = $state<HTMLButtonElement>();
  let charBtn = $state<HTMLButtonElement>();

  $effect(() => {
    const g = granularity;
    const active = document.activeElement;
    if (g === 'word' && active === charBtn) wordBtn?.focus();
    else if (g === 'char' && active === wordBtn) charBtn?.focus();
  });

  function chooseGranularity(next: DiffGranularity) {
    if (granularity !== next) ongranularity(next);
  }

  function onGranKey(e: KeyboardEvent, current: DiffGranularity) {
    if (e.key !== 'ArrowLeft' && e.key !== 'ArrowRight' && e.key !== 'ArrowUp' && e.key !== 'ArrowDown') return;
    e.preventDefault();
    const next: DiffGranularity = current === 'word' ? 'char' : 'word';
    chooseGranularity(next);
    (next === 'word' ? wordBtn : charBtn)?.focus();
  }
</script>

{#key fadeKey}
  <section class="compare" data-testid={testid} data-layout={layout} data-granularity={granularity} aria-label={t('compare.title')}>
    <header class="bar">
      <p class="sum" id="{uid}-sum">
        {#if same}
          {sameText ?? t('compare.same')}
        {:else}
          {#if sumLead}<span class="lead" data-testid="compare-lead">{sumLead}</span>{/if}
          {#if both || diff.inserted[unit]}<span class="plus" data-testid="compare-added">{added}</span>{/if}
          {#if both || diff.deleted[unit]}<span class="minus" data-testid="compare-removed">{removed}</span>{/if}
        {/if}
      </p>
      <div class="switches">
        <button
          class="sw"
          data-testid="compare-layout"
          aria-pressed={layout === 'side'}
          title={t('compare.sideBySide')}
          onclick={() => onlayout(layout === 'side' ? 'inline' : 'side')}
        >
          <Icon name="columns" size={13} />{t('compare.sideBySide')}
        </button>
        <div
          class="gran"
          role="radiogroup"
          aria-label={t('compare.granularity')}
          title={t('compare.byCharsHint')}
          data-testid="compare-granularity"
        >
          <button
            type="button"
            class="gran-opt"
            role="radio"
            data-testid="compare-granularity-word"
            aria-checked={granularity === 'word'}
            tabindex={granularity === 'word' ? 0 : -1}
            bind:this={wordBtn}
            onclick={() => chooseGranularity('word')}
            onkeydown={(e) => onGranKey(e, 'word')}
          >{t('compare.words')}</button>
          <button
            type="button"
            class="gran-opt"
            role="radio"
            data-testid="compare-granularity-char"
            aria-checked={granularity === 'char'}
            tabindex={granularity === 'char' ? 0 : -1}
            bind:this={charBtn}
            onclick={() => chooseGranularity('char')}
            onkeydown={(e) => onGranKey(e, 'char')}
          >{t('compare.letters')}</button>
        </div>
        {@render actions?.()}
      </div>
    </header>
    {#if layout === 'side'}
      <div class="cols">
        <h3 class="label-caps">{oldLabel}</h3>
        <h3 class="label-caps">{newLabel}</h3>
        {#each rows as row, i (i)}
          <div class="cell"><DiffText ops={row} side="old" /></div>
          <div class="cell"><DiffText ops={row} side="new" /></div>
        {/each}
      </div>
    {:else}
      <div class="inline">
        <DiffText ops={cleanOps} />
      </div>
    {/if}
  </section>
{/key}

<style>
  .compare {
    container-type: inline-size;
    animation: compare-in 0.22s var(--ease);
  }
  @keyframes compare-in {
    from {
      opacity: 0;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .compare {
      animation: none;
    }
  }
  .bar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 10px 18px;
    padding-bottom: 14px;
    margin-bottom: 22px;
    border-bottom: 1px solid var(--line-soft);
  }
  .sum {
    margin: 0;
    display: flex;
    gap: 14px;
    font-size: 13px;
    color: var(--ink-2);
    font-variant-numeric: tabular-nums;
  }
  .lead {
    margin-right: -6px;
    color: var(--ink-3);
  }
  .plus {
    background: var(--ins-bg);
    color: var(--ink);
    padding: 0 5px;
    border-radius: 2px;
    text-decoration: underline 1px var(--ins-line);
    text-underline-offset: 3px;
  }
  .minus {
    background: color-mix(in oklch, var(--del-ink) 16%, transparent);
    color: var(--ink-2);
    padding: 0 5px;
    border-radius: 2px;
  }
  .switches {
    display: flex;
    gap: 6px;
    align-items: center;
    flex-wrap: wrap;
  }
  .sw {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 3px 10px;
    border: 1px solid var(--line);
    border-radius: var(--radius-btn);
    font-size: 12px;
    color: var(--ink-3);
    transition:
      color 0.15s,
      border-color 0.15s,
      background-color 0.15s;
  }
  .sw:hover {
    color: var(--ink-2);
    border-color: var(--ink-3);
    background: var(--bg-raise);
  }
  .sw[aria-pressed='true'] {
    color: var(--ink);
    border-color: color-mix(in oklch, var(--akari) 48%, var(--line));
    background: var(--bg-raise);
  }
  .gran {
    display: inline-flex;
    align-items: center;
    padding: 2px;
    border: 1px solid var(--line);
    border-radius: var(--radius-btn);
    font-size: 12px;
  }
  .gran-opt {
    padding: 1px 9px;
    border-radius: var(--radius-sm);
    font-size: 12px;
    color: var(--ink-3);
    transition:
      color 0.15s,
      background-color 0.15s;
  }
  .gran-opt:hover {
    color: var(--ink-2);
  }
  .gran-opt[aria-checked='true'] {
    background: var(--bg-raise);
    color: var(--ink);
  }
  .gran-opt:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 1px;
  }
  .inline {
    max-width: var(--text-w);
  }
  .cols {
    position: relative;
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
    column-gap: 40px;
    row-gap: calc(16px * var(--prose-leading));
    align-items: start;
  }
  .cols::before {
    content: '';
    position: absolute;
    top: 0;
    bottom: 0;
    left: 50%;
    border-left: 1px solid var(--line-soft);
  }
  .cols h3 {
    margin: 0 0 calc(12px - 16px * var(--prose-leading));
    font-weight: 400;
  }
  .cell {
    min-width: 0;
  }
  .cols :global(.diff) {
    font-size: 16px;
  }
  @container (max-width: 620px) {
    .cols {
      column-gap: 24px;
    }
  }
</style>
