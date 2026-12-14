<script lang="ts">
  import type { FamilyCluster } from '../../../codex/family-layout';
  import { t } from '../../../i18n';
  import { formatNumber } from '../../../stores/stats.svelte';
  import CodexPortrait from '../CodexPortrait.svelte';

  interface Props {
    clusters: readonly FamilyCluster[];
    onSelectCluster: (clusterId: string) => void;
  }

  let { clusters, onSelectCluster }: Props = $props();
</script>

<div class="overview-stage" data-testid="ft-overview">
  <div class="overview-grid">
    {#each clusters as cl (cl.id)}
      <button
        type="button"
        class="cluster-block"
        data-testid="ft-cluster-block"
        data-cluster-id={cl.id}
        onclick={() => onSelectCluster(cl.id)}
      >
        <div class="cb-head">
          <h2 class="cb-name"><i class="cb-dot" aria-hidden="true"></i>{cl.name}</h2>
          <span class="cb-count">{t('familyTree.membersCount', { n: formatNumber(cl.memberIds.length) })}</span>
        </div>
        <div class="cb-meta">{t('familyTree.gensCount', { n: formatNumber(cl.generationCount) })}</div>
        <div class="cb-avatars">
          {#each cl.cards.slice(0, 5) as card (card.entry.id)}
            <span class="cb-av" title={card.entry.title}>
              <CodexPortrait entry={card.entry} size="sm" />
            </span>
          {/each}
          {#if cl.memberIds.length > 5}
            <span class="cb-more" aria-hidden="true">+{formatNumber(cl.memberIds.length - 5)}</span>
          {/if}
        </div>
        <p class="cb-names">
          {cl.previewNames.join(' · ')}{#if cl.memberIds.length > cl.previewNames.length} · +{formatNumber(cl.memberIds.length - cl.previewNames.length)}{/if}
        </p>
        <span class="cb-cta">{t('familyTree.clickToFocusClan')} →</span>
      </button>
    {/each}
  </div>
</div>

<style>
  .overview-stage {
    flex: 1 1 auto;
    overflow-y: auto;
    padding: 24px;
  }
  .overview-grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(260px, 1fr));
    gap: 16px;
    max-width: 1060px;
    margin: 0 auto;
  }
  .cluster-block {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 8px;
    padding: 16px 18px;
    border-radius: var(--radius-card);
    border: 1px solid var(--line-soft);
    background: var(--bg-raise);
    color: var(--ink);
    text-align: left;
    cursor: pointer;
    transition: border-color 0.15s var(--ease), transform 0.15s var(--ease);
  }
  .cluster-block:hover {
    border-color: var(--ink-3);
  }
  .cluster-block:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 2px;
  }
  .cb-head {
    width: 100%;
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 8px;
    padding-bottom: 8px;
    border-bottom: 1px solid var(--line-soft);
  }
  .cb-name {
    margin: 0;
    display: inline-flex;
    align-items: center;
    gap: 7px;
    font-family: var(--serif);
    font-size: 18px;
    font-weight: 500;
  }
  .cb-dot {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: var(--kaki);
    flex: none;
  }
  .cb-count,
  .cb-meta {
    font-size: 12px;
    color: var(--ink-3);
  }
  .cb-avatars {
    display: flex;
    align-items: center;
    gap: 6px;
    margin-top: 4px;
  }
  .cb-av {
    display: inline-flex;
  }
  .cb-more {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    height: 28px;
    min-width: 28px;
    padding: 0 7px;
    border-radius: 999px;
    border: 1px solid var(--line);
    background: var(--bg);
    color: var(--ink-2);
    font-size: 11px;
    font-weight: 500;
    font-variant-numeric: tabular-nums;
  }
  .cb-names {
    margin: 2px 0 0;
    font-size: 12.5px;
    color: var(--ink-2);
    line-height: 1.45;
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }
  .cb-cta {
    margin-top: auto;
    padding-top: 6px;
    font-size: 12px;
    font-weight: 500;
    color: var(--ink-2);
    transition: color 0.15s var(--ease);
  }
  .cluster-block:hover .cb-cta {
    color: var(--ink);
  }
</style>
