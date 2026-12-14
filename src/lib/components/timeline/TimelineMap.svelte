<script lang="ts">
  import { t } from '../../i18n';
  import type { TimelineItem } from '../../ipc/types/TimelineItem';
  import type { TimelineSnapshot } from '../../ipc/types/TimelineSnapshot';
  import { shiftedEnd, timeline } from '../../stores/timeline.svelte';
  import { approxAge, FOLD_W, GUTTER_W, SLIP_W, timeAt, xOf, type Lane, type Layout, type LifeTrack, type PlacedSlip, type Plumb, type Tick } from '../../timeline/layout';
  import { canonicalAt, calendarName, cueText, itemTitle, shortName, snapAt, tintOf } from '../../timeline/text';
  import { tip } from '../../timeline/tip';

  interface Props {
    snap: TimelineSnapshot;
    layout: Layout;
    lanes: Lane[];
    ticks: Tick[];
    second: Tick[];
    plumbs: Plumb[];
    tracks: LifeTrack[];
    visible: ReadonlySet<string> | null;
    flagged: ReadonlySet<string>;
    collapsed: ReadonlySet<string>;
    touch: boolean;
    onselect: (id: string) => void;
    ontogglelane: (id: string) => void;
    trail?: number;
    scroller?: HTMLDivElement;
  }
  let { snap, layout, lanes, ticks, second, plumbs, tracks, visible, flagged, collapsed, touch, onselect, ontogglelane, trail = 0, scroller = $bindable() }: Props = $props();

  const uid = $props.id();
  const ROW_H = 92;
  const LANE_PAD = 14;
  const LIFE_H = 18;
  const dual = $derived(!!snap.secondary);
  const folds = $derived(layout.segments.filter((s) => s.kind === 'fold'));
  const width = $derived(Math.max(layout.width + SLIP_W, 200));
  const hpd = $derived(snap.hours_per_day);
  const livesH = $derived(timeline.lifespans && tracks.length ? tracks.length * LIFE_H + 8 + 1 : 0);
  const tagTop = $derived((dual ? 80 : 48) + (livesH ? livesH + 2 : 0));
  const hhmm = (m: number) => `${String(Math.floor(m / 60)).padStart(2, '0')}:${String(m % 60).padStart(2, '0')}`;
  const insideFold = $derived.by(() => {
    const marks: { at: number; label: string }[] = [];
    for (const l of snap.lives) {
      if (l.born) marks.push({ at: l.born.day * hpd * 60, label: t('timeline.item.born', { name: shortName(l.name) }) });
      if (l.died) marks.push({ at: l.died.day * hpd * 60, label: t('timeline.item.died', { name: shortName(l.name) }) });
    }
    const map = new Map<string, string[]>();
    for (const f of folds) map.set(f.id, marks.filter((m) => m.at > f.from && m.at < f.to).map((m) => m.label));
    return map;
  });

  const rticks = $derived(
    ticks.flatMap((tk): Tick[] => {
      if (tk.major) return [tk];
      for (const f of folds) {
        if (f.unfolded) continue;
        const reach = FOLD_W / 2 + 24;
        if (tk.x > f.x - 4 && tk.x < f.x + f.w + 4) return [];
        if (tk.x >= f.x + f.w && tk.x - (f.x + f.w) < reach) return [{ ...tk, align: 'start' }];
        if (tk.x <= f.x && f.x - tk.x < reach) return [{ ...tk, align: 'end' }];
      }
      return [tk];
    }),
  );

  let edges = $state({ left: false, right: false });
  function measure() {
    const el = scroller;
    if (!el) return;
    const left = el.scrollLeft > 1;
    const right = el.scrollLeft + el.clientWidth < el.scrollWidth - 1;
    if (left !== edges.left || right !== edges.right) edges = { left, right };
  }
  $effect(() => {
    void width;
    void trail;
    const el = scroller;
    if (!el) return;
    measure();
    const ro = new ResizeObserver(measure);
    ro.observe(el);
    return () => ro.disconnect();
  });

  const previewX = $derived(timeline.preview !== null && layout.segments.length ? Math.max(0, Math.min(width, xOf(layout, timeline.preview))) : null);

  let probe = $state<{ entry: string; x: number; age: number; ghost: boolean } | null>(null);
  let drag = $state<{ id: string; dx: number; start: number; x: number; moved: boolean } | null>(null);
  let hoverFold = $state<string | null>(null);

  function foldTip(id: string, years: number): string {
    const inside = insideFold.get(id) ?? [];
    const base = t('timeline.fold.tip', { years });
    return inside.length ? `${base} ${t('timeline.fold.inside', { list: inside.join(', ') })}` : base;
  }

  function slipLabel(s: PlacedSlip): string {
    const parts = [itemTitle(s.item), s.item.display];
    const cast = s.item.cast.map((c) => (c.age !== null ? `${c.name} ${c.age}` : c.name)).join(', ');
    if (cast && !s.echo) parts.push(cast);
    if (flagged.has(s.item.id)) parts.push(t('timeline.qy.label'));
    if (s.echo) parts.unshift(t('timeline.echo'));
    return parts.join(' · ');
  }

  function slipTip(s: PlacedSlip): string {
    const bits = [s.item.display_long];
    if (s.item.display_end) bits.push(`→ ${s.item.display_end}`);
    if (s.item.secondary) bits.push(`(${s.item.secondary})`);
    if (s.flashback) bits.push(t('timeline.flashback'));
    if (s.item.derived) bits.push(t('timeline.derived'));
    return bits.join(' ');
  }

  function castBits(item: TimelineItem) {
    return item.cast.slice(0, 3).map((c) => ({
      name: shortName(c.name),
      age: c.age,
      issue: c.issue,
    }));
  }

  function dimmed(item: TimelineItem): boolean {
    if (visible && !visible.has(item.id)) return true;
    if (timeline.spot && !item.cast.some((c) => c.entry === timeline.spot) && item.entry !== timeline.spot) return true;
    return false;
  }

  function scrub(e: PointerEvent, track: LifeTrack) {
    const rect = (e.currentTarget as HTMLElement).getBoundingClientRect();
    const x = e.clientX - rect.left;
    const at = timeAt(layout, x);
    timeline.spot = track.life.entry;
    if (at === null || !track.life.born) {
      probe = null;
      return;
    }
    const day = Math.floor(at / (hpd * 60));
    probe = { entry: track.life.entry, x, age: approxAge(track.life.born.day, day, snap.avg_year_days), ghost: !!track.life.died && day > track.life.died.day };
  }

  function endScrub() {
    probe = null;
    timeline.spot = null;
  }

  let wasDrag = false;

  function down(e: PointerEvent, s: PlacedSlip) {
    wasDrag = false;
    if (e.button !== 0 || s.echo || s.item.source === 'codex' || s.item.start.precision === 'era' || s.item.start.precision === 'year') return;
    drag = { id: s.item.id, dx: 0, start: e.clientX, x: s.x, moved: false };
    (e.currentTarget as HTMLElement).setPointerCapture?.(e.pointerId);
  }

  function move(e: PointerEvent) {
    if (!drag) return;
    const dx = e.clientX - drag.start;
    drag = { ...drag, dx, moved: drag.moved || Math.abs(dx) > 6 };
  }

  function click(s: PlacedSlip) {
    if (wasDrag) {
      wasDrag = false;
      return;
    }
    onselect(s.item.id);
  }

  async function up(s: PlacedSlip) {
    const d = drag;
    drag = null;
    if (!d?.moved) return;
    wasDrag = true;
    const at = timeAt(layout, d.x + d.dx);
    if (at === null) {
      timeline.announce = t('timeline.drag.fold');
      return;
    }
    const when = canonicalAt(at, hpd, s.item.start.precision);
    if (when === s.item.when.replace(/^~/, '')) return;
    const snap = snapAt(at, hpd, s.item.start.precision);
    const end = shiftedEnd(s.item, snap.day, snap.minute, hpd);
    await timeline.moveTo(s.item, when, end, t('timeline.undo.drag'));
  }

  function key(e: KeyboardEvent, s: PlacedSlip) {
    if (e.key === 'Enter' || e.key === ' ') {
      e.preventDefault();
      onselect(s.item.id);
    }
  }

  const laneHeight = (l: Lane) => (collapsed.has(l.id) ? LANE_PAD * 2 : LANE_PAD * 2 + l.rows * ROW_H);
  const lifeYears = (l: LifeTrack['life']) => (l.born_year || l.died_year ? `${l.born_year ?? '?'}–${l.died_year ?? ''}` : '');
  const lifeDates = (l: LifeTrack['life']) => [l.born_display, l.died_display].filter(Boolean).join(' – ');
  const RING = 'M2,6 C2,1.5 30,0.5 46,2 C58,3.4 60,9 48,11.4 C32,13.6 6,13 2.4,8.6';
</script>

<div class="map-wrap" class:fade-l={edges.left} class:fade-r={edges.right} style:--gutter="{GUTTER_W}px">
<div class="map-scroll" bind:this={scroller} data-testid="timeline-map" onscroll={measure}>
  <div class="map" style:--chart-w="{width}px" style:padding-right={trail ? `${trail}px` : undefined} class:dragging={!!drag}>
    <div class="map-row ruler-row" class:dual>
      <div class="row-lab" class:cued={edges.left || edges.right}>
        <span class="r-k">{t('timeline.calendar')}</span>
        <span class="r-cal">{calendarName(snap.calendar)}</span>
        {#if snap.secondary}
          <span class="r-cal2" data-testid="timeline-dual-label">{calendarName(snap.secondary)}</span>
        {/if}
        {#if edges.left || edges.right}
          <span class="r-cue" data-testid="timeline-pan-cue"><span class="r-cue-a" aria-hidden="true">{edges.left && edges.right ? '⇆' : edges.left ? '←' : '→'}</span>{touch ? t('timeline.panTouch') : t('timeline.pan')}</span>
        {/if}
      </div>
      <div class="chart" data-testid="timeline-ruler">
        <div class="r-edge"></div>
        {#each rticks as tk (`${tk.major}${tk.x}`)}
          <i class="r-tk" class:maj={tk.major} style:left="{tk.x}px"></i>
          <span class="r-lbl" class:minor={!tk.major} data-align={tk.major ? 'start' : tk.align} style:left="{tk.x}px">{tk.label}</span>
        {/each}
        {#if dual}
          <div class="r-edge second"></div>
          {#each second as tk (`s${tk.x}`)}
            {#if !tk.align}<i class="r-tk second" style:left="{tk.x}px"></i>{/if}
            <span class="r-lbl second" data-align={tk.align} data-testid="timeline-dual-tick" style:left="{tk.x}px">{tk.label}</span>
          {/each}
        {/if}
        {#each folds as f (f.id)}
          <button
            type="button"
            class="fold-btn"
            class:is-fold-hover={hoverFold === f.id}
            style:left="{f.x + f.w / 2}px"
            aria-expanded={!!f.unfolded}
            data-testid="timeline-fold"
            data-fold={f.id}
            use:tip={foldTip(f.id, f.years)}
            onpointerenter={() => (hoverFold = f.id)}
            onpointerleave={() => (hoverFold = null)}
            onclick={() => timeline.toggleFold(f.id)}
          >
            <span aria-hidden="true">{#if f.unfolded}{t('timeline.fold.refold')}{:else}<span class="fold-slash"></span>{t('timeline.fold.years', { years: f.years })}{/if}</span>
            <span class="vh">{f.unfolded ? t('timeline.fold.close', { years: f.years }) : t('timeline.fold.open', { years: f.years })}</span>
          </button>
        {/each}
      </div>
    </div>

    {#if timeline.lifespans && tracks.length}
      <div class="map-row lives-row" data-testid="timeline-lives">
        <div class="row-lab">
          <div class="l-head">{t('timeline.lives')}</div>
          {#each tracks as tr (tr.life.entry)}
            <div class="l-who" class:is-spot={timeline.spot === tr.life.entry} use:tip={lifeDates(tr.life)}>
              <span>{shortName(tr.life.name)}{#if tr.life.died}&nbsp;†{/if}</span>
              <small>{lifeYears(tr.life)}</small>
            </div>
          {/each}
        </div>
        <div class="chart" style:height="{tracks.length * LIFE_H + 8}px">
          {#each tracks as tr, i (tr.life.entry)}
            {@const y = 13 + i * LIFE_H}
            <div class="life-seg" class:tail={tr.alive} style:left="{tr.x0}px" style:width="{Math.max(2, tr.x1 - tr.x0)}px" style:top="{y}px"></div>
            {#if tr.life.born}<i class="life-b" style:left="{tr.x0}px" style:top="{y}px"></i>{/if}
            {#if tr.life.died}<i class="life-d" style:left="{tr.x1}px" style:top="{y}px"></i><span class="life-dag" style:left="{tr.x1 + 3}px" style:top="{y - 12}px">†</span>{/if}
            {#each tr.ages as a (a.x)}
              <span class="life-age" style:left="{a.x + 3}px" style:top="{y}px">{a.age}</span>
            {/each}
            {#if tr.ghost}
              <i class="life-ghost" style:left="{tr.ghost.x0}px" style:width="{tr.ghost.x1 - tr.ghost.x0}px" style:top="{y}px" data-testid="timeline-ghost"></i>
              <i class="life-ghost-dot" style:left="{tr.ghost.x1}px" style:top="{y}px"></i>
            {/if}
            <div
              class="life-hit"
              role="presentation"
              style:top="{y - 9}px"
              data-testid="timeline-life"
              data-entry={tr.life.entry}
              onpointermove={(e) => scrub(e, tr)}
              onpointerleave={endScrub}
            ></div>
            {#if probe && probe.entry === tr.life.entry}
              <i class="life-probe" class:is-ghost={probe.ghost} style:left="{probe.x}px" style:top="{y - 9}px"></i>
              <span class="probe-age" class:is-ghost={probe.ghost} style:left="{probe.x + 6}px" style:top="{y - 18}px" data-testid="timeline-probe">{probe.ghost ? t('timeline.probe.ghost') : t('timeline.probe.age', { age: probe.age })}</span>
            {/if}
          {/each}
        </div>
      </div>
    {/if}

    {#each lanes as lane (lane.id)}
      {@const shut = collapsed.has(lane.id)}
      <div class="map-row lane-row" data-testid="timeline-lane" data-lane={lane.id}>
        <div class="row-lab lane-lab">
          <span class="lane-rn">{lane.roman}</span>
          <button type="button" class="lane-nm" aria-expanded={!shut} data-testid="timeline-lane-toggle" onclick={() => ontogglelane(lane.id)}><i aria-hidden="true">{shut ? '▸' : '▾'}</i><span>{lane.name}</span></button>
          <span class="lane-ct">{lane.echoes ? t('timeline.lane.countEcho', { n: lane.primary, echoes: lane.echoes }) : t('timeline.lane.count', { n: lane.primary })}</span>
        </div>
        <div class="chart" class:shut style:height="{laneHeight(lane)}px">
          {#each shut ? [] : lane.slips as s (`${s.item.id}${s.echo}`)}
            {@const top = LANE_PAD + s.row * ROW_H}
            {@const warn = !s.echo && flagged.has(s.item.id)}
            {@const sel = timeline.selected === s.item.id}
            {@const dragging = drag?.id === s.item.id && drag.moved}
            {@const left = s.x - 4 + (dragging ? drag!.dx : 0)}
            <i class="anchor-stem c-{tintOf(s.item)}" class:circa={s.item.start.circa} class:warn style:left="{s.x}px" style:top="{top}px" style:height="10px"></i>
            {#if s.endX !== null && !s.echo && s.endX - s.x > 6}
              <i class="dur-bracket c-{tintOf(s.item)}" style:left="{s.x}px" style:width="{s.endX - s.x}px" style:top="{top + 2}px" data-testid="timeline-duration"></i>
            {/if}
            {#if s.item.start.circa && !s.echo}
              <i class="span-circa" style:left="{s.x - 30}px" style:width="{s.w + 60}px" style:top="{top + 6}px"></i>
            {/if}
            {#if s.echo}
              <button
                type="button"
                class="echo c-{tintOf(s.item)}"
                class:sel
                class:is-cross-lit={timeline.hover === s.item.id}
                class:is-char-dim={dimmed(s.item)}
                style:left="{left}px"
                style:top="{top + 10}px"
                style:width="{s.w}px"
                data-testid="timeline-echo"
                data-id={s.item.id}
                use:tip={t('timeline.echoTip', { title: itemTitle(s.item) })}
                onpointerenter={() => (timeline.hover = s.item.id)}
                onpointerleave={() => (timeline.hover = null)}
                onclick={() => onselect(s.item.id)}
              >
                <b aria-hidden="true">↳</b><em aria-hidden="true">{itemTitle(s.item)}</em><span class="vh">{slipLabel(s)}</span>
              </button>
            {:else}
              <button
                type="button"
                class="card c-{tintOf(s.item)}"
                class:circa={s.item.start.circa}
                class:warn
                class:sel
                class:dragged={dragging}
                class:is-cross-lit={timeline.hover === s.item.id && !sel}
                class:is-char-dim={dimmed(s.item)}
                class:is-char-spot={!!timeline.spot && !dimmed(s.item)}
                style:left="{left}px"
                style:top="{top + 10}px"
                style:width="{s.w}px"
                aria-pressed={sel}
                data-testid="timeline-slip"
                data-id={s.item.id}
                data-source={s.item.source}
                data-flagged={warn || undefined}
                data-flashback={s.flashback || undefined}
                data-dim={dimmed(s.item) || undefined}
                use:tip={slipTip(s)}
                onpointerenter={() => (timeline.hover = s.item.id)}
                onpointerleave={() => (timeline.hover = null)}
                onpointerdown={(e) => down(e, s)}
                onpointermove={move}
                onpointerup={() => void up(s)}
                onpointercancel={() => (drag = null)}
                onclick={() => click(s)}
                onkeydown={(e) => key(e, s)}
              >
                <span class="vh">{slipLabel(s)}</span>
                <span class="c-vis" aria-hidden="true">
                <span class="c-top">
                  <span class="c-dt">{s.item.display_short}</span>
                  {#if s.item.source === 'scene' && cueText(s.item)}
                    <span class="c-sig" class:fb={s.flashback}>{s.flashback ? `${t('timeline.mark.flashback')} ` : ''}{cueText(s.item)}</span>
                  {:else if s.item.source === 'event'}
                    <span class="c-sig">{t('timeline.source.event')}</span>
                  {:else if s.item.source === 'codex'}
                    <span class="c-sig">{t('timeline.source.codex')}</span>
                  {/if}
                </span>
                <span class="c-tt">{itemTitle(s.item)}</span>
                {#if s.item.cast.length || s.item.start.circa}
                  <span class="c-ft">
                    {#each castBits(s.item) as c, ci (ci)}
                      {#if ci > 0}<span aria-hidden="true">·</span>{/if}
                      {#if c.issue}
                        <span class="w-shu" data-testid="timeline-ring">
                          {c.name}
                          {c.issue === 'after_death' ? '†' : t('timeline.unborn')}
                          <svg class="pencil-ring" viewBox="0 0 62 14" preserveAspectRatio="none" aria-hidden="true"><path d={RING} /></svg>
                        </span>
                      {:else}
                        <span>{c.name}{#if c.age !== null}&nbsp;<span class="age-k">{c.age}</span>{/if}</span>
                      {/if}
                    {/each}
                    {#if s.item.start.circa}<span class="circa-tag">{t('timeline.circa')}</span>{/if}
                  </span>
                {/if}
                {#if warn}<span class="c-qy">{t('timeline.mark.qy')}</span>{/if}
                </span>
              </button>
            {/if}
          {/each}
        </div>
      </div>
    {/each}

    <div class="over" aria-hidden="true">
      {#each folds as f (f.id)}
        <div class="seam-col" class:open={f.unfolded} class:is-fold-hover={hoverFold === f.id} style:left="{f.x}px" style:width="{f.w}px">
          {#if !f.unfolded}
            <svg class="stitch-svg"><defs><pattern id="{uid}-st" width="10" height="14" patternUnits="userSpaceOnUse"><path d="M2.5 3.5l5 5M7.5 3.5l-5 5" /></pattern></defs><rect width="10" height="100%" fill="url(#{uid}-st)" /></svg>
          {/if}
        </div>
      {/each}
      {#each plumbs as p (p.x)}
        <i class="sim-plumb" class:is-lit={!!timeline.hover && p.ids.includes(timeline.hover)} style:left="{p.x}px" data-testid="timeline-plumb"></i>
        <span class="sim-tag" style:left="{p.x}px" style:top="{tagTop}px"><span class="sim-bar">‖</span><span>{hhmm(p.minute)}</span></span>
      {/each}
      {#if previewX !== null}
        <i class="preview-pin" style:left="{previewX}px" data-testid="timeline-preview"></i>
      {/if}
    </div>
  </div>
</div>
<i class="edge l" aria-hidden="true"></i>
<i class="edge r" aria-hidden="true"></i>
</div>

<style>
  .map-wrap {
    position: relative;
  }
  .edge {
    position: absolute;
    top: 0;
    bottom: 6px;
    width: 24px;
    z-index: 10;
    pointer-events: none;
    opacity: 0;
    transition: opacity 0.18s var(--ease);
  }
  .edge.l {
    left: var(--gutter);
    background: linear-gradient(90deg, var(--bg), transparent);
  }
  .edge.r {
    right: 0;
    background: linear-gradient(270deg, var(--bg) 15%, color-mix(in oklab, var(--bg) 70%, transparent) 55%, transparent);
  }
  .fade-l .edge.l,
  .fade-r .edge.r {
    opacity: 1;
  }
  .map-scroll {
    overflow-x: auto;
    overflow-y: visible;
    scrollbar-width: thin;
    scrollbar-color: var(--line) transparent;
    padding-bottom: 6px;
  }
  .map {
    position: relative;
    width: max-content;
    min-width: 100%;
    border-top: 1px solid var(--line);
  }
  .map-row {
    display: grid;
    grid-template-columns: var(--gutter) var(--chart-w);
    position: relative;
  }
  .row-lab {
    position: sticky;
    left: 0;
    z-index: 8;
    background: var(--bg);
    border-right: 1px solid var(--line-soft);
    border-bottom: 1px solid var(--line-soft);
    padding: 7px 10px 7px 2px;
    min-width: 0;
  }
  .chart {
    position: relative;
    box-sizing: content-box;
    min-width: 0;
    border-bottom: 1px solid var(--line-soft);
  }
  .over {
    position: absolute;
    top: 0;
    bottom: 0;
    left: var(--gutter);
    width: var(--chart-w);
    pointer-events: none;
    z-index: 1;
  }
  .ruler-row {
    --ruler-bg: color-mix(in oklab, var(--bg-rail) 78%, var(--bg));
  }
  .ruler-row,
  .ruler-row .row-lab {
    background: var(--ruler-bg);
  }
  .r-cue {
    display: flex;
    align-items: baseline;
    gap: 4px;
    margin-top: 3px;
    font-size: 12px;
    line-height: 1.2;
    color: var(--ink-2);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .r-cue-a {
    flex: none;
    color: var(--ink-3);
  }
  .ruler-row .row-lab,
  .ruler-row .chart {
    border-bottom: 2px solid var(--line);
  }
  .ruler-row .row-lab {
    display: flex;
    flex-direction: column;
    justify-content: center;
    gap: 2px;
    padding-top: 4px;
    padding-bottom: 4px;
  }
  .ruler-row:not(.dual) .row-lab.cued .r-k {
    display: none;
  }
  .r-k,
  .l-head {
    font-size: 9.5px;
    letter-spacing: 0.1em;
    text-transform: uppercase;
    color: var(--ink-3);
  }
  .r-cal {
    font-family: var(--serif);
    font-size: 13px;
    color: var(--ink);
    line-height: 1.2;
  }
  .r-cal2 {
    font-size: 10px;
    color: var(--ink-3);
    margin-top: 2px;
    padding-top: 2px;
    border-top: 1px solid var(--line-soft);
  }
  .ruler-row .chart {
    height: 46px;
  }
  .ruler-row.dual .chart {
    height: 78px;
  }
  .r-edge {
    position: absolute;
    left: 0;
    right: 0;
    top: 41px;
    height: 1px;
    background: color-mix(in oklab, var(--ink-3) 50%, transparent);
  }
  .r-edge.second {
    top: 68px;
    opacity: 0.5;
  }
  .r-tk {
    position: absolute;
    top: 36px;
    width: 1px;
    height: 5px;
    background: var(--ink-3);
  }
  .r-tk.maj {
    top: 30px;
    height: 11px;
    background: var(--ink-2);
  }
  .r-tk.second {
    top: 62px;
    height: 6px;
    opacity: 0.7;
  }
  .r-lbl {
    position: absolute;
    top: 3px;
    transform: translateX(-50%);
    padding: 0 3px;
    background: var(--ruler-bg);
    white-space: nowrap;
    font-family: var(--serif);
    font-size: 13px;
    color: var(--ink);
    font-variant-numeric: oldstyle-nums proportional-nums;
    z-index: 2;
    pointer-events: none;
  }
  .r-lbl[data-align='start'] {
    transform: translateX(-3px);
  }
  .r-lbl[data-align='end'] {
    transform: translateX(calc(-100% + 3px));
  }
  .r-lbl.minor {
    top: 22px;
    font-family: var(--sans);
    font-size: 10px;
    color: var(--ink-3);
    font-variant-numeric: tabular-nums;
  }
  .r-lbl.second[data-align='start'] {
    transform: translateX(0);
  }
  .r-lbl.second {
    top: 47px;
    font-family: var(--sans);
    font-size: 10px;
    color: var(--ink-2);
    font-variant-numeric: tabular-nums;
  }
  .seam-col {
    position: absolute;
    top: 0;
    bottom: 0;
    background:
      linear-gradient(90deg, transparent 0%, color-mix(in oklab, var(--shadow) 16%, transparent) 47%, color-mix(in oklab, var(--ink) 9%, transparent) 50%, transparent 54%, color-mix(in oklab, var(--shadow) 5%, transparent) 100%),
      color-mix(in oklab, var(--bg-rail) 64%, transparent);
    border-left: 1px solid var(--line-soft);
    border-right: 1px solid var(--line-soft);
    transition: background-color 0.22s var(--ease);
  }
  .seam-col.is-fold-hover {
    background:
      linear-gradient(90deg, transparent 0%, color-mix(in oklab, var(--shadow) 10%, transparent) 38%, color-mix(in oklab, var(--ink) 9%, transparent) 50%, color-mix(in oklab, var(--shadow) 10%, transparent) 62%, transparent 100%),
      color-mix(in oklch, var(--akari) 7%, var(--bg-hover));
    border-color: color-mix(in oklch, var(--akari) 45%, var(--line));
  }
  .seam-col.open {
    background: color-mix(in oklab, var(--bg-rail) 34%, transparent);
  }
  .stitch-svg {
    position: absolute;
    left: 50%;
    top: 0;
    width: 10px;
    height: 100%;
    transform: translateX(-50%);
    color: var(--ink-3);
    opacity: 0.55;
  }
  .seam-col.is-fold-hover .stitch-svg {
    opacity: 1;
    color: var(--akari);
  }
  .stitch-svg path {
    stroke: currentColor;
    stroke-width: 1;
    fill: none;
    stroke-linecap: round;
  }
  .fold-btn {
    position: absolute;
    top: 16px;
    transform: translateX(-50%);
    z-index: 4;
    display: inline-flex;
    align-items: center;
    gap: 3px;
    min-height: 22px;
    padding: 2px 6px;
    background: var(--bg);
    border-top: 1px solid var(--line);
    border-bottom: 1px solid var(--line);
    color: var(--ink-2);
    font-family: var(--serif);
    font-style: italic;
    font-size: 11px;
    white-space: nowrap;
    font-variant-numeric: tabular-nums;
  }
  .fold-btn:hover,
  .fold-btn.is-fold-hover {
    color: var(--ink);
    border-color: var(--akari);
    background: var(--bg-raise);
  }
  .fold-btn[aria-expanded='true'] {
    color: var(--akari);
    border-color: var(--akari);
    top: 4px;
    font-style: normal;
    font-family: var(--sans);
    font-size: 10px;
  }
  .fold-slash {
    display: inline-block;
    position: relative;
    width: 7px;
    height: 9px;
  }
  .fold-slash::before,
  .fold-slash::after {
    content: '';
    position: absolute;
    top: 1px;
    left: 1px;
    width: 1px;
    height: 7px;
    background: currentColor;
    transform: skewX(-24deg);
  }
  .fold-slash::after {
    left: 4.5px;
  }
  .sim-plumb {
    position: absolute;
    top: 46px;
    bottom: 0;
    width: 1px;
    background: repeating-linear-gradient(to bottom, color-mix(in oklch, var(--akari) 52%, transparent) 0 4px, transparent 4px 7px);
  }
  .sim-plumb.is-lit {
    width: 2px;
    background: var(--akari);
    box-shadow: 0 0 10px color-mix(in oklch, var(--akari) 55%, transparent);
  }
  .sim-tag {
    position: absolute;
    display: inline-flex;
    align-items: baseline;
    gap: 3px;
    transform: translateX(-50%);
    font-family: var(--sans);
    font-style: normal;
    font-size: 10px;
    font-variant-numeric: tabular-nums;
    letter-spacing: 0.02em;
    line-height: 1.4;
    color: var(--akari);
    background: var(--bg);
    padding: 0 4px;
    white-space: nowrap;
  }
  .sim-bar {
    letter-spacing: 0;
  }
  .ruler-row.dual ~ .over .sim-plumb {
    top: 78px;
  }
  .preview-pin {
    position: absolute;
    top: 0;
    bottom: 0;
    width: 2px;
    background: repeating-linear-gradient(to bottom, var(--akari) 0 6px, transparent 6px 10px);
  }
  .lives-row,
  .lives-row .row-lab {
    background: color-mix(in oklch, var(--kaki) 3.5%, var(--bg));
  }
  :global(:root[data-theme='light']) .lives-row,
  :global(:root[data-theme='light']) .lives-row .row-lab {
    background: color-mix(in oklab, var(--bg-rail) 38%, var(--bg));
  }
  :global(:root[data-theme='light']) .seam-col:not(.is-fold-hover):not(.open) {
    background: color-mix(in oklab, var(--bg-rail) 68%, var(--bg));
  }
  .lives-row .row-lab {
    padding-top: 3px;
    padding-bottom: 3px;
  }
  .lives-row .l-head {
    line-height: 1.1;
  }
  .l-who {
    height: 18px;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 4px;
    font-family: var(--serif);
    font-size: 11.5px;
    color: color-mix(in oklch, var(--kaki) 86%, var(--ink));
    white-space: nowrap;
    overflow: hidden;
    padding: 0 2px;
    border-radius: 2px;
  }
  .l-who.is-spot {
    background: color-mix(in oklch, var(--kaki) 14%, transparent);
  }
  .l-who small {
    flex: none;
    font-family: var(--sans);
    font-size: 9.5px;
    color: var(--ink-3);
    font-variant-numeric: tabular-nums;
  }
  .l-who > span {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .life-hit {
    position: absolute;
    left: 0;
    right: 0;
    height: 18px;
    z-index: 5;
    cursor: crosshair;
  }
  .life-hit:hover {
    background: color-mix(in oklch, var(--kaki) 7%, transparent);
  }
  .life-probe {
    position: absolute;
    height: 18px;
    width: 1.5px;
    background: var(--akari);
    z-index: 6;
    pointer-events: none;
  }
  .life-probe.is-ghost,
  .probe-age.is-ghost {
    background: var(--shu);
  }
  .probe-age {
    position: absolute;
    z-index: 7;
    padding: 0 4px;
    font-size: 10px;
    color: var(--bg);
    background: var(--akari);
    border-radius: 2px;
    white-space: nowrap;
    pointer-events: none;
  }
  .life-seg {
    position: absolute;
    height: 1.5px;
    background: var(--kaki);
    margin-top: -0.75px;
    z-index: 2;
    pointer-events: none;
  }
  .life-seg.tail {
    background: linear-gradient(90deg, var(--kaki) 85%, transparent);
  }
  .life-b {
    position: absolute;
    width: 6px;
    height: 6px;
    border-radius: 50%;
    border: 1.2px solid var(--kaki);
    background: var(--bg);
    margin: -3px 0 0 -3px;
    z-index: 3;
  }
  .life-d {
    position: absolute;
    width: 1.5px;
    height: 9px;
    background: var(--kaki);
    margin: -4.5px 0 0 -0.75px;
    z-index: 3;
  }
  .life-dag {
    position: absolute;
    font-size: 10px;
    color: color-mix(in oklch, var(--kaki) 86%, var(--ink));
    pointer-events: none;
  }
  .life-age {
    position: absolute;
    font-size: 9.5px;
    color: color-mix(in oklch, var(--kaki) 86%, var(--ink));
    margin-top: -13px;
    white-space: nowrap;
    font-variant-numeric: tabular-nums;
    background: color-mix(in oklab, var(--bg) 82%, transparent);
    padding: 0 2px;
    z-index: 3;
    pointer-events: none;
  }
  .life-ghost {
    position: absolute;
    height: 0;
    border-top: 1.5px dotted var(--shu);
    margin-top: -0.75px;
    z-index: 3;
  }
  .life-ghost-dot {
    position: absolute;
    width: 5.5px;
    height: 5.5px;
    border-radius: 50%;
    background: var(--shu);
    margin: -2.75px 0 0 -2.75px;
    z-index: 4;
  }
  .lane-lab {
    display: flex;
    flex-direction: column;
    justify-content: center;
    gap: 1px;
  }
  .lane-rn {
    font-family: var(--serif);
    font-size: 10.5px;
    letter-spacing: 0.18em;
    color: var(--ink-3);
  }
  .lane-nm {
    display: flex;
    align-items: baseline;
    gap: 5px;
    min-height: 24px;
    padding: 0;
    text-align: left;
    font-family: var(--serif);
    font-size: 13.5px;
    color: var(--ink);
    line-height: 1.2;
    overflow-wrap: anywhere;
  }
  .lane-nm:hover i {
    color: var(--akari);
  }
  .lane-nm i {
    flex: none;
    width: 8px;
    font-style: normal;
    font-family: var(--sans);
    font-size: 10px;
    line-height: 1;
    color: var(--ink-3);
  }
  .chart.shut {
    background: repeating-linear-gradient(90deg, var(--line-soft) 0 3px, transparent 3px 8px) left center / 100% 1px no-repeat;
  }
  :global(:is([data-platform='android'], [data-platform='ios'])) .lane-nm {
    min-height: 44px;
    align-items: center;
  }
  .lane-ct {
    font-size: 10px;
    color: var(--ink-3);
    font-variant-numeric: tabular-nums;
    padding-left: 12px;
  }
  .anchor-stem {
    position: absolute;
    width: 1px;
    background: color-mix(in oklch, var(--c) 68%, var(--line));
    z-index: 2;
    pointer-events: none;
  }
  .anchor-stem::before {
    content: '';
    position: absolute;
    top: -2.5px;
    left: -2.5px;
    width: 5px;
    height: 5px;
    transform: rotate(45deg);
    background: var(--c);
  }
  .anchor-stem.circa::before {
    background: var(--bg);
    border: 1.2px solid var(--nezumi);
  }
  .anchor-stem.warn,
  .anchor-stem.warn::before {
    background: var(--shu);
  }
  .dur-bracket {
    position: absolute;
    height: 4px;
    border: 1px solid var(--c);
    border-bottom: 0;
    z-index: 2;
    pointer-events: none;
  }
  .span-circa {
    position: absolute;
    height: 2px;
    background: repeating-linear-gradient(90deg, var(--nezumi) 0 4px, transparent 4px 7px);
    mask-image: linear-gradient(90deg, transparent, black 28%, black 72%, transparent);
    z-index: 2;
    pointer-events: none;
  }
  .card {
    position: absolute;
    z-index: 3;
    display: block;
    background: var(--bg-raise);
    border: 1px solid var(--line-soft);
    border-top: 2px solid var(--c, var(--ink-3));
    border-radius: var(--radius-card);
    padding: 3.5px 7px 4px;
    text-align: left;
    box-shadow:
      0 1px 0 var(--line-soft),
      0 8px 16px -14px var(--shadow);
    transition:
      border-color 0.18s var(--ease),
      background 0.18s var(--ease),
      opacity 0.18s var(--ease),
      box-shadow 0.18s var(--ease);
    touch-action: pan-y;
  }
  .card:hover {
    background: var(--bg-hover);
    border-color: var(--line);
    border-top-color: var(--c, var(--ink-2));
    z-index: 6;
  }
  .card.sel,
  .card.sel:hover {
    border-color: var(--akari);
    border-top-color: var(--akari);
    box-shadow: 0 0 0 1px color-mix(in oklch, var(--akari) 36%, transparent);
    z-index: 6;
  }
  .card.is-cross-lit,
  .echo.is-cross-lit {
    border-color: var(--akari);
    box-shadow: 0 0 0 2px color-mix(in oklch, var(--akari) 40%, transparent);
    z-index: 7;
  }
  .card.dragged {
    opacity: 0.85;
    border-style: dashed;
    border-color: var(--akari);
    z-index: 9;
    cursor: grabbing;
  }
  .card.is-char-dim,
  .echo.is-char-dim {
    opacity: 0.26;
  }
  .card.circa {
    border-style: dashed;
    border-color: color-mix(in oklch, var(--nezumi) 62%, transparent);
    border-top: 2px dashed var(--fuji);
    background: color-mix(in oklab, var(--bg-raise) 62%, var(--bg));
  }
  .card.circa .c-tt {
    font-style: italic;
    color: var(--ink-2);
  }
  .card.warn::before {
    content: '';
    position: absolute;
    right: -1px;
    top: -2px;
    border-top: 9px solid var(--shu);
    border-left: 9px solid transparent;
  }
  .c-vis {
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
  .c-qy {
    position: absolute;
    right: 11px;
    top: 3px;
    font-family: var(--serif);
    font-style: italic;
    font-size: 11px;
    color: color-mix(in oklch, var(--shu) 88%, var(--ink));
    line-height: 1;
  }
  .card.warn .c-top {
    padding-right: 26px;
  }
  .c-top {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 4px;
    font-size: 10px;
    color: var(--ink-3);
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
    overflow: hidden;
  }
  .c-dt {
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .c-sig {
    font-family: var(--serif);
    font-style: italic;
    font-size: 10px;
    color: var(--ink-3);
    flex: none;
  }
  .c-sig.fb {
    color: color-mix(in oklch, var(--kuchiba) 86%, var(--ink));
  }
  .c-tt {
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
    margin-top: 1.5px;
    font-family: var(--serif);
    font-size: 12.5px;
    line-height: 1.18;
    color: var(--ink);
    overflow-wrap: break-word;
  }
  .c-ft {
    display: flex;
    align-items: baseline;
    gap: 5px;
    margin-top: 3px;
    font-size: 10px;
    color: var(--ink-3);
    white-space: nowrap;
    font-variant-numeric: tabular-nums;
  }
  .age-k {
    color: color-mix(in oklch, var(--kaki) 86%, var(--ink));
    font-family: var(--serif);
    font-size: 10.5px;
  }
  .circa-tag {
    font-family: var(--serif);
    font-style: italic;
  }
  .w-shu {
    position: relative;
    display: inline-block;
    color: color-mix(in oklch, var(--shu) 88%, var(--ink));
    font-family: var(--serif);
    font-style: italic;
    white-space: nowrap;
    padding: 0 2px;
  }
  .pencil-ring {
    position: absolute;
    left: -5px;
    top: -3px;
    width: calc(100% + 10px);
    height: calc(100% + 6px);
    overflow: visible;
    pointer-events: none;
  }
  .pencil-ring path {
    fill: none;
    stroke: var(--shu);
    stroke-width: 1.05;
    stroke-linecap: round;
    vector-effect: non-scaling-stroke;
  }
  .echo {
    position: absolute;
    z-index: 3;
    display: flex;
    align-items: baseline;
    gap: 4px;
    padding: 4px 7px;
    background: color-mix(in oklab, var(--bg-drawer) 76%, transparent);
    border: 1px dashed var(--line);
    border-radius: var(--radius-card);
    color: var(--ink-3);
    font-size: 11px;
    white-space: nowrap;
    overflow: hidden;
  }
  .echo:hover,
  .echo.sel {
    border-color: var(--akari);
    color: var(--ink);
    z-index: 6;
  }
  .echo b {
    font-weight: 400;
    color: var(--c);
    flex: none;
  }
  .echo em {
    font-family: var(--serif);
    font-style: italic;
    font-size: 11.5px;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  @media (prefers-reduced-motion: reduce) {
    .edge,
    .card,
    .seam-col {
      transition: none;
    }
  }
</style>
