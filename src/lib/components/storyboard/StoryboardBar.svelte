<script lang="ts">
  import { onDestroy, onMount } from 'svelte';
  import { t } from '../../i18n';
  import type { ComicFormat } from '../../ipc/types/ComicFormat';
  import type { PageSide } from '../../ipc/types/PageSide';
  import { mobile } from '../../mobile/hooks.svelte';
  import { isMobileOs } from '../../platform';
  import { editorSession } from '../../stores/editorSession.svelte';
  import { flushStoryboardDrafts } from '../../stores/sketchFlush';
  import { publishHooks } from '../../publish/hooks';
  import { drawingExport } from '../../storyboard/drawingExport.svelte';
  import { storyboardStore, type StoryboardViewMode } from '../../storyboard/store.svelte';
  import Icon from '../ui/Icon.svelte';
  import LayoutPopover from './LayoutPopover.svelte';

  let {
    docId,
    format,
    firstSide,
    firstFolio,
    pageTarget,
    totalPages,
    inlineRough = false,
    roughExpanded = false,
    onToggleRough,
    onSketch,
    sketchIsEdit = false,
  }: {
    docId: string;
    format: ComicFormat;
    firstSide: PageSide;
    firstFolio: number;
    pageTarget: number;
    totalPages: number;
    inlineRough?: boolean;
    roughExpanded?: boolean;
    onToggleRough?: () => void;
    onSketch?: (() => void) | null;
    sketchIsEdit?: boolean;
  } = $props();

  const android = isMobileOs();
  const compactMobile = $derived(mobile.isCompact);
  let exportOpen = $state(false);
  let moreOpen = $state(false);
  let barEl = $state<HTMLDivElement>();

  const formatShort = $derived(
    format === 'manga'
      ? t('storyboard.formatMangaShort')
      : format === 'comic'
        ? t('storyboard.formatComicShort')
        : t('storyboard.formatWebtoon'),
  );

  const pageCountText = $derived(
    pageTarget > 0
      ? t('storyboard.pageCount', { done: totalPages, target: pageTarget })
      : t('storyboard.pagesOnly', { count: totalPages }),
  );

  function closeMenus(): void {
    exportOpen = false;
    moreOpen = false;
  }

  async function openPreview(): Promise<void> {
    closeMenus();
    storyboardStore.menuClose?.();
    await flushStoryboardDrafts();
    storyboardStore.enterPreview();
  }

  async function openChapterSheet(): Promise<void> {
    closeMenus();
    storyboardStore.menuClose?.();
    storyboardStore.layoutOpen = false;
    await flushStoryboardDrafts();
    storyboardStore.sheetOpen = true;
  }

  async function switchMode(next: StoryboardViewMode): Promise<void> {
    closeMenus();
    await flushStoryboardDrafts();
    storyboardStore.setMode(next);
  }

  async function openDrawingExport(): Promise<void> {
    if (android) return;
    closeMenus();
    storyboardStore.menuClose?.();
    storyboardStore.layoutOpen = false;
    await flushStoryboardDrafts();
    await editorSession.flush(docId, { force: true });
    drawingExport.openDialog('chapter', storyboardStore.selectedBlock);
  }

  $effect(() => {
    if (!exportOpen && !moreOpen) return;
    const close = () => closeMenus();
    storyboardStore.menuClose = close;
    return () => {
      if (storyboardStore.menuClose === close) storyboardStore.menuClose = null;
    };
  });

  onMount(() => {
    const onDown = (e: PointerEvent) => {
      if (!exportOpen && !moreOpen && !storyboardStore.layoutOpen) return;
      if (barEl && e.target instanceof Node && barEl.contains(e.target)) return;
      closeMenus();
      storyboardStore.layoutOpen = false;
    };
    window.addEventListener('pointerdown', onDown, true);
    return () => window.removeEventListener('pointerdown', onDown, true);
  });

  onDestroy(() => {
    closeMenus();
  });
</script>

<div class="sb-bar" role="toolbar" aria-label={t('storyboard.modePages')} data-testid="storyboard-bar" bind:this={barEl}>
  <div class="sb-left">
    {#if !compactMobile && format !== 'webtoon'}
      {#if storyboardStore.mode === 'script'}
        <button
          type="button"
          class="sb-btn sb-back-btn"
          data-testid="storyboard-mode-board"
          onclick={() => void switchMode('storyboard')}
        ><span aria-hidden="true">←</span><span>{t('storyboard.modePages')}</span></button>
      {/if}
    {:else}
      <span class="sb-quiet-mode" data-testid="storyboard-mode-script">{t('storyboard.modeScript')}</span>
    {/if}

    <div class="sb-meta" data-testid="storyboard-page-meter">
      <span>{pageCountText}</span>
      <span class="sb-sep" aria-hidden="true">·</span>
      <span class="sb-fmt">{formatShort}</span>
    </div>
  </div>

  <div class="sb-actions">
    {#if inlineRough}
      {#if onToggleRough}
        <button
          type="button"
          class="sb-btn"
          aria-expanded={roughExpanded}
          data-testid="companion-toggle"
          onclick={onToggleRough}
        >
          <span>{t('storyboard.roughToggle')}</span>
          <Icon name="chev" size={11} class={roughExpanded ? 'sb-chev open' : 'sb-chev'} />
        </button>
      {/if}
      {#if onSketch}
        <button
          type="button"
          class="sb-btn sb-sketch-btn"
          data-testid="companion-sketch-btn"
          onclick={onSketch}
        >
          <Icon name="pen" size={12} />
          <span>{sketchIsEdit ? t('storyboard.editSketch') : t('storyboard.sketch')}</span>
        </button>
      {/if}
    {/if}
    {#if format !== 'webtoon'}
      <button
        type="button"
        class="sb-btn sb-preview-btn"
        data-testid="storyboard-mode-read"
        onclick={() => void openPreview()}
      >
        <svg width="10" height="10" viewBox="0 0 12 12" fill="currentColor" aria-hidden="true">
          <path d="M3 2.2v7.6L9.8 6z" />
        </svg>
        <span>{t('storyboard.modePreview')}</span>
      </button>
    {/if}

    {#if !compactMobile}
      <div class="pop-wrap">
        <button
          type="button"
          class="sb-btn"
          data-testid="storyboard-layout-btn"
          aria-expanded={storyboardStore.layoutOpen}
          onclick={() => {
            const next = !storyboardStore.layoutOpen;
            closeMenus();
            if (next) storyboardStore.menuClose?.();
            storyboardStore.layoutOpen = next;
          }}
        >{t('storyboard.layout')}</button>
        {#if storyboardStore.layoutOpen}
          <LayoutPopover
            {docId}
            {format}
            {firstSide}
            {firstFolio}
            {pageTarget}
            onclose={() => (storyboardStore.layoutOpen = false)}
          />
        {/if}
      </div>
    {/if}

    {#if !android}
      <div class="pop-wrap">
        <button
          type="button"
          class="sb-btn"
          data-testid="storyboard-export-btn"
          aria-haspopup="menu"
          aria-expanded={exportOpen}
          onclick={() => {
            const next = !exportOpen;
            if (next) storyboardStore.menuClose?.();
            closeMenus();
            storyboardStore.layoutOpen = false;
            exportOpen = next;
          }}
        ><span>{t('storyboard.exportMenu')}</span><span class="caret" aria-hidden="true">▾</span></button>
        {#if exportOpen}
          <div class="sb-menu" role="menu" data-testid="storyboard-export-menu">
            <button
              type="button"
              role="menuitem"
              data-testid="storyboard-export-drawing-btn"
              onclick={() => void openDrawingExport()}
            >{t('storyboard.exportDrawingAction')}</button>
            <button
              type="button"
              role="menuitem"
              data-testid="storyboard-pdf-btn"
              onclick={() => {
                closeMenus();
                storyboardStore.pdfOpen = true;
              }}
            >{t('storyboard.pdfExportAction')}</button>
            <button
              type="button"
              role="menuitem"
              data-testid="storyboard-sheet-btn"
              onclick={() => void openChapterSheet()}
            >{t('storyboard.chapterSheet')}</button>
            {#if publishHooks.storyboardMenuItem}
              {@const StudioItem = publishHooks.storyboardMenuItem}
              <StudioItem onclose={closeMenus} />
            {/if}
          </div>
        {/if}
      </div>

      <div class="pop-wrap">
        <button
          type="button"
          class="sb-btn sb-icon-btn"
          aria-label={t('storyboard.moreActions')}
          title={t('storyboard.moreActions')}
          aria-haspopup="menu"
          aria-expanded={moreOpen}
          data-testid="storyboard-more-btn"
          onclick={() => {
            const next = !moreOpen;
            if (next) storyboardStore.menuClose?.();
            closeMenus();
            storyboardStore.layoutOpen = false;
            moreOpen = next;
          }}
        ><Icon name="more" size={14} /></button>
        {#if moreOpen}
          <div class="sb-menu" role="menu" data-testid="storyboard-more-menu">
            {#if format !== 'webtoon' && storyboardStore.mode !== 'script'}
              <button
                type="button"
                role="menuitem"
                data-testid="storyboard-mode-script"
                onclick={() => void switchMode('script')}
              >{t('storyboard.fullChapterScript')}</button>
            {/if}
            <button
              type="button"
              role="menuitem"
              data-testid="storyboard-refresh-btn"
              onclick={() => {
                closeMenus();
                storyboardStore.refreshOpen = true;
              }}
            >{t('storyboard.refreshRoughs')}</button>
          </div>
        {/if}
      </div>
    {:else}
      <button
        type="button"
        class="sb-btn"
        data-testid="storyboard-sheet-btn"
        onclick={() => void openChapterSheet()}
      >{t('storyboard.chapterSheet')}</button>
      {#if !compactMobile && format !== 'webtoon' && storyboardStore.mode === 'storyboard'}
        <button
          type="button"
          class="sb-btn"
          data-testid="storyboard-mode-script"
          onclick={() => void switchMode('script')}
        >{t('storyboard.sheetFull')}</button>
      {/if}
    {/if}
  </div>
</div>

<style>
  .sb-bar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding: 6px 14px;
    border-bottom: 1px solid var(--line);
    background: var(--bg-raise);
    color: var(--ink);
    font-family: var(--sans);
    font-size: 0.8rem;
    flex-shrink: 0;
  }
  :global(html:is([data-platform='android'], [data-platform='ios'])) .sb-bar {
    padding: 6px 10px;
    gap: 8px;
  }
  .sb-left {
    display: flex;
    align-items: center;
    gap: 12px;
    min-width: 0;
  }
  .sb-back-btn {
    font-weight: 500;
  }
  .sb-quiet-mode {
    font-weight: 600;
    color: var(--ink);
    padding: 0 2px;
  }
  .sb-meta {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    color: var(--ink-3);
    font-size: 0.78rem;
    white-space: nowrap;
    font-variant-numeric: tabular-nums;
  }
  .sb-sep {
    opacity: 0.55;
  }
  .sb-fmt {
    color: var(--ink-3);
  }
  .sb-actions {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-shrink: 0;
  }
  .pop-wrap {
    position: relative;
  }
  .sb-btn {
    border: 1px solid var(--line);
    border-radius: var(--radius-btn);
    background: var(--bg);
    color: var(--ink);
    padding: 4px 10px;
    cursor: pointer;
    font: inherit;
    display: inline-flex;
    align-items: center;
    gap: 5px;
  }
  .sb-btn:hover {
    border-color: var(--akari);
  }
  .sb-preview-btn {
    color: var(--ink);
  }
  .sb-sketch-btn {
    border-color: color-mix(in oklch, var(--akari) 45%, var(--line));
  }
  :global(.sb-chev) {
    transform: rotate(90deg);
    transition: transform 0.16s var(--ease);
  }
  :global(.sb-chev.open) {
    transform: rotate(-90deg);
  }
  .sb-icon-btn {
    padding: 4px 7px;
  }
  .caret {
    font-size: 11px;
    color: var(--ink-3);
  }
  .sb-menu {
    position: absolute;
    right: 0;
    top: calc(100% + 4px);
    z-index: 40;
    min-width: 176px;
    border: 1px solid var(--line);
    border-radius: var(--radius-lg);
    background: var(--bg-raise);
    padding: 4px;
    display: flex;
    flex-direction: column;
    gap: 2px;
    box-shadow: 0 10px 24px color-mix(in oklch, var(--shadow) 32%, transparent);
  }
  .sb-menu button {
    border: 0;
    border-radius: var(--radius-sm);
    background: transparent;
    color: var(--ink);
    text-align: left;
    padding: 6px 10px;
    font: inherit;
    font-size: 0.78rem;
    cursor: pointer;
  }
  .sb-menu button:hover:not(:disabled) {
    background: var(--bg);
  }
  .sb-menu button:disabled {
    opacity: 0.45;
    cursor: default;
  }
  .sb-btn:focus-visible,
  .sb-menu button:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 2px;
  }
  @media (max-width: 640px) {
    .sb-fmt,
    .sb-sep {
      display: none;
    }
  }
</style>
