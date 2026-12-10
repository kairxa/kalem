<script lang="ts">
  import { isImeKey } from '../../../editor/ime';
  import { t } from '../../../i18n';
  import type { Column } from '../../../plot/grid';
  import { isAppShortcut } from '../../../stores/shortcuts';
  import RowMenu, { type MenuCloseReason, type MenuItem } from '../../binder/RowMenu.svelte';
  import Icon from '../../ui/Icon.svelte';

  let {
    column,
    label,
    index,
    meta,
    tiers = true,
    partBreak = false,
    lit = false,
    renaming = false,
    menu = null,
    onkey,
    onmenu,
    onrename,
    onlight,
  }: {
    column: Column;
    label: string;
    index: number;
    meta: string;
    tiers?: boolean;
    partBreak?: boolean;
    lit?: boolean;
    renaming?: boolean;
    menu?: MenuItem[] | null;
    onkey: (e: KeyboardEvent) => void;
    onmenu: (open: boolean, reason?: MenuCloseReason) => void;
    onrename: (title: string | null) => void;
    onlight: (on: boolean) => void;
  } = $props();

  const hasMenu = $derived(column.kind === 'chapter' || column.kind === 'placeholder');
  const planned = $derived(column.kind === 'placeholder');
  let draft = $state('');
  let done = false;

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
</script>

<!-- svelte-ignore a11y_no_noninteractive_element_interactions, a11y_no_noninteractive_tabindex (F2 renames the focused header) -->
<div
  class="ch k-{column.kind}"
  class:pb={partBreak}
  class:tiered={tiers}
  class:lit
  role="columnheader"
  tabindex="-1"
  aria-colindex={index}
  style:grid-column={index}
  data-testid="plot-column"
  data-column={column.key}
  data-kind={column.kind}
  data-folder={column.kind === 'chapter' ? column.folder : undefined}
  data-lit={lit ? 'true' : undefined}
  onkeydown={onkey}
  onpointerenter={() => onlight(true)}
  onpointerleave={() => onlight(false)}
>
  <span class="visually-hidden" data-testid="plot-column-kicker">{column.kicker ?? ''}</span>
  <div class="tier">
    <div class="k">
      <span>{#if planned}{t('plot.planned')}{:else}{meta}{/if}</span>
    </div>
    {#if renaming}
      <input
        class="rename"
        data-testid="plot-column-rename"
        aria-label={t('plot.columnName')}
        maxlength="200"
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
    {:else}
      <h3 data-testid="plot-column-title"><span>{label}</span></h3>
    {/if}
  </div>
  {#if hasMenu}
    <button
      class="more"
      class:shown={!!menu}
      data-testid="plot-column-menu"
      aria-label={t('plot.menu.label', { name: label })}
      aria-haspopup="menu"
      aria-expanded={!!menu}
      onclick={() => onmenu(!menu)}
    >
      <Icon name="more" size={13} />
    </button>
  {/if}
  {#if menu}
    <RowMenu label={t('plot.menu.label', { name: label })} testid="plot-column-actions" items={menu} onclose={(reason) => onmenu(false, reason)} />
  {/if}
</div>

<style>
  .ch {
    position: relative;
    min-width: 0;
    outline: none;
    border-top: 1px solid var(--line);
    border-left: 1px solid var(--line-soft);
    display: flex;
    flex-direction: column;
  }
  .ch.pb {
    border-left: 3px double var(--line);
  }
  .ch.tiered {
    grid-row: 2;
    border-top: 0;
  }
  .ch:focus-visible .tier {
    box-shadow: inset 0 -2px 0 var(--akari);
  }
  .tier {
    flex: 1;
    padding: 6px 36px 8px 12px;
    border-bottom: 2px solid var(--line);
    background: color-mix(in oklab, var(--bg-rail) 74%, var(--bg));
    display: flex;
    flex-direction: column;
    justify-content: flex-end;
    gap: 1px;
    transition:
      background-color 0.16s var(--ease),
      border-bottom-color 0.16s var(--ease),
      box-shadow 0.16s var(--ease);
  }
  .ch.lit .tier {
    border-bottom-color: var(--kuchiba);
    background: color-mix(in oklch, var(--kuchiba) 10%, var(--bg-rail));
    box-shadow: inset 0 -1px 0 var(--kuchiba);
  }
  .ch.lit .k {
    color: var(--ink-2);
  }
  .k {
    min-height: 14px;
    font-size: 11px;
    letter-spacing: 0.04em;
    color: var(--ink-3);
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  h3 {
    font-family: var(--serif);
    font-weight: 400;
    font-size: 15.5px;
    line-height: 1.22;
    margin: 0;
    color: var(--ink);
    overflow-wrap: anywhere;
  }
  .k-placeholder .tier {
    border-bottom-style: dashed;
    background: color-mix(in oklab, var(--bg-rail) 44%, var(--bg));
  }
  .k-placeholder h3 {
    font-style: italic;
    color: var(--ink-2);
  }
  .k-placeholder h3 span {
    border-bottom: 1px dashed var(--line);
  }
  .k-loose h3,
  .k-unsorted h3 {
    color: var(--ink-2);
  }
  .rename {
    width: 100%;
    margin: 0;
    padding: 0 0 1px;
    background: transparent;
    border: 0;
    border-bottom: 1px solid var(--akari);
    font-family: var(--serif);
    font-size: 15.5px;
    line-height: 1.22;
    color: var(--ink);
    outline: none;
  }
  .more {
    position: absolute;
    top: 6px;
    right: 6px;
    width: 26px;
    height: 22px;
    display: grid;
    place-items: center;
    border-radius: var(--radius-sm);
    color: var(--ink-3);
    opacity: 0;
    transition: opacity 0.2s;
  }
  .ch:hover .more,
  .ch:focus-within .more,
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
  :global(html:is([data-platform='android'], [data-platform='ios'])) .tier {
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
  .ch :global([role='menu'][data-testid='plot-column-actions']) {
    right: 4px;
  }
  .ch :global([role='menu'][data-testid='plot-column-actions']:not(.up)) {
    top: 32px;
  }
  :global(html:is([data-platform='android'], [data-platform='ios'])) .ch :global([role='menu'][data-testid='plot-column-actions']:not(.up)) {
    top: 44px;
  }
  @media (prefers-reduced-motion: reduce) {
    .more,
    .tier {
      transition: none;
    }
  }
</style>
