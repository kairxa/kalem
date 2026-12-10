<script lang="ts">
  import { onDestroy, onMount, tick } from 'svelte';
  import { t, type MessageKey } from '../../i18n';
  import type { SystemFont } from '../../ipc';
  import { BUNDLED_STACKS, loadedSystemFonts, missingFont, onMissingFontChange, quoteFamily, systemFamily, systemFonts } from '../../editor/typography';
  import { settings, type EditorFont } from '../../stores/settings.svelte';
  import { isMobileOs } from '../../platform';
  import Icon from '../ui/Icon.svelte';

  const uid = $props.id();
  const listId = `${uid}-list`;
  const optId = (i: number) => `${uid}-o${i}`;
  const GAP = 4;
  const EDGE = 8;
  const MAX_H = 360;
  const PAGE = 10;

  type Bundled = Exclude<EditorFont, `system:${string}`>;
  const bundled: { font: Bundled; family: string; kind: MessageKey }[] = [
    { font: 'literata', family: 'Literata', kind: 'settings.fontSerif' },
    { font: 'plex-sans', family: 'IBM Plex Sans', kind: 'settings.fontSans' },
    { font: 'plex-mono', family: 'IBM Plex Mono', kind: 'settings.fontMono' },
    { font: 'atkinson', family: 'Atkinson Hyperlegible', kind: 'settings.fontLegible' },
  ];

  let installed = $state<SystemFont[] | null>(loadedSystemFonts());
  let missing = $state(missingFont());
  let query = $state('');
  let open = $state(false);
  let active = $state(-1);
  let trigger = $state<HTMLButtonElement>();
  let pop = $state<HTMLDivElement>();
  let search = $state<HTMLInputElement>();
  let list = $state<HTMLDivElement>();
  let place = $state({ top: 0 as number | null, bottom: null as number | null, left: 0, width: 0, maxHeight: MAX_H });

  onMount(() => {
    let live = true;
    if (isMobileOs()) {
      installed = [];
    } else {
      void systemFonts().then((fonts) => {
        if (live) installed = fonts;
      });
    }
    const off = onMissingFontChange(() => (missing = missingFont()));
    missing = missingFont();
    return () => {
      live = false;
      off();
    };
  });

  type Item = { font: EditorFont; label: string; kind: string | null; stack: string };
  const bundledLabel = (b: (typeof bundled)[number]) => (b.font === 'literata' ? t('settings.fontDefault', { font: b.family }) : b.family);
  const systemStack = (family: string) => `${quoteFamily(family)}, var(--sans)`;

  const q = $derived(query.trim().toLocaleLowerCase());
  const bundledItems = $derived<Item[]>(
    bundled
      .filter((b) => !q || b.family.toLocaleLowerCase().includes(q))
      .map((b) => ({ font: b.font, label: bundledLabel(b), kind: t(b.kind), stack: BUNDLED_STACKS[b.font] })),
  );
  const systemItems = $derived<Item[]>(
    (installed ?? [])
      .filter((f) => !q || f.family.toLocaleLowerCase().includes(q))
      .map((f) => ({ font: `system:${f.family}` as EditorFont, label: f.family, kind: f.monospace ? t('settings.fontMonospace') : null, stack: systemStack(f.family) })),
  );
  const items = $derived([...bundledItems, ...systemItems]);

  const current = $derived.by(() => {
    const b = bundled.find((x) => x.font === settings.editorFont);
    if (b) return { label: bundledLabel(b), kind: t(b.kind), stack: BUNDLED_STACKS[b.font] };
    const family = systemFamily(settings.editorFont) ?? settings.editorFont;
    const mono = installed?.find((f) => f.family === family)?.monospace;
    return { label: family, kind: mono ? t('settings.fontMonospace') : null, stack: missing ? BUNDLED_STACKS.literata : systemStack(family) };
  });

  async function show() {
    if (open) return;
    query = '';
    active = Math.max(0, items.findIndex((i) => i.font === settings.editorFont));
    open = true;
    await tick();
    search?.focus();
    document.addEventListener('pointerdown', onOutside, true);
    window.addEventListener('resize', position);
    window.addEventListener('scroll', onScroll, true);
  }

  function hide(refocus: boolean) {
    if (!open) return;
    open = false;
    unlisten();
    if (refocus) trigger?.focus();
  }

  function unlisten() {
    document.removeEventListener('pointerdown', onOutside, true);
    window.removeEventListener('resize', position);
    window.removeEventListener('scroll', onScroll, true);
  }
  onDestroy(unlisten);

  function choose(i: number) {
    const item = items[i];
    if (!item) return;
    settings.set('editorFont', item.font);
    hide(true);
  }

  function move(i: number) {
    if (!items.length) return;
    active = Math.max(0, Math.min(items.length - 1, i));
    void tick().then(reveal);
  }

  function reveal() {
    const el = document.getElementById(optId(active));
    if (!list || !el) return;
    const top = el.offsetTop - list.offsetTop;
    const bottom = top + el.offsetHeight;
    if (top < list.scrollTop) list.scrollTop = top - 4;
    else if (bottom > list.scrollTop + list.clientHeight) list.scrollTop = bottom - list.clientHeight + 4;
  }

  function position() {
    if (!trigger || !pop) return;
    const r = (trigger.parentElement ?? trigger).getBoundingClientRect();
    const vh = window.innerHeight;
    const below = vh - r.bottom - GAP - EDGE;
    const above = r.top - GAP - EDGE;
    const up = below < Math.min(MAX_H, 240) && above > below;
    place = {
      top: up ? null : r.bottom + GAP,
      bottom: up ? vh - r.top + GAP : null,
      left: r.left,
      width: r.width,
      maxHeight: Math.max(160, Math.min(MAX_H, up ? above : below)),
    };
  }

  function onScroll(e: Event) {
    if (e.target !== list) position();
  }

  function mount(el: HTMLDivElement) {
    try {
      el.showPopover?.();
    } catch {
    }
    position();
    reveal();
    return () => {
      try {
        if (el.matches(':popover-open')) el.hidePopover();
      } catch {
      }
    };
  }

  function onOutside(e: PointerEvent) {
    const target = e.target as Node | null;
    if (target && (trigger?.contains(target) || pop?.contains(target))) return;
    hide(false);
  }

  function keydown(e: KeyboardEvent) {
    if (e.isComposing || e.keyCode === 229) return;
    switch (e.key) {
      case 'ArrowDown':
        e.preventDefault();
        move(active + 1);
        break;
      case 'ArrowUp':
        e.preventDefault();
        move(active - 1);
        break;
      case 'PageDown':
        e.preventDefault();
        move(active + PAGE);
        break;
      case 'PageUp':
        e.preventDefault();
        move(active - PAGE);
        break;
      case 'Enter':
        e.preventDefault();
        choose(active);
        break;
      case 'Escape':
        e.preventDefault();
        e.stopPropagation();
        hide(true);
        break;
      case 'Tab':
        hide(false);
        break;
    }
  }

  function triggerKeydown(e: KeyboardEvent) {
    if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
      e.preventDefault();
      void show();
    }
  }
</script>

<div class="picker">
  <p class="legend" id="{uid}-font">{t('settings.font')}</p>
  <div class="card" class:open>
    <button
      type="button"
      class="current"
      aria-haspopup="listbox"
      aria-expanded={open}
      aria-controls={open ? listId : undefined}
      aria-labelledby="{uid}-font {uid}-name{current.kind ? ` ${uid}-kind` : ''}"
      data-testid="settings-font-button"
      data-font={settings.editorFont}
      bind:this={trigger}
      onclick={() => (open ? hide(true) : void show())}
      onkeydown={triggerKeydown}
    >
      <span class="name" id="{uid}-name">{current.label}</span>
      {#if current.kind}<span class="kind" id="{uid}-kind">{current.kind}</span>{/if}
      <span class="chev" aria-hidden="true"><Icon name="chev" size={12} /></span>
    </button>
    <span class="preview" aria-hidden="true" data-testid="settings-font-preview" style:font-family={current.stack}>{t('settings.fontPreview')}</span>
  </div>

  {#if missing}
    <p class="note" data-testid="settings-font-missing">{t('settings.fontMissing', { font: missing })}</p>
  {/if}
</div>

{#if open}
  <!-- svelte-ignore a11y_no_static_element_interactions (keeps focus in the search box; the keys are on it) -->
  <div
    class="pop"
    popover="manual"
    data-chrome="popover"
    data-testid="settings-font-popup"
    style:top={place.top === null ? 'auto' : `${place.top}px`}
    style:bottom={place.bottom === null ? 'auto' : `${place.bottom}px`}
    style:left="{place.left}px"
    style:width="{place.width}px"
    style:max-height="{place.maxHeight}px"
    bind:this={pop}
    onmousedown={(e) => {
      if (e.target !== search) e.preventDefault();
    }}
    {@attach mount}
  >
    <input
      class="search"
      type="search"
      role="combobox"
      aria-expanded="true"
      aria-controls={listId}
      aria-autocomplete="list"
      aria-activedescendant={active >= 0 && items[active] ? optId(active) : undefined}
      aria-label={t('settings.fontSearch')}
      placeholder={t('settings.fontSearch')}
      data-testid="settings-font-search"
      bind:this={search}
      bind:value={query}
      oninput={() => move(0)}
      onkeydown={keydown}
    />
    <div class="list" id={listId} role="listbox" aria-labelledby="{uid}-font" data-testid="settings-font-list" bind:this={list}>
      {#if bundledItems.length}
        <div role="group" aria-labelledby="{uid}-gb">
          <div class="head label-caps" id="{uid}-gb">{t('settings.fontBundled')}</div>
          {#each bundledItems as item, i (item.font)}
            {@render option(item, i)}
          {/each}
        </div>
      {/if}
      <div role="group" aria-labelledby="{uid}-gs" data-testid="settings-font-system">
        <div class="head label-caps" id="{uid}-gs">{t('settings.fontSystem')}</div>
        {#if !installed}
          <p class="status" role="status" data-testid="settings-font-status">{t('settings.fontsLoading')}</p>
        {:else if !installed.length}
          <p class="status" role="status" data-testid="settings-font-status">{t('settings.fontsNone')}</p>
        {:else if !systemItems.length}
          <p class="status" role="status" data-testid="settings-font-status">{t('settings.fontsNoMatch')}</p>
        {:else}
          {#each systemItems as item, k (item.font)}
            {@render option(item, bundledItems.length + k)}
          {/each}
        {/if}
      </div>
    </div>
  </div>
{/if}

{#snippet option(item: Item, i: number)}
  <!-- svelte-ignore a11y_click_events_have_key_events, a11y_interactive_supports_focus (the keys and the focus stay in the search box) -->
  <div
    id={optId(i)}
    class="opt"
    class:active={i === active}
    role="option"
    aria-selected={settings.editorFont === item.font}
    data-testid="settings-font-option"
    data-font={item.font}
    onpointermove={() => {
      if (active !== i) active = i;
    }}
    onclick={() => choose(i)}
  >
    <span class="face" style:font-family={item.stack}>{item.label}</span>
    {#if item.kind}<span class="kind">{item.kind}</span>{/if}
  </div>
{/snippet}

<style>
  .picker {
    margin: 0 0 18px;
  }
  .legend {
    margin: 0 0 8px;
    font-size: 13px;
    color: var(--ink-2);
  }
  .card {
    position: relative;
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 10px 12px 11px;
    background: var(--bg-raise);
    border: 1px solid var(--line-soft);
    border-radius: 3px;
    box-shadow:
      inset 0 1px 0 color-mix(in oklch, white 3.5%, transparent),
      0 1px 1px color-mix(in oklch, var(--shadow) 35%, transparent),
      0 10px 22px -16px color-mix(in oklch, var(--shadow) 80%, transparent);
    transition:
      border-color 0.2s var(--ease),
      background-color 0.2s var(--ease),
      box-shadow 0.2s var(--ease);
  }
  .card:hover,
  .card.open {
    border-color: color-mix(in oklch, var(--akari) 55%, transparent);
  }
  .card:has(.current:focus-visible) {
    border-color: color-mix(in oklch, var(--akari) 70%, transparent);
    box-shadow:
      inset 0 1px 0 color-mix(in oklch, white 3.5%, transparent),
      0 0 0 calc(var(--focus-ring-width, 1px) - 1px) var(--focus-ring, transparent);
  }
  :global(html[data-theme-id='utsuwa-light']) .card {
    background: color-mix(in oklch, var(--bg) 68%, white);
    border-color: var(--line);
    box-shadow:
      inset 0 1px 0 color-mix(in oklch, white 65%, transparent),
      0 1px 2px color-mix(in oklch, var(--shadow) 22%, transparent),
      0 10px 22px -18px color-mix(in oklch, var(--shadow) 42%, transparent);
  }
  .current {
    display: flex;
    align-items: baseline;
    gap: 8px;
    min-width: 0;
    width: 100%;
    padding: 0;
    text-align: left;
    background: none;
    border: 0;
    cursor: pointer;
  }
  .current:focus-visible {
    outline: none;
  }
  .current::after {
    content: '';
    position: absolute;
    inset: 0;
    border-radius: 3px;
  }
  .name {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: 13px;
    color: var(--ink);
  }
  .kind {
    flex: none;
    font-size: 11px;
    letter-spacing: 0.06em;
    text-transform: uppercase;
    color: var(--ink-3);
  }
  .chev {
    display: grid;
    flex: none;
    margin-left: auto;
    align-self: center;
    color: var(--ink-3);
    transform: rotate(90deg);
  }
  .preview {
    padding-top: 8px;
    margin-top: 2px;
    border-top: 1px solid var(--line-soft);
    font-size: 16px;
    line-height: 1.4;
    color: var(--ink-2);
    overflow-wrap: anywhere;
  }
  .note {
    margin: 8px 0 0;
    font-size: 12px;
    color: var(--ink-3);
  }

  .pop {
    position: fixed;
    inset: auto;
    z-index: 70;
    margin: 0;
    box-sizing: border-box;
    display: flex;
    flex-direction: column;
    padding: 6px;
    background: var(--bg-raise);
    border: 1px solid var(--line);
    border-radius: 8px;
    box-shadow: 0 14px 30px -18px var(--shadow);
    color: var(--ink-2);
    font-size: 13px;
    overflow: hidden;
  }
  .search {
    flex: none;
    width: 100%;
    margin: 0 0 6px;
    padding: 5px 8px;
    background: var(--bg);
    border: 1px solid var(--line);
    border-radius: 4px;
    color: var(--ink);
  }
  .search:focus-visible {
    outline: none;
    border-color: color-mix(in oklch, var(--akari) 60%, transparent);
  }
  .search::placeholder {
    color: var(--ink-3);
  }
  .search::-webkit-search-cancel-button {
    -webkit-appearance: none;
    appearance: none;
  }
  .list {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    overscroll-behavior: contain;
    scrollbar-width: thin;
  }
  .head {
    padding: 6px 8px 3px;
  }
  [role='group'] + [role='group'] {
    margin-top: 4px;
    padding-top: 4px;
    border-top: 1px solid var(--line-soft);
  }
  .opt {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    height: 32px;
    padding: 0 8px;
    border-radius: var(--radius-sm);
    cursor: default;
    content-visibility: auto;
    contain-intrinsic-size: auto 32px;
  }
  .opt.active {
    background: var(--bg-hover);
  }
  .face {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: 15px;
    line-height: 32px;
    color: var(--ink);
  }
  .opt[aria-selected='true'] {
    background: color-mix(in oklch, var(--akari) 10%, transparent);
    box-shadow: inset 0 0 0 1px color-mix(in oklch, var(--akari) 45%, transparent);
  }
  .opt[aria-selected='true'] .face {
    color: var(--akari);
  }
  .status {
    margin: 0;
    padding: 6px 8px;
    font-size: 12px;
    color: var(--ink-3);
  }
</style>
