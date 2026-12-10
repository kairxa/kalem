<script lang="ts">
  import { itemLabel, type FormatItem } from '../editor/formatItems';
  import { t } from '../i18n';
  import Glyph from '../components/format/Glyph.svelte';
  import Icon from '../components/ui/Icon.svelte';
  import { mobile } from './hooks.svelte';
  import MobileFormatButton from './MobileFormatButton.svelte';
  import { isActiveFormatItem, isEnabledFormatItem, runSpineFormat, splitFormatBarItems } from './spineFormat';

  let {
    allItems,
    thesaurusItem,
    formatTick,
    ontick,
  }: {
    allItems: FormatItem[];
    thesaurusItem: FormatItem | undefined;
    formatTick: number;
    ontick: () => void;
  } = $props();

  let moreBtn = $state<HTMLButtonElement>();
  let fmtBarEl = $state<HTMLDivElement>();
  let fmtInnerWidth = $state(0);

  function syncFmtWidth(): void {
    const el = fmtBarEl;
    if (!el) {
      fmtInnerWidth = 0;
      return;
    }
    const cs = getComputedStyle(el);
    const padX = (parseFloat(cs.paddingLeft) || 0) + (parseFloat(cs.paddingRight) || 0);
    fmtInnerWidth = Math.max(0, el.clientWidth - padX);
  }

  $effect(() => {
    const el = fmtBarEl;
    if (!el) {
      fmtInnerWidth = 0;
      return;
    }
    syncFmtWidth();
    const ro = typeof ResizeObserver !== 'undefined' ? new ResizeObserver(syncFmtWidth) : null;
    ro?.observe(el);
    return () => ro?.disconnect();
  });

  const fmtAvailWidth = $derived(fmtInnerWidth > 0 ? fmtInnerWidth : Math.max(0, mobile.viewportWidth - 12));
  const split = $derived(splitFormatBarItems(allItems, thesaurusItem, fmtAvailWidth));

  function handleRun(item: FormatItem): void {
    runSpineFormat(item, { moreBtn, onTick: ontick });
  }
</script>

<div class="m-spine turned" bind:this={fmtBarEl} role="toolbar" aria-label={t('format.bubble')} data-testid="mobile-format-bar" data-mode="format">
  {#each split.primary as item, idx (item.id)}
    {#if idx > 0 && idx === split.firstNoteIdx}
      <i class="m-fmt-sep" aria-hidden="true"></i>
    {/if}
    <MobileFormatButton
      {item}
      active={isActiveFormatItem(item, formatTick)}
      enabled={isEnabledFormatItem(item, formatTick)}
      onrun={() => handleRun(item)}
    />
  {/each}
  {#if split.overflow.length}
    <button
      type="button"
      class="m-fmt"
      class:on={mobile.formatMoreOpen}
      bind:this={moreBtn}
      aria-label={t('mobile.formatMore')}
      aria-expanded={mobile.formatMoreOpen}
      data-testid="mobile-fmt-more"
      onpointerdown={(e) => e.preventDefault()}
      onclick={() => (mobile.formatMoreOpen = !mobile.formatMoreOpen)}
    >
      <Icon name="more" size={17} />
    </button>
  {/if}
</div>
{#if mobile.formatMoreOpen && split.overflow.length}
  <div class="m-fmt-pop" role="menu" data-testid="mobile-fmt-overflow">
    {#each split.overflow as item (item.id)}
      <button
        type="button"
        role="menuitem"
        class="m-fmt-item"
        disabled={!isEnabledFormatItem(item, formatTick)}
        data-testid="mobile-fmt-{item.id}"
        onpointerdown={(e) => e.preventDefault()}
        onclick={() => handleRun(item)}
      >
        {#if item.icon}
          <Icon name={item.icon} size={16} />
        {:else if item.glyph}
          <Glyph name={item.glyph} size={16} />
        {/if}
        <span>{itemLabel(item)}</span>
      </button>
    {/each}
  </div>
{/if}

<style>
  .m-spine.turned {
    position: fixed;
    left: 0;
    right: 0;
    bottom: var(--kb, 0px);
    height: calc(var(--mobile-spine-h, 56px) + var(--safe-bottom-eff, 0px));
    box-sizing: border-box;
    z-index: 26;
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 2px;
    padding: 0 calc(6px + var(--safe-right, 0px)) var(--safe-bottom-eff, 0px) calc(6px + var(--safe-left, 0px));
    background: var(--bg-rail);
    border-top: 0;
    box-shadow: inset 0 1px 0 var(--line-soft);
    user-select: none;
  }
  .m-fmt {
    min-width: 44px;
    min-height: 44px;
    border-radius: var(--radius-lg);
    display: grid;
    place-items: center;
    position: relative;
    color: var(--ink-2);
    flex: none;
    -webkit-tap-highlight-color: transparent;
  }
  .m-fmt.on {
    background: var(--bg-raise);
    color: var(--ink);
  }
  .m-fmt-sep {
    width: 1px;
    height: 22px;
    background: var(--line);
    flex: none;
  }
  .m-fmt-pop {
    position: fixed;
    right: calc(8px + var(--safe-right, 0px));
    bottom: calc(var(--mobile-spine-h, 56px) + var(--safe-bottom-eff, 0px) + var(--kb, 0px) + 4px);
    z-index: 32;
    background: var(--bg-drawer);
    border: 1px solid var(--line);
    border-radius: 12px 12px 4px 12px;
    padding: 6px;
    box-shadow: 0 14px 32px -16px var(--shadow);
    display: flex;
    flex-direction: column;
    gap: 2px;
    animation: m-pop-up 0.16s var(--ease);
  }
  .m-fmt-item {
    min-height: 44px;
    padding: 0 12px;
    border-radius: var(--radius-lg);
    display: flex;
    align-items: center;
    gap: 10px;
    font-size: 15px;
    color: var(--ink);
    white-space: nowrap;
  }
  @keyframes m-pop-up {
    from { opacity: 0; transform: translateY(8px); }
  }
  @media (prefers-reduced-motion: reduce) {
    .m-fmt-pop {
      animation: none;
    }
  }
  :global(html[data-platform='ios'][data-mobile-form='phone']:is([data-duo-rail='trailing'], [data-duo-rail='leading'])) .m-spine.turned {
    padding: 0 10px var(--safe-bottom-eff, 0px) 10px;
  }
</style>
