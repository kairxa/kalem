<script lang="ts">
  import { t } from '../../i18n';
  import { computeViewsFade } from '../../mobile/spineFormat';
  import { unfold } from '../../actions/motion';
  import type { BinderNode, FieldDef } from '../../ipc';
  import { binder } from '../../stores/binder.svelte';
  import { editorSession } from '../../stores/editorSession.svelte';
  import type { OutlineRow, Sort } from '../../stores/outliner';
  import { project } from '../../stores/project.svelte';
  import { formatCount, stats } from '../../stores/stats.svelte';
  import { findTag, tagName } from '../../stores/tags';
  import { totalText } from '../board/text';
  import Icon from '../ui/Icon.svelte';
  import CellEditor from './CellEditor.svelte';

  let {
    rows,
    visible,
    sort,
    colName,
    cellText,
    fieldOf,
    editable,
    onopen,
    onsort,
    onclearsort,
  }: {
    rows: readonly OutlineRow[];
    visible: readonly string[];
    sort: Sort | null;
    colName: (col: string) => string;
    cellText: (node: BinderNode, col: string) => string;
    fieldOf: (col: string) => FieldDef | null;
    editable: (col: string) => boolean;
    onopen: (id: string) => void;
    onsort: (col: string) => void;
    onclearsort: () => void;
  } = $props();

  const uid = $props.id();
  let expandedIds = $state.raw<ReadonlySet<string>>(new Set());
  let editing = $state<{ row: string; col: string } | null>(null);
  let addingIn = $state<string | null>(null);
  let sceneDraft = $state('');
  let submittingScene = $state(false);
  const sceneDrafts = new Map<string, string>();
  let draftSession = project.session;

  $effect(() => {
    const session = project.session;
    if (session !== draftSession) {
      draftSession = session;
      sceneDrafts.clear();
      addingIn = null;
      sceneDraft = '';
      editing = null;
    }
  });

  const statuses = $derived(project.info?.statuses ?? []);
  const labels = $derived(project.info?.labels ?? []);
  const drawerCols = $derived(visible.filter((c) => c !== 'words'));

  function flushActiveEditor(): Promise<boolean> {
    const openEditor = document.querySelector<HTMLElement>('[data-testid="outliner-editor"]');
    if (!openEditor) return Promise.resolve(true);
    return new Promise((resolve) => {
      openEditor.dispatchEvent(new CustomEvent('kalem-commit', { detail: { done: resolve } }));
    });
  }

  async function toggleExpand(id: string): Promise<void> {
    if (expandedIds.has(id)) {
      if (editing?.row === id) {
        const ok = await flushActiveEditor();
        if (!ok) return;
      }
      const next = new Set(expandedIds);
      next.delete(id);
      if (editing?.row === id) editing = null;
      expandedIds = next;
    } else {
      const next = new Set(expandedIds);
      next.add(id);
      expandedIds = next;
    }
  }

  function startEdit(row: string, col: string): void {
    if (!editable(col)) return;
    editing = { row, col };
  }

  function stopEdit(): void {
    editing = null;
  }

  function stashSceneDraft(): void {
    if (!addingIn) return;
    if (sceneDraft.trim()) sceneDrafts.set(addingIn, sceneDraft);
    else sceneDrafts.delete(addingIn);
  }

  function startAddScene(folderId: string): void {
    stashSceneDraft();
    addingIn = folderId;
    sceneDraft = sceneDrafts.get(folderId) ?? '';
  }

  function dismissAddScene(discard: boolean): void {
    if (addingIn) {
      if (discard) sceneDrafts.delete(addingIn);
      else stashSceneDraft();
    }
    addingIn = null;
    sceneDraft = '';
  }

  async function commitScene(folderId: string): Promise<void> {
    if (submittingScene) return;
    const title = sceneDraft.replace(/[\r\n]+/g, ' ').trim().slice(0, 200);
    if (!title) return;
    submittingScene = true;
    try {
      const id = await binder.createWithMeta(folderId, 'doc', title, null);
      if (id && addingIn === folderId) {
        sceneDrafts.delete(folderId);
        addingIn = null;
        sceneDraft = '';
      }
    } finally {
      submittingScene = false;
    }
  }

  function onSceneFormBack(el: HTMLFormElement) {
    const onBack = () => dismissAddScene(false);
    el.addEventListener('kalem-back', onBack);
    return () => el.removeEventListener('kalem-back', onBack);
  }

  let sortEl = $state<HTMLDivElement>();
  let sortFadeL = $state(false);
  let sortFadeR = $state(false);

  function syncSortFade(): void {
    const el = sortEl;
    if (!el) {
      sortFadeL = false;
      sortFadeR = false;
      return;
    }
    const f = computeViewsFade(el.scrollWidth, el.clientWidth, el.scrollLeft);
    sortFadeL = f.left;
    sortFadeR = f.right;
  }

  $effect(() => {
    const el = sortEl;
    if (!el) return;
    syncSortFade();
    const ro = typeof ResizeObserver !== 'undefined' ? new ResizeObserver(syncSortFade) : null;
    ro?.observe(el);
    return () => ro?.disconnect();
  });
</script>

<div
  class="mo-sort"
  class:fade-l={sortFadeL}
  class:fade-r={sortFadeR}
  bind:this={sortEl}
  onscroll={syncSortFade}
  role="group"
  aria-label={t('outliner.mobile.sortLabel')}
  data-testid="outliner-mobile-sort"
>
  <button
    type="button"
    class="mo-schip"
    aria-pressed={!sort}
    data-testid="outliner-sort-default"
    onclick={onclearsort}
  >
    <span class="u">{t('outliner.mobile.sortOrder')}</span>
  </button>
  {#each visible as col (col)}
    {@const activeDir = sort?.col === col ? sort.dir : null}
    <button
      type="button"
      class="mo-schip"
      aria-pressed={!!activeDir}
      data-testid="outliner-sort"
      data-col={col}
      onclick={() => onsort(col)}
    >
      <span class="u">{colName(col)}</span>
      {#if activeDir}
        <span class="mo-dir" class:desc={activeDir === 'descending'} aria-hidden="true">
          <Icon name="chev" size={9} />
        </span>
      {/if}
    </button>
  {/each}
</div>

<div class="mo-list" data-testid="outliner-mobile-list">
  {#each rows as r (r.kind + r.node.id)}
    {#if r.kind === 'group'}
      <div class="mo-group" style:--d={Math.min(r.depth, 2)} data-testid="outliner-group" data-folder-id={r.node.id}>
        <div class="mo-ginfo">
          <h2 class="mo-gtitle">{r.node.title}</h2>
          <span class="mo-gtot">{totalText(r.scenes, r.counts)}</span>
        </div>
        <button
          type="button"
          class="mo-gadd"
          data-testid="outliner-mobile-add-scene"
          aria-label={t('outliner.mobile.addSceneLabel', { chapter: r.node.title })}
          onclick={() => startAddScene(r.node.id)}
        >
          <Icon name="plus" size={12} /><span>{t('outliner.mobile.addScene')}</span>
        </button>
      </div>

      {#if addingIn === r.node.id}
        <form
          class="mo-inline"
          data-testid="outliner-mobile-scene-form"
          transition:unfold={{ duration: 200 }}
          {@attach onSceneFormBack}
          onsubmit={(e) => {
            e.preventDefault();
            void commitScene(r.node.id);
          }}
        >
          <input
            type="text"
            maxlength="200"
            data-testid="outliner-mobile-scene-input"
            aria-label={t('outliner.mobile.addSceneLabel', { chapter: r.node.title })}
            placeholder={t('plot.cellHint')}
            bind:value={sceneDraft}
            onkeydown={(e) => {
              if (e.key === 'Escape') {
                e.preventDefault();
                dismissAddScene(false);
              }
            }}
            {@attach (el: HTMLInputElement) => el.focus()}
          />
          <button type="submit" class="mo-in-ok" data-testid="outliner-mobile-scene-submit" disabled={submittingScene || !sceneDraft.trim()}>
            {t('plot.phone.addAction')}
          </button>
          <button type="button" class="mo-in-x" disabled={submittingScene} onclick={() => dismissAddScene(true)}>{t('smart.cancel')}</button>
        </form>
      {/if}
    {:else}
      {@const node = r.node}
      {@const statusDef = findTag(statuses, node.status)}
      {@const labelDef = findTag(labels, node.label)}
      {@const expanded = expandedIds.has(node.id)}
      {@const synopsis = node.synopsis?.trim() ?? ''}
      {@const isOpen = editorSession.activeId === node.id}
      <article
        class="mo-card"
        class:is-open={isOpen}
        class:expanded
        data-testid="outliner-row"
        data-node-id={node.id}
      >
        {#if isOpen}
          <span class="mo-open-tag" data-testid="outliner-open-tag">{t('board.openTag')}</span>
        {/if}
        <div class="mo-top">
          <button
            type="button"
            class="mo-open"
            data-testid="outliner-mobile-open"
            onclick={() => onopen(node.id)}
          >
            <span class="mo-title" data-testid="outliner-row-title">{node.title}</span>
            <span class="mo-meta">
              {#if statusDef}
                <span class="mo-tag c-{statusDef.color}" data-testid="outliner-row-status">
                  <i aria-hidden="true"></i><span>{tagName(statusDef, 'status')}</span>
                </span>
              {/if}
              {#if labelDef}
                <span class="mo-tag sq c-{labelDef.color}" data-testid="outliner-row-label">
                  <i aria-hidden="true"></i><span>{tagName(labelDef, 'label')}</span>
                </span>
              {/if}
              <span class="mo-words" data-testid="outliner-row-words">{formatCount(stats.pick(node.counts), stats.unit)}</span>
            </span>
            {#if !expanded && visible.includes('synopsis') && synopsis}
              <span class="mo-syn-preview">{synopsis}</span>
            {/if}
          </button>
          <button
            type="button"
            class="mo-exp"
            data-testid="outliner-row-expand"
            aria-expanded={expanded}
            aria-label={t('outliner.mobile.details', { title: node.title })}
            onclick={() => toggleExpand(node.id)}
          >
            <span class="mo-chev" class:open={expanded} aria-hidden="true">
              <Icon name="chev" size={12} />
            </span>
          </button>
        </div>

        {#if expanded}
          <div class="mo-drawer" data-testid="outliner-row-drawer" transition:unfold={{ duration: 200 }}>
            {#each drawerCols as col (col)}
              {@const isEditing = editing?.row === node.id && editing.col === col && editable(col)}
              {@const value = cellText(node, col)}
              {@const lblId = `${uid}-lbl-${node.id}-${col}`}
              {@const btnId = `${uid}-btn-${node.id}-${col}`}
              <div class="mo-field" data-testid="outliner-drawer-field" data-col={col}>
                <span class="mo-flbl" id={lblId}>{colName(col)}</span>
                <div class="mo-fval">
                  {#if isEditing}
                    <CellEditor
                      {node}
                      {col}
                      def={fieldOf(col)}
                      label={colName(col)}
                      onclose={stopEdit}
                    />
                  {:else}
                    <button
                      type="button"
                      id={btnId}
                      class="mo-fbtn"
                      class:empty={col !== 'status' && col !== 'label' && !value}
                      data-testid="outliner-drawer-edit"
                      data-col={col}
                      aria-labelledby="{lblId} {btnId}"
                      onclick={() => startEdit(node.id, col)}
                    >
                      {#if col === 'status'}
                        {#if statusDef}
                          <span class="mo-tag c-{statusDef.color}"><i aria-hidden="true"></i>{tagName(statusDef, 'status')}</span>
                        {:else}
                          <span class="mo-empty-val">{t('outliner.mobile.noValue')}</span>
                        {/if}
                      {:else if col === 'label'}
                        {#if labelDef}
                          <span class="mo-tag sq c-{labelDef.color}"><i aria-hidden="true"></i>{tagName(labelDef, 'label')}</span>
                        {:else}
                          <span class="mo-empty-val">{t('outliner.mobile.noValue')}</span>
                        {/if}
                      {:else if value}
                        <span class="mo-v" class:syn={col === 'synopsis'}>{value}</span>
                      {:else}
                        <span class="mo-empty-val">{t('outliner.mobile.noValue')}</span>
                      {/if}
                    </button>
                  {/if}
                </div>
              </div>
            {/each}
          </div>
        {/if}
      </article>
    {/if}
  {:else}
    <p class="mo-empty">{t('outliner.empty')}</p>
  {/each}
</div>

<style>
  .mo-sort {
    display: flex;
    align-items: center;
    gap: 4px 12px;
    margin: -6px -16px 10px;
    padding: 0 16px;
    overflow-x: auto;
    scrollbar-width: none;
    border-bottom: 1px solid var(--line-soft);
  }
  .mo-sort::-webkit-scrollbar {
    display: none;
  }
  .mo-sort.fade-r {
    mask-image: linear-gradient(90deg, var(--ink) calc(100% - 24px), transparent);
    -webkit-mask-image: linear-gradient(90deg, var(--ink) calc(100% - 24px), transparent);
  }
  .mo-sort.fade-l {
    mask-image: linear-gradient(90deg, transparent, var(--ink) 24px);
    -webkit-mask-image: linear-gradient(90deg, transparent, var(--ink) 24px);
  }
  .mo-sort.fade-l.fade-r {
    mask-image: linear-gradient(90deg, transparent, var(--ink) 24px, var(--ink) calc(100% - 24px), transparent);
    -webkit-mask-image: linear-gradient(90deg, transparent, var(--ink) 24px, var(--ink) calc(100% - 24px), transparent);
  }
  .mo-schip {
    flex: none;
    display: inline-flex;
    align-items: center;
    gap: 4px;
    min-width: 44px;
    min-height: 44px;
    padding: 0 2px;
    font-size: 13px;
    color: var(--ink-3);
    white-space: nowrap;
  }
  .mo-schip .u {
    border-bottom: 1.5px solid transparent;
    padding-bottom: 2px;
  }
  .mo-schip[aria-pressed='true'] {
    color: var(--ink);
  }
  .mo-schip[aria-pressed='true'] .u {
    border-bottom-color: var(--akari);
  }
  .mo-dir {
    display: inline-grid;
    transform: rotate(-90deg);
  }
  .mo-dir.desc {
    transform: rotate(90deg);
  }
  .mo-list {
    display: flex;
    flex-direction: column;
    gap: 12px;
    padding-top: 6px;
  }
  .mo-group {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    margin-top: 14px;
    padding: 6px 0 6px calc(var(--d, 0) * 10px);
    border-bottom: 1px solid var(--line);
    min-width: 0;
  }
  .mo-group:first-child {
    margin-top: 2px;
  }
  .mo-ginfo {
    display: flex;
    flex-direction: column;
    gap: 1px;
    min-width: 0;
  }
  .mo-gtitle {
    margin: 0;
    font-family: var(--serif);
    font-weight: 400;
    font-size: 18px;
    line-height: 1.25;
    color: var(--ink);
    overflow-wrap: anywhere;
  }
  .mo-gtot {
    font-size: 12px;
    color: var(--ink-3);
    font-variant-numeric: tabular-nums;
  }
  .mo-gadd {
    flex: none;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 4px;
    min-width: 44px;
    min-height: 44px;
    padding: 0 10px;
    border-radius: var(--radius-lg);
    font-size: 13px;
    color: var(--ink-2);
  }
  .mo-inline {
    display: flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
  }
  .mo-inline input {
    flex: 1;
    min-width: 0;
    min-height: 44px;
    padding: 0 10px;
    border: 1px solid color-mix(in oklch, var(--akari) 55%, var(--line));
    border-radius: 8px;
    background: var(--bg);
    color: var(--ink);
    font-size: 14px;
  }
  .mo-in-ok,
  .mo-in-x {
    flex: none;
    min-width: 44px;
    min-height: 44px;
    padding: 0 12px;
    border-radius: var(--radius-lg);
    font-size: 13px;
  }
  .mo-in-ok {
    background: color-mix(in oklch, var(--akari) 16%, var(--bg-raise));
    border: 1px solid color-mix(in oklch, var(--akari) 55%, var(--line));
    color: var(--ink);
  }
  .mo-in-ok:disabled {
    opacity: 0.45;
  }
  .mo-in-x {
    color: var(--ink-3);
  }
  .mo-card {
    position: relative;
    background: var(--bg-raise);
    border: 1px solid var(--line-soft);
    border-radius: 3px;
    min-width: 0;
    box-shadow:
      inset 0 1px 0 color-mix(in oklch, white 3.5%, transparent),
      0 1px 1px color-mix(in oklch, var(--shadow) 35%, transparent),
      0 10px 22px -16px color-mix(in oklch, var(--shadow) 80%, transparent);
    transition:
      border-color 0.2s var(--ease),
      background-color 0.2s var(--ease),
      transform 0.14s var(--ease);
  }
  .mo-card.is-open {
    border-color: color-mix(in oklch, var(--akari) 55%, transparent);
  }
  .mo-open:active {
    background: color-mix(in oklch, var(--bg-hover) 55%, transparent);
  }
  :global(html[data-theme-id='utsuwa-light']) .mo-card {
    background: color-mix(in oklch, var(--bg) 68%, white);
    border-color: var(--line);
    box-shadow:
      inset 0 1px 0 color-mix(in oklch, white 65%, transparent),
      0 1px 2px color-mix(in oklch, var(--shadow) 22%, transparent),
      0 10px 22px -18px color-mix(in oklch, var(--shadow) 42%, transparent);
  }
  :global(html[data-theme-id='utsuwa-light']) .mo-card.is-open {
    border-color: color-mix(in oklch, var(--akari) 65%, transparent);
  }
  .mo-open-tag {
    position: absolute;
    top: -10px;
    left: 12px;
    font-size: 11px;
    color: var(--akari);
    background: var(--bg);
    padding: 0 6px;
    letter-spacing: 0.06em;
    text-transform: uppercase;
    line-height: 18px;
    pointer-events: none;
  }
  .mo-top {
    display: flex;
    align-items: stretch;
    min-width: 0;
  }
  .mo-open {
    flex: 1;
    min-width: 0;
    min-height: 44px;
    padding: 10px 6px 10px 12px;
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 4px;
    text-align: left;
  }
  .mo-title {
    font-family: var(--serif);
    font-size: 16px;
    line-height: 1.28;
    color: var(--ink);
    overflow-wrap: anywhere;
  }
  .mo-meta {
    width: 100%;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 4px 10px;
    font-size: 12px;
    color: var(--ink-3);
    font-variant-numeric: tabular-nums;
  }
  .mo-tag {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    color: var(--c);
    white-space: nowrap;
  }
  .mo-tag i {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: var(--c);
    flex: none;
  }
  .mo-tag.sq i {
    border-radius: 2px;
  }
  .mo-words {
    margin-left: auto;
    white-space: nowrap;
  }
  .mo-syn-preview {
    width: 100%;
    font-family: var(--serif);
    font-style: italic;
    font-size: 13px;
    line-height: 1.4;
    color: var(--ink-2);
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }
  .mo-exp {
    flex: none;
    width: 44px;
    min-width: 44px;
    min-height: 44px;
    display: grid;
    place-items: center;
    color: var(--ink-3);
  }
  .mo-chev {
    display: grid;
    transition: transform 0.16s var(--ease);
  }
  .mo-chev.open {
    transform: rotate(90deg);
  }
  .mo-drawer {
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: 4px 12px 10px;
    border-top: 1px solid var(--line-soft);
  }
  .mo-field {
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: 4px 0;
    min-width: 0;
  }
  .mo-field + .mo-field {
    border-top: 1px solid color-mix(in oklab, var(--line-soft) 65%, transparent);
  }
  .mo-flbl {
    font-size: 10.5px;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: var(--ink-3);
  }
  .mo-fval {
    min-width: 0;
  }
  .mo-fbtn {
    width: 100%;
    min-height: 44px;
    padding: 6px 2px;
    display: flex;
    align-items: center;
    text-align: left;
    font-size: 14px;
    color: var(--ink);
  }
  .mo-v {
    overflow-wrap: anywhere;
    line-height: 1.45;
  }
  .mo-v.syn {
    font-family: var(--serif);
    font-style: italic;
    color: var(--ink-2);
  }
  .mo-empty-val {
    font-family: var(--serif);
    font-style: italic;
    font-size: 13.5px;
    color: var(--ink-3);
  }
  .mo-empty {
    margin: 24px 0;
    font-family: var(--serif);
    font-style: italic;
    font-size: 16px;
    color: var(--ink-3);
  }
  @media (prefers-reduced-motion: reduce) {
    .mo-card,
    .mo-chev {
      transition: none;
    }
  }
</style>
