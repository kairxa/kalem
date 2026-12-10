<script lang="ts">
  import { t } from '../../../i18n';
  import type { BinderNode, PlotlineDef, PlotStructure } from '../../../ipc';
  import { beatName, beatOf } from '../../../plot/beats';
  import { roman, type Dye } from '../../../plot/dyes';
  import { spanLabel } from '../../../plot/pacing';
  import { povOptions, povPatch, povValue } from '../../../plot/pov';
  import { characterEntries } from '../../../plan/steps';
  import { binder } from '../../../stores/binder.svelte';
  import { codex } from '../../../stores/codex.svelte';
  import { displayValue, listValue } from '../../../stores/fields';
  import { plot } from '../../../stores/plot.svelte';
  import { project } from '../../../stores/project.svelte';
  import { formatCount, stats } from '../../../stores/stats.svelte';
  import { tagName } from '../../../stores/tags';
  import Icon from '../../ui/Icon.svelte';
  import Select from '../../ui/Select.svelte';
  import type { SelectOption } from '../../ui/select';
  import { formatPercent } from '../grid/labels';

  let {
    node,
    chapter,
    start,
    structure,
    plotlines,
    dyes,
    onopen,
    onclose,
  }: {
    node: BinderNode;
    chapter: string;
    start: number | null;
    structure: PlotStructure | null;
    plotlines: readonly PlotlineDef[];
    dyes: ReadonlyMap<string, Dye>;
    onopen: () => void;
    onclose: () => void;
  } = $props();

  const uid = $props.id();
  const NONE = '__none';
  const statuses = $derived(project.info?.statuses ?? []);
  const statusOptions = $derived<SelectOption[]>([{ value: NONE, label: t('status.none') }, ...statuses.map((s) => ({ value: s.id, label: tagName(s, 'status') }))]);
  const beat = $derived(beatOf(node));
  const beatOptions = $derived<SelectOption[]>(
    structure ? [{ value: NONE, label: t('editor.beatNone') }, ...structure.beats.map((b) => ({ value: b.id, label: `${beatName(b, structure.template)} · ${spanLabel(b)}` }))] : [],
  );
  const chars = $derived(characterEntries(codex.entries));
  const pov = $derived(povValue(node, chars));
  const lines = $derived(listValue(node.meta.plotlines).map((x) => x.trim()));
  const known = $derived(lines.filter((x) => plotlines.some((p) => p.id === x)));
  const count = $derived(formatCount(stats.pick(node.counts), stats.unit));
  const when = $derived(displayValue(node.meta.story_date));
  let synopsis = $state('');
  let whenDraft = $state('');
  let synEl = $state<HTMLTextAreaElement>();
  let whenEl = $state<HTMLInputElement>();

  $effect.pre(() => {
    const next = node.synopsis ?? '';
    if (document.activeElement !== synEl) synopsis = next;
  });
  $effect.pre(() => {
    const next = when;
    if (document.activeElement !== whenEl) whenDraft = next;
  });

  const nameOf = (p: PlotlineDef) => p.name?.trim() || p.id;

  async function saveSynopsis(): Promise<boolean> {
    const next = synopsis.trim();
    if (next === (node.synopsis ?? '').trim()) return true;
    return binder.setMeta(node.id, { synopsis: next || null });
  }

  async function saveWhen(): Promise<boolean> {
    const next = whenDraft.trim();
    if (next === when.trim()) return true;
    return binder.setMeta(node.id, { meta: next ? { story_date: next } : { story_date: null, story_sort: null } });
  }

  export async function flush(): Promise<boolean> {
    const snapSyn = synopsis.trim();
    const snapWhen = whenDraft.trim();
    const [synOk, whenOk] = await Promise.all([saveSynopsis(), saveWhen()]);
    if (!synOk || !whenOk) return false;
    return synopsis.trim() === snapSyn && whenDraft.trim() === snapWhen;
  }

  function setBeat(v: string) {
    if (!structure) return;
    if (v === NONE) void plot.clearBeat(node.id, structure);
    else void plot.placeBeat(v, node.id, structure);
  }

  function toggle(p: PlotlineDef) {
    void plot.toggleScenePlotline(node.id, p.id, nameOf(p));
  }
</script>

<div class="ins" data-testid="plot-inspector" data-id={node.id} aria-labelledby="{uid}-t">
  <div class="top">
    <span class="kick">{t('plot.inspector.kicker', { chapter })}</span>
    <button class="ov" data-testid="plot-inspector-close" data-tip={t('plot.inspector.closeTip')} onclick={onclose}>
      {t('plot.inspector.overview')}<Icon name="close" size={11} />
    </button>
  </div>
  <h2 class="title" id="{uid}-t" data-testid="plot-inspector-title">{node.title}</h2>
  <p class="sub">{count}{#if start !== null}{' · '}{t('plot.inspector.mark', { at: formatPercent(start) })}{/if}</p>
  <div class="split">
    <div class="sec first">
      <div class="lf full">
        <label for="{uid}-syn">{t('plot.inspector.synopsis')}</label>
        <textarea
          id="{uid}-syn"
          data-testid="plot-inspector-synopsis"
          placeholder={t('plot.inspector.synopsisHint')}
          bind:value={synopsis}
          bind:this={synEl}
          onblur={() => void saveSynopsis()}
          onkeydown={(e) => {
            if (e.key === 'Enter' && (e.ctrlKey || e.metaKey)) {
              e.preventDefault();
              void saveSynopsis();
            }
          }}
        ></textarea>
      </div>
      <div class="grid">
        <div class="lf">
          <span class="lbl" id="{uid}-st">{t('plot.inspector.status')}</span>
          <Select testid="plot-inspector-status" labelledby="{uid}-st" class="quiet-field" value={node.status ?? NONE} options={statusOptions} onchange={(v) => void binder.setMeta(node.id, { status: v === NONE ? null : v })} />
        </div>
        {#if structure}
          <div class="lf">
            <span class="lbl" id="{uid}-bt">{t('plot.inspector.beat')}</span>
            <Select testid="plot-inspector-beat" labelledby="{uid}-bt" class="quiet-field" value={beat ?? NONE} options={beatOptions} onchange={setBeat} />
          </div>
        {/if}
        <div class="lf">
          <span class="lbl" id="{uid}-pov">{t('plot.inspector.pov')}</span>
          <Select
            testid="plot-inspector-pov"
            labelledby="{uid}-pov"
            class="quiet-field"
            value={pov.value}
            options={povOptions(pov, chars)}
            onchange={(v) => {
              const next = povPatch(v);
              if (next !== undefined) void binder.setMeta(node.id, { meta: { pov: next } });
            }}
          />
        </div>
        <div class="lf">
          <label for="{uid}-when">{t('plot.inspector.when')}</label>
          <input
            id="{uid}-when"
            data-testid="plot-inspector-when"
            placeholder={t('plot.inspector.whenHint')}
            bind:value={whenDraft}
            bind:this={whenEl}
            onblur={() => void saveWhen()}
            onkeydown={(e) => {
              if (e.key === 'Enter') {
                e.preventDefault();
                void saveWhen();
              }
            }}
          />
        </div>
      </div>
    </div>
    <div class="sec">
      <div class="sh"><span>{t('plot.inspector.plotlines')}</span><small>{t('plot.inspector.firstIsCard')}</small></div>
      <div class="tog" role="group" aria-label={t('plot.inspector.plotlines')}>
        {#each plotlines as p, i (p.id)}
          {@const on = lines.includes(p.id)}
          {@const primary = known[0] === p.id}
          <div class="pl c-{dyes.get(p.id) ?? 'nezumi'}" data-testid="plot-inspector-plotline" data-plotline={p.id} data-on={on ? 'true' : 'false'}>
            <button class="pt" aria-pressed={on} data-tip={t(on ? 'plot.inspector.removeTip' : 'plot.inspector.addTip', { title: node.title, plotline: nameOf(p) })} onclick={() => toggle(p)}>
              <span class="rn" aria-hidden="true">{roman(i + 1)}</span>
              <span class="dt" aria-hidden="true"></span>
              <span class="nm">{nameOf(p)}</span>
            </button>
            {#if primary}
              <span class="rl" data-testid="plot-inspector-primary">{t('plot.inspector.primary')}</span>
            {:else if on}
              <span class="rl">
                <span aria-hidden="true">↳ {t('plot.inspector.echo')}{' · '}</span><button
                  class="mk"
                  data-testid="plot-make-primary"
                  data-tip={t('plot.inspector.primaryTip', { title: node.title, plotline: nameOf(p) })}
                  onclick={() => void plot.makePrimary(node.id, p.id, nameOf(p))}>{t('plot.inspector.makePrimary')}</button
                >
              </span>
            {/if}
          </div>
        {/each}
      </div>
      <div class="foot">
        <button class="open" data-testid="plot-inspector-open" data-tip={t('plot.inspector.openTip', { title: node.title })} onclick={onopen}>{t('plot.inspector.open')}</button>
      </div>
    </div>
  </div>
</div>

<style>
  .ins {
    display: flex;
    flex-direction: column;
    gap: 6px;
    min-width: 0;
  }
  .top {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }
  .kick,
  .lbl,
  .lf label,
  .sh {
    font-size: 10.5px;
    letter-spacing: 0.09em;
    text-transform: uppercase;
    color: var(--ink-3);
  }
  .kick {
    min-width: 0;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .ov {
    flex: none;
    display: inline-flex;
    align-items: center;
    gap: 5px;
    padding: 2px 6px;
    border-radius: var(--radius-sm);
    font-size: 12px;
    color: var(--ink-3);
    transition:
      background-color 0.14s var(--ease),
      color 0.14s var(--ease);
  }
  .ov:hover {
    background: var(--bg-raise);
    color: var(--ink);
  }
  .title {
    margin: 0;
    font-family: var(--serif);
    font-weight: 400;
    font-size: 21px;
    line-height: 1.18;
    letter-spacing: -0.01em;
    color: var(--ink);
    overflow-wrap: anywhere;
  }
  .sub {
    margin: 0 0 4px;
    font-size: 12px;
    color: var(--ink-3);
    font-variant-numeric: tabular-nums;
  }
  .split {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .sec {
    display: flex;
    flex-direction: column;
    gap: 7px;
    padding-top: 9px;
    border-top: 1px solid var(--line-soft);
  }
  .sec.first {
    padding-top: 0;
    border-top: 0;
  }
  .grid {
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
    gap: 9px 12px;
  }
  .lf {
    display: flex;
    flex-direction: column;
    gap: 3px;
    min-width: 0;
  }
  .lf.full {
    grid-column: 1 / -1;
  }
  textarea {
    width: 100%;
    min-height: 64px;
    resize: vertical;
    background: color-mix(in oklab, var(--bg) 50%, transparent);
    border: 1px solid var(--line-soft);
    border-radius: 3px;
    padding: 5px 8px;
    font-family: var(--serif);
    font-style: italic;
    font-size: 14px;
    line-height: 1.45;
    color: var(--ink);
    outline: none;
  }
  textarea::placeholder {
    color: var(--ink-3);
  }
  input::placeholder {
    font-size: 12px;
    font-style: italic;
    color: color-mix(in oklch, var(--ink-3) 60%, transparent);
  }
  input {
    width: 100%;
    min-width: 0;
    background: transparent;
    border: 0;
    border-bottom: 1px solid var(--line);
    padding: 3px 1px 4px;
    font-size: 13px;
    color: var(--ink);
    font-variant-numeric: tabular-nums;
    outline: none;
  }
  textarea:focus,
  input:focus {
    border-color: var(--akari);
  }
  .lf :global(.quiet-field) {
    width: 100%;
    min-height: 28px;
    padding: 2px 1px 3px;
    border: 0;
    border-bottom: 1px solid var(--line);
    border-radius: 0;
    background: transparent;
    font-size: 13px;
  }
  .lf :global(.quiet-field:hover),
  .lf :global(.quiet-field.open) {
    border-bottom-color: var(--akari);
  }
  .sh {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 8px;
  }
  .sh small {
    text-transform: none;
    letter-spacing: 0;
    font-family: var(--serif);
    font-style: italic;
    font-size: 12px;
  }
  .tog {
    display: flex;
    flex-direction: column;
    gap: 1px;
  }
  .pl {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 6px;
    border-radius: 3px;
  }
  .pl:hover {
    background: var(--bg-raise);
  }
  .pt {
    flex: 1;
    min-width: 0;
    display: grid;
    grid-template-columns: 18px 10px minmax(0, 1fr);
    gap: 7px;
    align-items: center;
    padding: 4px 3px;
    font-size: 13px;
    color: var(--ink-3);
    text-align: left;
  }
  .pt[aria-pressed='true'] {
    color: var(--ink);
  }
  .rn {
    font-family: var(--serif);
    font-style: italic;
    font-size: 12px;
    text-align: right;
  }
  .dt {
    width: 9px;
    height: 9px;
    border-radius: 50%;
    border: 1.25px solid var(--c);
  }
  .pt[aria-pressed='true'] .dt {
    background: var(--c);
  }
  .nm {
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  .rl {
    flex: none;
    padding-right: 4px;
    font-family: var(--serif);
    font-style: italic;
    font-size: 12px;
    color: var(--ink-3);
    white-space: nowrap;
  }
  .mk {
    font: inherit;
    color: var(--ink-2);
    border-bottom: 1px solid var(--line);
    padding: 0;
  }
  .mk:hover {
    color: var(--akari);
    border-bottom-color: var(--akari);
  }
  .foot {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    margin-top: 4px;
    padding-top: 8px;
    border-top: 1px solid var(--line-soft);
  }
  .open {
    font-family: var(--serif);
    font-style: italic;
    font-size: 14.5px;
    color: var(--akari);
    border-bottom: 1px solid color-mix(in oklch, var(--akari) 55%, transparent);
    padding: 0 0 1px;
  }
  .open:hover {
    color: var(--ink);
    border-bottom-color: var(--ink);
  }
  .ov:focus-visible,
  .pt:focus-visible,
  .mk:focus-visible,
  .open:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 2px;
  }
  :global(:is([data-platform='android'], [data-platform='ios'])) .ov,
  :global(:is([data-platform='android'], [data-platform='ios'])) .pt,
  :global(:is([data-platform='android'], [data-platform='ios'])) .mk,
  :global(:is([data-platform='android'], [data-platform='ios'])) .open,
  :global(:is([data-platform='android'], [data-platform='ios'])) .lf :global(.quiet-field) {
    min-height: 44px;
  }
  :global(:is([data-platform='android'], [data-platform='ios'])) .ov,
  :global(:is([data-platform='android'], [data-platform='ios'])) .mk,
  :global(:is([data-platform='android'], [data-platform='ios'])) .open {
    min-width: 44px;
  }
  @container plot (max-width: 1059px) {
    .split {
      display: grid;
      grid-template-columns: minmax(0, 1.05fr) minmax(0, 0.95fr);
      gap: 10px 20px;
      align-items: start;
    }
    .split > .sec {
      border-top: 0;
      padding-top: 0;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .ov {
      transition: none;
    }
  }
</style>
