<script lang="ts">
  import { convertFileSrc } from '@tauri-apps/api/core';
  import type { PDFDocumentProxy, RenderTask } from 'pdfjs-dist';
  import { onDestroy, onMount, tick } from 'svelte';
  import { t } from '../../i18n';
  import { closePdf, drawPage, fitZoom, keepInView, layout, openPdf, pageAt, pageSizes, visiblePages, ZOOM_MAX, ZOOM_MIN, zoomIn, zoomOut, type PageSize } from '../../research/pdf';
  import { research } from '../../stores/research.svelte';
  import { formatNumber } from '../../stores/stats.svelte';
  import Icon from '../ui/Icon.svelte';

  let {
    path,
    autofocus = true,
    placeKey,
  }: {
    path: string;
    autofocus?: boolean;
    placeKey?: string;
  } = $props();
  const storageKey = $derived(placeKey ?? path);

  const GAP = 16;
  const GUTTER = 24;
  const MAX_COLUMN = 964;
  const NEAR = 600;
  const MAX_PIXELS = 16_000_000;

  let scroller = $state<HTMLElement>();
  let phase = $state<'loading' | 'ready' | 'error'>('loading');
  let sizes = $state.raw<PageSize[]>([]);
  let zoom = $state(100);
  let fit = $state(true);
  let column = $state(0);
  let room = $state(0);
  let pageNo = $state(1);
  let rendered = $state.raw<Set<number>>(new Set());

  let doc: PDFDocumentProxy | null = null;
  let token = 0;
  const canvases: HTMLCanvasElement[] = [];
  const tasks = new Map<number, RenderTask>();
  let frame = 0;

  const geo = $derived(layout(sizes, zoom, GAP));
  const width = $derived(Math.max(column, ...sizes.map((s) => (s.width * zoom) / 100)));
  const lead = $derived(width > column + 0.5 ? Math.max(0, (room - column) / 2) : null);

  function measureColumn(): number {
    room = (scroller?.clientWidth ?? 0) - 2 * GUTTER;
    return Math.max(120, Math.min(MAX_COLUMN, room));
  }

  async function load(p: string) {
    const mine = ++token;
    phase = 'loading';
    await close();
    try {
      const res = await fetch(convertFileSrc(p, 'kalem-asset'));
      if (!res.ok) throw new Error(`HTTP ${res.status}`);
      const data = new Uint8Array(await res.arrayBuffer());
      const next = await openPdf(data);
      const all = await pageSizes(next);
      if (mine !== token) {
        void closePdf(next);
        return;
      }
      doc = next;
      sizes = all;
      column = measureColumn();
      const place = research.pdfPlaces.get(storageKey);
      fit = place?.fit ?? true;
      zoom = place && !place.fit ? place.zoom : fitZoom(all, column);
      pageNo = 1;
      phase = 'ready';
      await tick();
      if (scroller) {
        scroller.scrollTop = place ? keepInView(layout(all, place.zoom, GAP), layout(all, zoom, GAP), place.top) : 0;
        if (autofocus) takeKeys();
      }
      schedule();
    } catch (e) {
      if (mine !== token) return;
      console.warn('[kalem] pdf', p, e);
      phase = 'error';
    }
  }

  function takeKeys() {
    const a = document.activeElement;
    const idle = !a || a === document.body || (a instanceof HTMLElement && a.tabIndex < 0 && a.contains(scroller!));
    if (idle) scroller!.focus({ preventScroll: true });
  }

  function keepPlace() {
    if (!scroller || !sizes.length) return;
    research.pdfPlaces.set(storageKey, { fit, zoom, top: scroller.scrollTop });
  }

  async function close() {
    for (const task of tasks.values()) task.cancel();
    tasks.clear();
    rendered = new Set();
    sizes = [];
    const old = doc;
    doc = null;
    if (old) await closePdf(old);
  }

  $effect(() => {
    void load(path);
  });

  onDestroy(() => {
    token++;
    cancelAnimationFrame(frame);
    void close();
  });

  onMount(() => {
    if (!scroller || typeof ResizeObserver !== 'function') return;
    const ro = new ResizeObserver(() => {
      const next = measureColumn();
      if (Math.abs(next - column) < 1) return;
      column = next;
      if (fit && sizes.length) setZoom(fitZoom(sizes, column), true);
    });
    ro.observe(scroller);
    return () => ro.disconnect();
  });

  function schedule() {
    if (frame) return;
    frame = requestAnimationFrame(() => {
      frame = 0;
      update();
    });
  }

  function update() {
    if (!scroller || !doc || !sizes.length) return;
    const top = scroller.scrollTop;
    const { tops, heights } = geo;
    const atEnd = top + scroller.clientHeight >= scroller.scrollHeight - 2;
    pageNo = atEnd ? sizes.length : pageAt(tops, top) + 1;
    keepPlace();
    const want = new Set(visiblePages(tops, heights, top, scroller.clientHeight, NEAR));
    let changed = false;
    const next = new Set(rendered);
    for (const i of rendered) {
      if (want.has(i)) continue;
      tasks.get(i)?.cancel();
      tasks.delete(i);
      const c = canvases[i];
      if (c) {
        c.width = 0;
        c.height = 0;
      }
      next.delete(i);
      changed = true;
    }
    if (changed) rendered = next;
    for (const i of want) if (!rendered.has(i) && !tasks.has(i)) void draw(i);
  }

  async function draw(i: number) {
    const d = doc;
    const canvas = canvases[i];
    if (!d || !canvas) return;
    const z = zoom / 100;
    const css = { w: (sizes[i].width * zoom) / 100, h: (sizes[i].height * zoom) / 100 };
    const dpr = Math.min(window.devicePixelRatio || 1, Math.sqrt(MAX_PIXELS / Math.max(1, css.w * css.h)));
    const off = document.createElement('canvas');
    try {
      const page = await d.getPage(i + 1);
      if (d !== doc || tasks.has(i)) return;
      if (Math.abs(z * 100 - zoom) > 0.01) return schedule();
      const task = drawPage(page, off, z, dpr);
      tasks.set(i, task);
      await task.promise;
      if (tasks.get(i) === task) tasks.delete(i);
    } catch (e) {
      if ((e as { name?: string })?.name !== 'RenderingCancelledException') console.warn('[kalem] pdf page', i + 1, e);
      return;
    }
    if (d !== doc) return;
    if (Math.abs(z * 100 - zoom) > 0.01) return schedule();
    canvas.width = off.width;
    canvas.height = off.height;
    canvas.getContext('2d')?.drawImage(off, 0, 0);
    off.width = 0;
    rendered = new Set(rendered).add(i);
  }

  async function setZoom(percent: number, keepFit = false) {
    if (!sizes.length) return;
    const next = Math.min(ZOOM_MAX, Math.max(keepFit ? 1 : ZOOM_MIN, percent));
    if (Math.abs(next - zoom) < 0.01) return;
    const before = geo;
    const top = scroller?.scrollTop ?? 0;
    fit = keepFit;
    zoom = next;
    for (const task of tasks.values()) task.cancel();
    tasks.clear();
    rendered = new Set();
    await tick();
    if (scroller) scroller.scrollTop = keepInView(before, layout(sizes, zoom, GAP), top);
    update();
  }

  function canvasAt(el: HTMLCanvasElement, i: number) {
    canvases[i] = el;
    return {
      destroy() {
        if (canvases[i] === el) delete canvases[i];
      },
    };
  }

  function onkeydown(e: KeyboardEvent) {
    if (!scroller || e.altKey || e.ctrlKey || e.metaKey) return;
    const page = scroller.clientHeight * 0.9;
    if (e.key === 'PageDown') scroller.scrollTop += page;
    else if (e.key === 'PageUp') scroller.scrollTop -= page;
    else if (e.key === 'Home') scroller.scrollTop = 0;
    else if (e.key === 'End') scroller.scrollTop = scroller.scrollHeight;
    else return;
    e.preventDefault();
    schedule();
  }
</script>

<div class="pdf">
  {#if phase === 'ready'}
    <div class="bar" role="toolbar" aria-label={t('research.zoomLevel')}>
      <span class="pageno" data-testid="research-pdf-pageno" aria-live="polite">{t('research.pageOf', { n: formatNumber(pageNo), total: formatNumber(sizes.length) })}</span>
      <span class="zoom">
        <button
          data-testid="research-pdf-zoom-out"
          title={t('research.zoomOut')}
          aria-label={t('research.zoomOut')}
          disabled={zoom <= ZOOM_MIN + 0.01}
          onclick={() => void setZoom(zoomOut(zoom))}
        >
          <span class="minus" aria-hidden="true"></span>
        </button>
        <span class="pct" data-testid="research-pdf-zoom">{Math.round(zoom)} %</span>
        <button
          data-testid="research-pdf-zoom-in"
          title={t('research.zoomIn')}
          aria-label={t('research.zoomIn')}
          disabled={zoom >= ZOOM_MAX - 0.01}
          onclick={() => void setZoom(zoomIn(zoom))}
        >
          <Icon name="plus" size={12} />
        </button>
        <button class="fit" data-testid="research-pdf-fit" aria-pressed={fit} onclick={() => void setZoom(fitZoom(sizes, column), true)}>{t('research.fit')}</button>
      </span>
    </div>
  {/if}
  <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions (the scroller takes PageUp/PageDown/Home/End) -->
  <div
    class="scroller"
    bind:this={scroller}
    tabindex="0"
    role="region"
    aria-label={t('research.pages')}
    data-testid="research-pdf"
    data-pages={sizes.length || undefined}
    onscroll={schedule}
    {onkeydown}
  >
    {#if phase === 'loading'}
      <p class="status" role="status" data-testid="research-pdf-loading">{t('research.loading')}</p>
    {:else if phase === 'error'}
      <p class="status error" role="alert" data-testid="research-pdf-error">{t('research.pdfError')}</p>
    {:else}
      <div class="col" data-testid="research-pdf-column" style:width="{width}px" style:margin-left={lead === null ? null : `${lead}px`} style:margin-right={lead === null ? null : `${GUTTER}px`}>
        {#each sizes as size, i (i)}
          <div
            class="page"
            role="img"
            aria-label={t('research.page', { n: i + 1 })}
            data-testid="research-pdf-page"
            data-page={i + 1}
            data-rendered={rendered.has(i) ? 'true' : 'false'}
            style:width="{(size.width * zoom) / 100}px"
            style:height="{(size.height * zoom) / 100}px"
            style:margin-bottom="{i < sizes.length - 1 ? GAP : 0}px"
          >
            <canvas use:canvasAt={i}></canvas>
          </div>
        {/each}
      </div>
    {/if}
  </div>
</div>

<style>
  .pdf {
    display: flex;
    flex-direction: column;
    min-height: 0;
    flex: 1;
  }
  .bar {
    width: min(100% - 48px, 964px);
    margin: 0 auto 10px;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding: 0 0 10px;
    border-bottom: 1px solid var(--line-soft);
    font-size: 12px;
    color: var(--ink-3);
    font-variant-numeric: tabular-nums;
  }
  .zoom {
    display: flex;
    align-items: center;
    gap: 4px;
  }
  .zoom button {
    height: 26px;
    min-width: 26px;
    display: grid;
    place-items: center;
    border-radius: var(--radius-btn);
    color: var(--ink-2);
    transition:
      background-color 0.15s,
      color 0.15s,
      border-color 0.15s;
  }
  .zoom button:hover:not(:disabled) {
    background: var(--bg-raise);
    color: var(--ink);
  }
  .zoom button:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 1px;
  }
  .zoom button:disabled {
    color: var(--ink-dim);
    cursor: default;
  }
  .minus {
    width: 10px;
    height: 1.4px;
    background: currentColor;
    border-radius: 1px;
  }
  .pct {
    min-width: 48px;
    text-align: center;
    color: var(--ink-2);
  }
  .fit {
    padding: 0 10px;
    border: 1px solid var(--line);
    margin-left: 6px;
  }
  .fit[aria-pressed='true'] {
    border-color: color-mix(in oklch, var(--akari) 60%, transparent);
    background: color-mix(in oklch, var(--akari) 12%, transparent);
    color: var(--ink);
    font-weight: 500;
  }
  .scroller {
    flex: 1;
    min-height: 0;
    overflow: auto;
    padding: 6px 24px 48px;
    scrollbar-width: thin;
    scrollbar-color: var(--line) transparent;
    outline: none;
  }
  .scroller:focus-visible {
    box-shadow: inset 0 0 0 var(--focus-ring-width) var(--focus-ring);
  }
  .col {
    min-width: max-content;
    margin: 0 auto;
  }
  .page {
    position: relative;
    margin: 0 auto;
    border-radius: 2px;
    overflow: hidden;
    background: var(--bg-raise);
    box-shadow:
      0 0 0 1px var(--line),
      0 10px 28px -18px var(--shadow);
  }
  :global(:root:not([data-theme='light'])) .page canvas {
    filter: brightness(0.95);
  }
  canvas {
    display: block;
    width: 100%;
    height: 100%;
  }
  .status {
    margin: 18vh auto 0;
    text-align: center;
    font-family: var(--serif);
    font-style: italic;
    font-size: 17px;
    color: var(--ink-3);
  }
  .status.error {
    color: var(--ink-2);
    font-style: normal;
  }
</style>
