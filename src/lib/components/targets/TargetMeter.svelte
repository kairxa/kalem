<script lang="ts">
  import { t } from '../../i18n';
  import { binder } from '../../stores/binder.svelte';
  import { editorSession } from '../../stores/editorSession.svelte';
  import { project } from '../../stores/project.svelte';
  import { settings } from '../../stores/settings.svelte';
  import { sprint } from '../../stores/sprint.svelte';
  import { formatCount, stats } from '../../stores/stats.svelte';

  const uid = $props.id();
  const scene = $derived(editorSession.activeId ? (binder.find(editorSession.activeId)?.node ?? null) : null);
  const sprintActive = $derived(sprint.status !== 'idle');
  const progress = $derived(sprintActive ? sprint.progress : stats.sessionProgress);
</script>

{#if settings.showTargets && project.info}
  <div class="meter" data-testid="target-meter" role="group" aria-label={t('targets.meter')}>
    <button
      type="button"
      class="meter-btn"
      data-testid="target-meter-sprint-btn"
      aria-describedby="{uid}-hint"
      aria-haspopup="dialog"
      title={t('sprint.meterTooltip')}
      onclick={() => sprint.togglePopover('meter')}
    >
      <span class="r">
        {#if scene && scene.doc_type !== 'comic' && settings.showTargets}
          <b data-testid="meter-scene-count">{formatCount(stats.pick(scene.counts), stats.unit)}</b>
        {/if}
        <span data-testid="meter-session">
          {#if sprintActive}
            {sprint.pillText}
          {:else}
            {stats.sessionText}
          {/if}
        </span>
      </span>
      {#if progress !== null}
        <span class="bar" aria-hidden="true" style:--p={progress}></span>
      {/if}
    </button>
    <span class="visually-hidden" id="{uid}-hint">{t('sprint.meterTooltip')}</span>
  </div>
{/if}

<style>
  .meter {
    font-size: var(--ui-small, 12px);
    color: var(--ink-3);
    font-variant-numeric: tabular-nums;
  }
  .meter-btn {
    display: block;
    width: 100%;
    padding: 0;
    margin: 0;
    border: 0;
    background: transparent;
    color: inherit;
    font: inherit;
    text-align: left;
    cursor: pointer;
    border-radius: var(--radius-sm);
    transition: color 0.15s var(--ease);
  }
  .meter-btn:hover {
    color: var(--ink-2);
  }
  .meter-btn:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 4px;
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
    white-space: nowrap;
  }
  .bar {
    display: block;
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
    .meter-btn,
    .bar::after {
      transition: none;
    }
  }
</style>
