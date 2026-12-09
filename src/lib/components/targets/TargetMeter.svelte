<script lang="ts">
  import { t } from '../../i18n';
  import { binder } from '../../stores/binder.svelte';
  import { editorSession } from '../../stores/editorSession.svelte';
  import { project } from '../../stores/project.svelte';
  import { settings } from '../../stores/settings.svelte';
  import { formatCount, stats } from '../../stores/stats.svelte';
  import { ui } from '../../stores/ui.svelte';

  const scene = $derived(editorSession.activeId ? (binder.find(editorSession.activeId)?.node ?? null) : null);
  const progress = $derived(stats.sessionProgress);
</script>

{#if settings.showTargets && project.info}
  <div class="meter" data-testid="target-meter" role="group" aria-label={t('targets.meter')}>
    <div class="r">
      {#if scene?.doc_type === 'comic' && ui.comicPageBudget}
        <b data-testid="meter-comic-pages">{t('storyboard.pageCount', { done: ui.comicPageBudget.pages, target: ui.comicPageBudget.target })}</b>
      {:else if scene}
        <b data-testid="meter-scene-count">{formatCount(stats.pick(scene.counts), stats.unit)}</b>
      {/if}
      <span data-testid="meter-session">{stats.sessionText}</span>
    </div>
    {#if progress !== null}
      <div class="bar" aria-hidden="true" style:--p={progress}></div>
    {/if}
  </div>
{/if}

<style>
  .meter {
    font-size: var(--ui-small, 12px);
    color: var(--ink-3);
    font-variant-numeric: tabular-nums;
  }
  .r {
    display: flex;
    justify-content: space-between;
    align-items: baseline;
    gap: 12px;
  }
  .r b {
    font-weight: 400;
    color: var(--ink-2);
    font-size: 14px;
  }
  .r span {
    margin-left: auto;
  }
  .bar {
    height: 1px;
    background: var(--line);
    margin-top: 8px;
    position: relative;
  }
  .bar::after {
    content: '';
    position: absolute;
    left: 0;
    top: -0.5px;
    height: 2px;
    width: calc(var(--p) * 100%);
    background: var(--akari);
    border-radius: 1px;
    transition: width 0.4s var(--ease);
  }
  @media (prefers-reduced-motion: reduce) {
    .bar::after {
      transition: none;
    }
  }
</style>
