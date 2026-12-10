<script lang="ts">
  import { onMount, tick } from 'svelte';
  import { reducedMotion } from '../lib/actions/motion';
  import { t, type MessageKey } from '../lib/i18n';
  import type { Commonness, GenderFilter } from '../lib/ipc';
  import { mobile } from '../lib/mobile/hooks.svelte';
  import { familyCultures, names } from '../lib/stores/names.svelte';
  import { ui } from '../lib/stores/ui.svelte';
  import Icon from '../lib/components/ui/Icon.svelte';
  import NameRow from '../lib/components/names/NameRow.svelte';
  import { clashAria, clashAskText, clashBadge, createFromName, cultureLabel, cultureName, nameClash, rowKeys } from '../lib/components/names/names';

  const uid = $props.id();
  let list = $state<HTMLElement>();
  let shortEl = $state<HTMLElement>();
  let asking = $state<string | null>(null);
  let shortAskOpener = $state<HTMLButtonElement | null>(null);
  let shortCancelBtn = $state<HTMLButtonElement | null>(null);
  let listStop = $state(0);
  let shortStop = $state(0);
  const stopOf = (e: FocusEvent, el: HTMLElement | undefined) => {
    const row = (e.target as Element).closest('[data-row]');
    return row && el ? [...el.querySelectorAll('[data-row]')].indexOf(row) : -1;
  };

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

  const filter = $derived(names.filter);
  const cultures = $derived(names.info?.cultures ?? []);
  const canMix = $derived(familyCultures(names.info, filter.cultures).length >= 2);

  onMount(() => {
    void names.open().then(async () => {
      await tick();
      document.querySelector<HTMLElement>('[data-testid="names-generate"]')?.focus({ preventScroll: true });
    });
  });

  function requestShortCreate(display: string, opener: HTMLButtonElement | null) {
    const name = names.shortlist.find((n) => n.display === display);
    if (!name) return;
    if (nameClash(name)) {
      asking = display;
      shortAskOpener = opener;
      void tick().then(() => shortCancelBtn?.focus());
      return;
    }
    asking = null;
    void createFromName(name);
  }

  function confirmShortCreate(display: string) {
    const name = names.shortlist.find((n) => n.display === display);
    asking = null;
    if (!name) return;
    void createFromName(name);
  }

  function cancelShortAsk() {
    asking = null;
    shortAskOpener?.focus();
  }
</script>

<section class="names glow" data-testid="names-view" aria-labelledby="{uid}-title">
  <div class="scroller">
    <div class="sheet">
      <div class="col">
        <div class="room-kicker kicker">
          <button
            class="kicker-btn"
            data-testid="names-back-cast"
            aria-label={t('codex.backToCast')}
            title={t('codex.backToCast')}
            onclick={() => (ui.view = 'codex')}
          >
            <span class="chev" aria-hidden="true">‹</span>{t('codex.title')}
          </button>
        </div>
        <div class="head-row">
          <h1 class="room-title" id="{uid}-title">{t('names.title')}</h1>
          <span class="line-actions">
            {#if names.shortlist.length}
              <button
                class="shortlist-jump"
                data-testid="names-shortlist-jump"
                onclick={() => {
                  const target = shortEl?.querySelectorAll<HTMLElement>('[data-row]')[Math.min(shortStop, names.shortlist.length - 1)];
                  (target ?? shortEl)?.scrollIntoView({ behavior: reducedMotion() ? 'auto' : 'smooth', block: 'nearest' });
                  target?.focus({ preventScroll: true });
                }}
              >
                <Icon name="star" size={12} />{t('names.shortlist')} ({names.shortlist.length})
              </button>
            {/if}
            <button class="generate" data-testid="names-generate" disabled={names.loading} onclick={() => void names.generate()}>
              <Icon name="dice" size={14} />{t('names.generate')}
            </button>
          </span>
        </div>

        <div class="filters">
          <div class="cultures" role="group" aria-label={t('names.cultures')} title={filter.cultures.length ? undefined : t('names.culturesAll')}>
            <button
              class="chip"
              data-testid="names-culture-all"
              aria-pressed={filter.cultures.length === 0}
              onclick={() => names.setFilter({ cultures: [] })}
            >
              {t('codex.allKinds')}
            </button>
            {#each cultures as c (c.code)}
              <button class="chip" data-testid="names-culture" data-culture={c.code} aria-pressed={filter.cultures.includes(c.code)} onclick={() => names.toggleCulture(c.code)}>
                {cultureName(c.code, c.name)}
              </button>
            {/each}
          </div>
          <div class="line">
            <fieldset class="radios" data-testid="names-gender">
              <legend class="visually-hidden">{t('names.gender')}</legend>
              <span class="group-lbl" aria-hidden="true">{t('names.gender')}</span>
              {#each GENDERS as [value, key] (value)}
                <label class="opt">
                  <input type="radio" name="{uid}-g" {value} checked={filter.gender === value} onchange={() => names.setFilter({ gender: value })} />
                  <span>{t(key)}</span>
                </label>
              {/each}
            </fieldset>
            <span class="sep" aria-hidden="true"></span>
            <fieldset class="radios" data-testid="names-commonness">
              <legend class="visually-hidden">{t('names.commonness')}</legend>
              <span class="group-lbl" aria-hidden="true">{t('names.commonLabel')}</span>
              {#each COMMON as [value, key] (value)}
                <label class="opt">
                  <input type="radio" name="{uid}-c" {value} checked={filter.commonness === value} onchange={() => names.setFilter({ commonness: value })} />
                  <span>{t(key)}</span>
                </label>
              {/each}
            </fieldset>
            <span class="sep" aria-hidden="true"></span>
            <button
              class="chip mix"
              data-testid="names-mix"
              aria-pressed={filter.mix && canMix}
              disabled={!canMix}
              title={canMix ? t('names.mixHint') : t('names.mixOff')}
              onclick={() => names.setFilter({ mix: !filter.mix })}>{t('names.mix')}</button
            >
          </div>
        </div>

        <!-- svelte-ignore a11y_no_noninteractive_element_interactions (↑/↓ move between the rows) -->
        <ul
          class="list"
          data-testid="names-list"
          aria-label={t('names.list')}
          aria-busy={names.loading}
          bind:this={list}
          onkeydown={(e) => rowKeys(e, list)}
          onfocusin={(e) => {
            const i = stopOf(e, list);
            if (i >= 0) listStop = i;
          }}
        >
          {#each names.rows as row, i (row.key)}
            <NameRow {row} tabindex={i === Math.min(listStop, names.rows.length - 1) ? 0 : -1} />
          {:else}
            <li class="empty">{names.loading ? t('names.loading') : t('names.empty')}</li>
          {/each}
        </ul>
      </div>

      <aside class="side" aria-labelledby="{uid}-short">
        <div class="panel" data-testid="names-shortlist">
          <h2 class="nh" id="{uid}-short">{t('names.shortlist')}</h2>
          <!-- svelte-ignore a11y_no_noninteractive_element_interactions (↑/↓ move between the rows) -->
          <ul
            class="short"
            bind:this={shortEl}
            onkeydown={(e) => rowKeys(e, shortEl)}
            onfocusin={(e) => {
              const i = stopOf(e, shortEl);
              if (i >= 0) shortStop = i;
            }}
          >
            {#each names.shortlist as name, i (name.display)}
              {@const clash = nameClash(name)}
              {@const stop = i === Math.min(shortStop, names.shortlist.length - 1) ? 0 : -1}
              <!-- svelte-ignore a11y_no_noninteractive_tabindex (a roving stop: ↑/↓ move between the rows) -->
              <li
                class="srow"
                data-row
                data-testid="shortlist-row"
                data-display={name.display}
                tabindex={stop}
                onfocusout={(e) => {
                  if (asking === name.display && !mobile.active && !e.currentTarget.contains(e.relatedTarget as Node | null)) asking = null;
                }}
              >
                <span class="who">
                  <span class="sname">{name.display}</span>
                  <span class="smeta">
                    <span class="sculture">{cultureLabel(name)}</span>
                    {#if clash}
                      <span class="clash" role="img" data-testid="name-clash" aria-label={clashAria(clash)} title={clashAria(clash)}>
                        <Icon name="codex" size={mobile.active ? 12 : 10} />
                        <span class="clash-lbl" aria-hidden="true">{clashBadge(clash)}</span>
                      </span>
                    {/if}
                  </span>
                </span>
                <span class="stools">
                  <button class="tool" data-testid="shortlist-copy" tabindex={stop} aria-label={t('names.copy', { name: name.display })} title={t('names.copy', { name: name.display })} onclick={() => void names.copy(name.display)}>
                    <Icon name="copy" size={mobile.active ? 15 : 12} />
                  </button>
                  <button
                    class="tool"
                    data-testid="shortlist-family" tabindex={stop}
                    aria-label={t('family.openFor', { name: name.display })}
                    title={t('family.button')}
                    onclick={(e) => (ui.familyPanel = { person: name, entry: null, opener: e.currentTarget })}
                  >
                    <Icon name="family" size={mobile.active ? 15 : 12} />
                  </button>
                  <button
                    class="tool create"
                    class:asking={asking === name.display}
                    data-testid="shortlist-create-entry" tabindex={stop}
                    aria-label={t('names.createEntry', { name: name.display })}
                    title={t('names.createEntry', { name: name.display })}
                    onclick={(e) => requestShortCreate(name.display, e.currentTarget)}
                  >
                    <Icon name="person" size={mobile.active ? 15 : 12} /><Icon name="plus" size={mobile.active ? 8 : 7} class="plus" />
                  </button>
                  <button class="tool" data-testid="shortlist-remove" tabindex={stop} aria-label={t('names.remove', { name: name.display })} title={t('names.remove', { name: name.display })} onclick={() => void names.removeStar(name.display)}>
                    <Icon name="close" size={mobile.active ? 14 : 11} />
                  </button>
                </span>
                {#if clash && asking === name.display}
                  <!-- svelte-ignore a11y_no_static_element_interactions -->
                  <div
                    class="ask"
                    onkeydown={(e) => {
                      if (e.key === 'Escape') {
                        e.preventDefault();
                        e.stopPropagation();
                        cancelShortAsk();
                      }
                    }}
                  >
                    <span class="ask-msg" role="status">{clashAskText(clash)}</span>
                    <span class="ask-acts">
                      <button class="ask-btn primary" data-testid="shortlist-clash-confirm" tabindex={stop} onclick={() => confirmShortCreate(name.display)}>
                        {t('names.createConfirm')}
                      </button>
                      <button bind:this={shortCancelBtn} class="ask-btn" data-testid="shortlist-clash-cancel" tabindex={stop} onclick={cancelShortAsk}>
                        {t('confirm.cancel')}
                      </button>
                    </span>
                  </div>
                {/if}
              </li>
            {:else}
              <li class="sempty">{t('names.shortlistEmpty')}</li>
            {/each}
          </ul>
        </div>
      </aside>
    </div>
  </div>
</section>

<style>
  .names {
    position: absolute;
    inset: 0;
    --glow-at: ellipse 620px 760px at calc(50% - 140px) 44%;
    --glow-tint: var(--glow);
    animation: view-in 0.35s var(--ease);
  }
  .scroller {
    position: absolute;
    inset: 0;
    overflow-y: auto;
    container-type: inline-size;
    container-name: names;
    scrollbar-width: thin;
    scrollbar-color: var(--line) transparent;
  }
  .sheet {
    max-width: calc(1200px + var(--room-x) + var(--room-x-end));
    display: grid;
    grid-template-columns: minmax(0, 1fr) var(--margin-gap) 260px;
    padding: var(--room-top) var(--room-x-end) 84px var(--room-x);
  }
  .col {
    grid-column: 1;
    min-width: 0;
  }
  .side {
    grid-column: 3;
    min-width: 0;
  }
  .panel {
    position: sticky;
    top: var(--room-top);
  }
  .kicker {
    color: var(--kaki);
  }
  .kicker-btn {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    font: inherit;
    letter-spacing: inherit;
    text-transform: inherit;
    color: inherit;
    padding: 2px 6px;
    margin: -2px -6px -2px -16px;
    border-radius: var(--radius-sm);
  }
  :global(html:is([data-platform='android'], [data-platform='ios']):is([data-mobile-form='phone'], [data-mobile-form='phone-land'])) .kicker-btn {
    margin-left: -6px;
  }
  .kicker-btn .chev {
    font-size: 14px;
    line-height: 1;
    opacity: 0.72;
  }
  .kicker-btn:hover {
    text-decoration: underline;
    text-underline-offset: 3px;
  }
  .kicker-btn:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 2px;
  }
  .head-row {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 10px 16px;
    margin-bottom: 18px;
  }
  h1 {
    margin-bottom: 0;
    text-wrap: balance;
  }
  .filters {
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding-bottom: 16px;
    margin-bottom: 14px;
    border-bottom: 1px solid var(--line-soft);
  }
  .cultures,
  .line {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
  }
  .chip {
    padding: 1px 10px;
    border: 1px solid var(--line);
    border-radius: var(--radius-pill);
    font-size: 13px;
    color: var(--ink-2);
  }
  .chip.mix {
    border-color: var(--line-soft);
    color: var(--ink-3);
  }
  .chip:hover:not(:disabled) {
    color: var(--ink);
    border-color: var(--ink-3);
  }
  .chip.mix:hover:not(:disabled) {
    border-color: var(--line);
  }
  .chip[aria-pressed='true'] {
    color: var(--ink);
    font-weight: 500;
    border-color: color-mix(in oklch, var(--kaki) 65%, transparent);
    background: color-mix(in oklch, var(--kaki) 12%, transparent);
    box-shadow: inset 0 0 0 1px color-mix(in oklch, var(--kaki) 35%, transparent);
  }
  .chip:disabled {
    color: var(--ink-3);
    border-color: transparent;
    opacity: 0.55;
    cursor: not-allowed;
  }
  .cultures {
    gap: 1px;
    margin-left: -6px;
  }
  .cultures .chip {
    padding: 1px 6px;
    font-size: 12.5px;
    border-color: transparent;
    color: var(--ink-3);
    box-shadow: none;
  }
  .cultures .chip:hover {
    color: var(--ink);
    border-color: transparent;
  }
  .cultures .chip[aria-pressed='true'] {
    color: var(--ink);
    font-weight: 500;
    border-color: transparent;
    background: transparent;
    box-shadow: none;
    text-decoration: underline;
    text-decoration-color: var(--kaki);
    text-underline-offset: 4px;
    text-decoration-thickness: 1.5px;
  }
  .chip:focus-visible,
  .shortlist-jump:focus-visible,
  .generate:focus-visible,
  .tool:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 1px;
  }
  .radios {
    display: inline-flex;
    align-items: center;
    gap: 2px;
    border: 0;
    margin: 0;
    padding: 0;
  }
  .group-lbl {
    font-size: 12px;
    letter-spacing: 0.06em;
    text-transform: uppercase;
    color: var(--ink-3);
    margin-right: 4px;
    white-space: nowrap;
  }
  .opt {
    position: relative;
    padding: 1px 7px;
    border: 1px solid transparent;
    border-radius: var(--radius-pill);
    font-size: 13px;
    color: var(--ink-3);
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
  }
  .opt:has(input:checked) {
    color: var(--ink);
    font-weight: 500;
    background: var(--bg-raise);
    border-color: var(--line);
  }
  .opt:has(input:focus-visible) {
    outline: var(--focus-ring-width) solid var(--focus-ring);
  }
  .sep {
    width: 1px;
    height: 14px;
    background: var(--line);
    margin: 0 4px;
  }
  .line-actions {
    margin-left: auto;
    display: inline-flex;
    align-items: center;
    gap: 8px;
  }
  .shortlist-jump {
    display: none;
    align-items: center;
    gap: 5px;
    padding: 4px 10px;
    border: 1px solid var(--line);
    border-radius: var(--radius-btn);
    font-size: 12.5px;
    color: var(--ink-2);
  }
  .shortlist-jump :global(svg) {
    color: var(--akari);
    fill: currentColor;
  }
  .shortlist-jump:hover {
    color: var(--ink);
    background: var(--bg-raise);
  }
  .generate {
    display: inline-flex;
    align-items: center;
    gap: 7px;
    padding: 4px 13px 4px 11px;
    border: 1px solid color-mix(in oklch, var(--akari) 55%, transparent);
    border-radius: var(--radius-btn);
    font-size: 13px;
    color: var(--akari);
  }
  .generate:hover:not(:disabled) {
    background: color-mix(in oklch, var(--akari) 12%, transparent);
    color: var(--ink);
  }
  .list {
    margin: 0;
    padding: 0;
    list-style: none;
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 10px;
  }
  .short {
    margin: 0;
    padding: 0;
    list-style: none;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .empty,
  .sempty {
    padding: 8px 0;
    font-family: var(--serif);
    font-style: italic;
    color: var(--ink-3);
    grid-column: 1 / -1;
  }
  .nh {
    margin: 0 0 12px;
    min-height: 22px;
    display: flex;
    align-items: center;
    font-size: 12px;
    font-weight: 400;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: var(--akari);
  }
  .srow {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 3px 6px;
    padding: 8px 10px;
    margin: 0;
    scroll-margin-top: 36px;
    scroll-margin-bottom: 24px;
    border-radius: 3px;
    background: var(--bg-raise);
    border: 1px solid color-mix(in oklch, var(--akari) 36%, var(--line-soft));
    border-top: 1px solid var(--akari);
    box-shadow:
      inset 0 1px 0 color-mix(in oklch, var(--akari) 60%, transparent),
      0 8px 18px -16px var(--shadow);
    outline: none;
    transition: border-color 0.15s, background-color 0.15s;
  }
  .srow:hover,
  .srow:focus-within {
    background: var(--bg-hover);
    border-color: color-mix(in oklch, var(--akari) 55%, var(--line));
    border-top-color: var(--akari);
  }
  .srow:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
  }
  .ask {
    width: 100%;
    order: 9;
    display: flex;
    flex-direction: column;
    gap: 2px;
    margin-top: 4px;
    font-size: 12px;
    line-height: 1.35;
    color: var(--ink-2);
  }
  .ask-msg {
    text-wrap: pretty;
  }
  .ask-acts {
    display: flex;
    align-items: center;
    gap: 8px;
    margin-top: 4px;
  }
  .ask-btn {
    position: relative;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    min-height: 26px;
    padding: 0 8px;
    border-radius: var(--radius-btn);
    font-size: 12px;
    color: var(--ink-2);
  }
  .ask-btn:hover {
    color: var(--ink);
  }
  .ask-btn.primary {
    padding: 0 11px;
    border: 1px solid color-mix(in oklch, var(--akari) 55%, transparent);
    color: var(--akari);
  }
  .ask-btn.primary:hover,
  .ask-btn.primary:focus-visible {
    background: color-mix(in oklch, var(--akari) 12%, transparent);
    color: var(--ink);
  }
  .ask-btn:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
  }
  .who {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
  }
  .sname {
    font-family: var(--serif);
    font-size: 16px;
    color: var(--ink);
  }
  .smeta {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-wrap: wrap;
  }
  .sculture {
    font-size: 12px;
    color: var(--ink-3);
  }
  .clash {
    color: var(--kaki);
    align-self: center;
    display: inline-flex;
    align-items: center;
    gap: 3px;
    font-size: 12px;
    line-height: 1;
    white-space: nowrap;
  }
  .stools {
    display: flex;
    gap: 1px;
    transition: opacity 0.15s;
  }
  @media (hover: hover) {
    .stools {
      opacity: 0;
    }
  }
  .srow:hover .stools,
  .srow:focus-within .stools {
    opacity: 1;
  }
  .tool {
    position: relative;
    width: 22px;
    height: 22px;
    display: grid;
    place-items: center;
    border-radius: var(--radius-sm);
    color: var(--ink-3);
  }
  .create :global(.plus) {
    position: absolute;
    right: 2px;
    bottom: 2px;
    stroke-width: 2;
  }
  .tool:hover {
    background: var(--bg-hover);
    color: var(--ink);
  }
  .tool.asking {
    color: var(--akari);
    background: color-mix(in oklch, var(--akari) 12%, transparent);
  }
  @container names (max-width: 940px) {
    .shortlist-jump {
      display: inline-flex;
    }
    .sheet {
      max-width: calc(760px + var(--room-x) + var(--room-x-end));
      grid-template-columns: minmax(0, 1fr);
    }
    .side {
      grid-column: 1;
      margin-top: 32px;
    }
    .panel {
      position: static;
    }
  }
  @container names (max-width: 660px) {
    .cultures {
      margin-left: -4px;
      column-gap: 0;
    }
    .cultures .chip {
      padding-inline: 4px;
    }
  }
  @container names (max-width: 580px) {
    .list {
      grid-template-columns: minmax(0, 1fr);
    }
  }
  @keyframes view-in {
    from {
      opacity: 0;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .names {
      animation: none;
    }
  }
</style>
