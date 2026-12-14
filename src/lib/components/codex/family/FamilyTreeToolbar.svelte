<script lang="ts">
  import type { FamilyCluster, FamilyGraph } from '../../../codex/family-layout';
  import { t } from '../../../i18n';
  import { mobile } from '../../../mobile/hooks.svelte';
  import { formatNumber } from '../../../stores/stats.svelte';
  import Icon from '../../ui/Icon.svelte';

  interface Props {
    graph: FamilyGraph;
    characterCount: number;
    activeCluster: FamilyCluster | null;
    mode: 'canvas' | 'list';
    overviewAll: boolean;
    trayOpen: boolean;
    zoom: number;
    onSelectCluster: (clusterId: string) => void;
    onToggleFitAll: () => void;
    onOpenLinkModal: () => void;
    onToggleTray: () => void;
    onStepZoom: (delta: number) => void;
    onFitCluster: () => void;
    onSetMode: (mode: 'canvas' | 'list') => void;
  }

  let {
    graph,
    characterCount,
    activeCluster,
    mode,
    overviewAll,
    trayOpen,
    zoom,
    onSelectCluster,
    onToggleFitAll,
    onOpenLinkModal,
    onToggleTray,
    onStepZoom,
    onFitCluster,
    onSetMode,
  }: Props = $props();
</script>

<div class="ft-bar" role="toolbar" aria-label={t('familyTree.title')}>
  <div class="ft-bar-left">
    {#if graph.clusters.length > 0}
      <div class="cluster-pills" role="group" aria-label={t('familyTree.title')}>
        {#each graph.clusters as cl (cl.id)}
          <button
            type="button"
            class="pill"
            data-testid="ft-cluster-pill"
            data-cluster-id={cl.id}
            aria-pressed={!overviewAll && activeCluster?.id === cl.id}
            onclick={() => onSelectCluster(cl.id)}
          >
            <span>{cl.name}</span>
            <span class="pill-n">{formatNumber(cl.memberIds.length)}</span>
          </button>
        {/each}
        {#if graph.clusters.length > 1}
          <span class="pill-sep" aria-hidden="true"></span>
          <button
            type="button"
            class="pill fit-pill"
            data-testid="ft-fit-all"
            aria-pressed={overviewAll}
            onclick={onToggleFitAll}
          >
            {t('familyTree.fitAll')}
          </button>
        {/if}
      </div>
    {/if}
  </div>

  <div class="ft-bar-right">
    {#if characterCount >= 2}
      <button type="button" class="tool-btn" data-testid="ft-link-open" onclick={onOpenLinkModal}>
        <Icon name="link" size={13} />
        <span>{t('familyTree.linkRelative')}</span>
      </button>
    {/if}

    {#if graph.unlinked.length > 0}
      <button
        type="button"
        class="tool-btn"
        data-testid="ft-unlinked-toggle"
        aria-expanded={trayOpen}
        onclick={onToggleTray}
      >
        <Icon name="person" size={13} />
        <span>{t('familyTree.unlinkedCount', { n: formatNumber(graph.unlinked.length) })}</span>
      </button>
    {/if}

    {#if mode === 'canvas' && !overviewAll && activeCluster && !mobile.isPhone}
      <div class="zoom-group" role="group" aria-label={t('familyTree.zoomGroup')}>
        <button
          type="button"
          class="icon-btn"
          data-testid="ft-zoom-out"
          aria-label={t('familyTree.zoomOut')}
          title={t('familyTree.zoomOut')}
          onclick={() => onStepZoom(-0.14)}
        >−</button>
        <button
          type="button"
          class="zoom-readout"
          data-testid="ft-zoom-reset"
          title={t('familyTree.fitCluster')}
          onclick={onFitCluster}
        >{Math.round(zoom * 100)}%</button>
        <button
          type="button"
          class="icon-btn"
          data-testid="ft-zoom-in"
          aria-label={t('familyTree.zoomIn')}
          title={t('familyTree.zoomIn')}
          onclick={() => onStepZoom(0.14)}
        >+</button>
      </div>
    {/if}

    <div class="seg" role="group" aria-label={t('familyTree.title')}>
      <button
        type="button"
        class="seg-btn"
        data-testid="ft-mode-canvas"
        aria-pressed={mode === 'canvas'}
        aria-label={t('familyTree.viewCanvas')}
        title={t('familyTree.viewCanvas')}
        onclick={() => onSetMode('canvas')}
      >
        <Icon name="family" size={14} />
      </button>
      <button
        type="button"
        class="seg-btn"
        data-testid="ft-mode-list"
        aria-pressed={mode === 'list'}
        aria-label={t('familyTree.viewList')}
        title={t('familyTree.viewList')}
        onclick={() => onSetMode('list')}
      >
        <Icon name="list" size={14} />
      </button>
    </div>
  </div>
</div>

{#if graph.issues.length > 0}
  <div class="issue-strip" role="status" data-testid="ft-issues">
    {#each graph.issues as issue, i (issue.kind + i)}
      <p class="issue-line">
        {issue.kind === 'cycle'
          ? t('familyTree.issueCycle', { detail: issue.detail })
          : t('familyTree.issueConflict', { detail: issue.detail })}
      </p>
    {/each}
  </div>
{/if}

<style>
  .ft-bar {
    display: flex;
    align-items: center;
    justify-content: flex-start;
    gap: 10px 14px;
    flex-wrap: wrap;
    padding: 8px var(--room-x-end) 8px var(--room-x);
    border-bottom: 1px solid var(--line-soft);
    background: var(--bg);
    flex-shrink: 0;
  }
  .ft-bar-left:empty {
    display: none;
  }
  .ft-bar-left,
  .ft-bar-right {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
    min-width: 0;
  }
  .cluster-pills {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-wrap: wrap;
  }
  .pill-sep {
    width: 1px;
    height: 18px;
    background: var(--line);
    margin: 0 2px;
    flex-shrink: 0;
  }
  .pill {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: 30px;
    padding: 0 11px;
    border-radius: var(--radius-pill);
    border: 1px solid var(--line);
    background: var(--bg-raise);
    color: var(--ink-2);
    font-size: 12.5px;
    font-weight: 500;
    cursor: pointer;
    transition: border-color 0.15s var(--ease), color 0.15s var(--ease), background 0.15s var(--ease);
  }
  .pill:hover {
    color: var(--ink);
    border-color: var(--ink-3);
  }
  .pill:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 2px;
  }
  .pill[aria-pressed='true'] {
    border-color: var(--ink-3);
    color: var(--ink);
    background: var(--bg-hover);
  }
  .pill-n {
    font-size: 11px;
    color: var(--ink-3);
    font-variant-numeric: tabular-nums;
  }
  .tool-btn {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: 30px;
    padding: 0 11px;
    border-radius: var(--radius-btn);
    border: 1px solid var(--line);
    background: var(--bg-raise);
    color: var(--ink-2);
    font-size: 12.5px;
    cursor: pointer;
    transition: border-color 0.15s var(--ease), color 0.15s var(--ease), background 0.15s var(--ease);
  }
  .tool-btn:hover {
    color: var(--ink);
    border-color: var(--ink-3);
  }
  .tool-btn:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 2px;
  }
  .tool-btn[aria-expanded='true'] {
    border-color: var(--ink-3);
    background: var(--bg-hover);
    color: var(--ink);
  }
  .zoom-group {
    display: inline-flex;
    align-items: center;
    border: 1px solid var(--line);
    border-radius: var(--radius-btn);
    background: var(--bg-raise);
    overflow: hidden;
  }
  .zoom-readout {
    height: 28px;
    min-width: 44px;
    padding: 0 6px;
    border: 0;
    border-left: 1px solid var(--line-soft);
    border-right: 1px solid var(--line-soft);
    background: transparent;
    color: var(--ink-2);
    font-size: 11.5px;
    font-variant-numeric: tabular-nums;
    cursor: pointer;
  }
  .zoom-readout:hover {
    color: var(--ink);
  }
  .zoom-readout:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: -2px;
  }
  .seg {
    display: inline-flex;
    border: 1px solid var(--line);
    border-radius: var(--radius-btn);
    background: var(--bg-raise);
    padding: 2px;
    gap: 2px;
  }
  .seg-btn {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 26px;
    height: 24px;
    border: 0;
    border-radius: var(--radius-sm);
    background: transparent;
    color: var(--ink-3);
    cursor: pointer;
  }
  .seg-btn[aria-pressed='true'] {
    background: var(--bg-hover);
    color: var(--ink);
  }
  .seg-btn:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 1px;
  }
  .issue-strip {
    padding: 8px 24px;
    border-bottom: 1px solid var(--line-soft);
    background: color-mix(in oklch, var(--kuchiba) 10%, var(--bg));
    color: var(--ink);
    font-size: 12.5px;
  }
  .issue-line {
    margin: 0;
  }
</style>
