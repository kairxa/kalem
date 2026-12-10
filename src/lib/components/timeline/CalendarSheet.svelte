<script lang="ts">
  import { onMount } from 'svelte';
  import { t } from '../../i18n';
  import { ipc } from '../../ipc';
  import type { CalendarConfig } from '../../ipc/types/CalendarConfig';
  import type { CalendarSystem } from '../../ipc/types/CalendarSystem';
  import type { CustomCalendar } from '../../ipc/types/CustomCalendar';
  import type { TimelineSnapshot } from '../../ipc/types/TimelineSnapshot';
  import { timeline } from '../../stores/timeline.svelte';
  import { reason, systemName, SYSTEMS } from '../../timeline/text';
  import Icon from '../ui/Icon.svelte';
  import Select from '../ui/Select.svelte';
  import { sheetKeys, viewModal } from '../ui/sheet';

  interface Props {
    snap: TimelineSnapshot;
    onclose: () => void;
  }
  let { snap, onclose }: Props = $props();

  const uid = $props.id();
  const blankCustom = (): CustomCalendar => ({ name: '', epoch: '0001-01-01', months: [{ name: '', days: 30 }], eras: [], leap: null, weekdays: [], hours_per_day: 24 });
  // svelte-ignore state_referenced_locally (a draft copied once, when the sheet opens)
  const start = snap.calendar;
  // svelte-ignore state_referenced_locally
  const startSecond = snap.secondary;
  let system = $state<CalendarSystem>(start.system);
  // svelte-ignore state_referenced_locally
  let anchor = $state(start.anchor ?? (snap.items[0]?.when.replace(/^~/, '').slice(0, 10) || '0001-01-01'));
  let custom = $state<CustomCalendar>(start.custom ? $state.snapshot(start.custom) : blankCustom());
  let weekdays = $state((start.custom?.weekdays ?? []).join(', '));
  let second = $state<CalendarSystem | 'none'>(startSecond?.system ?? 'none');
  let presets = $state<CustomCalendar[]>([]);
  let preview = $state<string[]>([]);
  let problem = $state<string | null>(null);
  let saving = $state(false);
  let sheet = $state<HTMLElement | null>(null);
  let timer: ReturnType<typeof setTimeout> | undefined;

  const samples = $derived(
    [...new Set(snap.items.filter((i) => i.start.precision !== 'era').map((i) => i.when.replace(/^~/, '')))].slice(0, 3),
  );
  const draft = $derived<CalendarConfig>({
    system,
    anchor: system === 'relative' ? anchor.trim() || null : null,
    custom:
      system === 'custom'
        ? {
            ...custom,
            weekdays: weekdays
              .split(',')
              .map((w) => w.trim())
              .filter(Boolean),
          }
        : null,
  });
  const secondDraft = $derived<CalendarConfig | null>(second === 'none' ? null : { system: second, anchor: second === 'relative' ? anchor.trim() || null : null, custom: null });

  onMount(() => {
    const opener = document.activeElement as HTMLElement | null;
    sheet?.querySelector<HTMLElement>('[role="radio"][aria-checked="true"]')?.focus();
    void ipc.timelinePresets().then(
      (p) => {
        presets = p;
        if (!start.custom && p[0]) usePreset(p[0]);
      },
      () => {},
    );
    return () => {
      clearTimeout(timer);
      const lost = !document.activeElement || document.activeElement === document.body;
      if (lost && opener?.isConnected) opener.focus();
    };
  });

  $effect(() => {
    const cal = $state.snapshot(draft) as CalendarConfig;
    const whens = samples.length ? samples : ['1989-08-14'];
    clearTimeout(timer);
    timer = setTimeout(async () => {
      try {
        preview = await ipc.timelineFormat(cal, whens);
        problem = null;
      } catch (e) {
        preview = [];
        problem = reason(e);
      }
    }, 180);
  });

  function radioKeys(e: KeyboardEvent, list: readonly string[], current: string, set: (v: string) => void) {
    const i = list.indexOf(current);
    const step = e.key === 'ArrowDown' || e.key === 'ArrowRight' ? 1 : e.key === 'ArrowUp' || e.key === 'ArrowLeft' ? -1 : 0;
    if (!step) return;
    e.preventDefault();
    const next = list[(i + step + list.length) % list.length];
    set(next);
    queueMicrotask(() => (e.currentTarget as HTMLElement | null)?.parentElement?.querySelector<HTMLElement>(`[data-value="${next}"]`)?.focus());
  }

  function usePreset(p: CustomCalendar) {
    custom = $state.snapshot(p) as CustomCalendar;
    weekdays = p.weekdays.join(', ');
  }

  async function save() {
    if (problem) return;
    saving = true;
    const ok = await timeline.setCalendar($state.snapshot(draft) as CalendarConfig, secondDraft ? ($state.snapshot(secondDraft) as CalendarConfig) : null);
    saving = false;
    if (ok) onclose();
  }

  const secondChoices = $derived(['none', ...SYSTEMS.filter((s) => s !== 'custom' && s !== system)] as (CalendarSystem | 'none')[]);
  const monthOptions = $derived(custom.months.map((m, i) => ({ value: String(i), label: m.name.trim() || t('timeline.sheet.monthN', { n: i + 1 }) })));
</script>

<div class="scrim" role="presentation" onclick={onclose}></div>
<div
  class="sheet"
  role="dialog"
  aria-modal="true"
  aria-labelledby="{uid}-title"
  tabindex="-1"
  data-chrome="sheet"
  data-testid="timeline-calendar-sheet"
  bind:this={sheet}
  {@attach viewModal}
  onkeydown={(e) => sheetKeys(e, sheet, onclose)}
>
  <div class="sheet-head">
    <h2 id="{uid}-title">{t('timeline.sheet.title')}</h2>
    <button type="button" class="close" data-testid="timeline-cal-close" onclick={onclose}><span class="x" aria-hidden="true">×</span>{t('timeline.guide.close')} <kbd>{t('timeline.key.esc')}</kbd></button>
  </div>
  <div class="sheet-body">
  <p class="reassure">{t('timeline.sheet.reassure')}</p>

  <h3 class="lab" id="{uid}-p">{t('timeline.sheet.primary')}</h3>
  <div class="radios" role="radiogroup" aria-labelledby="{uid}-p">
    {#each SYSTEMS as s (s)}
      <button
        type="button"
        role="radio"
        class="radio"
        aria-checked={system === s}
        tabindex={system === s ? 0 : -1}
        data-value={s}
        data-testid="timeline-cal-{s}"
        onclick={() => (system = s)}
        onkeydown={(e) => radioKeys(e, SYSTEMS, system, (v) => (system = v as CalendarSystem))}
      >
        <span class="dot" aria-hidden="true"></span>{systemName(s)}
      </button>
    {/each}
  </div>

  <h3 class="lab" id="{uid}-s">{t('timeline.sheet.second')}</h3>
  <div class="radios" role="radiogroup" aria-labelledby="{uid}-s">
    {#each secondChoices as s (s)}
      <button
        type="button"
        role="radio"
        class="radio"
        aria-checked={second === s}
        tabindex={second === s ? 0 : -1}
        data-value={s}
        data-testid="timeline-second-{s}"
        onclick={() => (second = s)}
        onkeydown={(e) => radioKeys(e, secondChoices, second, (v) => (second = v as CalendarSystem | 'none'))}
      >
        <span class="dot" aria-hidden="true"></span>{s === 'none' ? t('timeline.cal.none') : systemName(s)}
      </button>
    {/each}
  </div>
  <p class="note">{t('timeline.sheet.secondNote')}</p>


  {#if system === 'relative'}
    <div class="field">
      <label for="{uid}-anchor">{t('timeline.sheet.anchor')}</label>
      <input id="{uid}-anchor" type="text" class="mono" data-testid="timeline-cal-anchor" bind:value={anchor} />
      <small>{t('timeline.sheet.anchorHint')}</small>
    </div>
  {/if}

  {#if system === 'custom'}
    <section class="builder" aria-labelledby="{uid}-b" data-testid="timeline-builder">
      <h3 class="lab" id="{uid}-b">{t('timeline.sheet.builder')}</h3>
      <div class="presets" role="group" aria-label={t('timeline.sheet.presets')}>
        <span class="mini">{t('timeline.sheet.presets')}</span>
        {#each presets as p (p.name)}
          <button type="button" class="link" data-testid="timeline-preset" onclick={() => usePreset(p)}>{p.name}</button>
        {/each}
      </div>
      <div class="grid2">
        <div class="field">
          <label for="{uid}-name">{t('timeline.sheet.name')}</label>
          <input id="{uid}-name" type="text" data-testid="timeline-custom-name" bind:value={custom.name} />
        </div>
        <div class="field">
          <label for="{uid}-epoch">{t('timeline.sheet.epoch')}</label>
          <input id="{uid}-epoch" type="text" class="mono" bind:value={custom.epoch} />
        </div>
        <div class="field">
          <label for="{uid}-hours">{t('timeline.sheet.hours')}</label>
          <input id="{uid}-hours" type="number" min="1" max="99" bind:value={custom.hours_per_day} />
        </div>
        <div class="field wide">
          <label for="{uid}-week">{t('timeline.sheet.weekdays')}</label>
          <input id="{uid}-week" type="text" bind:value={weekdays} placeholder={t('timeline.sheet.weekdaysHint')} />
        </div>
      </div>

      <h4 class="mini" id="{uid}-m">{t('timeline.sheet.months')}</h4>
      <div class="rows months" role="group" aria-labelledby="{uid}-m">
        {#each custom.months as m, i (i)}
          <div class="row">
            <input type="text" aria-label={t('timeline.sheet.monthName', { n: i + 1 })} data-testid="timeline-month-name" bind:value={m.name} />
            <input type="number" min="1" max="400" class="num" aria-label={t('timeline.sheet.monthDays', { n: i + 1 })} bind:value={m.days} />
            <button type="button" class="rm" aria-label={t('timeline.sheet.remove', { n: i + 1 })} disabled={custom.months.length < 2} onclick={() => custom.months.splice(i, 1)}><Icon name="close" size={12} /></button>
          </div>
        {/each}
      </div>
      <button type="button" class="add" data-testid="timeline-month-add" onclick={() => custom.months.push({ name: '', days: 30 })}><Icon name="plus" size={12} />{t('timeline.sheet.addMonth')}</button>

      <h4 class="mini" id="{uid}-e">{t('timeline.sheet.eras')}</h4>
      <div class="rows" role="group" aria-labelledby="{uid}-e">
        {#each custom.eras as e, i (i)}
          <div class="row era">
            <input type="text" aria-label={t('timeline.sheet.eraName', { n: i + 1 })} bind:value={e.name} />
            <input type="text" class="abbr" aria-label={t('timeline.sheet.eraAbbr', { n: i + 1 })} bind:value={e.abbr} />
            <input type="number" class="num" aria-label={t('timeline.sheet.eraStart', { n: i + 1 })} bind:value={e.start_year} />
            <label class="tiny"><input type="checkbox" bind:checked={e.negative} />{t('timeline.sheet.backward')}</label>
            <button type="button" class="rm" aria-label={t('timeline.sheet.removeEra', { n: i + 1 })} onclick={() => custom.eras.splice(i, 1)}><Icon name="close" size={12} /></button>
          </div>
        {/each}
      </div>
      <button type="button" class="add" onclick={() => custom.eras.push({ name: '', abbr: '', start_year: 1, negative: false })}><Icon name="plus" size={12} />{t('timeline.sheet.addEra')}</button>

      <label class="tiny leap"><input type="checkbox" checked={!!custom.leap} onchange={(e) => (custom.leap = e.currentTarget.checked ? { every_n_years: 4, month_index: 0, extra_days: 1 } : null)} />{t('timeline.sheet.leap')}</label>
      {#if custom.leap}
        <div class="grid3">
          <div class="field">
            <label for="{uid}-every">{t('timeline.sheet.every')}</label>
            <input id="{uid}-every" type="number" min="1" bind:value={custom.leap.every_n_years} />
          </div>
          <div class="field">
            <span class="flab" id="{uid}-lm">{t('timeline.sheet.leapMonth')}</span>
            <Select labelledby="{uid}-lm" width="full" value={String(custom.leap.month_index)} options={monthOptions} onchange={(v) => custom.leap && (custom.leap.month_index = Number(v))} />
          </div>
          <div class="field">
            <label for="{uid}-extra">{t('timeline.sheet.extra')}</label>
            <input id="{uid}-extra" type="number" min="1" bind:value={custom.leap.extra_days} />
          </div>
        </div>
      {/if}
    </section>
  {/if}

  </div>
  <div class="sheet-foot">
    <div class="preview" role="status" data-testid="timeline-cal-preview">
      <span class="mini">{t('timeline.sheet.preview')}</span>
      {#if problem}
        <p class="bad">{problem}</p>
      {:else if preview.length}
        <p><span class="iso">{samples[0] ?? '1989-08-14'}</span> <span aria-hidden="true">→</span> {preview[0]}</p>
      {/if}
    </div>
    <div class="sheet-actions">
      <button type="button" class="btn-cancel" data-testid="timeline-cal-cancel" onclick={onclose}>{t('timeline.sheet.cancel')}</button>
      <button type="button" class="btn-action" data-testid="timeline-cal-save" disabled={saving || !!problem} onclick={() => void save()}>{t('timeline.sheet.save')}</button>
    </div>
  </div>
</div>

<style>
  .scrim {
    position: fixed;
    inset: var(--titlebar-h) 0 0 0;
    background: color-mix(in oklab, var(--bg) 60%, transparent);
    z-index: 40;
  }
  .sheet {
    position: fixed;
    top: var(--titlebar-h);
    right: 0;
    bottom: 0;
    width: min(500px, 100vw);
    display: flex;
    flex-direction: column;
    overflow: hidden;
    background: var(--bg-drawer);
    border-left: 1px solid var(--line-soft);
    box-shadow: -12px 0 32px -24px var(--shadow);
    z-index: 41;
  }
  .sheet-head {
    flex: none;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    margin: 0 22px;
    padding: 12px 0 8px;
    border-bottom: 1px solid var(--line-soft);
  }
  .sheet-body {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    overscroll-behavior: contain;
    padding: 0 22px 20px;
  }
  .sheet-foot {
    flex: none;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    flex-wrap: wrap;
    min-height: 56px;
    padding: 10px 22px 12px;
    border-top: 1px solid var(--line-soft);
    background: var(--bg-drawer);
  }
  .close {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 6px;
    font-size: 13px;
    min-width: 32px;
    min-height: 32px;
    padding: 0 4px;
    color: var(--ink-2);
    border-radius: var(--radius-btn);
  }
  .close:hover {
    color: var(--ink);
    background: var(--bg-raise);
  }
  .close .x {
    font-size: 18px;
    line-height: 1;
  }
  kbd {
    font-family: 'IBM Plex Mono', ui-monospace, monospace;
    font-size: 11px;
    color: var(--ink-2);
    padding: 1px 5px;
    border: 1px solid var(--line);
    border-radius: 3px;
  }
  :global(:is([data-platform='android'], [data-platform='ios'])) .close {
    min-width: 44px;
    min-height: 44px;
  }
  :global(:is([data-platform='android'], [data-platform='ios'])) .sheet {
    top: 0;
  }
  h2 {
    margin: 0;
    font-family: var(--serif);
    font-weight: 400;
    font-size: 21px;
    color: var(--ink);
  }
  .reassure,
  .note {
    margin: 10px 0 4px;
    font-family: var(--serif);
    font-style: italic;
    font-size: 13px;
    line-height: 1.5;
    color: var(--ink-2);
  }
  .note {
    color: var(--ink-3);
    font-size: 12.5px;
  }
  .lab,
  .mini,
  .field label,
  .flab {
    margin: 0;
    font-weight: 400;
    font-size: 11px;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: var(--ink-3);
  }
  .lab {
    margin-top: 16px;
  }
  .mini {
    display: block;
    margin-top: 10px;
  }
  .radios {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(150px, 1fr));
    gap: 2px 12px;
    margin-top: 6px;
  }
  .radio {
    display: flex;
    align-items: center;
    gap: 8px;
    min-height: 32px;
    padding: 2px 4px;
    font-size: 13.5px;
    color: var(--ink-2);
    text-align: left;
    border-radius: var(--radius-sm);
  }
  .radio:hover {
    background: var(--bg-raise);
    color: var(--ink);
  }
  .radio .dot {
    width: 11px;
    height: 11px;
    border-radius: 50%;
    border: 1.2px solid var(--ink-3);
    flex: none;
  }
  .radio[aria-checked='true'] {
    color: var(--ink);
  }
  .radio[aria-checked='true'] .dot {
    border-color: var(--akari);
    background: radial-gradient(circle, var(--akari) 0 3px, transparent 3.5px);
  }
  .field {
    display: flex;
    flex-direction: column;
    gap: 3px;
    margin-top: 8px;
    min-width: 0;
  }
  .field small {
    font-size: 11.5px;
    color: var(--ink-3);
  }
  input[type='text'],
  input[type='number'] {
    min-width: 0;
    min-height: 30px;
    padding: 3px 1px;
    border: 0;
    border-bottom: 1px solid var(--line);
    border-radius: 0;
    background: transparent;
    color: var(--ink);
    font-size: 13.5px;
  }
  input:focus {
    outline: none;
    border-bottom-color: var(--akari);
  }
  .mono {
    font-family: 'IBM Plex Mono', ui-monospace, monospace;
    font-size: 12.5px;
  }
  .builder {
    margin-top: 10px;
    padding: 4px 12px 12px;
    border: 1px solid color-mix(in oklch, var(--fuji) 55%, transparent);
    border-radius: 3px;
    background: color-mix(in oklab, var(--bg-rail) 50%, transparent);
  }
  .presets {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 4px 14px;
  }
  .presets .mini {
    margin: 0;
  }
  .link {
    min-height: 28px;
    font-size: 13px;
    color: var(--ink-2);
    border-bottom: 1px solid var(--line);
  }
  .link:hover {
    color: var(--akari);
    border-bottom-color: var(--akari);
  }
  .grid2,
  .grid3 {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 0 12px;
  }
  .field.wide {
    grid-column: 1 / -1;
  }
  .grid3 {
    grid-template-columns: 1fr 1.4fr 1fr;
  }
  .rows {
    display: flex;
    flex-direction: column;
    gap: 4px;
    margin-top: 4px;
  }
  .rows.months {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 2px 14px;
    max-height: 196px;
    overflow-y: auto;
    overscroll-behavior: contain;
    padding-right: 4px;
    scrollbar-width: thin;
  }
  .row {
    display: grid;
    grid-template-columns: minmax(0, 1fr) 46px 28px;
    gap: 6px;
    align-items: center;
  }
  .row.era {
    grid-template-columns: minmax(0, 1fr) 56px 68px auto 30px;
  }
  .rm {
    width: 28px;
    height: 28px;
    display: grid;
    place-items: center;
    color: var(--ink-3);
    border-radius: var(--radius-btn);
  }
  .rm:hover:not(:disabled) {
    background: var(--bg-raise);
    color: var(--ink);
  }
  .rm:disabled {
    opacity: 0.35;
  }
  .add {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    min-height: 30px;
    margin-top: 4px;
    font-size: 13px;
    color: var(--ink-2);
  }
  .add:hover {
    color: var(--akari);
  }
  .tiny {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    min-height: 30px;
    font-size: 12.5px;
    color: var(--ink-2);
  }
  .tiny input {
    accent-color: var(--akari);
  }
  .leap {
    margin-top: 10px;
  }
  .preview {
    flex: 1 1 100%;
    min-width: 0;
  }
  .preview .mini {
    margin: 0 0 2px;
    font-size: 10px;
  }
  .preview p {
    margin: 0;
    font-family: var(--serif);
    font-size: 13.5px;
    color: var(--ink);
    overflow-wrap: anywhere;
  }
  .preview .iso {
    font-family: 'IBM Plex Mono', ui-monospace, monospace;
    font-size: 11.5px;
    color: var(--ink-3);
  }
  .preview .bad {
    color: var(--shu);
    font-style: italic;
  }
  .sheet-actions {
    display: flex;
    justify-content: flex-end;
    gap: 10px;
    margin-left: auto;
  }
</style>
