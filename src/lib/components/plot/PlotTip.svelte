<script lang="ts" module>
  export interface TipContent {
    head?: string;
    side?: string;
    title?: string;
    text?: string;
    lines?: string[];
    delta?: { text: string; kind: 'on' | 'late' | 'early' } | null;
    ink?: string;
  }
</script>

<script lang="ts">
  import { tick } from 'svelte';
  import { portal } from '../ui/sheet';

  let { root, rich }: { root: HTMLElement | undefined; rich?: (el: HTMLElement) => TipContent | null } = $props();

  const EDGE = 8;
  const GAP = 8;
  const DELAY = 140;

  let tip = $state<TipContent | null>(null);
  let box = $state<HTMLElement>();
  let pos = $state({ x: -9999, y: -9999 });
  let anchor: HTMLElement | null = null;
  let timer: ReturnType<typeof setTimeout> | undefined;

  function content(el: HTMLElement): TipContent | null {
    const fromRich = rich?.(el);
    if (fromRich) return fromRich;
    const text = el.dataset.tip;
    if (!text) return null;
    return { text, head: el.dataset.tipHead, ink: el.dataset.tipInk };
  }

  async function place() {
    await tick();
    if (!anchor || !box || !anchor.isConnected) return hide();
    const r = anchor.getBoundingClientRect();
    const w = box.offsetWidth;
    const h = box.offsetHeight;
    const vw = window.innerWidth;
    const vh = window.innerHeight;
    let x = r.left + r.width / 2 - w / 2;
    x = Math.max(EDGE, Math.min(vw - w - EDGE, x));
    let y = r.bottom + GAP;
    if (y + h > vh - EDGE) y = r.top - h - GAP;
    y = Math.max(EDGE, Math.min(vh - h - EDGE, y));
    pos = { x, y };
  }

  export function show(el: HTMLElement, now = false) {
    clearTimeout(timer);
    const run = () => {
      const c = content(el);
      if (!c) return hide();
      anchor = el;
      tip = c;
      void place();
    };
    if (now) run();
    else timer = setTimeout(run, DELAY);
  }

  export function hide() {
    clearTimeout(timer);
    if (!anchor && !tip) return;
    anchor = null;
    tip = null;
    pos = { x: -9999, y: -9999 };
  }

  export function refresh() {
    if (anchor) show(anchor, true);
  }

  const target = (e: Event) => (e.target as Element | null)?.closest?.<HTMLElement>('[data-tip], [data-tip-rich]') ?? null;

  $effect(() => {
    const el = root;
    if (!el) return;
    const soon = () => queueMicrotask(hide);
    const over = (e: PointerEvent) => {
      if (e.pointerType === 'touch') return;
      const t = target(e);
      if (t && t !== anchor) show(t);
    };
    const out = (e: PointerEvent) => {
      const t = target(e);
      if (!t) return;
      const to = e.relatedTarget as Node | null;
      if (to && t.contains(to)) return;
      if (t === anchor || !anchor) soon();
    };
    const focusIn = (e: FocusEvent) => {
      const t = target(e);
      if (t && t.matches(':focus-visible')) show(t);
    };
    const focusOut = soon;
    const away = soon;
    el.addEventListener('pointerover', over);
    el.addEventListener('pointerout', out);
    el.addEventListener('focusin', focusIn);
    el.addEventListener('focusout', focusOut);
    el.addEventListener('pointerdown', away);
    el.addEventListener('scroll', away, true);
    window.addEventListener('resize', away);
    return () => {
      clearTimeout(timer);
      el.removeEventListener('pointerover', over);
      el.removeEventListener('pointerout', out);
      el.removeEventListener('focusin', focusIn);
      el.removeEventListener('focusout', focusOut);
      el.removeEventListener('pointerdown', away);
      el.removeEventListener('scroll', away, true);
      window.removeEventListener('resize', away);
    };
  });
</script>

{#if tip}
  <div
    class="tip"
    class:on={pos.x > -9999}
    role="tooltip"
    data-testid="plot-tip"
    bind:this={box}
    {@attach portal}
    style:left="{pos.x}px"
    style:top="{pos.y}px"
    style:--tip-c={tip.ink ? `var(--${tip.ink})` : undefined}
  >
    {#if tip.head || tip.side}
      <div class="k"><span>{tip.head ?? ''}</span>{#if tip.side}<b>{tip.side}</b>{/if}</div>
    {/if}
    {#if tip.title}<div class="t">{tip.title}</div>{/if}
    {#if tip.text}<div class="x">{tip.text}</div>{/if}
    {#if tip.lines?.length}
      <div class="meta">{#each tip.lines as l, i (i)}<span>{l}</span>{/each}</div>
    {/if}
    {#if tip.delta}<div class="delta {tip.delta.kind}" data-testid="plot-tip-delta">{tip.delta.text}</div>{/if}
  </div>
{/if}

<style>
  .tip {
    position: fixed;
    z-index: 60;
    max-width: min(300px, calc(100vw - 16px));
    padding: 7px 10px 8px;
    background: var(--bg-raise);
    color: var(--ink);
    border: 1px solid var(--line);
    border-top: 2px solid var(--tip-c, var(--akari));
    border-radius: 3px;
    box-shadow:
      0 14px 32px -12px var(--shadow),
      0 2px 6px -2px color-mix(in oklch, var(--shadow) 45%, transparent);
    pointer-events: none;
    opacity: 0;
    font-size: 12px;
    line-height: 1.4;
    transition: opacity 0.13s var(--ease);
  }
  .tip.on {
    opacity: 1;
  }
  .k {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 10px;
    margin-bottom: 2px;
    font-size: 10.5px;
    letter-spacing: 0.09em;
    text-transform: uppercase;
    color: var(--ink-3);
  }
  .k b {
    font-weight: 400;
    font-family: var(--serif);
    font-style: italic;
    text-transform: none;
    letter-spacing: 0;
    font-size: 12px;
    color: var(--tip-c, var(--akari));
  }
  .t {
    font-family: var(--serif);
    font-size: 14px;
    line-height: 1.25;
    color: var(--ink);
  }
  .x {
    color: var(--ink-2);
  }
  .meta {
    display: flex;
    flex-wrap: wrap;
    gap: 2px 10px;
    margin-top: 4px;
    padding-top: 4px;
    border-top: 1px solid var(--line-soft);
    font-size: 11.5px;
    color: var(--ink-2);
    font-variant-numeric: tabular-nums;
  }
  .delta {
    margin-top: 5px;
    padding: 3px 7px;
    border: 1px solid color-mix(in oklch, var(--kaki) 55%, transparent);
    border-radius: 3px;
    background: color-mix(in oklch, var(--kaki) 11%, transparent);
    font-size: 12px;
    color: var(--ink);
    font-variant-numeric: tabular-nums;
  }
  .delta.on {
    border-color: color-mix(in oklch, var(--koke) 55%, transparent);
    background: color-mix(in oklch, var(--koke) 11%, transparent);
  }
  .delta.early {
    border-color: color-mix(in oklch, var(--seiji) 55%, transparent);
    background: color-mix(in oklch, var(--seiji) 11%, transparent);
  }
  @media (prefers-reduced-motion: reduce) {
    .tip {
      transition: none;
    }
  }
</style>
