<script lang="ts">
  import { t } from '../../../i18n';
  import type { BinderNode, PlotlineDef, PlotStructure } from '../../../ipc';
  import { beatName, templateName, type BeatPlace } from '../../../plot/beats';
  import { roman, type Dye } from '../../../plot/dyes';
  import { NO_PLOTLINE, rowsOf, type GridModel } from '../../../plot/grid';
  import { drift, driftShort, driftText, pacingNote, percentOf, spanLabel } from '../../../plot/pacing';
  import { project } from '../../../stores/project.svelte';
  import { formatCount, formatNumber, stats } from '../../../stores/stats.svelte';
  import { findTag, sameTag, tagName } from '../../../stores/tags';
  import { scenesText } from '../../board/text';
  import { fraction, formatPercent } from '../grid/labels';
  import Inspector from './Inspector.svelte';

  let {
    model,
    structure,
    places,
    plotlines,
    dyes,
    selected,
    chapterOf,
    starts,
    armed = null,
    litBeat = null,
    emptyChapter = null,
    onjump,
    onarm,
    onclearbeat,
    onlightbeat,
    ondragbeat,
    onopen,
    onclose,
    onstructure,
    onhideoverview,
  }: {
    model: GridModel;
    structure: PlotStructure | null;
    places: BeatPlace[];
    plotlines: readonly PlotlineDef[];
    dyes: ReadonlyMap<string, Dye>;
    selected: BinderNode | null;
    chapterOf: (id: string) => string;
    starts: ReadonlyMap<string, number>;
    armed?: string | null;
    litBeat?: string | null;
    emptyChapter?: string | null;
    onjump: (scene: string) => void;
    onarm: (beat: string) => void;
    onclearbeat: (scene: string) => void;
    onlightbeat: (beat: string | null) => void;
    ondragbeat: (beat: string | null) => void;
    onopen: (scene: string) => void;
    onclose: () => void;
    onstructure: () => void;
    onhideoverview?: () => void;
  } = $props();

  const uid = $props.id();
  const known = $derived(new Set(plotlines.map((p) => p.id)));
  const words = $derived(model.scenes.reduce((s, n) => s + stats.pick(n.counts), 0));
  const placed = $derived(places.filter((p) => p.actual !== null).length);
  const half = $derived(Math.ceil(places.length / 2));
  const halves = $derived([places.slice(0, half), places.slice(half)].filter((h) => h.length));
  const note = $derived(structure ? pacingNote(structure, places, emptyChapter) : '');
  const chapters = $derived(model.columns.filter((c) => c.kind === 'chapter' || c.kind === 'placeholder').length);
  const tally = $derived.by(() => {
    const rows = plotlines.map((p, i) => ({ id: p.id, name: p.name?.trim() || p.id, numeral: roman(i + 1), dye: dyes.get(p.id) ?? 'nezumi', scenes: 0, echoes: 0, count: 0 }));
    const byId = new Map(rows.map((r) => [r.id, r]));
    const loose = { scenes: 0, count: 0 };
    for (const n of model.scenes) {
      const [first, ...rest] = rowsOf(n, known);
      const row = byId.get(first);
      if (row) {
        row.scenes++;
        row.count += stats.pick(n.counts);
      } else if (first === NO_PLOTLINE) {
        loose.scenes++;
        loose.count += stats.pick(n.counts);
      }
      for (const id of rest) {
        const echo = byId.get(id);
        if (echo) echo.echoes++;
      }
    }
    return { rows, loose };
  });
  const echoText = (n: number) => (n === 1 ? t('plot.margin.echo1') : t('plot.margin.echoes', { n: formatNumber(n) }));
  function tallyText(scenes: number, echoes: number, count: number): string {
    const parts = scenes ? [t('plot.margin.tallyLine', { scenes: scenesText(scenes), count: formatCount(count, stats.unit) })] : [];
    if (echoes) parts.push(echoText(echoes));
    return parts.join(' · ') || formatNumber(0);
  }
  const LIFECYCLE = ['idea', 'todo', 'draft', 'revised', 'done'];
  const statusTally = $derived.by(() => {
    const out = new Map<string, number>();
    for (const n of model.scenes) out.set(n.status ?? '', (out.get(n.status ?? '') ?? 0) + 1);
    const defs = project.info?.statuses ?? [];
    const rank = (id: string) => {
      if (!id) return 999;
      const life = LIFECYCLE.findIndex((x) => sameTag(x, id));
      if (life >= 0) return life;
      const at = defs.findIndex((d) => d.id === id);
      return at < 0 ? 998 : 100 + at;
    };
    return [...out.entries()]
      .map(([id, n]) => {
        const tag = findTag(defs, id);
        return { id, n, name: tag ? tagName(tag, 'status') : t('status.none'), color: tag?.color ?? null, at: rank(id) };
      })
      .sort((a, b) => a.at - b.at);
  });

  function onDragStart(e: DragEvent, beat: string) {
    if (!e.dataTransfer) return;
    e.dataTransfer.setData('text/x-kalem-beat', beat);
    e.dataTransfer.effectAllowed = 'copy';
    ondragbeat(beat);
  }

  const sceneTitle = (id: string) => model.nodes.get(id)?.title ?? '';
</script>

<aside class="margin" aria-labelledby="{uid}-h" data-testid="plot-margin" data-mode={selected ? 'inspector' : structure ? 'ledger' : 'overview'}>
  {#if selected}
    <h2 class="visually-hidden" id="{uid}-h">{t('plot.inspector.heading')}</h2>
    <Inspector
      node={selected}
      chapter={chapterOf(selected.id)}
      start={starts.get(selected.id) ?? null}
      {structure}
      {plotlines}
      {dyes}
      onopen={() => onopen(selected.id)}
      {onclose}
    />
  {:else if structure}
    <div class="mast">
      <div class="headcol">
        <div class="top">
          <span class="kick">{t('plot.margin.pacingOf', { template: templateName(structure.template) })}</span>
          <span class="top-end">
            <span class="kick num">{formatNumber(placed)}/{formatNumber(places.length)}</span>
            {#if onhideoverview}
              <button
                type="button"
                class="ov-close"
                data-testid="plot-overview-close"
                aria-label={t('plot.margin.pacingHide')}
                data-tip={t('plot.margin.pacingHide')}
                onclick={onhideoverview}
              >×</button>
            {/if}
          </span>
        </div>
        <h2 class="title" id="{uid}-h">{t('plot.margin.pacing')}</h2>
        <p class="sub">{t('plot.margin.placedSub', { n: formatNumber(placed), total: formatNumber(places.length), count: formatCount(words, stats.unit) })}</p>
      </div>
      <p class="note" data-testid="plot-pacing-note">{note}</p>
    </div>
    <div class="sec">
      <div class="split">
        {#each halves as list, h (h)}
          <div class="half">
            <div class="lkey" aria-hidden="true">
              <span>{t('plot.margin.beat')}</span>
              <span class="cols">
                <span data-tip={t('plot.margin.expTip', { template: templateName(structure.template) })}>{t('plot.margin.exp')}</span>
                <span data-tip={t('plot.margin.actTip')}>{t('plot.margin.act')}</span>
                <span data-tip={t('plot.margin.driftTip')}>{t('plot.margin.drift')}</span>
              </span>
            </div>
            <ol class="ledger" start={h * half + 1} data-testid="plot-ledger">
              {#each list as p (p.beat.id)}
                {@const name = beatName(p.beat, structure.template)}
                {@const span = spanLabel(p.beat)}
                {@const scene = p.scenes[0] ?? null}
                {@const at = p.actual === null ? null : percentOf(p.actual)}
                {@const d = at === null ? null : drift(at, p.beat)}
                <li
                  data-testid="plot-beat"
                  data-beat={p.beat.id}
                  data-placed={scene ? 'true' : 'false'}
                  data-expected={fraction(p.expected)}
                  data-actual={fraction(p.actual)}
                  data-actual-end={fraction(p.actualEnd)}
                  data-column={scene ? model.columnOf.get(scene) : undefined}
                  data-lit={litBeat === p.beat.id ? 'true' : undefined}
                  class:lit={litBeat === p.beat.id}
                  class:armed={armed === p.beat.id}
                >
                  {#if scene && d && at !== null}
                    <button
                      class="row placed c-{dyes.get(rowsOf(model.nodes.get(scene)!, known)[0]) ?? 'ai'}"
                      data-testid="plot-beat-row"
                      data-tip-rich="beat"
                      data-beat={p.beat.id}
                      onclick={() => onjump(scene)}
                      onpointerenter={() => onlightbeat(p.beat.id)}
                      onpointerleave={() => onlightbeat(null)}
                      onfocus={() => onlightbeat(p.beat.id)}
                      onblur={() => onlightbeat(null)}
                    >
                      <span class="mk" aria-hidden="true"></span>
                      <span class="main">
                        <span class="nm">{name}</span>
                        <span class="sc">{sceneTitle(scene)}<span class="visually-hidden">{t('plot.margin.placedLabel', { at: formatPercent(at / 100), span, drift: driftText(d) })}</span></span>
                      </span>
                      <span class="figs" aria-hidden="true">
                        <span>{span}</span>
                        <span class="act">{formatPercent(at / 100)}</span>
                        <span class="dl {d.kind}" data-testid="plot-beat-drift" data-drift={d.kind}>{driftShort(d)}</span>
                      </span>
                    </button>
                    <button
                      class="un"
                      data-testid="plot-beat-clear"
                      aria-label={t('plot.margin.clear', { name, title: sceneTitle(scene) })}
                      data-tip={t('plot.margin.clear', { name, title: sceneTitle(scene) })}
                      onclick={() => onclearbeat(scene)}>×</button
                    >
                  {:else}
                    <button
                      class="row open"
                      data-testid="plot-beat-row"
                      draggable="true"
                      aria-pressed={armed === p.beat.id}
                      data-tip-rich="beat"
                      data-beat={p.beat.id}
                      onclick={() => onarm(p.beat.id)}
                      ondragstart={(e) => onDragStart(e, p.beat.id)}
                      ondragend={() => ondragbeat(null)}
                      onpointerenter={() => onlightbeat(p.beat.id)}
                      onpointerleave={() => onlightbeat(null)}
                      onfocus={() => onlightbeat(p.beat.id)}
                      onblur={() => onlightbeat(null)}
                    >
                      <span class="mk" aria-hidden="true"></span>
                      <span class="main">
                        <span class="nm">{name}<span class="visually-hidden">{t('plot.margin.openLabel', { span })}</span></span>
                        <span class="cue" aria-hidden="true">{armed === p.beat.id ? t('plot.margin.pick') : t('plot.margin.place')}</span>
                      </span>
                      <span class="figs" aria-hidden="true">
                        <span>{span}</span>
                        <span class="dim">—</span>
                        <span class="dim">·</span>
                      </span>
                    </button>
                  {/if}
                </li>
              {/each}
            </ol>
          </div>
        {/each}
      </div>
      <p class="hint">{t('plot.margin.hint')}</p>
    </div>
  {:else}
    <div class="mast">
      <div class="headcol">
        <div class="top">
          <span class="kick">{t('plot.margin.noStructure')}</span>
          {#if onhideoverview}
            <button
              type="button"
              class="ov-close"
              data-testid="plot-overview-close"
              aria-label={t('plot.margin.overviewHide')}
              data-tip={t('plot.margin.overviewHide')}
              onclick={onhideoverview}
            >×</button>
          {/if}
        </div>
        <h2 class="title" id="{uid}-h">{t('plot.margin.overview')}</h2>
        <p class="sub">{t('plot.margin.bookSub', { scenes: formatNumber(model.scenes.length), count: formatCount(words, stats.unit), chapters: formatNumber(chapters) })}</p>
      </div>
      <p class="note" data-testid="plot-pacing-note">
        {t('plot.margin.noneNote')}
        <button class="link" data-testid="plot-choose-structure" onclick={onstructure}>{t('plot.margin.chooseStructure')}</button>
      </p>
    </div>
    <div class="split two">
      <div class="sec">
        <div class="sh"><span>{t('plot.margin.plotlines')}</span></div>
        <div class="tally" data-testid="plot-overview-plotlines">
          {#each tally.rows as r (r.id)}
            <span class="pli c-{r.dye}"><i aria-hidden="true"></i><em>{r.numeral}</em>{r.name}</span>
            <span class="n">{tallyText(r.scenes, r.echoes, r.count)}</span>
          {/each}
          {#if tally.loose.scenes}
            <span class="pli loose c-nezumi"><i aria-hidden="true"></i>{t('plot.noPlotline')}</span>
            <span class="n">{tallyText(tally.loose.scenes, 0, tally.loose.count)}</span>
          {/if}
        </div>
      </div>
      <div class="sec">
        <div class="sh"><span>{t('plot.margin.status')}</span></div>
        <div class="tally" data-testid="plot-overview-status">
          {#each statusTally as s (s.id)}
            <span class="sti c-{s.color ?? 'nezumi'}" class:unset={!s.color}><i aria-hidden="true"></i>{s.name}</span><span class="n">{formatNumber(s.n)}</span>
          {/each}
        </div>
      </div>
    </div>
  {/if}
</aside>

<style>
  .margin {
    display: flex;
    flex-direction: column;
    gap: 10px;
    min-width: 0;
    min-height: 0;
    overflow-y: auto;
    padding: 14px 18px 18px;
    background: var(--bg-drawer);
    border-left: 1px solid var(--line-soft);
    scrollbar-width: thin;
    scrollbar-color: var(--line) transparent;
  }
  .mast {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: 8px;
    align-items: start;
  }
  .headcol {
    display: flex;
    flex-direction: column;
    gap: 1px;
    min-width: 0;
  }
  .top {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }
  .ov-close {
    width: 22px;
    height: 22px;
    margin: -3px -4px -3px 0;
    border-radius: var(--radius-sm);
    display: inline-grid;
    place-items: center;
    font-size: 15px;
    line-height: 1;
    color: var(--ink-3);
  }
  .ov-close:hover {
    background: var(--bg-hover);
    color: var(--ink);
  }
  .ov-close:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 1px;
  }
  :global(html:is([data-platform='android'], [data-platform='ios'])) .ov-close {
    min-width: 44px;
    min-height: 44px;
    width: 44px;
    height: 44px;
    margin: -11px -11px -11px 0;
  }
  .top-end {
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }
  .kick,
  .sh,
  .lkey {
    font-size: 11px;
    letter-spacing: 0.1em;
    text-transform: uppercase;
    color: var(--ink-3);
  }
  .num {
    font-variant-numeric: tabular-nums;
  }
  .title {
    margin: 2px 0 0;
    font-family: var(--serif);
    font-weight: 400;
    font-size: 21px;
    line-height: 1.18;
    letter-spacing: -0.01em;
    color: var(--ink);
    overflow-wrap: anywhere;
  }
  .sub {
    margin: 1px 0 0;
    font-size: 12px;
    color: var(--ink-3);
    font-variant-numeric: tabular-nums;
  }
  .note {
    margin: 0;
    padding-left: 10px;
    border-left: 1.5px solid var(--line);
    font-family: var(--serif);
    font-style: italic;
    font-size: 13.5px;
    line-height: 1.45;
    color: var(--ink-2);
    text-wrap: pretty;
  }
  .link {
    display: inline;
    padding: 0;
    font: inherit;
    color: var(--akari);
    border-bottom: 1px solid color-mix(in oklch, var(--akari) 50%, transparent);
  }
  .link:hover {
    color: var(--ink);
    border-bottom-color: var(--ink);
  }
  .sec {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding-top: 9px;
    border-top: 1px solid var(--line-soft);
  }
  .split {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: 0 20px;
    align-items: start;
  }
  .split.two {
    gap: 10px 20px;
  }
  .half {
    min-width: 0;
  }
  .lkey {
    display: flex;
    justify-content: space-between;
    align-items: baseline;
    gap: 6px;
    padding: 0 26px 4px 4px;
    border-bottom: 1px solid var(--line);
  }
  .half + .half .lkey {
    display: none;
  }
  .cols,
  .figs {
    display: inline-grid;
    grid-template-columns: 48px 46px 28px;
    gap: 8px;
    text-align: right;
  }
  .cols {
    letter-spacing: 0.05em;
  }
  .cols span {
    white-space: nowrap;
    cursor: help;
  }
  .ledger {
    list-style: none;
    margin: 0;
    padding: 0;
  }
  .ledger li {
    position: relative;
    display: flex;
    align-items: stretch;
    border-bottom: 1px solid color-mix(in oklab, var(--line-soft) 72%, transparent);
  }
  .row {
    flex: 1;
    min-width: 0;
    display: grid;
    grid-template-columns: 12px minmax(0, 1fr) auto;
    gap: 0 7px;
    align-items: start;
    padding: 4px 4px;
    border-radius: 2px;
    text-align: left;
    transition: background-color 0.13s var(--ease);
  }
  .row:hover,
  li.lit .row {
    background: var(--bg-raise);
  }
  .row.open {
    align-items: baseline;
    cursor: grab;
  }
  .row.open .mk {
    align-self: start;
  }
  li.armed .row {
    background: color-mix(in oklch, var(--akari) 12%, var(--bg-raise));
    box-shadow: inset 0 0 0 1px color-mix(in oklch, var(--akari) 55%, transparent);
    border-radius: 3px;
  }
  .mk {
    width: 7px;
    height: 7px;
    justify-self: center;
  }
  .placed .mk {
    margin-top: 5px;
    background: var(--c);
    transform: rotate(45deg);
  }
  .open .mk {
    margin-top: 5px;
    border: 1.25px solid var(--ink-3);
    border-radius: 50%;
    opacity: 0.75;
  }
  li.armed .open .mk {
    border-color: var(--akari);
    background: color-mix(in oklch, var(--akari) 35%, transparent);
    opacity: 1;
  }
  .main {
    min-width: 0;
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }
  .open .main {
    flex-direction: row;
    align-items: baseline;
    column-gap: 6px;
  }
  .open .nm {
    flex: 0 1 auto;
    min-width: 0;
  }
  li.armed .open .main {
    flex-direction: column;
    align-items: stretch;
  }
  .nm {
    font-size: 13px;
    line-height: 1.3;
    color: var(--ink-2);
    overflow-wrap: anywhere;
  }
  .placed .nm {
    font-family: var(--serif);
    font-size: 13.5px;
    line-height: 1.25;
    color: var(--ink);
  }
  .sc {
    font-family: var(--serif);
    font-style: italic;
    font-size: 12px;
    line-height: 1.3;
    color: var(--ink-3);
    overflow-wrap: anywhere;
  }
  .cue {
    display: none;
    flex: 0 1 auto;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    font-family: var(--serif);
    font-style: italic;
    font-size: 12px;
    color: var(--akari);
    white-space: nowrap;
  }
  .row.open:hover .cue,
  .row.open:focus-visible .cue {
    display: inline;
  }
  li.armed .cue {
    display: block;
    font-size: 12px;
    line-height: 1.3;
    white-space: normal;
    overflow: visible;
    overflow-wrap: anywhere;
  }
  .figs {
    font-size: 11.5px;
    color: var(--ink-3);
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }
  .placed .figs {
    padding-top: 2px;
  }
  .act {
    color: var(--ink);
  }
  .dl.on {
    color: var(--koke);
  }
  .dl.late {
    color: var(--kaki);
  }
  .dl.early {
    color: var(--seiji);
  }
  .dim {
    color: var(--ink-3);
    opacity: 0.7;
  }
  .un {
    flex: none;
    width: 22px;
    font-size: 13px;
    line-height: 1;
    color: var(--ink-3);
    opacity: 0;
    transition:
      opacity 0.12s var(--ease),
      color 0.12s var(--ease);
  }
  li:hover .un,
  .un:focus-visible {
    opacity: 1;
  }
  .un:hover {
    color: var(--shu);
  }
  .ledger li:not(:has(.un)) .row {
    margin-right: 22px;
  }
  .hint {
    margin: 2px 0 0;
    font-family: var(--serif);
    font-style: italic;
    font-size: 12.5px;
    color: var(--ink-3);
  }
  .tally {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto;
    gap: 5px 12px;
    align-items: baseline;
    font-size: 13px;
    color: var(--ink-2);
  }
  .tally .n {
    text-align: right;
    font-size: 12px;
    color: var(--ink-3);
    font-variant-numeric: tabular-nums;
  }
  .pli {
    display: inline-flex;
    align-items: center;
    gap: 7px;
    min-width: 0;
    font-family: var(--serif);
    font-size: 14px;
    color: var(--ink);
  }
  .pli i {
    flex: none;
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--c);
  }
  .pli em {
    font-size: 12px;
    color: var(--ink-3);
  }
  .sti {
    display: inline-flex;
    align-items: center;
    gap: 7px;
    min-width: 0;
  }
  .sti i {
    flex: none;
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: var(--c);
  }
  .sti.unset i {
    background: transparent;
    box-shadow: inset 0 0 0 1px var(--nezumi);
  }
  .pli.loose i {
    background: transparent;
    box-shadow: inset 0 0 0 1px var(--nezumi);
  }
  .pli.loose {
    font-style: italic;
    color: var(--ink-2);
  }
  .row:focus-visible,
  .un:focus-visible,
  .link:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 1px;
  }
  @container plot (max-width: 1059px) {
    .margin {
      flex: none;
      overflow: visible;
      border-left: 0;
      border-top: 3px double var(--line);
      padding: 12px 24px 16px;
    }
    .mast {
      grid-template-columns: minmax(0, 0.86fr) minmax(0, 1.14fr);
      gap: 6px 20px;
      align-items: center;
    }
    .split {
      grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
    }
    .half + .half .lkey {
      display: flex;
    }
  }
  @container plot (max-width: 560px) {
    .mast,
    .split {
      grid-template-columns: minmax(0, 1fr);
    }
    .half + .half .lkey {
      display: none;
    }
  }
  :global(:is([data-platform='android'], [data-platform='ios'])) .row {
    min-height: 44px;
    align-items: center;
  }
  :global(:is([data-platform='android'], [data-platform='ios'])) .row.open {
    align-items: center;
  }
  :global(:is([data-platform='android'], [data-platform='ios'])) .row.open .mk {
    align-self: center;
  }
  :global(:is([data-platform='android'], [data-platform='ios'])) .placed .mk,
  :global(:is([data-platform='android'], [data-platform='ios'])) .open .mk {
    margin-top: 0;
  }
  :global(:is([data-platform='android'], [data-platform='ios'])) .lkey {
    padding-right: 48px;
  }
  :global(:is([data-platform='android'], [data-platform='ios'])) .un {
    width: 44px;
    min-height: 44px;
    opacity: 0.75;
  }
  :global(:is([data-platform='android'], [data-platform='ios'])) .ledger li:not(:has(.un)) .row {
    margin-right: 44px;
  }
  :global(:is([data-platform='android'], [data-platform='ios'])) .link {
    display: inline-flex;
    align-items: center;
    min-height: 44px;
  }
  @media (prefers-reduced-motion: reduce) {
    .row,
    .un {
      transition: none;
    }
  }
</style>
