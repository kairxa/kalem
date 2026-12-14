<script lang="ts">
  import { tick } from 'svelte';
  import { t } from '../../i18n';
  import type { TimelineItem } from '../../ipc/types/TimelineItem';
  import type { TimelineSnapshot } from '../../ipc/types/TimelineSnapshot';
  import { isMobileOs } from '../../platform';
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
  interface PinGroup {
    id: string;
    firstX: number;
    lastX: number;
    centerX: number;
    width: number;
    pins: TimelineItem[];
  }
  let { snap, clusters, visible, flagged, onfocus, onpick }: Props = $props();

  const EDGE = 1.5;
  const PIN_TOUCH = 44;
  const PIN_HALF = PIN_TOUCH / 2;
  const PICKER_W = 240;
  const touchPins = isMobileOs();
  let trackW = $state(0);
  let openGroupId = $state<string | null>(null);
  let bandEl = $state<HTMLElement | null>(null);
  let pickerEl = $state<HTMLElement | null>(null);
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
  const touchGroups = $derived.by((): PinGroup[] => {
    if (!touchPins || !pins.length) return [];
    const w = trackW > 0 ? trackW : 800;
    const maxX = Math.max(PIN_HALF, w - PIN_HALF);
    const positioned = pins
      .map((pin) => ({
        pin,
        x: Math.min(Math.max((pct(pin.start.day) / 100) * w, PIN_HALF), maxX),
      }))
      .sort((a, b) => a.x - b.x || a.pin.id.localeCompare(b.pin.id));
    const groups: PinGroup[] = [];
    for (const { pin, x } of positioned) {
      const prev = groups.at(-1);
      if (!prev || x - prev.lastX >= PIN_TOUCH) {
        groups.push({ id: pin.id, firstX: x, lastX: x, centerX: x, width: PIN_TOUCH, pins: [pin] });
      } else {
        prev.pins.push(pin);
        prev.lastX = x;
        prev.centerX = (prev.firstX + prev.lastX) / 2;
        prev.width = prev.lastX - prev.firstX + PIN_TOUCH;
      }
    }
    return groups;
  });
  const openGroup = $derived(openGroupId ? (touchGroups.find((g) => g.id === openGroupId && g.pins.length > 1) ?? null) : null);

  function pickerLeft(centerX: number): number {
    const w = trackW > 0 ? trackW : 800;
    return Math.min(Math.max(8, Math.round(centerX - PICKER_W / 2)), Math.max(8, w - PICKER_W - 8));
  }

  function closePicker(restoreFocus = false) {
    const id = openGroupId;
    openGroupId = null;
    if (restoreFocus && id) {
      void tick().then(() => {
        bandEl?.querySelector<HTMLElement>(`button[data-group="${CSS.escape(id)}"]`)?.focus();
      });
    }
  }

  function toggleGroup(id: string) {
    if (openGroupId === id) {
      openGroupId = null;
      return;
    }
    openGroupId = id;
    void tick().then(() => {
      const items = pickerEl?.querySelectorAll<HTMLElement>('[role="menuitem"]');
      if (!items?.length) return;
      const active = [...items].find((el) => el.dataset.id === timeline.selected);
      (active ?? items[0]).focus();
    });
  }

  function onPickerKey(e: KeyboardEvent) {
    if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      closePicker(true);
      return;
    }
    if (e.key === 'Tab') {
      closePicker(false);
      return;
    }
    e.stopPropagation();
    if (e.key === 'Enter' || e.key === ' ') return;
    const items = [...(pickerEl?.querySelectorAll<HTMLElement>('[role="menuitem"]') ?? [])];
    if (!items.length) return;
    if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
      e.preventDefault();
      const cur = items.indexOf(document.activeElement as HTMLElement);
      const step = e.key === 'ArrowDown' ? 1 : -1;
      items[(cur + step + items.length) % items.length].focus();
    } else if (e.key === 'Home') {
      e.preventDefault();
      items[0].focus();
    } else if (e.key === 'End') {
      e.preventDefault();
      items[items.length - 1].focus();
    } else if (e.key === 'ArrowLeft' || e.key === 'ArrowRight' || e.ctrlKey || e.metaKey || e.altKey) {
      e.preventDefault();
    }
  }

  $effect(() => {
    if (openGroupId && !openGroup) openGroupId = null;
  });

  $effect(() => {
    if (!openGroup) return;
    const away = (e: PointerEvent) => {
      const target = e.target as Node | null;
      if (pickerEl?.contains(target)) return;
      if (target instanceof Element && target.closest(`button[data-group="${CSS.escape(openGroup.id)}"]`)) return;
      openGroupId = null;
    };
    document.addEventListener('pointerdown', away, true);
    return () => document.removeEventListener('pointerdown', away, true);
  });
</script>

<section class="macro-band" aria-label={t('timeline.horizon')} data-testid="timeline-horizon" bind:this={bandEl}>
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
    <span class="macro-hint">{clusters.length === 1 ? t('timeline.horizonHint1') : t('timeline.horizonHint', { n: clusters.length })}</span>
  </div>
  <div class="macro-track" class:no-lives={!lives.length} style:height={lives.length ? `${32 + lives.length * 12}px` : undefined} bind:clientWidth={trackW}>
    <div class="macro-axis"></div>
    {#each marks as m (m.day)}
      <div class="macro-tick" style:left="{pct(m.day)}%"><span>{m.label}</span><i></i></div>
    {/each}
    <div class="macro-bracket" style:left="{bracket.left}%" style:width="{bracket.width}%" aria-hidden="true"><i class="tl"></i><i class="tr"></i><i class="bl"></i><i class="br"></i></div>
    {#if touchPins}
      {#each touchGroups as g (g.id)}
        {#if g.pins.length === 1}
          {@const p = g.pins[0]}
          <button
            type="button"
            class="m-pin c-{tintOf(p)}"
            class:circa={p.start.circa}
            class:warn={flagged.has(p.id)}
            class:sel={timeline.selected === p.id}
            class:is-cross-lit={timeline.hover === p.id}
            class:is-dim={!!visible && !visible.has(p.id)}
            style:left="{g.centerX}px"
            aria-label={`${itemTitle(p)} · ${p.display}`}
            data-testid="timeline-pin"
            data-id={p.id}
            onclick={() => {
              openGroupId = null;
              onpick(p.id);
            }}
          ></button>
        {:else}
          {#each g.pins as p (p.id)}
            <span
              class="m-pin-dot c-{tintOf(p)}"
              class:circa={p.start.circa}
              class:warn={flagged.has(p.id)}
              class:sel={timeline.selected === p.id}
              class:is-dim={!!visible && !visible.has(p.id)}
              style:left="{pct(p.start.day)}%"
              data-group={g.id}
              data-pin-id={p.id}
              aria-hidden="true"
            ></span>
          {/each}
          <button
            type="button"
            class="m-pin m-pin-group"
            class:warn={g.pins.some((p) => flagged.has(p.id))}
            class:sel={g.pins.some((p) => timeline.selected === p.id)}
            class:is-dim={!!visible && g.pins.every((p) => !visible.has(p.id))}
            style:left="{g.centerX}px"
            style:width="{g.width}px"
            aria-label={t('timeline.lane.count', { n: g.pins.length })}
            aria-haspopup="menu"
            aria-expanded={openGroupId === g.id}
            data-testid="timeline-pin"
            data-group={g.id}
            data-count={g.pins.length}
            onclick={() => toggleGroup(g.id)}
          >
            <span class="pin-badge" aria-hidden="true">{g.pins.length}</span>
          </button>
        {/if}
      {/each}
    {:else}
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
    {/if}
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
  {#if openGroup}
    <div
      class="pin-picker"
      role="menu"
      tabindex="-1"
      aria-label={t('timeline.lane.count', { n: openGroup.pins.length })}
      data-testid="timeline-pin-picker"
      style:left="{pickerLeft(openGroup.centerX)}px"
      bind:this={pickerEl}
      onkeydown={onPickerKey}
    >
      {#each openGroup.pins as p (p.id)}
        <button
          type="button"
          role="menuitem"
          class="pin-pick c-{tintOf(p)}"
          class:sel={timeline.selected === p.id}
          data-testid="timeline-pin-option"
          data-id={p.id}
          onclick={() => {
            openGroupId = null;
            onpick(p.id);
          }}
        >
          <span class="pin-pick-dot" aria-hidden="true"></span>
          <span class="pin-pick-copy">
            <span class="pin-pick-title">{itemTitle(p)}</span>
            <span class="pin-pick-date">{p.display}</span>
          </span>
        </button>
      {/each}
    </div>
  {/if}
</section>

<style>
  .macro-band {
    position: relative;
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
  :global(html:is([data-platform='android'], [data-platform='ios'])) .cluster-btn {
    min-height: 44px;
    min-width: 44px;
    padding: 0 8px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
  }
  :global(html:is([data-platform='android'], [data-platform='ios'])) .cluster-btn[aria-pressed='true']::after {
    left: 8px;
    right: 8px;
    bottom: 8px;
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
  :global(html:is([data-platform='android'], [data-platform='ios'])) .macro-track {
    min-height: 48px;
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
  :global(html:is([data-platform='android'], [data-platform='ios'])) .m-pin {
    top: 2px;
    width: 44px;
    height: 44px;
    border-radius: var(--radius-lg);
  }
  :global(html:is([data-platform='android'], [data-platform='ios'])) .m-pin:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: -2px;
  }
  :global(html:is([data-platform='android'], [data-platform='ios'])) .m-pin::before {
    top: 17px;
  }
  :global(html:is([data-platform='android'], [data-platform='ios'])) .m-pin::after {
    top: 14px;
  }
  .m-pin-dot {
    position: absolute;
    top: 15px;
    width: 12px;
    height: 18px;
    transform: translateX(-50%);
    pointer-events: none;
    z-index: 3;
  }
  .m-pin-dot::before {
    content: '';
    position: absolute;
    left: 50%;
    top: 4px;
    width: 2.5px;
    height: 11px;
    transform: translateX(-50%);
    background: var(--c, var(--ink-2));
  }
  .m-pin-dot::after {
    content: '';
    position: absolute;
    top: 1px;
    left: 50%;
    width: 5.5px;
    height: 5.5px;
    border-radius: 50%;
    transform: translateX(-50%);
    background: var(--c, var(--ink-2));
  }
  .m-pin-dot.circa::before {
    width: 1px;
    background: transparent;
    border-left: 1.5px dashed var(--nezumi);
  }
  .m-pin-dot.circa::after {
    background: var(--bg);
    border: 1.5px solid var(--nezumi);
  }
  .m-pin-dot.warn::before,
  .m-pin-dot.warn::after {
    background: var(--shu);
  }
  .m-pin-dot.sel::after {
    box-shadow: 0 0 0 3px color-mix(in oklch, var(--akari) 65%, transparent);
    transform: translateX(-50%) scale(1.22);
  }
  .m-pin-dot.is-dim {
    opacity: 0.25;
  }
  .m-pin-group {
    display: grid;
    place-items: center;
  }
  .m-pin-group::before,
  .m-pin-group::after {
    display: none;
  }
  .pin-badge {
    min-width: 20px;
    height: 20px;
    padding: 0 5px;
    border-radius: 999px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    font-size: 11px;
    font-weight: 600;
    font-variant-numeric: tabular-nums;
    color: var(--ink);
    background: var(--bg-raise);
    border: 1px solid var(--line);
    box-shadow: 0 1px 4px color-mix(in oklch, var(--shadow) 35%, transparent);
  }
  .m-pin-group.sel .pin-badge,
  .m-pin-group[aria-expanded='true'] .pin-badge {
    border-color: var(--akari);
    color: var(--akari);
  }
  .m-pin-group.warn .pin-badge {
    border-color: var(--shu);
  }
  .pin-picker {
    position: absolute;
    top: calc(100% - 4px);
    z-index: 30;
    width: 240px;
    max-height: 260px;
    overflow-y: auto;
    padding: 4px;
    background: var(--bg-raise);
    border: 1px solid var(--line);
    border-top: 2px solid var(--akari);
    border-radius: var(--radius-lg);
    box-shadow:
      0 16px 36px -14px var(--shadow),
      0 2px 8px -2px color-mix(in oklch, var(--shadow) 45%, transparent);
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .pin-pick {
    width: 100%;
    min-height: 44px;
    padding: 8px 10px;
    border-radius: var(--radius-sm);
    display: flex;
    align-items: center;
    gap: 8px;
    text-align: left;
    color: var(--ink);
  }
  .pin-pick:hover,
  .pin-pick:focus-visible,
  .pin-pick.sel {
    background: color-mix(in oklch, var(--akari) 12%, transparent);
    outline: none;
  }
  .pin-pick:focus-visible {
    box-shadow: inset 0 0 0 var(--focus-ring-width) var(--focus-ring);
  }
  .pin-pick-dot {
    flex: none;
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--c, var(--ink-2));
  }
  .pin-pick-copy {
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 1px;
  }
  .pin-pick-title {
    font-size: 13px;
    line-height: 1.25;
    color: var(--ink);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .pin-pick-date {
    font-size: 11px;
    line-height: 1.2;
    color: var(--ink-3);
    font-variant-numeric: tabular-nums;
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
