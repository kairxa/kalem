<script lang="ts">
  import { onMount } from 'svelte';
  import { t } from '../../i18n';
  import { ipc } from '../../ipc';
  import type { ComicFormat } from '../../ipc/types/ComicFormat';
  import type { DrawingExportBackground } from '../../ipc/types/DrawingExportBackground';
  import type { DrawingExportFormat } from '../../ipc/types/DrawingExportFormat';
  import type { DrawingExportSize } from '../../ipc/types/DrawingExportSize';
  import { editorSession } from '../../stores/editorSession.svelte';
  import { settings } from '../../stores/settings.svelte';
  import { ui } from '../../stores/ui.svelte';
  import type { DrawingShareTarget } from '../../storyboard/drawingExport.svelte';

  let {
    target,
    format,
    onclose,
  }: {
    target: DrawingShareTarget;
    format: ComicFormat;
    onclose: () => void;
  } = $props();

  const saved = settings.drawingExport;
  let exportFormat = $state<DrawingExportFormat>(saved.format);
  let bluePencil = $state(saved.blue_pencil);
  let includeGuides = $state(saved.include_guides);
  let underlayPref = $state(saved.include_underlay);
  const includeUnderlay = $derived(underlayPref && target.hasUnderlay);
  let background = $state<DrawingExportBackground>(saved.background);
  let size = $state<DrawingExportSize>(saved.size);
  let sharing = $state(false);
  let sheetEl = $state<HTMLDivElement>();

  onMount(() => {
    sheetEl?.focus({ preventScroll: true });
  });

  const clampedSpread = $derived(
    target.kind === 'spread' &&
      size === 'print300' &&
      ((target.hasUnderlay && includeUnderlay) || Boolean(target.externalRough)),
  );

  const effectiveSize = $derived<DrawingExportSize>(clampedSpread ? 'screen1600' : size);

  const dimsText = $derived.by(() => {
    const comic = format === 'comic';
    const spread = target.kind === 'spread';
    if (effectiveSize === 'print300') {
      const w = comic ? (spread ? 4000 : 2000) : spread ? 4300 : 2150;
      const h = comic ? 3000 : 3040;
      return `${w} × ${h} px · 300 DPI`;
    }
    const w = comic ? (spread ? 1600 : 1067) : spread ? 1600 : 1132;
    const h = comic ? (spread ? 1200 : 1600) : spread ? 1131 : 1600;
    return `${w} × ${h} px · 72 DPI`;
  });

  function selectFormat(next: DrawingExportFormat): void {
    if (exportFormat === next) return;
    exportFormat = next;
    background = next === 'psd' ? 'white_paper' : 'transparent';
  }

  async function runShare(): Promise<void> {
    if (sharing) return;
    if (editorSession.isPaused) {
      ui.toast(t('storyboard.busyPaused'), 'info');
      return;
    }
    sharing = true;
    settings.set('drawingExport', {
      format: exportFormat,
      blue_pencil: bluePencil,
      include_guides: includeGuides,
      include_underlay: underlayPref,
      include_empty_pages: saved.include_empty_pages,
      background,
      size,
    });
    try {
      const flushed = await editorSession.flush(target.docId, { force: true });
      if (!flushed || editorSession.isPaused) {
        ui.toast(t('storyboard.busyPaused'), 'error');
        return;
      }
      const res = await ipc.storyboardShareDrawingPage(target.docId, target.blockIndex, {
        format: exportFormat,
        blue_pencil: bluePencil,
        include_guides: includeGuides,
        include_underlay: includeUnderlay,
        include_empty_pages: false,
        background,
        size,
        folder_mode: 'add_missing',
      });
      onclose();
      ui.toast(t('storyboard.sketchShareSent', { file: res.file_name }), 'info');
    } catch (e) {
      const msg = e instanceof Error ? e.message : String(e);
      if (msg.includes('share_file_too_large')) {
        ui.toast(t('storyboard.sketchShareTooLarge'), 'error');
      } else if (msg.includes('nothing_to_export')) {
        ui.toast(t('storyboard.drawingExportNothing'), 'error');
      } else {
        ui.report(e);
      }
    } finally {
      sharing = false;
    }
  }
</script>

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="share-back" onclick={onclose} data-testid="sketch-share-backdrop">
  <div
    class="share-sheet"
    role="dialog"
    tabindex="-1"
    aria-modal="true"
    aria-label={t('storyboard.sketchShareTitle')}
    data-testid="sketch-share-sheet"
    bind:this={sheetEl}
    onclick={(e) => e.stopPropagation()}
  >
    <div class="sh-head">
      <div class="sh-title">
        <strong>{t('storyboard.sketchShareTitle')}</strong>
        <span class="sh-folio">{target.folioHeading}</span>
      </div>
      <button type="button" class="sh-close" aria-label={t('storyboard.close')} onclick={onclose}>×</button>
    </div>

    <div class="sh-formats" role="radiogroup" aria-label={t('storyboard.sketchShareTitle')}>
      <button
        type="button"
        role="radio"
        aria-checked={exportFormat === 'psd'}
        class="sh-card"
        class:active={exportFormat === 'psd'}
        data-testid="sketch-share-format-psd"
        onclick={() => selectFormat('psd')}
      >
        <span class="sh-card-title">{t('storyboard.drawingExportPsdTitle')}</span>
        <span class="sh-card-sub">{t('storyboard.drawingExportPsdSub')}</span>
      </button>
      <button
        type="button"
        role="radio"
        aria-checked={exportFormat === 'png'}
        class="sh-card"
        class:active={exportFormat === 'png'}
        data-testid="sketch-share-format-png"
        onclick={() => selectFormat('png')}
      >
        <span class="sh-card-title">{t('storyboard.drawingExportPngTitle')}</span>
        <span class="sh-card-sub">{t('storyboard.drawingExportPngSub')}</span>
      </button>
    </div>

    <div class="sh-chips">
      <button
        type="button"
        class="sh-chip"
        class:active={bluePencil}
        aria-pressed={bluePencil}
        data-testid="sketch-share-blue"
        onclick={() => (bluePencil = !bluePencil)}
      >{t('storyboard.drawingExportBluePencil')}</button>
      <button
        type="button"
        class="sh-chip"
        class:active={includeGuides}
        aria-pressed={includeGuides}
        data-testid="sketch-share-guides"
        onclick={() => (includeGuides = !includeGuides)}
      >{t('storyboard.sketchGuides')}</button>
      {#if target.hasUnderlay}
        <button
          type="button"
          class="sh-chip"
          class:active={includeUnderlay}
          aria-pressed={includeUnderlay}
          data-testid="sketch-share-underlay"
          onclick={() => (underlayPref = !includeUnderlay)}
        >{t('storyboard.sketchUnderlay')}</button>
      {/if}
    </div>

    <div class="sh-row">
      <span class="sh-label">{t('storyboard.drawingExportSize')}</span>
      <div class="sh-seg" role="radiogroup" aria-label={t('storyboard.drawingExportSize')}>
        <button
          type="button"
          role="radio"
          aria-checked={size === 'print300'}
          class:active={size === 'print300'}
          data-testid="sketch-share-size-print"
          onclick={() => (size = 'print300')}
        >{t('storyboard.drawingExportSizePrint')}</button>
        <button
          type="button"
          role="radio"
          aria-checked={size === 'screen1600'}
          class:active={size === 'screen1600'}
          data-testid="sketch-share-size-screen"
          onclick={() => (size = 'screen1600')}
        >{t('storyboard.drawingExportSizeScreen')}</button>
      </div>
    </div>

    <div class="sh-row">
      <span class="sh-label">{t('storyboard.drawingExportBg')}</span>
      <div class="sh-seg" role="radiogroup" aria-label={t('storyboard.drawingExportBg')}>
        <button
          type="button"
          role="radio"
          aria-checked={background === 'transparent'}
          class:active={background === 'transparent'}
          data-testid="sketch-share-bg-clear"
          onclick={() => (background = 'transparent')}
        >{t('storyboard.drawingExportBgClear')}</button>
        <button
          type="button"
          role="radio"
          aria-checked={background === 'white_paper'}
          class:active={background === 'white_paper'}
          data-testid="sketch-share-bg-white"
          onclick={() => (background = 'white_paper')}
        >{t('storyboard.drawingExportBgWhite')}</button>
      </div>
    </div>

    {#if clampedSpread}
      <p class="sh-note" data-testid="sketch-share-clamp-note">{t('storyboard.sketchShareSpreadClamp')}</p>
    {/if}

    <div class="sh-meta">{dimsText}</div>

    <button
      type="button"
      class="sh-confirm"
      disabled={sharing}
      data-testid="sketch-share-confirm"
      onclick={() => void runShare()}
    >{sharing ? t('storyboard.sketchShareSharing') : t('storyboard.sketchShareConfirm')}</button>
  </div>
</div>

<style>
  .share-back {
    position: fixed;
    inset: 0;
    z-index: 100;
    background: color-mix(in oklch, var(--shadow) 45%, transparent);
    display: flex;
    align-items: flex-end;
    justify-content: center;
  }
  .share-sheet {
    width: 100%;
    max-width: 520px;
    background: var(--bg-raise);
    color: var(--ink);
    border-top: 1px solid var(--line);
    border-radius: 12px 12px 0 0;
    padding: 14px 16px calc(14px + env(safe-area-inset-bottom, 0px));
    display: flex;
    flex-direction: column;
    gap: 10px;
    font-family: var(--sans);
    font-size: 0.86rem;
  }
  .sh-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }
  .sh-title {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .sh-folio {
    color: var(--ink-2);
    font-size: 0.82rem;
  }
  .sh-close {
    min-width: 44px;
    min-height: 44px;
    border: 0;
    border-radius: var(--radius-lg, 8px);
    background: transparent;
    color: var(--ink-2);
    font-size: 1.3rem;
    cursor: pointer;
  }
  .sh-formats {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 8px;
  }
  .sh-card {
    min-height: 54px;
    text-align: left;
    border: 1px solid var(--line);
    border-radius: var(--radius-lg, 8px);
    background: var(--bg);
    color: var(--ink);
    padding: 8px 10px;
    display: flex;
    flex-direction: column;
    gap: 2px;
    font: inherit;
    cursor: pointer;
  }
  .sh-card.active {
    border-color: var(--akari);
    background: color-mix(in oklch, var(--akari) 12%, var(--bg));
  }
  .sh-card-title {
    font-weight: 600;
  }
  .sh-card-sub {
    color: var(--ink-2);
    font-size: 0.76rem;
  }
  .sh-chips {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }
  .sh-chip {
    min-height: 44px;
    padding: 0 12px;
    border: 1px solid var(--line);
    border-radius: var(--radius-lg, 8px);
    background: var(--bg);
    color: var(--ink);
    font: inherit;
    font-size: 0.82rem;
    cursor: pointer;
  }
  .sh-chip.active {
    border-color: var(--akari);
    background: color-mix(in oklch, var(--akari) 16%, var(--bg));
    font-weight: 600;
  }
  .sh-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    flex-wrap: wrap;
  }
  .sh-label {
    color: var(--ink-2);
    font-weight: 500;
  }
  .sh-seg {
    display: inline-flex;
    gap: 2px;
    padding: 2px;
    border: 1px solid var(--line);
    border-radius: var(--radius-lg, 8px);
    background: var(--bg);
  }
  .sh-seg button {
    min-height: 44px;
    border: 0;
    border-radius: var(--radius-btn, 6px);
    background: transparent;
    color: var(--ink-2);
    padding: 0 10px;
    font: inherit;
    font-size: 0.8rem;
    cursor: pointer;
  }
  .sh-seg button.active {
    background: var(--akari);
    color: var(--bg);
    font-weight: 600;
  }
  .sh-note,
  .sh-meta {
    margin: 0;
    font-size: 0.78rem;
    color: var(--ink-2);
  }
  .sh-confirm {
    min-height: 44px;
    border: 1px solid var(--akari);
    border-radius: var(--radius-lg, 8px);
    background: var(--akari);
    color: var(--bg);
    font: inherit;
    font-weight: 600;
    cursor: pointer;
  }
  .sh-confirm:disabled {
    opacity: 0.45;
  }
</style>
