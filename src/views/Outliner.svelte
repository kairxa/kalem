<script lang="ts">
  import { onDestroy, tick, untrack } from 'svelte';
  import { viewFade } from '../lib/actions/motion';
  import { canMultiSelect, handleOutlinerMultiClick, handleOutlinerMultiKey } from '../lib/components/binder/binderSelection';
  import BoardHeader from '../lib/components/board/BoardHeader.svelte';

  const loadBatchBar = () => import('../lib/components/binder/BatchBar.svelte');
  import { totalText } from '../lib/components/board/text';
  import CellEditor from '../lib/components/outliner/CellEditor.svelte';
  import ColumnMenu from '../lib/components/outliner/ColumnMenu.svelte';
  import FieldForm from '../lib/components/outliner/FieldForm.svelte';
  import type MobileOutlinerComponent from '../lib/components/outliner/MobileOutliner.svelte';
  import Icon from '../lib/components/ui/Icon.svelte';
  import { isImeKey } from '../lib/editor/ime';
  import { getLocale, t } from '../lib/i18n';
  import { formatIsoDate } from '../lib/i18n/dates';
  import type { BinderNode, FieldDef } from '../lib/ipc';
  import { fieldValueLabel } from '../lib/plot/beats';
  import { binder } from '../lib/stores/binder.svelte';
  import { docsIn, liveDoc, liveFolder, scopeKey } from '../lib/stores/board';
  import { board } from '../lib/stores/board.svelte';
  import { codex } from '../lib/stores/codex.svelte';
  import { collections } from '../lib/stores/collections.svelte';
  import { editorSession } from '../lib/stores/editorSession.svelte';
  import { displayValue, fieldName, listValue } from '../lib/stores/fields';
  import {
    allColumns,
    folderRows,
    metaColumn,
    metaKeyOf,
    nextSort,
    sortNodes,
    toggleColumn,
    visibleColumns,
    type OutlineRow,
    type Sort,
  } from '../lib/stores/outliner';
  import { project } from '../lib/stores/project.svelte';
  import { settings } from '../lib/stores/settings.svelte';
  import { formatNumber, stats } from '../lib/stores/stats.svelte';
  import { findTag, tagName } from '../lib/stores/tags';
  import { mobile } from '../lib/mobile/hooks.svelte';
  import { isMobileOs } from '../lib/platform';
  import { ui } from '../lib/stores/ui.svelte';

  const uid = $props.id();
  let grid = $state<HTMLTableElement>();
  let sort = $state<Sort | null>(null);
  let active = $state<{ row: string; col: string } | null>(null);
  let editing = $state(false);
  let editMetrics = $state<{ height: number; top: number } | null>(null);
  const keptKeywords = new Map<string, string>();
  $effect(() => {
    void project.session;
    keptKeywords.clear();
  });
  let columnsOpen = $state(false);
  let fieldFormOpen = $state(false);
  let MobileOutliner = $state.raw<typeof MobileOutlinerComponent | null>(null);

  $effect(() => {
    if (mobile.isCompact && !MobileOutliner) {
      void import('../lib/components/outliner/MobileOutliner.svelte').then((m) => {
        MobileOutliner = m.default;
      });
    }
  });

  const tree = $derived(binder.tree);
  const scope = $derived(board.current);
  const folder = $derived(tree && scope?.kind === 'folder' ? liveFolder(tree, scope.id) : null);
  const collection = $derived(scope?.kind === 'collection' ? collections.find(scope.id) : null);
  const fields = $derived(project.info?.fields ?? []);
  const columns = $derived(allColumns(fields));
  const visible = $derived(visibleColumns(project.info ? settings.columnsFor(project.info.id) : null, fields));
  const docs = $derived.by((): BinderNode[] => {
    if (folder) return docsIn(folder);
    if (tree && collection) return collections.ids.map((id) => liveDoc(tree, id)).filter((n): n is BinderNode => !!n);
    return [];
  });
  const rows = $derived.by((): OutlineRow[] => {
    if (sort) {
      const ctx = { fields, unit: stats.unit, statuses: project.info?.statuses ?? [], labels: project.info?.labels ?? [], refText: (v: string) => codex.refText(v) };
      return sortNodes(docs, sort, ctx, getLocale()).map((node) => ({ kind: 'row', node, depth: 0 }));
    }
    return folder ? folderRows(folder) : docs.map((node) => ({ kind: 'row', node, depth: 0 }));
  });
  const sceneIds = $derived(rows.filter((r) => r.kind === 'row').map((r) => r.node.id));
  const counts = $derived(folder ? folder.counts : docs.reduce((c, n) => ({ words: c.words + n.counts.words, chars: c.chars + n.counts.chars }), { words: 0, chars: 0 }));
  const cell = $derived.by(() => {
    const row = active && sceneIds.includes(active.row) ? active.row : board.focusId && sceneIds.includes(board.focusId) ? board.focusId : (sceneIds[0] ?? null);
    const col = active && visible.includes(active.col) ? active.col : 'title';
    return row ? { row, col } : null;
  });

  const fieldOf = (col: string): FieldDef | null => fields.find((f) => f.key === metaKeyOf(col)) ?? null;
  const numeric = (col: string) => col === 'words' || fieldOf(col)?.type === 'number';

  function colName(col: string): string {
    switch (col) {
      case 'title':
        return t('outliner.col.title');
      case 'status':
        return t('binder.status');
      case 'label':
        return t('binder.label');
      case 'words':
        return t(stats.unit === 'words' ? 'settings.unitWords' : 'settings.unitChars');
      case 'keywords':
        return t('meta.keywords');
      case 'synopsis':
        return t('meta.synopsis');
    }
    const def = fieldOf(col);
    return def ? fieldName(def) : (metaKeyOf(col) ?? col);
  }

  function formatMetaCell(node: BinderNode, key: string, col: string): string {
    const def = fieldOf(col);
    if (def?.type === 'plotlines') {
      const names = new Map((project.info?.plotlines ?? []).map((p) => [p.id, p.name || p.id]));
      return listValue(node.meta[key])
        .map((id) => names.get(id) ?? id)
        .join(', ');
    }
    const text = displayValue(node.meta[key]);
    if (def?.type === 'codex-ref') return codex.refText(text);
    if (def?.type === 'choice') return fieldValueLabel(project.info?.plot.structure ?? null, key, text);
    return def?.type === 'date' ? (formatIsoDate(text) ?? text) : text;
  }

  function cellText(node: BinderNode, col: string): string {
    switch (col) {
      case 'title':
        return node.title;
      case 'words':
        return formatNumber(stats.pick(node.counts));
      case 'keywords':
        return node.keywords.join(', ');
      case 'synopsis':
        return node.synopsis ?? '';
    }
    const key = metaKeyOf(col);
    return key ? formatMetaCell(node, key, col) : '';
  }

  const cellEl = (row: string, col: string) => grid?.querySelector<HTMLElement>(`tr[data-node-id="${CSS.escape(row)}"] td[data-col="${CSS.escape(col)}"]`) ?? null;

  async function focusCell(row: string, col: string) {
    active = { row, col };
    board.focusId = row;
    await tick();
    const el = cellEl(row, col);
    el?.focus();
    el?.scrollIntoView({ block: 'nearest' });
  }

  $effect(() => {
    void board.showSeq;
    untrack(async () => {
      await tick();
      if (document.getElementById('contents')?.contains(document.activeElement)) return;
      if (cell) cellEl(cell.row, cell.col)?.focus();
    });
  });

  $effect(() => {
    const seq = board.revealSeq;
    if (seq === board.revealDone) return;
    board.revealDone = seq;
    untrack(async () => {
      const id = board.focusId;
      if (!id) return;
      active = { row: id, col: cell?.col ?? 'title' };
      await tick();
      cellEl(id, active.col)?.scrollIntoView({ block: 'nearest' });
    });
  });

  function setColumns(next: string[]) {
    if (project.info) settings.setColumns(project.info.id, next);
  }

  async function openScene(id: string) {
    board.focusId = id;
    await binder.select(id, { holdInput: true });
    if (binder.selectedId !== id) return;
    ui.view = 'write';
    await tick();
    editorSession.focus();
  }

  const editable = (col: string) => col !== 'words' && (metaKeyOf(col) === null || !!fieldOf(col));

  function startEdit(row: string, col: string) {
    if (!editable(col)) return;
    if (col === 'synopsis') {
      const td = cellEl(row, col);
      const v = td?.querySelector<HTMLElement>('.v');
      if (td) {
        const cs = getComputedStyle(td);
        const padTop = parseFloat(cs.paddingTop) || 0;
        const padBottom = parseFloat(cs.paddingBottom) || 0;
        const height = Math.max(0, td.clientHeight - padTop - padBottom);
        const vRect = v?.getBoundingClientRect();
        const top =
          vRect && vRect.height > 0 ? Math.max(0, Math.round(vRect.top - td.getBoundingClientRect().top - padTop)) : 0;
        editMetrics = { height, top };
      } else {
        editMetrics = null;
      }
    } else {
      editMetrics = null;
    }
    active = { row, col };
    editing = true;
  }

  async function stopEdit(move: 'tab' | 'shift-tab' | 'blur' | null) {
    editing = false;
    editMetrics = null;
    const c = cell;
    if (!c || move === 'blur') return;
    if (!move) return focusCell(c.row, c.col);
    const next = step(c, move === 'tab' ? 1 : -1);
    await focusCell(next.row, next.col);
  }

  function step(c: { row: string; col: string }, delta: 1 | -1) {
    const i = visible.indexOf(c.col) + delta;
    if (i >= 0 && i < visible.length) return { row: c.row, col: visible[i] };
    const r = sceneIds.indexOf(c.row) + delta;
    if (r < 0 || r >= sceneIds.length) return c;
    return { row: sceneIds[r], col: visible[delta > 0 ? 0 : visible.length - 1] };
  }

  function navCellForKey(key: string, row: string, col: string): { row: string; col: string } | null {
    const r = sceneIds.indexOf(row);
    const c = visible.indexOf(col);
    if (key === 'ArrowDown') return { row: sceneIds[Math.min(r + 1, sceneIds.length - 1)], col };
    if (key === 'ArrowUp') return { row: sceneIds[Math.max(r - 1, 0)], col };
    if (key === 'ArrowRight') return { row, col: visible[Math.min(c + 1, visible.length - 1)] };
    if (key === 'ArrowLeft') return { row, col: visible[Math.max(c - 1, 0)] };
    if (key === 'Home') return { row, col: visible[0] };
    if (key === 'End') return { row, col: visible.at(-1)! };
    return null;
  }

  function onCellKey(e: KeyboardEvent, row: string, col: string) {
    if (isImeKey(e) || e.target !== e.currentTarget) return;
    if (!editing && handleOutlinerMultiKey(e, row, col, sceneIds, focusCell)) return;
    if (e.key === 'Enter' && (e.ctrlKey || e.metaKey)) {
      e.preventDefault();
      void openScene(row);
      return;
    }
    if (e.altKey || e.ctrlKey || e.metaKey) return;
    if (e.key === 'Enter' || e.key === 'F2') {
      e.preventDefault();
      startEdit(row, col);
      return;
    }
    const next = navCellForKey(e.key, row, col);
    if (!next) return;
    e.preventDefault();
    void focusCell(next.row, next.col);
  }

  function onSortClick(col: string) {
    sort = nextSort(sort, col);
  }

  const outlinerMulti = $derived(canMultiSelect() && binder.isMulti && binder.multiSurface === 'outliner');
  const outlinerSelectedIds = $derived(outlinerMulti ? sceneIds.filter((id) => binder.multiIds.has(id)) : []);
  const scopeMarker = $derived(`${board.current ? scopeKey(board.current) : ''}|${collections.shownId ?? ''}`);
  let lastScopeMarker = '';

  $effect(() => {
    const marker = scopeMarker;
    if (lastScopeMarker && marker !== lastScopeMarker) {
      untrack(() => {
        if (binder.multiSurface === 'outliner') binder.clearMulti();
      });
    }
    lastScopeMarker = marker;
  });

  $effect(() => {
    const visibleIds = new Set(sceneIds);
    untrack(() => {
      if (binder.isMulti && binder.multiSurface === 'outliner') binder.reconcileMulti('outliner', visibleIds);
    });
  });

  onDestroy(() => {
    if (binder.multiSurface === 'outliner') binder.clearMulti();
  });

  async function fieldSaved(def: FieldDef) {
    fieldFormOpen = false;
    setColumns(toggleColumn(visible, metaColumn(def.key), project.info?.fields ?? fields));
    await tick();
    document.querySelector<HTMLElement>('[data-testid="outliner-columns"]')?.focus();
  }
</script>

<section class="outliner" aria-labelledby="{uid}-title" data-testid="outliner" data-scope={scope ? scopeKey(scope) : undefined} in:viewFade out:viewFade>
  <div class="outliner-in">
    <BoardHeader view="outliner" {folder} {collection} scenes={docs.length} {counts} titleId="{uid}-title">
      {#snippet extra()}
        <div class="cols">
          <button
            class="colbtn"
            data-testid="outliner-columns"
            aria-haspopup="menu"
            aria-expanded={columnsOpen}
            onclick={() => {
              fieldFormOpen = false;
              columnsOpen = !columnsOpen;
            }}
          >
            <Icon name="settings" size={13} />{t('outliner.columns')}
          </button>
          {#if columnsOpen}
            <ColumnMenu
              {columns}
              {visible}
              name={colName}
              ontoggle={(col) => setColumns(toggleColumn(visible, col, fields))}
              onnewfield={() => {
                columnsOpen = false;
                fieldFormOpen = true;
              }}
              onclose={() => {
                columnsOpen = false;
                document.querySelector<HTMLElement>('[data-testid="outliner-columns"]')?.focus();
              }}
            />
          {/if}
          {#if fieldFormOpen}
            <FieldForm
              onsaved={fieldSaved}
              oncancel={() => {
                fieldFormOpen = false;
                document.querySelector<HTMLElement>('[data-testid="outliner-columns"]')?.focus();
              }}
            />
          {/if}
        </div>
      {/snippet}
    </BoardHeader>

    {#if mobile.isCompact}
      {#if MobileOutliner}
        <MobileOutliner
          {rows}
          {visible}
          {sort}
          {colName}
          {cellText}
          {fieldOf}
          {editable}
          onopen={(id) => void openScene(id)}
          onsort={onSortClick}
          onclearsort={() => (sort = null)}
        />
      {/if}
    {:else}
    <table class="grid" role="grid" aria-multiselectable={canMultiSelect() ? 'true' : undefined} aria-labelledby="{uid}-title" data-testid="outliner-grid" bind:this={grid}>
    <thead>
      <tr>
        {#each visible as col (col)}
          {@const sorted = sort?.col === col ? sort.dir : null}
          <th scope="col" class:num={numeric(col)} class="c-{col === 'title' ? 'title' : 'other'}" data-testid="outliner-head" data-col={col} aria-sort={sorted ?? 'none'}>
            <button class="sort" data-testid="outliner-sort" title={t('outliner.sortBy', { name: colName(col) })} onclick={() => onSortClick(col)}>
              <span>{colName(col)}</span>
              <span class="arrow" class:on={!!sorted} class:desc={sorted === 'descending'} aria-hidden="true"><Icon name="chev" size={9} /></span>
            </button>
          </th>
        {/each}
      </tr>
    </thead>
    <tbody>
      {#each rows as r (r.kind + r.node.id)}
        {#if r.kind === 'group'}
          <tr class="group" data-testid="outliner-group" data-folder-id={r.node.id} aria-label={r.node.title}>
            <td colspan={visible.length} style="--d:{r.depth}">
              <span class="gtitle">{r.node.title}</span>
              <span class="gtot">{totalText(r.scenes, r.counts)}</span>
            </td>
          </tr>
        {:else}
          {@const node = r.node}
          <tr
            class="row"
            class:is-open={editorSession.activeId === node.id}
            class:is-multi-selected={outlinerMulti && binder.multiIds.has(node.id)}
            data-testid="outliner-row"
            data-node-id={node.id}
            aria-label={node.title}
            aria-selected={outlinerMulti ? binder.multiIds.has(node.id) : cell?.row === node.id}
          >
            {#each visible as col (col)}
              {@const on = cell?.row === node.id && cell.col === col}
              <!-- svelte-ignore a11y_click_events_have_key_events (keys: onCellKey) -->
              <td
                class="c-{col === 'title' ? 'title' : col === 'synopsis' ? 'syn' : 'other'}"
                class:num={numeric(col)}
                class:active={on}
                class:editing={on && editing && editable(col)}
                role="gridcell"
                tabindex={on && !editing ? 0 : -1}
                style={col === 'title' ? `--d:${r.depth}` : undefined}
                data-testid="outliner-cell"
                data-col={col}
                data-active={on ? 'true' : undefined}
                onclick={(e) => {
                  if (on && editing) return;
                  if (!editing && handleOutlinerMultiClick(e, node.id, cell?.row ?? null, sceneIds)) return;
                  if (outlinerMulti || binder.selectionAnchor) binder.clearMulti();
                  if (isMobileOs() && on && editable(col)) {
                    startEdit(node.id, col);
                    return;
                  }
                  editing = false;
                  editMetrics = null;
                  void focusCell(node.id, col);
                }}
                ondblclick={() => startEdit(node.id, col)}
                onkeydown={(e) => onCellKey(e, node.id, col)}
              >
                {#if on && editing && editable(col)}
                  <CellEditor
                    {node}
                    {col}
                    def={fieldOf(col)}
                    label={colName(col)}
                    restingHeight={col === 'synopsis' ? (editMetrics?.height ?? 0) : 0}
                    restingTop={col === 'synopsis' ? (editMetrics?.top ?? 0) : 0}
                    kept={col === 'keywords' ? keptKeywords.get(node.id) : undefined}
                    onkeep={col === 'keywords' ? (text) => { if (text === null) keptKeywords.delete(node.id); else keptKeywords.set(node.id, text); } : undefined}
                    onclose={stopEdit}
                  />
                {:else if col === 'status' || col === 'label'}
                  {@const def = findTag((col === 'status' ? project.info?.statuses : project.info?.labels) ?? [], col === 'status' ? node.status : node.label)}
                  {#if def}
                    <span class="tag c-{def.color}" class:square={col === 'label'}><i aria-hidden="true"></i>{tagName(def, col)}</span>
                  {/if}
                {:else if col === 'title'}
                  <span class="title-cell">
                    {#if outlinerMulti && binder.multiIds.has(node.id)}
                      <span class="mcheck" aria-hidden="true">✓</span>
                    {/if}
                    <span class="v">{cellText(node, col)}</span>
                    <button
                      type="button"
                      class="open-btn"
                      data-testid="outliner-open-scene"
                      tabindex={-1}
                      title={t('outliner.openHint')}
                      aria-label={t('outliner.openScene', { title: node.title })}
                      onclick={(e) => {
                        e.stopPropagation();
                        void openScene(node.id);
                      }}
                    >
                      <Icon name="arrow" size={12} />
                    </button>
                  </span>
                {:else}
                  <span class="v">{cellText(node, col)}</span>
                {/if}
              </td>
            {/each}
          </tr>
        {/if}
      {:else}
        <tr class="group">
          <td colspan={visible.length}><span class="emptyrow">{t('outliner.empty')}</span></td>
        </tr>
      {/each}
    </tbody>
  </table>
    {/if}
    {#if outlinerMulti && outlinerSelectedIds.length >= 2}
      {#await loadBatchBar() then mod}
        <mod.default
          variant="outliner"
          ids={outlinerSelectedIds}
          onSingleOutliner={(sole) => void focusCell(sole, cell?.col ?? visible[0] ?? 'title')}
          onClear={() => {
            const targetRow = cell?.row ?? outlinerSelectedIds[0];
            const targetCol = cell?.col ?? visible[0] ?? 'title';
            binder.clearMulti();
            if (targetRow) void focusCell(targetRow, targetCol);
          }}
        />
      {/await}
    {/if}
  </div>
</section>

<style>
  .outliner {
    --pad-top: var(--room-top);
    position: absolute;
    inset: 0;
    overflow: auto;
    container-type: inline-size;
    container-name: outliner;
    padding: var(--pad-top) 0 48px;
    scroll-padding-top: 44px;
    scrollbar-width: thin;
    scrollbar-color: var(--line) transparent;
  }
  .outliner-in {
    padding: 0 var(--room-x-end) 0 var(--room-x);
  }
  .cols {
    position: relative;
  }
  .colbtn {
    display: inline-flex;
    align-items: center;
    gap: 7px;
    padding: 4px 12px 4px 10px;
    border: 1px solid var(--line);
    border-radius: var(--radius-btn);
    font-size: 13px;
    color: var(--ink-2);
    transition:
      color 0.18s,
      border-color 0.18s,
      background-color 0.18s;
  }
  .colbtn:hover,
  .colbtn[aria-expanded='true'] {
    color: var(--ink);
    border-color: var(--ink-3);
    background: color-mix(in oklch, var(--bg-raise) 65%, transparent);
  }
  .colbtn:focus-visible {
    color: var(--ink);
    border-color: var(--ink-3);
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 2px;
  }
  .grid {
    width: 100%;
    border-collapse: collapse;
    font-size: 14px;
    color: var(--ink-2);
  }
  th {
    position: sticky;
    top: calc(-1 * var(--pad-top));
    z-index: 2;
    background: var(--bg);
    text-align: left;
    font-weight: 400;
    border-bottom: 1px solid var(--line);
    padding: 0;
    white-space: nowrap;
  }
  .sort {
    display: flex;
    align-items: center;
    gap: 6px;
    width: 100%;
    padding: 10px 12px 8px;
    font-size: 12px;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: var(--ink-3);
    transition: color 0.15s;
  }
  th.num .sort {
    justify-content: flex-start;
    flex-direction: row-reverse;
  }
  .sort:hover,
  th[aria-sort='ascending'] .sort,
  th[aria-sort='descending'] .sort {
    color: var(--ink);
  }
  .sort:focus-visible {
    color: var(--ink);
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: -1px;
  }
  .arrow {
    display: grid;
    opacity: 0;
    transform: rotate(-90deg);
    transition:
      opacity 0.18s,
      transform 0.2s var(--ease);
  }
  .sort:hover .arrow,
  .sort:focus-visible .arrow {
    opacity: 0.45;
  }
  .arrow.on,
  .sort:hover .arrow.on,
  .sort:focus-visible .arrow.on {
    opacity: 1;
  }
  .arrow.desc {
    transform: rotate(90deg);
  }
  td {
    padding: 10px 12px;
    border-bottom: 1px solid var(--line-soft);
    vertical-align: baseline;
    outline: none;
    max-width: 340px;
  }
  td.num,
  th.num {
    text-align: right;
    font-variant-numeric: tabular-nums;
  }
  td.c-title {
    font-family: var(--serif);
    font-size: 16px;
    color: var(--ink);
    padding-left: calc(12px + var(--d, 0) * 16px);
    min-width: 200px;
  }
  .title-cell {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    min-width: 0;
  }
  tr.row.is-multi-selected td {
    background: color-mix(in oklch, var(--ink) 7%, transparent);
  }
  .mcheck {
    font-size: 10px;
    line-height: 1;
    color: var(--ink-2);
    margin-right: 4px;
    flex: none;
  }
  .title-cell .v {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .open-btn {
    flex: none;
    display: inline-grid;
    place-items: center;
    width: 24px;
    height: 24px;
    border-radius: var(--radius-sm);
    color: var(--ink-3);
    opacity: 0;
    transition: opacity 0.14s, color 0.14s, background 0.14s;
  }
  tr.row:hover .open-btn,
  tr.row:focus-within .open-btn,
  td.c-title.active .open-btn {
    opacity: 1;
  }
  .open-btn:hover {
    color: var(--ink);
    background: var(--bg-hover);
  }
  .open-btn:focus-visible {
    opacity: 1;
    color: var(--ink);
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 2px;
  }
  td.c-syn {
    min-width: 220px;
    line-height: 1.48;
  }
  td.c-syn .v {
    display: -webkit-box;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    overflow: hidden;
  }
  td.c-syn:focus .v,
  td.c-syn:focus-visible .v {
    display: block;
    -webkit-line-clamp: unset;
    line-clamp: unset;
    overflow: visible;
  }
  td.c-syn.editing {
    vertical-align: top;
  }
  .row:hover td {
    background: color-mix(in oklch, var(--bg-raise) 55%, transparent);
  }
  .row.is-open :where(td) {
    box-shadow:
      inset 0 1px 0 color-mix(in oklch, var(--akari) 55%, transparent),
      inset 0 -1px 0 color-mix(in oklch, var(--akari) 55%, transparent);
  }
  .row.is-open :where(td:first-child) {
    box-shadow:
      inset 1px 0 0 color-mix(in oklch, var(--akari) 55%, transparent),
      inset 0 1px 0 color-mix(in oklch, var(--akari) 55%, transparent),
      inset 0 -1px 0 color-mix(in oklch, var(--akari) 55%, transparent);
  }
  .row.is-open :where(td:last-child) {
    box-shadow:
      inset -1px 0 0 color-mix(in oklch, var(--akari) 55%, transparent),
      inset 0 1px 0 color-mix(in oklch, var(--akari) 55%, transparent),
      inset 0 -1px 0 color-mix(in oklch, var(--akari) 55%, transparent);
  }
  .row.is-open :where(td:first-child:last-child) {
    box-shadow: inset 0 0 0 1px color-mix(in oklch, var(--akari) 55%, transparent);
  }
  td.active:focus-visible {
    box-shadow: inset 0 0 0 var(--focus-ring-width) var(--focus-ring);
    background: color-mix(in oklch, var(--akari) 8%, transparent);
  }
  td.active.editing {
    box-shadow: none;
    background: transparent;
  }
  .tag {
    display: inline-flex;
    align-items: center;
    gap: 7px;
    color: var(--c);
    white-space: nowrap;
    font-size: 13px;
    letter-spacing: 0.02em;
  }
  .tag i {
    width: 8px;
    height: 8px;
    border-radius: 2px;
    background: var(--c);
  }
  .group td {
    padding: 24px 12px 9px calc(12px + var(--d, 0) * 16px);
    border-bottom: 1px solid var(--line);
    max-width: none;
  }
  .gtitle {
    font-family: var(--serif);
    font-size: 19px;
    letter-spacing: -0.005em;
    color: var(--ink);
    margin-right: 14px;
  }
  .gtot {
    font-size: 13px;
    color: var(--ink-3);
    font-variant-numeric: tabular-nums;
  }
  .emptyrow {
    font-family: var(--serif);
    font-style: italic;
    font-size: 17px;
    color: var(--ink-3);
  }
  @container outliner (max-width: 820px) {
    .outliner-in {
      padding-inline: 24px;
    }
    .sort {
      padding: 9px 6px 7px;
      gap: 4px;
    }
    td {
      padding: 9px 6px;
    }
    th[data-col='status'],
    th[data-col='label'],
    th[data-col='meta.pov'],
    th.num,
    td[data-col='status'],
    td[data-col='label'],
    td[data-col='meta.pov'],
    td.num {
      width: 1%;
      white-space: nowrap;
    }
    .tag {
      gap: 5px;
      font-size: 12.5px;
    }
    td.c-title {
      padding-left: calc(8px + var(--d, 0) * 12px);
      min-width: 124px;
      max-width: 168px;
      font-size: 15px;
    }
    td.c-syn {
      min-width: 185px;
      max-width: none;
    }
    .group td {
      padding: 20px 8px 8px calc(8px + var(--d, 0) * 12px);
    }
  }
  @media (max-width: 900px) {
    .outliner {
      --pad-top: var(--room-top);
      padding: var(--pad-top) 0 40px;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .colbtn,
    .sort,
    .arrow {
      transition: none;
    }
  }
</style>
