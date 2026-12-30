<script lang="ts">
  import { onDestroy, tick } from 'svelte';
  import { t } from '../../i18n';
  import Icon from './Icon.svelte';
  import type { SelectOption, SelectProps } from './select';

  let { value, options, onchange, testid, id, labelledby, label, describedby, disabled = false, hideTriggerSwatch = false, width = 'full', class: cls = '', onkeydown, onfocus, onblur }: SelectProps = $props();

  const TYPE_MS = 500;
  const PAGE = 10;
  const GAP = 4;
  const EDGE = 8;
  const MAX_H = 320;

  const uid = $props.id();
  const listId = `${uid}-listbox`;
  const optId = (i: number) => `${uid}-o${i}`;

  let trigger = $state<HTMLButtonElement>();
  let list = $state<HTMLDivElement>();
  let open = $state(false);
  let active = $state(-1);
  let place = $state({ top: 0 as number | null, bottom: null as number | null, left: 0, minWidth: 0, maxHeight: MAX_H });
  let typed = '';
  let typedAt = 0;

  const chosen = $derived(options.findIndex((o) => o.value === value));
  const current = $derived(chosen >= 0 ? options[chosen] : null);
  const groups = $derived.by(() => {
    const out: { group: string | undefined; items: { o: SelectOption; i: number }[] }[] = [];
    options.forEach((o, i) => {
      const last = out.at(-1);
      if (last && last.group === o.group) last.items.push({ o, i });
      else out.push({ group: o.group, items: [{ o, i }] });
    });
    return out;
  });

  const usable = (i: number) => i >= 0 && i < options.length && !options[i].disabled;
  function scan(i: number, dir: 1 | -1): number {
    for (let j = i; j >= 0 && j < options.length; j += dir) if (usable(j)) return j;
    return -1;
  }
  const first = () => scan(0, 1);
  const last = () => scan(options.length - 1, -1);

  async function show(at: number) {
    if (open || disabled) return;
    active = usable(at) ? at : first();
    open = true;
    await tick();
    document.addEventListener('pointerdown', onOutside, true);
    window.addEventListener('resize', position);
    window.addEventListener('scroll', position, true);
    window.addEventListener('transitionend', position, true);
    window.addEventListener('animationend', position, true);
  }

  function hide() {
    if (!open) return;
    open = false;
    typed = '';
    unlisten();
  }

  function unlisten() {
    document.removeEventListener('pointerdown', onOutside, true);
    window.removeEventListener('resize', position);
    window.removeEventListener('scroll', position, true);
    window.removeEventListener('transitionend', position, true);
    window.removeEventListener('animationend', position, true);
  }
  onDestroy(unlisten);

  function choose(i: number) {
    if (!usable(i)) return;
    hide();
    const next = options[i].value;
    if (next !== value) onchange(next);
  }

  function move(i: number) {
    if (i < 0) return;
    active = i;
    void tick().then(reveal);
  }

  function reveal() {
    const el = document.getElementById(optId(active));
    if (!list || !el) return;
    const top = el.offsetTop;
    const bottom = top + el.offsetHeight;
    if (top < list.scrollTop) list.scrollTop = top - 4;
    else if (bottom > list.scrollTop + list.clientHeight) list.scrollTop = bottom - list.clientHeight + 4;
  }

  function position() {
    if (!trigger || !list) return;
    const r = trigger.getBoundingClientRect();
    const vh = window.innerHeight;
    const vw = window.innerWidth;
    const below = vh - r.bottom - GAP - EDGE;
    const above = r.top - GAP - EDGE;
    const want = Math.min(list.scrollHeight, MAX_H);
    const up = below < want && above > below;
    const room = Math.max(up ? above : below, 80);
    const w = Math.max(list.offsetWidth, r.width);
    place = {
      top: up ? null : r.bottom + GAP,
      bottom: up ? vh - r.top + GAP : null,
      left: Math.max(EDGE, Math.min(r.left, vw - EDGE - w)),
      minWidth: r.width,
      maxHeight: Math.min(MAX_H, room),
    };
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
    if (target && (trigger?.contains(target) || list?.contains(target))) return;
    hide();
  }

  const fold = (s: string) => s.normalize('NFKD').replace(/\p{M}/gu, '').toLowerCase();

  function typeahead(key: string) {
    const now = Date.now();
    if (now - typedAt > TYPE_MS) typed = '';
    typedAt = now;
    typed += fold(key);
    const n = options.length;
    const find = (prefix: string, from: number) => {
      for (let k = 0; k < n; k++) {
        const i = (from + k) % n;
        if (usable(i) && fold(options[i].label).startsWith(prefix)) return i;
      }
      return -1;
    };
    const start = active < 0 ? 0 : active;
    let hit = typed.length > 1 ? find(typed, start) : find(typed, start + 1);
    if (hit < 0 && [...typed].every((c) => c === typed[0])) hit = find(typed[0], start + 1);
    if (hit >= 0) move(hit);
  }

  const printable = (e: KeyboardEvent) => e.key.length === 1 && !e.ctrlKey && !e.metaKey && !e.altKey;

  function keydownClosed(e: KeyboardEvent) {
    const k = e.key;
    if (k === 'Enter' || k === ' ' || k === 'ArrowDown' || k === 'ArrowUp') {
      e.preventDefault();
      void show(chosen);
    } else if (k === 'Home' || k === 'End') {
      e.preventDefault();
      void show(k === 'Home' ? first() : last());
    } else if (printable(e)) {
      e.preventDefault();
      void show(chosen).then(() => typeahead(e.key));
    }
  }

  function moveByPage(dir: 1 | -1) {
    const to = Math.max(0, Math.min(options.length - 1, active + dir * PAGE));
    const hit = scan(to, dir);
    move(hit >= 0 ? hit : scan(to, dir === 1 ? -1 : 1));
  }

  function handleOpenTypeKey(e: KeyboardEvent) {
    if (e.key === ' ' && (!typed || Date.now() - typedAt > TYPE_MS)) {
      e.preventDefault();
      choose(active);
    } else if (printable(e)) {
      e.preventDefault();
      typeahead(e.key);
    }
  }

  function keydown(e: KeyboardEvent) {
    onkeydown?.(e);
    if (e.defaultPrevented || disabled || e.isComposing || e.keyCode === 229) return;
    if (!open) return keydownClosed(e);
    switch (e.key) {
      case 'ArrowDown':
        e.preventDefault();
        move(scan(active + 1, 1));
        break;
      case 'ArrowUp':
        e.preventDefault();
        if (e.altKey) choose(active);
        else move(scan(active - 1, -1));
        break;
      case 'Home':
        e.preventDefault();
        move(first());
        break;
      case 'End':
        e.preventDefault();
        move(last());
        break;
      case 'PageDown':
      case 'PageUp':
        e.preventDefault();
        moveByPage(e.key === 'PageDown' ? 1 : -1);
        break;
      case 'Enter':
        e.preventDefault();
        choose(active);
        break;
      case 'Escape':
        e.preventDefault();
        e.stopPropagation();
        hide();
        break;
      case 'Tab':
        choose(active);
        hide();
        break;
      default:
        handleOpenTypeKey(e);
    }
  }

  function keyup(e: KeyboardEvent) {
    if (e.key === ' ') e.preventDefault();
  }

  function onclick() {
    if (open) hide();
    else void show(chosen);
  }

  function blurred(e: FocusEvent) {
    hide();
    onblur?.(e);
  }

  $effect(() => {
    if (open && !usable(active)) active = first();
  });
</script>

<button
  type="button"
  {id}
  class="select {width} {cls}"
  class:open
  role="combobox"
  aria-haspopup="listbox"
  aria-expanded={open}
  aria-controls={open ? listId : undefined}
  aria-activedescendant={open && active >= 0 ? optId(active) : undefined}
  aria-labelledby={labelledby}
  aria-label={labelledby ? undefined : label}
  aria-describedby={describedby}
  data-testid={testid}
  data-value={value}
  {disabled}
  bind:this={trigger}
  onkeydown={keydown}
  onkeyup={keyup}
  {onclick}
  {onfocus}
  onblur={blurred}
>
  {#if !hideTriggerSwatch && current?.swatch?.length}
    <span class="sw" aria-hidden="true" data-testid="select-swatch">
      {#each current.swatch.slice(0, 5) as c, k (k)}<i style:background={c}></i>{/each}
    </span>
  {/if}
  <span class="val">{current ? current.label : ' '}</span>
  <span class="chev" aria-hidden="true"><Icon name="chev" size={12} /></span>
</button>

{#if open}
  <!-- svelte-ignore a11y_no_noninteractive_element_interactions (the keys stay on the trigger; this only keeps focus there) -->
  <div
    id={listId}
    class="list"
    role="listbox"
    tabindex="-1"
    popover="manual"
    aria-labelledby={labelledby}
    aria-label={labelledby ? undefined : label}
    data-testid={testid ? `${testid}-listbox` : undefined}
    data-chrome="popover"
    style:top={place.top === null ? 'auto' : `${place.top}px`}
    style:bottom={place.bottom === null ? 'auto' : `${place.bottom}px`}
    style:left="{place.left}px"
    style:min-width="{place.minWidth}px"
    style:max-height="{place.maxHeight}px"
    bind:this={list}
    onmousedown={(e) => e.preventDefault()}
    {@attach mount}
  >
    {#if !options.length}
      <div class="empty">{t('select.empty')}</div>
    {/if}
    {#each groups as g, gi (gi)}
      {#if g.group}
        <div class="group" role="group" aria-labelledby="{uid}-g{gi}">
          <div class="head label-caps" id="{uid}-g{gi}" data-group-label>{g.group}</div>
          {#each g.items as { o, i } (i)}
            {@render option(o, i)}
          {/each}
        </div>
      {:else}
        {#each g.items as { o, i } (i)}
          {@render option(o, i)}
        {/each}
      {/if}
    {/each}
  </div>
{/if}

{#snippet option(o: SelectOption, i: number)}
  <!-- svelte-ignore a11y_click_events_have_key_events, a11y_interactive_supports_focus (the keys and the focus stay on the trigger) -->
  <div
    id={optId(i)}
    class="opt"
    class:active={i === active}
    role="option"
    aria-selected={o.value === value}
    aria-disabled={o.disabled || undefined}
    data-testid={testid ? `${testid}-option` : undefined}
    data-value={o.value}
    style:--depth={o.depth ?? 0}
    onpointermove={() => {
      if (!o.disabled && active !== i) active = i;
    }}
    onclick={() => choose(i)}
  >
    {#if o.swatch?.length}
      <span class="sw" aria-hidden="true" data-testid="select-swatch">
        {#each o.swatch.slice(0, 5) as c, k (k)}<i style:background={c}></i>{/each}
      </span>
    {/if}
    <span class="lbl">{o.label}</span>
    {#if o.note}<span class="note">{o.note}</span>{/if}
  </div>
{/snippet}

<style>
  .select {
    display: flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
    padding: 5px 8px;
    background: var(--bg);
    border: 1px solid var(--line);
    border-radius: var(--radius-sm);
    color: var(--ink);
    font: inherit;
    font-size: 13px;
    line-height: 1.3;
    text-align: left;
    cursor: pointer;
  }
  .select.full {
    width: 100%;
  }
  .select.auto {
    display: inline-flex;
    width: auto;
    max-width: 100%;
  }
  .select:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 1px;
    border-color: color-mix(in oklch, var(--akari) 60%, var(--line));
  }
  .select:disabled {
    color: var(--ink-3);
    cursor: default;
  }
  .val {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .chev {
    display: grid;
    flex: none;
    color: var(--ink-3);
    transform: rotate(90deg);
  }

  .list {
    position: fixed;
    inset: auto;
    z-index: 70;
    margin: 0;
    box-sizing: border-box;
    max-width: min(440px, calc(100vw - 16px));
    padding: 4px;
    overflow-x: hidden;
    overflow-y: auto;
    overscroll-behavior: contain;
    background: var(--bg-raise);
    border: 1px solid var(--line);
    border-radius: var(--radius-lg);
    box-shadow: 0 14px 30px -18px var(--shadow);
    color: var(--ink-2);
    font-size: 13px;
    cursor: default;
    scrollbar-width: thin;
    outline: none;
  }
  .group + .group,
  .opt + .group,
  .group + .opt {
    margin-top: 4px;
    padding-top: 4px;
    border-top: 1px solid var(--line-soft);
  }
  .head {
    padding: 4px 10px 3px;
  }
  .opt {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 5px 10px 5px calc(10px + var(--depth) * 14px);
    border-radius: var(--radius-sm);
    white-space: nowrap;
  }
  .opt.active {
    background: var(--bg-hover);
    color: var(--ink);
  }
  .opt[aria-selected='true'] {
    color: var(--ink);
  }
  .opt[aria-selected='true']::after {
    content: '';
    flex: none;
    width: 7px;
    height: 4px;
    margin: 0 2px 3px auto;
    border-left: 1.5px solid var(--akari);
    border-bottom: 1.5px solid var(--akari);
    transform: rotate(-45deg);
  }
  .opt[aria-disabled='true'] {
    color: var(--ink-3);
  }
  .lbl {
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .note {
    color: var(--ink-3);
    font-size: 12px;
  }
  .empty {
    padding: 5px 10px;
    color: var(--ink-3);
  }
  .sw {
    display: inline-flex;
    flex: none;
    gap: 4px;
    padding: 0 1px;
  }
  .sw i {
    width: 9px;
    height: 9px;
    border-radius: 2px;
    box-shadow: 0 0 0 1px var(--line);
  }
  @media (pointer: coarse) {
    .select,
    .opt {
      min-height: 44px;
    }
  }
</style>
