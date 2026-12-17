<script lang="ts">
  import { onDestroy, untrack } from 'svelte';
  import { autosize } from '../../actions/autosize';
  import { longPress } from '../../actions/longPress';
  import { isImeKey } from '../../editor/ime';
  import { t } from '../../i18n';
  import type { BinderNode } from '../../ipc';
  import { binder } from '../../stores/binder.svelte';
  import { codex } from '../../stores/codex.svelte';
  import { displayValue, oneLine } from '../../stores/fields';
  import { project } from '../../stores/project.svelte';
  import { formatCount, stats } from '../../stores/stats.svelte';
  import { isAppShortcut } from '../../stores/shortcuts';
  import { findTag, tagName } from '../../stores/tags';
  import { isMobileOs } from '../../platform';
  import RowMenu, { type MenuCloseReason, type MenuItem } from '../binder/RowMenu.svelte';
  import Icon from '../ui/Icon.svelte';

  let {
    node,
    num,
    open = false,
    focusable = false,
    editing = false,
    revealed = false,
    sortable = true,
    menu = null,
    onkey,
    onopen,
    onfocus,
    onedit,
    onsave,
    oncancel,
    onmenu,
  }: {
    node: BinderNode;
    num: string;
    open?: boolean;
    focusable?: boolean;
    editing?: boolean;
    revealed?: boolean;
    sortable?: boolean;
    menu?: MenuItem[] | null;
    onkey: (e: KeyboardEvent) => void;
    onopen: () => void;
    onfocus: () => void;
    onedit: () => void;
    onsave: (synopsis: string | null) => void;
    oncancel: () => void;
    onmenu: (open: boolean, reason?: MenuCloseReason) => void;
  } = $props();

  const EDIT_DELAY_MS = 240;

  const uid = $props.id();
  let editTimer: ReturnType<typeof setTimeout> | undefined;
  const status = $derived(findTag(project.info?.statuses ?? [], node.status));
  const label = $derived(findTag(project.info?.labels ?? [], node.label));
  const pov = $derived(codex.refText(displayValue(node.meta.pov)));
  let draft = $state('');
  let dirty = false;

  let flushOnDestroy: (() => void) | null = null;

  $effect(() => {
    if (!editing) {
      flushOnDestroy = null;
      return;
    }
    untrack(() => {
      draft = oneLine(node.synopsis);
      dirty = false;
      const id = node.id;
      const was = draft;
      flushOnDestroy = () => {
        const clean = oneLine(draft);
        if (dirty && clean !== was) void binder.setMeta(id, { synopsis: clean || null });
      };
    });
  });

  $effect(() => () => clearTimeout(editTimer));

  onDestroy(() => flushOnDestroy?.());

  const save = () => {
    const typed = dirty;
    dirty = false;
    flushOnDestroy = null;
    onsave(typed ? draft : null);
  };

  function onSynKey(e: KeyboardEvent) {
    if (isImeKey(e)) return;
    if (!isAppShortcut(e)) e.stopPropagation();
    if (e.key === 'Enter') {
      e.preventDefault();
      save();
    } else if (e.key === 'Escape') {
      e.preventDefault();
      dirty = false;
      flushOnDestroy = null;
      oncancel();
    }
  }
</script>

<!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions (a roving-tabindex card grid; the corkboard handles its keys) -->
<div
  class="card c-{status?.color ?? 'none'}"
  class:unset={!status}
  class:is-open={open}
  class:has-menu={!!menu}
  class:revealed
  role="listitem"
  tabindex={focusable ? 0 : -1}
  aria-labelledby="{uid}-t"
  data-testid="card"
  data-node-id={node.id}
  data-status={node.status ?? undefined}
  data-open={open ? 'true' : undefined}
  data-sortable-id={node.id}
  data-flip-id={node.id}
  onkeydown={onkey}
  oncontextmenu={(e) => {
    if ((e.target as Element).closest('input, textarea, [contenteditable], [role="menu"]')) return;
    e.preventDefault();
    onmenu(true);
  }}
  use:longPress={{ enabled: !editing, onPress: () => onmenu(true) }}
  onclick={(e) => {
    if (!isMobileOs() || editing) return;
    const el = e.target as Element;
    if (el.closest('[data-no-drag], [data-sortable-handle], textarea, button, [role="menu"], .syn, h3')) return;
    onopen();
  }}
  ondblclick={(e) => {
    clearTimeout(editTimer);
    if (!(e.target as Element).closest('[data-no-drag], textarea')) onopen();
  }}
  onfocus={(e) => {
    if (e.target === e.currentTarget) onfocus();
  }}
>
  {#if open}<span class="open-tag" data-testid="card-open-tag">{t('board.openTag')}</span>{/if}
  <div class="top">
    {#if isMobileOs() && sortable}
      <span
        class="drag-handle"
        data-sortable-handle
        data-testid="card-drag-handle"
        role="img"
        aria-label={t('mobile.dragHandle', { title: node.title })}
      >
        <Icon name="grip" size={14} />
      </span>
    {/if}
    <span class="num" data-testid="card-num">{num}</span>
    {#if node.doc_type === 'vn'}
      <span class="vn" data-testid="card-vn"><Icon name="script" size={12} />{t('board.vn')}</span>
    {:else if node.doc_type === 'comic'}
      <span class="vn" data-testid="card-comic"><Icon name="script" size={12} />{t('board.comic')}</span>
    {/if}
    <span class="st" data-testid="card-status"><i aria-hidden="true"></i>{status ? tagName(status, 'status') : t('status.none')}</span>
  </div>
  <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_noninteractive_element_interactions -->
  <h3
    id="{uid}-t"
    data-testid="card-title"
    onclick={() => {
      if (isMobileOs()) onopen();
    }}
  >{node.title}</h3>
  <div class="rule" aria-hidden="true"></div>
  {#if editing}
    <textarea
      class="syn-input"
      rows="3"
      data-no-drag
      data-testid="card-synopsis-input"
      aria-label={t('board.synopsisOf', { title: node.title })}
      placeholder={t('inspector.addSynopsis')}
      bind:value={draft}
      use:autosize
      onkeydown={onSynKey}
      oninput={() => {
        dirty = true;
        draft = draft.replace(/[\r\n]+/g, ' ');
      }}
      onblur={save}
      {@attach (el) => el.focus()}
    ></textarea>
  {:else}
    <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_noninteractive_element_interactions (F2 edits from the keyboard) -->
    <p
      class="syn"
      class:empty={!node.synopsis}
      data-testid="card-synopsis"
      onclick={(e) => {
        clearTimeout(editTimer);
        if (e.detail < 2) editTimer = setTimeout(onedit, EDIT_DELAY_MS);
      }}
    >
      {node.synopsis || t('board.noSynopsis')}
    </p>
  {/if}
  <div class="foot">
    {#if pov}
      <span class="pov" data-testid="card-pov"><Icon name="person" size={13} />{pov}</span>
    {/if}
    {#if label}
      <span class="lbl c-{label.color}" data-testid="card-label"><i aria-hidden="true"></i>{tagName(label, 'label')}</span>
    {/if}
    <span class="w" data-testid="card-count">{formatCount(stats.pick(node.counts), stats.unit)}</span>
  </div>
  <button
    class="more"
    class:shown={!!menu}
    tabindex="-1"
    data-no-drag
    data-no-longpress
    data-testid="card-menu"
    aria-label={t('binder.actions', { title: node.title })}
    aria-haspopup="menu"
    aria-expanded={!!menu}
    onclick={() => onmenu(!menu)}
  >
    <Icon name="more" size={14} />
  </button>
  {#if menu}
    <RowMenu
      label={t('binder.actions', { title: node.title })}
      testid="card-menu-list"
      items={menu}
      onclose={(reason) => {
        onmenu(false, reason);
      }}
    />
  {/if}
</div>

<style>
  .card {
    position: relative;
    background: var(--bg-raise);
    border: 1px solid var(--line-soft);
    border-radius: var(--radius-card);
    padding: 16px 20px 14px;
    min-height: 236px;
    display: flex;
    flex-direction: column;
    cursor: pointer;
    outline: none;
    box-shadow:
      inset 0 1px 0 oklch(1 0 0 / 0.035),
      0 1px 1px color-mix(in oklch, var(--shadow) 35%, transparent),
      0 10px 22px -16px color-mix(in oklch, var(--shadow) 80%, transparent);
    transition:
      transform 0.28s var(--ease),
      box-shadow 0.28s var(--ease),
      background-color 0.28s,
      border-color 0.28s;
  }
  .card::before {
    content: '';
    position: absolute;
    inset: 0;
    border-radius: inherit;
    pointer-events: none;
    opacity: 0.07;
    mix-blend-mode: screen;
    background-image: url("data:image/svg+xml;utf8,<svg xmlns='http://www.w3.org/2000/svg' width='160' height='160'><filter id='n'><feTurbulence type='fractalNoise' baseFrequency='.9' numOctaves='2' stitchTiles='stitch'/><feColorMatrix values='0 0 0 0 1  0 0 0 0 .95  0 0 0 0 .85  0 0 0 .55 0'/></filter><rect width='100%' height='100%' filter='url(%23n)'/></svg>");
  }
  .card:hover {
    transform: translateY(-3px);
    background: var(--bg-hover);
    border-color: var(--line);
    box-shadow:
      inset 0 1px 0 oklch(1 0 0 / 0.05),
      0 2px 2px color-mix(in oklch, var(--shadow) 30%, transparent),
      0 22px 34px -18px color-mix(in oklch, var(--shadow) 90%, transparent);
  }
  .card:focus-visible {
    border-color: color-mix(in oklch, var(--akari) 75%, transparent);
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 2px;
  }
  .card.is-open {
    border-color: color-mix(in oklch, var(--akari) 55%, transparent);
  }
  .card.has-menu {
    z-index: 15;
    transform: none;
  }
  .card.revealed {
    border-color: var(--akari);
  }
  :global(html[data-theme-id='utsuwa-light']) .card {
    background: color-mix(in oklch, var(--bg) 68%, white);
    border-color: var(--line);
    box-shadow:
      inset 0 1px 0 color-mix(in oklch, white 65%, transparent),
      0 1px 2px color-mix(in oklch, var(--shadow) 22%, transparent),
      0 10px 22px -18px color-mix(in oklch, var(--shadow) 42%, transparent);
  }
  :global(html[data-theme='light']) .card::before {
    mix-blend-mode: multiply;
    opacity: 0.03;
  }
  :global(html[data-theme-id='utsuwa-light']) .card:hover {
    background: color-mix(in oklch, var(--bg) 42%, white);
    border-color: color-mix(in oklch, var(--ink-3) 55%, var(--line));
    box-shadow:
      inset 0 1px 0 color-mix(in oklch, white 80%, transparent),
      0 3px 6px color-mix(in oklch, var(--shadow) 20%, transparent),
      0 18px 28px -18px color-mix(in oklch, var(--shadow) 50%, transparent);
  }
  :global(html[data-theme='light']) .card.is-open {
    border-color: color-mix(in oklch, var(--akari) 65%, transparent);
  }
  .card:global(.sortable-source) {
    opacity: 0.4;
  }
  .c-none {
    --c: var(--line);
  }
  .top {
    display: flex;
    align-items: center;
    gap: 10px;
    font-size: 12px;
    color: var(--ink-3);
    min-height: 20px;
    transition: padding-right 0.16s var(--ease);
  }
  .card:hover .top,
  .card:focus-within .top,
  .card.has-menu .top {
    padding-right: 28px;
  }
  .num {
    font-family: var(--serif);
    font-size: 15px;
    color: var(--ink-2);
    font-variant-numeric: lining-nums;
  }
  .is-open .num {
    color: var(--akari);
  }
  .st {
    margin-left: auto;
    display: flex;
    align-items: center;
    gap: 6px;
    color: var(--c);
    letter-spacing: 0.04em;
    white-space: nowrap;
  }
  .st i {
    width: 8px;
    height: 8px;
    border-radius: 2px;
    background: var(--c);
  }
  .unset .st {
    color: var(--ink-3);
  }
  .unset .st i {
    background: transparent;
    box-shadow: inset 0 0 0 1px var(--ink-3);
  }
  .vn {
    display: flex;
    align-items: center;
    gap: 5px;
    color: var(--ai);
    border: 1px solid color-mix(in oklch, var(--ai) 40%, transparent);
    border-radius: 4px;
    padding: 0 6px 0 4px;
    line-height: 19px;
    white-space: nowrap;
  }
  h3 {
    font-family: var(--serif);
    font-weight: 400;
    font-size: 20px;
    line-height: 1.25;
    margin: 9px 0 10px;
    color: var(--ink);
    font-variation-settings: 'opsz' 24;
    overflow-wrap: anywhere;
    text-wrap: balance;
  }
  .rule {
    height: 2px;
    background: var(--c);
    background: oklch(from var(--c) calc(l - 0.04) calc(c * 1.7) h);
    margin: 0 -20px 12px;
    opacity: 0.9;
  }
  .syn {
    font-family: var(--serif);
    font-size: 15px;
    line-height: 1.55;
    color: var(--ink-2);
    margin: 0;
    flex: 1;
    font-variation-settings: 'opsz' 14;
    display: -webkit-box;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 6;
    line-clamp: 6;
    overflow: hidden;
    cursor: text;
    overflow-wrap: anywhere;
  }
  :global(html:is([data-platform='android'], [data-platform='ios'])) .syn {
    text-wrap: pretty;
  }
  .syn.empty {
    color: var(--ink-3);
    font-style: italic;
  }
  .syn-input {
    flex: 1;
    resize: none;
    overflow: hidden;
    margin: -6px -8px;
    padding: 5px 7px;
    min-height: 96px;
    background: var(--bg);
    border: 1px solid color-mix(in oklch, var(--akari) 60%, transparent);
    border-radius: 4px;
    font-family: var(--serif);
    font-size: 15px;
    line-height: 1.55;
    color: var(--ink);
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: -1px;
    font-variation-settings: 'opsz' 14;
  }
  .syn-input::placeholder {
    color: var(--ink-3);
  }
  .foot {
    display: flex;
    align-items: center;
    gap: 10px;
    margin-top: 14px;
    font-size: 13px;
    color: var(--ink-3);
    font-variant-numeric: tabular-nums;
  }
  .pov {
    display: flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .pov :global(svg) {
    flex: none;
    color: var(--kaki);
  }
  .lbl {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: 12px;
    color: var(--ink-3);
  }
  .lbl i {
    flex: none;
    width: 6px;
    height: 6px;
    border-radius: 2px;
    background: var(--c);
  }
  .w {
    flex: none;
    margin-left: auto;
    white-space: nowrap;
  }
  .open-tag {
    position: absolute;
    top: -10px;
    left: 16px;
    font-size: 12px;
    color: var(--akari);
    background: var(--bg);
    padding: 0 6px;
    letter-spacing: 0.06em;
    text-transform: uppercase;
    line-height: 18px;
  }
  .more {
    position: absolute;
    top: 14px;
    right: 14px;
    width: 24px;
    height: 24px;
    display: grid;
    place-items: center;
    border-radius: var(--radius-sm);
    background: transparent;
    border: 1px solid transparent;
    color: var(--ink-3);
    opacity: 0;
    pointer-events: none;
    transition:
      opacity 0.16s,
      color 0.16s,
      background-color 0.16s,
      border-color 0.16s;
  }
  .card:hover .more,
  .card:focus-within .more,
  .more.shown {
    opacity: 1;
    pointer-events: auto;
  }
  .more:hover,
  .more.shown {
    color: var(--ink);
    background: var(--bg-hover);
    border-color: var(--line);
  }
  .more:focus-visible {
    color: var(--ink);
    background: var(--bg-hover);
    border-color: var(--ink-3);
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 1px;
  }
  .card :global([role='menu'][data-testid='card-menu-list']) {
    right: 14px;
    background: var(--bg-drawer);
    border-color: color-mix(in oklch, var(--ink-3) 34%, var(--line));
    box-shadow:
      0 3px 10px color-mix(in oklch, var(--shadow) 50%, transparent),
      0 18px 36px -10px color-mix(in oklch, var(--shadow) 92%, transparent);
  }
  .card :global([role='menu'][data-testid='card-menu-list']:not(.up)) {
    top: 42px;
  }
  :global(html[data-theme='light']) .card :global([role='menu'][data-testid='card-menu-list']) {
    background: color-mix(in oklch, var(--bg) 25%, white);
    border-color: color-mix(in oklch, var(--ink-3) 32%, var(--line));
    box-shadow:
      0 3px 10px color-mix(in oklch, var(--shadow) 22%, transparent),
      0 16px 32px -12px color-mix(in oklch, var(--shadow) 46%, transparent);
  }
  @media (prefers-reduced-motion: reduce) {
    .card,
    .top,
    .more {
      transition: none;
    }
    .card:hover {
      transform: none;
    }
  }
</style>
