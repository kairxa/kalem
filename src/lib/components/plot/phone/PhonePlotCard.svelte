<script lang="ts">
  import { longPress } from '../../../actions/longPress';
  import { t } from '../../../i18n';
  import type { BinderNode } from '../../../ipc';
  import { NO_PLOTLINE } from '../../../plot/grid';
  import RowMenu, { type MenuItem } from '../../binder/RowMenu.svelte';
  import Icon from '../../ui/Icon.svelte';
  import { onBackEvent, type PhoneCardView } from './phonePlotHelpers';

  let {
    node,
    view,
    showSynopses,
    armed,
    isOpen,
    lit,
    renaming,
    renameDraft,
    menuOpen,
    menuItems,
    ontap,
    onmenuopen,
    onmenuclose,
    onrenamedraft,
    oncommitrename,
  }: {
    node: BinderNode;
    view: PhoneCardView;
    showSynopses: boolean;
    armed: boolean;
    isOpen: boolean;
    lit: boolean;
    renaming: boolean;
    renameDraft: string;
    menuOpen: boolean;
    menuItems: MenuItem[] | null;
    ontap: () => void;
    onmenuopen: (open: boolean) => void;
    onmenuclose: () => void;
    onrenamedraft: (value: string) => void;
    oncommitrename: (save: boolean) => void;
  } = $props();
</script>

<li
  class="pc c-{view.dye}"
  class:stub={view.stub}
  class:arming={armed}
  class:is-open={isOpen}
  class:lit
  class:menu-open={menuOpen}
  data-testid="plot-phone-card"
  data-id={node.id}
  data-beat={view.beatId ?? undefined}
>
  {#if isOpen}
    <span class="pc-open-tag" data-testid="plot-open-tag">{t('board.openTag')}</span>
  {/if}
  {#if renaming}
    <div class="pc-rename-wrap">
      <input
        class="pc-rename"
        data-testid="plot-card-rename"
        aria-label={t('binder.renameLabel', { title: node.title })}
        maxlength="200"
        value={renameDraft}
        oninput={(e) => onrenamedraft(e.currentTarget.value)}
        {@attach onBackEvent(() => oncommitrename(true))}
        onkeydown={(e) => {
          if (e.key === 'Enter') {
            e.preventDefault();
            oncommitrename(true);
          } else if (e.key === 'Escape') {
            e.preventDefault();
            oncommitrename(false);
          }
        }}
        onblur={() => oncommitrename(true)}
        {@attach (el: HTMLInputElement) => {
          el.focus();
          el.select();
        }}
      />
    </div>
  {:else}
    <button
      type="button"
      class="pc-main"
      data-testid="plot-phone-card-open"
      onclick={ontap}
      use:longPress={{ enabled: !renaming && !armed, onPress: () => onmenuopen(true) }}
    >
      {#if view.beatLabel}
        <span class="pc-beat" data-testid="plot-card-beat">
          <i aria-hidden="true"></i>
          <span>{view.beatLabel}</span>
        </span>
      {/if}
      <span class="pc-title" data-testid="plot-card-title">{node.title}</span>
      <span class="pc-rule" aria-hidden="true"></span>
      {#if showSynopses}
        <span class="pc-syn" class:empty={!view.synopsis} data-testid="plot-card-synopsis">
          {view.synopsis || t('plot.noSynopsis')}
        </span>
      {/if}
      <span class="pc-foot">
        <span class="pc-st c-{view.statusColor}" class:unset={view.statusUnset} data-testid="plot-card-status">
          <i aria-hidden="true"></i><span>{view.statusText}</span>
        </span>
        {#if view.primary !== NO_PLOTLINE}
          <span class="pc-pl c-{view.dye}">
            <i aria-hidden="true"></i><span>{view.plotlineLabel}</span>
          </span>
        {/if}
        <span class="pc-w" data-testid="plot-card-count">{view.countText}</span>
      </span>
      {#if view.pov || view.whenText}
        <span class="pc-cue">
          {#if view.pov}<b>{view.pov}</b>{/if}{#if view.pov && view.whenText}{' · '}{/if}{#if view.whenText}<span>{view.whenText}</span>{/if}
        </span>
      {/if}
    </button>
  {/if}
  <div class="pc-act">
    <button
      type="button"
      class="pc-more"
      data-testid="plot-phone-card-menu"
      aria-label={t('plot.menu.label', { name: node.title })}
      aria-haspopup="menu"
      aria-expanded={menuOpen}
      onclick={() => onmenuopen(!menuOpen)}
    >
      <Icon name="more" size={16} />
    </button>
    {#if menuOpen && menuItems}
      <RowMenu
        label={t('plot.menu.label', { name: node.title })}
        testid="plot-card-menu"
        items={menuItems}
        onclose={onmenuclose}
      />
    {/if}
  </div>
</li>

<style>
  .pc {
    position: relative;
    display: flex;
    align-items: stretch;
    background: var(--bg-raise);
    border: 1px solid var(--line-soft);
    border-radius: var(--radius-card);
    min-width: 0;
    box-shadow:
      inset 0 1px 0 color-mix(in oklch, white 3.5%, transparent),
      0 1px 1px color-mix(in oklch, var(--shadow) 35%, transparent),
      0 10px 22px -16px color-mix(in oklch, var(--shadow) 80%, transparent);
    transition:
      border-color 0.2s var(--ease),
      background-color 0.2s var(--ease),
      transform 0.14s var(--ease);
  }
  .pc.stub {
    border-style: dashed;
    background: color-mix(in oklab, var(--bg-raise) 55%, var(--bg));
  }
  .pc.arming {
    border-color: color-mix(in oklch, var(--akari) 70%, var(--line));
  }
  .pc.is-open,
  .pc.lit {
    border-color: color-mix(in oklch, var(--akari) 55%, transparent);
  }
  .pc-main:active {
    background: color-mix(in oklch, var(--bg-hover) 55%, transparent);
  }
  :global(html[data-theme-id='utsuwa-light']) .pc {
    background: color-mix(in oklch, var(--bg) 68%, white);
    border-color: var(--line);
    box-shadow:
      inset 0 1px 0 color-mix(in oklch, white 65%, transparent),
      0 1px 2px color-mix(in oklch, var(--shadow) 22%, transparent),
      0 10px 22px -18px color-mix(in oklch, var(--shadow) 42%, transparent);
  }
  :global(html[data-theme-id='utsuwa-light']) .pc.is-open,
  :global(html[data-theme-id='utsuwa-light']) .pc.lit {
    border-color: color-mix(in oklch, var(--akari) 65%, transparent);
  }
  .pc-open-tag {
    position: absolute;
    top: -10px;
    left: 12px;
    font-size: 11px;
    color: var(--akari);
    background: var(--bg);
    padding: 0 6px;
    letter-spacing: 0.06em;
    text-transform: uppercase;
    line-height: 18px;
    pointer-events: none;
  }
  .pc-rule {
    display: block;
    width: 100%;
    height: 2px;
    margin: 4px 0 3px;
    border-radius: 1px;
    background: var(--c, var(--nezumi));
    opacity: 0.85;
  }
  .pc.menu-open {
    z-index: 6;
  }
  .pc-main {
    flex: 1;
    min-width: 0;
    min-height: 44px;
    padding: 9px 6px 9px 12px;
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 3px;
    text-align: left;
  }
  .pc-beat {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    font-size: 11px;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: var(--ink-2);
    max-width: 100%;
  }
  .pc-beat i {
    flex: none;
    width: 5px;
    height: 5px;
    transform: rotate(45deg);
    background: var(--c, var(--akari));
  }
  .pc-beat span {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .pc-title {
    font-family: var(--serif);
    font-size: 16px;
    line-height: 1.28;
    color: var(--ink);
    overflow-wrap: anywhere;
  }
  .pc.stub .pc-title {
    font-style: italic;
    color: var(--ink-2);
  }
  .pc-syn {
    margin-top: 2px;
    padding-top: 4px;
    border-top: 1px dotted var(--line);
    width: 100%;
    font-family: var(--serif);
    font-style: italic;
    font-size: 13px;
    line-height: 1.42;
    color: var(--ink-2);
    display: -webkit-box;
    -webkit-line-clamp: 3;
    line-clamp: 3;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }
  .pc-syn.empty {
    color: var(--ink-3);
  }
  .pc-foot {
    width: 100%;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 4px 10px;
    margin-top: 2px;
    font-size: 12px;
    color: var(--ink-3);
    font-variant-numeric: tabular-nums;
  }
  .pc-st,
  .pc-pl {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    min-width: 0;
  }
  .pc-st i,
  .pc-pl i {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: var(--c, var(--nezumi));
    flex: none;
  }
  .pc-st.c-none {
    --c: var(--nezumi);
  }
  .pc-st.unset i {
    background: transparent;
    box-shadow: inset 0 0 0 1px var(--nezumi);
  }
  .pc-w {
    margin-left: auto;
    white-space: nowrap;
  }
  .pc-cue {
    font-size: 11.5px;
    color: var(--ink-3);
    max-width: 100%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .pc-cue b {
    font-weight: 400;
    font-family: var(--serif);
    font-size: 12.5px;
    color: color-mix(in oklch, var(--kaki) 82%, var(--ink));
  }
  .pc-act {
    position: relative;
    flex: none;
    display: flex;
    align-items: flex-start;
  }
  .pc-more {
    width: 44px;
    height: 44px;
    min-width: 44px;
    min-height: 44px;
    display: grid;
    place-items: center;
    color: var(--ink-3);
  }
  .pc-rename-wrap {
    flex: 1;
    min-width: 0;
    padding: 6px 6px 6px 10px;
    display: flex;
    align-items: center;
  }
  .pc-rename {
    width: 100%;
    min-height: 40px;
    padding: 4px 8px;
    border: 1px solid color-mix(in oklch, var(--akari) 60%, var(--line));
    border-radius: var(--radius-sm);
    background: var(--bg);
    color: var(--ink);
    font-family: var(--serif);
    font-size: 16px;
  }
  @media (prefers-reduced-motion: reduce) {
    .pc {
      transition: none;
    }
  }
</style>
