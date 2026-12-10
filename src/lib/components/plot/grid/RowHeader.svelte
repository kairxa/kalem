<script lang="ts">
  import { isImeKey } from '../../../editor/ime';
  import { t } from '../../../i18n';
  import { DYES, type Dye } from '../../../plot/dyes';
  import { isAppShortcut } from '../../../stores/shortcuts';
  import RowMenu, { type MenuCloseReason, type MenuItem } from '../../binder/RowMenu.svelte';
  import Icon from '../../ui/Icon.svelte';

  let {
    id,
    label,
    total,
    numeral,
    dye,
    renaming = false,
    menu = null,
    hasMenu = true,
    menuOpen = false,
    dyeOpen = false,
    onkey,
    onmenu,
    onrename,
    onstartrename,
    ondye,
    ondyeopen,
  }: {
    id: string;
    label: string;
    total: string;
    numeral: string;
    dye: Dye;
    renaming?: boolean;
    menu?: MenuItem[] | null;
    hasMenu?: boolean;
    menuOpen?: boolean;
    dyeOpen?: boolean;
    onkey: (e: KeyboardEvent) => void;
    onmenu: (open: boolean, reason?: MenuCloseReason) => void;
    onrename: (name: string | null) => void;
    onstartrename: () => void;
    ondye: (dye: Dye) => void;
    ondyeopen: (open: boolean) => void;
  } = $props();

  const uid = $props.id();
  let draft = $state('');
  let done = false;
  let popover = $state<HTMLElement>();

  function finish(value: string | null) {
    if (done) return;
    done = true;
    onrename(value);
  }

  function onRenameKey(e: KeyboardEvent) {
    if (isImeKey(e)) return;
    if (!isAppShortcut(e)) e.stopPropagation();
    if (e.key === 'Enter') {
      e.preventDefault();
      finish(draft);
    } else if (e.key === 'Escape') {
      e.preventDefault();
      finish(null);
    }
  }

  function onDyeKey(e: KeyboardEvent) {
    const items = [...(popover?.querySelectorAll<HTMLElement>('[role="menuitemradio"]') ?? [])];
    const i = items.indexOf(document.activeElement as HTMLElement);
    if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      ondyeopen(false);
    } else if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
      e.preventDefault();
      const next = items[(i + (e.key === 'ArrowDown' ? 1 : -1) + items.length) % items.length];
      next?.focus();
    } else if (e.key === 'Home' || e.key === 'End') {
      e.preventDefault();
      items[e.key === 'Home' ? 0 : items.length - 1]?.focus();
    } else if (e.key === 'Tab') {
      ondyeopen(false);
    }
  }

  $effect(() => {
    if (!dyeOpen) return;
    const away = (e: PointerEvent) => {
      if (!popover?.contains(e.target as Node) && !(e.target as Element).closest?.(`#${uid}-dot`)) ondyeopen(false);
    };
    document.addEventListener('pointerdown', away, true);
    return () => document.removeEventListener('pointerdown', away, true);
  });
</script>

<!-- svelte-ignore a11y_no_noninteractive_element_interactions, a11y_no_noninteractive_tabindex (F2 and Alt+↑/↓ act on the focused header) -->
<div
  class="rh"
  role="rowheader"
  tabindex="-1"
  data-drag-cover="left"
  data-testid="plot-row-header"
  data-plotline={id}
  data-dye={dye}
  data-menu={menuOpen || dyeOpen ? 'true' : undefined}
  onkeydown={onkey}
>
  <div class="spool">
    <span class="rn" aria-hidden="true">{numeral}</span>
    {#if hasMenu}
      <button
        id="{uid}-dot"
        class="dot"
        data-testid="plot-row-dye"
        data-no-drag
        aria-label={t('plot.dyeOf', { name: label, dye: t(`plot.dye.${dye}`) })}
        aria-haspopup="menu"
        aria-expanded={dyeOpen}
        data-tip={t('plot.dyeTip', { dye: t(`plot.dye.${dye}`) })}
        onclick={() => ondyeopen(!dyeOpen)}
      >
        <i aria-hidden="true"></i>
      </button>
    {:else}
      <span class="dot quiet" aria-hidden="true"><i></i></span>
    {/if}
  </div>
  {#if renaming}
    <input
      class="rename"
      data-testid="plot-row-rename"
      aria-label={t('plot.plotlineName')}
      maxlength="120"
      value={label}
      oninput={(e) => (draft = e.currentTarget.value)}
      onkeydown={onRenameKey}
      onblur={() => finish(draft)}
      {@attach (el: HTMLInputElement) => {
        draft = label;
        done = false;
        el.focus();
        el.select();
      }}
    />
  {:else if hasMenu}
    <h3>
      <button class="name" data-testid="plot-row-title" data-no-drag data-tip={t('plot.renameTip')} onclick={onstartrename}>{label}</button>
    </h3>
  {:else}
    <h3 class="unplotted" data-testid="plot-row-title">{label}</h3>
  {/if}
  <p class="tot">{total}</p>
  {#if hasMenu}
    <button
      class="more"
      class:shown={!!menu}
      data-testid="plot-row-menu"
      aria-label={t('plot.menu.label', { name: label })}
      aria-haspopup="menu"
      aria-expanded={!!menu}
      onclick={() => onmenu(!menu)}
    >
      <Icon name="more" size={13} />
    </button>
  {/if}
  {#if menu}
    <RowMenu label={t('plot.menu.label', { name: label })} testid="plot-row-actions" items={menu} align="left" onclose={(reason) => onmenu(false, reason)} />
  {/if}
  {#if dyeOpen}
    <div
      class="dyes"
      role="menu"
      aria-label={t('plot.dyeMenu', { name: label })}
      data-testid="plot-dye-menu"
      tabindex="-1"
      bind:this={popover}
      onkeydown={onDyeKey}
      {@attach (el: HTMLElement) => {
        const r = el.getBoundingClientRect();
        if (r.bottom > window.innerHeight - 8 && r.height + 48 < r.top) el.classList.add('up');
      }}
    >
      <div class="dh">{t('plot.dyeHead')}</div>
      {#each DYES as d (d)}
        <button
          class="dye c-{d}"
          role="menuitemradio"
          aria-checked={d === dye}
          data-testid="plot-dye-{d}"
          onclick={() => ondye(d)}
          {@attach (el: HTMLElement) => {
            if (d === dye) el.focus();
          }}
        >
          <span class="sw" aria-hidden="true"></span>
          <span class="jp">{t(`plot.dye.${d}`)}</span>
          <span class="en">{t(`plot.dyeHint.${d}`)}</span>
        </button>
      {/each}
    </div>
  {/if}
</div>

<style>
  .rh {
    --thread-y: 22px;
    position: relative;
    height: 100%;
    padding: 6px 36px 12px 2px;
    min-width: 0;
    outline: none;
  }
  .rh:focus-visible {
    box-shadow: inset 2px 0 0 var(--akari);
  }
  .spool {
    position: relative;
    height: calc((var(--thread-y) - 6px) * 2 + 1.25px);
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .spool::after {
    content: '';
    position: absolute;
    left: 40px;
    right: -36px;
    top: calc(var(--thread-y) - 6px);
    height: 1.25px;
    background: color-mix(in oklch, var(--row-c) 46%, transparent);
    pointer-events: none;
  }
  .rn {
    flex: none;
    width: 18px;
    text-align: right;
    font-family: var(--serif);
    font-style: italic;
    font-size: 13px;
    color: var(--ink-3);
  }
  .dot {
    position: relative;
    z-index: 1;
    flex: none;
    width: 18px;
    height: 18px;
    min-width: 0;
    min-height: 0;
    border-radius: 50%;
    display: grid;
    place-items: center;
    background: var(--bg);
  }
  .dot i {
    width: 10px;
    height: 10px;
    border-radius: 50%;
    background: var(--row-c);
    box-shadow: 0 0 0 2px var(--bg);
    transition:
      transform 0.14s var(--ease),
      box-shadow 0.14s var(--ease);
  }
  .dot.quiet i {
    background: transparent;
    box-shadow: inset 0 0 0 1px var(--nezumi);
  }
  button.dot:hover i,
  button.dot[aria-expanded='true'] i {
    transform: scale(1.2);
    box-shadow:
      0 0 0 2px var(--bg),
      0 0 0 3.2px var(--akari);
  }
  button.dot:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
  }
  h3 {
    margin: 0 0 3px;
    font-family: var(--serif);
    font-weight: 400;
    font-size: 17px;
    line-height: 1.2;
    color: var(--ink);
    overflow-wrap: anywhere;
  }
  h3.unplotted {
    font-style: italic;
    color: var(--ink-2);
  }
  .name {
    display: inline;
    padding: 0 0 1px;
    font: inherit;
    color: inherit;
    text-align: left;
    border-bottom: 1px solid transparent;
    transition: border-color 0.14s var(--ease);
  }
  .name:hover {
    border-bottom-color: var(--line);
  }
  .name:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 2px;
    border-radius: 2px;
  }
  .rename {
    width: 100%;
    margin: 0 0 3px;
    padding: 0 0 1px;
    background: transparent;
    border: 0;
    border-bottom: 1px solid var(--akari);
    font-family: var(--serif);
    font-size: 17px;
    line-height: 1.2;
    color: var(--ink);
    outline: none;
  }
  .tot {
    margin: 0;
    font-size: 12px;
    color: var(--ink-3);
    font-variant-numeric: tabular-nums;
  }
  .more {
    position: absolute;
    top: 9px;
    right: 8px;
    width: 26px;
    height: 22px;
    display: grid;
    place-items: center;
    border-radius: var(--radius-sm);
    color: var(--ink-3);
    opacity: 0;
    transition: opacity 0.2s;
  }
  .rh:hover .more,
  .rh:focus-within .more,
  .more.shown {
    opacity: 1;
  }
  .more:hover,
  .more:focus-visible {
    color: var(--ink);
    background: var(--bg-raise);
    outline: none;
  }
  .more:focus-visible {
    box-shadow: 0 0 0 var(--focus-ring-width) var(--focus-ring);
  }
  :global(html:is([data-platform='android'], [data-platform='ios'])) .rh {
    padding-right: 46px;
  }
  :global(html:is([data-platform='android'], [data-platform='ios'])) .more {
    top: 0;
    right: 0;
    width: 44px;
    height: 44px;
    min-width: 44px;
    min-height: 44px;
    opacity: 1;
  }
  .rh :global([role='menu'][data-testid='plot-row-actions']) {
    left: 4px;
  }
  .rh :global([role='menu'][data-testid='plot-row-actions']:not(.up)) {
    top: 40px;
  }
  :global(html:is([data-platform='android'], [data-platform='ios'])) .rh :global([role='menu'][data-testid='plot-row-actions']:not(.up)) {
    top: 44px;
  }
  .dyes {
    position: absolute;
    top: 4px;
    left: calc(var(--gutter, 2px) + 50px);
    z-index: 20;
    min-width: 214px;
    padding: 5px 6px 6px;
    background: var(--bg-raise);
    border: 1px solid var(--line);
    border-top: 2px solid var(--akari);
    border-radius: 3px;
    box-shadow:
      0 16px 36px -14px var(--shadow),
      0 2px 6px -2px color-mix(in oklch, var(--shadow) 45%, transparent);
    outline: none;
  }
  .dyes:global(.up) {
    top: auto;
    bottom: calc(100% - 44px);
  }
  .dh {
    padding: 2px 6px 6px;
    margin-bottom: 3px;
    border-bottom: 1px solid var(--line-soft);
    font-size: 10.5px;
    letter-spacing: 0.1em;
    text-transform: uppercase;
    color: var(--ink-3);
  }
  .dye {
    width: 100%;
    display: grid;
    grid-template-columns: 12px auto minmax(0, 1fr);
    align-items: center;
    gap: 9px;
    padding: 5px 7px;
    border-radius: 2px;
    text-align: left;
    color: var(--ink-2);
    transition: background-color 0.13s var(--ease);
  }
  .dye:hover,
  .dye:focus-visible {
    background: var(--bg-hover);
    color: var(--ink);
    outline: none;
  }
  .dye[aria-checked='true'] {
    background: color-mix(in oklch, var(--c) 14%, transparent);
    color: var(--ink);
  }
  .sw {
    width: 11px;
    height: 11px;
    border-radius: 50%;
    background: var(--c);
  }
  .dye[aria-checked='true'] .sw {
    box-shadow:
      0 0 0 2px var(--bg-raise),
      0 0 0 3.2px var(--akari);
  }
  .jp {
    font-family: var(--serif);
    font-size: 14px;
  }
  .en {
    justify-self: end;
    font-family: var(--serif);
    font-style: italic;
    font-size: 12px;
    color: var(--ink-3);
  }
  :global(:is([data-platform='android'], [data-platform='ios'])) .dot::after {
    content: '';
    position: absolute;
    inset: -13px;
  }
  :global(:is([data-platform='android'], [data-platform='ios'])) .dye {
    min-height: 44px;
  }
  @media (prefers-reduced-motion: reduce) {
    .more,
    .dot i,
    .name,
    .dye {
      transition: none;
    }
  }
</style>
