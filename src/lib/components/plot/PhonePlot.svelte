<script lang="ts">
  import { tick, untrack } from 'svelte';
  import { unfold } from '../../actions/motion';
  import { t } from '../../i18n';
  import type { BinderNode, PlotlineDef, PlotStructure } from '../../ipc';
  import { beatName, templateName, type BeatPlace } from '../../plot/beats';
  import type { Dye } from '../../plot/dyes';
  import { NO_PLOTLINE, rowsOf, type Column, type GridModel } from '../../plot/grid';
  import { spanLabel } from '../../plot/pacing';
  import { trashBinderWithUndo } from '../../app/trashUndo';
  import { binder } from '../../stores/binder.svelte';
  import { editorSession } from '../../stores/editorSession.svelte';
  import { listValue } from '../../stores/fields';
  import { plot } from '../../stores/plot.svelte';
  import { project } from '../../stores/project.svelte';
  import { settings } from '../../stores/settings.svelte';
  import { formatCount, formatNumber, stats } from '../../stores/stats.svelte';
  import { computeViewsFade } from '../../mobile/spineFormat';
  import { ui } from '../../stores/ui.svelte';
  import type { MenuItem } from '../binder/RowMenu.svelte';
  import { scenesText, totalText } from '../board/text';
  import Icon from '../ui/Icon.svelte';
  import Select from '../ui/Select.svelte';
  import type { SelectOption } from '../ui/select';
  import PlanSwitch from './PlanSwitch.svelte';
  import { columnLabel } from './grid/labels';
  import PhonePlotCard from './phone/PhonePlotCard.svelte';
  import PhonePlotSheets from './phone/PhonePlotSheets.svelte';
  import {
    buildPhoneCardMenu,
    buildPhoneCardView,
    chapterWordCount,
    onBackEvent,
    resolveCreateSceneRow,
    sanitizePhoneRename,
    sanitizePhoneSceneTitle,
    scenesForPhoneColumn,
  } from './phone/phonePlotHelpers';

  let {
    model,
    structure,
    places,
    plotlines,
    dyes,
    starts,
    selected,
    bare,
    titleId,
    structureOptions,
    emptyChapter,
    chapterOf,
    onstructure,
    oneditstructure,
    onplan,
    ontimeline,
    onarm,
    onplace,
    onselect,
    onopen,
    onclearbeat,
    onaddcolumn,
  }: {
    model: GridModel | null;
    structure: PlotStructure | null;
    places: BeatPlace[];
    plotlines: readonly PlotlineDef[];
    dyes: ReadonlyMap<string, Dye>;
    starts: ReadonlyMap<string, number>;
    selected: BinderNode | null;
    bare: boolean;
    titleId: string;
    structureOptions: SelectOption[];
    emptyChapter: string | null;
    chapterOf: (id: string) => string;
    onstructure: (value: string) => void;
    oneditstructure: () => void;
    onplan: () => void;
    ontimeline?: () => void;
    onarm: (beat: string) => void;
    onplace: (beat: string, scene: string) => void;
    onselect: (id: string | null) => void;
    onopen: (id: string) => void;
    onclearbeat: (id: string) => void;
    onaddcolumn: () => void;
  } = $props();

  const uid = $props.id();
  let scroller = $state<HTMLElement>();
  let controlsEl = $state<HTMLDivElement>();
  let chipsEl = $state<HTMLDivElement>();
  let ctrlFadeL = $state(false);
  let ctrlFadeR = $state(false);
  let chipFadeL = $state(false);
  let chipFadeR = $state(false);

  function syncControlsFade(): void {
    const el = controlsEl;
    if (!el) {
      ctrlFadeL = false;
      ctrlFadeR = false;
      return;
    }
    const f = computeViewsFade(el.scrollWidth, el.clientWidth, el.scrollLeft);
    ctrlFadeL = f.left;
    ctrlFadeR = f.right;
  }

  function syncChipsFade(): void {
    const el = chipsEl;
    if (!el) {
      chipFadeL = false;
      chipFadeR = false;
      return;
    }
    const f = computeViewsFade(el.scrollWidth, el.clientWidth, el.scrollLeft);
    chipFadeL = f.left;
    chipFadeR = f.right;
  }

  $effect(() => {
    const el = controlsEl;
    if (!el) return;
    syncControlsFade();
    const ro = typeof ResizeObserver !== 'undefined' ? new ResizeObserver(syncControlsFade) : null;
    ro?.observe(el);
    return () => ro?.disconnect();
  });

  $effect(() => {
    const el = chipsEl;
    if (!el) return;
    syncChipsFade();
    const ro = typeof ResizeObserver !== 'undefined' ? new ResizeObserver(syncChipsFade) : null;
    ro?.observe(el);
    return () => ro?.disconnect();
  });
  let sheetOpener: HTMLElement | null = null;
  let filterLine = $state<string | null>(null);
  let pacingOpen = $state(false);
  let menuId = $state<string | null>(null);
  let renamingId = $state<string | null>(null);
  let renameDraft = $state('');
  let submittingRename = $state(false);
  let addingIn = $state<string | null>(null);
  let sceneDraft = $state('');
  let submittingScene = $state(false);
  let addingPlotline = $state(false);
  let plotlineDraft = $state('');
  let submittingPlotline = $state(false);
  let highlightId = $state<string | null>(null);
  const sceneDrafts = new Map<string, string>();
  let draftSession = project.session;

  $effect(() => {
    const session = project.session;
    if (session !== draftSession) {
      draftSession = session;
      sceneDrafts.clear();
      addingIn = null;
      sceneDraft = '';
      addingPlotline = false;
      plotlineDraft = '';
      renamingId = null;
      renameDraft = '';
    }
  });

  const info = $derived(project.info);
  const tree = $derived(binder.tree);
  const statuses = $derived(info?.statuses ?? []);
  const known = $derived(new Set(plotlines.map((p) => p.id)));
  const scenes = $derived(model?.scenes.length ?? 0);
  const placedCount = $derived(places.filter((p) => p.actual !== null).length);
  const armedBeat = $derived(structure && plot.armed ? (structure.beats.find((b) => b.id === plot.armed) ?? null) : null);
  const hasLoosePlotline = $derived(
    !!model && plotlines.length > 0 && model.scenes.some((n) => rowsOf(n, known)[0] === NO_PLOTLINE),
  );

  $effect(() => {
    if (filterLine && filterLine !== NO_PLOTLINE && !known.has(filterLine)) {
      filterLine = null;
    }
  });

  $effect(() => {
    void ui.plotShowSeq;
    untrack(async () => {
      await tick();
      if (document.getElementById('contents')?.contains(document.activeElement)) return;
      const target =
        scroller?.querySelector<HTMLElement>('[data-testid="plot-phone-card-open"]') ??
        scroller?.querySelector<HTMLElement>('[data-testid="plot-synopses"]') ??
        scroller?.querySelector<HTMLElement>('button:not([disabled])');
      target?.focus({ preventScroll: true });
    });
  });

  $effect(() => {
    const want = plot.stubAt;
    if (!want || !model) return;
    const colKey = plot.columnKey(want.column);
    if (!model.columns.some((c) => c.key === colKey)) return;
    queueMicrotask(() => {
      if (plot.stubAt !== want) return;
      plot.stubAt = null;
      if (filterLine !== null && filterLine !== want.row) filterLine = null;
      startAddScene(colKey);
      void tick().then(() =>
        scroller?.querySelector<HTMLElement>('[data-testid="plot-phone-scene-input"]')?.scrollIntoView?.({ block: 'center' }),
      );
    });
  });

  function captureOpener(): void {
    const active = document.activeElement;
    if (active instanceof HTMLElement && scroller?.contains(active)) sheetOpener = active;
  }

  function restoreOpener(): void {
    const target = sheetOpener;
    sheetOpener = null;
    if (!target) return;
    void tick().then(() => {
      if (target.isConnected) target.focus({ preventScroll: true });
    });
  }

  function openPacingSheet(): void {
    captureOpener();
    onselect(null);
    pacingOpen = true;
  }

  function closePacingSheet(): void {
    pacingOpen = false;
    restoreOpener();
  }

  function openInspectorSheet(id: string): void {
    captureOpener();
    onselect(id);
  }

  function finishDismissInspector(openAfter?: string): void {
    onselect(null);
    if (openAfter) {
      sheetOpener = null;
      onopen(openAfter);
    } else {
      restoreOpener();
    }
  }

  const scenesForColumn = (col: Column) => scenesForPhoneColumn(model, col, filterLine, known);
  const chapterCount = (col: Column) => chapterWordCount(model, col, (c) => stats.pick(c));

  function onCardTap(node: BinderNode): void {
    if (armedBeat && structure) {
      onplace(armedBeat.id, node.id);
      return;
    }
    onopen(node.id);
  }

  function togglePlotline(id: string, line: string): void {
    void binder.setMeta(id, (node) => {
      const list = listValue(node.meta.plotlines);
      const next = list.includes(line) ? list.filter((x) => x !== line) : [...list, line];
      return { meta: { plotlines: next.length ? next : null } };
    });
  }

  function cardMenu(node: BinderNode): MenuItem[] {
    return buildPhoneCardMenu(node, {
      known,
      plotlines,
      structure,
      order: model?.order,
      onOpen: onopen,
      onInspect: openInspectorSheet,
      onRename: (id, title) => {
        renamingId = id;
        renameDraft = title;
      },
      onTogglePlotline: togglePlotline,
      onPlaceBeat: (beatId, sceneId, st) => void plot.placeBeat(beatId, sceneId, st),
      onClearBeat: (sceneId, st) => void plot.clearBeat(sceneId, st),
      onMoveOrder: (id, row, dir) => void plot.keyMove({ id, row }, dir),
      onTrash: (id) => void trashBinderWithUndo(id),
    });
  }

  async function commitRename(id: string, save: boolean): Promise<void> {
    if (renamingId !== id || submittingRename) return;
    if (!save) {
      renamingId = null;
      renameDraft = '';
      return;
    }
    const next = sanitizePhoneRename(renameDraft);
    if (!next) {
      renamingId = null;
      renameDraft = '';
      return;
    }
    submittingRename = true;
    try {
      const ok = await binder.rename(id, next);
      if (ok && renamingId === id) {
        renamingId = null;
        renameDraft = '';
      }
    } finally {
      submittingRename = false;
    }
  }

  function stashSceneDraft(): void {
    if (!addingIn) return;
    if (sceneDraft.trim()) sceneDrafts.set(addingIn, sceneDraft);
    else sceneDrafts.delete(addingIn);
  }

  function startAddScene(colKey: string): void {
    stashSceneDraft();
    addingPlotline = false;
    addingIn = colKey;
    sceneDraft = sceneDrafts.get(colKey) ?? '';
  }

  function dismissAddScene(discard: boolean): void {
    if (addingIn) {
      if (discard) sceneDrafts.delete(addingIn);
      else stashSceneDraft();
    }
    addingIn = null;
    sceneDraft = '';
  }

  async function commitScene(colKey: string): Promise<void> {
    if (submittingScene) return;
    const title = sanitizePhoneSceneTitle(sceneDraft);
    if (!title) return;
    submittingScene = true;
    try {
      const id = await plot.create(colKey, resolveCreateSceneRow(filterLine, plotlines), title);
      if (id && addingIn === colKey) {
        sceneDrafts.delete(colKey);
        addingIn = null;
        sceneDraft = '';
      }
    } finally {
      submittingScene = false;
    }
  }

  function dismissPlotline(discard: boolean): void {
    addingPlotline = false;
    if (discard) plotlineDraft = '';
  }

  async function commitPlotline(): Promise<void> {
    if (submittingPlotline) return;
    const name = plotlineDraft.trim();
    if (!name) return;
    submittingPlotline = true;
    try {
      const id = await plot.addPlotline(name);
      if (id) {
        addingPlotline = false;
        plotlineDraft = '';
        filterLine = id;
      }
    } finally {
      submittingPlotline = false;
    }
  }

  async function scrollToCard(id: string): Promise<void> {
    filterLine = null;
    highlightId = id;
    await tick();
    const card = scroller?.querySelector<HTMLElement>(`[data-testid="plot-phone-card"][data-id="${CSS.escape(id)}"]`);
    card?.scrollIntoView({ block: 'center' });
    card?.querySelector<HTMLElement>('[data-testid="plot-phone-card-open"]')?.focus({ preventScroll: true });
  }

  function focusStructure(): void {
    const el = scroller?.querySelector<HTMLElement>('[data-testid="plot-structure"]');
    el?.focus();
    el?.click();
  }
</script>

<div class="p-wrap" bind:this={scroller} data-testid="plot-phone" inert={pacingOpen || !!selected}>
  <header class="p-head">
    <div class="p-top">
      <div class="kicker room-kicker">
        <span>{t('view.plot')}</span>
        {#if tree}
          <span class="dot" aria-hidden="true"></span>
          <span class="stat" data-testid="plot-total">{totalText(scenes, tree.manuscript.counts)}</span>
        {/if}
      </div>
      <div class="p-rooms">
        <PlanSwitch room="grid" onswitch={onplan} {ontimeline} />
        <button
          type="button"
          class="p-help"
          data-testid="plot-guide-open"
          aria-label={t('plot.guide.open')}
          aria-expanded={plot.guide}
          onclick={() => (plot.guide = !plot.guide)}
        >?</button>
      </div>
    </div>

    <h1 class="p-title room-title" id={titleId}>{info?.title ?? ''}</h1>

    <div
      class="p-controls"
      class:fade-l={ctrlFadeL}
      class:fade-r={ctrlFadeR}
      bind:this={controlsEl}
      onscroll={syncControlsFade}
      role="toolbar"
      aria-label={t('plot.toolbar')}
      data-testid="plot-toolbar"
    >
      {#if !bare}
        <div class="p-struct">
          <span class="visually-hidden" id="{uid}-structure">{t('plot.structureLabel')}</span>
          <Select
            testid="plot-structure"
            labelledby="{uid}-structure"
            width="auto"
            class="p-struct-sel"
            value={structure?.template ?? 'none'}
            options={structureOptions}
            onchange={onstructure}
          />
          {#if structure?.template === 'custom'}
            <button type="button" class="p-pill" data-testid="plot-structure-edit" onclick={oneditstructure}>
              {t('plot.structureEdit')}
            </button>
          {/if}
        </div>
        <button
          type="button"
          class="p-pill"
          class:on={settings.plotSynopses}
          aria-pressed={settings.plotSynopses}
          data-testid="plot-synopses"
          onclick={() => settings.set('plotSynopses', !settings.plotSynopses)}
        >
          {t('plot.synopses')}
        </button>
        <button
          type="button"
          class="p-pill"
          class:on={pacingOpen}
          aria-expanded={pacingOpen}
          data-testid="plot-phone-pacing"
          onclick={openPacingSheet}
        >
          {#if structure}
            {t('plot.phone.pacingCount', { placed: formatNumber(placedCount), total: formatNumber(places.length) })}
          {:else}
            {t('plot.phone.pacing')}
          {/if}
        </button>
      {/if}
      <button
        type="button"
        class="p-pill"
        data-testid="plot-add-column"
        aria-label={t('plot.addColumnLabel')}
        onclick={onaddcolumn}
      >
        <Icon name="plus" size={12} /><span>{t('plot.addColumn')}</span>
      </button>
      <button
        type="button"
        class="p-pill"
        data-testid="plot-add-plotline"
        aria-label={t('plot.addPlotlineLabel')}
        aria-expanded={addingPlotline}
        onclick={() => {
          stashSceneDraft();
          addingIn = null;
          addingPlotline = !addingPlotline;
        }}
      >
        <Icon name="plus" size={12} /><span>{t('plot.addPlotline')}</span>
      </button>
    </div>

    {#if addingPlotline}
      <form
        class="p-inline"
        data-testid="plot-phone-new-plotline"
        transition:unfold={{ duration: 200 }}
        {@attach onBackEvent(() => dismissPlotline(false))}
        onsubmit={(e) => {
          e.preventDefault();
          void commitPlotline();
        }}
      >
        <input
          type="text"
          maxlength="80"
          aria-label={t('plot.plotlineName')}
          placeholder={t('plot.newPlotline')}
          bind:value={plotlineDraft}
          onkeydown={(e) => {
            if (e.key === 'Escape') {
              e.preventDefault();
              dismissPlotline(false);
            }
          }}
          {@attach (el: HTMLInputElement) => el.focus()}
        />
        <button type="submit" class="p-in-ok" disabled={submittingPlotline || !plotlineDraft.trim()}>{t('plot.phone.addAction')}</button>
        <button type="button" class="p-in-x" disabled={submittingPlotline} onclick={() => dismissPlotline(true)}>{t('plot.arm.cancel')}</button>
      </form>
    {/if}

    {#if plotlines.length > 0}
      <div
        class="p-chips"
        class:fade-l={chipFadeL}
        class:fade-r={chipFadeR}
        bind:this={chipsEl}
        onscroll={syncChipsFade}
        role="group"
        aria-label={t('plot.phone.filterLabel')}
        data-testid="plot-phone-chips"
      >
        <button
          type="button"
          class="p-chip"
          aria-pressed={filterLine === null}
          data-testid="plot-chip-all"
          onclick={() => (filterLine = null)}
        >
          <span class="u">{t('plot.phone.allPlotlines')}</span>
        </button>
        {#each plotlines as p (p.id)}
          <button
            type="button"
            class="p-chip c-{dyes.get(p.id) ?? 'nezumi'}"
            aria-pressed={filterLine === p.id}
            data-testid="plot-chip"
            data-plotline={p.id}
            onclick={() => (filterLine = filterLine === p.id ? null : p.id)}
          >
            <i class="p-dot" aria-hidden="true"></i>
            <span class="u">{p.name?.trim() || p.id}</span>
          </button>
        {/each}
        {#if hasLoosePlotline}
          <button
            type="button"
            class="p-chip c-nezumi"
            aria-pressed={filterLine === NO_PLOTLINE}
            data-testid="plot-chip"
            data-plotline={NO_PLOTLINE}
            onclick={() => (filterLine = filterLine === NO_PLOTLINE ? null : NO_PLOTLINE)}
          >
            <i class="p-dot loose" aria-hidden="true"></i>
            <span class="u">{t('plot.noPlotline')}</span>
          </button>
        {/if}
      </div>
    {/if}
  </header>

  {#if armedBeat && structure}
    <div class="p-arm" role="status" data-testid="plot-arm">
      <div class="p-arm-txt">
        <span class="p-arm-what">{t('plot.arm.placing')} <b>{beatName(armedBeat, structure.template)}</b> · <span class="pct">{t('plot.tip.expected', { span: spanLabel(armedBeat) })}</span></span>
        <span class="p-arm-sub">{t('plot.phone.armPick')}</span>
      </div>
      <button type="button" class="p-arm-cancel" data-testid="plot-arm-cancel" onclick={() => (plot.armed = null)}>
        {t('plot.arm.cancel')}
      </button>
    </div>
  {:else if structure && scenes > 0}
    <button
      type="button"
      class="p-pace"
      data-testid="plot-phone-pacing-bar"
      onclick={openPacingSheet}
    >
      <span class="p-pace-top">
        <span class="p-pace-name">{templateName(structure.template)}</span>
        <span class="p-pace-num">{formatNumber(placedCount)}/{formatNumber(places.length)}</span>
      </span>
      <span class="p-pace-dots" aria-hidden="true">
        {#each places as p (p.beat.id)}
          <i class:placed={p.actual !== null}></i>
        {/each}
      </span>
    </button>
  {/if}

  {#if !model || (!scenes && !model.columns.length)}
    <p class="p-empty" data-testid="plot-empty">
      {t('plot.emptyHint')}
      <button type="button" class="p-link" data-testid="plot-empty-plan" onclick={onplan}>{t('plan.emptyLink')}</button>
    </p>
  {:else}
    <div class="p-chapters" data-testid="plot-phone-chapters">
      {#each model.columns as col (col.key)}
        {@const list = scenesForColumn(col)}
        {@const label = columnLabel(col)}
        <section class="p-chap" class:planned={col.kind === 'placeholder'} data-testid="plot-phone-chapter" data-column={col.key}>
          <div class="p-chap-head">
            <div class="p-chap-meta">
              {#if col.kicker}
                <span class="p-chap-kick">{col.kicker}</span>
              {/if}
              <h2>{label}</h2>
              <span class="p-chap-stat">
                {#if col.kind === 'placeholder'}
                  {t('plot.planned')}
                {:else}
                  {scenesText(col.scenes.length)}{#if col.scenes.length > 0}{' · '}{formatCount(chapterCount(col), stats.unit)}{/if}
                {/if}
              </span>
            </div>
            <button
              type="button"
              class="p-chap-add"
              data-testid="plot-phone-add-scene"
              aria-label={t('plot.phone.addSceneLabel', { chapter: label })}
              onclick={() => startAddScene(col.key)}
            >
              <Icon name="plus" size={12} /><span>{t('plot.phone.addScene')}</span>
            </button>
          </div>

          {#if addingIn === col.key}
            <form
              class="p-inline"
              data-testid="plot-phone-scene-form"
              transition:unfold={{ duration: 200 }}
              {@attach onBackEvent(() => dismissAddScene(false))}
              onsubmit={(e) => {
                e.preventDefault();
                void commitScene(col.key);
              }}
            >
              <input
                type="text"
                maxlength="200"
                data-testid="plot-phone-scene-input"
                aria-label={t('plot.phone.addSceneLabel', { chapter: label })}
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
              <button type="submit" class="p-in-ok" data-testid="plot-phone-scene-submit" disabled={submittingScene || !sceneDraft.trim()}>
                {t('plot.phone.addAction')}
              </button>
              <button type="button" class="p-in-x" disabled={submittingScene} onclick={() => dismissAddScene(true)}>{t('plot.arm.cancel')}</button>
            </form>
          {/if}

          {#if list.length}
            <ul class="p-cards">
              {#each list as node (node.id)}
                {@const view = buildPhoneCardView(node, {
                  known,
                  plotlines,
                  dyes,
                  statuses,
                  structure,
                  unit: stats.unit,
                  pickCount: (c) => stats.pick(c),
                })}
                <PhonePlotCard
                  {node}
                  {view}
                  showSynopses={settings.plotSynopses}
                  armed={!!armedBeat}
                  isOpen={editorSession.activeId === node.id}
                  lit={highlightId === node.id}
                  renaming={renamingId === node.id}
                  {renameDraft}
                  menuOpen={menuId === node.id}
                  menuItems={menuId === node.id ? cardMenu(node) : null}
                  ontap={() => onCardTap(node)}
                  onmenuopen={(open) => (menuId = open ? node.id : null)}
                  onmenuclose={() => (menuId = null)}
                  onrenamedraft={(value) => (renameDraft = value)}
                  oncommitrename={(save) => void commitRename(node.id, save)}
                />
              {/each}
            </ul>
          {:else}
            <p class="p-chap-empty">
              {filterLine !== null ? t('plot.phone.filterEmpty') : t('plot.phone.chapterEmpty')}
            </p>
          {/if}
        </section>
      {/each}
    </div>
  {/if}
</div>

<PhonePlotSheets
  {model}
  {structure}
  {places}
  {plotlines}
  {dyes}
  {starts}
  {selected}
  armed={plot.armed}
  {emptyChapter}
  {pacingOpen}
  {chapterOf}
  onclosepacing={closePacingSheet}
  onjump={(id) => {
    pacingOpen = false;
    sheetOpener = null;
    void scrollToCard(id);
  }}
  onarm={(b) => {
    pacingOpen = false;
    sheetOpener = null;
    onarm(b);
  }}
  {onclearbeat}
  {onopen}
  onstructure={() => {
    pacingOpen = false;
    sheetOpener = null;
    focusStructure();
  }}
  ondismissinspector={finishDismissInspector}
/>

<style>
  .p-wrap {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    overflow-x: hidden;
    padding: var(--mobile-pad-top, 16px) var(--mobile-pad-x, 16px) 28px;
    box-sizing: border-box;
    scrollbar-width: thin;
    scrollbar-color: var(--line) transparent;
  }
  .p-head {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding-bottom: 10px;
    border-bottom: 1px solid var(--line-soft);
  }
  .p-top {
    display: flex;
    align-items: center;
    justify-content: flex-start;
    flex-wrap: wrap;
    gap: 6px 16px;
    min-width: 0;
  }
  .kicker {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .dot {
    width: 3px;
    height: 3px;
    border-radius: 50%;
    background: var(--ink-3);
    flex: none;
  }
  .stat {
    font-family: var(--serif);
    font-style: italic;
    text-transform: none;
    letter-spacing: 0.01em;
    font-size: 13px;
    color: var(--ink-2);
    font-variant-numeric: tabular-nums;
  }
  .p-rooms {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
    max-width: 100%;
    flex: 0 1 auto;
  }
  .p-help {
    position: relative;
    width: 44px;
    height: 44px;
    min-width: 44px;
    min-height: 44px;
    display: inline-grid;
    place-items: center;
    font-family: var(--serif);
    font-style: italic;
    font-size: 14px;
    color: var(--ink-3);
  }
  .p-help::before {
    content: '';
    position: absolute;
    width: 28px;
    height: 28px;
    border-radius: 50%;
    border: 1px solid var(--line);
    pointer-events: none;
  }
  .p-title {
    margin: 0;
    font-size: 26px;
    line-height: 1.18;
    overflow-wrap: anywhere;
  }
  .p-controls {
    display: flex;
    flex-wrap: nowrap;
    align-items: center;
    gap: 6px;
    margin: 0 -16px;
    padding: 0 16px;
    min-width: 0;
    overflow-x: auto;
    scrollbar-width: none;
  }
  .p-controls::-webkit-scrollbar {
    display: none;
  }
  .p-controls > * {
    flex: none;
  }
  .p-controls.fade-r,
  .p-chips.fade-r {
    mask-image: linear-gradient(90deg, var(--ink) calc(100% - 24px), transparent);
    -webkit-mask-image: linear-gradient(90deg, var(--ink) calc(100% - 24px), transparent);
  }
  .p-controls.fade-l,
  .p-chips.fade-l {
    mask-image: linear-gradient(90deg, transparent, var(--ink) 24px);
    -webkit-mask-image: linear-gradient(90deg, transparent, var(--ink) 24px);
  }
  .p-controls.fade-l.fade-r,
  .p-chips.fade-l.fade-r {
    mask-image: linear-gradient(90deg, transparent, var(--ink) 24px, var(--ink) calc(100% - 24px), transparent);
    -webkit-mask-image: linear-gradient(90deg, transparent, var(--ink) 24px, var(--ink) calc(100% - 24px), transparent);
  }
  .p-struct {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    max-width: 100%;
    min-width: 0;
  }
  .p-struct :global(.p-struct-sel) {
    min-height: 44px;
    padding: 0 10px;
    border: 1px solid var(--line);
    border-radius: var(--radius-lg);
    background: var(--bg-raise);
    font-size: 13px;
    color: var(--ink);
    max-width: 100%;
  }
  .p-pill {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 5px;
    min-width: 44px;
    min-height: 44px;
    padding: 0 11px;
    border: 1px solid var(--line);
    border-radius: var(--radius-lg);
    background: var(--bg-raise);
    font-size: 13px;
    color: var(--ink-2);
    white-space: nowrap;
  }
  .p-pill.on {
    border-color: color-mix(in oklch, var(--akari) 65%, var(--line));
    background: color-mix(in oklch, var(--akari) 10%, var(--bg-raise));
    color: var(--ink);
  }
  .p-chips {
    display: flex;
    gap: 4px 12px;
    margin: 0 -16px -4px;
    padding: 0 16px;
    overflow-x: auto;
    scrollbar-width: none;
  }
  .p-chips::-webkit-scrollbar {
    display: none;
  }
  .p-chip {
    flex: none;
    display: inline-flex;
    align-items: center;
    gap: 6px;
    min-width: 44px;
    min-height: 44px;
    padding: 0 2px;
    font-size: 13.5px;
    color: var(--ink-3);
    white-space: nowrap;
  }
  .p-chip .u {
    border-bottom: 1.5px solid transparent;
    padding-bottom: 2px;
  }
  .p-chip[aria-pressed='true'] {
    color: var(--ink);
  }
  .p-chip[aria-pressed='true'] .u {
    border-bottom-color: var(--akari);
  }
  .p-dot {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--c, var(--nezumi));
    flex: none;
  }
  .p-dot.loose {
    background: transparent;
    box-shadow: inset 0 0 0 1.2px var(--nezumi);
  }
  .p-inline {
    display: flex;
    align-items: center;
    gap: 6px;
    margin-top: 4px;
    min-width: 0;
  }
  .p-inline input {
    flex: 1;
    min-width: 0;
    min-height: 44px;
    padding: 0 10px;
    border: 1px solid color-mix(in oklch, var(--akari) 55%, var(--line));
    border-radius: var(--radius-lg);
    background: var(--bg);
    color: var(--ink);
    font-size: 14px;
  }
  .p-in-ok,
  .p-in-x {
    flex: none;
    min-width: 44px;
    min-height: 44px;
    padding: 0 12px;
    border-radius: var(--radius-lg);
    font-size: 13px;
  }
  .p-in-ok {
    background: color-mix(in oklch, var(--akari) 16%, var(--bg-raise));
    border: 1px solid color-mix(in oklch, var(--akari) 55%, var(--line));
    color: var(--ink);
  }
  .p-in-ok:disabled {
    opacity: 0.45;
  }
  .p-in-x {
    color: var(--ink-3);
  }
  .p-arm {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    margin-top: 12px;
    padding: 8px 10px 8px 12px;
    background: color-mix(in oklch, var(--akari) 9%, var(--bg-drawer));
    border: 1px solid color-mix(in oklch, var(--akari) 55%, var(--line));
    border-radius: var(--radius-card);
  }
  .p-arm-txt {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
    font-size: 13px;
    color: var(--ink-2);
  }
  .p-arm-what b {
    font-family: var(--serif);
    font-weight: 400;
    font-size: 14px;
    color: var(--ink);
  }
  .p-arm-what .pct {
    color: var(--akari);
    font-variant-numeric: tabular-nums;
  }
  .p-arm-sub {
    font-family: var(--serif);
    font-style: italic;
    font-size: 12.5px;
    color: var(--ink-3);
  }
  .p-arm-cancel {
    flex: none;
    min-width: 44px;
    min-height: 44px;
    padding: 0 10px;
    color: var(--ink-2);
    font-size: 13px;
  }
  .p-pace {
    width: 100%;
    min-height: 44px;
    margin-top: 12px;
    padding: 8px 12px;
    display: flex;
    flex-direction: column;
    gap: 6px;
    text-align: left;
    background: var(--bg-drawer);
    border: 1px solid var(--line-soft);
    border-radius: var(--radius-lg);
  }
  .p-pace-top {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 8px;
    font-size: 12px;
    color: var(--ink-2);
  }
  .p-pace-name {
    font-family: var(--serif);
    font-size: 14px;
    color: var(--ink);
  }
  .p-pace-num {
    font-variant-numeric: tabular-nums;
    color: var(--ink-3);
  }
  .p-pace-dots {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
  }
  .p-pace-dots i {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    border: 1px solid var(--ink-3);
    opacity: 0.65;
  }
  .p-pace-dots i.placed {
    border-color: var(--akari);
    background: var(--akari);
    opacity: 1;
    border-radius: 1px;
    transform: rotate(45deg);
  }
  .p-empty {
    margin: 24px 0;
    font-family: var(--serif);
    font-style: italic;
    font-size: 15px;
    line-height: 1.5;
    color: var(--ink-2);
  }
  .p-link {
    display: inline-flex;
    align-items: center;
    min-height: 44px;
    padding: 0 4px;
    color: var(--akari);
    text-decoration: underline;
    text-underline-offset: 3px;
  }
  .p-chapters {
    display: flex;
    flex-direction: column;
    gap: 20px;
    margin-top: 14px;
  }
  .p-chap {
    display: flex;
    flex-direction: column;
    gap: 8px;
    min-width: 0;
  }
  .p-chap-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    padding-bottom: 6px;
    border-bottom: 1px solid var(--line-soft);
    min-width: 0;
  }
  .p-chap-meta {
    display: flex;
    flex-direction: column;
    gap: 1px;
    min-width: 0;
  }
  .p-chap-kick {
    font-size: 11px;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: var(--ink-3);
  }
  .p-chap-head h2 {
    margin: 0;
    font-family: var(--serif);
    font-weight: 400;
    font-size: 18px;
    line-height: 1.25;
    color: var(--ink);
    overflow-wrap: anywhere;
  }
  .p-chap.planned .p-chap-head h2 {
    font-style: italic;
    color: var(--ink-2);
  }
  .p-chap-stat {
    font-size: 12px;
    color: var(--ink-3);
    font-variant-numeric: tabular-nums;
  }
  .p-chap-add {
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
  .p-chap-empty {
    margin: 4px 0 0;
    font-family: var(--serif);
    font-style: italic;
    font-size: 13.5px;
    color: var(--ink-3);
  }
  .p-cards {
    list-style: none;
    margin: 0;
    padding: 6px 0 0;
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
</style>
