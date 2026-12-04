<script lang="ts">
  import { isImeKey } from '../../../editor/ime';
  import { t } from '../../../i18n';
  import type { BinderNode, TagDef } from '../../../ipc';
  import { displayValue } from '../../../stores/fields';
  import { formatCount, stats } from '../../../stores/stats.svelte';
  import { isAppShortcut } from '../../../stores/shortcuts';
  import { findTag, sameTag, tagName } from '../../../stores/tags';
  import RowMenu, { type MenuItem } from '../../binder/RowMenu.svelte';
  import { sceneWhen } from './labels';

  let {
    node,
    row,
    statuses,
    beat = null,
    beatLabel = null,
    echo = null,
    synopses = false,
    focusable = false,
    open = false,
    selected = false,
    renaming = false,
    menu = null,
    onkey,
    onfocus,
    onselect,
    onopen,
    onmenu,
    onrename,
  }: {
    node: BinderNode;
    row: string;
    statuses: readonly TagDef[];
    beat?: string | null;
    beatLabel?: string | null;
    echo?: { numeral: string; name: string; dye: string } | null;
    synopses?: boolean;
    focusable?: boolean;
    open?: boolean;
    selected?: boolean;
    renaming?: boolean;
    menu?: MenuItem[] | null;
    onkey: (e: KeyboardEvent) => void;
    onfocus: () => void;
    onselect: () => void;
    onopen: () => void;
    onmenu: (open: boolean) => void;
    onrename: (title: string | null) => void;
  } = $props();

  const uid = $props.id();
  const status = $derived(findTag(statuses, node.status));
  const statusText = $derived(status ? tagName(status, 'status') : t('status.none'));
  const count = $derived(stats.pick(node.counts));
  const stub = $derived(sameTag(node.status, 'idea') && count === 0);
  const countText = $derived(stub ? t('plot.stub') : formatCount(count, stats.unit));
  const pov = $derived(displayValue(node.meta.pov).trim());
  const when = $derived(sceneWhen(displayValue(node.meta.story_date), displayValue(node.meta.story_sort)));
  const synopsis = $derived(node.synopsis?.trim() ?? '');
  const label = $derived(
    echo
      ? t('plot.echoLabel', { title: node.title, plotline: echo.name })
      : t('plot.cardLabel', { title: node.title, status: statusText, count: countText }),
  );
  let draft = $state('');

  function onRenameKey(e: KeyboardEvent) {
    if (isImeKey(e)) return;
    if (!isAppShortcut(e)) e.stopPropagation();
    if (e.key === 'Enter') {
      e.preventDefault();
      onrename(draft);
    } else if (e.key === 'Escape') {
      e.preventDefault();
      onrename(null);
    }
  }
</script>

<!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions, a11y_click_events_have_key_events (a roving-tabindex grid; the grid handles the keys) -->
<div
  class="card c-{status?.color ?? 'none'}"
  class:echo={!!echo}
  class:unset={!status}
  class:stub
  class:is-open={open}
  class:sel={selected}
  class:menu-open={!!menu || renaming}
  role="listitem"
  tabindex={focusable ? 0 : -1}
  aria-label={label}
  aria-current={selected ? 'true' : undefined}
  data-testid="plot-card"
  data-id={node.id}
  data-status={node.status ?? undefined}
  data-stub={stub ? 'true' : 'false'}
  data-beat={beat ?? undefined}
  data-echo={echo ? 'true' : undefined}
  data-tip-rich="card"
  data-grid-card
  data-flip-id="{row}:{node.id}"
  style:--prim-c={echo ? `var(--${echo.dye})` : undefined}
  onkeydown={onkey}
  ondblclick={(e) => {
    if (!(e.target as Element).closest('[data-no-drag], input')) onopen();
  }}
  onclick={(e) => {
    if (!(e.target as Element).closest('[data-no-drag], [data-sortable-handle], input')) onselect();
  }}
  onfocus={(e) => {
    if (e.target === e.currentTarget) onfocus();
  }}
>
  {#if echo}
    <span class="e-arr" aria-hidden="true">↳</span>
    <em id="{uid}-t" data-testid="plot-card-title">{node.title}</em>
    <span class="e-src" aria-hidden="true">{echo.numeral}</span>
  {:else}
    {#if beatLabel}
      <span class="beat" data-testid="plot-card-beat"><i aria-hidden="true"></i>{beatLabel}</span>
    {/if}
    {#if renaming}
      <input
        class="rename"
        data-no-drag
        data-testid="plot-card-rename"
        aria-label={t('binder.renameLabel', { title: node.title })}
        maxlength="200"
        value={node.title}
        oninput={(e) => (draft = e.currentTarget.value.replace(/[\r\n]+/g, ' '))}
        onkeydown={onRenameKey}
        onblur={() => onrename(draft)}
        {@attach (el: HTMLInputElement) => {
          draft = node.title;
          el.focus();
          el.select();
        }}
      />
    {:else}
      <h4 id="{uid}-t" data-testid="plot-card-title">{node.title}</h4>
    {/if}
    {#if synopses}
      <div class="syn-wrap" aria-hidden={synopsis ? undefined : 'true'}>
        <div><p class="syn" class:empty={!synopsis} data-testid="plot-card-synopsis">{synopsis || t('plot.noSynopsis')}</p></div>
      </div>
    {/if}
    <div class="foot">
      <span class="st" data-testid="plot-card-status"><i aria-hidden="true"></i>{statusText}</span>
      <span class="w" data-testid="plot-card-count">{countText}</span>
    </div>
    {#if pov || when.text}
      <div class="cue" data-testid="plot-card-cue">
        {#if pov}<b>{pov}</b>{/if}{#if pov && when.text}<span aria-hidden="true">{' · '}</span>{/if}{#if when.text}<span class:sort={when.sort}>{when.text}</span>{/if}
      </div>
    {/if}
  {/if}
  <button
    class="more"
    class:shown={!!menu}
    tabindex="-1"
    data-no-drag
    aria-label={t('plot.menu.label', { name: node.title })}
    aria-haspopup="menu"
    aria-expanded={!!menu}
    onclick={() => onmenu(!menu)}
  ></button>
  {#if menu}
    <RowMenu label={t('plot.menu.label', { name: node.title })} testid="plot-card-menu" items={menu} onclose={() => onmenu(false)} />
  {/if}
</div>

<style>
  .card {
    position: relative;
    z-index: 2;
    contain: layout style;
    background: var(--bg-raise);
    border: 1px solid var(--line-soft);
    border-top: 2px solid var(--c);
    border-radius: 2px;
    padding: 6px 10px 7px;
    cursor: pointer;
    outline: none;
    box-shadow:
      0 1px 0 var(--line-soft),
      0 5px 6px -5px var(--shadow);
    transition:
      background-color 0.15s var(--ease),
      border-color 0.15s var(--ease),
      box-shadow 0.15s var(--ease);
  }
  .c-none {
    --c: var(--nezumi);
  }
  .card:hover {
    background: var(--bg-hover);
    border-color: var(--line);
    border-top-color: var(--c);
    z-index: 4;
  }
  .card:focus-visible {
    border-color: color-mix(in oklch, var(--akari) 70%, transparent);
    box-shadow: 0 0 0 1px color-mix(in oklch, var(--akari) 45%, transparent);
  }
  .card.sel,
  .card.sel:hover {
    border-color: var(--akari);
    border-top-color: var(--akari);
    box-shadow: 0 0 0 1px color-mix(in oklch, var(--akari) 38%, transparent);
    z-index: 5;
  }
  .card.sel::before {
    content: '';
    position: absolute;
    left: -6px;
    top: 7px;
    bottom: 7px;
    width: 2px;
    border-radius: 2px;
    background: var(--akari);
  }
  .card.is-open:not(.sel) {
    border-color: color-mix(in oklch, var(--akari) 50%, transparent);
  }
  .card:global(.is-lit) {
    border-color: var(--akari);
    box-shadow: 0 0 0 2px color-mix(in oklch, var(--akari) 40%, transparent);
    z-index: 6;
  }
  .card.menu-open {
    z-index: 7;
    contain: none;
  }
  .card:global([data-dragging='true']) {
    opacity: 0.4;
  }
  .beat {
    display: flex;
    align-items: center;
    gap: 5px;
    margin-bottom: 3px;
    font-size: 10px;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: var(--ink-2);
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  .beat i {
    flex: none;
    width: 5px;
    height: 5px;
    transform: rotate(45deg);
    background: var(--row-c, var(--fuji));
  }
  h4 {
    font-family: var(--serif);
    font-weight: 400;
    font-size: 14.5px;
    line-height: 1.25;
    margin: 0;
    color: var(--ink);
    font-variation-settings: 'opsz' 18;
    overflow-wrap: anywhere;
    padding-right: 16px;
  }
  .rename {
    width: 100%;
    margin: -2px -5px 2px;
    padding: 1px 4px;
    background: var(--bg);
    border: 1px solid color-mix(in oklch, var(--akari) 55%, transparent);
    border-radius: 3px;
    font-family: var(--serif);
    font-size: 14.5px;
    line-height: 1.25;
    color: var(--ink);
    outline: none;
  }
  .syn-wrap {
    display: grid;
    grid-template-rows: 1fr;
    animation: syn-in 0.28s var(--ease);
  }
  .syn-wrap > div {
    overflow: hidden;
    min-height: 0;
  }
  @keyframes syn-in {
    from {
      grid-template-rows: 0fr;
      opacity: 0;
    }
  }
  .syn {
    margin: 5px 0 0;
    padding-top: 4px;
    border-top: 1px dotted var(--line);
    font-family: var(--serif);
    font-style: italic;
    font-size: 12.5px;
    line-height: 1.4;
    color: var(--ink-2);
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }
  .syn.empty {
    color: var(--ink-3);
  }
  .foot {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 8px;
    margin-top: 5px;
    font-size: 11.5px;
    color: var(--ink-3);
    font-variant-numeric: tabular-nums;
  }
  .st {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    min-width: 0;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .st i {
    flex: none;
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: var(--c);
  }
  .unset .st i,
  .stub .st i {
    background: transparent;
    box-shadow: inset 0 0 0 1px var(--nezumi);
  }
  .w {
    white-space: nowrap;
  }
  .cue {
    margin-top: 2px;
    font-size: 11px;
    color: var(--ink-3);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .cue .sort {
    font-family: var(--serif);
    font-style: italic;
    color: var(--ink-3);
  }
  .cue b {
    font-weight: 400;
    font-family: var(--serif);
    font-size: 12px;
    color: color-mix(in oklch, var(--kaki) 82%, var(--ink));
  }
  .stub {
    border-style: dashed;
    border-color: color-mix(in oklch, var(--nezumi) 58%, transparent);
    border-top: 2px dashed var(--nezumi);
    background: color-mix(in oklab, var(--bg-raise) 52%, var(--bg));
    box-shadow: none;
  }
  .stub:hover {
    background: color-mix(in oklab, var(--bg-hover) 68%, var(--bg));
  }
  .stub h4 {
    font-style: italic;
    color: var(--ink-2);
  }
  .stub .w {
    font-family: var(--serif);
    font-style: italic;
  }
  .echo {
    display: flex;
    align-items: baseline;
    gap: 6px;
    padding: 4px 8px;
    background: color-mix(in oklab, var(--bg-drawer) 88%, transparent);
    border: 1px dashed var(--line);
    border-radius: 3px;
    box-shadow: none;
    color: var(--ink-2);
    font-size: 12.5px;
  }
  .echo:hover,
  .echo:global(.is-lit) {
    border-color: var(--akari);
    background: color-mix(in oklab, var(--bg-drawer) 88%, transparent);
    color: var(--ink);
  }
  .echo .e-arr {
    flex: none;
    color: var(--prim-c, var(--ink-3));
  }
  .echo em {
    flex: 1;
    min-width: 0;
    font-family: var(--serif);
    font-style: italic;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
    padding-inline-end: 2px;
  }
  .echo .e-src {
    flex: none;
    font-family: var(--serif);
    font-style: italic;
    font-size: 11.5px;
    color: var(--ink-3);
  }
  :global(.arming) .card:not(.echo),
  :global(.beat-drag) .card:not(.echo) {
    outline: 1px dashed var(--akari);
    outline-offset: 2px;
    cursor: copy;
  }
  :global(.arming) .card:not(.echo):hover,
  .card:global(.drop-over) {
    outline: 1.5px solid var(--akari);
    background: color-mix(in oklch, var(--akari) 10%, var(--bg-raise));
  }
  :global(.arming) .card:not(.echo):focus-visible {
    background: color-mix(in oklch, var(--akari) 10%, var(--bg-raise));
  }
  .more {
    position: absolute;
    top: 4px;
    right: 4px;
    width: 22px;
    height: 20px;
    min-width: 0;
    min-height: 0;
    border-radius: 4px;
    color: var(--ink-3);
    opacity: 0;
    transition: opacity 0.2s;
  }
  .more::before {
    content: '';
    position: absolute;
    left: 5px;
    top: 8px;
    width: 12px;
    height: 4px;
    background: radial-gradient(circle, currentColor 1.1px, transparent 1.5px) 0 50% / 4px 4px repeat-x;
  }
  .card:hover .more,
  .card:focus-within .more,
  .more.shown {
    opacity: 1;
  }
  .more:hover {
    color: var(--ink);
    background: var(--bg);
  }
  .card.echo .more {
    position: relative;
    top: auto;
    right: auto;
    flex: none;
    align-self: center;
    margin-left: 2px;
  }
  .card.echo .more::before {
    left: 50%;
    top: 50%;
    transform: translate(-50%, -50%);
  }
  .card :global([role='menu'][data-testid='plot-card-menu']) {
    right: 0;
  }
  .card :global([role='menu'][data-testid='plot-card-menu']:not(.up)) {
    top: 26px;
  }
  :global(:is([data-platform='android'], [data-platform='ios'])) .card:not(.echo) {
    min-height: 44px;
  }
  :global(:is([data-platform='android'], [data-platform='ios'])) .card.echo {
    min-height: 44px;
    padding: 2px 4px 2px 8px;
    align-items: center;
  }
  :global(:is([data-platform='android'], [data-platform='ios'])) .card.echo .more {
    position: relative;
    top: auto;
    right: auto;
    width: 32px;
    height: 36px;
    min-width: 32px;
    min-height: 36px;
  }
  :global(:is([data-platform='android'], [data-platform='ios'])) .card.echo .more::after {
    content: '';
    position: absolute;
    inset: -4px -6px;
  }
  :global(:is([data-platform='android'], [data-platform='ios'])) h4 {
    padding-right: 26px;
  }
  @media (prefers-reduced-motion: reduce) {
    .card,
    .more {
      transition: none;
    }
    .syn-wrap {
      animation: none;
    }
  }
</style>
