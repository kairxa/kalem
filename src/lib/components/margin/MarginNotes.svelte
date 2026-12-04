<script lang="ts">
  import { onMount, setContext, untrack, type Snippet } from 'svelte';
  import type { EditorView } from '@codemirror/view';
  import { editorView } from '../../editor/codemirror';
  import { onCaretMention } from '../../editor/extensions/codex';
  import { codex } from '../../stores/codex.svelte';
  import { editorSession } from '../../stores/editorSession.svelte';
  import { settings } from '../../stores/settings.svelte';
  import { NOTES_LAYER, type HotSource, type NoteAnchor, type NoteSpec, type NoteView, type NotesLayer } from './context';
  import { anchorTarget, HEADER_Y, LEAD_IN, layoutNotes, leaderPath, METER_GAP, type NoteBox } from './layout';

  let {
    active = true,
    column = () => editorView()?.contentDOM ?? null,
    meter = () => document.querySelector('[data-testid="write-view"] [data-testid="target-meter"]'),
    above = () => null,
    children,
  }: {
    active?: boolean;
    column?: () => Element | null;
    meter?: () => Element | null;
    above?: () => Element | null;
    children?: Snippet;
  } = $props();

  interface Entry {
    spec: () => NoteSpec;
    el: HTMLElement;
    view: NoteView;
    hot: Set<HotSource>;
    lit: Element[];
    h: number;
    order: number;
    leader: Leader | null;
  }
  const differs = (a: number, b: number) => Math.abs(a - b) > 0.01;
  interface Leader {
    key: Entry;
    id: string;
    kind: string;
    ink: string;
    d: string;
    y: number;
    headerY: number;
    width: number;
    view: NoteView;
  }

  const entries = new Set<Entry>();
  let root = $state<HTMLDivElement>();
  let leaders = $state.raw<Leader[]>([]);
  let width = $state(0);
  let minHeight = $state(0);

  let frame = 0;
  let instantNext = false;
  let lastDoc: unknown = null;
  let pointerEl: Element | null = null;

  let frameTs = -1;
  let laidAt = NaN;
  let ticking = false;

  const BACK_MS = 400;
  const EDIT_MS = 150;
  let editUntil = 0;

  function schedule(instant = false): void {
    if (instant) instantNext = true;
    if (frame) return;
    frame = requestAnimationFrame((ts) => {
      frameTs = ts;
      frame = 0;
      layout();
    });
  }

  function markFrame(): void {
    laidAt = frameTs;
    if (ticking) return;
    ticking = true;
    requestAnimationFrame((ts) => {
      frameTs = ts;
      ticking = false;
    });
  }

  function layoutNow(instant = false): void {
    if (laidAt === frameTs) return schedule(instant);
    if (frame) cancelAnimationFrame(frame);
    frame = 0;
    if (instant) instantNext = true;
    layout();
  }

  function measureHeader(el: HTMLElement): number {
    const target = el.querySelector<HTMLElement>('[data-leader-target]');
    if (!target) return HEADER_Y;
    const er = el.getBoundingClientRect();
    const tr = target.getBoundingClientRect();
    if (!tr.height) return HEADER_Y;
    return Math.max(HEADER_Y, Math.round(tr.top - er.top + HEADER_Y));
  }

  function settledMetrics(el: HTMLElement): { height: number; headerY: number } {
    const h = el.offsetHeight;
    const running = (el.getAnimations?.({ subtree: true }) ?? []).filter((a) => a.playState === 'running' && Number.isFinite(Number(a.effect?.getComputedTiming().endTime)));
    if (!running.length) return { height: h, headerY: measureHeader(el) };
    const at = running.map((a) => a.currentTime);
    for (const a of running) a.currentTime = Number(a.effect!.getComputedTiming().endTime);
    const end = el.offsetHeight;
    const headerY = measureHeader(el);
    running.forEach((a, i) => (a.currentTime = at[i]));
    return { height: Math.max(h, end), headerY };
  }

  function lineBox(a: NoteAnchor, view: EditorView | null): { top: number; height: number } | null {
    if (a.type === 'pos') {
      if (!view || a.pos < 0 || a.pos > view.state.doc.length) return null;
      const c = (a.pos < view.state.doc.lineAt(a.pos).to ? view.coordsAtPos(a.pos + 1, -1) : null) ?? view.coordsAtPos(a.pos, 1);
      return c ? { top: c.top, height: c.bottom - c.top } : null;
    }
    const el = a.el();
    if (!el) return null;
    const r = el.getClientRects()[0] ?? el.getBoundingClientRect();
    if (!r.width && !r.height) return null;
    const lh = parseFloat(getComputedStyle(el).lineHeight);
    return { top: r.top, height: lh > 0 ? Math.min(lh, r.height) : r.height };
  }

  let away = false;
  let backUntil = 0;
  function layout(): void {
    let instant = instantNext;
    instantNext = false;
    if (!active || !root) return;
    if (!entries.size) {
      leaders = [];
      growTo(0);
      return;
    }
    markFrame();
    const m = root.getBoundingClientRect();
    if (!m.width) {
      away = true;
      return;
    }
    if (away) {
      away = false;
      backUntil = performance.now() + BACK_MS;
    }
    instant ||= performance.now() < backUntil;
    const view = editorView();
    const doc = view?.state.doc ?? null;
    const edited = doc !== lastDoc;
    lastDoc = doc;
    if (edited) editUntil = performance.now() + EDIT_MS;
    instant ||= performance.now() < editUntil;
    const scroller = root.closest('.scroller');
    const visibleBottom = scroller ? scroller.getBoundingClientRect().bottom : window.innerHeight;
    const meterRect = meter()?.getBoundingClientRect();
    const hasMeter = !!meterRect && meterRect.height > 0;
    const ceil = hasMeter ? meterRect.top - m.top - METER_GAP : Infinity;
    const col = column()?.getBoundingClientRect();
    const gap = col ? Math.max(0, m.left - col.right) : 0;
    const list = [...entries];
    const specs = list.map((e) => e.spec());
    const metrics = list.map((e) => settledMetrics(e.el));
    const heights = metrics.map((x) => x.height);
    const headerYs = metrics.map((x) => x.headerY);
    const boxes: NoteBox[] = [];
    const lost = new Set(list);
    list.forEach((e, i) => {
      const spec = specs[i];
      const line = lineBox(spec.anchor, view);
      if (!line) return;
      lost.delete(e);
      const align = spec.anchor.type === 'el' ? spec.anchor.align : 'line';
      boxes.push({
        id: String(i),
        order: spec.order,
        ...anchorTarget(align, { top: line.top - m.top, height: line.height }),
        height: heights[i],
        pinned: spec.pinned,
        belowFold: line.top >= visibleBottom,
      });
    });

    const out: Leader[] = [];
    let bottom = 0;
    let anyInstant = false;
    let pushed = false;
    for (const p of layoutNotes(boxes, { floor: 0, ceil })) {
      const i = Number(p.id);
      const e = list[i];
      const v = e.view;
      const order = specs[i].order;
      const resized = e.h !== heights[i];
      const jump = instant || edited || pushed || !v.placed || v.hidden || (resized && order === e.order);
      pushed ||= resized;
      e.h = heights[i];
      e.order = order;
      const old = e.leader;
      const headerY = headerYs[i];
      const moved = !v.placed || v.hidden !== p.hidden || differs(v.top, p.top) || !old || differs(old.y, p.anchorY) || differs(old.headerY, headerY) || old.width !== gap;
      if (moved) {
        anyInstant ||= jump;
        if (v.instant !== jump) v.instant = jump;
        v.top = p.top;
        v.hidden = p.hidden;
        v.placed = true;
      }
      const height = boxes.find((b) => b.id === p.id)!.height;
      if (p.hidden) {
        bottom = Math.max(bottom, p.natural + height);
        e.leader = null;
        continue;
      }
      bottom = Math.max(bottom, p.top + height);
      const spec = specs[i];
      const l =
        moved || !old || old.kind !== spec.kind || old.ink !== spec.ink || old.id !== spec.id
          ? { key: e, id: spec.id, kind: spec.kind, ink: spec.ink, d: leaderPath(p.anchorY, p.top, gap, headerY), y: p.anchorY, headerY, width: gap, view: v }
          : old;
      e.leader = l;
      out.push(l);
    }
    for (const e of lost) {
      e.view.hidden = true;
      e.h = -1;
      e.leader = null;
    }
    if (out.length !== leaders.length || out.some((l, i) => l !== leaders[i])) leaders = out;
    if (width !== gap) width = gap;
    growTo(bottom ? bottom + (hasMeter ? visibleBottom - meterRect.top + METER_GAP : METER_GAP) : 0);
    refreshHot();
    if (anyInstant)
      requestAnimationFrame(() => {
        for (const e of entries) e.view.instant = false;
      });
  }

  let growFrame = 0;
  let growWant = 0;
  function growTo(h: number): void {
    growWant = Math.ceil(h);
    if (growFrame || growWant === minHeight) return;
    growFrame = requestAnimationFrame(() => {
      growFrame = 0;
      minHeight = growWant;
    });
  }

  function refreshHot(): void {
    for (const e of entries) {
      const getEls = e.spec().anchorEls;
      const els = getEls && (pointerEl || e.hot.size || e.lit.length) ? getEls() : [];
      if (pointerEl && els.some((a) => a.contains(pointerEl))) e.hot.add('anchor');
      else e.hot.delete('anchor');
      const hot = e.hot.size > 0;
      if (e.view.hot !== hot) e.view.hot = hot;
      light(e, hot ? els : []);
    }
  }

  function light(e: Entry, els: Element[]): void {
    const same = els.length === e.lit.length && els.every((a, i) => a === e.lit[i]);
    for (const a of e.lit) if (!els.includes(a)) a.classList.remove('hot');
    for (const a of els) a.classList.add('hot');
    e.lit = els;
    if (!same) watchLit();
  }

  const mo = typeof MutationObserver === 'function' ? new MutationObserver(relight) : null;
  function watchLit(): void {
    if (!mo) return;
    mo.disconnect();
    for (const e of entries) for (const a of e.lit) mo.observe(a, { attributes: true, attributeFilter: ['class'] });
  }
  function relight(): void {
    for (const e of entries) for (const a of e.lit) if (a.isConnected && !a.classList.contains('hot')) a.classList.add('hot');
  }

  const sizes = new WeakMap<Element, { w: number; h: number }>();
  const noteOf = new WeakMap<Element, Entry>();
  let aboveEl: Element | null = null;
  const ro =
    typeof ResizeObserver === 'function'
      ? new ResizeObserver((list) => {
          let changed = false;
          let instant = false;
          for (const r of list) {
            const was = sizes.get(r.target);
            const now = { w: r.contentRect.width, h: r.contentRect.height };
            sizes.set(r.target, now);
            const note = noteOf.get(r.target);
            if (note) {
              const h = r.borderBoxSize?.[0]?.blockSize ?? (r.target as HTMLElement).offsetHeight;
              if (was && was.h !== now.h && Math.abs(h - note.h) > 0.5) changed = true;
            } else if (r.target === aboveEl) {
              if (!was || was.h !== now.h) changed = instant = true;
            } else if (!was || was.w !== now.w) {
              changed = instant = true;
            }
          }
          if (changed) layoutNow(instant);
        })
      : null;

  const inserted = typeof MutationObserver === 'function' ? new MutationObserver(() => layoutNow()) : null;

  const layer: NotesLayer = {
    register(spec, el, view) {
      const e: Entry = { spec, el, view, hot: new Set(), lit: [], h: -1, order: NaN, leader: null };
      entries.add(e);
      noteOf.set(el, e);
      ro?.observe(el);
      inserted?.observe(el, { childList: true, subtree: true });
      schedule();
      return () => {
        light(e, []);
        entries.delete(e);
        ro?.unobserve(el);
        schedule();
      };
    },
    schedule,
    setHot(id, on, source = 'api') {
      for (const e of entries) {
        if (e.spec().id !== id) continue;
        if (on) e.hot.add(source);
        else e.hot.delete(source);
      }
      refreshHot();
    },
  };
  setContext(NOTES_LAYER, layer);

  $effect(() => {
    if (active) untrack(() => schedule(true));
  });
  $effect(() => {
    void [settings.editorFont, settings.editorSize, settings.editorLeading, settings.editorWidth, settings.paragraphStyle];
    void editorSession.activeId;
    void codex.entries;
    untrack(() => schedule(true));
  });

  $effect(() => {
    const el = above();
    if (!el || !ro) return;
    aboveEl = el;
    ro.observe(el);
    return () => {
      ro.unobserve(el);
      if (aboveEl === el) aboveEl = null;
    };
  });

  onMount(() => {
    const host = root!;
    const off = onCaretMention(() => schedule());
    ro?.observe(host);
    const col = column();
    if (col) ro?.observe(col);
    const instant = () => schedule(true);
    const scroller = host.closest('.scroller');
    scroller?.addEventListener('scroll', instant, { passive: true });
    window.addEventListener('resize', instant);
    document.fonts?.addEventListener?.('loadingdone', instant);

    const desk: EventTarget = host.closest('.sheet') ?? document;
    const over = (e: Event) => {
      pointerEl = e.target as Element;
      refreshHot();
    };
    const out = (e: Event) => {
      const to = (e as MouseEvent).relatedTarget as Node | null;
      pointerEl = to instanceof Element && (desk === document || (desk as Element).contains(to)) ? to : null;
      refreshHot();
    };
    desk.addEventListener('mouseover', over);
    desk.addEventListener('mouseout', out);
    desk.addEventListener('mouseenter', over, true);
    desk.addEventListener('mouseleave', out, true);

    return () => {
      off();
      cancelAnimationFrame(frame);
      cancelAnimationFrame(growFrame);
      frame = 0;
      ro?.disconnect();
      scroller?.removeEventListener('scroll', instant);
      window.removeEventListener('resize', instant);
      document.fonts?.removeEventListener?.('loadingdone', instant);
      desk.removeEventListener('mouseover', over);
      desk.removeEventListener('mouseout', out);
      desk.removeEventListener('mouseenter', over, true);
      desk.removeEventListener('mouseleave', out, true);
      for (const e of entries) light(e, []);
      mo?.disconnect();
      inserted?.disconnect();
    };
  });
</script>

<div class="notes" data-testid="margin-notes" bind:this={root} style:min-height={minHeight ? `${minHeight}px` : undefined}>
  <svg class="leaders" data-testid="margin-leaders" style:left="{-width}px" style:width="{width}px" aria-hidden="true">
    {#each leaders as l (l.key)}
      <g class:hot={l.view.hot} class:instant={l.view.instant} style:--c="var(--{l.ink})">
        <path d={l.d} data-testid="{l.kind}-leader" data-note-id={l.id} />
        <circle cx={LEAD_IN} cy={l.y} r={l.view.hot ? 2.4 : 1.8} data-testid="{l.kind}-leader-dot" data-note-id={l.id} />
      </g>
    {/each}
  </svg>
  {@render children?.()}
</div>

<style>
  .notes {
    position: relative;
  }
  .leaders {
    position: absolute;
    top: 0;
    height: 100%;
    overflow: visible;
    pointer-events: none;
  }
  path {
    fill: none;
    stroke: var(--c);
    stroke-width: 1;
    stroke-opacity: 0.5;
    transition:
      stroke-opacity 0.2s,
      d 0.3s var(--ease);
  }
  circle {
    fill: var(--c);
    transition:
      r 0.2s,
      cy 0.3s var(--ease);
  }
  .instant path {
    transition: stroke-opacity 0.2s;
  }
  .instant circle {
    transition: r 0.2s;
  }
  .hot path {
    stroke-opacity: 0.95;
  }
  @media (prefers-reduced-motion: reduce) {
    path,
    circle,
    .instant path,
    .instant circle {
      transition: none;
    }
  }
</style>
