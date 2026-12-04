<script lang="ts">
  import { t } from '../../i18n';
  import { binder } from '../../stores/binder.svelte';
  import { editorSession } from '../../stores/editorSession.svelte';
  import { project } from '../../stores/project.svelte';
  import { settings } from '../../stores/settings.svelte';
  import { formatCount, formatNumber, stats } from '../../stores/stats.svelte';
  import { manuscriptPosition } from '../../stores/tree';
  import { revealScene } from '../binder/reveal';
  import SpineBeats from '../plot/SpineBeats.svelte';

  const progress = $derived(stats.projectProgress);
  const label = $derived(
    stats.projectTarget
      ? t('targets.projectProgress', { done: formatNumber(stats.projectCount), target: formatNumber(stats.projectTarget) })
      : formatCount(stats.projectCount, stats.unit),
  );

  const scene = $derived.by(() => {
    const id = editorSession.activeId;
    const tree = binder.tree;
    if (!id || !tree) return null;
    const at = manuscriptPosition(tree, id, stats.unit);
    if (at === null) return null;
    const title = binder.find(id)?.node.title ?? '';
    return { id, at, title, percent: `${formatNumber(Math.round(at * 100))} %` };
  });
</script>

{#if settings.showTargets && project.info}
  <div class="sp-progress" data-testid="spine-progress" role="group" aria-label={label} title={label}>
    <span class="total" aria-hidden="true">{formatNumber(stats.projectCount)}</span>
    <div class="sp-track" data-testid="spine-track">
      {#if progress !== null}
        <div class="sp-fill" style:--p={progress}></div>
      {/if}
      <SpineBeats bookmarkAt={scene?.at ?? null} />
      {#if scene}
        <button
          class="sp-mark"
          data-testid="spine-bookmark"
          data-at={scene.at.toFixed(3)}
          style:--at={scene.at}
          aria-label={t('spine.position', { title: scene.title, percent: scene.percent })}
          title={t('spine.reveal', { title: scene.title })}
          onclick={() => void revealScene(scene.id)}
        ></button>
      {/if}
    </div>
  </div>
{/if}

<style>
  .sp-progress {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 14px;
    margin-top: 10px;
  }
  .total {
    writing-mode: vertical-rl;
    transform: rotate(180deg);
    font-family: var(--serif);
    font-size: 12px;
    letter-spacing: 0.06em;
    color: var(--ink-3);
    font-variant-numeric: tabular-nums;
  }
  .sp-track {
    width: 1px;
    height: 96px;
    background: var(--line);
    position: relative;
  }
  .sp-fill {
    position: absolute;
    inset: 0;
  }
  .sp-fill::after {
    content: '';
    position: absolute;
    left: -0.5px;
    width: 2px;
    border-radius: 1px;
    bottom: 0;
    height: calc(var(--p) * 100%);
    background: var(--akari);
    transition: height 0.4s var(--ease);
  }
  .sp-mark {
    position: absolute;
    z-index: 2;
    left: 50%;
    bottom: calc(var(--at) * 100%);
    width: 22px;
    height: 12px;
    transform: translate(-50%, 50%);
    border-radius: 3px;
    transition: bottom 0.4s var(--ease);
  }
  .sp-mark::before {
    content: '';
    position: absolute;
    left: 6px;
    right: 6px;
    top: 5px;
    height: 2px;
    border-radius: 1px;
    background: var(--akari);
    box-shadow: 0 0 0 2px var(--bg-rail);
    transition: left 0.2s var(--ease), right 0.2s var(--ease);
  }
  .sp-mark:hover::before,
  .sp-mark:focus-visible::before {
    left: 4px;
    right: 4px;
  }
  .sp-mark:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
  }
  @media (prefers-reduced-motion: reduce) {
    .sp-fill::after,
    .sp-mark,
    .sp-mark::before {
      transition: none;
    }
  }
</style>
