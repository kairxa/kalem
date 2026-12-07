<script lang="ts">
  import { flushSync, tick, untrack } from 'svelte';
  import { gridDrag, type DragCard, type DragTarget, type DropMode } from '../../../actions/gridDrag';
  import { captureRects, playFlip } from '../../../actions/motion';
  import { isImeKey } from '../../../editor/ime';
  import { getLocale, t } from '../../../i18n';
  import type { BinderNode, PlotStructure, TagDef } from '../../../ipc';
  import { beatName, beatOf, fieldValueLabel } from '../../../plot/beats';
  import { roman, type Dye } from '../../../plot/dyes';
  import { NO_PLOTLINE, cellOf, gridNav, resolveFocus, rowsOf, sameFocus, type Column, type Focus, type GridModel, type MoveKey, type NavKey } from '../../../plot/grid';
  import { binder } from '../../../stores/binder.svelte';
  import { board } from '../../../stores/board.svelte';
  import { editorSession } from '../../../stores/editorSession.svelte';
  import { displayValue, listValue } from '../../../stores/fields';
  import { plot } from '../../../stores/plot.svelte';
  import { project } from '../../../stores/project.svelte';
  import { formatCount, stats } from '../../../stores/stats.svelte';
  import { sameTag, tagName } from '../../../stores/tags';
  import { scenesText } from '../../board/text';
  import { ui } from '../../../stores/ui.svelte';
  import type { MenuItem } from '../../binder/RowMenu.svelte';
  import Card, { type CardHandlers, type CardView } from './Card.svelte';
  import ColumnHeader from './ColumnHeader.svelte';
  import RowHeader from './RowHeader.svelte';
  import { columnLabel, rowLabel, sceneWhen } from './labels';

  let {
    model,
    structure,
    dyes,
    synopses = false,
    litColumn = null,
    beatDrag = false,
    onselect,
    onplace,
    onlightcolumn,
    ondragpreview,
  }: {
    model: GridModel;
    structure: PlotStructure | null;
    dyes: ReadonlyMap<string, Dye>;
    synopses?: boolean;
    litColumn?: string | null;
    beatDrag?: boolean;
    onselect: (id: string | null) => void;
    onplace: (beat: string, scene: string) => void;
    onlightcolumn: (key: string | null) => void;
    ondragpreview: (scene: string | null) => void;
  } = $props();

  const MAX_TITLE = 200;
  const COL_MAX = 216;
  const COL_MIN = 210;
  const PLANNED = 0.84;
  const BUFFER = 2;

  let gridEl = $state<HTMLDivElement>();
  let viewport = $state(0);
  let scrollEl: HTMLElement | null = null;
  let more = $state(false);
  let bar = $state(0);
  let barH = $state(0);
  let editing = $state<{ column: string; row: string; text: string } | null>(null);
  let renamingCard = $state<{ id: string; row: string } | null>(null);
  let renamingRow = $state<string | null>(null);
  let renamingColumn = $state<string | null>(null);
  let newRow = $state(false);
  let dyeOpen = $state<string | null>(null);
  let menu = $state<{ kind: 'card'; id: string; row: string } | { kind: 'row'; id: string } | { kind: 'column'; key: string } | null>(null);

  const stop = $derived(resolveFocus(model, plot.focus));
  const statuses = $derived(project.info?.statuses ?? []);
  const plotlines = $derived(project.info?.plotlines ?? []);
  const known = $derived(new Set(plotlines.map((p) => p.id)));
  const numerals = $derived(new Map(model.rows.map((r) => [r.id, r.id === NO_PLOTLINE ? '' : roman(plotlines.findIndex((p) => p.id === r.id) + 1)])));
  const rowNames = $derived(new Map(model.rows.map((r) => [r.id, rowLabel(r)])));
  const colIndex = $derived(new Map(model.columns.map((c, i) => [c.key, i])));
  const colEntries = $derived(model.columns.map((col, ci) => ({ col, ci })));
  const colLabels = $derived(model.columns.map(columnLabel));
  const knotTip = $derived(t('plot.knotTip'));
  const noSynopsis = $derived(t('plot.noSynopsis'));
  const cellEmptyTpl = $derived(t('plot.cellEmpty'));
  const cellLabelTpl = $derived(t('plot.cellLabel'));
  const formatWhere = (tpl: string, column: string, plotline: string) =>
    tpl.replace('{column}', column).replace('{plotline}', plotline);
  const statusNone = $derived(t('status.none'));
  const stubLabel = $derived(t('plot.stub'));
  const statusLookup = $derived.by(() => {
    const exact = new Map<string, TagDef>();
    const norm = new Map<string, TagDef>();
    for (const d of statuses) {
      exact.set(d.id, d);
      norm.set(d.id.toLowerCase().replace(/\s+/g, ''), d);
    }
    return { exact, norm };
  });
  const cardCache = $derived.by(() => {
    void statuses;
    void structure;
    void stats.unit;
    void known;
    void getLocale();
    return new Map<BinderNode, CardView>();
  });
  function viewOf(node: BinderNode): CardView {
    const hit = cardCache.get(node);
    if (hit) return hit;
    const rawStatus = node.status;
    let status: TagDef | null = null;
    if (rawStatus?.trim()) {
      status =
        statusLookup.exact.get(rawStatus) ??
        statusLookup.norm.get(rawStatus.toLowerCase().replace(/\s+/g, '')) ??
        { id: rawStatus, name: null, color: 'nezumi' };
    }
    const statusText = status ? tagName(status, 'status') : statusNone;
    const count = stats.pick(node.counts);
    const stub = count === 0 && sameTag(rawStatus, 'idea');
    const countText = stub ? stubLabel : formatCount(count, stats.unit);
    const pov = displayValue(node.meta.pov).trim();
    const when = sceneWhen(displayValue(node.meta.story_date), displayValue(node.meta.story_sort));
    const synopsis = node.synopsis?.trim() ?? '';
    const beat = beatOf(node);
    const beatLabel = structure && beat ? fieldValueLabel(structure, 'beat', beat) : null;
    const primary = rowsOf(node, known)[0];
    const v: CardView = {
      statusColor: status?.color ?? 'none',
      unset: !status,
      statusText,
      stub,
      countText,
      pov,
      whenText: when.text,
      whenSort: when.sort,
      synopsis,
      beat,
      beatLabel,
      primary,
      cardLabel: t('plot.cardLabel', { title: node.title, status: statusText, count: countText }),
      menuLabel: t('plot.menu.label', { name: node.title }),
    };
    cardCache.set(node, v);
    return v;
  }
  const tiers = $derived(model.columns.some((c) => !!c.kicker));
  const colCounts = $derived.by(() => {
    const out = new Map<string, number>();
    for (const c of model.columns) {
      let sum = 0;
      for (const id of c.scenes) {
        const node = model.nodes.get(id);
        if (node) sum += stats.pick(node.counts);
      }
      out.set(c.key, sum);
    }
    return out;
  });
  const partRuns = $derived.by(() => {
    const runs: { key: string; start: number; end: number; kicker: string; total: number }[] = [];
    const runOf = new Int32Array(model.columns.length);
    model.columns.forEach((c, i) => {
      let run = runs[runs.length - 1];
      if (!run || model.columns[i - 1].kicker !== c.kicker) {
        run = { key: c.key, start: i, end: i, kicker: c.kicker ?? '', total: 0 };
        runs.push(run);
      }
      run.end = i + 1;
      run.total += colCounts.get(c.key) ?? 0;
      runOf[i] = runs.length - 1;
    });
    return { runs, runOf };
  });
  const partBreak = (ci: number) => ci > 0 && partRuns.runs[partRuns.runOf[ci]]?.start === ci;
  function colMeta(col: Column): string {
    const n = col.scenes.length;
    return n ? `${scenesText(n)} · ${formatCount(colCounts.get(col.key) ?? 0, stats.unit)}` : scenesText(0);
  }
  const colMetas = $derived(model.columns.map(colMeta));
  const primaryOf = (node: BinderNode) => viewOf(node).primary;
  let winW = $state(typeof window === 'undefined' ? 1440 : window.innerWidth);
  const narrow = $derived(winW <= 900);
  const labelW = $derived(narrow ? 144 : 196);
  const sizes = $derived.by(() => {
    const cols = model.columns;
    let planned = 0;
    for (const c of cols) if (c.kind === 'placeholder') planned++;
    const units = cols.length - planned + planned * PLANNED;
    const room = (viewport || 1440) - labelW - (narrow ? 24 : 64);
    const fit = units > 0 ? Math.floor(room / units) : COL_MAX;
    const fits = fit >= COL_MIN;
    const w = fits ? fit : COL_MAX;
    const p = Math.floor(w * PLANNED);
    const widths = cols.map((c) => (c.kind === 'placeholder' ? p : w));
    if (fits && widths.length) widths[widths.length - 1] += Math.max(0, Math.floor(room - widths.reduce((a, b) => a + b, 0)));
    const edges = new Float64Array(cols.length + 1);
    edges[0] = labelW;
    widths.forEach((x, i) => (edges[i + 1] = edges[i] + x));
    const track = fits || planned ? widths.map((x) => `${x}px`).join(' ') : `repeat(${cols.length}, ${w}px)`;
    return { edges, template: `${labelW}px ${track}` };
  });
  const template = $derived(sizes.template);
  function edgeAfter(x: number): number {
    const e = sizes.edges;
    let lo = 0;
    let hi = e.length - 1;
    while (lo < hi) {
      const mid = (lo + hi) >> 1;
      if (e[mid + 1] > x) hi = mid;
      else lo = mid + 1;
    }
    return lo;
  }
  function windowAt(left: number, width: number): [number, number] {
    const n = model.columns.length;
    const first = Math.max(0, edgeAfter(left + labelW) - BUFFER);
    return [Math.min(first, n), Math.min(n, edgeAfter(left + width) + 2 + BUFFER)];
  }
  function measureMore() {
    if (!scrollEl) return;
    const total = sizes.edges[sizes.edges.length - 1] ?? 0;
    const next = viewport > 0 ? scrollEl.scrollLeft + viewport < total - 1 : scrollEl.scrollLeft + scrollEl.clientWidth < scrollEl.scrollWidth - 1;
    if (next !== more) more = next;
  }
  function measure() {
    if (!scrollEl) return;
    const next = scrollEl.scrollLeft + scrollEl.clientWidth < scrollEl.scrollWidth - 1;
    if (next !== more) more = next;
    const sb = scrollEl.offsetWidth - scrollEl.clientWidth;
    if (sb !== bar) bar = sb;
    const sbh = scrollEl.offsetHeight - scrollEl.clientHeight;
    if (sbh !== barH) barH = sbh;
  }
  const currentWindow = () => windowAt(scrollEl?.scrollLeft ?? 0, viewport || (typeof window === 'undefined' ? 1440 : window.innerWidth));
  let win = $state.raw<[number, number]>(currentWindow());
  function updateWindow() {
    const next = currentWindow();
    if (next[0] !== win[0] || next[1] !== win[1]) win = next;
  }
  let scrollingTimer: ReturnType<typeof setTimeout> | undefined;
  let scrollRaf = 0;
  let lastScrollLeft = -1;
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
          updateWindow();
          measureMore();
        });
      }
    }
  }
  $effect(() => {
    void sizes;
    void viewport;
    untrack(updateWindow);
  });
  const shown = $derived.by(() => {
    const entries = colEntries;
    const end = Math.min(win[1], entries.length);
    const keep = new Set<number>();
    for (let i = Math.min(win[0], end); i < end; i++) keep.add(i);
    const pin = (key: string | null | undefined) => {
      const i = key ? colIndex.get(key) : undefined;
      if (i !== undefined) keep.add(i);
    };
    pin(stop?.column);
    pin(editing?.column);
    pin(renamingColumn);
    if (renamingCard) pin(model.columnOf.get(renamingCard.id));
    if (menu?.kind === 'column') pin(menu.key);
    if (menu?.kind === 'card') pin(model.columnOf.get(menu.id));
    return [...keep].sort((a, b) => a - b).map((ci) => entries[ci]);
  });

  const shownParts = $derived.by(() => {
    if (!tiers) return [];
    const seen = new Set<number>();
    for (const { ci } of shown) seen.add(partRuns.runOf[ci]);
    return [...seen].sort((a, b) => a - b).map((ri) => partRuns.runs[ri]);
  });

  const isStop = (column: string, row: string, id: string | null) => !!stop && stop.column === column && stop.row === row && stop.id === id;

  const eachKey = (col: Column) => {
    const ph = col.kind === 'chapter' ? plot.placeholderOf(col.key) : null;
    return ph && !colIndex.has(ph) ? ph : col.key;
  };
  const inputHere = (column: string, row: string) => !!editing && plot.columnKey(editing.column) === column && editing.row === row;

  function stopEl(f: Focus): HTMLElement | null {
    const cell = gridEl?.querySelector<HTMLElement>(`[data-grid-cell][data-column="${CSS.escape(f.column)}"][data-plotline="${CSS.escape(f.row)}"]`);
    if (!cell) return null;
    if (f.id) return cell.querySelector<HTMLElement>(`[data-grid-card][data-id="${CSS.escape(f.id)}"]`);
    return cell.querySelector<HTMLElement>('[data-testid="plot-cell-add"]') ?? cell;
  }

  function focusEl(el: HTMLElement | null) {
    if (!el || document.activeElement === el) return;
    el.focus({ preventScroll: true });
    el.scrollIntoView?.({ block: 'nearest', inline: 'nearest' });
  }

  async function focusStop(f: Focus | null = stop) {
    if (!f) return;
    if (!sameFocus(plot.focus, f)) plot.focus = f;
    await tick();
    focusEl(stopEl(resolveFocus(model, f) ?? f));
  }

  const keysFree = () => {
    const a = document.activeElement;
    if (!a || a === document.body) return true;
    if (a.closest('input, textarea, [role="menu"], [role="dialog"], #contents')) return false;
    return !!gridEl?.contains(a);
  };

  $effect(() => {
    void ui.plotShowSeq;
    untrack(async () => {
      await tick();
      if (document.getElementById('contents')?.contains(document.activeElement)) return;
      if (stop) void focusStop(stop);
    });
  });

  let keysHere = false;
  function onFocusIn(e: FocusEvent) {
    const el = e.target as HTMLElement;
    keysHere = el.matches('[data-grid-card], [data-grid-cell], [data-testid="plot-cell-add"]') || !!el.closest('[data-grid-card] [role="menu"]');
    if (el.matches('[data-grid-card]')) {
      const cell = el.closest<HTMLElement>('[data-grid-cell]');
      const id = el.dataset.id;
      const column = cell?.dataset.column;
      const row = cell?.dataset.plotline;
      if (id && column !== undefined && row !== undefined && !sameFocus(plot.focus, { column, row, id })) plot.focus = { column, row, id };
    } else if (el.matches('[data-testid="plot-cell-add"]') || el.matches('[data-grid-cell][data-empty="true"]')) {
      const cell = el.closest<HTMLElement>('[data-grid-cell]');
      const column = cell?.dataset.column;
      const row = cell?.dataset.plotline;
      if (column !== undefined && row !== undefined) plot.focus = { column, row, id: null };
    }
  }
  function onGridClick(e: MouseEvent) {
    const target = e.target as HTMLElement | null;
    if (!target || target.closest('[role="menu"], input')) return;
    const moreBtn = target.closest<HTMLElement>('[data-card-more]');
    if (moreBtn) {
      const card = moreBtn.closest<HTMLElement>('[data-grid-card]');
      const cell = card?.closest<HTMLElement>('[data-grid-cell]');
      const id = card?.dataset.id;
      const column = cell?.dataset.column;
      const row = cell?.dataset.plotline;
      if (id && column !== undefined && row !== undefined) {
        const isOpen = menu?.kind === 'card' && menu.id === id && menu.row === row;
        cardHandlers.onmenu(!isOpen, column, row, id);
      }
      return;
    }
    const addBtn = target.closest<HTMLElement>('[data-testid="plot-cell-add"]');
    if (addBtn) {
      const cell = addBtn.closest<HTMLElement>('[data-grid-cell]');
      if (cell?.dataset.column !== undefined && cell.dataset.plotline !== undefined) openInput(cell.dataset.column, cell.dataset.plotline, '');
      return;
    }
    const card = target.closest<HTMLElement>('[data-grid-card]');
    if (card) {
      if (!target.closest('[data-no-drag], [data-sortable-handle], input')) {
        const id = card.dataset.id;
        if (id) {
          if (plot.armed && structure && card.dataset.echo !== 'true') onplace(plot.armed, id);
          else onselect(id);
        }
      }
      return;
    }
    const cell = target.closest<HTMLElement>('[data-grid-cell][data-empty="true"]');
    if (cell?.dataset.column !== undefined && cell.dataset.plotline !== undefined && !inputHere(cell.dataset.column, cell.dataset.plotline)) {
      openInput(cell.dataset.column, cell.dataset.plotline, '');
    }
  }
  function onGridDblClick(e: MouseEvent) {
    const target = e.target as HTMLElement | null;
    if (!target || target.closest('[data-no-drag], input, [role="menu"]')) return;
    const card = target.closest<HTMLElement>('[data-grid-card]');
    const cell = card?.closest<HTMLElement>('[data-grid-cell]');
    if (card?.dataset.id && cell?.dataset.plotline !== undefined) void openScene(card.dataset.id, cell.dataset.plotline);
  }
  function onGridKeyDown(e: KeyboardEvent) {
    const target = e.target as HTMLElement | null;
    if (!target || target.tagName === 'INPUT' || target.closest('[role="menu"]')) return;
    if (target.matches('[data-grid-card]')) {
      const cell = target.closest<HTMLElement>('[data-grid-cell]');
      if (target.dataset.id && cell?.dataset.plotline !== undefined) onCardKey(e, target.dataset.id, cell.dataset.plotline);
      return;
    }
    if (target.matches('[data-testid="plot-cell-add"]') || target.matches('[data-grid-cell][data-empty="true"]')) {
      const cell = target.closest<HTMLElement>('[data-grid-cell]');
      if (cell?.dataset.column !== undefined && cell.dataset.plotline !== undefined && !inputHere(cell.dataset.column, cell.dataset.plotline)) {
        onSlotKey(e, cell.dataset.column, cell.dataset.plotline);
      }
    }
  }
  function onFocusOut(e: FocusEvent) {
    const to = e.relatedTarget as Element | null;
    if (to && !gridEl?.contains(to)) keysHere = false;
  }

  $effect(() => {
    const s = stop;
    void model;
    untrack(async () => {
      await tick();
      const a = document.activeElement as HTMLElement | null;
      if (!s || !keysHere) return;
      const lost = !a || a === document.body;
      const stale = !!a && !!gridEl?.contains(a) && a.matches('[data-grid-card], [data-grid-cell], [data-testid="plot-cell-add"]') && a.tabIndex !== 0;
      if (lost || stale) focusEl(stopEl(s));
    });
  });

  $effect(() => {
    const m = menu;
    if (m?.kind !== 'card') return;
    const col = model.columnOf.get(m.id);
    if (!col || !cellOf(model, col, m.row).includes(m.id)) untrack(() => (menu = null));
  });

  async function openScene(id: string, row: string) {
    plot.focus = { column: model.columnOf.get(id) ?? '', row, id };
    await binder.select(id, { holdInput: true });
    if (binder.selectedId !== id) return;
    ui.view = 'write';
    await tick();
    editorSession.focus();
  }

  async function renameCard(id: string, title: string | null) {
    if (!renamingCard || renamingCard.id !== id) return;
    const row = renamingCard.row;
    renamingCard = null;
    if (title !== null) await binder.rename(id, title.replace(/\s+/g, ' ').trim());
    await focusStop({ column: model.columnOf.get(id) ?? '', row, id });
  }

  function togglePlotline(id: string, line: string) {
    void binder.setMeta(id, (node) => {
      const list = listValue(node.meta.plotlines);
      const next = list.includes(line) ? list.filter((x) => x !== line) : [...list, line];
      return { meta: { plotlines: next.length ? next : null } };
    });
  }

  function cardMenu(node: BinderNode, row: string): MenuItem[] {
    const id = node.id;
    const has = new Set(listValue(node.meta.plotlines).map((x) => x.trim()));
    const items: MenuItem[] = [{ id: 'open', label: t('plot.menu.open'), run: () => void openScene(id, row) }];
    if (plotlines.length) {
      items.push({
        kind: 'group',
        id: 'plotlines',
        label: t('plot.menu.plotlines'),
        multi: true,
        choices: plotlines.map((p) => ({ id: p.id, label: p.name?.trim() || p.id, checked: has.has(p.id), run: () => togglePlotline(id, p.id) })),
      });
    }
    if (structure) {
      const beat = beatOf(node);
      items.push({
        kind: 'group',
        id: 'beat',
        label: t('plot.menu.beat'),
        value: beat ? fieldValueLabel(structure, 'beat', beat) : undefined,
        choices: [
          ...structure.beats.map((b) => ({
            id: b.id,
            label: beatName(b, structure.template),
            checked: beat === b.id,
            run: () => void binder.setMeta(id, { meta: { beat: b.id } }),
          })),
          { id: 'none', label: t('editor.beatNone'), checked: !beat, run: () => void binder.setMeta(id, { meta: { beat: null } }) },
        ],
      });
    }
    if (model.order === 'manuscript') {
      items.push(
        { id: 'earlier', label: t('plot.menu.earlier'), keys: 'Alt+PgUp', ariaKeys: 'Alt+PageUp', separator: true, run: () => void moveByKey({ id, row }, 'earlier') },
        { id: 'later', label: t('plot.menu.later'), keys: 'Alt+PgDn', ariaKeys: 'Alt+PageDown', run: () => void moveByKey({ id, row }, 'later') },
      );
    }
    items.push({ id: 'trash', label: t('plot.menu.trash'), danger: true, separator: true, run: () => void binder.trash(id) });
    return items;
  }

  function confirmRemove(id: string) {
    const def = plotlines.find((p) => p.id === id);
    if (!def) return;
    const name = def.name?.trim() || def.id;
    ui.confirm = {
      title: t('plot.removePlotline.title', { name }),
      items: [],
      more: 0,
      note: t('plot.removePlotline.body'),
      ok: t('plot.removePlotline.ok'),
      run: () => plot.removePlotline(id),
      afterRun: () => void focusStop(),
    };
  }

  function rowMenu(id: string): MenuItem[] {
    const i = plotlines.findIndex((p) => p.id === id);
    return [
      { id: 'rename', label: t('plot.menu.rename'), keys: 'F2', ariaKeys: 'F2', run: () => (renamingRow = id) },
      { id: 'up', label: t('plot.menu.moveUp'), keys: 'Alt+↑', ariaKeys: 'Alt+ArrowUp', disabled: i <= 0, run: () => void moveRow(id, -1) },
      { id: 'down', label: t('plot.menu.moveDown'), keys: 'Alt+↓', ariaKeys: 'Alt+ArrowDown', disabled: i < 0 || i >= plotlines.length - 1, run: () => void moveRow(id, 1) },
      { id: 'remove', label: t('plot.menu.remove'), danger: true, separator: true, run: () => confirmRemove(id) },
    ];
  }

  function columnMenu(col: Column): MenuItem[] {
    const i = colIndex.get(col.key) ?? -1;
    if (col.kind === 'placeholder') {
      const left = model.columns[i - 1];
      const right = model.columns[i + 1];
      const id = col.placeholder!.id;
      return [
        { id: 'rename', label: t('plot.menu.rename'), keys: 'F2', ariaKeys: 'F2', run: () => (renamingColumn = col.key) },
        { id: 'left', label: t('plot.menu.moveLeft'), disabled: !left || left.kind === 'loose', run: () => void moveColumn(col, -1) },
        { id: 'right', label: t('plot.menu.moveRight'), disabled: !right, run: () => void moveColumn(col, 1) },
        { id: 'remove', label: t('plot.menu.removeColumn'), danger: true, separator: true, run: () => void removeColumn(id) },
      ];
    }
    return [
      { id: 'rename', label: t('plot.menu.rename'), keys: 'F2', ariaKeys: 'F2', run: () => (renamingColumn = col.key) },
      { id: 'board', label: t('plot.menu.openBoard'), run: () => openBoard(col.folder!) },
    ];
  }

  function openBoard(folder: string) {
    board.open({ kind: 'folder', id: folder });
    ui.view = 'corkboard';
    board.showSeq++;
  }

  const headerEl = (sel: string) => gridEl?.querySelector<HTMLElement>(sel) ?? null;

  async function focusRowHeader(id: string) {
    await tick();
    headerEl(`[data-testid="plot-row-header"][data-plotline="${CSS.escape(id)}"]`)?.focus();
  }

  async function focusColumnHeader(key: string) {
    await tick();
    focusEl(headerEl(`[data-testid="plot-column"][data-column="${CSS.escape(key)}"]`));
  }

  async function moveRow(id: string, dir: -1 | 1) {
    await plot.movePlotline(id, dir);
    await focusRowHeader(id);
  }

  async function moveColumn(col: Column, dir: -1 | 1) {
    const before = captureRects(gridEl);
    if (await plot.moveColumn(col.placeholder!.id, dir)) {
      await tick();
      playFlip(gridEl, before);
    }
    await focusColumnHeader(col.key);
  }

  async function removeColumn(id: string) {
    const i = model.columns.findIndex((c) => c.key === `ph:${id}`);
    await plot.removeColumn(id);
    await tick();
    const next = model.columns[Math.min(i, model.columns.length - 1)];
    if (next) await focusColumnHeader(next.key);
    else void focusStop();
  }

  async function renameRow(id: string, name: string | null) {
    if (renamingRow !== id) return;
    renamingRow = null;
    if (name !== null) await plot.renamePlotline(id, name);
    await focusRowHeader(id);
  }

  async function renameColumn(col: Column, title: string | null) {
    if (renamingColumn !== col.key) return;
    renamingColumn = null;
    const clean = title?.replace(/\s+/g, ' ').trim();
    if (clean) {
      if (col.kind === 'placeholder') await plot.renameColumn(col.placeholder!.id, clean);
      else if (col.folder) await binder.rename(col.folder, clean);
    }
    await focusColumnHeader(col.key);
  }

  function onRowKey(e: KeyboardEvent, id: string) {
    if (isImeKey(e) || !id || renamingRow === id) return;
    if (e.key === 'F2' && !e.altKey && !e.ctrlKey) {
      e.preventDefault();
      renamingRow = id;
    } else if (e.altKey && !e.ctrlKey && !e.metaKey && (e.key === 'ArrowUp' || e.key === 'ArrowDown')) {
      e.preventDefault();
      void moveRow(id, e.key === 'ArrowUp' ? -1 : 1);
    } else if (e.key === 'ContextMenu' || (e.shiftKey && e.key === 'F10')) {
      e.preventDefault();
      menu = { kind: 'row', id };
    }
  }

  function onColumnKey(e: KeyboardEvent, col: Column) {
    if (isImeKey(e) || renamingColumn === col.key) return;
    const named = col.kind === 'chapter' || col.kind === 'placeholder';
    if (e.key === 'F2' && named && !e.altKey && !e.ctrlKey) {
      e.preventDefault();
      renamingColumn = col.key;
    } else if (col.kind === 'placeholder' && e.altKey && !e.ctrlKey && !e.metaKey && (e.key === 'ArrowLeft' || e.key === 'ArrowRight')) {
      e.preventDefault();
      void moveColumn(col, e.key === 'ArrowLeft' ? -1 : 1);
    } else if (named && (e.key === 'ContextMenu' || (e.shiftKey && e.key === 'F10'))) {
      e.preventDefault();
      menu = { kind: 'column', key: col.key };
    }
  }

  export async function reveal(id: string) {
    const column = model.columnOf.get(id);
    const node = model.nodes.get(id);
    if (!column || !node) return;
    const prim = primaryOf(node);
    const row = cellOf(model, column, prim).includes(id) ? prim : (model.rows.find((r) => cellOf(model, column, r.id).includes(id))?.id ?? prim);
    await focusStop({ column, row, id });
  }

  export function revealColumn(key: string) {
    const i = colIndex.get(key);
    if (i === undefined || !scrollEl) return;
    const left = sizes.edges[i] - labelW;
    const right = sizes.edges[i + 1];
    if (left < scrollEl.scrollLeft || right > scrollEl.scrollLeft + scrollEl.clientWidth) scrollEl.scrollTo({ left: Math.max(0, left - 8) });
  }

  export function open(id: string) {
    const node = model.nodes.get(id);
    return openScene(id, node ? primaryOf(node) : NO_PLOTLINE);
  }

  const blank = $derived(!model.columns.length && !model.rows.length && !newRow);

  export function addPlotline() {
    newRow = true;
  }

  export async function addColumn() {
    const id = await plot.addColumn();
    if (id) await focusColumnHeader(`ph:${id}`);
  }

  async function finishNewRow(name: string | null) {
    if (!newRow) return;
    newRow = false;
    const clean = name?.trim();
    const id = clean ? await plot.addPlotline(clean) : null;
    if (id) await focusRowHeader(id);
    else document.querySelector<HTMLElement>('[data-testid="plot-add-plotline"]')?.focus();
  }

  async function settle(run: () => Promise<boolean>) {
    const before = captureRects(gridEl);
    const moved = await run();
    await tick();
    if (moved) playFlip(gridEl, before);
    if (keysFree()) await focusStop(plot.focus);
  }

  function moveByKey(card: DragCard, key: MoveKey) {
    return settle(() => plot.keyMove(card, key));
  }

  function onDrop(card: DragCard, target: DragTarget, mode: DropMode) {
    plot.focus = { column: model.columnOf.get(card.id) ?? '', row: card.row, id: card.id };
    void settle(() => plot.move(card, target, mode));
  }

  const NAV: Record<string, NavKey> = { ArrowLeft: 'left', ArrowRight: 'right', ArrowUp: 'up', ArrowDown: 'down', Home: 'home', End: 'end' };

  function nav(e: KeyboardEvent, from: Focus): boolean {
    if (e.altKey || e.metaKey || !(e.key in NAV)) return false;
    let key = NAV[e.key];
    if (e.ctrlKey) {
      if (key !== 'home' && key !== 'end') return false;
      key = key === 'home' ? 'first' : 'last';
    }
    e.preventDefault();
    const next = gridNav(model, from, key);
    if (next) void focusStop(next);
    return true;
  }

  function onCardKey(e: KeyboardEvent, id: string, row: string) {
    if (isImeKey(e)) return;
    const column = model.columnOf.get(id) ?? '';
    if (e.key === 'ContextMenu' || (e.shiftKey && e.key === 'F10')) {
      e.preventDefault();
      menu = { kind: 'card', id, row };
      return;
    }
    if (e.altKey && !e.ctrlKey && !e.metaKey) {
      const key: MoveKey | null =
        e.key === 'ArrowLeft' ? 'left' : e.key === 'ArrowRight' ? 'right' : e.key === 'ArrowUp' ? (e.shiftKey ? 'add-up' : 'up') : e.key === 'ArrowDown' ? (e.shiftKey ? 'add-down' : 'down') : e.key === 'PageUp' ? 'earlier' : e.key === 'PageDown' ? 'later' : null;
      if (key) {
        e.preventDefault();
        void moveByKey({ id, row }, key);
      }
      return;
    }
    if (nav(e, { column, row, id })) return;
    if (e.ctrlKey || e.metaKey || e.altKey) return;
    if (e.key === 'Enter') {
      e.preventDefault();
      if (plot.armed && structure) onplace(plot.armed, id);
      else if (plot.selected === id) void openScene(id, row);
      else onselect(id);
    } else if (e.key === ' ') {
      e.preventDefault();
      onselect(plot.selected === id ? null : id);
    } else if (e.key === 'F2') {
      e.preventDefault();
      renamingCard = { id, row };
    }
  }

  const printable = (e: KeyboardEvent) => !e.ctrlKey && !e.metaKey && !e.altKey && [...e.key].length === 1;

  function onSlotKey(e: KeyboardEvent, column: string, row: string) {
    if (isImeKey(e)) return;
    if (nav(e, { column, row, id: null })) return;
    if (e.key === 'Enter' || e.key === ' ') {
      e.preventDefault();
      openInput(column, row, '');
    } else if (printable(e)) {
      e.preventDefault();
      openInput(column, row, e.key);
    }
  }

  function openInput(column: string, row: string, text: string) {
    if (editing) commit();
    plot.focus = { column, row, id: null };
    flushSync(() => (editing = { column, row, text }));
  }

  const clean = (s: string) => s.replace(/[\r\n]+/g, ' ').slice(0, MAX_TITLE);

  function commit() {
    const e = editing;
    if (!e) return;
    editing = null;
    const title = clean(e.text).trim();
    if (!title) return;
    void (async () => {
      const id = await plot.create(e.column, e.row, title);
      if (!id) return;
      if (keysFree()) await focusStop(plot.focus);
    })();
  }

  function cancelInput() {
    const e = editing;
    editing = null;
    if (e) void focusStop({ column: e.column, row: e.row, id: null });
  }

  function onInputKey(e: KeyboardEvent) {
    if (isImeKey(e)) return;
    e.stopPropagation();
    if (e.key === 'Enter') {
      e.preventDefault();
      const at = editing;
      if (!at || !clean(at.text).trim()) return cancelInput();
      commit();
      void focusStop({ column: at.column, row: at.row, id: null });
    } else if (e.key === 'Escape') {
      e.preventDefault();
      cancelInput();
    }
  }

  function onPaste(e: ClipboardEvent) {
    const text = e.clipboardData?.getData('text/plain');
    if (text === undefined || !editing) return;
    e.preventDefault();
    const el = e.currentTarget as HTMLInputElement;
    const start = el.selectionStart ?? el.value.length;
    const end = el.selectionEnd ?? start;
    const inserted = text.replace(/\r\n|\r|\n/g, ' ');
    const next = (el.value.slice(0, start) + inserted + el.value.slice(end)).slice(0, MAX_TITLE);
    editing.text = next;
    el.value = next;
    const caret = Math.min(next.length, start + inserted.length);
    el.setSelectionRange(caret, caret);
  }

  $effect(() => {
    const e = editing;
    if (!e) return;
    const key = plot.columnKey(e.column);
    if (key !== e.column && colIndex.has(key))
      untrack(() => {
        editing = { ...e, column: key };
        if (plot.focus?.column === e.column) plot.focus = { ...plot.focus, column: key };
      });
  });

  $effect(() => {
    const want = plot.stubAt;
    if (!want || !colIndex.has(want.column)) return;
    const row = model.rows.some((r) => r.id === want.row) ? want.row : (model.rows[0]?.id ?? NO_PLOTLINE);
    queueMicrotask(() => {
      if (plot.stubAt !== want) return;
      plot.stubAt = null;
      openInput(want.column, row, '');
      void tick().then(() => gridEl?.querySelector<HTMLElement>('[data-testid="plot-cell-input"]')?.scrollIntoView?.({ block: 'nearest', inline: 'center' }));
    });
  });

  const BEAT_TYPE = 'text/x-kalem-beat';
  let dropOver: HTMLElement | null = null;
  const beatCard = (e: Event) => (e.target as Element | null)?.closest?.<HTMLElement>('[data-grid-card]:not([data-echo])') ?? null;
  function setDropOver(el: HTMLElement | null) {
    if (dropOver === el) return;
    dropOver?.classList.remove('drop-over');
    dropOver = el;
    el?.classList.add('drop-over');
    ondragpreview(el?.dataset.id ?? null);
  }
  function onDragOver(e: DragEvent) {
    if (!e.dataTransfer?.types.includes(BEAT_TYPE)) return;
    const card = beatCard(e);
    setDropOver(card);
    if (!card) return;
    e.preventDefault();
    e.dataTransfer.dropEffect = 'copy';
  }
  function onDragLeave(e: DragEvent) {
    const to = e.relatedTarget as Node | null;
    if (dropOver && (!to || !dropOver.contains(to))) setDropOver(null);
  }
  function onBeatDrop(e: DragEvent) {
    const beat = e.dataTransfer?.getData(BEAT_TYPE);
    const card = beatCard(e);
    setDropOver(null);
    if (!beat || !card?.dataset.id) return;
    e.preventDefault();
    onplace(beat, card.dataset.id);
  }
  $effect(() => {
    if (!beatDrag) untrack(() => setDropOver(null));
  });

  let twins: HTMLElement[] = [];
  function lightTwins(id: string | null) {
    for (const el of twins) el.classList.remove('is-lit');
    twins = [];
    if (!id || !gridEl) return;
    const all = [...gridEl.querySelectorAll<HTMLElement>(`[data-grid-card][data-id="${CSS.escape(id)}"]`)];
    if (all.length < 2) return;
    twins = all;
    for (const el of all) el.classList.add('is-lit');
  }
  function onOver(e: PointerEvent) {
    const card = (e.target as Element).closest<HTMLElement>('[data-grid-card]');
    const id = card?.dataset.id ?? null;
    if (id !== (twins[0]?.dataset.id ?? null)) lightTwins(id);
  }

  const windowBlur = () => !document.hasFocus();


  const cardHandlers: CardHandlers = {
    onmenu: (o, column, row, id, reason) => {
      menu = o ? { kind: 'card', id, row } : null;
      if (!o && reason !== 'scroll') void focusStop({ column, row, id });
    },
    onrename: (id, title) => void renameCard(id, title),
  };

  const sceneCount = (row: string) => {
    let n = 0;
    for (const col of model.columns) n += cellOf(model, col.key, row).length;
    return n;
  };
</script>

<svelte:window bind:innerWidth={winW} />

<div class="pan" class:more style:--sb="{bar}px" style:--sbh="{barH}px">
<div
  class="scroll"
  data-testid="plot-scroll"
  data-overflow={more ? 'true' : undefined}
  onscroll={onScroll}
  {@attach (el: HTMLElement) => {
    scrollEl = el;
    const ro = new ResizeObserver((entries) => {
      for (const entry of entries) if (entry.target === el) viewport = entry.contentRect.width;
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
  }}
  use:gridDrag={{ onDrop, onStart: () => (menu = null), disabled: !!editing || !!renamingCard }}>
  <div class="sheet" class:show-syn={synopses} class:arming={!!plot.armed} class:beat-drag={beatDrag} data-grid-sheet>
    <!-- svelte-ignore a11y_interactive_supports_focus (pointer and drag highlights only; keys live on the roving cells and cards) -->
    <div
      class="grid"
      role={blank ? undefined : 'grid'}
      aria-label={blank ? undefined : t('plot.grid')}
      aria-rowcount={blank ? undefined : model.rows.length + 1 + (newRow ? 1 : 0)}
      aria-colcount={blank ? undefined : model.columns.length + 1}
      data-testid="plot-grid"
      bind:this={gridEl}
      onfocusin={onFocusIn}
      onfocusout={onFocusOut}
      onclick={onGridClick}
      ondblclick={onGridDblClick}
      onkeydown={onGridKeyDown}
      onpointerover={onOver}
      onpointerleave={() => lightTwins(null)}
      ondragover={onDragOver}
      ondragleave={onDragLeave}
      ondrop={onBeatDrop}
    >
      {#if !blank}
      <div class="row head" class:tiers role="row" aria-rowindex={1} data-drag-cover="top" style:grid-template-columns={template}>
        <div class="corner" role="columnheader" aria-colindex={1}>
          {#if tiers}<span class="ck part" aria-hidden="true">{t('plot.part')}</span>{/if}
          <span class="ck"><span aria-hidden="true">{model.order === 'story' ? t('plot.storyDate') : t('plot.chapter')}</span><span class="visually-hidden">{t('plot.plotline')}</span></span>
        </div>
        {#each shownParts as run (run.key)}
          <div class="band" class:pb={run.start > 0} aria-hidden="true" data-testid="plot-part" style:grid-column="{run.start + 2} / span {run.end - run.start}">
            <span class="pn">{run.kicker}</span>
            {#if run.kicker}<span class="pm">{formatCount(run.total, stats.unit)}</span>{/if}
          </div>
        {/each}
        {#each shown as { col, ci } (eachKey(col))}
          <ColumnHeader
            column={col}
            label={colLabels[ci]}
            index={ci + 2}
            meta={colMetas[ci]}
            {tiers}
            partBreak={partBreak(ci)}
            lit={litColumn === col.key}
            renaming={renamingColumn === col.key}
            menu={menu?.kind === 'column' && menu.key === col.key ? columnMenu(col) : null}
            onkey={(e) => onColumnKey(e, col)}
            onmenu={(open, reason) => {
              menu = open ? { kind: 'column', key: col.key } : null;
              // back to the header, unless the menu's choice took the keys (Rename's box)
              if (!open && reason !== 'scroll')
                void tick().then(() => {
                  if (renamingColumn !== col.key) void focusColumnHeader(col.key);
                });
            }}
            onrename={(title) => void renameColumn(col, title)}
            onlight={(on) => onlightcolumn(on ? col.key : null)}
          />
        {/each}
      </div>
      {/if}
      {#each model.rows as row, ri (row.id)}
        {@const label = rowLabel(row)}
        {@const dye = dyes.get(row.id) ?? 'nezumi'}
        <div
          class="row"
          class:unplotted={row.id === NO_PLOTLINE}
          role="row"
          aria-rowindex={ri + 2}
          data-testid="plot-row"
          data-plotline={row.id}
          style:grid-template-columns={template}
          style:--row-c="var(--{dye})"
        >
          <RowHeader
            menuOpen={menu?.kind === 'row' && menu.id === row.id}
            id={row.id}
            {label}
            {dye}
            numeral={numerals.get(row.id) ?? ''}
            total={scenesText(sceneCount(row.id))}
            hasMenu={row.id !== NO_PLOTLINE}
            renaming={renamingRow === row.id}
            dyeOpen={dyeOpen === row.id}
            menu={menu?.kind === 'row' && menu.id === row.id ? rowMenu(row.id) : null}
            onkey={(e) => onRowKey(e, row.id)}
            onmenu={(open, reason) => {
              menu = open ? { kind: 'row', id: row.id } : null;
              if (!open && reason !== 'scroll')
                void tick().then(() => {
                  if (renamingRow !== row.id) void focusRowHeader(row.id);
                });
            }}
            onrename={(name) => void renameRow(row.id, name)}
            onstartrename={() => (renamingRow = row.id)}
            ondyeopen={(open) => {
              dyeOpen = open ? row.id : null;
              if (!open) void tick().then(() => headerEl(`[data-testid="plot-row-header"][data-plotline="${CSS.escape(row.id)}"] [data-testid="plot-row-dye"]`)?.focus());
            }}
            ondye={(d) => {
              dyeOpen = null;
              void plot.setPlotlineColor(row.id, d);
              void tick().then(() => headerEl(`[data-testid="plot-row-header"][data-plotline="${CSS.escape(row.id)}"] [data-testid="plot-row-dye"]`)?.focus());
            }}
          />
          {#each shown as { col, ci } (eachKey(col))}
            {@const ids = cellOf(model, col.key, row.id)}
            {@const open = inputHere(col.key, row.id)}
            {@const empty = ids.length === 0}
            {@const colLabel = colLabels[ci]}
            <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_click_events_have_key_events, a11y_no_noninteractive_element_interactions (an empty cell is the grid's stop: keys in onSlotKey) -->
            <div
              class="cell"
              class:empty
              class:pb={partBreak(ci)}
              class:planned={col.kind === 'placeholder'}
              role="gridcell"
              aria-colindex={ci + 2}
              style:grid-column={ci + 2}
              tabindex={empty && !open ? (isStop(col.key, row.id, null) ? 0 : -1) : undefined}
              aria-label={empty && !open ? formatWhere(cellEmptyTpl, colLabel, label) : undefined}
              data-testid="plot-cell"
              data-column={col.key}
              data-plotline={row.id}
              data-empty={empty ? 'true' : 'false'}
              data-tip={empty && !open ? knotTip : undefined}
              data-grid-cell
            >
              {#if empty && !open}
                <span class="knot" aria-hidden="true" data-testid="plot-knot">+</span>
              {/if}
              {#if !empty}
                {@const stackMenuOpen =
                  (menu?.kind === 'card' && menu.row === row.id && ids.includes(menu.id)) ||
                  (renamingCard?.row === row.id && ids.includes(renamingCard.id))}
                <div class="stack" class:menu-open={stackMenuOpen} role="list" aria-label={formatWhere(cellLabelTpl, colLabel, label)}>
                  {#each ids as id (id)}
                    {@const node = model.nodes.get(id)!}
                    {@const view = viewOf(node)}
                    {@const prim = view.primary}
                    {@const isEcho = row.id !== NO_PLOTLINE && prim !== row.id}
                    <Card
                      {node}
                      column={col.key}
                      row={row.id}
                      {view}
                      {noSynopsis}
                      {synopses}
                      echo={isEcho ? { numeral: numerals.get(prim) ?? '', name: rowNames.get(prim) ?? '', dye: dyes.get(prim) ?? 'nezumi' } : null}
                      focusable={isStop(col.key, row.id, id)}
                      open={editorSession.activeId === id}
                      selected={plot.selected === id}
                      renaming={!!renamingCard && renamingCard.id === id && renamingCard.row === row.id}
                      menu={menu?.kind === 'card' && menu.id === id && menu.row === row.id ? cardMenu(node, row.id) : null}
                      handlers={cardHandlers}
                    />
                  {/each}
                </div>
              {/if}
              {#if open}
                <div class="stub-form">
                  <input
                    class="cell-input"
                    data-testid="plot-cell-input"
                    data-no-drag
                    aria-label={formatWhere(cellLabelTpl, colLabel, label)}
                    placeholder={t('plot.cellHint')}
                    maxlength={MAX_TITLE}
                    value={editing!.text}
                    oninput={(e) => {
                      const v = clean(e.currentTarget.value);
                      if (v !== e.currentTarget.value) e.currentTarget.value = v;
                      if (editing) editing.text = v;
                    }}
                    onkeydown={onInputKey}
                    onpaste={onPaste}
                    onblur={() => {
                      if (!windowBlur() && inputHere(col.key, row.id)) commit();
                    }}
                    {@attach (el: HTMLInputElement) => {
                      el.focus({ preventScroll: true });
                      const end = el.value.length;
                      el.setSelectionRange(end, end);
                    }}
                  />
                  <span class="stub-hint" aria-hidden="true">{t('plot.stubHint')}</span>
                </div>
              {:else if !empty}
                <button
                  class="add"
                  data-testid="plot-cell-add"
                  data-no-drag
                  tabindex={isStop(col.key, row.id, null) ? 0 : -1}
                  aria-label={formatWhere(cellLabelTpl, colLabel, label)}
                  data-tip={knotTip}>+</button
                >
              {/if}
            </div>
          {/each}
        </div>
      {/each}
      {#if newRow}
        <div class="row pending" role="row" style:grid-template-columns={template}>
          <div class="pending-head" role="rowheader">
            <div class="k">{t('plot.newPlotline')}</div>
            <input
              class="rename"
              data-testid="plot-row-rename"
              aria-label={t('plot.plotlineName')}
              maxlength="120"
              onkeydown={(e) => {
                if (isImeKey(e)) return;
                e.stopPropagation();
                if (e.key === 'Enter') {
                  e.preventDefault();
                  void finishNewRow(e.currentTarget.value);
                } else if (e.key === 'Escape') {
                  e.preventDefault();
                  void finishNewRow(null);
                }
              }}
              onblur={(e) => {
                if (!windowBlur()) void finishNewRow(e.currentTarget.value);
              }}
              {@attach (el: HTMLInputElement) => {
                el.focus();
                el.scrollIntoView?.({ block: 'nearest' });
              }}
            />
          </div>
        </div>
      {/if}
    </div>
  </div>
</div>
<span class="pan-cue" aria-hidden="true">→</span>
</div>

<style>
  .pan {
    position: relative;
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
  }
  .pan-cue {
    position: absolute;
    top: 0;
    right: var(--sb, 0px);
    bottom: var(--sbh, 0px);
    z-index: 4;
    width: 30px;
    display: flex;
    justify-content: flex-end;
    padding-top: 28px;
    padding-right: 4px;
    background: linear-gradient(to right, transparent, var(--bg));
    font-size: 16px;
    line-height: 1;
    color: var(--ink-2);
    opacity: 0;
    pointer-events: none;
    transition: opacity 0.15s var(--ease);
  }
  .pan.more .pan-cue {
    opacity: 1;
  }
  .scroll {
    position: relative;
    flex: 1;
    min-height: 0;
    overflow: auto;
    padding: 0 0 40px;
    scrollbar-width: thin;
    scrollbar-color: var(--line) transparent;
  }
  .scroll:global(.scrolling) .sheet:not(.beat-drag) {
    pointer-events: none;
  }
  .scroll:global(.scrolling) .sheet :global(.card),
  .scroll:global(.scrolling) .knot,
  .scroll:global(.scrolling) .add {
    transition: none;
  }
  .sheet {
    --gutter: 58px;
    position: relative;
    width: max-content;
    min-width: 100%;
    padding-right: 64px;
  }
  .row {
    --thread-y: 22px;
    display: grid;
    contain: style;
  }
  .row.head {
    position: sticky;
    top: 0;
    z-index: 3;
    background: var(--bg);
  }
  .corner {
    position: sticky;
    left: 0;
    z-index: 1;
    grid-column: 1;
    display: flex;
    flex-direction: column;
    padding-left: var(--gutter);
    background: var(--bg);
  }
  .tiers .corner {
    grid-row: 1 / span 2;
    display: grid;
    grid-template-rows: subgrid;
  }
  .band {
    grid-row: 1;
    min-width: 0;
    min-height: 24px;
    padding: 6px 12px 4px;
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 2px 10px;
    border-top: 1px solid var(--line);
    border-left: 1px solid var(--line-soft);
    border-bottom: 1px solid var(--line);
    background: color-mix(in oklab, var(--bg-rail) 64%, var(--bg));
  }
  .band.pb {
    border-left: 3px double var(--line);
  }
  .band .pn {
    min-width: 0;
    display: -webkit-box;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    overflow: hidden;
    font-size: 10.5px;
    line-height: 1.3;
    letter-spacing: 0.1em;
    text-transform: uppercase;
    color: var(--ink-2);
    overflow-wrap: anywhere;
  }
  .band .pm {
    flex: none;
    margin-left: auto;
    font-size: 11px;
    color: var(--ink-3);
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }
  .ck {
    display: flex;
    align-items: flex-end;
    flex: 1;
    padding: 6px 10px 8px 2px;
    border-bottom: 2px solid var(--line);
    background: color-mix(in oklab, var(--bg-rail) 74%, var(--bg));
    font-size: 10.5px;
    letter-spacing: 0.1em;
    text-transform: uppercase;
    color: var(--ink-3);
  }
  .ck:first-child {
    border-top: 1px solid var(--line);
  }
  .ck.part {
    flex: none;
    min-height: 24px;
    padding: 6px 10px 4px 2px;
    border-bottom: 1px solid var(--line);
    background: color-mix(in oklab, var(--bg-rail) 64%, var(--bg));
  }
  .row > :global([role='rowheader']) {
    position: sticky;
    left: 0;
    z-index: 2;
    padding-left: var(--gutter);
    background: var(--bg);
    background-clip: padding-box;
    box-shadow: inset 0 -1px 0 var(--line-soft);
  }
  .row > :global([role='rowheader'][data-menu='true']) {
    z-index: 6;
  }
  .row.unplotted > :global([role='rowheader']),
  .row.unplotted .cell {
    border-top: 1px dashed var(--line-soft);
  }
  .cell {
    position: relative;
    min-width: 0;
    min-height: 62px;
    padding: 9px 9px 11px;
    border-left: 1px solid var(--line-soft);
    border-bottom: 1px solid var(--line-soft);
    outline: none;
  }
  .cell.pb {
    border-left: 3px double var(--line);
  }
  .cell {
    background: linear-gradient(color-mix(in oklch, var(--row-c) 46%, transparent), color-mix(in oklch, var(--row-c) 46%, transparent)) 0 var(--thread-y) / 100% 1.25px no-repeat;
  }
  .cell:hover {
    background: linear-gradient(color-mix(in oklch, var(--row-c) 82%, transparent), color-mix(in oklch, var(--row-c) 82%, transparent)) 0 var(--thread-y) / 100% 1.25px no-repeat;
  }
  .cell.planned {
    background:
      repeating-linear-gradient(90deg, color-mix(in oklch, var(--row-c) 48%, transparent) 0 4px, transparent 4px 8px) 0 var(--thread-y) / 100% 1.25px no-repeat,
      repeating-linear-gradient(135deg, transparent 0 7px, color-mix(in oklab, var(--line-soft) 52%, transparent) 7px 8px);
  }
  .stack {
    position: relative;
    z-index: 1;
    display: flex;
    flex-direction: column;
    gap: 7px;
  }
  .stack.menu-open {
    z-index: 8;
  }
  .cell.empty {
    cursor: pointer;
  }
  .knot {
    position: absolute;
    z-index: 1;
    left: 50%;
    top: calc(var(--thread-y) - 10px);
    width: 20px;
    height: 20px;
    margin-left: -10px;
    display: grid;
    place-items: center;
    border-radius: 3px;
    background: var(--bg);
    border: 1px solid color-mix(in oklch, var(--row-c) 38%, var(--line));
    color: var(--ink-3);
    font-size: 14px;
    line-height: 1;
    opacity: 0.72;
    pointer-events: none;
    transition:
      opacity 0.15s var(--ease),
      border-color 0.15s var(--ease),
      color 0.15s var(--ease),
      background-color 0.15s var(--ease),
      transform 0.15s var(--ease);
  }
  .cell.planned .knot {
    background: color-mix(in oklab, var(--bg) 92%, transparent);
  }
  .cell.empty:hover .knot,
  .cell.empty:focus-visible .knot {
    opacity: 1;
    border-color: var(--row-c);
    color: var(--ink);
    background: color-mix(in oklch, var(--row-c) 14%, var(--bg-raise));
    transform: scale(1.08);
  }
  .cell.empty:focus-visible {
    box-shadow: inset 0 0 0 1px var(--focus-ring);
  }
  .add {
    position: relative;
    z-index: 1;
    display: grid;
    place-items: center;
    width: 20px;
    height: 20px;
    margin: 7px auto 0;
    border-radius: 3px;
    border: 1px solid color-mix(in oklch, var(--row-c) 38%, var(--line));
    background: var(--bg);
    font-size: 14px;
    line-height: 1;
    color: var(--ink-3);
    opacity: 0;
    transition: opacity 0.2s;
  }
  .cell:hover .add,
  .add:focus-visible {
    opacity: 1;
  }
  .add:hover,
  .add:focus-visible {
    border-color: var(--akari);
    color: var(--akari);
    outline: none;
  }
  .add:focus-visible {
    box-shadow: 0 0 0 var(--focus-ring-width) var(--focus-ring);
  }
  .stub-form {
    position: relative;
    z-index: 3;
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding: 6px 8px;
    background: var(--bg-raise);
    border: 1px dashed var(--akari);
    border-top: 2px solid var(--row-c);
    border-radius: 2px;
    box-shadow: 0 10px 22px -14px var(--shadow);
  }
  .stack + .stub-form {
    margin-top: 7px;
  }
  .cell-input,
  .rename {
    width: 100%;
    padding: 1px 0 3px;
    background: transparent;
    border: 0;
    border-bottom: 1px solid var(--line);
    font-family: var(--serif);
    font-size: 14px;
    line-height: 1.3;
    color: var(--ink);
    outline: none;
  }
  .cell-input:focus,
  .rename:focus {
    border-bottom-color: var(--akari);
  }
  .cell-input::placeholder {
    color: var(--ink-3);
    font-style: italic;
  }
  .stub-hint {
    font-size: 11px;
    color: var(--ink-3);
  }
  .pending-head {
    padding: 14px 36px 14px 2px;
  }
  .pending-head .k {
    font-size: 11px;
    letter-spacing: 0.09em;
    text-transform: uppercase;
    color: var(--ink-3);
    margin-bottom: 6px;
  }
  .cell:global([data-drop='true']) {
    background-color: color-mix(in oklch, var(--akari) 6%, transparent);
    box-shadow: inset 0 0 0 1px color-mix(in oklch, var(--akari) 40%, transparent);
  }
  .sheet :global(.grid-drop-indicator) {
    background: var(--akari);
    border-radius: 2px;
    z-index: 5;
  }
  .sheet :global(.grid-drop-indicator[data-mode='add']) {
    background: none;
    border-top: 2px dashed var(--akari);
    height: 0 !important;
  }
  :global(.grid-ghost) {
    opacity: 0.94;
    box-shadow: 0 18px 32px -18px var(--shadow);
  }
  :global(:is([data-platform='android'], [data-platform='ios'])) .knot {
    width: 26px;
    height: 26px;
    margin-left: -13px;
    top: calc(var(--thread-y) - 13px);
  }
  :global(:is([data-platform='android'], [data-platform='ios'])) .add {
    width: 26px;
    height: 26px;
    min-width: 0;
    min-height: 0;
    opacity: 0.72;
  }
  :global(:is([data-platform='android'], [data-platform='ios'])) .add::after {
    content: '';
    position: absolute;
    inset: -9px;
  }
  :global(:is([data-platform='android'], [data-platform='ios'])) .cell {
    min-height: 68px;
  }
  @media (max-width: 900px) {
    .sheet {
      --gutter: 22px;
      padding-right: 24px;
    }
  }
  @container plot (max-width: 1059px) {
    .pan,
    .scroll {
      flex: none;
    }
    .scroll {
      overflow-y: visible;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .pan-cue,
    .knot,
    .add {
      transition: none;
    }
  }
</style>
