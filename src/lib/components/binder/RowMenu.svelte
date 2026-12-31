<script lang="ts" module>

  export interface MenuAction {
    kind?: 'action';
    id: string;
    label: string;
    run: () => void;
    danger?: boolean;
    confirm?: string;
    testid?: string;
    data?: Record<string, string>;
    checked?: boolean;
    keys?: string;
    ariaKeys?: string;
    separator?: boolean;
    disabled?: boolean;
    note?: string;
    swatch?: string;
  }
  export interface MenuChoice {
    id: string;
    label: string;
    checked: boolean;
    tint?: string;
    run: () => void;
    action?: boolean;
    data?: Record<string, string>;
    keys?: string;
    ariaKeys?: string;
  }
  export interface MenuGroup {
    kind: 'group';
    id: string;
    label: string;
    value?: string;
    choices: MenuChoice[];
    swatch?: 'dot' | 'square';
    multi?: boolean;
    separator?: boolean;
  }
  export interface MenuHeading {
    kind: 'heading';
    id: string;
    label: string;
    separator?: boolean;
  }
  export type MenuItem = MenuAction | MenuGroup | MenuHeading;
  export type MenuCloseReason = 'outside' | 'escape' | 'tab' | 'select' | 'scroll';
</script>

<script lang="ts">
  import { onMount, tick } from 'svelte';
  import { isMobileOs } from '../../platform';
  import Icon from '../ui/Icon.svelte';

  let {
    items,
    onclose,
    label,
    testid = 'binder-menu',
    open: openGroup = null,
    align = 'right',
  }: {
    items: MenuItem[];
    onclose: (reason?: MenuCloseReason) => void;
    label: string;
    testid?: string;
    open?: string | null;
    align?: 'left' | 'right';
  } = $props();

  let menu: HTMLDivElement;
  // svelte-ignore state_referenced_locally (the initial value only)
  let expanded = $state<string | null>(openGroup);
  let confirming = $state<string | null>(null);
  let up = $state(false);

  const focusables = () => Array.from(menu.querySelectorAll<HTMLButtonElement>('[role^="menuitem"]'));
  const dataAttrs = (data?: Record<string, string>) => Object.fromEntries(Object.entries(data ?? {}).map(([k, v]) => [`data-${k}`, v]));

  let anchorEl: HTMLElement | null = null;
  let promoted = $state(false);
  let externalFixed = false;

  const hasLayout = (r: DOMRect) => r.width > 0 || r.height > 0;

  function androidSpineInset(): number {
    if (!isMobileOs() || document.documentElement.dataset.mobileForm === 'tablet-land') return 0;
    return parseFloat(getComputedStyle(document.documentElement).getPropertyValue('--mobile-spine-h')) || 56;
  }

  function promoteToTopLayer(): void {
    if (promoted || !menu) return;
    promoted = true;
    if (typeof menu.showPopover === 'function') {
      menu.setAttribute('popover', 'manual');
      try {
        menu.showPopover();
      } catch {
        menu.removeAttribute('popover');
      }
    }
  }

  function anchorHidden(a: DOMRect, lim: { top: number; bottom: number; left: number; right: number }): boolean {
    return a.bottom <= lim.top || a.top >= lim.bottom || a.right <= lim.left || a.left >= lim.right;
  }

  function syncViewport(): void {
    if (externalFixed || !anchorEl) return;
    if (!anchorEl.isConnected || anchorHidden(anchorEl.getBoundingClientRect(), clipBounds())) {
      onclose('scroll');
      return;
    }
    keepInBounds();
  }

  function onExternalScroll(e: Event): void {
    const target = e.target;
    if (target instanceof Node && (target === menu || menu.contains(target))) return;
    if (externalFixed || !anchorEl) return;
    if (promoted || isMobileOs()) {
      syncViewport();
      return;
    }
    const lim = clipBounds();
    if (!anchorEl.isConnected || (anchorHidden(anchorEl.getBoundingClientRect(), lim) && anchorHidden(menu.getBoundingClientRect(), lim))) {
      onclose('scroll');
    }
  }

  function positionFixedMenu(): void {
    if (!anchorEl || !menu) return;
    promoteToTopLayer();
    menu.style.maxHeight = '';
    menu.style.maxWidth = '';
    const anchor = anchorEl.getBoundingClientRect();
    const spineH = androidSpineInset();
    const minTop = 8;
    const maxBottom = Math.max(minTop, window.innerHeight - spineH - 8);
    const minLeft = 8;
    const maxRight = Math.max(minLeft, window.innerWidth - 8);
    const availH = Math.max(0, maxBottom - minTop);
    const availW = Math.max(0, maxRight - minLeft);
    menu.style.maxWidth = `${Math.floor(availW)}px`;
    const r = menu.getBoundingClientRect();
    const menuW = Math.min(r.width, availW);
    const menuH = Math.min(r.height, availH);
    let top = anchor.bottom + 4;
    if (top + menuH > maxBottom) {
      const above = anchor.top - 4 - menuH;
      top = above >= minTop ? above : Math.max(minTop, maxBottom - menuH);
    }
    const wantedLeft = align === 'left' ? anchor.left : anchor.right - menuW;
    const left = Math.max(minLeft, Math.min(maxRight - menuW, wantedLeft));
    menu.style.position = 'fixed';
    menu.style.top = `${Math.round(top)}px`;
    menu.style.left = `${Math.round(left)}px`;
    menu.style.right = 'auto';
    menu.style.bottom = 'auto';
    menu.style.maxHeight = `${Math.max(0, Math.floor(maxBottom - top))}px`;
    menu.style.zIndex = '70';
  }

  function keepInBounds(): boolean {
    if (!menu || !anchorEl || externalFixed) return true;
    if (isMobileOs() || promoted) {
      positionFixedMenu();
      return true;
    }
    const r = menu.getBoundingClientRect();
    if (!hasLayout(r)) return true;
    const lim = clipBounds();
    if (r.top < lim.top + 4 || r.bottom > lim.bottom - 4 || r.left < lim.left + 4 || r.right > lim.right - 4) {
      if (!anchorEl.isConnected || anchorHidden(anchorEl.getBoundingClientRect(), lim)) {
        onclose('scroll');
        return false;
      }
      positionFixedMenu();
    }
    return true;
  }

  function clipBounds(): { top: number; bottom: number; left: number; right: number } {
    let top = 0;
    let bottom = window.innerHeight;
    let left = 0;
    let right = window.innerWidth;
    if (isMobileOs()) {
      bottom = Math.min(bottom, window.innerHeight - androidSpineInset() - 8);
    }
    for (let el = menu.parentElement; el; el = el.parentElement) {
      const s = getComputedStyle(el);
      const oy = s.overflowY;
      const ox = s.overflowX;
      const clipsY = oy === 'auto' || oy === 'scroll' || oy === 'hidden' || oy === 'clip';
      const clipsX = ox === 'auto' || ox === 'scroll' || ox === 'hidden' || ox === 'clip';
      if (clipsY || clipsX) {
        const r = el.getBoundingClientRect();
        if (clipsY) {
          top = Math.max(top, r.top);
          bottom = Math.min(bottom, r.bottom);
        }
        if (clipsX) {
          left = Math.max(left, r.left);
          right = Math.min(right, r.right);
        }
      }
    }
    return { top, bottom, left, right };
  }

  function placeInitial(): void {
    const r = menu.getBoundingClientRect();
    if (!hasLayout(r)) return;
    const parent = menu.offsetParent;
    anchorEl = parent instanceof HTMLElement ? parent : menu.parentElement;
    if (!anchorEl) return;
    externalFixed = getComputedStyle(anchorEl).position === 'fixed';
    if (externalFixed) return;
    if (isMobileOs()) {
      positionFixedMenu();
      return;
    }
    const lim = clipBounds();
    const anchor = anchorEl.getBoundingClientRect();
    const fitsX = r.left >= lim.left + 4 && r.right <= lim.right - 4;
    if (r.bottom > lim.bottom - 4) {
      if (fitsX && anchor.top - lim.top > lim.bottom - anchor.bottom && anchor.top - lim.top >= r.height + 4) {
        up = true;
      } else {
        positionFixedMenu();
      }
    } else if (r.top < lim.top + 4 || !fitsX) {
      positionFixedMenu();
    }
  }

  onMount(() => {
    placeInitial();
    const first = expanded
      ? (menu.querySelector<HTMLButtonElement>(`[data-group="${expanded}"][aria-checked="true"]`) ??
        menu.querySelector<HTMLButtonElement>(`[data-group="${expanded}"]`))
      : focusables()[0];
    first?.focus();
    const outside = (e: PointerEvent) => {
      const target = e.target;
      if (!(target instanceof Node)) {
        onclose('outside');
        return;
      }
      const opener = target instanceof Element ? target.closest('[aria-haspopup="menu"][aria-expanded="true"]') : null;
      if (!menu.contains(target) && !opener) onclose('outside');
    };
    const onResize = () => syncViewport();
    window.addEventListener('pointerdown', outside, true);
    window.addEventListener('resize', onResize);
    window.addEventListener('scroll', onExternalScroll, true);
    return () => {
      window.removeEventListener('pointerdown', outside, true);
      window.removeEventListener('resize', onResize);
      window.removeEventListener('scroll', onExternalScroll, true);
      try {
        if (menu?.matches?.(':popover-open')) menu.hidePopover();
      } catch {}
    };
  });

  async function unfold(id: string, focusChoice: boolean) {
    expanded = id;
    await tick();
    if (!keepInBounds() || !focusChoice || !menu) return;
    const choice =
      menu.querySelector<HTMLButtonElement>(`[data-group="${id}"][aria-checked="true"]`) ??
      menu.querySelector<HTMLButtonElement>(`[data-group="${id}"]`);
    choice?.focus();
  }

  async function fold(id: string) {
    expanded = null;
    await tick();
    if (!keepInBounds()) return;
    menu?.querySelector<HTMLButtonElement>(`[data-group-head="${id}"]`)?.focus();
  }

  function focusNavItem(key: string, list: HTMLButtonElement[], i: number): boolean {
    if (key === 'ArrowDown') list[(i + 1) % list.length]?.focus();
    else if (key === 'ArrowUp') list[(i - 1 + list.length) % list.length]?.focus();
    else if (key === 'Home') list[0]?.focus();
    else if (key === 'End') list.at(-1)?.focus();
    else return false;
    return true;
  }

  function onkeydown(e: KeyboardEvent) {
    const list = focusables();
    const el = document.activeElement as HTMLButtonElement;
    const head = el?.dataset.groupHead;
    const inGroup = el?.dataset.group;
    if (e.key === 'Escape') onclose('escape');
    else if (e.key === 'Tab') onclose('tab');
    else if (focusNavItem(e.key, list, list.indexOf(el))) void 0;
    else if (e.key === 'ArrowRight' && head) void unfold(head, true);
    else if (e.key === 'ArrowLeft' && (inGroup || head)) void fold((inGroup ?? head)!);
    else return;
    e.preventDefault();
    e.stopPropagation();
  }
</script>

<div
  class="menu {align}"
  class:up
  class:promoted
  role="menu" data-chrome="menu"
  tabindex="-1"
  aria-label={label}
  bind:this={menu}
  {onkeydown}
  data-testid={testid}
  data-no-drag
  data-tauri-drag-region="false"
>
  {#each items as item (item.id)}
    {#if item.separator}<div class="sep" role="separator"></div>{/if}
    {#if item.kind === 'heading'}
      <div class="menu-heading" role="presentation">{item.label}</div>
    {:else if item.kind === 'group'}
      {@const open = expanded === item.id}
      <button
        role="menuitem"
        class="group"
        aria-haspopup="menu"
        aria-expanded={open}
        data-group-head={item.id}
        data-testid="{testid}-{item.id}"
        onclick={() => (open ? void fold(item.id) : void unfold(item.id, false))}
      >
        <span class="lbl">{item.label}</span>
        {#if item.value}<span class="val">{item.value}</span>{/if}
        <span class="chev" class:open><Icon name="chev" size={10} /></span>
      </button>
      {#if open}
        <div class="choices" role="menu" aria-label={item.label}>
          {#each item.choices as choice (choice.id)}
            {#if choice.action}
              <button
                role="menuitem"
                aria-keyshortcuts={choice.ariaKeys}
                class="choice"
                data-group={item.id}
                data-testid="{testid}-{item.id}-{choice.id}"
                onclick={() => {
                  onclose('select');
                  choice.run();
                }}
              >
                <span class="sw-pad" aria-hidden="true"></span>
                <span class="lbl" title={choice.label}>{choice.label}</span>
                {#if choice.keys}<kbd aria-hidden="true">{choice.keys}</kbd>{/if}
              </button>
            {:else}
              <button
                role={item.multi ? 'menuitemcheckbox' : 'menuitemradio'}
                aria-checked={choice.checked}
                aria-keyshortcuts={choice.ariaKeys}
                class="choice"
                data-group={item.id}
                data-testid="{testid}-{item.id}-{choice.id}"
                {...dataAttrs(choice.data)}
                onclick={() => {
                  if (!item.multi) onclose('select');
                  choice.run();
                }}
              >
                <i class="sw {item.swatch ?? 'dot'} {choice.tint ? `c-${choice.tint}` : 'none'}" aria-hidden="true"></i>
                <span class="lbl" title={choice.label}>{choice.label}</span>
                {#if choice.keys}<kbd aria-hidden="true">{choice.keys}</kbd>{/if}
              </button>
            {/if}
          {/each}
        </div>
      {/if}
    {:else}
      <button
        role={item.checked === undefined ? 'menuitem' : 'menuitemcheckbox'}
        aria-checked={item.checked}
        aria-keyshortcuts={item.ariaKeys}
        aria-disabled={item.disabled || undefined}
        class="action"
        class:disabled={item.disabled}
        class:danger={item.danger}
        class:asking={confirming === item.id}
        data-testid={item.testid ?? `${testid}-${item.id}`}
        {...dataAttrs(item.data)}
        data-confirming={confirming === item.id ? 'true' : undefined}
        onblur={() => {
          if (confirming === item.id) confirming = null;
        }}
        onclick={() => {
          if (item.disabled) return;
          if (item.confirm && confirming !== item.id) {
            confirming = item.id;
            return;
          }
          onclose('select');
          item.run();
        }}
      >
        {#if item.swatch}<i class="sw square" style:--c={item.swatch} aria-hidden="true"></i>{/if}
        <span class="lbl" title={confirming === item.id && item.confirm ? item.confirm : item.label}>{confirming === item.id && item.confirm ? item.confirm : item.label}</span>
        {#if item.note}<span class="val">{item.note}</span>{/if}
        {#if item.checked}<i class="check" aria-hidden="true"></i>{/if}
        {#if item.keys}<kbd aria-hidden="true">{item.keys}</kbd>{/if}
      </button>
    {/if}
  {/each}
</div>

<style>
  .menu {
    position: absolute;
    top: calc(100% + 2px);
    z-index: 20;
    min-width: 220px;
    padding: 4px;
    background: var(--bg-raise);
    border: 1px solid var(--line);
    border-radius: var(--radius-lg);
    box-shadow: 0 14px 30px -18px var(--shadow);
    display: flex;
    flex-direction: column;
    cursor: default;
    text-transform: none;
    letter-spacing: normal;
  }
  .menu.promoted {
    box-sizing: border-box;
    overflow-x: hidden;
    overflow-y: auto;
    overscroll-behavior: contain;
    scrollbar-width: thin;
  }
  .menu[popover] {
    margin: 0;
    inset: auto;
  }
  .menu.up {
    top: auto;
    bottom: calc(100% + 2px);
  }
  .menu.right {
    right: 6px;
  }
  .menu.left {
    left: 0;
  }
  button {
    display: flex;
    align-items: center;
    gap: 8px;
    text-align: left;
    padding: 5px 10px;
    border-radius: var(--radius-sm);
    color: var(--ink-2);
    font-size: 13px;
    white-space: nowrap;
  }
  button:hover,
  button:focus-visible {
    background: var(--bg-hover);
    color: var(--ink);
    outline: none;
  }
  .danger:hover,
  .danger:focus-visible,
  .asking {
    color: var(--shu);
  }
  .lbl {
    flex: 1;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    max-width: 240px;
  }
  .asking .lbl {
    white-space: normal;
    overflow: visible;
  }
  .menu-heading {
    padding: 5px 10px 2px;
    font-size: 11px;
    font-weight: 500;
    letter-spacing: 0.06em;
    text-transform: uppercase;
    color: var(--ink-3);
    user-select: none;
  }
  .action.disabled .lbl {
    color: var(--ink-3);
  }
  kbd {
    margin-left: 18px;
    font-family: var(--sans);
    font-size: 12px;
    color: var(--ink-3);
  }
  .sep {
    height: 1px;
    margin: 4px 6px;
    background: var(--line-soft);
  }
  .check {
    flex: none;
    width: 7px;
    height: 4px;
    margin: 0 2px 3px 0;
    border-left: 1.5px solid var(--akari);
    border-bottom: 1.5px solid var(--akari);
    transform: rotate(-45deg);
  }
  .val {
    color: var(--ink-3);
    font-size: 12px;
  }
  .chev {
    display: grid;
    color: var(--ink-3);
    transition: transform 0.2s var(--ease);
  }
  .chev.open {
    transform: rotate(90deg);
  }
  .choices {
    display: flex;
    flex-direction: column;
    padding: 2px 0 4px 10px;
    margin: 0 0 2px 10px;
    border-left: 1px solid var(--line-soft);
  }
  .choice[aria-checked='true'] {
    color: var(--ink);
  }
  .choice[aria-checked='true']::after {
    content: '';
    width: 7px;
    height: 4px;
    margin: 0 2px 3px 0;
    border-left: 1.5px solid var(--akari);
    border-bottom: 1.5px solid var(--akari);
    transform: rotate(-45deg);
  }
  .sw {
    flex: none;
    width: 8px;
    height: 8px;
    background: var(--c);
  }
  .sw.dot {
    border-radius: 50%;
  }
  .sw.square {
    width: 7px;
    height: 7px;
    border-radius: 2px;
  }
  .sw-pad {
    flex: none;
    width: 8px;
  }
  .sw.none {
    background: transparent;
    box-shadow: inset 0 0 0 1px var(--ink-3);
  }
  @media (prefers-reduced-motion: reduce) {
    .chev {
      transition: none;
    }
  }
</style>
