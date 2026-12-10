<script lang="ts">
  import { t } from '../../i18n';
  import { addQueue } from '../../plan/adds';
  import type { BinderNode } from '../../ipc';
  import { characterEntries, planSections, type PlanSection, type SceneGroup } from '../../plan/steps';
  import { beatName, beatOf } from '../../plot/beats';
  import { dyeMap } from '../../plot/dyes';
  import { NO_PLOTLINE, rowsOf } from '../../plot/grid';
  import { povOptions, povPatch, povValue } from '../../plot/pov';
  import { sceneWhen } from '../plot/grid/labels';
  import { binder } from '../../stores/binder.svelte';
  import { codex } from '../../stores/codex.svelte';
  import { displayValue } from '../../stores/fields';
  import { plot } from '../../stores/plot.svelte';
  import { project } from '../../stores/project.svelte';
  import { ui } from '../../stores/ui.svelte';
  import Icon from '../ui/Icon.svelte';
  import AddInput from './AddInput.svelte';
  import LazySelect from './LazySelect.svelte';
  import PlanField from './PlanField.svelte';

  let { mode, ongo }: { mode: 'list' | 'notes'; ongo: (step: 6) => void } = $props();

  const uid = $props.id();
  const sections = $derived(planSections(binder.tree, project.info?.plot ?? null));
  const groups = $derived(sections.filter((g): g is SceneGroup => !g.planned));
  const scenes = $derived(groups.reduce((n, g) => n + g.scenes.length, 0));
  const chars = $derived(characterEntries(codex.entries));
  const plotlines = $derived(project.info?.plotlines ?? []);
  const known = $derived(new Set(plotlines.map((p) => p.id)));
  const dyes = $derived(dyeMap(plotlines));
  const structure = $derived(project.info?.plot.structure ?? null);

  function marks(node: BinderNode) {
    const rows = rowsOf(node, known).filter((r) => r !== NO_PLOTLINE);
    const beat = beatOf(node);
    const def = beat && structure ? structure.beats.find((b) => b.id === beat) : null;
    return {
      dots: rows.map((r, i) => ({ id: r, dye: dyes.get(r) ?? 'nezumi', echo: i > 0, name: plotlines.find((p) => p.id === r)?.name?.trim() || r })),
      beat: def && structure ? beatName(def, structure.template) : null,
      when: sceneWhen(displayValue(node.meta.story_date), displayValue(node.meta.story_sort)),
    };
  }

  function addInGrid(column: string) {
    plot.setOrder('manuscript');
    plot.stubAt = { column, row: plotlines[0]?.id ?? NO_PLOTLINE };
    ui.view = 'plot';
    ui.plotShowSeq++;
  }

  const sectionKey = (g: PlanSection) => (g.planned ? g.column : g.folder);
  function setPov(id: string, value: string) {
    const pov = povPatch(value);
    if (pov !== undefined) void binder.setMeta(id, { meta: { pov } });
  }

  async function rename(id: string, title: string): Promise<boolean> {
    if (!title) return true;
    await binder.rename(id, title);
    return binder.find(id)?.node.title === title;
  }

  const adds = addQueue();
  function addScene(folder: string, title: string) {
    void adds.run(() => binder.createWithMeta(folder, 'doc', title, null, { status: 'idea' }));
  }

  const groupTitle = (g: { loose: boolean; title: string | null }) => (g.loose ? t('plot.loose') : (g.title ?? ''));
</script>

{#if mode === 'notes' && !scenes}
  <div class="empty" data-testid="plan-empty" data-step="7">
    <p>{t('plan.empty.7')}</p>
    <button class="go" onclick={() => ongo(6)}>{t('plan.toStep6')}</button>
  </div>
{:else}
  {#each sections as g, i (sectionKey(g))}
    {@const partHead = !!g.kicker && (i === 0 || sections[i - 1].kicker !== g.kicker)}
    {#if g.planned}
      {#if mode === 'list'}
        <section class="group planned" data-testid="plan-planned-group" data-column={g.column} aria-labelledby="{uid}-{g.column}">
          {#if partHead}<div class="kicker">{g.kicker}</div>{/if}
          <div class="ph">
            <h3 class="gt" id="{uid}-{g.column}" data-testid="plan-scene-group-title"><span>{g.title?.trim() || t('plot.untitledColumn')}</span></h3>
            <span class="tag">{t('plan.plannedChapter')}</span>
          </div>
          <button
            class="jump"
            data-testid="plan-planned-add"
            aria-label={t('plan.addSceneIn', { title: g.title?.trim() || t('plot.untitledColumn') })}
            data-tip={t('plan.addSceneJumpTip', { title: g.title?.trim() || t('plot.untitledColumn') })}
            onclick={() => addInGrid(g.column)}><Icon name="plus" size={12} />{t('plan.addSceneJump')}</button
          >
        </section>
      {/if}
    {:else if mode === 'list' || g.scenes.length}
      <section class="group" data-testid="plan-scene-group" data-folder={g.folder} aria-labelledby="{uid}-{g.folder}">
        {#if partHead}<div class="kicker">{g.kicker}</div>{/if}
        <h3 class="gt" id="{uid}-{g.folder}" data-testid="plan-scene-group-title">{groupTitle(g)}</h3>
        <ul class="rows">
          {#each g.scenes as s (s.id)}
            {@const m = marks(s)}
            {#if mode === 'list'}
              {@const pov = povValue(s, chars)}
              <li class="scene" data-testid="plan-scene" data-id={s.id}>
                <PlanField class="st" testid="plan-scene-title" label={t('plan.sceneTitle')} value={s.title} oncommit={(text) => rename(s.id, text)} />
                <span class="marks grid" data-testid="plan-scene-marks">
                  <span class="dots">
                    {#each m.dots as d (d.id)}<i class="dot c-{d.dye}" class:echo={d.echo} data-plotline={d.id} role="img" aria-label={d.name}></i>{/each}
                  </span>
                  <span class="beat c-{m.dots[0]?.dye ?? 'nezumi'}" data-testid={m.beat ? 'plan-scene-beat' : undefined}>{#if m.beat}<i aria-hidden="true"></i><span class="bt">{m.beat}</span>{/if}</span>
                  <span class="when" class:sort={m.when.sort} data-testid={m.when.text ? 'plan-scene-when' : undefined}>{#if m.when.text}<span class="visually-hidden">{t('plan.when')}:{' '}</span>{m.when.text}{/if}</span>
                </span>
                <LazySelect
                  testid="plan-scene-pov"
                  label={t('plan.povOf', { title: s.title })}
                  value={pov.value}
                  shown={pov.label}
                  options={() => povOptions(pov, chars)}
                  onchange={(v) => setPov(s.id, v)}
                />
              </li>
            {:else}
              <li class="note" data-testid="plan-note" data-id={s.id}>
                <span class="ntop">
                  <span class="nt" id="{uid}-n-{s.id}" data-testid="plan-note-title">{s.title}</span>
                  <span class="marks">
                    {#if m.dots.length}
                      <span class="dots">
                        {#each m.dots as d (d.id)}<i class="dot c-{d.dye}" class:echo={d.echo} role="img" aria-label={d.name}></i>{/each}
                      </span>
                    {/if}
                    {#if m.beat}<span class="beat c-{m.dots[0]?.dye ?? 'nezumi'}"><i aria-hidden="true"></i>{m.beat}</span>{/if}
                    {#if m.when.text}<span class="when" class:sort={m.when.sort}><span class="visually-hidden">{t('plan.when')}:{' '}</span>{m.when.text}</span>{/if}
                  </span>
                </span>
                <PlanField
                  multiline
                  class="ns"
                  testid="plan-note-synopsis"
                  labelledby="{uid}-n-{s.id}"
                  placeholder={t('plan.notePlaceholder')}
                  value={s.synopsis}
                  oncommit={(text) => binder.setMeta(s.id, { synopsis: text || null })}
                />
              </li>
            {/if}
          {/each}
        </ul>
        {#if mode === 'list'}
          <AddInput testid="plan-scene-add" placeholder={t('plan.addScene')} label={t('plan.addSceneIn', { title: groupTitle(g) })} onadd={(title) => addScene(g.folder, title)} />
        {/if}
      </section>
    {/if}
  {/each}
{/if}

<style>
  .group {
    content-visibility: auto;
    contain-intrinsic-size: auto 320px;
    padding-bottom: 22px;
  }
  .kicker {
    font-size: 11px;
    letter-spacing: 0.09em;
    text-transform: uppercase;
    color: var(--ink-3);
  }
  .gt {
    margin: 2px 0 6px;
    font-family: var(--serif);
    font-weight: 400;
    font-size: 19px;
    color: var(--ink);
    overflow-wrap: anywhere;
  }
  .rows {
    list-style: none;
    margin: 0;
    padding: 0;
  }
  .scene {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto 120px;
    align-items: center;
    gap: 12px;
    border-bottom: 1px solid var(--line-soft);
  }
  .scene :global(.lazy) {
    width: 120px;
  }
  .scene :global(.lazy .trigger),
  .scene :global(.lazy .lazy-select) {
    width: 100%;
    justify-content: space-between;
  }
  .marks.grid {
    display: grid;
    grid-template-columns: 18px 136px 128px;
    gap: 10px;
  }
  .marks.grid .beat,
  .marks.grid .when {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .bt {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .scene :global(.pf.st) {
    font-size: 15px;
    margin-left: -8px;
  }
  .note {
    padding: 8px 0 10px;
    border-bottom: 1px solid var(--line-soft);
  }
  .ntop {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 4px 12px;
  }
  .marks {
    display: inline-flex;
    align-items: center;
    gap: 10px;
    min-width: 0;
    font-size: 11.5px;
    color: var(--ink-3);
    white-space: nowrap;
  }
  .dots {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    width: 18px;
    overflow: hidden;
  }
  .dot {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: var(--c);
  }
  .dot.echo {
    background: transparent;
    box-shadow: inset 0 0 0 1.25px var(--c);
  }
  .beat {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    font-size: 10.5px;
    letter-spacing: 0.06em;
    text-transform: uppercase;
    color: var(--ink-2);
  }
  .beat i {
    flex: none;
    width: 5px;
    height: 5px;
    transform: rotate(45deg);
    background: var(--c);
  }
  .when {
    font-variant-numeric: tabular-nums;
  }
  .when.sort {
    font-family: var(--serif);
    font-style: italic;
    color: var(--ink-3);
  }
  .planned .ph {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 12px;
    padding-bottom: 6px;
    border-bottom: 1px dashed var(--line-soft);
  }
  .planned .gt {
    font-style: italic;
    color: var(--ink-2);
  }
  .tag {
    font-size: 11px;
    letter-spacing: 0.09em;
    text-transform: uppercase;
    color: var(--ink-3);
  }
  .jump {
    display: flex;
    align-items: center;
    gap: 8px;
    margin-top: 6px;
    padding: 5px 8px;
    border-radius: var(--radius-btn);
    font-size: 14px;
    line-height: inherit;
    color: var(--ink-3);
    transition: color 0.2s;
  }
  .jump:hover {
    color: var(--ink);
  }
  .jump:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 2px;
  }
  :global(:is([data-platform='android'], [data-platform='ios'])) .jump {
    min-height: 44px;
  }
  @media (max-width: 760px) {
    .scene {
      grid-template-columns: minmax(0, 1fr) 120px;
    }
    .scene .marks {
      grid-column: 1 / -1;
      grid-row: 2;
      padding-bottom: 6px;
    }
  }
  .nt {
    display: block;
    font-size: 13px;
    color: var(--ink-2);
  }
  .note :global(.pf.ns) {
    font-family: var(--serif);
    font-size: 16px;
    line-height: 1.55;
    color: var(--ink-2);
    margin: 0 -8px;
    width: calc(100% + 16px);
  }
  .empty p {
    margin: 0 0 8px;
    font-family: var(--serif);
    font-style: italic;
    color: var(--ink-3);
  }
  .go {
    padding: 0 0 1px;
    font-family: var(--serif);
    font-style: italic;
    font-size: 15px;
    color: var(--akari);
    border-bottom: 1px solid color-mix(in oklch, var(--akari) 50%, transparent);
  }
  .go:hover {
    color: var(--ink);
    border-bottom-color: var(--ink);
  }
  .go:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 2px;
  }
</style>
