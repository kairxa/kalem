<script lang="ts">
  import { t } from '../../i18n';
  import { beatName, beatPlaces, formatPercent } from '../../plot/beats';
  import { binder } from '../../stores/binder.svelte';
  import { project } from '../../stores/project.svelte';
  import { beatTicks } from '../../stores/spine';
  import { stats } from '../../stores/stats.svelte';

  let { bookmarkAt = null }: { bookmarkAt?: number | null } = $props();

  const TRACK_H = 96;
  const MIN_GAP = 6;

  const structure = $derived(project.info?.plot.structure ?? null);
  const places = $derived(structure && binder.tree ? beatPlaces(binder.tree, structure, stats.unit) : []);
  const ticks = $derived(beatTicks(places));
  const names = $derived(new Map(places.map((p) => [p.beat.id, structure ? beatName(p.beat, structure.template) : p.beat.id])));
  const byId = $derived(new Map(places.map((p) => [p.beat.id, p])));

  const crowded = $derived.by(() => {
    const close = (a: number, b: number) => Math.abs(a - b) * TRACK_H <= MIN_GAP;
    const placedHidden = new Set<string>();
    const keptPlaced: number[] = [];
    for (const tick of ticks.placed) {
      if ((bookmarkAt !== null && close(tick.at, bookmarkAt)) || keptPlaced.some((p) => close(tick.at, p))) {
        placedHidden.add(tick.id);
      } else {
        keptPlaced.push(tick.at);
      }
    }
    const targetHidden = new Set<string>();
    const keptTargets: number[] = [];
    for (const tick of ticks.targets) {
      if (
        (bookmarkAt !== null && close(tick.at, bookmarkAt)) ||
        keptPlaced.some((p) => close(tick.at, p)) ||
        keptTargets.some((t) => close(tick.at, t))
      ) {
        targetHidden.add(tick.id);
      } else {
        keptTargets.push(tick.at);
      }
    }
    return { placed: placedHidden, targets: targetHidden };
  });

  const label = $derived([t('spine.beats'), ...ticks.placed.map((tick) => placedTitle(tick.id))].join('. '));

  function placedTitle(id: string): string {
    const p = byId.get(id)!;
    return t('spine.beat', { name: names.get(id) ?? id, actual: formatPercent(p.actual ?? 0), expected: formatPercent(p.expected) });
  }
</script>

{#if structure}
  <div class="beats" data-testid="spine-beats" role="img" aria-label={label}>
    {#each ticks.targets as tick (tick.id)}
      <span
        class="tgt"
        class:crowded={crowded.targets.has(tick.id)}
        data-testid="spine-beat-target"
        data-beat={tick.id}
        data-at={tick.at.toFixed(3)}
        style:--at={tick.at}
        title={t('spine.beatTarget', { name: names.get(tick.id) ?? tick.id, expected: formatPercent(tick.at) })}
      ></span>
    {/each}
    {#each ticks.placed as tick (tick.id)}
      <span
        class="act"
        class:crowded={crowded.placed.has(tick.id)}
        data-testid="spine-beat"
        data-beat={tick.id}
        data-at={tick.at.toFixed(3)}
        style:--at={tick.at}
        title={placedTitle(tick.id)}
      ></span>
    {/each}
  </div>
{/if}

<style>
  .beats {
    position: absolute;
    inset: 0;
  }
  .tgt,
  .act {
    position: absolute;
    left: 50%;
    bottom: calc(var(--at) * 100%);
    transform: translate(-50%, 50%);
    transition: bottom 0.4s var(--ease);
  }
  .tgt {
    width: 12px;
    height: 5px;
  }
  .tgt::before {
    content: '';
    position: absolute;
    left: 3px;
    right: 3px;
    top: 2px;
    height: 1px;
    background: color-mix(in oklch, var(--ink-3) 70%, transparent);
  }
  .act {
    width: 14px;
    height: 6px;
  }
  .act::before {
    content: '';
    position: absolute;
    left: 8px;
    width: 5px;
    top: 2px;
    height: 2px;
    border-radius: 1px;
    background: var(--fuji);
    box-shadow: 0 0 0 1px var(--bg-rail);
  }
  .tgt.crowded::before,
  .act.crowded::before {
    opacity: 0;
  }
  @media (prefers-reduced-motion: reduce) {
    .tgt,
    .act {
      transition: none;
    }
  }
</style>
