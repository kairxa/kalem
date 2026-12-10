<script lang="ts">
  import { onMount } from 'svelte';
  import { t } from '../../i18n';
  import type { ComicFormat } from '../../ipc/types/ComicFormat';
  import { isMobileOs } from '../../platform';
  import type { SpreadLayout, StoryboardDoc } from '../../storyboard/index';
  import { aspectRatioCss, storyboardStore } from '../../storyboard/store.svelte';
  import Icon from '../ui/Icon.svelte';
  import SketchThumb from './SketchThumb.svelte';

  let {
    docId,
    docPath,
    format,
    parsed,
    spreadLayout,
  }: {
    docId: string;
    docPath: string;
    format: ComicFormat;
    parsed: StoryboardDoc;
    spreadLayout: SpreadLayout;
  } = $props();

  const android = isMobileOs();
  let readEl = $state<HTMLDivElement>();
  let rowIdx = $state(0);
  let showScript = $state(!android);
  let drawerOpen = $state(false);
  let touchStartX = $state<number | null>(null);
  let touchStartY = $state<number | null>(null);

  onMount(() => {
    const sel = storyboardStore.selectedBlock;
    if (sel !== null) {
      const idx = spreadLayout.rows.findIndex((r) =>
        r.slots.some((s) => s.kind === 'block' && s.block_index === sel),
      );
      if (idx >= 0) rowIdx = idx;
    }
    readEl?.focus({ preventScroll: true });
  });

  $effect(() => {
    if (!drawerOpen) return;
    const close = () => { drawerOpen = false; };
    storyboardStore.menuClose = close;
    return () => {
      if (storyboardStore.menuClose === close) storyboardStore.menuClose = null;
    };
  });

  $effect(() => {
    const max = Math.max(0, spreadLayout.rows.length - 1);
    if (rowIdx > max) rowIdx = max;
  });

  function step(delta: -1 | 1) {
    const next = rowIdx + delta;
    if (next >= 0 && next < spreadLayout.rows.length) rowIdx = next;
  }

  function onKeydown(e: KeyboardEvent) {
    const rtl = spreadLayout.lead_side === 'right';
    if (e.key === 'ArrowRight') {
      e.preventDefault();
      step(rtl ? -1 : 1);
    } else if (e.key === 'ArrowLeft') {
      e.preventDefault();
      step(rtl ? 1 : -1);
    } else if (e.key === ' ') {
      e.preventDefault();
      step(1);
    }
  }

  function clearTouch() {
    touchStartX = null;
    touchStartY = null;
  }

  function onTouchStart(e: TouchEvent) {
    if (e.touches.length !== 1) {
      clearTouch();
      return;
    }
    touchStartX = e.touches[0].clientX;
    touchStartY = e.touches[0].clientY;
  }

  function onTouchEnd(e: TouchEvent) {
    if (touchStartX === null || touchStartY === null || e.changedTouches.length !== 1) {
      clearTouch();
      return;
    }
    const dx = e.changedTouches[0].clientX - touchStartX;
    const dy = e.changedTouches[0].clientY - touchStartY;
    clearTouch();
    if (Math.abs(dx) < 40 || Math.abs(dx) < Math.abs(dy) * 1.2) return;
    const rtl = spreadLayout.lead_side === 'right';
    step(dx > 0 ? (rtl ? 1 : -1) : (rtl ? -1 : 1));
  }

  const visibleIndices = $derived(
    spreadLayout.rows
      .map((_, i) => i)
      .filter((i) => Math.abs(i - rowIdx) <= 1),
  );

  const activeRow = $derived(spreadLayout.rows[rowIdx] ?? null);
</script>

<!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
<div
  class="sb-read"
  tabindex="0"
  role="region"
  aria-label={t('storyboard.modePreview')}
  data-testid="storyboard-read"
  bind:this={readEl}
  onkeydown={onKeydown}
  ontouchstart={onTouchStart}
  ontouchend={onTouchEnd}
  ontouchcancel={clearTouch}
>
  <div class="read-nav">
    <div class="read-nav-left">
      <button
        type="button"
        class="nav-btn close-btn"
        data-testid="read-close"
        title={`${t('storyboard.close')} (Esc)`}
        onclick={() => storyboardStore.exitPreview()}
      ><Icon name="chev" size={13} class="flip-x" /><span>{t('storyboard.close')}</span></button>
    </div>

    {#if spreadLayout.rows.length > 0}
      <div class="read-nav-mid">
        <button
          type="button"
          class="nav-btn"
          disabled={rowIdx === 0}
          data-testid="read-prev"
          onclick={() => step(-1)}
        >{t('storyboard.readPrev')}</button>
        <span class="read-counter" data-testid="read-counter">
          {rowIdx + 1} / {spreadLayout.rows.length}
        </span>
        <button
          type="button"
          class="nav-btn"
          disabled={rowIdx >= spreadLayout.rows.length - 1}
          data-testid="read-next"
          onclick={() => step(1)}
        >{t('storyboard.readNext')}</button>
      </div>
    {/if}

    <div class="read-nav-right">
      {#if spreadLayout.rows.length > 0}
        {#if android}
          <button
            type="button"
            class="nav-btn"
            aria-expanded={drawerOpen}
            data-testid="read-dialogue-drawer-btn"
            onclick={() => (drawerOpen = !drawerOpen)}
          >{t('storyboard.readDialogueDrawer')}</button>
        {:else}
          <label class="script-toggle">
            <input type="checkbox" bind:checked={showScript} />
            <span>{t('storyboard.readToggleScript')}</span>
          </label>
        {/if}
      {/if}
    </div>
  </div>

  {#if spreadLayout.rows.length === 0}
    <p class="read-empty">{t('storyboard.readEmpty')}</p>
  {:else}

    <div class="read-stage">
      {#each visibleIndices as idx (idx)}
        {@const row = spreadLayout.rows[idx]}
        <div
          class="read-spread"
          class:two={row.kind === 'pair'}
          class:rtl={spreadLayout.lead_side === 'right'}
          hidden={idx !== rowIdx}
        >
          {#each row.slots as slot, sIdx (sIdx)}
            {#if slot.kind === 'ghost'}
              <div class="read-page ghost" class:straddle={slot.ghost === 'straddle_end'}>
                <span>{slot.ghost === 'straddle_end' ? t('storyboard.straddleGhost') : t('storyboard.prevGhost')}</span>
              </div>
            {:else}
              {@const blk = parsed.blocks[slot.block_index]}
              {#if blk}
                {@const isSketch = Boolean(blk.rough && storyboardStore.isSketchPath(blk.rough.path))}
                {@const hasFile = Boolean(blk.rough && storyboardStore.hasRough(docPath, blk.rough.path))}
                {@const src = blk.rough ? storyboardStore.roughImageSrc(docPath, blk.rough.path) : null}
                {@const missing = Boolean(blk.rough && !hasFile)}
                {@const hasVisual = Boolean(src || (isSketch && hasFile))}
                {@const heading = slot.folio_start === slot.folio_end
                  ? t('storyboard.pageHeading', { folio: slot.folio_start })
                  : t('storyboard.spreadHeading', { start: slot.folio_start, end: slot.folio_end })}
                <section class="read-page" data-testid={`read-page-${blk.index}`}>
                  <header class="read-page-head">
                    <span>{heading}</span>
                    <div class="read-head-right">
                      {#if blk.label}<span>{blk.label}</span>{/if}
                      {#if blk.kind !== 'blank'}
                        <button
                          type="button"
                          class="nav-btn read-sketch-btn"
                          data-testid={`read-sketch-${blk.index}`}
                          onclick={() =>
                            storyboardStore.requestSketchForBlock(
                              docId,
                              docPath,
                              blk.index,
                              format,
                              blk.rough?.path ?? null,
                            )
                          }
                        >{isSketch ? t('storyboard.editSketch') : t('storyboard.sketch')}</button>
                      {/if}
                    </div>
                  </header>
                  {#if blk.kind === 'blank'}
                    <div class="read-blank">{t('storyboard.blankPage')}</div>
                  {:else}
                    {#if isSketch && hasFile && blk.rough}
                      <SketchThumb
                        {docPath}
                        rawPath={blk.rough.path}
                        alt={heading}
                        aspect={aspectRatioCss(format, blk.kind === 'spread')}
                        maxHeight="62vh"
                        testid={`read-sketch-thumb-${blk.index}`}
                      />
                    {:else if src}
                      <img class="read-img" src={src} alt={heading} />
                    {:else if missing}
                      <div class="read-missing" data-testid={`read-missing-${blk.index}`}>
                        <strong>{t('storyboard.missingRough')}</strong>
                        <span>{t('storyboard.missingRoughHint')}</span>
                      </div>
                    {/if}
                    {#if (!android && showScript) || !hasVisual}
                      <div class="read-script">
                        {#each blk.panels as panel, pIdx (pIdx)}
                          <div class="read-panel">
                            <div class="rp-head">{t('storyboard.panelHeading', { n: panel.index + 1 })}</div>
                            {#each panel.lines as ln, lIdx (lIdx)}
                              <div class="rp-line">{ln.speaker ? `${ln.speaker}: ${ln.text}` : ln.text}</div>
                            {/each}
                          </div>
                        {/each}
                      </div>
                    {/if}
                  {/if}
                </section>
              {/if}
            {/if}
          {/each}
        </div>
      {/each}
    </div>

    {#if android && drawerOpen && activeRow}
      <aside class="dialogue-drawer" aria-label={t('storyboard.readDialogueDrawer')} data-testid="read-dialogue-drawer">
        {#each activeRow.slots as slot, sIdx (sIdx)}
          {#if slot.kind === 'block'}
            {@const blk = parsed.blocks[slot.block_index]}
            {#if blk && blk.kind !== 'blank'}
              <div class="drawer-block">
                {#each blk.panels as panel, pIdx (pIdx)}
                  <div class="drawer-panel">
                    <span class="rp-head">{t('storyboard.panelHeading', { n: panel.index + 1 })}</span>
                    {#each panel.lines as ln, lIdx (lIdx)}
                      <div class="rp-line">{ln.speaker ? `${ln.speaker}: ${ln.text}` : ln.text}</div>
                    {/each}
                  </div>
                {/each}
              </div>
            {/if}
          {/if}
        {/each}
      </aside>
    {/if}
  {/if}
</div>

<style>
  .sb-read {
    flex: 1 1 auto;
    min-height: 0;
    display: flex;
    flex-direction: column;
    background: var(--bg);
    color: var(--ink);
    outline: none;
    font-family: var(--sans);
  }
  .read-empty {
    margin: auto;
    color: var(--ink-3);
  }
  .read-nav {
    display: grid;
    grid-template-columns: 1fr auto 1fr;
    align-items: center;
    gap: 12px;
    padding: 8px 16px;
    border-bottom: 1px solid var(--line);
    background: var(--bg-raise);
    font-size: 0.82rem;
  }
  .read-nav-left,
  .read-nav-mid,
  .read-nav-right {
    display: flex;
    align-items: center;
    gap: 10px;
  }
  .read-nav-mid {
    justify-content: center;
  }
  .read-nav-right {
    justify-content: flex-end;
  }
  .nav-btn {
    border: 1px solid var(--line);
    border-radius: var(--radius-btn);
    background: var(--bg);
    color: var(--ink);
    padding: 4px 10px;
    cursor: pointer;
    font: inherit;
  }
  .nav-btn:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 2px;
  }
  .nav-btn:disabled {
    opacity: 0.4;
    cursor: default;
  }
  .read-counter {
    font-family: ui-monospace, monospace;
    color: var(--ink-2);
  }
  .script-toggle {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    margin-left: 12px;
    color: var(--ink-2);
  }
  .read-stage {
    flex: 1 1 auto;
    overflow-y: auto;
    padding: 20px;
    display: flex;
    justify-content: center;
  }
  .read-spread {
    width: 100%;
    max-width: 1080px;
    display: grid;
    grid-template-columns: 1fr;
    gap: 16px;
    align-items: start;
  }
  .read-spread[hidden] {
    display: none;
  }
  .read-spread.two {
    grid-template-columns: 1fr 1fr;
  }
  .read-spread.two.rtl {
    direction: rtl;
  }
  .read-spread.two.rtl > * {
    direction: ltr;
  }
  @media (max-width: 640px) {
    .read-stage {
      padding: 10px;
    }
    .read-spread.two {
      grid-template-columns: 1fr;
      direction: ltr;
    }
    .nav-btn {
      min-height: 40px;
      padding: 6px 12px;
    }
  }
  .read-page {
    border: 1px solid var(--line);
    border-radius: 8px;
    background: var(--bg-raise);
    padding: 12px;
    display: flex;
    flex-direction: column;
    gap: 10px;
    min-height: 360px;
  }
  .read-page.ghost {
    border-style: dashed;
    background: transparent;
    align-items: center;
    justify-content: center;
    color: var(--ink-3);
  }
  .read-page.ghost.straddle {
    border-color: color-mix(in oklch, var(--shu) 45%, var(--line));
    color: var(--shu);
  }
  .close-btn {
    display: inline-flex;
    align-items: center;
    gap: 4px;
  }
  :global(.flip-x) {
    transform: rotate(180deg);
  }
  .read-page-head {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 8px;
    font-size: 0.78rem;
    color: var(--ink-2);
    font-weight: 600;
  }
  .read-head-right {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .read-sketch-btn {
    padding: 2px 8px;
    font-size: 0.74rem;
    min-height: 28px;
  }
  .read-img {
    width: 100%;
    max-height: 62vh;
    object-fit: contain;
    background: var(--bg-drawer);
    border-radius: 4px;
  }
  .read-missing {
    padding: 10px;
    border: 1px solid var(--shu);
    border-radius: 6px;
    color: var(--shu);
    display: flex;
    flex-direction: column;
    gap: 4px;
    font-size: 0.78rem;
  }
  .read-blank {
    margin: auto;
    color: var(--ink-3);
  }
  .read-script {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .read-panel {
    padding: 6px 8px;
    border: 1px solid var(--line);
    border-radius: 5px;
    background: var(--bg);
    font-size: 0.8rem;
  }
  .rp-head {
    font-size: 0.72rem;
    color: var(--ink-3);
    margin-bottom: 3px;
  }
  .rp-line {
    line-height: 1.45;
  }
  .dialogue-drawer {
    border-top: 1px solid var(--line);
    background: var(--bg-raise);
    padding: 10px 14px;
    max-height: 35vh;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 8px;
    font-size: 0.82rem;
  }
  .drawer-block {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .drawer-panel {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
</style>
