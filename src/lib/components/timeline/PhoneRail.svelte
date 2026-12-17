<script lang="ts">
  import { tick } from 'svelte';
  import { t } from '../../i18n';
  import type { PlotlineDef } from '../../ipc/types/PlotlineDef';
  import type { TimelineItem } from '../../ipc/types/TimelineItem';
  import type { TimelineSnapshot } from '../../ipc/types/TimelineSnapshot';
  import { timeline } from '../../stores/timeline.svelte';
  import { ui } from '../../stores/ui.svelte';
  import { flashbacks, FOLD_GAP_DAYS } from '../../timeline/layout';
  import { cueText, itemTitle, shortName, tintOf } from '../../timeline/text';
  import TimelineMargin from './TimelineMargin.svelte';
  import { sheetKeys, viewModal } from '../ui/sheet';

  interface Props {
    snap: TimelineSnapshot;
    plotlines: readonly PlotlineDef[];
    visible: ReadonlySet<string> | null;
    flagged: ReadonlySet<string>;
  }
  let { snap, plotlines, visible, flagged }: Props = $props();

  const SWIPE = 70;
  const flash = $derived(flashbacks(snap.items));
  const rows = $derived.by(() => {
    const out: ({ kind: 'item'; item: TimelineItem } | { kind: 'gap'; id: string; years: number; from: number })[] = [];
    let last: number | null = null;
    for (const item of snap.items) {
      if (visible && !visible.has(item.id)) continue;
      if (last !== null && item.start.day - last > FOLD_GAP_DAYS) {
        out.push({ kind: 'gap', id: `gap:${last}`, years: Math.max(1, Math.round((item.start.day - last) / snap.avg_year_days)), from: last });
      }
      out.push({ kind: 'item', item });
      last = Math.max(last ?? -Infinity, item.end?.day ?? item.start.day);
    }
    return out;
  });
  let sheet = $state<HTMLElement | null>(null);
  let rail = $state<HTMLElement | null>(null);
  let drag = $state<{ y: number; dy: number } | null>(null);
  let full = $state(false);

  $effect(() => {
    if (sheet) sheet.querySelector<HTMLElement>('[data-testid="timeline-phone-grab"]')?.focus({ preventScroll: true });
  });

  $effect(() => {
    const id = timeline.selected;
    if (!ui.timelineSheet || !id || !rail) return;
    void tick().then(() => {
      const card = rail?.querySelector<HTMLElement>(`[data-testid="timeline-rail-card"][data-id="${CSS.escape(id)}"]`);
      card?.scrollIntoView({ block: 'start' });
    });
  });

  function pick(id: string | null) {
    timeline.selected = id;
    if (id) ui.timelineSheet = true;
  }

  function close() {
    ui.timelineSheet = false;
    drag = null;
    full = false;
  }

  function down(e: PointerEvent) {
    drag = { y: e.clientY, dy: 0 };
    (e.currentTarget as HTMLElement).setPointerCapture?.(e.pointerId);
  }

  function move(e: PointerEvent) {
    if (drag) drag = { ...drag, dy: e.clientY - drag.y };
  }

  function up() {
    if (drag && drag.dy > SWIPE) {
      if (full) full = false;
      else close();
    } else if (drag && drag.dy < -SWIPE) full = true;
    drag = null;
  }
</script>

<div class="p-chips" role="group" aria-label={t('timeline.ledger.plotlines')}>
  <button type="button" class="p-chip" aria-pressed={!timeline.filter.plotlines.length} onclick={() => timeline.setFilter({ plotlines: [] })}><span class="u">{t('timeline.allThreads')}</span></button>
  {#each plotlines as p (p.id)}
    <button type="button" class="p-chip" aria-pressed={timeline.filter.plotlines.includes(p.id)} onclick={() => timeline.setFilter({ plotlines: timeline.filter.plotlines.includes(p.id) ? [] : [p.id] })}><span class="u">{p.name ?? p.id}</span></button>
  {/each}
</div>

<ol class="p-rail" class:sheet-open={ui.timelineSheet} aria-label={t('timeline.rail')} data-testid="timeline-rail" bind:this={rail}>
  {#each rows as r (r.kind === 'gap' ? r.id : r.item.id)}
    {#if r.kind === 'gap'}
      <li class="p-gap" data-testid="timeline-rail-gap"><span>{t('timeline.fold.years', { years: r.years })}</span></li>
    {:else}
      {@const it = r.item}
      {@const warn = flagged.has(it.id)}
      <li class="p-node c-{tintOf(it)}" class:circa={it.start.circa}>
        <button type="button" class="p-card" class:warn class:sel={timeline.selected === it.id} data-testid="timeline-rail-card" data-id={it.id} onclick={() => pick(it.id)}>
          <span class="vh">{[itemTitle(it), it.display, it.cast.map((c) => (c.age !== null ? `${c.name} ${c.age}` : c.name)).join(', '), warn ? t('timeline.qy.label') : ''].filter(Boolean).join(' · ')}</span>
          <span class="p-vis" aria-hidden="true">
          <span class="p-top"><span>{it.display}</span>{#if it.source === 'scene' && cueText(it)}<span class="p-cue" class:fb={flash.has(it.id)}>{flash.has(it.id) ? `${t('timeline.mark.flashback')} ` : ''}{cueText(it)}</span>{/if}</span>
          <span class="p-tt">{itemTitle(it)}</span>
          {#if it.cast.length}
            <span class="p-ft">
              {#each it.cast.slice(0, 3) as c, i (i)}
                {#if i > 0}<span aria-hidden="true">·</span>{/if}
                {#if c.issue}<span class="p-shu">{shortName(c.name)} {c.issue === 'after_death' ? '†' : t('timeline.unborn')}</span>{:else}<span>{shortName(c.name)}{#if c.age !== null}&nbsp;<b>{c.age}</b>{/if}</span>{/if}
              {/each}
            </span>
          {/if}
          {#if warn}<span class="p-qy">{t('timeline.mark.qy')}</span>{/if}
          </span>
        </button>
      </li>
    {/if}
  {/each}
</ol>

{#if ui.timelineSheet}
  <div class="p-scrim" role="presentation" onclick={close}></div>
  <div
    class="p-sheet"
    class:full
    role="dialog"
    aria-modal="true"
    aria-label={t('timeline.margin.sheet')}
    tabindex="-1"
    data-testid="timeline-phone-sheet"
    bind:this={sheet}
    {@attach viewModal}
    style:transform={drag && drag.dy > 0 ? `translateY(${drag.dy}px)` : undefined}
    onkeydown={(e) => sheetKeys(e, sheet, close)}
  >
    <div class="p-head">
      <button type="button" class="p-grab" aria-label={t('timeline.margin.swipe')} data-testid="timeline-phone-grab" onpointerdown={down} onpointermove={move} onpointerup={up} onpointercancel={() => (drag = null)} onclick={() => drag === null && close()}><i></i></button>
      <button type="button" class="p-size" aria-label={full ? t('timeline.margin.shrink') : t('timeline.margin.expand')} aria-pressed={full} data-testid="timeline-phone-expand" onclick={() => (full = !full)}><span aria-hidden="true">{full ? '⌄' : '⌃'}</span></button>
    </div>
    <div class="p-body">
      <TimelineMargin {snap} {plotlines} phone onclose={close} onselect={(id) => (timeline.selected = id)} />
    </div>
  </div>
{/if}

<style>
  .p-chips {
    display: flex;
    gap: 4px 14px;
    padding: 0 40px 2px 16px;
    overflow-x: auto;
    scrollbar-width: none;
    mask-image: linear-gradient(90deg, black calc(100% - 24px), transparent);
  }
  .p-chip {
    flex: none;
    display: inline-flex;
    align-items: center;
    min-height: 44px;
    font-size: 13.5px;
    color: var(--ink-3);
  }
  .p-chip .u {
    border-bottom: 1.5px solid transparent;
    padding-bottom: 2px;
  }
  .p-chip[aria-pressed='true'] {
    color: var(--ink);
  }
  .p-chip[aria-pressed='true'] .u {
    border-bottom-color: var(--akari);
  }
  .p-rail {
    list-style: none;
    margin: 0;
    padding: 6px 16px 96px 34px;
    position: relative;
  }
  .p-rail.sheet-open {
    padding-bottom: calc(55dvh + var(--mobile-spine-h, 56px) + 12px);
  }
  .p-rail::before {
    content: '';
    position: absolute;
    left: 22px;
    top: 0;
    bottom: 0;
    width: 1px;
    background: var(--line);
  }
  .p-rail::after {
    content: '';
    display: block;
    position: sticky;
    bottom: 0;
    z-index: 2;
    height: 16px;
    margin: -10px -16px 0 -34px;
    background: linear-gradient(to bottom, transparent, var(--bg));
    pointer-events: none;
  }
  .p-node {
    position: relative;
    margin: 0 0 10px;
  }
  .p-node::before {
    content: '';
    position: absolute;
    left: -15px;
    top: 14px;
    width: 7px;
    height: 7px;
    transform: rotate(45deg);
    background: var(--c);
  }
  .p-node.circa::before {
    background: var(--bg);
    border: 1.2px dashed var(--nezumi);
  }
  .p-gap {
    position: relative;
    margin: 4px 0 14px -18px;
    padding: 6px 0 6px 10px;
    font-family: var(--serif);
    font-style: italic;
    font-size: 12.5px;
    color: var(--ink-3);
    background: repeating-linear-gradient(90deg, var(--line-soft) 0 3px, transparent 3px 7px) left center / 100% 1px no-repeat;
  }
  .p-gap span {
    background: var(--bg);
    padding: 0 6px;
  }
  .p-card {
    position: relative;
    scroll-margin-top: 12px;
    display: block;
    width: 100%;
    min-height: 44px;
    padding: 7px 10px 8px;
    text-align: left;
    background: var(--bg-raise);
    border: 1px solid var(--line-soft);
    border-top: 2px solid var(--c, var(--ink-3));
    border-radius: 2px;
  }
  .p-node.circa .p-card {
    border-style: dashed;
    border-top-color: var(--fuji);
  }
  .p-card.sel {
    border-color: var(--akari);
  }
  .p-card.warn::before {
    content: '';
    position: absolute;
    right: -1px;
    top: -2px;
    border-top: 11px solid var(--shu);
    border-left: 11px solid transparent;
  }
  .p-card.warn .p-top {
    padding-right: 30px;
  }
  .p-top {
    display: flex;
    justify-content: space-between;
    gap: 8px;
    font-size: 11.5px;
    color: var(--ink-3);
    font-variant-numeric: tabular-nums;
  }
  .p-cue {
    font-family: var(--serif);
    font-style: italic;
  }
  .p-cue.fb {
    color: var(--kuchiba);
  }
  .p-tt {
    display: block;
    margin-top: 2px;
    font-family: var(--serif);
    font-size: 15px;
    color: var(--ink);
  }
  .p-ft {
    display: flex;
    gap: 6px;
    margin-top: 3px;
    font-size: 12px;
    color: var(--ink-3);
  }
  .p-ft b {
    font-weight: 400;
    color: var(--kaki);
  }
  .p-shu {
    color: var(--shu);
    font-style: italic;
    text-decoration: underline wavy var(--shu) 1px;
    text-underline-offset: 3px;
  }
  .p-vis {
    display: contents;
  }
  .vh {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
    white-space: nowrap;
  }
  .p-qy {
    position: absolute;
    right: 16px;
    top: 6px;
    font-family: var(--serif);
    font-style: italic;
    font-size: 12px;
    color: var(--shu);
  }
  .p-scrim {
    position: fixed;
    inset: 0 0 calc(var(--mobile-spine-h, 56px) + var(--safe-bottom-eff, 0px)) 0;
    z-index: 60;
    background: color-mix(in oklab, var(--bg) 55%, transparent);
  }
  .p-sheet {
    position: fixed;
    left: var(--safe-left, 0px);
    right: var(--safe-right, 0px);
    bottom: calc(var(--mobile-spine-h, 56px) + var(--safe-bottom-eff, 0px) + var(--kb, 0px));
    z-index: 61;
    height: 55dvh;
    max-height: calc(100dvh - var(--mobile-spine-h, 56px) - var(--safe-bottom-eff, 0px) - var(--safe-top, 0px) - var(--kb, 0px) - 24px);
    display: flex;
    flex-direction: column;
    background: var(--bg-drawer);
    border-top: 1px solid var(--line);
    border-radius: var(--radius-sheet) var(--radius-sheet) 0 0;
    box-shadow: 0 -18px 36px -24px var(--shadow);
  }
  .p-sheet.full {
    height: calc(100dvh - var(--mobile-spine-h, 56px) - var(--safe-bottom-eff, 0px) - var(--safe-top, 0px) - var(--kb, 0px) - 24px);
  }
  :global(html[data-mobile-form='phone-land']) .p-scrim {
    inset: 0;
  }
  :global(html[data-mobile-form='phone-land']) .p-sheet {
    left: calc(72px + var(--safe-left, 0px));
    bottom: calc(var(--kb, 0px) + var(--safe-bottom-eff, 0px));
    max-height: calc(100dvh - var(--safe-top, 0px) - var(--safe-bottom-eff, 0px) - var(--kb, 0px) - 20px);
  }
  :global(html[data-mobile-form='phone-land']) .p-sheet.full {
    height: calc(100dvh - var(--safe-top, 0px) - var(--safe-bottom-eff, 0px) - var(--kb, 0px) - 20px);
  }
  .p-head {
    flex: none;
    position: relative;
    display: flex;
    align-items: center;
  }
  .p-grab {
    flex: 1;
    display: grid;
    place-items: center;
    height: 44px;
    touch-action: none;
  }
  .p-size {
    position: absolute;
    right: 8px;
    top: 0;
    width: 44px;
    height: 44px;
    display: grid;
    place-items: center;
    color: var(--ink-3);
    font-size: 16px;
  }
  .p-size:hover {
    color: var(--ink);
  }
  .p-grab i {
    width: 38px;
    height: 4px;
    border-radius: 2px;
    background: var(--line);
  }
  .p-body {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    overscroll-behavior: contain;
    padding: 0 16px 20px;
  }
  .p-sheet {
    transition:
      transform 0.18s var(--ease),
      height 0.2s var(--ease);
  }
  @media (prefers-reduced-motion: reduce) {
    .p-sheet {
      transition: none;
    }
  }
</style>
