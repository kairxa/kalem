<script lang="ts" module>
  import type { JsonValue as Json } from '../../ipc';

  export type FieldKey = 'enter' | 'tab' | 'shift-tab' | 'escape';
  export type FieldCommit = Json | null | ((current: Json | undefined) => Json | null);
</script>

<script lang="ts">
  import { onDestroy, untrack } from 'svelte';
  import { isImeKey } from '../../editor/ime';
  import { t } from '../../i18n';
  import { formatIsoDate, formatSortKey, splitIso } from '../../i18n/dates';
  import type { FieldDef, JsonValue, PlotlineDef } from '../../ipc';
  import { fieldValueLabel } from '../../plot/beats';
  import { project } from '../../stores/project.svelte';
  import { codex } from '../../stores/codex.svelte';
  import { inputText, listValue, parseInput, sameValue, type Parsed } from '../../stores/fields';
  import DateInput from '../ui/DateInput.svelte';
  import Select from '../ui/Select.svelte';
  import type { SelectOption } from '../ui/select';
  import PlotlineChips from './PlotlineChips.svelte';

  let {
    def,
    value,
    plotlines = [],
    suggestions = [],
    inputId,
    label,
    labelledby,
    testid = 'inspector-input',
    autofocus = false,
    kept,
    onkeep,
    oncommit,
    onkey,
  }: {
    def: FieldDef;
    value: JsonValue | undefined;
    plotlines?: readonly PlotlineDef[];
    suggestions?: readonly string[];
    inputId: string;
    label?: string;
    labelledby?: string;
    testid?: string;
    autofocus?: boolean;
    kept?: string;
    onkeep?: (draft: string | null) => void;
    oncommit: (value: FieldCommit) => Promise<boolean> | void;
    onkey?: (key: FieldKey) => void;
  } = $props();

  const stored = $derived(inputText(def.type, value));
  const isDate = $derived(def.type === 'date');
  const storedIso = $derived(isDate && splitIso(stored) ? stored : null);
  const shown = $derived(storedIso ? (formatIsoDate(storedIso) ?? stored) : def.type === 'codex-ref' ? codex.refText(stored) : stored);
  const extraOption = $derived(def.type === 'choice' && stored && !def.options.includes(stored) ? stored : null);
  const choiceOptions = $derived<SelectOption[]>([
    { value: '', label: t('inspector.none') },
    ...(def.type === 'choice' ? def.options : []).map((o) => ({ value: o, label: fieldValueLabel(project.info?.plot.structure ?? null, def.key, o) })),
    ...(extraOption ? [{ value: extraOption, label: extraOption }] : []),
  ]);
  // svelte-ignore state_referenced_locally (read once: a handed-over draft)
  const handed = kept;
  let draft = $state(handed ?? '');
  const sortPreview = $derived(def.type === 'sort-key' ? formatSortKey(draft) : null);
  let editing = $state(false);
  let invalid = $state(handed !== undefined && !parseInput(untrack(() => def.type), handed).ok);
  let dirty = handed !== undefined;
  if (handed !== undefined) untrack(() => onkeep)?.(null);
  let pending = 0;
  let gone = false;
  let left = false;
  onDestroy(() => {
    gone = true;
    left = dirty;
    if (dirty) onkeep?.(draft);
  });
  let el = $state<HTMLInputElement>();

  $effect(() => {
    const s = shown;
    if (untrack(() => dirty)) return;
    draft = s;
    invalid = false;
  });

  let sel = $state<HTMLSpanElement>();
  $effect(() => {
    const target = el ?? sel?.querySelector<HTMLElement>('[role="combobox"]');
    if (autofocus && target) untrack(() => target.focus());
  });

  function commit(ready?: Parsed): boolean {
    if (!dirty) return true;
    const parsed = ready ?? parseInput(def.type, draft);
    if (!parsed.ok) {
      invalid = true;
      return false;
    }
    invalid = false;
    dirty = false;
    if (sameValue(parsed.value, value ?? null)) return true;
    const typed = draft;
    pending++;
    void Promise.resolve(oncommit(parsed.value)).then((ok) => {
      pending--;
      if (gone) {
        if (ok === false && !left) onkeep?.(typed);
        return;
      }
      if (ok === false) {
        dirty = true;
        draft = typed;
      } else if (!dirty && !editing) draft = shown;
    });
    return true;
  }

  function revert() {
    draft = shown;
    dirty = false;
    invalid = false;
  }

  function oninput(e: Event) {
    draft = (e.currentTarget as HTMLInputElement).value;
    dirty = true;
    if (invalid) invalid = parseInput(def.type, draft).ok === false;
  }

  function onpick(iso: string | null) {
    draft = iso ? (formatIsoDate(iso) ?? iso) : '';
    dirty = true;
    if (commit({ ok: true, value: iso })) onkey?.('enter');
  }

  function onkeydown(e: KeyboardEvent) {
    if (isImeKey(e)) return;
    if (e.key === 'Enter' && !e.shiftKey && !e.altKey) {
      e.preventDefault();
      if (commit()) onkey?.('enter');
    } else if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      revert();
      onkey?.('escape');
    } else if (e.key === 'Tab' && onkey) {
      e.preventDefault();
      if (commit()) onkey(e.shiftKey ? 'shift-tab' : 'tab');
    }
  }

  function onblur() {
    editing = false;
    if (commit() && !dirty && !pending) draft = shown;
  }

  function onchoice(next: string) {
    draft = next;
    dirty = true;
    commit();
  }

  function onChoiceKey(e: KeyboardEvent) {
    const trigger = e.currentTarget as HTMLElement;
    if (trigger.getAttribute('aria-expanded') !== 'true') {
      if (e.key === 'Escape' || (onkey && (e.key === 'Enter' || e.key === 'Tab'))) onkeydown(e);
      return;
    }
    if (e.key === 'Tab' && onkey) {
      const at = document.getElementById(trigger.getAttribute('aria-activedescendant') ?? '');
      const next = at && !at.getAttribute('aria-disabled') ? at.dataset.value : undefined;
      if (next !== undefined && next !== draft) {
        draft = next;
        dirty = true;
      }
      onkeydown(e);
    }
  }

  function togglePlotline(id: string) {
    void oncommit((current) => {
      const now = listValue(current);
      const next = now.includes(id) ? now.filter((x) => x !== id) : [...now, id];
      return next.length ? next : null;
    });
  }
</script>

{#if def.type === 'plotlines'}
  <PlotlineChips {plotlines} value={listValue(value)} {label} {labelledby} testid={testid ? 'inspector-plotline' : ''} ontoggle={togglePlotline} {onkey} />
{:else if def.type === 'choice'}
  <span class="sel" bind:this={sel}>
    <Select
      id={inputId}
      class="ctl choice"
      width="auto"
      testid={testid || undefined}
      {label}
      value={draft}
      options={choiceOptions}
      onfocus={() => (editing = true)}
      {onblur}
      onchange={onchoice}
      onkeydown={onChoiceKey}
    />
  </span>
{:else if isDate}
  <DateInput
    value={draft}
    iso={storedIso}
    {inputId}
    {testid}
    {label}
    {invalid}
    {autofocus}
    describedby={invalid ? `${inputId}-err` : undefined}
    placeholder={editing ? t('date.placeholder') : t('inspector.empty')}
    onfocus={() => (editing = true)}
    {onblur}
    {oninput}
    {onkeydown}
    {onpick}
  />
  {#if invalid}
    <span class="err" id="{inputId}-err" aria-live="polite" data-testid="inspector-error">{t('date.invalid')}</span>
  {/if}
{:else}
  <span class="box">
    <input
      id={inputId}
      class="ctl"
      class:invalid
      bind:this={el}
      type="text"
      inputmode={def.type === 'number' ? 'decimal' : undefined}
      list={suggestions.length ? `${inputId}-list` : undefined}
      placeholder={t('inspector.empty')}
      autocomplete="off"
      spellcheck="false"
      data-testid={testid || undefined}
      aria-label={label}
      aria-invalid={invalid || undefined}
      aria-describedby={invalid ? `${inputId}-err` : undefined}
      value={draft}
      onfocus={() => (editing = true)}
      {onblur}
      {oninput}
      {onkeydown}
    />
  </span>
  {#if suggestions.length}
    <datalist id="{inputId}-list">
      {#each suggestions as s (s)}
        <option value={s}></option>
      {/each}
    </datalist>
  {/if}
  {#if sortPreview}
    <span class="sort-preview" data-testid="inspector-sort-preview">{sortPreview}</span>
  {/if}
  {#if invalid}
    <span class="err" id="{inputId}-err" aria-live="polite" data-testid="inspector-error">
      {t('inspector.invalidNumber')}
    </span>
  {/if}
{/if}

<style>
  .ctl {
    min-width: 0;
    height: 26px;
    padding: 0 6px;
    margin: 0 -6px;
    width: calc(100% + 12px);
    background: transparent;
    border: 1px solid transparent;
    border-radius: 4px;
    color: var(--ink-2);
    font-size: 14px;
    outline: none;
    transition:
      border-color 0.2s,
      background-color 0.2s;
  }
  .ctl::placeholder {
    color: var(--ink-3);
  }
  .ctl:hover {
    border-color: var(--line-soft);
  }
  .ctl:focus {
    border-color: color-mix(in oklch, var(--akari) 55%, transparent);
    box-shadow: 0 0 0 calc(var(--focus-ring-width, 1px) - 1px) var(--focus-ring);
    background: var(--bg);
    color: var(--ink);
  }
  .ctl.invalid {
    border-color: color-mix(in oklch, var(--shu) 70%, transparent);
  }
  .sort-preview {
    display: block;
    margin-top: 2px;
    font-size: 11.5px;
    color: var(--ink-3);
    font-variant-numeric: tabular-nums;
  }
  .box,
  .sel {
    position: relative;
    display: block;
  }
  .sel {
    display: inline-block;
    max-width: 100%;
  }
  .sel :global(.ctl.choice) {
    display: inline-flex;
    height: 26px;
    width: auto;
    min-width: 4ch;
    max-width: calc(100% + 12px);
    margin: 0 -6px;
    padding: 0 20px 0 6px;
    background: transparent;
    border: 1px solid transparent;
    border-radius: 4px;
    color: var(--ink-2);
    font-size: 14px;
    line-height: normal;
    outline: none;
    cursor: pointer;
    transition:
      border-color 0.2s,
      background-color 0.2s;
  }
  .sel :global(.ctl.choice:hover) {
    border-color: var(--line-soft);
  }
  .sel :global(.ctl.choice:focus) {
    border-color: color-mix(in oklch, var(--akari) 55%, transparent);
    box-shadow: 0 0 0 calc(var(--focus-ring-width, 1px) - 1px) var(--focus-ring);
    background: var(--bg);
    color: var(--ink);
  }
  .sel :global(.ctl.choice .chev) {
    display: none;
  }
  .sel::after {
    content: '';
    position: absolute;
    right: 2px;
    top: 50%;
    width: 5px;
    height: 5px;
    margin-top: -4px;
    border: solid var(--ink-3);
    border-width: 0 1px 1px 0;
    transform: rotate(45deg);
    opacity: 0;
    pointer-events: none;
    transition: opacity 0.2s;
  }
  .sel:hover::after,
  .sel:focus-within::after {
    opacity: 1;
  }
  .err {
    display: block;
    margin-top: 2px;
    font-size: 12px;
    color: var(--shu);
  }
  @media (prefers-reduced-motion: reduce) {
    .sel::after,
    .ctl,
    .sel :global(.ctl.choice) {
      transition: none;
    }
  }
</style>
