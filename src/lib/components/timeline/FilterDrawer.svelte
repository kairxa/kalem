<script lang="ts">
  import { onMount } from 'svelte';
  import { t } from '../../i18n';
  import type { PlotlineDef } from '../../ipc/types/PlotlineDef';
  import type { TimelineSnapshot } from '../../ipc/types/TimelineSnapshot';
  import { timeline } from '../../stores/timeline.svelte';
  import { isFiltered } from '../../timeline/layout';
  import { shortName, sourceName } from '../../timeline/text';

  let { snap, plotlines, onclose }: { snap: TimelineSnapshot; plotlines: readonly PlotlineDef[]; onclose: () => void } = $props();
  const uid = $props.id();
  let input = $state<HTMLInputElement | null>(null);
  const people = $derived.by(() => {
    const seen = new Map<string, string>();
    for (const i of snap.items) for (const c of i.cast) seen.set(c.entry ?? c.name, c.name);
    for (const l of snap.lives) seen.set(l.entry, l.name);
    return [...seen.entries()];
  });
  const f = $derived(timeline.filter);

  onMount(() => input?.focus());

  function toggle(list: string[], v: string): string[] {
    return list.includes(v) ? list.filter((x) => x !== v) : [...list, v];
  }

  function keys(e: KeyboardEvent) {
    if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      onclose();
    }
  }
</script>

<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<section class="sub-drawer" aria-labelledby="{uid}-h" data-testid="timeline-filter" onkeydown={keys}>
  <h2 class="vh" id="{uid}-h">{t('timeline.filter.title')}</h2>
  <div class="line">
    <label class="vh" for="{uid}-q">{t('timeline.filter.search')}</label>
    <input id="{uid}-q" type="search" bind:this={input} placeholder={t('timeline.filter.search')} data-testid="timeline-filter-text" value={f.text} oninput={(e) => timeline.setFilter({ text: e.currentTarget.value })} />
    <label class="tick"><input type="checkbox" data-testid="timeline-filter-continuity" checked={f.continuity} onchange={(e) => timeline.setFilter({ continuity: e.currentTarget.checked })} />{t('timeline.filter.continuity')}</label>
    {#if isFiltered(f)}
      <button type="button" class="act" data-testid="timeline-filter-clear" onclick={() => timeline.clearFilter()}>{t('timeline.clearFilter')}</button>
    {/if}
    <button type="button" class="act" onclick={onclose}>{t('timeline.done')}</button>
  </div>
  <div class="groups">
    <div class="grp" role="group" aria-labelledby="{uid}-pl">
      <span class="lab" id="{uid}-pl">{t('timeline.ledger.plotlines')}</span>
      {#each plotlines as p (p.id)}
        <button type="button" class="chip" aria-pressed={f.plotlines.includes(p.id)} onclick={() => timeline.setFilter({ plotlines: toggle(f.plotlines, p.id) })}>{p.name ?? p.id}</button>
      {/each}
    </div>
    <div class="grp" role="group" aria-labelledby="{uid}-who">
      <span class="lab" id="{uid}-who">{t('timeline.ledger.people')}</span>
      {#each people as [id, name] (id)}
        <button type="button" class="chip" aria-pressed={f.people.includes(id)} data-testid="timeline-filter-person" onclick={() => timeline.setFilter({ people: toggle(f.people, id) })}>{shortName(name)}</button>
      {/each}
    </div>
    <div class="grp" role="group" aria-labelledby="{uid}-src">
      <span class="lab" id="{uid}-src">{t('timeline.filter.source')}</span>
      {#each ['scene', 'event', 'codex'] as const as s (s)}
        <button type="button" class="chip" aria-pressed={f.sources.includes(s)} onclick={() => timeline.setFilter({ sources: toggle(f.sources, s) })}>{sourceName(s)}</button>
      {/each}
    </div>
  </div>
</section>

<style>
  .sub-drawer {
    margin: 0 0 10px;
    padding: 10px 14px 10px;
    border-top: 1px solid var(--line);
    border-bottom: 1px solid var(--line);
    background: color-mix(in oklab, var(--bg-rail) 55%, var(--bg));
  }
  .line {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px 16px;
  }
  input[type='search'] {
    flex: 1 1 220px;
    min-width: 0;
    min-height: 30px;
    background: transparent;
    border: 0;
    border-bottom: 1px solid var(--line);
    padding: 3px 1px;
    color: var(--ink);
    font-size: 13.5px;
  }
  input[type='search']:focus {
    outline: none;
    border-bottom-color: var(--akari);
  }
  .groups {
    display: flex;
    flex-wrap: wrap;
    gap: 6px 26px;
    margin-top: 8px;
  }
  .grp {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 2px 12px;
  }
  .lab {
    font-size: 10.5px;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: var(--ink-3);
  }
  .chip,
  .act {
    min-height: 28px;
    font-size: 13px;
    color: var(--ink-3);
    border-bottom: 1px solid transparent;
  }
  .act {
    color: var(--ink-2);
    border-bottom-color: var(--line);
  }
  .chip[aria-pressed='true'] {
    color: var(--ink);
    border-bottom-color: var(--akari);
  }
  .chip:hover,
  .act:hover {
    color: var(--ink);
  }
  .tick {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    min-height: 28px;
    font-family: var(--serif);
    font-style: italic;
    font-size: 13px;
    color: var(--ink-2);
  }
  .tick input {
    accent-color: var(--shu);
  }
  .vh {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
    white-space: nowrap;
  }
</style>
