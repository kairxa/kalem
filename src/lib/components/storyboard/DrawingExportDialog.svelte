<script lang="ts">
  import { onMount } from 'svelte';
  import { resolveAsset } from '../../assets';
  import { t } from '../../i18n';
  import { ipc } from '../../ipc';
  import { save } from '../../ipc/dialog';
  import type { ComicFormat } from '../../ipc/types/ComicFormat';
  import type { DrawingExportBackground } from '../../ipc/types/DrawingExportBackground';
  import type { DrawingExportFolderMode } from '../../ipc/types/DrawingExportFolderMode';
  import type { DrawingExportFormat } from '../../ipc/types/DrawingExportFormat';
  import type { DrawingExportOptions } from '../../ipc/types/DrawingExportOptions';
  import type { DrawingExportSize } from '../../ipc/types/DrawingExportSize';
  import type { SketchDoc } from '../../ipc/types/SketchDoc';
  import { editorSession } from '../../stores/editorSession.svelte';
  import { settings } from '../../stores/settings.svelte';
  import { ui } from '../../stores/ui.svelte';
  import type { DrawingExportScope } from '../../storyboard/drawingExport.svelte';
  import type { PageBlock, SpreadLayout, StoryboardDoc } from '../../storyboard/index';
  import { isValidSketchRelPath } from '../../storyboard/sketch';
  import { renderSketchSvg } from '../../storyboard/sketchRender';

  let {
    docId,
    docPath,
    title,
    format,
    parsed,
    spreadLayout,
    initialScope,
    initialBlockIndex,
    onclose,
  }: {
    docId: string;
    docPath: string;
    title: string;
    format: ComicFormat;
    parsed: StoryboardDoc;
    spreadLayout: SpreadLayout;
    initialScope: DrawingExportScope;
    initialBlockIndex: number | null;
    onclose: () => void;
  } = $props();

  const saved = settings.drawingExport;
  let scopeOverride = $state<DrawingExportScope | null>(null);
  const scope = $derived(scopeOverride ?? initialScope);
  let exportFormat = $state<DrawingExportFormat>(saved.format);
  let bluePencil = $state(saved.blue_pencil);
  let includeGuides = $state(saved.include_guides);
  let includeUnderlay = $state(saved.include_underlay);
  let includeEmptyPages = $state(saved.include_empty_pages);
  let background = $state<DrawingExportBackground>(saved.background);
  let size = $state<DrawingExportSize>(saved.size);
  let folderMode = $state<DrawingExportFolderMode>('add_missing');
  let exporting = $state(false);
  let linkedFolder = $state<string | null>(null);
  let previewSketch = $state.raw<SketchDoc | null>(null);
  let dialogEl = $state<HTMLDivElement>();

  const nonBlankBlocks = $derived(parsed.blocks.filter((b) => b.kind !== 'blank'));
  const roughBlocksCount = $derived(nonBlankBlocks.filter((b) => Boolean(b.rough)).length);
  const emptyPageCount = $derived(nonBlankBlocks.length - roughBlocksCount);

  const activeBlock = $derived.by((): PageBlock | null => {
    if (initialBlockIndex !== null) {
      const candidate = parsed.blocks[initialBlockIndex];
      if (candidate && candidate.kind !== 'blank') return candidate;
    }
    return nonBlankBlocks[0] ?? null;
  });

  const folioMap = $derived.by(() => {
    const map = new Map<number, [number, number]>();
    let maxFolio = 10;
    for (const row of spreadLayout.rows) {
      for (const slot of row.slots) {
        if (slot.kind !== 'block') continue;
        const blk = parsed.blocks[slot.block_index];
        if (!blk || blk.kind === 'blank') continue;
        map.set(slot.block_index, [slot.folio_start, slot.folio_end]);
        maxFolio = Math.max(maxFolio, slot.folio_end);
      }
    }
    return { map, pad: String(maxFolio).length };
  });

  const activeIsSpread = $derived(activeBlock?.kind === 'spread');
  const activeRoughRel = $derived(
    activeBlock?.rough ? resolveAsset(docPath, activeBlock.rough.path) : null,
  );
  const activeIsSketch = $derived(activeRoughRel !== null && isValidSketchRelPath(activeRoughRel));
  const activeIsExternal = $derived(activeRoughRel !== null && !activeIsSketch);

  const exportableCount = $derived.by(() => {
    if (scope === 'chapter') {
      return includeEmptyPages ? nonBlankBlocks.length : roughBlocksCount;
    }
    if (!activeBlock) return 0;
    return Boolean(activeBlock.rough) || includeEmptyPages ? 1 : 0;
  });

  const dimensionsLabel = $derived.by(() => {
    const comic = format === 'comic';
    if (size === 'print300') {
      const w = comic ? (activeIsSpread ? 4000 : 2000) : activeIsSpread ? 4300 : 2150;
      const h = comic ? 3000 : 3040;
      return `${w} × ${h} px · 300 DPI`;
    }
    const w = comic ? (activeIsSpread ? 1600 : 1067) : activeIsSpread ? 1600 : 1132;
    const h = comic ? (activeIsSpread ? 1200 : 1600) : activeIsSpread ? 1131 : 1600;
    return `${w} × ${h} px · 72 DPI`;
  });

  function formatFolioFile(blk: PageBlock | null): string {
    const [f0, f1] = (blk ? folioMap.map.get(blk.index) : null) ?? [1, 1];
    const s0 = String(f0).padStart(folioMap.pad, '0');
    const s1 = String(f1).padStart(folioMap.pad, '0');
    const stem = f0 === f1 ? `p${s0}` : `p${s0}-${s1}`;
    return exportFormat === 'psd' ? `${stem}.psd` : `${stem}-rough.png`;
  }

  const chapterFolderPreview = $derived.by(() => {
    const isId = settings.resolvedLocale === 'id';
    const clean = title.replace(/[/\\:*?"<>|]/g, '').replace(/\s+/g, ' ').trim();
    const base = clean || (isId ? 'Bab' : 'Chapter');
    const suffix = exportFormat === 'psd' ? 'PSDs' : isId ? 'Draf' : 'Roughs';
    return `${base} - ${suffix}`;
  });

  const samplePathLabel = $derived(
    scope === 'chapter'
      ? `${chapterFolderPreview}/${formatFolioFile(nonBlankBlocks[0] ?? null)}`
      : formatFolioFile(activeBlock),
  );

  const psdLayers = $derived.by(() => {
    const list: Array<{ name: string; blue: boolean }> = [];
    if (includeGuides) list.push({ name: 'Guides', blue: false });
    list.push({ name: 'Panel Frames', blue: false });
    list.push({ name: 'Lines', blue: false });
    list.push({ name: 'Draft', blue: bluePencil });
    if (includeUnderlay) list.push({ name: 'Underlay', blue: false });
    if (background === 'white_paper') list.push({ name: 'Paper', blue: false });
    return list;
  });

  const previewUri = $derived.by(() => {
    if (!previewSketch) return null;
    const svg = renderSketchSvg(previewSketch, {
      includeGuides,
      bluePencil,
      paperColor: background === 'white_paper' ? 'white' : null,
    });
    return `data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}`;
  });

  const ctaLabel = $derived.by(() => {
    if (exporting) return t('storyboard.drawingExportExporting');
    if (scope === 'chapter') {
      return exportableCount === 1
        ? t('storyboard.drawingExportCtaChapterOne')
        : t('storyboard.drawingExportCtaChapter', { count: exportableCount });
    }
    return activeIsSpread
      ? t('storyboard.drawingExportCtaSpread')
      : t('storyboard.drawingExportCtaPage');
  });

  function selectFormat(next: DrawingExportFormat): void {
    if (exportFormat === next) return;
    exportFormat = next;
    if (next === 'psd') {
      includeEmptyPages = true;
      background = 'white_paper';
    } else {
      includeEmptyPages = false;
      background = 'transparent';
    }
  }

  $effect(() => {
    const rel = activeIsSketch ? activeRoughRel : null;
    if (!rel) {
      previewSketch = null;
      return;
    }
    let cancelled = false;
    void ipc
      .storyboardSketchRead(rel)
      .then((res) => {
        if (cancelled) return;
        previewSketch = res.status === 'loaded' ? res.sketch : null;
      })
      .catch(() => {
        if (!cancelled) previewSketch = null;
      });
    return () => {
      cancelled = true;
    };
  });

  onMount(() => {
    dialogEl?.focus({ preventScroll: true });
    void ipc
      .storyboardLinkedFolderGet(docId)
      .then((folder) => {
        linkedFolder = folder;
      })
      .catch(() => {});
  });

  function buildOptions(): DrawingExportOptions {
    return {
      format: exportFormat,
      blue_pencil: bluePencil,
      include_guides: includeGuides,
      include_underlay: includeUnderlay,
      include_empty_pages: includeEmptyPages,
      background,
      size,
      folder_mode: folderMode,
    };
  }

  function showExportToast(msg: string, firstFile: string | null): void {
    ui.toast(msg, 'info', {
      ms: 8000,
      action: firstFile
        ? {
            label: t('compile.showInFolder'),
            run: () => void ipc.compileReveal(firstFile).catch((e) => ui.report(e)),
          }
        : undefined,
    });
  }

  function chapterToastMessage(res: { written: number; existing: number; folder_name: string }): string {
    if (res.written > 0 && res.existing > 0) {
      return t('storyboard.drawingExportToastAdded', {
        written: res.written,
        existing: res.existing,
      });
    }
    if (res.written === 0 && res.existing > 0) {
      return t('storyboard.drawingExportToastUpToDate', {
        count: res.existing,
        folder: res.folder_name,
      });
    }
    return t('storyboard.drawingExportToastExported', {
      count: res.written,
      folder: res.folder_name,
    });
  }

  async function runSinglePageExport(options: DrawingExportOptions): Promise<void> {
    if (!activeBlock) return;
    const defaultName = formatFolioFile(activeBlock);
    const defaultPath = linkedFolder
      ? `${linkedFolder}${linkedFolder.includes('\\') ? '\\' : '/'}${defaultName}`
      : defaultName;
    const target = await save({
      defaultPath,
      filters:
        exportFormat === 'psd'
          ? [{ name: 'Photoshop PSD', extensions: ['psd'] }]
          : [{ name: 'PNG Image', extensions: ['png'] }],
    });
    if (!target) return;
    const res = await ipc.storyboardExportDrawingPage(docId, activeBlock.index, options, target);
    onclose();
    showExportToast(t('storyboard.drawingExportToastPage', { file: res.folder_name }), res.first_file);
  }

  async function runExport(): Promise<void> {
    if (exporting || exportableCount === 0) return;
    if (editorSession.isPaused) {
      ui.toast(t('storyboard.busyPaused'), 'info');
      return;
    }
    settings.set('drawingExport', {
      format: exportFormat,
      blue_pencil: bluePencil,
      include_guides: includeGuides,
      include_underlay: includeUnderlay,
      include_empty_pages: includeEmptyPages,
      background,
      size,
    });
    exporting = true;
    try {
      const flushed = await editorSession.flush(docId, { force: true });
      if (!flushed || editorSession.isPaused) {
        ui.toast(t('storyboard.busyPaused'), 'error');
        return;
      }
      const options = buildOptions();
      if (scope === 'chapter') {
        const res = await ipc.storyboardExportDrawingFolder(docId, options, settings.resolvedLocale);
        if (!res) return;
        onclose();
        showExportToast(chapterToastMessage(res), res.first_file);
      } else {
        await runSinglePageExport(options);
      }
    } catch (e) {
      const msg = e instanceof Error ? e.message : String(e);
      if (msg.includes('nothing_to_export')) {
        ui.toast(t('storyboard.drawingExportNothing'), 'error');
      } else {
        ui.report(e);
      }
    } finally {
      exporting = false;
    }
  }
</script>

<div class="dlg-back" role="presentation" onclick={(e) => e.target === e.currentTarget && onclose()}>
  <div
    class="dlg"
    role="dialog"
    tabindex="-1"
    aria-modal="true"
    aria-label={t('storyboard.drawingExportTitle')}
    data-testid="drawing-export-dialog"
    bind:this={dialogEl}
  >
    <header class="dlg-head">
      <div class="head-left">
        <h2>{t('storyboard.drawingExportTitle')}</h2>
        <div class="seg" role="radiogroup" aria-label={t('storyboard.drawingExportTitle')}>
          <button
            type="button"
            role="radio"
            aria-checked={scope === 'chapter'}
            class:active={scope === 'chapter'}
            data-testid="drawing-export-scope-chapter"
            onclick={() => (scopeOverride = 'chapter')}
          >{t('storyboard.drawingExportScopeChapter')}</button>
          <button
            type="button"
            role="radio"
            aria-checked={scope === 'page'}
            class:active={scope === 'page'}
            disabled={!activeBlock}
            data-testid="drawing-export-scope-page"
            onclick={() => (scopeOverride = 'page')}
          >{activeIsSpread ? t('storyboard.drawingExportScopeSpread') : t('storyboard.drawingExportScopePage')}</button>
        </div>
      </div>
      <button type="button" class="close-btn" aria-label={t('storyboard.close')} onclick={onclose}>×</button>
    </header>

    <div class="preset-grid" role="radiogroup" aria-label={t('storyboard.drawingExportTitle')}>
      <button
        type="button"
        role="radio"
        aria-checked={exportFormat === 'psd'}
        class="preset-card"
        class:active={exportFormat === 'psd'}
        data-testid="drawing-export-format-psd"
        onclick={() => selectFormat('psd')}
      >
        <span class="preset-top">
          <span class="preset-name">{t('storyboard.drawingExportPsdTitle')}</span>
          <span class="badge akari">{t('storyboard.drawingExportPsdBadge')}</span>
        </span>
        <span class="preset-sub">{t('storyboard.drawingExportPsdSub')}</span>
        <span class="preset-meta">{t('storyboard.drawingExportPsdMeta')}</span>
      </button>

      <button
        type="button"
        role="radio"
        aria-checked={exportFormat === 'png'}
        class="preset-card"
        class:active={exportFormat === 'png'}
        data-testid="drawing-export-format-png"
        onclick={() => selectFormat('png')}
      >
        <span class="preset-top">
          <span class="preset-name">{t('storyboard.drawingExportPngTitle')}</span>
          <span class="badge">{t('storyboard.drawingExportPngBadge')}</span>
        </span>
        <span class="preset-sub">{t('storyboard.drawingExportPngSub')}</span>
        <span class="preset-meta">{t('storyboard.drawingExportPngMeta')}</span>
      </button>
    </div>

    <div class="preview-box">
      <div class="thumb-stage" class:transparent={background === 'transparent'}>
        {#if previewUri}
          <img class="thumb-img" src={previewUri} alt="" />
        {:else}
          <div class="thumb-blank" aria-hidden="true">
            <span>{exportFormat.toUpperCase()}</span>
          </div>
        {/if}
      </div>
      <div class="preview-info">
        <div class="preview-head">
          <span>
            {exportFormat === 'psd'
              ? t('storyboard.drawingExportLayersHeading')
              : background === 'transparent'
                ? t('storyboard.drawingExportPngHeading')
                : t('storyboard.drawingExportPngWhiteHeading')}
          </span>
          <span class="badge">{dimensionsLabel}</span>
        </div>
        {#if exportFormat === 'psd'}
          <div class="layer-chips">
            {#each psdLayers as layer (layer.name)}
              <span class="layer-chip" class:blue={layer.blue}>{layer.name}</span>
            {/each}
          </div>
        {/if}
        <div class="mono-path" data-testid="drawing-export-sample-path">{samplePathLabel}</div>
        {#if activeIsExternal && size === 'print300'}
          <p class="hint-line">{t('storyboard.drawingExportExternalUpscale')}</p>
        {/if}
      </div>
    </div>

    <label class="toggle-row">
      <input
        type="checkbox"
        bind:checked={bluePencil}
        data-testid="drawing-export-blue-pencil"
      />
      <span class="toggle-copy">
        <span class="toggle-title">{t('storyboard.drawingExportBluePencil')}</span>
        <span class="toggle-sub">{t('storyboard.drawingExportBluePencilSub')}</span>
      </span>
    </label>

    {#if scope === 'chapter' || !activeBlock?.rough}
      <label class="toggle-row compact">
        <input
          type="checkbox"
          bind:checked={includeEmptyPages}
          data-testid="drawing-export-include-empty"
        />
        <span class="toggle-title">{t('storyboard.drawingExportIncludeEmpty')}</span>
      </label>
    {/if}

    <details class="more-opts">
      <summary data-testid="drawing-export-more-toggle">{t('storyboard.drawingExportMore')}</summary>
      <div class="more-inner">
        <div class="check-grid">
          <label class="check-item">
            <input type="checkbox" bind:checked={includeGuides} data-testid="drawing-export-guides" />
            <span>{t('storyboard.drawingExportGuides')}</span>
          </label>
          <label class="check-item">
            <input type="checkbox" bind:checked={includeUnderlay} data-testid="drawing-export-underlay" />
            <span>{t('storyboard.drawingExportUnderlay')}</span>
          </label>
        </div>

        <div class="opt-row">
          <span class="opt-label">{t('storyboard.drawingExportBg')}</span>
          <div class="seg" role="radiogroup" aria-label={t('storyboard.drawingExportBg')}>
            <button
              type="button"
              role="radio"
              aria-checked={background === 'transparent'}
              class:active={background === 'transparent'}
              data-testid="drawing-export-bg-clear"
              onclick={() => (background = 'transparent')}
            >{t('storyboard.drawingExportBgClear')}</button>
            <button
              type="button"
              role="radio"
              aria-checked={background === 'white_paper'}
              class:active={background === 'white_paper'}
              data-testid="drawing-export-bg-white"
              onclick={() => (background = 'white_paper')}
            >{t('storyboard.drawingExportBgWhite')}</button>
          </div>
        </div>

        <div class="opt-row">
          <span class="opt-label">{t('storyboard.drawingExportSize')}</span>
          <div class="seg" role="radiogroup" aria-label={t('storyboard.drawingExportSize')}>
            <button
              type="button"
              role="radio"
              aria-checked={size === 'print300'}
              class:active={size === 'print300'}
              data-testid="drawing-export-size-print"
              onclick={() => (size = 'print300')}
            >{t('storyboard.drawingExportSizePrint')}</button>
            <button
              type="button"
              role="radio"
              aria-checked={size === 'screen1600'}
              class:active={size === 'screen1600'}
              data-testid="drawing-export-size-screen"
              onclick={() => (size = 'screen1600')}
            >{t('storyboard.drawingExportSizeScreen')}</button>
          </div>
        </div>

        {#if scope === 'chapter'}
          <label class="check-item">
            <input
              type="checkbox"
              checked={folderMode === 'fresh_copy'}
              data-testid="drawing-export-fresh-copy"
              onchange={(e) => {
                folderMode = (e.currentTarget as HTMLInputElement).checked ? 'fresh_copy' : 'add_missing';
              }}
            />
            <span>{t('storyboard.drawingExportFreshCopy')}</span>
          </label>
        {/if}
      </div>
    </details>

    <div class="roundtrip-note">{t('storyboard.drawingExportRoundTrip')}</div>

    {#if exportableCount === 0}
      <p class="empty-warn" data-testid="drawing-export-empty-warn">{t('storyboard.drawingExportNothing')}</p>
    {:else if scope === 'chapter' && !includeEmptyPages && emptyPageCount > 0}
      <p class="quiet-meta" data-testid="drawing-export-empty-skipped">
        {t('storyboard.drawingExportEmptySkipped', { count: emptyPageCount })}
      </p>
    {/if}

    <footer class="dlg-foot">
      <button type="button" class="btn" onclick={onclose}>{t('storyboard.cancelScan')}</button>
      <button
        type="button"
        class="btn primary"
        disabled={exporting || exportableCount === 0}
        data-testid="drawing-export-confirm"
        onclick={() => void runExport()}
      >{ctaLabel}</button>
    </footer>
  </div>
</div>

<style>
  .dlg-back {
    position: fixed;
    inset: 0;
    z-index: 100;
    background: color-mix(in oklch, var(--shadow) 45%, transparent);
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 18px;
  }
  .dlg {
    width: 100%;
    max-width: 560px;
    max-height: 90vh;
    overflow-y: auto;
    border: 1px solid var(--line);
    border-radius: var(--radius-lg, 8px);
    background: var(--bg-raise);
    color: var(--ink);
    padding: 15px 17px;
    display: flex;
    flex-direction: column;
    gap: 10px;
    font-family: var(--sans);
    font-size: 0.82rem;
  }
  .dlg-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
  }
  .head-left {
    display: flex;
    align-items: center;
    gap: 10px;
    flex-wrap: wrap;
  }
  .dlg-head h2 {
    margin: 0;
    font-size: 0.96rem;
  }
  .close-btn {
    border: 0;
    border-radius: var(--radius-sm, 4px);
    background: transparent;
    color: var(--ink-2);
    font-size: 1.2rem;
    cursor: pointer;
    padding: 2px 6px;
  }
  .seg {
    display: inline-flex;
    gap: 2px;
    padding: 2px;
    border: 1px solid var(--line);
    border-radius: var(--radius-btn, 6px);
    background: var(--bg);
  }
  .seg button {
    border: 0;
    border-radius: var(--radius-sm, 4px);
    background: transparent;
    color: var(--ink-2);
    padding: 4px 10px;
    font: inherit;
    font-size: 0.78rem;
    cursor: pointer;
  }
  .seg button.active {
    background: var(--akari);
    color: var(--bg);
    font-weight: 600;
  }
  .seg button:disabled {
    opacity: 0.45;
    cursor: default;
  }
  .preset-grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 8px;
  }
  .preset-card {
    text-align: left;
    border: 1px solid var(--line);
    border-radius: var(--radius-btn, 6px);
    background: var(--bg);
    color: var(--ink);
    padding: 9px 11px;
    display: flex;
    flex-direction: column;
    gap: 3px;
    cursor: pointer;
    font: inherit;
  }
  .preset-card.active {
    border-color: var(--akari);
    background: color-mix(in oklch, var(--akari) 10%, var(--bg));
  }
  .preset-top {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 6px;
  }
  .preset-name {
    font-weight: 600;
  }
  .preset-sub,
  .preset-meta {
    color: var(--ink-2);
    font-size: 0.76rem;
  }
  .badge {
    display: inline-flex;
    align-items: center;
    padding: 1px 7px;
    border: 1px solid var(--line);
    border-radius: var(--radius-pill, 999px);
    font-size: 0.7rem;
    color: var(--ink-2);
    background: var(--bg-raise);
    white-space: nowrap;
  }
  .badge.akari {
    border-color: var(--akari);
    color: var(--ink);
  }
  .preview-box {
    display: grid;
    grid-template-columns: 92px minmax(0, 1fr);
    gap: 12px;
    padding: 9px 10px;
    border: 1px solid var(--line);
    border-radius: var(--radius-card, 3px);
    background: var(--bg);
    align-items: center;
  }
  .thumb-stage {
    width: 92px;
    height: 122px;
    border: 1px solid var(--line);
    border-radius: var(--radius-card, 3px);
    background: white;
    overflow: hidden;
    display: flex;
    align-items: center;
    justify-content: center;
  }
  .thumb-stage.transparent {
    background-color: var(--bg-raise);
    background-image:
      linear-gradient(45deg, color-mix(in oklch, var(--ink) 14%, transparent) 25%, transparent 25%),
      linear-gradient(-45deg, color-mix(in oklch, var(--ink) 14%, transparent) 25%, transparent 25%),
      linear-gradient(45deg, transparent 75%, color-mix(in oklch, var(--ink) 14%, transparent) 75%),
      linear-gradient(-45deg, transparent 75%, color-mix(in oklch, var(--ink) 14%, transparent) 75%);
    background-size: 10px 10px;
    background-position: 0 0, 0 5px, 5px -5px, -5px 0;
  }
  .thumb-img {
    width: 100%;
    height: 100%;
    object-fit: contain;
    display: block;
  }
  .thumb-blank {
    font-size: 0.72rem;
    font-weight: 600;
    color: black;
  }
  .thumb-stage.transparent .thumb-blank {
    color: var(--ink);
  }
  .preview-info {
    display: flex;
    flex-direction: column;
    gap: 6px;
    min-width: 0;
  }
  .preview-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 6px;
    flex-wrap: wrap;
    font-weight: 600;
    font-size: 0.78rem;
  }
  .layer-chips {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
  }
  .layer-chip {
    padding: 1px 6px;
    border: 1px solid var(--line);
    border-radius: var(--radius-card, 3px);
    font-size: 0.72rem;
    color: var(--ink);
    background: var(--bg-raise);
  }
  .layer-chip.blue {
    border-color: var(--ai);
  }
  .mono-path {
    font-family: ui-monospace, SFMono-Regular, Menlo, monospace;
    font-size: 0.74rem;
    color: var(--ink-2);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .hint-line,
  .quiet-meta,
  .empty-warn {
    margin: 0;
    font-size: 0.76rem;
    color: var(--ink-2);
  }
  .toggle-row {
    display: flex;
    align-items: flex-start;
    gap: 8px;
    padding: 8px 10px;
    border: 1px solid var(--line);
    border-radius: var(--radius-card, 3px);
    background: var(--bg);
    cursor: pointer;
  }
  .toggle-row.compact {
    align-items: center;
    padding: 7px 10px;
  }
  .toggle-copy {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .toggle-title {
    font-weight: 500;
  }
  .toggle-sub {
    font-size: 0.75rem;
    color: var(--ink-2);
  }
  .more-opts {
    border: 1px solid var(--line);
    border-radius: var(--radius-card, 3px);
    background: var(--bg);
    padding: 7px 10px;
  }
  .more-opts summary {
    cursor: pointer;
    font-weight: 500;
    color: var(--ink-2);
  }
  .more-inner {
    margin-top: 8px;
    padding-top: 8px;
    border-top: 1px solid var(--line);
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .check-grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 6px 10px;
  }
  .check-item {
    display: flex;
    align-items: center;
    gap: 7px;
    cursor: pointer;
  }
  .opt-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    flex-wrap: wrap;
  }
  .opt-label {
    color: var(--ink-2);
    font-weight: 500;
  }
  .roundtrip-note {
    padding: 7px 10px;
    border: 1px solid var(--line);
    border-radius: var(--radius-card, 3px);
    background: var(--bg);
    color: var(--ink-2);
    font-size: 0.75rem;
    line-height: 1.4;
  }
  .dlg-foot {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
    padding-top: 6px;
    border-top: 1px solid var(--line);
  }
  .btn {
    border: 1px solid var(--line);
    border-radius: var(--radius-btn, 6px);
    background: var(--bg);
    color: var(--ink);
    padding: 6px 12px;
    cursor: pointer;
    font: inherit;
    font-weight: 500;
  }
  .btn.primary {
    background: var(--akari);
    border-color: var(--akari);
    color: var(--bg);
    font-weight: 600;
  }
  .btn:disabled {
    opacity: 0.45;
    cursor: default;
  }
</style>
