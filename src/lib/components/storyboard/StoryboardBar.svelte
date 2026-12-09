<script lang="ts">
  import { t } from '../../i18n';
  import type { ComicFormat } from '../../ipc/types/ComicFormat';
  import type { PageSide } from '../../ipc/types/PageSide';
  import { isMobileOs } from '../../platform';
  import { storyboardStore, type StoryboardViewMode } from '../../storyboard/store.svelte';
  import LayoutPopover from './LayoutPopover.svelte';

  let {
    docId,
    format,
    firstSide,
    firstFolio,
    pageTarget,
    totalPages,
  }: {
    docId: string;
    format: ComicFormat;
    firstSide: PageSide;
    firstFolio: number;
    pageTarget: number;
    totalPages: number;
  } = $props();

  const android = isMobileOs();

  function setMode(next: StoryboardViewMode) {
    storyboardStore.mode = next;
    storyboardStore.layoutOpen = false;
  }
</script>

<div class="sb-bar" role="toolbar" aria-label={t('storyboard.modeBoard')} data-testid="storyboard-bar">
  <div class="sb-modes" role="tablist" aria-label={t('storyboard.modeBoard')}>
    <button
      type="button"
      role="tab"
      aria-selected={storyboardStore.mode === 'script'}
      class:active={storyboardStore.mode === 'script'}
      data-testid="storyboard-mode-script"
      onclick={() => setMode('script')}
    >{t('storyboard.modeScript')}</button>
    {#if !android}
      <button
        type="button"
        role="tab"
        aria-selected={storyboardStore.mode === 'storyboard'}
        class:active={storyboardStore.mode === 'storyboard'}
        data-testid="storyboard-mode-board"
        onclick={() => setMode('storyboard')}
      >{t('storyboard.modeBoard')}</button>
    {/if}
    <button
      type="button"
      role="tab"
      aria-selected={storyboardStore.mode === 'read'}
      class:active={storyboardStore.mode === 'read'}
      data-testid="storyboard-mode-read"
      onclick={() => setMode('read')}
    >{t('storyboard.modeRead')}</button>
  </div>

  <div class="sb-meta" data-testid="storyboard-page-meter">
    {pageTarget > 0
      ? t('storyboard.pageCount', { done: totalPages, target: pageTarget })
      : t('storyboard.pagesOnly', { count: totalPages })}
  </div>

  <div class="sb-actions">
    {#if !android}
      <div class="pop-wrap">
        <button
          type="button"
          class="sb-btn"
          data-testid="storyboard-layout-btn"
          aria-expanded={storyboardStore.layoutOpen}
          onclick={() => (storyboardStore.layoutOpen = !storyboardStore.layoutOpen)}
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

      <button
        type="button"
        class="sb-btn"
        data-testid="storyboard-refresh-btn"
        onclick={() => (storyboardStore.refreshOpen = true)}
      >{t('storyboard.refreshRoughs')}</button>

      <button
        type="button"
        class="sb-btn"
        data-testid="storyboard-pdf-btn"
        onclick={() => (storyboardStore.pdfOpen = true)}
      >{t('storyboard.exportPdf')}</button>
    {/if}

    <button
      type="button"
      class="sb-btn"
      data-testid="storyboard-sheet-btn"
      onclick={() => (storyboardStore.sheetOpen = true)}
    >{t('storyboard.chapterSheet')}</button>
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
  :global(:root[data-platform='android']) .sb-bar {
    padding: 6px 10px;
    gap: 8px;
  }
  :global(:root[data-platform='android']) .sb-modes button,
  :global(:root[data-platform='android']) .sb-btn {
    min-height: 36px;
    padding: 6px 12px;
  }
  .sb-modes {
    display: inline-flex;
    gap: 2px;
    padding: 2px;
    border: 1px solid var(--line);
    border-radius: 6px;
    background: var(--bg);
  }
  .sb-modes button {
    border: 0;
    border-radius: 4px;
    background: transparent;
    color: var(--ink-2);
    padding: 4px 10px;
    cursor: pointer;
    font: inherit;
  }
  .sb-modes button.active {
    background: var(--akari);
    color: var(--bg);
    font-weight: 600;
  }
  .sb-meta {
    color: var(--ink-3);
    font-size: 0.78rem;
    white-space: nowrap;
  }
  .sb-actions {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .pop-wrap {
    position: relative;
  }
  .sb-btn {
    border: 1px solid var(--line);
    border-radius: 5px;
    background: var(--bg);
    color: var(--ink);
    padding: 4px 10px;
    cursor: pointer;
    font: inherit;
  }
  .sb-btn:hover {
    border-color: var(--akari);
  }
</style>
