<script lang="ts">
  import { t } from '../../i18n';
  import type { TimelineSnapshot } from '../../ipc/types/TimelineSnapshot';
  import { timeline } from '../../stores/timeline.svelte';
  import type { Cluster } from '../../timeline/layout';
  import { itemTitle, shortName, tintOf } from '../../timeline/text';
  import { tip } from '../../timeline/tip';

  interface Props {
    snap: TimelineSnapshot;
    clusters: Cluster[];
    visible: ReadonlySet<string> | null;
    flagged: ReadonlySet<string>;
    onfocus: (id: string | null) => void;
    onpick: (id: string) => void;
  }
  let { snap, clusters, visible, flagged, onfocus, onpick }: Props = $props();

  const EDGE = 1.5;
  const span = $derived.by(() => {
    let lo = Infinity;
    let hi = -Infinity;
    for (const i of snap.items) {
      lo = Math.min(lo, i.start.day);
      hi = Math.max(hi, i.end?.day ?? i.start.day);
    }
    if (timeline.lifespans) {
      for (const l of snap.lives) {
        for (const d of [l.born, l.died]) {
          if (d) {
            lo = Math.min(lo, d.day);
            hi = Math.max(hi, d.day);
          }
        }
      }
    }
    if (!Number.isFinite(lo)) return null;
    const pad = Math.max(30, (hi - lo) * 0.02);
    return { lo: lo - pad, hi: hi + pad };
  });
  const pct = (day: number) => (span ? EDGE + ((day - span.lo) / Math.max(1, span.hi - span.lo)) * (100 - EDGE * 2) : 0);
  const marks = $derived.by(() => {
    const out: { day: number; label: string }[] = [];
    let last = -Infinity;
    for (const y of snap.years) {
      const p = pct(y.day);
      if (p < 0 || p > 100 || p - last < 9) continue;
      out.push(y);
      last = p;
    }
    return out;
  });
  const focused = $derived(clusters.find((c) => c.id === timeline.focusSeg) ?? null);
  const bracket = $derived(focused && span ? { left: pct(focused.from), width: Math.max(1.2, pct(focused.to) - pct(focused.from)) } : { left: EDGE * 0.4, width: 100 - EDGE * 0.8 });
  const pins = $derived(snap.items.filter((i) => i.source !== 'codex' || i.codex_field === 'date'));
  const lives = $derived(timeline.lifespans ? snap.lives.slice(0, 4) : []);
</script>

<section class="macro-band" aria-label={t('timeline.horizon')} data-testid="timeline-horizon">
  <div class="macro-bar">
    <div class="macro-left">
      <span class="macro-num" aria-hidden="true">{t('timeline.horizonNum')}</span>
      <span class="macro-k">{t('timeline.horizon')}</span>
      <div class="clusters" role="group" aria-label={t('timeline.eras')}>
        <button type="button" class="cluster-btn" aria-pressed={!timeline.focusSeg} data-testid="timeline-era-all" onclick={() => onfocus(null)}>{t('timeline.allEras')}</button>
        {#each clusters as c (c.id)}
          <button type="button" class="cluster-btn" aria-pressed={timeline.focusSeg === c.id} data-testid="timeline-era" onclick={() => onfocus(c.id)}>{c.label}</button>
        {/each}
      </div>
    </div>
    <span class="macro-hint">{t('timeline.horizonHint', { n: clusters.length })}</span>
  </div>
  <div class="macro-track" class:no-lives={!lives.length} style:height={lives.length ? `${32 + lives.length * 12}px` : undefined}>
    <div class="macro-axis"></div>
    {#each marks as m (m.day)}
      <div class="macro-tick" style:left="{pct(m.day)}%"><span>{m.label}</span><i></i></div>
    {/each}
    <div class="macro-bracket" style:left="{bracket.left}%" style:width="{bracket.width}%" aria-hidden="true"><i class="tl"></i><i class="tr"></i><i class="bl"></i><i class="br"></i></div>
    {#each pins as p (p.id)}
      <button
        type="button"
        class="m-pin c-{tintOf(p)}"
        class:circa={p.start.circa}
        class:warn={flagged.has(p.id)}
        class:sel={timeline.selected === p.id}
        class:is-cross-lit={timeline.hover === p.id}
        class:is-dim={!!visible && !visible.has(p.id)}
        style:left="{pct(p.start.day)}%"
        aria-label={`${itemTitle(p)} · ${p.display}`}
        data-testid="timeline-pin"
        data-id={p.id}
        tabindex="-1"
        use:tip={`${itemTitle(p)} · ${p.display}`}
        onpointerenter={() => (timeline.hover = p.id)}
        onpointerleave={() => (timeline.hover = null)}
        onclick={() => onpick(p.id)}
      ></button>
    {/each}
    {#if lives.length}
      <div class="macro-lives" aria-hidden="true">
        {#each lives as l (l.entry)}
          {@const a = pct(l.born?.day ?? span?.lo ?? 0)}
          {@const b = l.died ? pct(l.died.day) : 100 - EDGE}
          <div class="ml-row">
            <span class="ml-lbl" class:after={a < 10} style:left="{a < 10 ? b : a}%">{shortName(l.name)}{l.died ? ' †' : ''}</span>
            <span class="ml-line" class:open-end={!l.died} style:left="{a}%" style:width="{Math.max(0.4, b - a)}%"></span>
            {#if l.born}<span class="ml-b" style:left="{a}%"></span>{/if}
            {#if l.died}<span class="ml-d" style:left="{b}%"></span>{/if}
          </div>
        {/each}
      </div>
    {/if}
  </div>
</section>

<style>
  .macro-band {
    padding: 6px 0 6px;
    border-top: 3px double var(--line);
  }
  .macro-bar {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 4px 12px;
    margin-bottom: 4px;
  }
  .macro-left,
  .clusters {
    display: flex;
    align-items: baseline;
    flex-wrap: wrap;
    gap: 4px 12px;
  }
  .macro-num {
    font-family: var(--serif);
    font-style: italic;
    font-size: 12px;
    color: var(--akari);
  }
  .macro-k {
    font-size: 10px;
    letter-spacing: 0.11em;
    text-transform: uppercase;
    color: var(--ink-3);
  }
  .cluster-btn {
    position: relative;
    min-height: 24px;
    font-size: 12px;
    color: var(--ink-3);
    font-variant-numeric: tabular-nums;
    transition: color 0.16s var(--ease);
  }
  .cluster-btn:hover {
    color: var(--ink-2);
  }
  .cluster-btn[aria-pressed='true'] {
    color: var(--ink);
    font-family: var(--serif);
    font-style: italic;
    font-size: 12.5px;
  }
  .cluster-btn[aria-pressed='true']::after {
    content: '';
    position: absolute;
    left: 0;
    right: 0;
    bottom: 2px;
    height: 1.5px;
    background: var(--akari);
  }
  .macro-hint {
    font-family: var(--serif);
    font-style: italic;
    font-size: 11.5px;
    color: var(--ink-3);
  }
  .macro-track {
    position: relative;
    height: 56px;
    background: color-mix(in oklab, var(--bg-rail) 68%, var(--bg));
    border-top: 1px solid var(--line);
    border-bottom: 1px solid var(--line);
    overflow: hidden;
    user-select: none;
  }
  .macro-track.no-lives {
    height: 36px;
  }
  .macro-axis {
    position: absolute;
    left: 12px;
    right: 12px;
    top: 24px;
    height: 1px;
    background: var(--line);
  }
  .macro-tick {
    position: absolute;
    top: 2px;
    transform: translateX(-50%);
    display: flex;
    flex-direction: column;
    align-items: center;
    pointer-events: none;
  }
  .macro-tick span {
    font-family: var(--serif);
    font-size: 10px;
    line-height: 1.1;
    color: var(--ink-3);
    white-space: nowrap;
  }
  .macro-tick i {
    width: 1px;
    height: 5px;
    background: var(--line-soft);
    margin-top: 2px;
  }
  .macro-bracket {
    position: absolute;
    top: 0;
    bottom: 0;
    background: linear-gradient(to bottom, color-mix(in oklch, var(--akari) 11%, transparent), color-mix(in oklch, var(--akari) 4%, transparent) 55%, color-mix(in oklch, var(--akari) 10%, transparent));
    border-left: 1px solid color-mix(in oklch, var(--akari) 80%, transparent);
    border-right: 1px solid color-mix(in oklch, var(--akari) 80%, transparent);
    pointer-events: none;
    transition:
      left 0.28s var(--ease),
      width 0.28s var(--ease);
    z-index: 2;
  }
  .macro-bracket i {
    position: absolute;
    width: 7px;
    height: 2px;
    background: var(--akari);
  }
  .macro-bracket .tl {
    top: 0;
    left: 0;
  }
  .macro-bracket .tr {
    top: 0;
    right: 0;
  }
  .macro-bracket .bl {
    bottom: 0;
    left: 0;
  }
  .macro-bracket .br {
    bottom: 0;
    right: 0;
  }
  .m-pin {
    position: absolute;
    top: 15px;
    width: 12px;
    height: 18px;
    transform: translateX(-50%);
    z-index: 4;
  }
  .m-pin::before {
    content: '';
    position: absolute;
    left: 50%;
    top: 4px;
    width: 2.5px;
    height: 11px;
    transform: translateX(-50%);
    background: var(--c, var(--ink-2));
  }
  .m-pin::after {
    content: '';
    position: absolute;
    top: 1px;
    left: 50%;
    width: 5.5px;
    height: 5.5px;
    border-radius: 50%;
    transform: translateX(-50%);
    background: var(--c, var(--ink-2));
    transition:
      transform 0.14s var(--ease),
      box-shadow 0.14s var(--ease);
  }
  .m-pin.circa::before {
    width: 1px;
    background: transparent;
    border-left: 1.5px dashed var(--nezumi);
  }
  .m-pin.circa::after {
    background: var(--bg);
    border: 1.5px solid var(--nezumi);
  }
  .m-pin.warn::before,
  .m-pin.warn::after {
    background: var(--shu);
  }
  .m-pin.warn::after {
    box-shadow: 0 0 0 2.5px color-mix(in oklch, var(--shu) 28%, transparent);
  }
  .m-pin.sel::after,
  .m-pin.is-cross-lit::after {
    box-shadow: 0 0 0 3px color-mix(in oklch, var(--akari) 65%, transparent);
    transform: translateX(-50%) scale(1.22);
  }
  .m-pin.is-dim {
    opacity: 0.25;
  }
  .macro-lives {
    position: absolute;
    left: 0;
    right: 0;
    bottom: 2px;
    pointer-events: none;
    z-index: 2;
  }
  .ml-row {
    position: relative;
    height: 12px;
  }
  .ml-lbl {
    position: absolute;
    top: -1px;
    transform: translateX(-100%);
    padding-right: 6px;
    font-family: var(--serif);
    font-style: italic;
    font-size: 10.5px;
    line-height: 12px;
    color: var(--kaki);
    white-space: nowrap;
  }
  .ml-lbl.after {
    transform: none;
    padding: 0 0 0 6px;
  }
  .ml-line {
    position: absolute;
    top: 4px;
    height: 1.5px;
    background: repeating-linear-gradient(90deg, color-mix(in oklch, var(--kaki) 82%, transparent) 0 6px, color-mix(in oklch, var(--kaki) 30%, transparent) 6px 8px);
  }
  .ml-line.open-end {
    mask-image: linear-gradient(90deg, black 84%, transparent 100%);
  }
  .ml-b {
    position: absolute;
    top: 2px;
    width: 5px;
    height: 5px;
    border-radius: 50%;
    transform: translateX(-50%);
    background: var(--kaki);
  }
  .ml-d {
    position: absolute;
    top: 0;
    width: 1.5px;
    height: 9px;
    transform: translateX(-50%);
    background: var(--kaki);
  }
  @media (prefers-reduced-motion: reduce) {
    .macro-bracket,
    .m-pin::after {
      transition: none;
    }
  }
</style>
