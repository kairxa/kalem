<script lang="ts">
  import { flushSync, tick, untrack } from 'svelte';
  import { gridDrag, type DragCard, type DragTarget, type DropMode } from '../../../actions/gridDrag';
  import { isImeKey } from '../../../editor/ime';
  import { getLocale, t } from '../../../i18n';
  import type { BinderNode, PlotStructure } from '../../../ipc';
  import { roman, type Dye } from '../../../plot/dyes';
  import { NO_PLOTLINE, cellOf, gridNav, resolveFocus, sameFocus, type Column, type Focus, type GridModel, type MoveKey } from '../../../plot/grid';
  import { trashBinderWithUndo } from '../../../app/trashUndo';
  import { binder } from '../../../stores/binder.svelte';
  import { editorSession } from '../../../stores/editorSession.svelte';
  import { plot } from '../../../stores/plot.svelte';
  import { project } from '../../../stores/project.svelte';
  import { formatCount, stats } from '../../../stores/stats.svelte';
  import { scenesText } from '../../board/text';
  import { ui } from '../../../stores/ui.svelte';
  import { hasPendingSwitchFocus } from '../../ui/RoomSwitch.svelte';
  import type { MenuItem } from '../../binder/RowMenu.svelte';
  import Card, { type CardHandlers, type CardView } from './Card.svelte';
  import ColumnHeader from './ColumnHeader.svelte';
  import RowHeader from './RowHeader.svelte';
  import { addNewPlotRow, confirmRemovePlotline, focusColumnHeaderEl, focusRowDyeLater, focusRowHeaderEl, movePlotColumn, movePlotRow, openColumnBoard, openPlotScene, removePlotColumn, renamePlotColumn, settlePlotMove, toggleScenePlotline } from './gridActions';
  import { classifyFocusTarget, classifyGridClick, classifyGridDblClick, classifyGridKeyTarget, createBeatDropController, createGridScroller, createTwinHighlighter, focusEl, isGridKeysFree, stopEl } from './gridDom';
  import { MAX_TITLE, buildCardView, buildStatusLookup, cleanSceneTitle, computeColCounts, computeColumnSizes, computePartRuns, computeShownIndices, computeShownParts, findSceneRow, formatColumnMeta, formatWhere, isContextMenuKey, isPrintableKey, pasteSceneTitle, resolveAltMoveKey, resolveCardPlainKey, resolveColumnKeyAction, resolveNavKey, resolveRowKeyAction, sceneCountInRow, windowAt } from './gridLayout';
  import { buildCardMenu, buildColumnMenu, buildRowMenu } from './gridMenus';
  import { columnLabel, rowLabel } from './labels';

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

  let gridEl = $state<HTMLDivElement>();
  let viewport = $state(0);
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
  const statusNone = $derived(t('status.none'));
  const stubLabel = $derived(t('plot.stub'));
  const statusLookup = $derived(buildStatusLookup(statuses));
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
    const v = buildCardView(node, {
      statusLookup,
      statusNone,
      stubLabel,
      structure,
      known,
      unit: stats.unit,
      pickCount: (c) => stats.pick(c),
    });
    cardCache.set(node, v);
    return v;
  }
  const tiers = $derived(model.columns.some((c) => !!c.kicker));
  const colCounts = $derived(computeColCounts(model.columns, model.nodes, (c) => stats.pick(c)));
  const partRuns = $derived(computePartRuns(model.columns, colCounts));
  const partBreak = (ci: number) => ci > 0 && partRuns.runs[partRuns.runOf[ci]]?.start === ci;
  const colMetas = $derived(model.columns.map((c) => formatColumnMeta(c, colCounts, stats.unit)));
  const primaryOf = (node: BinderNode) => viewOf(node).primary;
  let winW = $state(typeof window === 'undefined' ? 1440 : window.innerWidth);
  const narrow = $derived(winW <= 900);
  const labelW = $derived(narrow ? 144 : 196);
  const sizes = $derived(computeColumnSizes(model.columns, viewport, labelW, narrow));
  const template = $derived(sizes.template);
  const scroller = createGridScroller({
    getTotalWidth: () => sizes.edges[sizes.edges.length - 1] ?? 0,
    getViewport: () => viewport,
    onViewport: (w) => (viewport = w),
    onMore: (next) => {
      if (next !== more) more = next;
    },
    onBars: (sb, sbh) => {
      if (sb !== bar) bar = sb;
      if (sbh !== barH) barH = sbh;
    },
    onScrollFrame: () => updateWindow(),
  });
  const currentWindow = () =>
    windowAt(sizes.edges, model.columns.length, scroller.getScrollLeft(), viewport || (typeof window === 'undefined' ? 1440 : window.innerWidth), labelW);
  let win = $state.raw<[number, number]>(currentWindow());
  function updateWindow() {
    const next = currentWindow();
    if (next[0] !== win[0] || next[1] !== win[1]) win = next;
  }
  $effect(() => {
    void sizes;
    void viewport;
    untrack(updateWindow);
  });
  const shown = $derived.by(() => {
    const pinned = [
      stop?.column,
      editing?.column,
      renamingColumn,
      renamingCard ? model.columnOf.get(renamingCard.id) : null,
      menu?.kind === 'column' ? menu.key : menu?.kind === 'card' ? model.columnOf.get(menu.id) : null,
    ];
    return computeShownIndices(colEntries.length, win, pinned, colIndex).map((ci) => colEntries[ci]);
  });

  const shownParts = $derived(
    computeShownParts(
      tiers,
      shown.map(({ ci }) => ci),
      partRuns,
    ),
  );

  const isStop = (column: string, row: string, id: string | null) => !!stop && stop.column === column && stop.row === row && stop.id === id;

  const eachKey = (col: Column) => {
    const ph = col.kind === 'chapter' ? plot.placeholderOf(col.key) : null;
    return ph && !colIndex.has(ph) ? ph : col.key;
  };
  const inputHere = (column: string, row: string) => !!editing && plot.columnKey(editing.column) === column && editing.row === row;

  async function focusStop(f: Focus | null = stop) {
    if (!f) return;
    if (!sameFocus(plot.focus, f)) plot.focus = f;
    await tick();
    focusEl(stopEl(gridEl, resolveFocus(model, f) ?? f));
  }

  $effect(() => {
    void ui.plotShowSeq;
    const keepSwitch = hasPendingSwitchFocus();
    untrack(async () => {
      await tick();
      if (keepSwitch || document.activeElement?.closest('[data-switch-opt]')) return;
      if (document.getElementById('contents')?.contains(document.activeElement)) return;
      if (stop) void focusStop(stop);
    });
  });

  let keysHere = false;
  function onFocusIn(e: FocusEvent) {
    const res = classifyFocusTarget(e.target as HTMLElement);
    keysHere = res.keysHere;
    if (res.focus && (!res.dedupe || !sameFocus(plot.focus, res.focus))) plot.focus = res.focus;
  }
  function onGridClick(e: MouseEvent) {
    const hit = classifyGridClick(e.target as HTMLElement | null);
    if (!hit) return;
    if (hit.kind === 'card-more') {
      const isOpen = menu?.kind === 'card' && menu.id === hit.id && menu.row === hit.row;
      cardHandlers.onmenu(!isOpen, hit.column, hit.row, hit.id);
    } else if (hit.kind === 'add') {
      openInput(hit.column, hit.row, '');
    } else if (hit.kind === 'card') {
      if (plot.armed && structure && !hit.echo) onplace(plot.armed, hit.id);
      else onselect(hit.id);
    } else if (!inputHere(hit.column, hit.row)) {
      openInput(hit.column, hit.row, '');
    }
  }
  function onGridDblClick(e: MouseEvent) {
    const hit = classifyGridDblClick(e.target as HTMLElement | null);
    if (hit) void openScene(hit.id, hit.row);
  }
  function onGridKeyDown(e: KeyboardEvent) {
    const hit = classifyGridKeyTarget(e.target as HTMLElement | null);
    if (!hit) return;
    if (hit.kind === 'card') onCardKey(e, hit.id, hit.row);
    else if (!inputHere(hit.column, hit.row)) onSlotKey(e, hit.column, hit.row);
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
      if (lost || stale) focusEl(stopEl(gridEl, s));
    });
  });

  $effect(() => {
    const m = menu;
    if (m?.kind !== 'card') return;
    const col = model.columnOf.get(m.id);
    if (!col || !cellOf(model, col, m.row).includes(m.id)) untrack(() => (menu = null));
  });

  const openScene = (id: string, row: string) => openPlotScene(model, id, row);

  async function renameCard(id: string, title: string | null) {
    if (!renamingCard || renamingCard.id !== id) return;
    const row = renamingCard.row;
    renamingCard = null;
    if (title !== null) await binder.rename(id, title.replace(/\s+/g, ' ').trim());
    await focusStop({ column: model.columnOf.get(id) ?? '', row, id });
  }

  function cardMenu(node: BinderNode, row: string): MenuItem[] {
    return buildCardMenu(node, row, plotlines, structure, model.order, {
      onOpen: (id, r) => void openScene(id, r),
      onTogglePlotline: toggleScenePlotline,
      onSetBeat: (id, beat) => void binder.setMeta(id, { meta: { beat } }),
      onMoveByKey: (id, r, key) => void moveByKey({ id, row: r }, key),
      onTrash: (id) => void trashBinderWithUndo(id),
    });
  }

  function rowMenu(id: string): MenuItem[] {
    return buildRowMenu(id, plotlines, {
      onRename: (rowId) => (renamingRow = rowId),
      onMove: (rowId, dir) => void moveRow(rowId, dir),
      onRemove: (rowId) => confirmRemovePlotline(rowId, plotlines, () => void focusStop()),
    });
  }

  function columnMenu(col: Column): MenuItem[] {
    return buildColumnMenu(col, colIndex.get(col.key) ?? -1, model.columns, {
      onRename: (key) => (renamingColumn = key),
      onMove: (c, dir) => void moveColumn(c, dir),
      onRemove: (id) => void removeColumn(id),
      onOpenBoard: openColumnBoard,
    });
  }

  const getGridEl = () => gridEl;
  const focusRowHeader = (id: string) => focusRowHeaderEl(gridEl, id);
  const focusColumnHeader = (key: string) => focusColumnHeaderEl(gridEl, key);
  const moveRow = (id: string, dir: -1 | 1) => movePlotRow(getGridEl, id, dir);
  const moveColumn = (col: Column, dir: -1 | 1) => movePlotColumn(getGridEl, col, dir);
  const removeColumn = (id: string) => removePlotColumn(() => model, getGridEl, id, () => void focusStop());

  async function renameRow(id: string, name: string | null) {
    if (renamingRow !== id) return;
    renamingRow = null;
    if (name !== null) await plot.renamePlotline(id, name);
    await focusRowHeader(id);
  }

  async function renameColumn(col: Column, title: string | null) {
    if (renamingColumn !== col.key) return;
    renamingColumn = null;
    await renamePlotColumn(getGridEl, col, title);
  }

  function onRowKey(e: KeyboardEvent, id: string) {
    if (isImeKey(e) || !id || renamingRow === id) return;
    const action = resolveRowKeyAction(e);
    if (!action) return;
    e.preventDefault();
    if (action.kind === 'rename') renamingRow = id;
    else if (action.kind === 'move') void moveRow(id, action.dir);
    else menu = { kind: 'row', id };
  }

  function onColumnKey(e: KeyboardEvent, col: Column) {
    if (isImeKey(e) || renamingColumn === col.key) return;
    const action = resolveColumnKeyAction(e, col.kind);
    if (!action) return;
    e.preventDefault();
    if (action.kind === 'rename') renamingColumn = col.key;
    else if (action.kind === 'move') void moveColumn(col, action.dir);
    else menu = { kind: 'column', key: col.key };
  }

  export async function reveal(id: string) {
    const column = model.columnOf.get(id);
    const node = model.nodes.get(id);
    if (!column || !node) return;
    await focusStop({ column, row: findSceneRow(model, column, id, primaryOf(node)), id });
  }

  export function revealColumn(key: string) {
    const i = colIndex.get(key);
    if (i === undefined) return;
    scroller.revealRange(sizes.edges[i] - labelW, sizes.edges[i + 1]);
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
    await addNewPlotRow(getGridEl, name);
  }

  const settle = (run: () => Promise<boolean>) => settlePlotMove(getGridEl, run, () => focusStop(plot.focus));
  const moveByKey = (card: DragCard, key: MoveKey) => settle(() => plot.keyMove(card, key));

  function onDrop(card: DragCard, target: DragTarget, mode: DropMode) {
    plot.focus = { column: model.columnOf.get(card.id) ?? '', row: card.row, id: card.id };
    void settle(() => plot.move(card, target, mode));
  }

  function nav(e: KeyboardEvent, from: Focus): boolean {
    const key = resolveNavKey(e);
    if (!key) return false;
    e.preventDefault();
    const next = gridNav(model, from, key);
    if (next) void focusStop(next);
    return true;
  }

  function onCardKey(e: KeyboardEvent, id: string, row: string) {
    if (isImeKey(e)) return;
    const column = model.columnOf.get(id) ?? '';
    if (isContextMenuKey(e)) {
      e.preventDefault();
      menu = { kind: 'card', id, row };
      return;
    }
    if (e.altKey && !e.ctrlKey && !e.metaKey) {
      const key = resolveAltMoveKey(e);
      if (key) {
        e.preventDefault();
        void moveByKey({ id, row }, key);
      }
      return;
    }
    if (nav(e, { column, row, id })) return;
    const plain = resolveCardPlainKey(e, !!plot.armed && !!structure, plot.selected === id);
    if (!plain) return;
    e.preventDefault();
    if (plain.kind === 'place') onplace(plot.armed!, id);
    else if (plain.kind === 'open') void openScene(id, row);
    else if (plain.kind === 'select') onselect(plain.nextSelected ? id : null);
    else renamingCard = { id, row };
  }

  function onSlotKey(e: KeyboardEvent, column: string, row: string) {
    if (isImeKey(e)) return;
    if (nav(e, { column, row, id: null })) return;
    if (e.key === 'Enter' || e.key === ' ') {
      e.preventDefault();
      openInput(column, row, '');
    } else if (isPrintableKey(e)) {
      e.preventDefault();
      openInput(column, row, e.key);
    }
  }

  function openInput(column: string, row: string, text: string) {
    if (editing) commit();
    plot.focus = { column, row, id: null };
    flushSync(() => (editing = { column, row, text }));
  }

  function commit() {
    const e = editing;
    if (!e) return;
    editing = null;
    const title = cleanSceneTitle(e.text).trim();
    if (!title) return;
    void (async () => {
      const id = await plot.create(e.column, e.row, title);
      if (!id) return;
      if (isGridKeysFree(gridEl)) await focusStop(plot.focus);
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
      if (!at || !cleanSceneTitle(at.text).trim()) return cancelInput();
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
    const { next, caret } = pasteSceneTitle(el.value, start, end, text);
    editing.text = next;
    el.value = next;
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

  const beatDrop = createBeatDropController(
    (scene) => ondragpreview(scene),
    (beat, scene) => onplace(beat, scene),
  );
  $effect(() => {
    if (!beatDrag) untrack(beatDrop.clear);
  });

  const twins = createTwinHighlighter(getGridEl);
  const windowBlur = () => !document.hasFocus();

  const cardHandlers: CardHandlers = {
    onmenu: (o, column, row, id, reason) => {
      menu = o ? { kind: 'card', id, row } : null;
      if (!o && reason !== 'scroll') void focusStop({ column, row, id });
    },
    onrename: (id, title) => void renameCard(id, title),
  };

  const sceneCount = (row: string) => sceneCountInRow(model, row);
</script>

<svelte:window bind:innerWidth={winW} />

<div class="pan" class:more style:--sb="{bar}px" style:--sbh="{barH}px">
<div
  class="scroll"
  data-testid="plot-scroll"
  data-overflow={more ? 'true' : undefined}
  onscroll={scroller.onScroll}
  {@attach scroller.attach}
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
      onpointerover={twins.onOver}
      onpointerleave={() => twins.light(null)}
      ondragover={beatDrop.onDragOver}
      ondragleave={beatDrop.onDragLeave}
      ondrop={beatDrop.onDrop}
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
              if (!open) focusRowDyeLater(gridEl, row.id);
            }}
            ondye={(d) => {
              dyeOpen = null;
              void plot.setPlotlineColor(row.id, d);
              focusRowDyeLater(gridEl, row.id);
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
                      const v = cleanSceneTitle(e.currentTarget.value);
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
    width: 44px;
    display: flex;
    justify-content: flex-end;
    padding-top: 28px;
    padding-right: 6px;
    background: linear-gradient(to right, transparent, color-mix(in oklch, var(--bg) 90%, transparent) 70%, var(--bg));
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
    border-radius: var(--radius-sm);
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
    inset: -10px;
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
