<script lang="ts">
  import type { Snippet } from 'svelte';
  import { t } from '../../../i18n';
  import type { PlotStructure } from '../../../ipc';
  import { beatName, formatPercent, templateName, type BeatPlace } from '../../../plot/beats';
  import { beatSpan, drift, percentOf, ringOf, spanLabel, type Share } from '../../../plot/pacing';
  import { formatNumber } from '../../../stores/stats.svelte';
  import { fraction } from './labels';

  let {
    structure,
    places,
    shares,
    dyeOf,
    selected = null,
    armed = null,
    litBeat = null,
    litColumn = null,
    story = false,
    ghost = null,
    armStrip,
    onjump,
    onarm,
    onlightbeat,
    onlightcolumn,
    onrevealcolumn,
  }: {
    structure: PlotStructure;
    places: BeatPlace[];
    shares: Share[];
    dyeOf: (scene: string) => string;
    selected?: string | null;
    armed?: string | null;
    litBeat?: string | null;
    litColumn?: string | null;
    story?: boolean;
    ghost?: number | null;
    armStrip?: Snippet;
    onjump: (scene: string) => void;
    onarm: (beat: string) => void;
    onlightbeat: (beat: string | null) => void;
    onlightcolumn: (key: string | null) => void;
    onrevealcolumn?: (key: string) => void;
  } = $props();

  const CLUSTER_PX = 12;
  const uid = $props.id();
  let width = $state(0);
  let pop = $state<{ kind: 'cluster'; ids: string[]; at: number } | { kind: 'browse' } | null>(null);
  let popEl = $state<HTMLElement>();
  let popMore = $state(false);
  let opener: HTMLElement | null = null;

  const placedCount = $derived(places.filter((p) => p.actual !== null).length);
  const marks = $derived(
    places.map((p) => {
      const [from, to] = beatSpan(p.beat);
      const at = p.actual === null ? null : percentOf(p.actual);
      return {
        p,
        id: p.beat.id,
        name: beatName(p.beat, structure.template),
        span: spanLabel(p.beat),
        from,
        to,
        ring: ringOf(p.beat),
        at,
        far: at !== null && drift(at, p.beat).points > 15,
        dye: p.scenes.length ? dyeOf(p.scenes[0]) : 'ai',
      };
    }),
  );
  type Mark = (typeof marks)[number];
  const byId = $derived(new Map(marks.map((m) => [m.id, m])));
  const clusters = $derived.by(() => {
    const out: { ids: string[]; from: number; to: number }[] = [];
    if (width <= 0) return out;
    const sorted = [...marks].sort((a, b) => a.ring - b.ring);
    let run: Mark[] = [];
    const flush = () => {
      if (run.length > 1) out.push({ ids: run.map((m) => m.id), from: run[0].ring, to: run[run.length - 1].ring });
      run = [];
    };
    for (const m of sorted) {
      const last = run[run.length - 1];
      if (last && ((m.ring - last.ring) * width) / 100 >= CLUSTER_PX) flush();
      run.push(m);
    }
    flush();
    return out;
  });
  const clustered = $derived(new Set(clusters.flatMap((c) => c.ids)));
  const armedMark = $derived(armed ? (byId.get(armed) ?? null) : null);
  const stat = $derived(t('plot.rulerStat', { template: templateName(structure.template), n: formatNumber(placedCount), total: formatNumber(places.length) }));
  const flat = $derived(marks.flatMap((m) => (m.at === null ? [{ m, act: false }] : [{ m, act: false }, { m, act: true }])));
  let focusAt = $state(0);
  const stop = $derived(Math.min(focusAt, flat.length - 1));
  const popMarks = $derived(pop?.kind === 'cluster' ? pop.ids.map((id) => byId.get(id)).filter((m): m is Mark => !!m) : marks);

  function onMarkKey(e: KeyboardEvent) {
    const buttons = [...((e.currentTarget as HTMLElement).closest('[data-ruler]')?.querySelectorAll<HTMLElement>('[data-ruler-mark]') ?? [])];
    const here = buttons.indexOf(e.currentTarget as HTMLElement);
    let to: number | null = null;
    if (e.key === 'ArrowRight' || e.key === 'ArrowDown') to = Math.min(buttons.length - 1, here + 1);
    else if (e.key === 'ArrowLeft' || e.key === 'ArrowUp') to = Math.max(0, here - 1);
    else if (e.key === 'Home') to = 0;
    else if (e.key === 'End') to = buttons.length - 1;
    if (to === null) return;
    e.preventDefault();
    e.stopPropagation();
    focusAt = to;
    buttons[to]?.focus();
  }

  function act(m: Mark) {
    if (m.at === null) onarm(m.id);
    else onjump(m.p.scenes[0]);
  }

  function openPop(next: NonNullable<typeof pop>, e: MouseEvent) {
    const same = pop && pop.kind === next.kind && (pop.kind === 'browse' || (next.kind === 'cluster' && pop.ids.join() === next.ids.join()));
    opener = e.currentTarget as HTMLElement;
    pop = same ? null : next;
  }

  function measurePop() {
    const el = popEl;
    const next = !!el && el.scrollTop + el.clientHeight < el.scrollHeight - 1;
    if (next !== popMore) popMore = next;
  }

  function closePop(refocus = false) {
    pop = null;
    if (refocus) opener?.focus();
  }

  function pick(m: Mark) {
    closePop();
    act(m);
  }

  function pickShare(key: string) {
    closePop();
    onlightcolumn(litColumn === key ? null : key);
    onrevealcolumn?.(key);
  }

  function onPopKey(e: KeyboardEvent) {
    const items = [...(popEl?.querySelectorAll<HTMLElement>('button') ?? [])];
    const i = items.indexOf(document.activeElement as HTMLElement);
    if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      closePop(true);
    } else if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
      e.preventDefault();
      items[(i + (e.key === 'ArrowDown' ? 1 : -1) + items.length) % items.length]?.focus();
    } else if (e.key === 'Tab') closePop();
  }

  $effect(() => {
    if (!pop) return;
    const away = (e: PointerEvent) => {
      const el = e.target as Element;
      if (!popEl?.contains(el) && !el.closest?.('[data-ruler-pop-trigger]')) closePop();
    };
    document.addEventListener('pointerdown', away, true);
    return () => document.removeEventListener('pointerdown', away, true);
  });

  const pct = (n: number) => `${n}%`;
  const shareLabel = (s: Share) => `${formatNumber(Math.round(s.from * 100))}–${formatPercent(Math.round(s.to * 100) / 100)}`;
</script>

<section class="pacing" aria-label={t('plot.ruler')} data-testid="plot-beats" data-template={structure.template}>
  <div class="bar" class:arming={!!armStrip}>
    {#if armStrip}
      {@render armStrip()}
    {:else}
      <div class="left">
        <span class="k">{t('plot.pacing')}</span>
        <span class="stat" data-testid="plot-ruler-stat">{stat}</span>
      </div>
      <div class="right">
        {#if story}
          <span class="note" data-testid="plot-ruler-story">{t('plot.rulerStory')}</span>
        {:else}
          <span class="key" aria-hidden="true"><span><i class="ring"></i>{t('plot.expected')}</span><span><i class="dia"></i>{t('plot.actual')}</span></span>
        {/if}
        <button
          class="browse"
          data-testid="plot-ruler-browse"
          data-ruler-pop-trigger
          aria-haspopup="dialog"
          aria-expanded={pop?.kind === 'browse'}
          aria-controls={pop?.kind === 'browse' ? `${uid}-pop` : undefined}
          onclick={(e) => openPop({ kind: 'browse' }, e)}>{t('plot.rulerBrowse')}</button
        >
      </div>
    {/if}
  </div>
  <div class="track">
    <div class="in" data-ruler data-testid="plot-beat-ruler" role="group" aria-label={t('plot.rulerMarks')} bind:clientWidth={width}>
      <span class="axis" aria-hidden="true"></span>
      <span class="pc start" aria-hidden="true" style:left="0%">{formatPercent(0)}</span>
      <span class="q" aria-hidden="true" style:left="25%"></span>
      <span class="q mid" aria-hidden="true" style:left="50%"></span>
      <span class="pc" aria-hidden="true" style:left="50%">{formatPercent(0.5)}</span>
      <span class="q" aria-hidden="true" style:left="75%"></span>
      <span class="pc end" aria-hidden="true" style:left="100%">{formatPercent(1)}</span>
      {#each shares as s (s.key)}
        {#if litColumn === s.key}
          <span class="band" aria-hidden="true" style:left="{(s.from * 100).toFixed(3)}%" style:width="{((s.to - s.from) * 100).toFixed(3)}%"></span>
        {/if}
      {/each}
      {#each marks as m (m.id)}
        {#if m.to > m.from}
          <span
            class="range"
            class:lit={litBeat === m.id || armed === m.id}
            aria-hidden="true"
            data-testid="plot-ruler-range"
            data-beat={m.id}
            data-lit={litBeat === m.id || armed === m.id ? 'true' : undefined}
            style:left={pct(m.from)}
            style:width={pct(Math.max(1.2, m.to - m.from))}
          ></span>
        {/if}
      {/each}
      {#each shares as s, i (s.key)}
        <span
          class="seg"
          class:alt={i % 2 === 1}
          class:lit={litColumn === s.key}
          aria-hidden="true"
          data-testid="plot-ruler-chapter"
          data-column={s.key}
          data-lit={litColumn === s.key ? 'true' : undefined}
          data-tip-rich="share"
          style:left="{(s.from * 100).toFixed(3)}%"
          style:width="max(3px, {((s.to - s.from) * 100).toFixed(3)}%)"
          onpointerenter={() => onlightcolumn(s.key)}
          onpointerleave={() => onlightcolumn(null)}
        ></span>
      {/each}
      <svg class="lines" viewBox="0 0 100 42" preserveAspectRatio="none" aria-hidden="true">
        {#each marks as m (m.id)}
          {#if m.at !== null}
            <line
              class="d"
              class:far={m.far}
              class:lit={litBeat === m.id || (!!selected && m.p.scenes[0] === selected)}
              data-beat={m.id}
              style:--c="var(--{m.dye})"
              x1={m.ring}
              y1="8"
              x2={m.at}
              y2="21"
            />
          {/if}
        {/each}
        {#if armedMark && ghost !== null}
          <line class="ghost" data-testid="plot-ruler-ghost-line" x1={armedMark.ring} y1="8" x2={ghost} y2="21" />
        {/if}
      </svg>
      {#if armedMark && ghost !== null}
        <span class="ghost-dia" aria-hidden="true" data-testid="plot-ruler-ghost" data-at={fraction(ghost / 100)} style:left={pct(ghost)}></span>
      {/if}
      {#each clusters as c (c.ids.join())}
        {@const names = c.ids.map((id) => byId.get(id)?.name ?? id)}
        <button
          class="cluster"
          class:open={pop?.kind === 'cluster' && pop.ids.join() === c.ids.join()}
          tabindex="-1"
          data-testid="plot-ruler-cluster"
          data-ruler-pop-trigger
          data-beats={c.ids.join(' ')}
          aria-label={t('plot.rulerCluster', { names: names.join(', ') })}
          aria-haspopup="dialog"
          aria-expanded={pop?.kind === 'cluster' && pop.ids.join() === c.ids.join()}
          style:left="calc({c.from}% - 8px)"
          style:width="calc({c.to - c.from}% + 16px)"
          onclick={(e) => openPop({ kind: 'cluster', ids: c.ids, at: (c.from + c.to) / 2 }, e)}
        ></button>
      {/each}
      {#each flat as { m, act: actual }, k (`${m.id}:${actual}`)}
        {#if !actual}
          <button
            class="mark exp c-{m.dye}"
            class:open={m.at === null}
            class:armed={armed === m.id}
            class:lit={litBeat === m.id}
            class:clustered={clustered.has(m.id)}
            tabindex={stop === k ? 0 : -1}
            data-ruler-mark
            data-testid="plot-beat-target"
            data-beat={m.id}
            data-at={fraction(m.ring / 100)}
            data-tip-rich="beat"
            aria-label={m.at === null ? t('plot.markUnplaced', { name: m.name }) : t('plot.markExpected', { name: m.name })}
            aria-pressed={m.at === null ? armed === m.id : undefined}
            style:left={pct(m.ring)}
            onclick={() => act(m)}
            onkeydown={onMarkKey}
            onfocus={() => onlightbeat(m.id)}
            onblur={() => onlightbeat(null)}
            onpointerenter={() => onlightbeat(m.id)}
            onpointerleave={() => onlightbeat(null)}
          ></button>
        {:else}
          <button
            class="mark act c-{m.dye}"
            class:sel={!!selected && m.p.scenes[0] === selected}
            class:lit={litBeat === m.id}
            tabindex={stop === k ? 0 : -1}
            data-ruler-mark
            data-testid="plot-beat-actual"
            data-beat={m.id}
            data-at={fraction(m.p.actual)}
            data-end={fraction(m.p.actualEnd)}
            data-tip-rich="beat"
            aria-label={t('plot.markActual', { name: m.name, at: formatPercent((m.at ?? 0) / 100) })}
            style:left={pct(m.at ?? 0)}
            onclick={() => onjump(m.p.scenes[0])}
            onkeydown={onMarkKey}
            onfocus={() => onlightbeat(m.id)}
            onblur={() => onlightbeat(null)}
            onpointerenter={() => onlightbeat(m.id)}
            onpointerleave={() => onlightbeat(null)}
          ></button>
        {/if}
      {/each}
    </div>
  </div>
  {#if pop}
    <div
      class="pop"
      class:wide={pop.kind === 'browse'}
      class:more={popMore}
      id="{uid}-pop"
      role="dialog"
      aria-label={pop.kind === 'browse' ? t('plot.rulerBrowse') : t('plot.rulerCluster', { names: popMarks.map((m) => m.name).join(', ') })}
      data-testid="plot-ruler-pop"
      tabindex="-1"
      style:left={pop.kind === 'cluster' ? `clamp(0px, calc(${pop.at}% - 110px), calc(100% - 236px))` : undefined}
      bind:this={popEl}
      onkeydown={onPopKey}
      onscroll={measurePop}
      {@attach (el: HTMLElement) => {
        el.querySelector<HTMLElement>('button')?.focus({ preventScroll: true });
        measurePop();
        const ro = new ResizeObserver(measurePop);
        ro.observe(el);
        return () => ro.disconnect();
      }}
    >
      {#if pop.kind === 'browse'}<div class="ph">{t('plot.rulerBeats')} · {formatNumber(marks.length)}</div>{/if}
      {#each popMarks as m (m.id)}
        <button
          class="pr c-{m.dye}"
          class:placed={m.at !== null}
          class:armed={armed === m.id}
          data-testid="plot-ruler-pop-beat"
          data-beat={m.id}
          onclick={() => pick(m)}
          onpointerenter={() => onlightbeat(m.id)}
          onpointerleave={() => onlightbeat(null)}
        >
          <i class="pm" aria-hidden="true"></i>
          <span class="pn">{m.name}</span>
          <span class="pv">{m.span}{#if m.at !== null}{' → '}{formatPercent(m.at / 100)}{/if}</span>
        </button>
      {/each}
      {#if pop.kind === 'browse' && shares.length}
        <div class="ph">{t('plot.rulerChapters')}</div>
        {#each shares as s (s.key)}
          <button class="pr share" class:lit={litColumn === s.key} data-testid="plot-ruler-pop-share" data-column={s.key} onclick={() => pickShare(s.key)}>
            <i class="pm" aria-hidden="true"></i>
            <span class="pn">{s.title || t('plot.loose')}</span>
            <span class="pv">{shareLabel(s)}</span>
          </button>
        {/each}
      {/if}
    </div>
  {/if}
</section>

<style>
  .pacing {
    position: relative;
    z-index: 6;
    margin: 0 64px 8px 60px;
    padding-top: 4px;
    border-top: 3px double var(--line);
  }
  .bar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    height: 24px;
    margin-bottom: 2px;
    min-width: 0;
  }
  .left,
  .right {
    display: flex;
    align-items: baseline;
    gap: 8px;
    min-width: 0;
    white-space: nowrap;
  }
  .left {
    overflow: hidden;
  }
  .right {
    align-items: center;
    flex: none;
    max-width: 60%;
  }
  .k {
    font-size: 10.5px;
    letter-spacing: 0.11em;
    text-transform: uppercase;
    color: var(--ink-3);
  }
  .stat {
    font-size: 12px;
    color: var(--ink-2);
    font-variant-numeric: tabular-nums;
  }
  .stat,
  .note {
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .note {
    font-family: var(--serif);
    font-style: italic;
    font-size: 12px;
    color: var(--ink-3);
  }
  .browse {
    display: none;
    align-items: center;
    min-height: 44px;
    padding: 0 2px;
    border: 0;
    background: transparent;
    font-size: 12.5px;
    color: var(--ink-2);
    white-space: nowrap;
    text-decoration: underline;
    text-decoration-color: var(--line);
    text-decoration-thickness: 1px;
    text-underline-offset: 4px;
  }
  .browse:hover {
    color: var(--ink);
    text-decoration-color: var(--ink-3);
  }
  .browse[aria-expanded='true'] {
    color: var(--akari);
    text-decoration-color: var(--akari);
  }
  .browse:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 2px;
  }
  .key {
    display: inline-flex;
    align-items: center;
    gap: 12px;
    font-size: 11px;
    color: var(--ink-3);
    white-space: nowrap;
  }
  .key span {
    display: inline-flex;
    align-items: center;
    gap: 5px;
  }
  .ring {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    border: 1.25px solid var(--ink-3);
  }
  .dia {
    width: 6px;
    height: 6px;
    transform: rotate(45deg);
    background: var(--ai);
  }
  .track {
    position: relative;
    height: 42px;
    background: color-mix(in oklab, var(--bg-rail) 60%, var(--bg));
    border-top: 1px solid var(--line-soft);
    border-bottom: 1px solid var(--line-soft);
    user-select: none;
  }
  .in {
    position: absolute;
    left: 14px;
    right: 14px;
    top: 0;
    bottom: 0;
  }
  .axis {
    position: absolute;
    left: 0;
    right: 0;
    top: 21px;
    height: 1px;
    background: var(--line);
  }
  .q {
    position: absolute;
    top: 21px;
    width: 1px;
    height: 4px;
    background: var(--line);
    pointer-events: none;
  }
  .q.mid {
    height: 5px;
    background: var(--ink-3);
    opacity: 0.55;
  }
  .pc {
    position: absolute;
    top: 27px;
    transform: translateX(-50%);
    font-size: 9.5px;
    line-height: 1;
    color: var(--ink-3);
    font-variant-numeric: tabular-nums;
    pointer-events: none;
  }
  .pc.start {
    transform: none;
  }
  .pc.end {
    transform: translateX(-100%);
  }
  .range {
    position: absolute;
    top: 6px;
    height: 4px;
    border-radius: 2px;
    background: color-mix(in oklch, var(--akari) 36%, transparent);
    border: 1px solid color-mix(in oklch, var(--akari) 60%, transparent);
    opacity: 0;
    pointer-events: none;
    z-index: 1;
    transition: opacity 0.15s var(--ease);
  }
  .range.lit {
    opacity: 1;
  }
  .band {
    position: absolute;
    top: 0;
    bottom: 0;
    background: color-mix(in oklch, var(--kuchiba) 9%, transparent);
    pointer-events: none;
  }
  .seg {
    position: absolute;
    top: 37px;
    height: 3px;
    box-sizing: border-box;
    border-inline: 1px solid var(--bg);
    background: var(--line);
    background-clip: padding-box;
    z-index: 2;
    transition: background-color 0.15s var(--ease);
  }
  .seg.alt {
    background: color-mix(in oklch, var(--ink-3) 40%, var(--bg));
    background-clip: padding-box;
  }
  .seg::after {
    content: '';
    position: absolute;
    left: 0;
    right: 0;
    top: -5px;
    bottom: -3px;
  }
  .seg:hover,
  .seg.lit {
    background-color: var(--kuchiba);
  }
  .lines {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    overflow: visible;
    pointer-events: none;
  }
  .lines line {
    stroke-width: 1.1;
    vector-effect: non-scaling-stroke;
    stroke: color-mix(in oklch, var(--c) 65%, transparent);
    stroke-dasharray: 2 2;
    transition:
      stroke 0.15s var(--ease),
      stroke-width 0.15s var(--ease);
  }
  .lines line.far {
    stroke: color-mix(in oklch, var(--kaki) 78%, var(--ink-3));
    stroke-dasharray: none;
  }
  .lines line.lit {
    stroke: var(--akari);
    stroke-width: 1.8;
    stroke-dasharray: none;
  }
  .lines line.ghost {
    stroke: var(--akari);
    stroke-width: 1.3;
    stroke-dasharray: 3 2;
  }
  .ghost-dia {
    position: absolute;
    top: 21px;
    z-index: 5;
    width: 8px;
    height: 8px;
    border: 1.3px solid var(--akari);
    background: color-mix(in oklab, var(--bg-rail) 75%, var(--bg));
    transform: translate(-50%, -50%) rotate(45deg);
    pointer-events: none;
  }
  .cluster {
    position: absolute;
    top: 0;
    z-index: 3;
    height: 16px;
    min-width: 0;
    min-height: 0;
    padding: 0;
    border-radius: 8px;
    background: transparent;
    transition: background-color 0.14s var(--ease);
  }
  .cluster:hover,
  .cluster.open {
    background: color-mix(in oklch, var(--akari) 14%, transparent);
    box-shadow: inset 0 0 0 1px color-mix(in oklch, var(--akari) 45%, transparent);
  }
  .exp.clustered {
    pointer-events: none;
  }
  .pop {
    position: absolute;
    top: calc(100% - 4px);
    z-index: 20;
    width: 236px;
    max-height: min(420px, 60vh);
    overflow-y: auto;
    padding: 4px 5px 5px;
    background: var(--bg-raise);
    border: 1px solid var(--line);
    border-top: 2px solid var(--akari);
    border-radius: 3px;
    box-shadow:
      0 16px 36px -14px var(--shadow),
      0 2px 6px -2px color-mix(in oklch, var(--shadow) 45%, transparent);
    outline: none;
  }
  .pop.wide {
    right: 0;
    width: min(320px, 100%);
  }
  .pop::after {
    content: '';
    position: sticky;
    bottom: 0;
    display: block;
    height: 16px;
    margin-top: -16px;
    background: linear-gradient(to bottom, transparent, var(--bg-raise));
    opacity: 0;
    pointer-events: none;
    transition: opacity 0.15s var(--ease);
  }
  .pop.more::after {
    opacity: 1;
  }
  .ph {
    padding: 6px 7px 4px;
    font-size: 10.5px;
    letter-spacing: 0.1em;
    text-transform: uppercase;
    color: var(--ink-3);
  }
  .ph + .pr,
  .pr + .ph {
    margin-top: 0;
  }
  .pr + .ph {
    border-top: 1px solid var(--line-soft);
    margin-top: 4px;
  }
  .pr {
    width: 100%;
    display: grid;
    grid-template-columns: 10px minmax(0, 1fr) auto;
    align-items: center;
    gap: 8px;
    min-height: 30px;
    padding: 4px 7px;
    border-radius: 2px;
    text-align: left;
    color: var(--ink-2);
  }
  .pr:hover,
  .pr:focus-visible,
  .pr.armed,
  .pr.lit {
    background: var(--bg-hover);
    color: var(--ink);
    outline: none;
  }
  .pr:focus-visible {
    box-shadow: inset 0 0 0 var(--focus-ring-width) var(--focus-ring);
  }
  .pm {
    width: 7px;
    height: 7px;
    justify-self: center;
    border-radius: 50%;
    border: 1.25px solid var(--ink-3);
  }
  .pr.placed .pm {
    border: 0;
    border-radius: 0;
    background: var(--c);
    transform: rotate(45deg);
  }
  .pr.share .pm {
    width: 10px;
    height: 3px;
    border: 0;
    border-radius: 1px;
    background: var(--kuchiba);
  }
  .pn {
    min-width: 0;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
    font-family: var(--serif);
    font-size: 14px;
  }
  .pv {
    font-size: 11.5px;
    color: var(--ink-3);
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }
  .mark {
    position: absolute;
    transform: translate(-50%, -50%);
    z-index: 3;
    padding: 0;
    min-width: 0;
    min-height: 0;
  }
  .mark::after {
    content: '';
    position: absolute;
    inset: -6px;
  }
  .mark:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 3px;
  }
  .exp {
    top: 8px;
    width: 8px;
    height: 8px;
    border-radius: 50%;
    border: 1.3px solid color-mix(in oklch, var(--c) 90%, transparent);
    background: var(--bg-rail);
    transition:
      transform 0.14s var(--ease),
      border-color 0.14s var(--ease),
      background-color 0.14s var(--ease);
  }
  .exp.open {
    width: 7px;
    height: 7px;
    border-color: var(--ink-3);
    opacity: 0.75;
  }
  .exp:hover,
  .exp.lit,
  .exp.armed {
    opacity: 1;
    border-color: var(--akari);
    transform: translate(-50%, -50%) scale(1.38);
    z-index: 5;
  }
  .exp.armed {
    background: color-mix(in oklch, var(--akari) 35%, var(--bg));
  }
  .act {
    top: 21px;
    width: 8px;
    height: 8px;
    background: var(--c);
    transform: translate(-50%, -50%) rotate(45deg);
    box-shadow: 0 0 0 2px color-mix(in oklab, var(--bg-rail) 75%, var(--bg));
    transition:
      transform 0.14s var(--ease),
      box-shadow 0.14s var(--ease),
      background-color 0.14s var(--ease);
    z-index: 4;
  }
  .act:hover,
  .act.sel,
  .act.lit {
    background: var(--akari);
    transform: translate(-50%, -50%) rotate(45deg) scale(1.3);
    box-shadow:
      0 0 0 2px var(--bg-rail),
      0 0 0 3.5px color-mix(in oklch, var(--akari) 55%, transparent);
    z-index: 6;
  }
  @media (max-width: 900px) {
    .pacing {
      margin: 0 24px 8px;
    }
  }
  :global(:is([data-platform='android'], [data-platform='ios'])) .bar {
    height: 48px;
  }
  :global(:is([data-platform='android'], [data-platform='ios'])) .browse {
    display: inline-flex;
  }
  :global(:is([data-platform='android'], [data-platform='ios'])) .pr {
    min-height: 44px;
  }
  @media (hover: none) and (pointer: coarse) {
    .bar {
      height: 48px;
    }
    .browse {
      display: inline-flex;
    }
    .pr {
      min-height: 44px;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .cluster,
    .range,
    .seg,
    .lines line,
    .exp,
    .act,
    .pop::after {
      transition: none;
    }
  }
</style>
