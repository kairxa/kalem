<script lang="ts">
  import { onMount, tick } from 'svelte';
  import { viewFade } from '../lib/actions/motion';
  import { isImeKey } from '../lib/editor/ime';
  import GuideSheet from '../lib/components/plot/GuideSheet.svelte';
  import PhonePlot from '../lib/components/plot/PhonePlot.svelte';
  import PlanSwitch from '../lib/components/plot/PlanSwitch.svelte';
  import PlotTip, { type TipContent } from '../lib/components/plot/PlotTip.svelte';
  import StructureSheet from '../lib/components/plot/StructureSheet.svelte';
  import PacingRuler from '../lib/components/plot/grid/PacingRuler.svelte';
  import PlotGrid from '../lib/components/plot/grid/PlotGrid.svelte';
  import Toolbar from '../lib/components/plot/grid/Toolbar.svelte';
  import { columnLabel, whenLabel } from '../lib/components/plot/grid/labels';
  import Margin from '../lib/components/plot/margin/Margin.svelte';
  import Select from '../lib/components/ui/Select.svelte';
  import { scenesText, totalText } from '../lib/components/board/text';
  import { getLocale, t } from '../lib/i18n';
  import { TEMPLATES, beatName, beatOf, beatPlaces, formatPercent, templateName } from '../lib/plot/beats';
  import { dyeMap } from '../lib/plot/dyes';
  import { gridModel, rowsOf, type Column } from '../lib/plot/grid';
  import { chapterShares, drift, driftShort, driftText, percentOf, previewText, sceneStarts, spanLabel } from '../lib/plot/pacing';
  import { binder } from '../lib/stores/binder.svelte';
  import { editorSession } from '../lib/stores/editorSession.svelte';
  import { displayValue } from '../lib/stores/fields';
  import { mobile } from '../lib/mobile/hooks.svelte';
  import { plot } from '../lib/stores/plot.svelte';
  import { project } from '../lib/stores/project.svelte';
  import { settings } from '../lib/stores/settings.svelte';
  import { formatCount, formatNumber, stats } from '../lib/stores/stats.svelte';
  import { findTag, tagName } from '../lib/stores/tags';
  import { ui } from '../lib/stores/ui.svelte';

  const uid = $props.id();
  let grid = $state<ReturnType<typeof PlotGrid>>();
  let root = $state<HTMLElement>();
  let sheetFrom = $state<string | null>(null);
  let litBeat = $state<string | null>(null);
  let litColumn = $state<string | null>(null);
  let hoverScene = $state<string | null>(null);
  let beatDrag = $state<string | null>(null);

  const info = $derived(project.info);
  const tree = $derived(binder.tree);
  const order = $derived(plot.order);
  const story = $derived(order === 'story');
  const model = $derived(tree && info ? gridModel(tree, info.plotlines, plot.visiblePlot(info.plot), order, getLocale()) : null);
  const manuscript = $derived(story && tree && info ? gridModel(tree, info.plotlines, plot.visiblePlot(info.plot), 'manuscript', getLocale()) : model);
  const structure = $derived(info?.plot.structure ?? null);
  const places = $derived(tree && structure ? beatPlaces(tree, structure, stats.unit) : []);
  const plotlines = $derived(info?.plotlines ?? []);
  const known = $derived(new Set(plotlines.map((p) => p.id)));
  const dyes = $derived(dyeMap(plotlines));
  const starts = $derived(tree ? sceneStarts(tree, stats.unit) : new Map<string, number>());
  const shares = $derived(manuscript && structure ? chapterShares(manuscript.columns, manuscript.nodes, stats.unit) : []);
  const scenes = $derived(model?.scenes.length ?? 0);
  const bare = $derived(!scenes && !info?.plotlines.length && !info?.plot.columns.length && !info?.plot.structure);
  const selectedNode = $derived.by(() => {
    const id = plot.selected;
    const at = id ? binder.find(id) : null;
    return at && !at.inTrash && at.node.kind === 'doc' ? at.node : null;
  });
  const emptyChapter = $derived(manuscript?.columns.find((c) => c.kind === 'placeholder' || (c.kind === 'chapter' && !c.scenes.length)) ?? null);
  const armedBeat = $derived(structure && plot.armed ? (structure.beats.find((b) => b.id === plot.armed) ?? null) : null);
  const structureOptions = $derived([
    { value: 'none', label: t('plot.structureNone') },
    ...TEMPLATES.filter((x) => x !== 'custom').map((x) => ({ value: x, label: templateName(x) })),
    { value: 'custom', label: t('plot.structureCustom') },
  ]);

  $effect(() => {
    if (plot.selected && !selectedNode) plot.selected = null;
  });
  $effect(() => {
    if (plot.armed && !armedBeat) plot.armed = null;
  });

  const dyeOfScene = (id: string) => {
    const node = model?.nodes.get(id);
    return node ? (dyes.get(rowsOf(node, known)[0]) ?? 'nezumi') : 'ai';
  };
  const columnOfScene = (id: string) => {
    const key = manuscript?.columnOf.get(id);
    const col = key ? manuscript?.columns.find((c) => c.key === key) : null;
    return col ? columnLabel(col) : '';
  };

  function onStructure(value: string) {
    if (value === 'custom') {
      const now = structure?.template;
      sheetFrom = now && now !== 'custom' ? now : (now ?? 'save-the-cat');
      return;
    }
    void plot.setStructure(value === 'none' ? null : value);
  }

  function openPlan() {
    ui.plotSub = 'plan';
    ui.view = 'plan';
  }

  async function closeSheet() {
    sheetFrom = null;
    await tick();
    document.querySelector<HTMLElement>('[data-testid="plot-structure"]')?.focus();
  }

  function select(id: string | null) {
    plot.selected = id;
    if (id) plot.armed = null;
  }

  async function jump(id: string) {
    select(id);
    await grid?.reveal(id);
  }

  function arm(beat: string) {
    plot.armed = plot.armed === beat ? null : beat;
    hoverScene = null;
    if (plot.armed) {
      plot.selected = null;
      const def = structure?.beats.find((b) => b.id === beat);
      if (def && structure) plot.say(t('plot.announce.armed', { beat: beatName(def, structure.template) }));
    }
  }

  function place(beat: string, scene: string) {
    if (!structure) return;
    plot.armed = null;
    beatDrag = null;
    hoverScene = null;
    void plot.placeBeat(beat, scene, structure).then((ok) => {
      if (ok) void grid?.reveal(scene);
    });
  }

  async function openWrite(id: string) {
    if (grid) {
      await grid.open(id);
      return;
    }
    await binder.select(id, { holdInput: true });
    if (binder.selectedId !== id) return;
    ui.view = 'write';
    await tick();
    editorSession.focus();
  }

  function timeline() {
    ui.openTimeline(plot.selected ?? undefined);
  }

  function editable(el: EventTarget | null): boolean {
    const e = el as HTMLElement | null;
    if (!e || !e.closest) return false;
    return !!e.closest('input, textarea, select, [contenteditable="true"], [role="combobox"], [role="listbox"], [role="menu"], .cm-editor');
  }

  onMount(() => () => {
    plot.guide = false;
  });

  function blocked(): boolean {
    return ui.modalOpen() || !!sheetFrom || plot.guide;
  }

  function handlePlotEscape(e: KeyboardEvent) {
    if (plot.guide || editable(e.target)) return;
    if (plot.armed) {
      e.preventDefault();
      plot.armed = null;
      hoverScene = null;
      plot.say(t('plot.announce.disarmed'));
    } else if (plot.selected) {
      e.preventDefault();
      const id = plot.selected;
      plot.selected = null;
      void grid?.reveal(id);
    }
  }

  function handlePlotPlainKey(e: KeyboardEvent) {
    const k = e.key;
    if (k === '?') {
      e.preventDefault();
      plot.guide = true;
    } else if (k === 's' || k === 'S') {
      e.preventDefault();
      settings.set('plotSynopses', !settings.plotSynopses);
    } else if ((k === 'm' || k === 'M') && !bare) {
      e.preventDefault();
      plot.setOrder(story ? 'manuscript' : 'story');
    } else if (k === 'p' || k === 'P') {
      e.preventDefault();
      openPlan();
    }
  }

  function onkeydown(e: KeyboardEvent) {
    if (isImeKey(e) || e.defaultPrevented || ui.view !== 'plot' || blocked()) return;
    const mod = e.ctrlKey || e.metaKey;
    if (mod && !e.altKey && !e.shiftKey && e.key.toLowerCase() === 'z') {
      if (editable(e.target) || !plot.undoCount) return;
      e.preventDefault();
      void plot.undo();
      return;
    }
    if (e.key === 'Escape') return handlePlotEscape(e);
    if (mod || e.altKey || editable(e.target) || plot.guide) return;
    handlePlotPlainKey(e);
  }

  function onHover(e: Event) {
    if (!plot.armed) return;
    const card = (e.target as Element | null)?.closest?.<HTMLElement>('[data-grid-card]:not([data-echo])');
    hoverScene = card?.dataset.id ?? null;
  }

  function sceneTipMeta(node: NonNullable<typeof model>['nodes'] extends Map<string, infer N> ? N : never, start: number): string[] {
    const meta = [t('plot.tip.at', { count: formatCount(stats.pick(node.counts), stats.unit), at: formatPercent(percentOf(start) / 100) })];
    const pov = displayValue(node.meta.pov).trim();
    const when = whenLabel(displayValue(node.meta.story_date));
    if (pov) meta.push(t('plot.tip.pov', { pov }));
    if (when) meta.push(when);
    return meta;
  }

  function sceneTipDelta(node: NonNullable<typeof model>['nodes'] extends Map<string, infer N> ? N : never, start: number): TipContent['delta'] {
    const beat = beatOf(node);
    const def = beat && structure ? structure.beats.find((b) => b.id === beat) : null;
    if (!def || !structure) return null;
    const d = drift(start * 100, def);
    return {
      text: t('plot.tip.beatLine', { beat: beatName(def, structure.template), at: formatPercent(percentOf(start) / 100), span: spanLabel(def), drift: driftText(d) }),
      kind: d.kind,
    };
  }

  function plotlineLabel(id: string): string {
    return plotlines.find((p) => p.id === id)?.name?.trim() || id;
  }

  function sceneTip(el: HTMLElement): TipContent | null {
    const id = el.dataset.id;
    const node = id ? model?.nodes.get(id) : null;
    if (!node || !model) return null;
    const echo = el.dataset.echo === 'true';
    const start = starts.get(node.id) ?? 0;
    if (!echo && armedBeat && structure) {
      const d = drift(start * 100, armedBeat);
      return {
        head: t('plot.tip.place', { beat: beatName(armedBeat, structure.template) }),
        side: t('plot.tip.expected', { span: spanLabel(armedBeat) }),
        title: node.title,
        delta: { text: previewText(armedBeat, structure, start, beatOf(node)), kind: d.kind },
        text: t('plot.tip.placeHow'),
        ink: 'akari',
      };
    }
    const status = findTag(info?.statuses ?? [], node.status);
    const nodeRows = rowsOf(node, known);
    const prim = nodeRows[0];
    return {
      head: echo
        ? t('plot.tip.echoOf', { plotline: plotlineLabel(prim) })
        : `${status ? tagName(status, 'status') : t('status.none')} · ${columnOfScene(node.id)}`,
      side: nodeRows.map(plotlineLabel).filter(Boolean).join(' · '),
      title: node.title,
      lines: sceneTipMeta(node, start),
      delta: sceneTipDelta(node, start),
      text: node.synopsis?.trim() || t('plot.tip.noSynopsis'),
      ink: echo ? dyes.get(prim) : (status?.color ?? 'nezumi'),
    };
  }

  function beatTip(el: HTMLElement): TipContent | null {
    const id = el.dataset.beat;
    const p = places.find((x) => x.beat.id === id);
    if (!p || !structure) return null;
    const name = beatName(p.beat, structure.template);
    const span = spanLabel(p.beat);
    if (p.actual === null) {
      return { head: templateName(structure.template), side: t('plot.tip.unplaced'), title: name, lines: [t('plot.tip.expected', { span })], text: t('plot.tip.unplacedHow'), ink: 'nezumi' };
    }
    const at = percentOf(p.actual);
    const d = drift(at, p.beat);
    const scene = p.scenes[0];
    const node = model?.nodes.get(scene);
    const prim = node ? rowsOf(node, known)[0] : '';
    return {
      head: templateName(structure.template),
      side: plotlines.find((x) => x.id === prim)?.name?.trim() || '',
      title: `${name} · ${node?.title ?? ''}`,
      delta: { text: t('plot.tip.against', { at: formatPercent(at / 100), span, drift: driftText(d) }), kind: d.kind },
      lines: [columnOfScene(scene), t('plot.tip.jump')],
      ink: dyeOfScene(scene),
    };
  }

  function shareTip(el: HTMLElement): TipContent | null {
    const key = el.dataset.column;
    const s = shares.find((x) => x.key === key);
    if (!s) return null;
    return {
      head: t('plot.tip.share'),
      side: `${formatNumber(Math.round(s.from * 100))}–${formatPercent(Math.round(s.to * 100) / 100)}`,
      title: s.title || t('plot.loose'),
      lines: [formatCount(s.count, stats.unit), scenesText(s.scenes)],
      ink: 'kuchiba',
    };
  }

  function rich(el: HTMLElement): TipContent | null {
    switch (el.dataset.tipRich) {
      case 'card':
        return sceneTip(el);
      case 'beat':
        return beatTip(el);
      case 'share':
        return shareTip(el);
      default:
        return null;
    }
  }

  const armPreview = $derived.by(() => {
    if (!armedBeat || !structure || !hoverScene) return '';
    const node = model?.nodes.get(hoverScene);
    if (!node) return '';
    const start = starts.get(hoverScene) ?? 0;
    const d = drift(start * 100, armedBeat);
    const text = t('plot.arm.would', { title: node.title, at: formatPercent(percentOf(start) / 100), drift: d.kind === 'on' ? t('plot.drift.onFull') : driftShort(d) });
    const replaces = beatOf(node);
    const old = replaces && replaces !== armedBeat.id ? structure.beats.find((b) => b.id === replaces) : null;
    return old ? `${text} · ${t('plot.previewReplaces', { name: beatName(old, structure.template) })}` : text;
  });
  const ghost = $derived(armedBeat && hoverScene && model?.nodes.has(hoverScene) ? percentOf(starts.get(hoverScene) ?? 0) : null);
  const ruler = $derived(!!structure && scenes > 0);
  let plotWidth = $state(0);
  let overviewPref = $state<boolean | null>(null);
  let hadStructure = false;
  $effect(() => {
    const has = !!structure;
    if (has !== hadStructure) {
      hadStructure = has;
      overviewPref = null;
    }
  });
  const hasMarginData = $derived(!!model && (scenes > 0 || !!structure || plotlines.length > 0));
  const canHideMargin = $derived(!selectedNode);
  const overviewOpen = $derived(overviewPref ?? (plotWidth === 0 || plotWidth >= 1060));
  const marginShown = $derived(hasMarginData && (!canHideMargin || overviewOpen));

  function toggleOverview() {
    if (overviewOpen && plot.armed) plot.armed = null;
    overviewPref = !overviewOpen;
  }

  async function hideOverview() {
    if (plot.armed) plot.armed = null;
    overviewPref = false;
    await tick();
    root?.querySelector<HTMLElement>('[data-testid="plot-overview-toggle"]')?.focus();
  }

  function chooseStructure() {
    const el = document.querySelector<HTMLElement>('[data-testid="plot-structure"]');
    el?.focus();
    el?.click();
  }

  const columnTitle = (c: Column | null) => (c ? columnLabel(c) : null);
</script>

<svelte:window {onkeydown} />

<section
  class="plot"
  aria-labelledby="{uid}-title"
  data-testid="plot-view"
  data-page="plot"
  data-order={order}
  data-armed={plot.armed ?? undefined}
  bind:this={root}
  bind:clientWidth={plotWidth}
  in:viewFade|global
  out:viewFade|global
>
  {#if mobile.isPhone}
    <PhonePlot
      {model}
      {structure}
      {places}
      {plotlines}
      {dyes}
      {starts}
      selected={selectedNode}
      {bare}
      titleId="{uid}-title"
      {structureOptions}
      emptyChapter={columnTitle(emptyChapter)}
      chapterOf={columnOfScene}
      onstructure={onStructure}
      oneditstructure={() => (sheetFrom = 'custom')}
      onplan={openPlan}
      ontimeline={timeline}
      onarm={arm}
      onplace={place}
      onselect={select}
      onopen={(id) => void openWrite(id)}
      onclearbeat={(id) => structure && void plot.clearBeat(id, structure)}
      onaddcolumn={() => void plot.addColumn()}
    />
  {:else}
  <header class="phead room-head">
    <div class="ht">
      <div class="kicker-row">
        <div class="kicker room-kicker">
          <span>{t('binder.manuscript')}</span>
          <span class="dot" aria-hidden="true"></span>
          <span>{t('view.plot')}</span>
        </div>
        <div class="rooms">
          <PlanSwitch room="grid" onswitch={openPlan} ontimeline={timeline} />
          <button class="help" data-testid="plot-guide-open" aria-label={t('plot.guide.open')} aria-expanded={plot.guide} data-tip={t('plot.guide.tip')} onclick={() => (plot.guide = !plot.guide)}>?</button>
        </div>
        {#if tree}
          <span class="k-meta">
            <span class="dot" aria-hidden="true"></span>
            <span class="stat" data-testid="plot-total">{totalText(scenes, tree.manuscript.counts)}</span>
          </span>
        {/if}
      </div>
      <h1 class="room-title" id="{uid}-title">{info?.title ?? ''}</h1>
      {#if !bare}
        <div class="struct">
          <span class="slbl" id="{uid}-structure">{t('plot.structureLabel')}</span>
          <Select testid="plot-structure" labelledby="{uid}-structure" width="auto" class="quiet-structure" value={structure?.template ?? 'none'} options={structureOptions} onchange={onStructure} />
          {#if structure?.template === 'custom'}
            <button class="edit" data-testid="plot-structure-edit" onclick={() => (sheetFrom = 'custom')}>{t('plot.structureEdit')}</button>
          {/if}
        </div>
      {/if}
    </div>
    <Toolbar
      {order}
      synopses={settings.plotSynopses}
      onorder={(o) => plot.setOrder(o)}
      onaddplotline={() => grid?.addPlotline()}
      onaddcolumn={() => void grid?.addColumn()}
      onsynopses={() => settings.set('plotSynopses', !settings.plotSynopses)}
      ontimeline={timeline}
      overviewOpen={hasMarginData && canHideMargin ? overviewOpen : null}
      overviewMode={structure ? 'pacing' : 'overview'}
      onoverview={hasMarginData && canHideMargin ? toggleOverview : undefined}
      {bare}
    />
  </header>
  <div class="body" class:none={!model} class:wide={!!model && !marginShown}>
    <!-- svelte-ignore a11y_no_static_element_interactions (hover only feeds the armed beat's drift preview) -->
    <div class="loom" onpointerover={onHover} onfocusin={onHover}>
      {#if !scenes}
        <p class="empty" data-testid="plot-empty">
          {t('plot.emptyHint')}
          <button class="link" data-testid="plot-empty-plan" onclick={openPlan}>{t('plan.emptyLink')}</button>
        </p>
      {:else if story}
        <p class="note" data-testid="plot-story-note">{t('plot.storyHint')}</p>
      {/if}
      {#snippet armStrip()}
        {#if armedBeat && structure}
          <div class="arm" class:inline={ruler} role="status" data-testid="plot-arm">
            <span class="what">{t('plot.arm.placing')}{' '}<b>{beatName(armedBeat, structure.template)}</b>{' · '}<span class="pct">{t('plot.tip.expected', { span: spanLabel(armedBeat) })}</span></span>
            <span class="pv" data-testid="plot-arm-preview">{armPreview || t('plot.arm.pick')}</span>
            <button class="cancel" data-testid="plot-arm-cancel" onclick={() => (plot.armed = null)}>{t('plot.arm.cancel')}</button>
          </div>
        {/if}
      {/snippet}
      {#if !ruler}
        {@render armStrip()}
      {/if}
      {#if structure && ruler}
        <PacingRuler
          {structure}
          {places}
          {shares}
          dyeOf={dyeOfScene}
          selected={plot.selected}
          armed={plot.armed}
          {litBeat}
          {litColumn}
          {story}
          {ghost}
          armStrip={armedBeat ? armStrip : undefined}
          onjump={(id) => void jump(id)}
          onarm={arm}
          onlightbeat={(b) => (litBeat = b)}
          onlightcolumn={(c) => (litColumn = c)}
          onrevealcolumn={(key) => grid?.revealColumn(key)}
        />
      {/if}
      {#if model}
        <PlotGrid
          bind:this={grid}
          {model}
          {structure}
          {dyes}
          synopses={settings.plotSynopses}
          {litColumn}
          beatDrag={!!beatDrag}
          onselect={select}
          onplace={place}
          onlightcolumn={(c) => (litColumn = c)}
          ondragpreview={(id) => (hoverScene = id)}
        />
      {/if}
    </div>
    {#if model && marginShown}
      <Margin
        {model}
        {structure}
        {places}
        {plotlines}
        {dyes}
        selected={selectedNode}
        chapterOf={columnOfScene}
        {starts}
        armed={plot.armed}
        {litBeat}
        emptyChapter={columnTitle(emptyChapter)}
        onjump={(id) => void jump(id)}
        onarm={arm}
        onclearbeat={(id) => structure && void plot.clearBeat(id, structure)}
        onlightbeat={(b) => (litBeat = b)}
        ondragbeat={(b) => (beatDrag = b)}
        onopen={(id) => void openWrite(id)}
        onclose={() => {
          const id = plot.selected;
          plot.selected = null;
          if (id) void grid?.reveal(id);
        }}
        onstructure={chooseStructure}
        onhideoverview={canHideMargin ? () => void hideOverview() : undefined}
      />
    {/if}
  </div>
  {/if}
  <div class="visually-hidden" aria-live="polite" data-testid="plot-announce">{plot.announcement}</div>
  {#if !mobile.isPhone}
    <PlotTip {root} {rich} />
  {/if}
</section>
{#if sheetFrom}
  <StructureSheet from={sheetFrom} onclose={() => void closeSheet()} />
{/if}
{#if plot.guide}
  <GuideSheet onclose={() => (plot.guide = false)} />
{/if}

<style>
  .plot {
    position: absolute;
    inset: 0;
    isolation: isolate;
    display: flex;
    flex-direction: column;
    min-height: 0;
    container: plot / inline-size;
    background: radial-gradient(ellipse 680px 260px at 42% 0%, var(--glow), transparent 72%), var(--bg);
  }
  .phead {
    position: relative;
    padding-top: var(--room-top);
    padding-bottom: 12px;
  }
  .ht {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: flex-start;
    column-gap: 24px;
    row-gap: 8px;
  }
  .kicker-row {
    flex: 1 0 100%;
    display: flex;
    align-items: center;
    justify-content: flex-start;
    flex-wrap: wrap;
    gap: 4px 20px;
    min-height: 22px;
    margin-bottom: 6px;
  }
  .k-meta {
    display: inline-flex;
    align-items: center;
    gap: 10px;
  }
  .ht > .room-title {
    margin: 0;
  }
  .ht > .struct {
    padding-bottom: 0;
  }
  .kicker {
    min-width: 0;
    white-space: nowrap;
  }
  .dot {
    width: 3px;
    height: 3px;
    border-radius: 50%;
    background: var(--ink-3);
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
  .rooms {
    display: inline-flex;
    align-items: center;
    gap: 12px;
    min-height: 22px;
  }
  .help {
    position: relative;
    width: 22px;
    height: 22px;
    border-radius: 50%;
    display: inline-grid;
    place-items: center;
    border: 1px solid var(--line);
    font-family: var(--serif);
    font-style: italic;
    font-size: 12.5px;
    color: var(--ink-3);
    transition:
      border-color 0.15s var(--ease),
      color 0.15s var(--ease),
      background-color 0.15s var(--ease);
  }
  .help:hover,
  .help[aria-expanded='true'] {
    border-color: var(--akari);
    color: var(--akari);
    background: color-mix(in oklch, var(--akari) 8%, transparent);
  }
  .help:focus-visible,
  .edit:focus-visible,
  .cancel:focus-visible,
  .link:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 2px;
  }
  h1 {
    overflow-wrap: anywhere;
    min-width: 0;
  }
  .struct {
    display: inline-flex;
    align-items: baseline;
    gap: 7px;
  }
  .slbl {
    font-family: var(--serif);
    font-style: italic;
    font-size: 14px;
    color: var(--ink-3);
  }
  .struct :global(.quiet-structure) {
    min-height: 0;
    padding: 1px 1px 3px;
    border: 0;
    border-bottom: 1px solid var(--line);
    border-radius: 0;
    background: transparent;
    font-family: var(--serif);
    font-size: 15px;
    color: var(--ink-2);
  }
  .struct :global(.quiet-structure:hover),
  .struct :global(.quiet-structure.open) {
    color: var(--ink);
    border-bottom-color: var(--akari);
  }
  .edit {
    font-size: 12.5px;
    color: var(--ink-3);
    border-bottom: 1px solid var(--line);
  }
  .edit:hover {
    color: var(--ink);
  }
  .body {
    flex: 1;
    min-height: 0;
    display: grid;
    grid-template-columns: minmax(0, 1fr) var(--plot-margin-w, 330px);
  }
  .body.wide {
    grid-template-columns: minmax(0, 1fr);
  }
  .body.none {
    display: block;
  }
  .loom {
    container: loom / inline-size;
    display: flex;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
  }
  .empty,
  .note {
    margin: 0 64px 12px 60px;
    max-width: 64ch;
    font-family: var(--serif);
    font-style: italic;
    font-size: 16px;
    line-height: 1.5;
    color: var(--ink-2);
  }
  .note {
    font-size: 14px;
    color: var(--ink-3);
  }
  .link {
    display: inline;
    padding: 0;
    font: inherit;
    color: var(--ink-3);
    text-decoration: underline;
    text-decoration-color: var(--line);
    text-underline-offset: 3px;
  }
  .link:hover {
    color: var(--ink);
    text-decoration-color: var(--ink-3);
  }
  .arm {
    margin: 0 64px 8px 60px;
    padding: 7px 12px;
    display: flex;
    align-items: baseline;
    flex-wrap: wrap;
    gap: 4px 12px;
    min-width: 0;
    background: color-mix(in oklch, var(--akari) 7%, var(--bg-drawer));
    border: 1px solid color-mix(in oklch, var(--akari) 55%, transparent);
    border-radius: 3px;
    font-size: 13px;
    color: var(--ink-2);
  }
  .arm b {
    font-family: var(--serif);
    font-weight: 400;
    font-size: 14.5px;
    color: var(--ink);
  }
  .arm .pct {
    color: var(--akari);
    font-variant-numeric: tabular-nums;
  }
  .pv {
    font-family: var(--serif);
    font-style: italic;
    color: var(--ink);
    font-variant-numeric: tabular-nums;
  }
  .arm.inline {
    flex: 1;
    flex-wrap: nowrap;
    align-items: center;
    align-self: stretch;
    margin: 0;
    padding: 0 10px;
    gap: 10px;
    white-space: nowrap;
  }
  .arm.inline .what,
  .arm.inline .pv {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .arm.inline .what {
    flex: none;
    max-width: 50%;
  }
  .arm.inline .pv {
    flex: 1 1 auto;
  }
  .arm.inline b {
    font-size: 14px;
  }
  .cancel {
    flex: none;
    margin-left: auto;
    font-size: 12.5px;
    color: var(--ink-3);
    border-bottom: 1px solid var(--line);
  }
  .cancel:hover {
    color: var(--ink);
    border-bottom-color: var(--ink);
  }
  @container plot (max-width: 1059px) {
    .body {
      display: flex;
      flex-direction: column;
      overflow-x: hidden;
      overflow-y: auto;
      scrollbar-width: thin;
      scrollbar-color: var(--line) transparent;
    }
    .loom {
      flex: none;
    }
    .ht > .room-title {
      font-size: clamp(24px, 3vw, 28px);
      white-space: nowrap;
      overflow: hidden;
      text-overflow: ellipsis;
    }
    :global(:is([data-platform='android'], [data-platform='ios'])) .body {
      padding-bottom: 84px;
    }
    :global(:is([data-platform='android'], [data-platform='ios'])) .ht {
      gap: 12px;
    }
  }
  @media (max-width: 900px) {
    .phead {
      padding-bottom: 10px;
    }
  }
  @media (max-width: 900px) {
    .empty,
    .note,
    .arm:not(.inline) {
      margin-left: 24px;
      margin-right: 24px;
    }
  }
  :global(:is([data-platform='android'], [data-platform='ios'])) .help {
    width: 32px;
    height: 32px;
    min-width: 0;
    min-height: 0;
  }
  :global(:is([data-platform='android'], [data-platform='ios'])) .help::after {
    content: '';
    position: absolute;
    inset: -6px;
  }
  :global(:is([data-platform='android'], [data-platform='ios'])) .struct :global(.quiet-structure),
  :global(:is([data-platform='android'], [data-platform='ios'])) .edit,
  :global(:is([data-platform='android'], [data-platform='ios'])) .cancel,
  :global(:is([data-platform='android'], [data-platform='ios'])) .link {
    min-height: 44px;
  }
  @media (prefers-reduced-motion: reduce) {
    .help {
      transition: none;
    }
  }
</style>
