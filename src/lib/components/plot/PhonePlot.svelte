<script lang="ts">
  import { tick, untrack } from 'svelte';
  import { longPress } from '../../actions/longPress';
  import { unfold } from '../../actions/motion';
  import { t } from '../../i18n';
  import type { BinderNode, PlotlineDef, PlotStructure } from '../../ipc';
  import { beatName, beatOf, fieldValueLabel, templateName, type BeatPlace } from '../../plot/beats';
  import type { Dye } from '../../plot/dyes';
  import { NO_PLOTLINE, rowsOf, type Column, type GridModel } from '../../plot/grid';
  import { spanLabel } from '../../plot/pacing';
  import { binder } from '../../stores/binder.svelte';
  import { editorSession } from '../../stores/editorSession.svelte';
  import { displayValue, listValue } from '../../stores/fields';
  import { plot } from '../../stores/plot.svelte';
  import { project } from '../../stores/project.svelte';
  import { settings } from '../../stores/settings.svelte';
  import { formatCount, formatNumber, stats } from '../../stores/stats.svelte';
  import { findTag, sameTag, tagName } from '../../stores/tags';
  import { ui } from '../../stores/ui.svelte';
  import RowMenu, { type MenuItem } from '../binder/RowMenu.svelte';
  import { scenesText, totalText } from '../board/text';
  import Icon from '../ui/Icon.svelte';
  import Select from '../ui/Select.svelte';
  import type { SelectOption } from '../ui/select';
  import { sheetKeys, viewModal } from '../ui/sheet';
  import PlanSwitch from './PlanSwitch.svelte';
  import { columnLabel, sceneWhen } from './grid/labels';
  import Inspector from './margin/Inspector.svelte';
  import Margin from './margin/Margin.svelte';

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
    onarm: (beat: string) => void;
    onplace: (beat: string, scene: string) => void;
    onselect: (id: string | null) => void;
    onopen: (id: string) => void;
    onclearbeat: (id: string) => void;
    onaddcolumn: () => void;
  } = $props();

  const uid = $props.id();
  let scroller = $state<HTMLElement>();
  let pacingSheet = $state<HTMLElement | null>(null);
  let inspectorSheet = $state<HTMLElement | null>(null);
  let inspectorRef = $state<{ flush: () => Promise<boolean> }>();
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

  let dismissingInspector = false;

  async function dismissInspector(openAfter?: string): Promise<void> {
    if (dismissingInspector) return;
    dismissingInspector = true;
    try {
      const ok = inspectorRef ? await inspectorRef.flush() : true;
      if (!ok) return;
      onselect(null);
      if (openAfter) {
        sheetOpener = null;
        onopen(openAfter);
      } else {
        restoreOpener();
      }
    } finally {
      dismissingInspector = false;
    }
  }

  $effect(() => {
    if (pacingOpen && pacingSheet) {
      pacingSheet.querySelector<HTMLElement>('[data-testid="plot-phone-sheet-close"]')?.focus({ preventScroll: true });
    }
  });

  $effect(() => {
    if (selected && inspectorSheet) {
      inspectorSheet.querySelector<HTMLElement>('[data-testid="plot-inspector-close"]')?.focus({ preventScroll: true });
    }
  });

  function scenesForColumn(col: Column): BinderNode[] {
    if (!model) return [];
    const list = col.scenes.map((id) => model.nodes.get(id)).filter((n): n is BinderNode => !!n);
    if (filterLine === null) return list;
    return list.filter((n) => rowsOf(n, known).includes(filterLine!));
  }

  function chapterCount(col: Column): number {
    if (!model) return 0;
    let total = 0;
    for (const id of col.scenes) {
      const n = model.nodes.get(id);
      if (n) total += stats.pick(n.counts);
    }
    return total;
  }

  function plotlineName(id: string): string {
    if (id === NO_PLOTLINE) return t('plot.noPlotline');
    return plotlines.find((p) => p.id === id)?.name?.trim() || id;
  }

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
    const id = node.id;
    const row = rowsOf(node, known)[0];
    const has = new Set(listValue(node.meta.plotlines).map((x) => x.trim()));
    const items: MenuItem[] = [
      { id: 'open', label: t('plot.menu.open'), run: () => onopen(id) },
      { id: 'inspect', label: t('plot.phone.inspect'), run: () => openInspectorSheet(id) },
      {
        id: 'rename',
        label: t('plot.menu.rename'),
        run: () => {
          renamingId = id;
          renameDraft = node.title;
        },
      },
    ];
    if (plotlines.length) {
      items.push({
        kind: 'group',
        id: 'plotlines',
        label: t('plot.menu.plotlines'),
        multi: true,
        choices: plotlines.map((p) => ({
          id: p.id,
          label: p.name?.trim() || p.id,
          checked: has.has(p.id),
          run: () => togglePlotline(id, p.id),
        })),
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
            run: () => void plot.placeBeat(b.id, id, structure),
          })),
          {
            id: 'none',
            label: t('editor.beatNone'),
            checked: !beat,
            run: () => void plot.clearBeat(id, structure),
          },
        ],
      });
    }
    if (model?.order === 'manuscript') {
      items.push(
        { id: 'earlier', label: t('plot.menu.earlier'), separator: true, run: () => void plot.keyMove({ id, row }, 'earlier') },
        { id: 'later', label: t('plot.menu.later'), run: () => void plot.keyMove({ id, row }, 'later') },
      );
    }
    items.push({ id: 'trash', label: t('plot.menu.trash'), danger: true, separator: true, run: () => void binder.trash(id) });
    return items;
  }

  async function commitRename(id: string, save: boolean): Promise<void> {
    if (renamingId !== id || submittingRename) return;
    if (!save) {
      renamingId = null;
      renameDraft = '';
      return;
    }
    const next = renameDraft.replace(/\s+/g, ' ').trim();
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
    const title = sceneDraft.replace(/[\r\n]+/g, ' ').trim().slice(0, 200);
    if (!title) return;
    submittingScene = true;
    try {
      const row = filterLine !== null ? filterLine : (plotlines[0]?.id ?? NO_PLOTLINE);
      const id = await plot.create(colKey, row, title);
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

  function onBackEvent(handler: () => void) {
    return (el: HTMLElement) => {
      el.addEventListener('kalem-back', handler);
      return () => el.removeEventListener('kalem-back', handler);
    };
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
        <PlanSwitch room="grid" onswitch={onplan} />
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

    <div class="p-controls" role="toolbar" aria-label={t('plot.toolbar')} data-testid="plot-toolbar">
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
      <div class="p-chips" role="group" aria-label={t('plot.phone.filterLabel')} data-testid="plot-phone-chips">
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
                {@const rows = rowsOf(node, known)}
                {@const prim = rows[0]}
                {@const dye = dyes.get(prim) ?? 'nezumi'}
                {@const status = findTag(statuses, node.status)}
                {@const statusText = status ? tagName(status, 'status') : t('status.none')}
                {@const count = stats.pick(node.counts)}
                {@const stub = sameTag(node.status, 'idea') && count === 0}
                {@const countText = stub ? t('plot.stub') : formatCount(count, stats.unit)}
                {@const beatId = beatOf(node)}
                {@const beatDef = beatId && structure ? structure.beats.find((b) => b.id === beatId) : null}
                {@const synopsis = node.synopsis?.trim() ?? ''}
                {@const when = sceneWhen(displayValue(node.meta.story_date), displayValue(node.meta.story_sort))}
                {@const pov = displayValue(node.meta.pov).trim()}
                {@const isOpen = editorSession.activeId === node.id}
                <li
                  class="pc c-{dye}"
                  class:stub
                  class:arming={!!armedBeat}
                  class:is-open={isOpen}
                  class:lit={highlightId === node.id}
                  class:menu-open={menuId === node.id}
                  data-testid="plot-phone-card"
                  data-id={node.id}
                  data-beat={beatId ?? undefined}
                >
                  {#if isOpen}
                    <span class="pc-open-tag" data-testid="plot-open-tag">{t('board.openTag')}</span>
                  {/if}
                  {#if renamingId === node.id}
                    <div class="pc-rename-wrap">
                      <input
                        class="pc-rename"
                        data-testid="plot-card-rename"
                        aria-label={t('binder.renameLabel', { title: node.title })}
                        maxlength="200"
                        bind:value={renameDraft}
                        {@attach onBackEvent(() => void commitRename(node.id, true))}
                        onkeydown={(e) => {
                          if (e.key === 'Enter') {
                            e.preventDefault();
                            void commitRename(node.id, true);
                          } else if (e.key === 'Escape') {
                            e.preventDefault();
                            void commitRename(node.id, false);
                          }
                        }}
                        onblur={() => void commitRename(node.id, true)}
                        {@attach (el: HTMLInputElement) => {
                          el.focus();
                          el.select();
                        }}
                      />
                    </div>
                  {:else}
                    <button
                      type="button"
                      class="pc-main"
                      data-testid="plot-phone-card-open"
                      onclick={() => onCardTap(node)}
                      use:longPress={{ enabled: renamingId !== node.id && !armedBeat, onPress: () => (menuId = node.id) }}
                    >
                      {#if beatDef && structure}
                        <span class="pc-beat" data-testid="plot-card-beat">
                          <i aria-hidden="true"></i>
                          <span>{beatName(beatDef, structure.template)}</span>
                        </span>
                      {/if}
                      <span class="pc-title" data-testid="plot-card-title">{node.title}</span>
                      <span class="pc-rule" aria-hidden="true"></span>
                      {#if settings.plotSynopses}
                        <span class="pc-syn" class:empty={!synopsis} data-testid="plot-card-synopsis">
                          {synopsis || t('plot.noSynopsis')}
                        </span>
                      {/if}
                      <span class="pc-foot">
                        <span class="pc-st c-{status?.color ?? 'none'}" class:unset={!status} data-testid="plot-card-status">
                          <i aria-hidden="true"></i><span>{statusText}</span>
                        </span>
                        {#if prim !== NO_PLOTLINE}
                          <span class="pc-pl c-{dye}">
                            <i aria-hidden="true"></i><span>{plotlineName(prim)}{rows.length > 1 ? ` +${rows.length - 1}` : ''}</span>
                          </span>
                        {/if}
                        <span class="pc-w" data-testid="plot-card-count">{countText}</span>
                      </span>
                      {#if pov || when.text}
                        <span class="pc-cue">
                          {#if pov}<b>{pov}</b>{/if}{#if pov && when.text}{' · '}{/if}{#if when.text}<span>{when.text}</span>{/if}
                        </span>
                      {/if}
                    </button>
                  {/if}
                  <div class="pc-act">
                    <button
                      type="button"
                      class="pc-more"
                      data-testid="plot-phone-card-menu"
                      aria-label={t('plot.menu.label', { name: node.title })}
                      aria-haspopup="menu"
                      aria-expanded={menuId === node.id}
                      onclick={() => (menuId = menuId === node.id ? null : node.id)}
                    >
                      <Icon name="more" size={16} />
                    </button>
                    {#if menuId === node.id}
                      <RowMenu
                        label={t('plot.menu.label', { name: node.title })}
                        testid="plot-card-menu"
                        items={cardMenu(node)}
                        onclose={() => (menuId = null)}
                      />
                    {/if}
                  </div>
                </li>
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

{#if pacingOpen && !selected && model}
  <div class="p-scrim" role="presentation" onclick={closePacingSheet}></div>
  <div
    class="p-sheet"
    role="dialog"
    aria-modal="true"
    aria-label={t('plot.phone.pacing')}
    tabindex="-1"
    data-testid="plot-phone-pacing-sheet"
    bind:this={pacingSheet}
    {@attach viewModal}
    onkeydown={(e) => sheetKeys(e, pacingSheet, closePacingSheet)}
  >
    <div class="p-sheet-head">
      <span class="p-sheet-title">{t('plot.phone.pacing')}</span>
      <button
        type="button"
        class="p-sheet-close"
        data-testid="plot-phone-sheet-close"
        aria-label={t('mobile.closeSheet')}
        onclick={closePacingSheet}
      >
        <Icon name="close" size={16} />
      </button>
    </div>
    <div class="p-sheet-body">
      <Margin
        {model}
        {structure}
        {places}
        {plotlines}
        {dyes}
        selected={null}
        {chapterOf}
        {starts}
        armed={plot.armed}
        litBeat={null}
        {emptyChapter}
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
        onlightbeat={() => {}}
        ondragbeat={() => {}}
        {onopen}
        onclose={closePacingSheet}
        onstructure={() => {
          pacingOpen = false;
          sheetOpener = null;
          focusStructure();
        }}
      />
    </div>
  </div>
{/if}

{#if selected}
  <div class="p-scrim" role="presentation" onclick={() => void dismissInspector()}></div>
  <div
    class="p-sheet"
    role="dialog"
    aria-modal="true"
    aria-label={t('plot.inspector.heading')}
    tabindex="-1"
    data-testid="plot-phone-inspector-sheet"
    bind:this={inspectorSheet}
    {@attach viewModal}
    onkeydown={(e) => sheetKeys(e, inspectorSheet, () => void dismissInspector())}
  >
    <div class="p-sheet-body p-ins-body">
      <Inspector
        bind:this={inspectorRef}
        node={selected}
        chapter={chapterOf(selected.id)}
        start={starts.get(selected.id) ?? null}
        {structure}
        {plotlines}
        {dyes}
        onopen={() => void dismissInspector(selected.id)}
        onclose={() => void dismissInspector()}
      />
    </div>
  </div>
{/if}

<style>
  .p-wrap {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    overflow-x: hidden;
    padding: 14px 16px 28px;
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
    justify-content: space-between;
    gap: 8px;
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
    flex: none;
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
    font-size: 24px;
    line-height: 1.18;
    overflow-wrap: anywhere;
  }
  .p-controls {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
    min-width: 0;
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
    border-radius: 8px;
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
    border-radius: 8px;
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
    border-radius: 8px;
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
    border-radius: 8px;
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
    border-radius: 3px;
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
    border-radius: 6px;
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
    font-size: 10.5px;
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
    border-radius: 8px;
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
  .pc {
    position: relative;
    display: flex;
    align-items: stretch;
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
  .pc.stub {
    border-style: dashed;
    background: color-mix(in oklab, var(--bg-raise) 55%, var(--bg));
  }
  .pc.arming {
    border-color: color-mix(in oklch, var(--akari) 70%, var(--line));
  }
  .pc.is-open,
  .pc.lit {
    border-color: color-mix(in oklch, var(--akari) 55%, transparent);
  }
  .pc-main:active {
    background: color-mix(in oklch, var(--bg-hover) 55%, transparent);
  }
  :global(html[data-theme-id='utsuwa-light']) .pc {
    background: color-mix(in oklch, var(--bg) 68%, white);
    border-color: var(--line);
    box-shadow:
      inset 0 1px 0 color-mix(in oklch, white 65%, transparent),
      0 1px 2px color-mix(in oklch, var(--shadow) 22%, transparent),
      0 10px 22px -18px color-mix(in oklch, var(--shadow) 42%, transparent);
  }
  :global(html[data-theme-id='utsuwa-light']) .pc.is-open,
  :global(html[data-theme-id='utsuwa-light']) .pc.lit {
    border-color: color-mix(in oklch, var(--akari) 65%, transparent);
  }
  .pc-open-tag {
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
  .pc-rule {
    display: block;
    width: 100%;
    height: 2px;
    margin: 4px 0 3px;
    border-radius: 1px;
    background: var(--c, var(--nezumi));
    opacity: 0.85;
  }
  .pc.menu-open {
    z-index: 6;
  }
  .pc-main {
    flex: 1;
    min-width: 0;
    min-height: 44px;
    padding: 9px 6px 9px 12px;
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 3px;
    text-align: left;
  }
  .pc-beat {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    font-size: 10.5px;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: var(--ink-2);
    max-width: 100%;
  }
  .pc-beat i {
    flex: none;
    width: 5px;
    height: 5px;
    transform: rotate(45deg);
    background: var(--c, var(--akari));
  }
  .pc-beat span {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .pc-title {
    font-family: var(--serif);
    font-size: 16px;
    line-height: 1.28;
    color: var(--ink);
    overflow-wrap: anywhere;
  }
  .pc.stub .pc-title {
    font-style: italic;
    color: var(--ink-2);
  }
  .pc-syn {
    margin-top: 2px;
    padding-top: 4px;
    border-top: 1px dotted var(--line);
    width: 100%;
    font-family: var(--serif);
    font-style: italic;
    font-size: 13px;
    line-height: 1.42;
    color: var(--ink-2);
    display: -webkit-box;
    -webkit-line-clamp: 3;
    line-clamp: 3;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }
  .pc-syn.empty {
    color: var(--ink-3);
  }
  .pc-foot {
    width: 100%;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 4px 10px;
    margin-top: 2px;
    font-size: 12px;
    color: var(--ink-3);
    font-variant-numeric: tabular-nums;
  }
  .pc-st,
  .pc-pl {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    min-width: 0;
  }
  .pc-st i,
  .pc-pl i {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: var(--c, var(--nezumi));
    flex: none;
  }
  .pc-st.c-none {
    --c: var(--nezumi);
  }
  .pc-st.unset i {
    background: transparent;
    box-shadow: inset 0 0 0 1px var(--nezumi);
  }
  .pc-w {
    margin-left: auto;
    white-space: nowrap;
  }
  .pc-cue {
    font-size: 11.5px;
    color: var(--ink-3);
    max-width: 100%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .pc-cue b {
    font-weight: 400;
    font-family: var(--serif);
    font-size: 12.5px;
    color: color-mix(in oklch, var(--kaki) 82%, var(--ink));
  }
  .pc-act {
    position: relative;
    flex: none;
    display: flex;
    align-items: flex-start;
  }
  .pc-more {
    width: 44px;
    height: 44px;
    min-width: 44px;
    min-height: 44px;
    display: grid;
    place-items: center;
    color: var(--ink-3);
  }
  .pc-rename-wrap {
    flex: 1;
    min-width: 0;
    padding: 6px 6px 6px 10px;
    display: flex;
    align-items: center;
  }
  .pc-rename {
    width: 100%;
    min-height: 40px;
    padding: 4px 8px;
    border: 1px solid color-mix(in oklch, var(--akari) 60%, var(--line));
    border-radius: 4px;
    background: var(--bg);
    color: var(--ink);
    font-family: var(--serif);
    font-size: 16px;
  }
  .p-scrim {
    position: fixed;
    inset: 0 0 var(--mobile-spine-h, 56px) 0;
    z-index: 60;
    background: color-mix(in oklab, var(--bg) 55%, transparent);
    animation: p-scrim-in 0.18s var(--ease);
  }
  .p-sheet {
    position: fixed;
    left: 0;
    right: 0;
    bottom: calc(var(--mobile-spine-h, 56px) + var(--kb, 0px));
    z-index: 61;
    max-height: min(76dvh, calc(100dvh - var(--mobile-spine-h, 56px) - var(--kb, 0px) - 20px));
    display: flex;
    flex-direction: column;
    background: var(--bg-drawer);
    border-top: 1px solid var(--line);
    border-radius: 14px 14px 0 0;
    box-shadow: 0 -18px 36px -24px var(--shadow);
    overflow: hidden;
    animation: p-sheet-up 0.24s var(--ease);
  }
  .p-sheet-head {
    flex: none;
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 4px 6px 4px 16px;
    border-bottom: 1px solid var(--line-soft);
  }
  .p-sheet-title {
    font-family: var(--serif);
    font-size: 17px;
    color: var(--ink);
  }
  .p-sheet-close {
    width: 44px;
    height: 44px;
    min-width: 44px;
    min-height: 44px;
    display: grid;
    place-items: center;
    color: var(--ink-2);
  }
  .p-sheet-body {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    overscroll-behavior: contain;
  }
  .p-ins-body {
    padding: 14px 16px 24px;
  }
  .p-sheet-body :global([data-testid='plot-margin']) {
    border: 0;
    padding: 12px 16px 24px;
  }
  @keyframes p-scrim-in {
    from { opacity: 0; }
  }
  @keyframes p-sheet-up {
    from { opacity: 0; transform: translateY(24px); }
  }
  @media (prefers-reduced-motion: reduce) {
    .pc,
    .p-scrim,
    .p-sheet {
      animation: none;
      transition: none;
    }
  }
</style>
