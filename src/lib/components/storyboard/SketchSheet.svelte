<script lang="ts">
  import { onDestroy, onMount } from 'svelte';
  import { t } from '../../i18n';
  import { ipc } from '../../ipc';
  import type { ComicFormat } from '../../ipc/types/ComicFormat';
  import type { SketchColor } from '../../ipc/types/SketchColor';
  import type { SketchLayerId } from '../../ipc/types/SketchLayerId';
  import type { SketchSize } from '../../ipc/types/SketchSize';
  import { isMobileOs } from '../../platform';
  import { ui } from '../../stores/ui.svelte';
  import type { PageBlock, SpreadLayout, StoryboardDoc } from '../../storyboard/index';
  import { SKETCH_PALETTE } from '../../storyboard/sketch';
  import type { SketchCommand } from '../../storyboard/sketchFrames';
  import { fingerprintBlock, SketchSession } from '../../storyboard/sketchSession.svelte';
  import { storyboardStore, toRelativeRoughLink, type SketchTarget } from '../../storyboard/store.svelte';
  import SketchCanvas, { type SketchTool } from './SketchCanvas.svelte';

  let {
    target,
    parsed,
    spreadLayout,
    onclose,
    onregisterback,
  }: {
    target: SketchTarget;
    parsed: StoryboardDoc;
    spreadLayout: SpreadLayout;
    onclose: () => void;
    onregisterback?: (fn: (() => void) | null) => void;
  } = $props();

  const android = isMobileOs();
  const session = new SketchSession();

  let currentTarget = $state<SketchTarget | null>(null);
  let sheetEl = $state<HTMLDivElement>();
  let canvasRef = $state<SketchCanvas>();
  let tool = $state<SketchTool>('pen');
  let activeLayer = $state<SketchLayerId>('rough');
  let color = $state<SketchColor>('blue');
  let size = $state<SketchSize>('med');
  let dimPaper = $state(false);
  let showGuides = $state(true);
  let scriptOpen = $state(false);
  let menuOpen = $state(false);
  let penMode = $state(false);
  let spaceDown = $state(false);
  let exportingPngs = $state(false);
  let closingPromise: Promise<boolean> | null = null;
  let lastOpenedKey = '';

  const COLORS: readonly SketchColor[] = ['black', 'blue', 'gray', 'red'];
  const SIZES: readonly SketchSize[] = ['fine', 'med', 'bold'];

  const effectiveTarget = $derived(currentTarget ?? target);
  const currentBlock = $derived<PageBlock | null>(
    parsed.blocks[effectiveTarget.blockIndex] ?? null,
  );

  const nonBlankIndices = $derived(
    parsed.blocks.filter((b) => b.kind !== 'blank').map((b) => b.index),
  );
  const navPos = $derived(nonBlankIndices.indexOf(effectiveTarget.blockIndex));
  const prevBlockIndex = $derived(navPos > 0 ? nonBlankIndices[navPos - 1] : null);
  const nextBlockIndex = $derived(
    navPos >= 0 && navPos + 1 < nonBlankIndices.length ? nonBlankIndices[navPos + 1] : null,
  );

  const folioHeading = $derived.by(() => {
    for (const row of spreadLayout.rows) {
      for (const slot of row.slots) {
        if (slot.kind === 'block' && slot.block_index === effectiveTarget.blockIndex) {
          return slot.folio_start === slot.folio_end
            ? t('storyboard.pageHeading', { folio: slot.folio_start })
            : t('storyboard.spreadHeading', { start: slot.folio_start, end: slot.folio_end });
        }
      }
    }
    return t('storyboard.sketchTitle');
  });

  const underlaySrc = $derived.by(() => {
    const leaf = session.doc?.underlay;
    if (!leaf) return null;
    const relLink = toRelativeRoughLink(effectiveTarget.docPath, `_assets/roughs/${leaf}`);
    return storyboardStore.roughImageSrc(effectiveTarget.docPath, relLink);
  });

  function openBlock(tTarget: SketchTarget): void {
    const blk = parsed.blocks[tTarget.blockIndex];
    if (!blk || blk.kind === 'blank') return;
    void session.open({
      docId: tTarget.docId,
      docPath: tTarget.docPath,
      blockIndex: tTarget.blockIndex,
      format: tTarget.format,
      blockKind: blk.kind === 'spread' ? 'spread' : 'page',
      existingRoughRaw: blk.rough?.path ?? null,
      existingUnderlayRaw: blk.rough_underlay?.path ?? null,
      blockFingerprint: fingerprintBlock(blk),
      initialUnderlayRel: tTarget.initialUnderlayRel ?? null,
      replaceRoughWithBlank: tTarget.replaceRoughWithBlank ?? false,
    });
  }

  $effect(() => {
    const tTarget = effectiveTarget;
    const key = `${tTarget.docId}:${tTarget.blockIndex}:${tTarget.initialUnderlayRel ?? ''}:${tTarget.replaceRoughWithBlank ? '1' : '0'}`;
    if (key !== lastOpenedKey) {
      lastOpenedKey = key;
      openBlock(tTarget);
    }
  });

  function selectLayer(next: SketchLayerId): void {
    activeLayer = next;
    color = next === 'rough' ? 'blue' : 'black';
  }

  function handleCommit(cmd: SketchCommand): void {
    session.commitCommand(cmd);
  }

  async function requestClose(): Promise<boolean> {
    if (closingPromise) return closingPromise;
    closingPromise = (async () => {
      const ok = await session.flush({ closing: true, allowDiscard: true });
      if (!ok || session.hasBlockingConflict) {
        return false;
      }
      onclose();
      return true;
    })();
    try {
      return await closingPromise;
    } finally {
      closingPromise = null;
    }
  }

  async function navigateBlock(nextIndex: number | null): Promise<void> {
    if (nextIndex === null) return;
    const ok = await session.flush({ closing: false });
    if (!ok || session.hasBlockingConflict) return;
    storyboardStore.selectedBlock = nextIndex;
    currentTarget = {
      docId: effectiveTarget.docId,
      docPath: effectiveTarget.docPath,
      blockIndex: nextIndex,
      format: effectiveTarget.format as ComicFormat,
    };
    canvasRef?.resetZoom();
  }

  async function editScript(): Promise<void> {
    if (await requestClose()) {
      storyboardStore.selectedBlock = effectiveTarget.blockIndex;
      storyboardStore.mode = 'script';
    }
  }

  async function exportPngs(): Promise<void> {
    if (android || exportingPngs) return;
    exportingPngs = true;
    try {
      await session.flush({ closing: false });
      const res = await ipc.storyboardExportRoughsFolder(effectiveTarget.docId, false);
      if (res) {
        ui.toast(
          t('storyboard.sketchExportedFolder', { count: res.written, path: res.folder_path }),
          'info',
        );
      }
    } catch (e) {
      ui.report(e);
    } finally {
      exportingPngs = false;
    }
  }

  function onWindowKeydown(e: KeyboardEvent): void {
    e.stopPropagation();
    const mod = e.metaKey || e.ctrlKey;
    const key = e.key.toLowerCase();
    if (e.code === 'Space') {
      const tag = (e.target as HTMLElement | null)?.tagName;
      if (tag !== 'INPUT' && tag !== 'TEXTAREA' && tag !== 'BUTTON') {
        e.preventDefault();
        spaceDown = true;
      }
      return;
    }
    if (key === 'escape') {
      e.preventDefault();
      if (menuOpen) {
        menuOpen = false;
        return;
      }
      void requestClose();
      return;
    }
    if (mod && key === 'z') {
      e.preventDefault();
      if (e.shiftKey) session.redo();
      else session.undo();
      return;
    }
    if (mod && key === 'y') {
      e.preventDefault();
      session.redo();
    }
  }

  function onWindowKeyup(e: KeyboardEvent): void {
    if (e.code === 'Space') spaceDown = false;
  }

  function onWindowBlur(): void {
    spaceDown = false;
  }

  function preventButtonFocus(e: PointerEvent): void {
    if (e.target instanceof Element && e.target.closest('.sk-top button, .sk-rail button, .sk-phone-pill button')) {
      e.preventDefault();
    }
  }

  onMount(() => {
    sheetEl?.focus({ preventScroll: true });
    window.addEventListener('keydown', onWindowKeydown, true);
    window.addEventListener('keyup', onWindowKeyup, true);
    window.addEventListener('blur', onWindowBlur);
    onregisterback?.(() => {
      void requestClose();
    });
    return () => {
      window.removeEventListener('keydown', onWindowKeydown, true);
      window.removeEventListener('keyup', onWindowKeyup, true);
      window.removeEventListener('blur', onWindowBlur);
      onregisterback?.(null);
    };
  });

  onDestroy(() => {
    session.dispose();
  });
</script>

<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<div
  class="sketch-sheet"
  role="dialog"
  aria-modal="true"
  aria-label={t('storyboard.sketchTitle')}
  tabindex="-1"
  bind:this={sheetEl}
  data-testid="sketch-sheet"
  data-dim-paper={dimPaper ? 'true' : 'false'}
  data-pen-mode={penMode ? 'true' : 'false'}
  onpointerdown={preventButtonFocus}
  onkeydown={(e) => e.stopPropagation()}
>
  <header class="sk-top">
    <div class="sk-left">
      <button
        type="button"
        class="sk-btn primary"
        data-testid="sketch-done"
        onclick={() => void requestClose()}
      >{t('storyboard.sketchDone')}</button>

      <div class="sk-nav">
        <button
          type="button"
          class="sk-icon"
          aria-label={t('storyboard.readPrev')}
          disabled={prevBlockIndex === null}
          data-testid="sketch-prev-page"
          onclick={() => void navigateBlock(prevBlockIndex)}
        >‹</button>
        <span class="sk-folio" data-testid="sketch-folio">{folioHeading}</span>
        <button
          type="button"
          class="sk-icon"
          aria-label={t('storyboard.readNext')}
          disabled={nextBlockIndex === null}
          data-testid="sketch-next-page"
          onclick={() => void navigateBlock(nextBlockIndex)}
        >›</button>
      </div>
    </div>

    <div class="sk-mid">
      <button
        type="button"
        class="sk-btn"
        disabled={!session.canUndo || session.resolving}
        data-testid="sketch-undo"
        onclick={() => session.undo()}
      >{t('storyboard.sketchUndo')}</button>
      <button
        type="button"
        class="sk-btn"
        disabled={!session.canRedo || session.resolving}
        data-testid="sketch-redo"
        onclick={() => session.redo()}
      >{t('storyboard.sketchRedo')}</button>

      {#if session.doc}
        <div class="sk-layers desktop-only">
          <button
            type="button"
            class="sk-pill"
            class:active={activeLayer === 'rough'}
            data-testid="sketch-layer-rough"
            onclick={() => selectLayer('rough')}
          >{t('storyboard.sketchLayerRough')}</button>
          <button
            type="button"
            class="sk-icon"
            aria-label={t('storyboard.sketchToggleRough')}
            aria-pressed={session.doc.layers.rough.visible}
            data-testid="sketch-layer-rough-eye"
            onclick={() => session.toggleLayerVisible('rough')}
          >{session.doc.layers.rough.visible ? '●' : '○'}</button>
          <input
            type="range"
            min="10"
            max="100"
            step="5"
            class="sk-range"
            aria-label={t('storyboard.sketchRoughOpacity')}
            value={session.doc.layers.rough.opacity}
            onchange={(e) => session.setLayerOpacity('rough', Number((e.currentTarget as HTMLInputElement).value))}
          />
          <button
            type="button"
            class="sk-pill"
            class:active={activeLayer === 'ink'}
            data-testid="sketch-layer-ink"
            onclick={() => selectLayer('ink')}
          >{t('storyboard.sketchLayerInk')}</button>
          <button
            type="button"
            class="sk-icon"
            aria-label={t('storyboard.sketchToggleInk')}
            aria-pressed={session.doc.layers.ink.visible}
            data-testid="sketch-layer-ink-eye"
            onclick={() => session.toggleLayerVisible('ink')}
          >{session.doc.layers.ink.visible ? '●' : '○'}</button>
        </div>
      {/if}
    </div>

    <div class="sk-right">
      <button
        type="button"
        class="sk-btn desktop-only"
        class:active={showGuides}
        aria-pressed={showGuides}
        data-testid="sketch-guides-toggle"
        onclick={() => (showGuides = !showGuides)}
      >{t('storyboard.sketchGuides')}</button>

      <button
        type="button"
        class="sk-btn desktop-only"
        class:active={dimPaper}
        aria-pressed={dimPaper}
        data-testid="sketch-dim-paper"
        onclick={() => (dimPaper = !dimPaper)}
      >{t('storyboard.sketchDimPaper')}</button>

      {#if session.doc?.underlay}
        <div class="sk-underlay desktop-only" data-testid="sketch-underlay-controls">
          <button
            type="button"
            class="sk-btn"
            class:active={session.doc.underlay_visible}
            aria-pressed={session.doc.underlay_visible}
            data-testid="sketch-underlay-eye"
            onclick={() => session.toggleUnderlayVisible()}
          >{t('storyboard.sketchUnderlay')}</button>
          <button
            type="button"
            class="sk-btn"
            data-testid="sketch-underlay-clear"
            onclick={() => void session.clearUnderlay()}
          >{t('storyboard.sketchClearUnderlay')}</button>
        </div>
      {/if}

      <button
        type="button"
        class="sk-btn"
        class:active={scriptOpen}
        aria-expanded={scriptOpen}
        data-testid="sketch-script-toggle"
        onclick={() => (scriptOpen = !scriptOpen)}
      >{t('storyboard.modeScript')}</button>

      {#if !android}
        <button
          type="button"
          class="sk-btn desktop-only"
          disabled={exportingPngs}
          data-testid="sketch-export-pngs"
          onclick={() => void exportPngs()}
        >{t('storyboard.sketchExportPngs')}</button>
      {/if}

      <div class="sk-menu-wrap">
        <button
          type="button"
          class="sk-icon"
          aria-label={t('storyboard.sketchMore')}
          aria-expanded={menuOpen}
          data-testid="sketch-more-btn"
          onclick={() => (menuOpen = !menuOpen)}
        >⋯</button>
        {#if menuOpen}
          <div class="sk-menu" role="menu" data-testid="sketch-more-menu">
            <button
              type="button"
              role="menuitemcheckbox"
              aria-checked={penMode}
              data-testid="sketch-pen-mode-toggle"
              onclick={() => { penMode = !penMode; menuOpen = false; }}
            >{penMode ? t('storyboard.sketchPenModeOn') : t('storyboard.sketchPenModeOff')}</button>
            <button
              type="button"
              role="menuitemcheckbox"
              aria-checked={showGuides}
              onclick={() => { showGuides = !showGuides; menuOpen = false; }}
            >{t('storyboard.sketchGuides')}</button>
            <button
              type="button"
              role="menuitemcheckbox"
              aria-checked={dimPaper}
              data-testid="sketch-menu-dim-paper"
              onclick={() => { dimPaper = !dimPaper; menuOpen = false; }}
            >{t('storyboard.sketchDimPaper')}</button>
            {#if session.doc?.underlay}
              <button
                type="button"
                role="menuitem"
                onclick={() => { session.toggleUnderlayVisible(); menuOpen = false; }}
              >{t('storyboard.sketchUnderlay')}</button>
              <button
                type="button"
                role="menuitem"
                onclick={() => { void session.clearUnderlay(); menuOpen = false; }}
              >{t('storyboard.sketchClearUnderlay')}</button>
            {/if}
            <button
              type="button"
              role="menuitem"
              data-testid="sketch-clear-layer"
              onclick={() => { session.clearLayer(activeLayer); menuOpen = false; }}
            >{t('storyboard.sketchClearLayer')}</button>
          </div>
        {/if}
      </div>
    </div>
  </header>

  {#if session.capWarning}
    <div class="sk-banner warn" role="alert" data-testid="sketch-cap-banner">
      <span>{session.capWarning}</span>
    </div>
  {/if}

  {#if session.errorMessage}
    <div class="sk-banner warn" role="alert" data-testid="sketch-error-banner">
      <span>{session.errorMessage}</span>
    </div>
  {/if}

  {#if session.liveConflict || session.conflictCopies.length > 0}
    {@const activeCopy = session.conflictCopies[0] ?? null}
    <div class="sk-banner conflict" role="alert" data-testid="sketch-conflict-banner">
      <span>{t('storyboard.sketchConflictNotice')}</span>
      <div class="sk-banner-actions">
        <button
          type="button"
          class="sk-btn primary"
          data-testid="sketch-combine-btn"
          disabled={session.saving || session.resolving}
          onclick={() => {
            if (session.liveConflict) void session.resolveLive('combine');
            else if (activeCopy) void session.resolveConflictCopy(activeCopy.id, 'combine');
          }}
        >{t('storyboard.sketchCombineBoth')}</button>
        <button
          type="button"
          class="sk-btn"
          data-testid="sketch-keep-mine-btn"
          disabled={session.saving || session.resolving}
          onclick={() => {
            if (session.liveConflict) void session.resolveLive('keep_mine');
            else if (activeCopy) void session.resolveConflictCopy(activeCopy.id, 'keep_mine');
          }}
        >{t('storyboard.sketchKeepMine')}</button>
        <button
          type="button"
          class="sk-btn"
          data-testid="sketch-keep-theirs-btn"
          disabled={session.saving || session.resolving}
          onclick={() => {
            if (session.liveConflict) void session.resolveLive('keep_theirs');
            else if (activeCopy) void session.resolveConflictCopy(activeCopy.id, 'keep_theirs');
          }}
        >{t('storyboard.sketchKeepTheirs')}</button>
      </div>
    </div>
  {/if}

  {#if session.recoveryCopies.length > 0 && !session.recoveryDismissed && !session.liveConflict}
    {@const latestRecovery = session.recoveryCopies[session.recoveryCopies.length - 1]}
    <div class="sk-banner info" role="status" data-testid="sketch-recovery-banner">
      <span>{t('storyboard.sketchRecoveryBanner', { count: session.recoveryCopies.length })}</span>
      <div class="sk-banner-actions">
        <button
          type="button"
          class="sk-btn primary"
          data-testid="sketch-combine-recovered-btn"
          disabled={session.saving || session.resolving}
          onclick={() => void session.combineRecovery(latestRecovery.name)}
        >{t('storyboard.sketchCombineRecovered')}</button>
        <button
          type="button"
          class="sk-btn"
          data-testid="sketch-recovery-dismiss"
          onclick={() => (session.recoveryDismissed = true)}
        >{t('storyboard.close')}</button>
      </div>
    </div>
  {/if}

  <div class="sk-body">
    <aside class="sk-rail desktop-only" aria-label={t('storyboard.sketchTools')}>
      <div class="rail-group">
        <button
          type="button"
          class="rail-btn"
          class:active={tool === 'pen'}
          data-testid="sketch-tool-pen"
          onclick={() => (tool = 'pen')}
        >{t('storyboard.sketchToolPen')}</button>
        <button
          type="button"
          class="rail-btn"
          class:active={tool === 'eraser'}
          data-testid="sketch-tool-eraser"
          onclick={() => (tool = 'eraser')}
        >{t('storyboard.sketchToolEraser')}</button>
        <button
          type="button"
          class="rail-btn"
          class:active={tool === 'box'}
          data-testid="sketch-tool-box"
          onclick={() => (tool = 'box')}
        >{t('storyboard.sketchToolBox')}</button>
        <button
          type="button"
          class="rail-btn"
          class:active={tool === 'knife'}
          data-testid="sketch-tool-knife"
          onclick={() => (tool = 'knife')}
        >{t('storyboard.sketchToolKnife')}</button>
      </div>

      <div class="rail-group swatches" role="group" aria-label={t('storyboard.sketchInkColors')}>
        {#each COLORS as c (c)}
          <button
            type="button"
            class="swatch"
            class:active={color === c}
            aria-label={c}
            aria-pressed={color === c}
            data-testid={`sketch-color-${c}`}
            style:background={SKETCH_PALETTE[c]}
            onclick={() => { color = c; tool = 'pen'; }}
          ></button>
        {/each}
      </div>

      <div class="rail-group sizes" role="group" aria-label={t('storyboard.sketchSizes')}>
        {#each SIZES as s (s)}
          <button
            type="button"
            class="size-btn"
            class:active={size === s}
            aria-label={s}
            aria-pressed={size === s}
            data-testid={`sketch-size-${s}`}
            onclick={() => { size = s; tool = 'pen'; }}
          >
            <span class={`dot dot-${s}`}></span>
          </button>
        {/each}
      </div>

      <div class="rail-group sizes">
        <button
          type="button"
          class="size-btn"
          aria-label={t('storyboard.sketchZoomOut')}
          data-testid="sketch-zoom-out"
          onclick={() => canvasRef?.zoomBy(1 / 1.25)}
        >−</button>
        <button
          type="button"
          class="size-btn"
          aria-label={t('storyboard.sketchZoomIn')}
          data-testid="sketch-zoom-in"
          onclick={() => canvasRef?.zoomBy(1.25)}
        >+</button>
      </div>

      <button
        type="button"
        class="rail-btn"
        data-testid="sketch-zoom-fit"
        onclick={() => canvasRef?.resetZoom()}
      >{t('storyboard.sketchZoomFit')}</button>
    </aside>

    <main class="sk-main">
      {#if session.status === 'loading'}
        <div class="sk-state" data-testid="sketch-loading">{t('storyboard.sketchLoading')}</div>
      {:else if session.status === 'missing'}
        <div class="sk-state missing" data-testid="sketch-missing-state">
          {#if session.isSyncWaiting}
            <p data-testid="sketch-sync-waiting">{t('storyboard.sketchWaitingForSync')}</p>
          {:else}
            <p>{t('storyboard.sketchFileMissing')}</p>
            <div class="sk-state-actions">
              <button
                type="button"
                class="sk-btn"
                data-testid="sketch-missing-remove"
                onclick={async () => {
                  if (await session.removeMissingLink()) onclose();
                }}
              >{t('storyboard.removeRough')}</button>
              <button
                type="button"
                class="sk-btn primary"
                data-testid="sketch-missing-new"
                onclick={() => session.startNewAfterMissing()}
              >{t('storyboard.sketchStartNew')}</button>
            </div>
          {/if}
        </div>
      {:else if session.status === 'ready' && session.doc}
        <SketchCanvas
          bind:this={canvasRef}
          doc={session.doc}
          renderRev={session.renderRev}
          {tool}
          layer={activeLayer}
          {color}
          {size}
          {dimPaper}
          {showGuides}
          {penMode}
          spacePan={spaceDown}
          disabled={session.resolving}
          {underlaySrc}
          oncommit={handleCommit}
          onpenmode={() => (penMode = true)}
          oncapwarn={() => (session.capWarning = t('storyboard.sketchCapReached'))}
        />
      {:else if session.status === 'error'}
        <div class="sk-state" data-testid="sketch-error-state">{session.errorMessage ?? t('storyboard.missingRough')}</div>
      {/if}
    </main>

    {#if scriptOpen && currentBlock}
      <aside class="sk-script" aria-label={t('storyboard.modeScript')} data-testid="sketch-script-panel">
        <div class="sk-script-head">
          <strong>{folioHeading}</strong>
          <button
            type="button"
            class="sk-btn"
            data-testid="sketch-edit-script"
            onclick={() => void editScript()}
          >{t('storyboard.sketchEditScript')}</button>
        </div>
        <div class="sk-script-body">
          {#each currentBlock.panels as panel, pIdx (pIdx)}
            <div class="sk-panel">
              <div class="sk-panel-head">{t('storyboard.panelHeading', { n: panel.index + 1 })}</div>
              {#each panel.lines as ln, lIdx (lIdx)}
                <div class="sk-panel-line">{ln.speaker ? `${ln.speaker}: ${ln.text}` : ln.text}</div>
              {/each}
            </div>
          {/each}
        </div>
      </aside>
    {/if}
  </div>

  <nav class="sk-phone-pill phone-only" aria-label={t('storyboard.sketchTools')} data-testid="sketch-phone-pill">
    <button type="button" class="pill-btn" class:active={tool === 'pen'} data-testid="sketch-phone-pen" onclick={() => (tool = 'pen')}>{t('storyboard.sketchToolPen')}</button>
    <button type="button" class="pill-btn" class:active={tool === 'eraser'} data-testid="sketch-phone-eraser" onclick={() => (tool = 'eraser')}>{t('storyboard.sketchToolEraser')}</button>
    <button type="button" class="pill-btn" class:active={tool === 'box'} data-testid="sketch-phone-box" onclick={() => (tool = 'box')}>{t('storyboard.sketchToolBox')}</button>
    <button type="button" class="pill-btn" class:active={tool === 'knife'} data-testid="sketch-phone-knife" onclick={() => (tool = 'knife')}>{t('storyboard.sketchToolKnife')}</button>
    <button
      type="button"
      class="swatch phone-swatch"
      aria-label={t('storyboard.sketchInkColors')}
      style:background={SKETCH_PALETTE[color]}
      onclick={() => {
        const idx = COLORS.indexOf(color);
        color = COLORS[(idx + 1) % COLORS.length];
        tool = 'pen';
      }}
    ></button>
    <button
      type="button"
      class="pill-btn"
      aria-label={t('storyboard.sketchSizes')}
      data-testid="sketch-phone-size"
      onclick={() => {
        const idx = SIZES.indexOf(size);
        size = SIZES[(idx + 1) % SIZES.length];
        tool = 'pen';
      }}
    >
      <span class={`dot dot-${size}`}></span>
    </button>
    <button
      type="button"
      class="pill-btn active"
      data-testid="sketch-phone-layer"
      onclick={() => selectLayer(activeLayer === 'rough' ? 'ink' : 'rough')}
    >{activeLayer === 'rough' ? t('storyboard.sketchLayerRough') : t('storyboard.sketchLayerInk')}</button>
  </nav>
</div>

<style>
  .sketch-sheet {
    position: fixed;
    inset: 0;
    z-index: 95;
    display: flex;
    flex-direction: column;
    height: 100dvh;
    background: var(--bg);
    color: var(--ink);
    font-family: var(--sans);
    padding-top: env(safe-area-inset-top, 0px);
    padding-bottom: env(safe-area-inset-bottom, 0px);
  }
  .sk-top {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    padding: 8px 12px;
    border-bottom: 1px solid var(--line);
    background: var(--bg-raise);
    flex-shrink: 0;
    flex-wrap: wrap;
  }
  .sk-left,
  .sk-mid,
  .sk-right,
  .sk-nav,
  .sk-layers,
  .sk-underlay {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .sk-folio {
    font-size: 0.84rem;
    font-weight: 600;
    min-width: 54px;
    text-align: center;
  }
  .sk-btn,
  .sk-pill,
  .sk-icon,
  .rail-btn,
  .pill-btn {
    border: 1px solid var(--line);
    border-radius: 5px;
    background: var(--bg);
    color: var(--ink);
    padding: 5px 9px;
    font: inherit;
    font-size: 0.78rem;
    cursor: pointer;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 4px;
  }
  .sk-icon {
    min-width: 30px;
    padding: 5px 7px;
  }
  .sk-btn.primary {
    background: var(--akari);
    border-color: var(--akari);
    color: var(--bg);
    font-weight: 600;
  }
  .sk-btn.active,
  .sk-pill.active,
  .rail-btn.active,
  .pill-btn.active {
    border-color: var(--akari);
    background: color-mix(in oklch, var(--akari) 16%, var(--bg));
  }
  .sk-btn:disabled,
  .sk-icon:disabled {
    opacity: 0.4;
    cursor: default;
  }
  .sk-range {
    width: 64px;
    accent-color: var(--akari);
  }
  .sk-menu-wrap {
    position: relative;
  }
  .sk-menu {
    position: absolute;
    right: 0;
    top: calc(100% + 4px);
    z-index: 20;
    min-width: 180px;
    border: 1px solid var(--line);
    border-radius: 8px;
    background: var(--bg-raise);
    padding: 4px;
    display: flex;
    flex-direction: column;
    gap: 2px;
    box-shadow: 0 8px 24px color-mix(in oklch, var(--shadow) 30%, transparent);
  }
  .sk-menu button {
    border: 0;
    background: transparent;
    color: var(--ink);
    text-align: left;
    padding: 7px 10px;
    border-radius: 5px;
    font: inherit;
    font-size: 0.8rem;
    cursor: pointer;
  }
  .sk-menu button:hover {
    background: var(--bg);
  }
  .sk-banner {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    flex-wrap: wrap;
    padding: 8px 14px;
    border-bottom: 1px solid var(--line);
    background: var(--bg-raise);
    font-size: 0.8rem;
  }
  .sk-banner.warn,
  .sk-banner.conflict {
    border-bottom-color: var(--shu);
    color: var(--shu);
  }
  .sk-banner-actions {
    display: flex;
    gap: 6px;
    flex-wrap: wrap;
  }
  .sk-body {
    flex: 1 1 auto;
    min-height: 0;
    display: flex;
    position: relative;
    overflow: hidden;
  }
  .sk-rail {
    width: 82px;
    flex-shrink: 0;
    border-right: 1px solid var(--line);
    background: var(--bg-raise);
    padding: 10px 8px;
    display: flex;
    flex-direction: column;
    gap: 12px;
    overflow-y: auto;
  }
  .rail-group {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .swatches {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 6px;
    justify-items: center;
  }
  .swatch {
    width: 24px;
    height: 24px;
    border-radius: 999px;
    border: 2px solid var(--line);
    cursor: pointer;
    padding: 0;
  }
  .swatch.active {
    border-color: var(--akari);
    box-shadow: 0 0 0 2px var(--bg-raise), 0 0 0 4px var(--akari);
  }
  .sizes {
    flex-direction: row;
    justify-content: space-between;
  }
  .size-btn {
    border: 1px solid var(--line);
    border-radius: 5px;
    background: var(--bg);
    width: 22px;
    height: 26px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
    padding: 0;
  }
  .size-btn.active {
    border-color: var(--akari);
  }
  .dot {
    border-radius: 999px;
    background: var(--ink);
    display: inline-block;
  }
  .dot-fine {
    width: 4px;
    height: 4px;
  }
  .dot-med {
    width: 7px;
    height: 7px;
  }
  .dot-bold {
    width: 11px;
    height: 11px;
  }
  .sk-main {
    flex: 1 1 auto;
    min-width: 0;
    min-height: 0;
    display: flex;
  }
  .sk-state {
    margin: auto;
    padding: 20px;
    border: 1px solid var(--line);
    border-radius: 8px;
    background: var(--bg-raise);
    display: flex;
    flex-direction: column;
    gap: 12px;
    align-items: center;
    max-width: 360px;
    text-align: center;
    font-size: 0.85rem;
  }
  .sk-state p {
    margin: 0;
  }
  .sk-state-actions {
    display: flex;
    gap: 8px;
  }
  .sk-script {
    width: 300px;
    flex-shrink: 0;
    border-left: 1px solid var(--line);
    background: var(--bg-raise);
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }
  .sk-script-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 10px 12px;
    border-bottom: 1px solid var(--line);
    font-size: 0.82rem;
  }
  .sk-script-body {
    flex: 1 1 auto;
    overflow-y: auto;
    padding: 10px 12px;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .sk-panel {
    padding: 7px 9px;
    border: 1px solid var(--line);
    border-radius: 6px;
    background: var(--bg);
    font-size: 0.8rem;
  }
  .sk-panel-head {
    font-size: 0.72rem;
    color: var(--ink-3);
    margin-bottom: 4px;
  }
  .sk-panel-line {
    line-height: 1.45;
  }
  .phone-only {
    display: none;
  }
  @media (max-width: 719px) {
    .desktop-only {
      display: none !important;
    }
    .phone-only {
      display: flex;
    }
    .sk-top {
      padding: 6px 8px;
    }
    .sk-script {
      position: absolute;
      left: 0;
      right: 0;
      bottom: 0;
      width: auto;
      max-height: 42dvh;
      border-left: 0;
      border-top: 1px solid var(--line);
      z-index: 15;
    }
    .sk-phone-pill {
      align-items: center;
      justify-content: center;
      gap: 6px;
      padding: 6px 10px;
      border-top: 1px solid var(--line);
      background: var(--bg-raise);
      flex-shrink: 0;
    }
    .phone-swatch {
      width: 26px;
      height: 26px;
      flex-shrink: 0;
    }
    .pill-btn {
      min-height: 34px;
      padding: 4px 8px;
    }
  }
</style>
