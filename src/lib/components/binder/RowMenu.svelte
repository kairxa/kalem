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
  export type MenuItem = MenuAction | MenuGroup;
  export type MenuCloseReason = 'outside' | 'escape' | 'tab' | 'select';
</script>

<script lang="ts">
  import { onMount, tick } from 'svelte';
  import { os } from '../../platform';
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

  let androidAnchor: DOMRect | null = null;

  function androidSpineInset(): number {
    if (os !== 'android' || document.documentElement.dataset.mobileForm === 'tablet-land') return 0;
    return parseFloat(getComputedStyle(document.documentElement).getPropertyValue('--mobile-spine-h')) || 56;
  }

  function positionAndroidMenu(): void {
    if (os !== 'android' || !androidAnchor || !menu) return;
    menu.style.maxHeight = '';
    const r = menu.getBoundingClientRect();
    const spineH = androidSpineInset();
    const maxBottom = window.innerHeight - spineH - 8;
    const minTop = 8;
    const menuH = Math.min(r.height, maxBottom - minTop);
    let top = androidAnchor.bottom + 4;
    if (top + menuH > maxBottom) {
      const above = androidAnchor.top - 4 - menuH;
      top = above >= minTop ? above : Math.max(minTop, maxBottom - menuH);
    }
    const left = Math.max(
      8,
      Math.min(window.innerWidth - r.width - 8, align === 'left' ? androidAnchor.left : androidAnchor.right - r.width),
    );
    menu.style.position = 'fixed';
    menu.style.top = `${Math.round(top)}px`;
    menu.style.left = `${Math.round(left)}px`;
    menu.style.right = 'auto';
    menu.style.bottom = 'auto';
    menu.style.maxHeight = `${Math.max(120, Math.floor(maxBottom - top))}px`;
    menu.style.zIndex = '45';
  }

  function bottomLimit(): { top: number; bottom: number } {
    let top = 0;
    let bottom = window.innerHeight;
    if (os === 'android') {
      bottom = Math.min(bottom, window.innerHeight - androidSpineInset() - 8);
    }
    for (let el = menu.parentElement; el; el = el.parentElement) {
      const oy = getComputedStyle(el).overflowY;
      if (oy === 'auto' || oy === 'scroll' || oy === 'hidden') {
        const r = el.getBoundingClientRect();
        top = Math.max(top, r.top);
        bottom = Math.min(bottom, r.bottom);
        break;
      }
    }
    return { top, bottom };
  }

  onMount(() => {
    const r = menu.getBoundingClientRect();
    const lim = bottomLimit();
    const anchor = menu.offsetParent?.getBoundingClientRect();
    if (os === 'android' && anchor) {
      androidAnchor = anchor;
      positionAndroidMenu();
    } else if (r.bottom > lim.bottom - 4 && anchor && anchor.top - lim.top > lim.bottom - anchor.bottom) {
      up = true;
    }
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
    window.addEventListener('pointerdown', outside, true);
    return () => window.removeEventListener('pointerdown', outside, true);
  });

  async function unfold(id: string, focusChoice: boolean) {
    expanded = id;
    await tick();
    positionAndroidMenu();
    if (!focusChoice) return;
    const choice =
      menu.querySelector<HTMLButtonElement>(`[data-group="${id}"][aria-checked="true"]`) ??
      menu.querySelector<HTMLButtonElement>(`[data-group="${id}"]`);
    choice?.focus();
  }

  async function fold(id: string) {
    expanded = null;
    await tick();
    positionAndroidMenu();
    menu.querySelector<HTMLButtonElement>(`[data-group-head="${id}"]`)?.focus();
  }

  function onkeydown(e: KeyboardEvent) {
    const list = focusables();
    const el = document.activeElement as HTMLButtonElement;
    const i = list.indexOf(el);
    const head = el?.dataset.groupHead;
    const inGroup = el?.dataset.group;
    if (e.key === 'Escape') onclose('escape');
    else if (e.key === 'Tab') onclose('tab');
    else if (e.key === 'ArrowDown') list[(i + 1) % list.length]?.focus();
    else if (e.key === 'ArrowUp') list[(i - 1 + list.length) % list.length]?.focus();
    else if (e.key === 'Home') list[0]?.focus();
    else if (e.key === 'End') list.at(-1)?.focus();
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
    {#if item.kind === 'group'}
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
                class="choice"
                data-group={item.id}
                data-testid="{testid}-{item.id}-{choice.id}"
                onclick={() => {
                  onclose('select');
                  choice.run();
                }}
              >
                <span class="sw-pad" aria-hidden="true"></span>
                <span class="lbl">{choice.label}</span>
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
                <span class="lbl">{choice.label}</span>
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
        <span class="lbl">{confirming === item.id && item.confirm ? item.confirm : item.label}</span>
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
    border-radius: 8px;
    box-shadow: 0 14px 30px -18px var(--shadow);
    display: flex;
    flex-direction: column;
    cursor: default;
    text-transform: none;
    letter-spacing: normal;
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
    border-radius: 5px;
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
