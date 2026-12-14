<script lang="ts">
  import { tick } from 'svelte';
  import { t, type MessageKey } from '../../i18n';
  import type { Commonness, CultureInfo, GenderFilter } from '../../ipc';
  import type { NamesFilterSetting } from '../../stores/settings.svelte';
  import { ui } from '../../stores/ui.svelte';
  import Icon from '../ui/Icon.svelte';
  import { cultureName } from './names';

  let {
    cultures,
    filter,
    canMix,
    onSetFilter,
    onToggleCulture,
  }: {
    cultures: readonly CultureInfo[];
    filter: NamesFilterSetting;
    canMix: boolean;
    onSetFilter: (patch: Partial<NamesFilterSetting>) => void;
    onToggleCulture: (code: string) => void;
  } = $props();

  const uid = $props.id();
  const GENDERS: [GenderFilter, MessageKey][] = [
    ['any', 'names.gender.any'],
    ['m', 'names.gender.m'],
    ['f', 'names.gender.f'],
  ];
  const COMMON: [Commonness, MessageKey][] = [
    ['common', 'names.common.common'],
    ['any', 'names.common.any'],
    ['rare', 'names.common.rare'],
  ];

  let culturesOpen = $state(false);
  let filtersOpen = $state(false);
  let query = $state('');
  let culturesWrap = $state<HTMLElement>();
  let filtersWrap = $state<HTMLElement>();
  let culturesBtn = $state<HTMLButtonElement>();
  let filtersBtn = $state<HTMLButtonElement>();
  let searchEl = $state<HTMLInputElement>();

  const selectedCultures = $derived(
    filter.cultures
      .map((code) => cultures.find((c) => c.code === code))
      .filter((c): c is CultureInfo => !!c),
  );
  const filteredCultures = $derived.by(() => {
    const q = query.trim().toLowerCase();
    if (!q) return cultures;
    return cultures.filter((c) => {
      const label = cultureName(c.code, c.name).toLowerCase();
      return label.includes(q) || c.name.toLowerCase().includes(q) || c.code.toLowerCase().includes(q);
    });
  });
  const activeFilterCount = $derived(
    (filter.gender !== 'any' ? 1 : 0) + (filter.commonness !== 'any' ? 1 : 0) + (filter.mix && canMix ? 1 : 0),
  );
  const culturesLabel = $derived(
    filter.cultures.length === 0
      ? t('names.cultures')
      : t('names.culturesCount', { n: filter.cultures.length }),
  );

  function closeAll(restore: 'cultures' | 'filters' | null = null) {
    culturesOpen = false;
    filtersOpen = false;
    query = '';
    if (restore === 'cultures') culturesBtn?.focus();
    else if (restore === 'filters') filtersBtn?.focus();
  }

  async function toggleCultures() {
    const next = !culturesOpen;
    filtersOpen = false;
    culturesOpen = next;
    query = '';
    if (next) {
      await tick();
      searchEl?.focus();
    }
  }

  function toggleFilters() {
    const next = !filtersOpen;
    culturesOpen = false;
    query = '';
    filtersOpen = next;
  }

  $effect(() => {
    if (!culturesOpen && !filtersOpen) return;
    const onPointerDown = (e: PointerEvent) => {
      const target = e.target as Node | null;
      if (culturesOpen && culturesWrap?.contains(target)) return;
      if (filtersOpen && filtersWrap?.contains(target)) return;
      closeAll();
    };
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key !== 'Escape' || e.defaultPrevented || e.isComposing || e.keyCode === 229 || ui.modalOpen()) return;
      e.preventDefault();
      e.stopPropagation();
      closeAll(culturesOpen ? 'cultures' : 'filters');
    };
    document.addEventListener('pointerdown', onPointerDown, true);
    document.addEventListener('keydown', onKeyDown, true);
    return () => {
      document.removeEventListener('pointerdown', onPointerDown, true);
      document.removeEventListener('keydown', onKeyDown, true);
    };
  });
  function onAnchorFocusOut(which: 'cultures' | 'filters', e: FocusEvent) {
    const next = e.relatedTarget as Node | null;
    const host = which === 'cultures' ? culturesWrap : filtersWrap;
    if (!next || host?.contains(next)) return;
    if (which === 'cultures' && culturesOpen) {
      culturesOpen = false;
      query = '';
    } else if (which === 'filters' && filtersOpen) {
      filtersOpen = false;
    }
  }
</script>

<div class="filters">
  <div class="bar">
    <div class="anchor" bind:this={culturesWrap} onfocusout={(e) => onAnchorFocusOut('cultures', e)}>
      <button
        bind:this={culturesBtn}
        type="button"
        class="trigger"
        class:active={filter.cultures.length > 0}
        data-testid="names-cultures-toggle"
        aria-expanded={culturesOpen}
        aria-controls="{uid}-cultures-pop"
        onclick={() => void toggleCultures()}
      >
        <span>{culturesLabel}</span>
        <Icon name="chev" size={9} class="chev" />
      </button>
      {#if culturesOpen}
        <div class="pop cultures-pop" id="{uid}-cultures-pop" data-testid="names-cultures-popover" data-chrome="popover">
          <input
            bind:this={searchEl}
            type="search"
            class="search"
            data-testid="names-culture-search"
            aria-label={t('names.cultureSearch')}
            placeholder={t('names.cultureSearch')}
            bind:value={query}
          />
          <div class="culture-list" role="group" aria-label={t('names.cultures')}>
            <button
              type="button"
              class="pop-chip"
              data-testid="names-culture-all"
              aria-pressed={filter.cultures.length === 0}
              onclick={() => onSetFilter({ cultures: [] })}
            >
              {t('codex.allKinds')}
            </button>
            {#each filteredCultures as c (c.code)}
              <button
                type="button"
                class="pop-chip"
                data-testid="names-culture"
                data-culture={c.code}
                aria-pressed={filter.cultures.includes(c.code)}
                onclick={() => onToggleCulture(c.code)}
              >
                {cultureName(c.code, c.name)}
              </button>
            {:else}
              <p class="empty-msg">{t('names.cultureNone')}</p>
            {/each}
          </div>
        </div>
      {/if}
    </div>

    <div class="anchor" bind:this={filtersWrap} onfocusout={(e) => onAnchorFocusOut('filters', e)}>
      <button
        bind:this={filtersBtn}
        type="button"
        class="trigger"
        class:active={activeFilterCount > 0}
        data-testid="names-filters-toggle"
        aria-expanded={filtersOpen}
        aria-controls="{uid}-filters-pop"
        onclick={toggleFilters}
      >
        <span>{t('names.filters')}</span>
        {#if activeFilterCount > 0}
          <span class="badge" data-testid="names-filters-count">{activeFilterCount}</span>
        {/if}
        <Icon name="chev" size={9} class="chev" />
      </button>
      {#if filtersOpen}
        <div class="pop filters-pop" id="{uid}-filters-pop" data-testid="names-filters-popover" data-chrome="popover">
          <fieldset class="radios" data-testid="names-gender">
            <legend class="group-lbl">{t('names.gender')}</legend>
            <div class="opts">
              {#each GENDERS as [value, key] (value)}
                <label class="opt">
                  <input type="radio" name="{uid}-g" {value} checked={filter.gender === value} onchange={() => onSetFilter({ gender: value })} />
                  <span>{t(key)}</span>
                </label>
              {/each}
            </div>
          </fieldset>
          <fieldset class="radios" data-testid="names-commonness">
            <legend class="group-lbl">{t('names.commonLabel')}</legend>
            <div class="opts">
              {#each COMMON as [value, key] (value)}
                <label class="opt">
                  <input type="radio" name="{uid}-c" {value} checked={filter.commonness === value} onchange={() => onSetFilter({ commonness: value })} />
                  <span>{t(key)}</span>
                </label>
              {/each}
            </div>
          </fieldset>
          <div class="mix-row">
            <button
              type="button"
              class="pop-chip mix"
              data-testid="names-mix"
              aria-pressed={filter.mix && canMix}
              disabled={!canMix}
              title={canMix ? t('names.mixHint') : t('names.mixOff')}
              onclick={() => onSetFilter({ mix: !filter.mix })}
            >{t('names.mix')}</button>
          </div>
        </div>
      {/if}
    </div>

    {#if selectedCultures.length || activeFilterCount > 0}
      <div class="active-pills" data-testid="names-active-pills">
        {#each selectedCultures as c (c.code)}
          {@const label = cultureName(c.code, c.name)}
          <button
            type="button"
            class="pill"
            data-testid="names-active-culture"
            data-culture={c.code}
            aria-label={t('names.removeCulture', { name: label })}
            onclick={() => onToggleCulture(c.code)}
          >
            <span>{label}</span>
            <span class="x" aria-hidden="true">×</span>
          </button>
        {/each}
        {#if filter.gender !== 'any'}
          <button type="button" class="pill" data-testid="names-active-gender" onclick={() => onSetFilter({ gender: 'any' })}>
            <span>{t(`names.gender.${filter.gender}` as MessageKey)}</span>
            <span class="x" aria-hidden="true">×</span>
          </button>
        {/if}
        {#if filter.commonness !== 'any'}
          <button type="button" class="pill" data-testid="names-active-commonness" onclick={() => onSetFilter({ commonness: 'any' })}>
            <span>{t(`names.common.${filter.commonness}` as MessageKey)}</span>
            <span class="x" aria-hidden="true">×</span>
          </button>
        {/if}
        {#if filter.mix && canMix}
          <button type="button" class="pill" data-testid="names-active-mix" onclick={() => onSetFilter({ mix: false })}>
            <span>{t('names.mix')}</span>
            <span class="x" aria-hidden="true">×</span>
          </button>
        {/if}
      </div>
    {/if}
  </div>
</div>

<style>
  .filters {
    padding: 0 0 14px;
    border-bottom: 1px solid var(--line-soft);
  }
  .bar {
    position: relative;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px 8px;
  }
  .anchor {
    position: relative;
  }
  .trigger {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 4px 10px;
    border: 1px solid var(--line);
    border-radius: var(--radius-btn);
    font-size: 13px;
    color: var(--ink-2);
    background: transparent;
    transition:
      border-color 0.15s,
      background-color 0.15s,
      color 0.15s;
  }
  .trigger:hover,
  .trigger[aria-expanded='true'] {
    border-color: var(--ink-3);
    background: var(--bg-raise);
    color: var(--ink);
  }
  .trigger.active {
    color: var(--ink);
    border-color: color-mix(in oklch, var(--kaki) 60%, transparent);
    background: color-mix(in oklch, var(--kaki) 10%, transparent);
  }
  .trigger :global(.chev) {
    transform: rotate(90deg);
    opacity: 0.7;
    transition: transform 0.16s var(--ease);
  }
  .trigger[aria-expanded='true'] :global(.chev) {
    transform: rotate(-90deg);
  }
  .badge {
    min-width: 16px;
    height: 16px;
    padding: 0 4px;
    border-radius: var(--radius-pill);
    background: color-mix(in oklch, var(--kaki) 24%, transparent);
    color: var(--ink);
    font-size: 11px;
    line-height: 16px;
    text-align: center;
    font-variant-numeric: tabular-nums;
  }
  .pop {
    position: absolute;
    top: calc(100% + 6px);
    left: 0;
    z-index: 25;
    padding: 10px;
    border: 1px solid var(--line);
    border-radius: var(--radius-card);
    background: var(--bg-raise);
    box-shadow: 0 12px 28px -16px var(--shadow);
  }
  .cultures-pop {
    width: min(320px, calc(100vw - 32px));
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .filters-pop {
    width: min(280px, calc(100vw - 32px));
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .search {
    width: 100%;
    height: 30px;
    padding: 0 9px;
    border: 1px solid var(--line);
    border-radius: var(--radius-btn);
    background: var(--bg);
    color: var(--ink);
    font-size: 13px;
  }
  .search:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 1px;
  }
  .culture-list {
    display: flex;
    flex-wrap: wrap;
    gap: 5px;
    max-height: 220px;
    overflow-y: auto;
  }
  .pop-chip {
    padding: 3px 9px;
    border: 1px solid var(--line-soft);
    border-radius: var(--radius-pill);
    font-size: 12.5px;
    color: var(--ink-2);
    background: transparent;
  }
  .pop-chip:hover:not(:disabled) {
    color: var(--ink);
    border-color: var(--ink-3);
  }
  .pop-chip[aria-pressed='true'] {
    color: var(--ink);
    font-weight: 500;
    border-color: color-mix(in oklch, var(--kaki) 65%, transparent);
    background: color-mix(in oklch, var(--kaki) 14%, transparent);
  }
  .pop-chip:disabled {
    color: var(--ink-3);
    opacity: 0.5;
    cursor: not-allowed;
  }
  .empty-msg {
    margin: 4px 2px;
    font-size: 12.5px;
    color: var(--ink-3);
  }
  .radios {
    display: flex;
    flex-direction: column;
    gap: 5px;
    border: 0;
    margin: 0;
    padding: 0;
  }
  .group-lbl {
    font-size: 11px;
    letter-spacing: 0.06em;
    text-transform: uppercase;
    color: var(--ink-3);
    padding: 0;
  }
  .opts {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
  }
  .opt {
    position: relative;
    padding: 3px 9px;
    border: 1px solid var(--line-soft);
    border-radius: var(--radius-pill);
    font-size: 12.5px;
    color: var(--ink-2);
    cursor: pointer;
  }
  .opt input {
    position: absolute;
    inset: 0;
    margin: 0;
    opacity: 0;
    cursor: pointer;
  }
  .opt:hover {
    color: var(--ink);
    border-color: var(--ink-3);
  }
  .opt:has(input:checked) {
    color: var(--ink);
    font-weight: 500;
    background: color-mix(in oklch, var(--kaki) 14%, transparent);
    border-color: color-mix(in oklch, var(--kaki) 65%, transparent);
  }
  .opt:has(input:focus-visible),
  .trigger:focus-visible,
  .pop-chip:focus-visible,
  .pill:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 1px;
  }
  .mix-row {
    padding-top: 6px;
    border-top: 1px solid var(--line-soft);
  }
  .active-pills {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 5px;
  }
  .pill {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    padding: 2px 8px;
    border: 1px solid color-mix(in oklch, var(--kaki) 55%, transparent);
    border-radius: var(--radius-pill);
    background: color-mix(in oklch, var(--kaki) 10%, transparent);
    color: var(--ink);
    font-size: 12px;
  }
  .pill:hover {
    border-color: var(--kaki);
  }
  .pill .x {
    color: var(--ink-3);
    font-size: 13px;
    line-height: 1;
  }
  :global(:is([data-platform='android'], [data-platform='ios'])) .trigger,
  :global(:is([data-platform='android'], [data-platform='ios'])) .pop-chip,
  :global(:is([data-platform='android'], [data-platform='ios'])) .opt,
  :global(:is([data-platform='android'], [data-platform='ios'])) .pill {
    min-height: 44px;
    display: inline-flex;
    align-items: center;
  }
  @container names (max-width: 520px) {
    .anchor {
      position: static;
    }
    .pop {
      left: 0;
      right: auto;
      width: min(320px, 100%);
      max-width: 100%;
    }
  }
  @media (max-width: 520px) {
    .anchor {
      position: static;
    }
    .pop {
      left: 0;
      right: auto;
      width: min(320px, 100%);
      max-width: 100%;
    }
  }
</style>
