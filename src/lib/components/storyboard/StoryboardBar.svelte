<script lang="ts">
  import { onDestroy, onMount } from 'svelte';
  import { t } from '../../i18n';
  import type { ComicFormat } from '../../ipc/types/ComicFormat';
  import type { PageSide } from '../../ipc/types/PageSide';
  import { mobile } from '../../mobile/hooks.svelte';
  import { isMobileOs } from '../../platform';
  import { editorSession } from '../../stores/editorSession.svelte';
  import { publishHooks } from '../../publish/hooks';
  import { drawingExport } from '../../storyboard/drawingExport.svelte';
  import { storyboardStore, type StoryboardViewMode } from '../../storyboard/store.svelte';
  import { runGuardedStoryboardTransition } from '../../storyboard/transitions';
  import Icon from '../ui/Icon.svelte';
  import LayoutPopover from './LayoutPopover.svelte';

  let {
    docId,
    format,
    firstSide,
    firstFolio,
    pageTarget,
    totalPages,
    selectedFolio = '',
    onSketch = null,
    sketchIsEdit = false,
    onRevealUnresolved,
  }: {
    docId: string;
    format: ComicFormat;
    firstSide: PageSide;
    firstFolio: number;
    pageTarget: number;
    totalPages: number;
    selectedFolio?: string;
    onSketch?: (() => void) | null;
    sketchIsEdit?: boolean;
    onRevealUnresolved?: (blockIndex: number | null) => void;
  } = $props();

  const android = isMobileOs();
  const isPhonePortrait = $derived(mobile.active && mobile.form === 'phone');
  const isPhoneLand = $derived(mobile.active && mobile.form === 'phone-land');
  const isTabletPortrait = $derived(mobile.active && mobile.form === 'tablet');
  const isCompactMobile = $derived(mobile.active && mobile.isCompact);
  let exportOpen = $state(false);
  let moreOpen = $state(false);
  let barEl = $state<HTMLDivElement>();
  let moreBtn = $state<HTMLButtonElement>();
  let exportBtn = $state<HTMLButtonElement>();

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

  const compactPageMeter = $derived(
    pageTarget > 0 ? `${totalPages}/${pageTarget}` : `${totalPages}p`,
  );
  const compactDir = $derived(format === 'manga' ? 'RTL' : format === 'comic' ? 'LTR' : '');

  const sketchFolioLabel = $derived.by(() => {
    if (!selectedFolio) return sketchIsEdit ? t('storyboard.editSketch') : t('storyboard.sketch');
    return sketchIsEdit
      ? t('storyboard.editSketchPageFolio', { folio: selectedFolio })
      : t('storyboard.sketchPageFolio', { folio: selectedFolio });
  });

  function closeMenus(): void {
    exportOpen = false;
    moreOpen = false;
  }

  function onMenuKeydown(e: KeyboardEvent, opener?: HTMLButtonElement): void {
    if (e.key !== 'Escape') return;
    e.preventDefault();
    e.stopPropagation();
    closeMenus();
    opener?.focus();
  }

  async function openPreview(): Promise<void> {
    closeMenus();
    storyboardStore.menuClose?.();
    await runGuardedStoryboardTransition(docId, () => storyboardStore.enterPreview(), {
      onRevealUnresolved,
    });
  }

  async function openChapterSheet(): Promise<void> {
    closeMenus();
    storyboardStore.menuClose?.();
    storyboardStore.layoutOpen = false;
    await runGuardedStoryboardTransition(docId, () => {
      storyboardStore.sheetOpen = true;
    }, { onRevealUnresolved });
  }

  async function switchMode(next: StoryboardViewMode): Promise<void> {
    closeMenus();
    if (next === storyboardStore.mode) return;
    await runGuardedStoryboardTransition(docId, () => storyboardStore.setMode(next), {
      allowBlocked: next === 'script',
      onRevealUnresolved,
    });
  }

  async function openBarSketch(): Promise<void> {
    if (!onSketch) return;
    closeMenus();
    storyboardStore.menuClose?.();
    storyboardStore.layoutOpen = false;
    await runGuardedStoryboardTransition(docId, () => onSketch(), {
      onRevealUnresolved,
    });
  }

  async function openDrawingExport(): Promise<void> {
    if (android) return;
    closeMenus();
    storyboardStore.menuClose?.();
    storyboardStore.layoutOpen = false;
    await runGuardedStoryboardTransition(docId, async () => {
      await editorSession.flush(docId, { force: true });
      drawingExport.openDialog('chapter', storyboardStore.selectedBlock);
    }, { onRevealUnresolved });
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
      if (e.target instanceof Element && e.target.closest('[data-testid="storyboard-layout-popover"]')) return;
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
    {#if isCompactMobile}
      {#if format !== 'webtoon'}
        <div class="sb-seg" role="group" aria-label={t('storyboard.viewMode')}>
          <button
            type="button"
            class="sb-btn sb-seg-btn"
            class:is-active={storyboardStore.mode === 'storyboard'}
            aria-pressed={storyboardStore.mode === 'storyboard'}
            data-testid="storyboard-mode-board"
            onclick={() => void switchMode('storyboard')}
          >{t('storyboard.modePages')}</button>
          <button
            type="button"
            class="sb-btn sb-seg-btn"
            class:is-active={storyboardStore.mode === 'script'}
            aria-pressed={storyboardStore.mode === 'script'}
            data-testid="storyboard-mode-script"
            onclick={() => void switchMode('script')}
          >{t('storyboard.modeScript')}</button>
        </div>
      {:else}
        <span class="sb-quiet-mode" data-testid="storyboard-mode-script">{t('storyboard.modeScript')}</span>
      {/if}
    {:else if format !== 'webtoon'}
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

    {#if isPhonePortrait}
      <button
        type="button"
        class="sb-meta sb-meta-btn"
        aria-label={`${compactPageMeter}${compactDir ? ` · ${compactDir}` : ''} — ${t('storyboard.layout')}`}
        title={t('storyboard.layout')}
        data-testid="storyboard-page-meter"
        onclick={() => {
          closeMenus();
          storyboardStore.layoutOpen = true;
        }}
      >
        <span>{compactPageMeter}</span>
        {#if compactDir}
          <span class="sb-compact-dir">· {compactDir}</span>
        {/if}
      </button>
    {:else}
      <div class="sb-meta" data-testid="storyboard-page-meter">
        <span>{pageCountText}</span>
        <span class="sb-sep" aria-hidden="true">·</span>
        <span class="sb-fmt">{formatShort}</span>
      </div>
    {/if}
  </div>

  <div class="sb-actions">
    {#if (isTabletPortrait || isPhoneLand) && storyboardStore.mode === 'script' && onSketch}
      <button
        type="button"
        class="sb-btn sb-sketch-btn"
        data-testid="storyboard-bar-sketch"
        onclick={() => void openBarSketch()}
      >
        <Icon name="pen" size={12} />
        <span>{sketchFolioLabel}</span>
      </button>
    {/if}

    {#if format !== 'webtoon'}
      <button
        type="button"
        class="sb-btn sb-preview-btn"
        aria-label={t('storyboard.modePreview')}
        data-testid="storyboard-mode-read"
        onclick={() => void openPreview()}
      >
        <svg width="10" height="10" viewBox="0 0 12 12" fill="currentColor" aria-hidden="true">
          <path d="M3 2.2v7.6L9.8 6z" />
        </svg>
        <span class="sb-preview-lbl">{t('storyboard.modePreview')}</span>
      </button>
    {/if}

    {#if !isPhonePortrait && !isPhoneLand}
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
            {onRevealUnresolved}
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
          bind:this={exportBtn}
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
          <div class="sb-menu" role="menu" tabindex="-1" data-testid="storyboard-export-menu" onkeydown={(e) => onMenuKeydown(e, exportBtn)}>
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
          bind:this={moreBtn}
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
          <div class="sb-menu" role="menu" tabindex="-1" data-testid="storyboard-more-menu" onkeydown={(e) => onMenuKeydown(e, moreBtn)}>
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
    {:else if isPhonePortrait || isPhoneLand}
      <div class="pop-wrap">
        <button
          type="button"
          class="sb-btn sb-icon-btn sb-phone-more"
          bind:this={moreBtn}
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
        ><Icon name="more" size={16} /></button>
        {#if moreOpen}
          <div class="sb-menu" role="menu" tabindex="-1" data-testid="storyboard-more-menu" onkeydown={(e) => onMenuKeydown(e, moreBtn)}>
            {#if isPhonePortrait && storyboardStore.mode === 'script' && onSketch}
              <button
                type="button"
                role="menuitem"
                data-testid="storyboard-bar-sketch"
                onclick={() => void openBarSketch()}
              >{sketchFolioLabel}</button>
            {/if}
            <button
              type="button"
              role="menuitem"
              data-testid="storyboard-layout-btn"
              onclick={() => {
                closeMenus();
                storyboardStore.layoutOpen = true;
              }}
            >{t('storyboard.layout')}</button>
            <button
              type="button"
              role="menuitem"
              data-testid="storyboard-sheet-btn"
              onclick={() => void openChapterSheet()}
            >{t('storyboard.chapterSheet')}</button>
          </div>
        {/if}
        {#if storyboardStore.layoutOpen}
          <LayoutPopover
            {docId}
            {format}
            {firstSide}
            {firstFolio}
            {pageTarget}
            modal={isPhonePortrait}
            returnFocusEl={moreBtn}
            {onRevealUnresolved}
            onclose={() => (storyboardStore.layoutOpen = false)}
          />
        {/if}
      </div>
    {:else}
      <button
        type="button"
        class="sb-btn"
        data-testid="storyboard-sheet-btn"
        onclick={() => void openChapterSheet()}
      >{t('storyboard.chapterSheet')}</button>
      {#if !isCompactMobile && format !== 'webtoon' && storyboardStore.mode === 'storyboard'}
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
    gap: 10px;
    min-width: 0;
  }
  .sb-seg {
    display: inline-flex;
    align-items: center;
    padding: 2px;
    border: 1px solid var(--line);
    border-radius: var(--radius-btn);
    background: var(--bg);
    gap: 2px;
    flex-shrink: 0;
  }
  .sb-seg .sb-seg-btn {
    border: 0;
    background: transparent;
    color: var(--ink-2);
    padding: 4px 10px;
    border-radius: calc(var(--radius-btn) - 2px);
    font-weight: 500;
  }
  .sb-seg .sb-seg-btn:hover {
    border-color: transparent;
    color: var(--ink);
  }
  .sb-seg .sb-seg-btn.is-active {
    background: color-mix(in oklch, var(--akari) 16%, var(--bg-raise));
    color: var(--ink);
    font-weight: 600;
  }
  .sb-phone-more {
    min-width: 44px;
    min-height: 44px;
    justify-content: center;
    padding: 0;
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
    gap: 5px;
    color: var(--ink-3);
    font-size: 0.78rem;
    white-space: nowrap;
    font-variant-numeric: tabular-nums;
  }
  .sb-meta-btn {
    border: 0;
    background: transparent;
    padding: 4px 6px;
    min-height: 44px;
    border-radius: var(--radius-btn);
    cursor: pointer;
    font-family: inherit;
  }
  .sb-meta-btn:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 2px;
  }
  .sb-compact-dir {
    color: var(--ink-3);
    letter-spacing: 0.02em;
  }
  @media (max-width: 345px) {
    .sb-compact-dir {
      display: none;
    }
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
  @media (max-width: 390px) {
    .sb-preview-lbl {
      position: absolute;
      width: 1px;
      height: 1px;
      padding: 0;
      margin: -1px;
      overflow: hidden;
      clip-path: inset(50%);
      white-space: nowrap;
      border: 0;
    }
    .sb-preview-btn {
      min-width: 44px;
      min-height: 44px;
      padding: 0;
      justify-content: center;
    }
  }
</style>
