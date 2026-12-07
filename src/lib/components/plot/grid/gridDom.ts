import type { Focus } from '../../../plot/grid';

function cellCoords(el: Element | null): { column: string; row: string } | null {
  const cell = el?.closest<HTMLElement>('[data-grid-cell]');
  const column = cell?.dataset.column;
  const row = cell?.dataset.plotline;
  return column !== undefined && row !== undefined ? { column, row } : null;
}

export function stopEl(gridEl: HTMLElement | undefined, f: Focus): HTMLElement | null {
  const cell = gridEl?.querySelector<HTMLElement>(`[data-grid-cell][data-column="${CSS.escape(f.column)}"][data-plotline="${CSS.escape(f.row)}"]`);
  if (!cell) return null;
  if (f.id) return cell.querySelector<HTMLElement>(`[data-grid-card][data-id="${CSS.escape(f.id)}"]`);
  return cell.querySelector<HTMLElement>('[data-testid="plot-cell-add"]') ?? cell;
}

export function focusEl(el: HTMLElement | null): void {
  if (!el || document.activeElement === el) return;
  el.focus({ preventScroll: true });
  el.scrollIntoView?.({ block: 'nearest', inline: 'nearest' });
}

export function isGridKeysFree(gridEl: HTMLElement | undefined): boolean {
  const a = document.activeElement;
  if (!a || a === document.body) return true;
  if (a.closest('input, textarea, [role="menu"], [role="dialog"], #contents')) return false;
  return !!gridEl?.contains(a);
}

export function classifyFocusTarget(el: HTMLElement): { keysHere: boolean; focus: Focus | null; dedupe: boolean } {
  const keysHere =
    el.matches('[data-grid-card], [data-grid-cell], [data-testid="plot-cell-add"]') ||
    !!el.closest('[data-grid-card] [role="menu"]');
  if (el.matches('[data-grid-card]')) {
    const id = el.dataset.id;
    const pos = cellCoords(el);
    return { keysHere, focus: id && pos ? { ...pos, id } : null, dedupe: true };
  }
  if (el.matches('[data-testid="plot-cell-add"]') || el.matches('[data-grid-cell][data-empty="true"]')) {
    const pos = cellCoords(el);
    return { keysHere, focus: pos ? { ...pos, id: null } : null, dedupe: false };
  }
  return { keysHere, focus: null, dedupe: false };
}

type GridClickHit =
  | { kind: 'card-more'; id: string; column: string; row: string }
  | { kind: 'add'; column: string; row: string }
  | { kind: 'card'; id: string; echo: boolean }
  | { kind: 'empty-cell'; column: string; row: string };

function hitCardMore(moreBtn: HTMLElement): GridClickHit | null {
  const card = moreBtn.closest<HTMLElement>('[data-grid-card]');
  const id = card?.dataset.id;
  const pos = cellCoords(card);
  return id && pos ? { kind: 'card-more', id, ...pos } : null;
}

function hitCard(card: HTMLElement, target: HTMLElement): GridClickHit | null {
  if (target.closest('[data-no-drag], [data-sortable-handle], input')) return null;
  const id = card.dataset.id;
  return id ? { kind: 'card', id, echo: card.dataset.echo === 'true' } : null;
}

export function classifyGridClick(target: HTMLElement | null): GridClickHit | null {
  if (!target || target.closest('[role="menu"], input')) return null;
  const moreBtn = target.closest<HTMLElement>('[data-card-more]');
  if (moreBtn) return hitCardMore(moreBtn);
  const addBtn = target.closest<HTMLElement>('[data-testid="plot-cell-add"]');
  if (addBtn) {
    const pos = cellCoords(addBtn);
    return pos ? { kind: 'add', ...pos } : null;
  }
  const card = target.closest<HTMLElement>('[data-grid-card]');
  if (card) return hitCard(card, target);
  const cell = target.closest<HTMLElement>('[data-grid-cell][data-empty="true"]');
  const pos = cell ? cellCoords(cell) : null;
  return pos ? { kind: 'empty-cell', ...pos } : null;
}

export function classifyGridDblClick(target: HTMLElement | null): { id: string; row: string } | null {
  if (!target || target.closest('[data-no-drag], input, [role="menu"]')) return null;
  const card = target.closest<HTMLElement>('[data-grid-card]');
  const pos = card ? cellCoords(card) : null;
  return card?.dataset.id && pos ? { id: card.dataset.id, row: pos.row } : null;
}

type GridKeyHit =
  | { kind: 'card'; id: string; row: string }
  | { kind: 'slot'; column: string; row: string };

export function classifyGridKeyTarget(target: HTMLElement | null): GridKeyHit | null {
  if (!target || target.tagName === 'INPUT' || target.closest('[role="menu"]')) return null;
  if (target.matches('[data-grid-card]')) {
    const pos = cellCoords(target);
    return target.dataset.id && pos ? { kind: 'card', id: target.dataset.id, row: pos.row } : null;
  }
  if (target.matches('[data-testid="plot-cell-add"]') || target.matches('[data-grid-cell][data-empty="true"]')) {
    const pos = cellCoords(target);
    return pos ? { kind: 'slot', ...pos } : null;
  }
  return null;
}

export function createGridScroller(opts: {
  getTotalWidth: () => number;
  getViewport: () => number;
  onViewport: (width: number) => void;
  onMore: (more: boolean) => void;
  onBars: (bar: number, barH: number) => void;
  onScrollFrame: () => void;
}) {
  let scrollEl: HTMLElement | null = null;
  let scrollingTimer: ReturnType<typeof setTimeout> | undefined;
  let scrollRaf = 0;
  let lastScrollLeft = -1;

  function measureMore() {
    if (!scrollEl) return;
    const viewport = opts.getViewport();
    const total = opts.getTotalWidth();
    const next = viewport > 0 ? scrollEl.scrollLeft + viewport < total - 1 : scrollEl.scrollLeft + scrollEl.clientWidth < scrollEl.scrollWidth - 1;
    opts.onMore(next);
  }

  function measure() {
    if (!scrollEl) return;
    opts.onMore(scrollEl.scrollLeft + scrollEl.clientWidth < scrollEl.scrollWidth - 1);
    opts.onBars(scrollEl.offsetWidth - scrollEl.clientWidth, scrollEl.offsetHeight - scrollEl.clientHeight);
  }

  function onScroll() {
    if (!scrollEl) return;
    if (scrollingTimer === undefined) scrollEl.classList.add('scrolling');
    clearTimeout(scrollingTimer);
    scrollingTimer = setTimeout(() => {
      scrollingTimer = undefined;
      scrollEl?.classList.remove('scrolling');
      measureMore();
    }, 250);
    const left = scrollEl.scrollLeft;
    if (left !== lastScrollLeft) {
      lastScrollLeft = left;
      if (!scrollRaf) {
        scrollRaf = requestAnimationFrame(() => {
          scrollRaf = 0;
          opts.onScrollFrame();
          measureMore();
        });
      }
    }
  }

  function attach(el: HTMLElement) {
    scrollEl = el;
    const ro = new ResizeObserver((entries) => {
      for (const entry of entries) if (entry.target === el) opts.onViewport(entry.contentRect.width);
      if (scrollingTimer === undefined) measure();
    });
    ro.observe(el);
    if (el.firstElementChild) ro.observe(el.firstElementChild);
    return () => {
      ro.disconnect();
      clearTimeout(scrollingTimer);
      if (scrollRaf) {
        cancelAnimationFrame(scrollRaf);
        scrollRaf = 0;
      }
      scrollEl = null;
    };
  }

  function revealRange(left: number, right: number) {
    if (!scrollEl) return;
    if (left < scrollEl.scrollLeft || right > scrollEl.scrollLeft + scrollEl.clientWidth) {
      scrollEl.scrollTo({ left: Math.max(0, left - 8) });
    }
  }

  return {
    attach,
    onScroll,
    getScrollLeft: () => scrollEl?.scrollLeft ?? 0,
    revealRange,
  };
}

const BEAT_TYPE = 'text/x-kalem-beat';

export function createBeatDropController(
  onPreview: (scene: string | null) => void,
  onPlace: (beat: string, scene: string) => void,
) {
  let dropOver: HTMLElement | null = null;
  const beatCard = (e: Event) => (e.target as Element | null)?.closest?.<HTMLElement>('[data-grid-card]:not([data-echo])') ?? null;

  function setDropOver(el: HTMLElement | null) {
    if (dropOver === el) return;
    dropOver?.classList.remove('drop-over');
    dropOver = el;
    el?.classList.add('drop-over');
    onPreview(el?.dataset.id ?? null);
  }

  return {
    clear: () => setDropOver(null),
    onDragOver(e: DragEvent) {
      if (!e.dataTransfer?.types.includes(BEAT_TYPE)) return;
      const card = beatCard(e);
      setDropOver(card);
      if (!card) return;
      e.preventDefault();
      e.dataTransfer.dropEffect = 'copy';
    },
    onDragLeave(e: DragEvent) {
      const to = e.relatedTarget as Node | null;
      if (dropOver && (!to || !dropOver.contains(to))) setDropOver(null);
    },
    onDrop(e: DragEvent) {
      const beat = e.dataTransfer?.getData(BEAT_TYPE);
      const card = beatCard(e);
      setDropOver(null);
      if (!beat || !card?.dataset.id) return;
      e.preventDefault();
      onPlace(beat, card.dataset.id);
    },
  };
}

export function createTwinHighlighter(getGridEl: () => HTMLElement | undefined) {
  let twins: HTMLElement[] = [];

  function light(id: string | null) {
    for (const el of twins) el.classList.remove('is-lit');
    twins = [];
    const gridEl = getGridEl();
    if (!id || !gridEl) return;
    const all = [...gridEl.querySelectorAll<HTMLElement>(`[data-grid-card][data-id="${CSS.escape(id)}"]`)];
    if (all.length < 2) return;
    twins = all;
    for (const el of all) el.classList.add('is-lit');
  }

  function onOver(e: PointerEvent) {
    const card = (e.target as Element).closest<HTMLElement>('[data-grid-card]');
    const id = card?.dataset.id ?? null;
    if (id !== (twins[0]?.dataset.id ?? null)) light(id);
  }

  return { light, onOver };
}
