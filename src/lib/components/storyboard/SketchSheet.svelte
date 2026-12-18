<script lang="ts">
  import { onDestroy, onMount } from 'svelte';
  import { t } from '../../i18n';
  import type { ComicFormat } from '../../ipc/types/ComicFormat';
  import type { SketchColor } from '../../ipc/types/SketchColor';
  import type { SketchLayerId } from '../../ipc/types/SketchLayerId';
  import type { SketchSize } from '../../ipc/types/SketchSize';
  import { isMobileOs } from '../../platform';
  import { editorSession } from '../../stores/editorSession.svelte';
  import { drawingExport } from '../../storyboard/drawingExport.svelte';
  import { parseStoryboard, type PageBlock, type SpreadLayout, type StoryboardDoc } from '../../storyboard/index';
  import { panelDrafts } from '../../storyboard/panelDrafts.svelte';
  import { SKETCH_PALETTE } from '../../storyboard/sketch';
  import type { SketchCommand } from '../../storyboard/sketchFrames';
  import { fingerprintBlock, SketchSession } from '../../storyboard/sketchSession.svelte';
  import { handleSketchKeydown, stepSketchSize } from '../../storyboard/sketchShortcuts';
  import { storyboardStore, toRelativeRoughLink, type SketchTarget } from '../../storyboard/store.svelte';
  import { checkSketchSheetDrafts } from '../../storyboard/transitions';
  import Icon, { type IconName } from '../ui/Icon.svelte';
  import OrphanedPanelDrafts from './OrphanedPanelDrafts.svelte';
  import PanelNotesEditor from './PanelNotesEditor.svelte';
  import SketchCanvas, { type SketchTool } from './SketchCanvas.svelte';
  import SketchHelpPopover from './SketchHelpPopover.svelte';
  import SketchPhoneLayerSheet from './SketchPhoneLayerSheet.svelte';
  import SketchRail from './SketchRail.svelte';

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
  let layerColor = $state<Record<SketchLayerId, SketchColor>>({ rough: 'blue', ink: 'black' });
  let size = $state<SketchSize>('med');
  let dimPaper = $state(false);
  let showGuides = $state(true);
  let scriptOpen = $state(false);
  let viewOpen = $state(false);
  let helpOpen = $state(false);
  let menuOpen = $state(false);
  let railPop = $state<'opacity' | 'color' | 'size' | null>(null);
  let phoneSheetOpen = $state(false);
  let penMode = $state(false);
  let spaceDown = $state(false);
  let zoomPct = $state(100);
  let roughOpacityPreview = $state<number | null>(null);
  let whisperText = $state<string | null>(null);
  let lastPointerTouch = $state(false);
  let whisperTimer: ReturnType<typeof setTimeout> | null = null;
  let closingPromise: Promise<boolean> | null = null;
  let lastOpenedKey = '';

  const color = $derived(layerColor[activeLayer]);

  const PHONE_TOOLS: readonly { id: SketchTool; icon: IconName }[] = [
    { id: 'pen', icon: 'pen' },
    { id: 'eraser', icon: 'eraser' },
    { id: 'box', icon: 'frameBox' },
    { id: 'knife', icon: 'knife' },
  ];
  const COLOR_CYCLE: readonly SketchColor[] = ['black', 'blue', 'gray', 'red'];
  const SIZES: readonly SketchSize[] = ['fine', 'med', 'bold'];

  const effectiveTarget = $derived(currentTarget ?? target);
  const isRtl = $derived(effectiveTarget.format === 'manga');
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
  const leftNavIndex = $derived(isRtl ? nextBlockIndex : prevBlockIndex);
  const rightNavIndex = $derived(isRtl ? prevBlockIndex : nextBlockIndex);
  const leftNavLabel = $derived(isRtl ? t('storyboard.readNext') : t('storyboard.readPrev'));
  const rightNavLabel = $derived(isRtl ? t('storyboard.readPrev') : t('storyboard.readNext'));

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

  function toolLabel(id: SketchTool): string {
    if (id === 'pen') return t('storyboard.sketchToolPen');
    if (id === 'eraser') return t('storyboard.sketchToolEraser');
    if (id === 'box') return t('storyboard.sketchToolBox');
    return t('storyboard.sketchToolKnife');
  }

  function colorLabel(id: SketchColor): string {
    if (id === 'black') return t('storyboard.sketchColorBlack');
    if (id === 'blue') return t('storyboard.sketchColorBlue');
    if (id === 'gray') return t('storyboard.sketchColorGray');
    return t('storyboard.sketchColorRed');
  }

  function closePopovers(): boolean {
    roughOpacityPreview = null;
    if (phoneSheetOpen || viewOpen || helpOpen || menuOpen || railPop !== null) {
      phoneSheetOpen = false;
      viewOpen = false;
      helpOpen = false;
      menuOpen = false;
      railPop = null;
      return true;
    }
    return false;
  }

  function showWhisper(msg: string): void {
    whisperText = msg;
    if (whisperTimer) clearTimeout(whisperTimer);
    whisperTimer = setTimeout(() => {
      whisperTimer = null;
      whisperText = null;
    }, 2500);
  }

  function hideWhisper(): void {
    if (whisperTimer) {
      clearTimeout(whisperTimer);
      whisperTimer = null;
    }
    whisperText = null;
  }

  function selectTool(next: SketchTool): void {
    tool = next;
    closePopovers();
    if (next === 'knife') {
      const hint = lastPointerTouch || android ? t('storyboard.sketchToolKnifeTouchHint') : t('storyboard.sketchToolKnifeHint');
      showWhisper(`${t('storyboard.sketchToolKnife')} — ${hint}`);
    } else if (next === 'box') {
      showWhisper(t('storyboard.sketchToolBoxHint'));
    } else if (next === 'pen') {
      showWhisper(`${t('storyboard.sketchToolPen')} · ${colorLabel(color)}`);
    } else {
      showWhisper(t('storyboard.sketchToolEraser'));
    }
  }

  function selectColor(next: SketchColor): void {
    layerColor = { ...layerColor, [activeLayer]: next };
    tool = 'pen';
    showWhisper(`${t('storyboard.sketchToolPen')} · ${colorLabel(next)}`);
  }

  function selectSize(next: SketchSize): void {
    size = next;
    tool = 'pen';
  }

  function selectLayer(next: SketchLayerId): void {
    activeLayer = next;
    const name = next === 'rough' ? t('storyboard.sketchLayerRough') : t('storyboard.sketchLayerInk');
    showWhisper(`${name} · ${colorLabel(layerColor[next])}`);
  }

  function handleEnsureVisible(layerId: SketchLayerId): void {
    if (session.ensureLayerVisible(layerId)) {
      const name = layerId === 'rough' ? t('storyboard.sketchLayerRough') : t('storyboard.sketchLayerInk');
      showWhisper(t('storyboard.sketchLayerShown', { layer: name }));
    }
  }

  function openBlock(tTarget: SketchTarget): void {
    roughOpacityPreview = null;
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

  function handleCommit(cmd: SketchCommand): void {
    session.commitCommand(cmd);
  }

  function refreshFingerprintAfterPanelEdit(): void {
    const freshBody = editorSession.bodyOf(effectiveTarget.docId) ?? '';
    const latest = parseStoryboard(freshBody).blocks[effectiveTarget.blockIndex] ?? null;
    session.refreshBlockFingerprint(latest);
  }

  async function redirectToDraftBlock(blockIndex: number): Promise<boolean> {
    const ok = await session.flush({ closing: false });
    if (!ok || session.dirty || session.hasBlockingConflict) return false;
    storyboardStore.selectedBlock = blockIndex;
    currentTarget = { docId: effectiveTarget.docId, docPath: effectiveTarget.docPath, blockIndex, format: effectiveTarget.format as ComicFormat };
    canvasRef?.resetZoom();
    return true;
  }

  async function guardDraftsBeforeLeave(allowBlocked: boolean): Promise<boolean> {
    const guard = await checkSketchSheetDrafts(effectiveTarget.docId, effectiveTarget.blockIndex, allowBlocked);
    if (guard.ok) return true;
    if (guard.redirectBlockIndex !== null && !(await redirectToDraftBlock(guard.redirectBlockIndex))) return false;
    scriptOpen = true;
    return false;
  }

  async function requestClose(allowBlocked = false): Promise<boolean> {
    if (closingPromise) return closingPromise;
    closingPromise = (async () => {
      if (!(await guardDraftsBeforeLeave(allowBlocked))) return false;
      const ok = await session.flush({ closing: true, allowDiscard: true });
      if (!ok || session.hasBlockingConflict) return false;
      onclose();
      return true;
    })();
    try { return await closingPromise; } finally { closingPromise = null; }
  }

  function unwindOrClose(): void {
    if (closePopovers()) return;
    if (scriptOpen && window.innerWidth < 720) { scriptOpen = false; return; }
    void requestClose();
  }

  async function navigateBlock(nextIndex: number | null): Promise<void> {
    if (nextIndex === null) return;
    closePopovers();
    if (!(await guardDraftsBeforeLeave(false))) return;
    await redirectToDraftBlock(nextIndex);
  }

  async function editScript(): Promise<void> {
    if (await requestClose(true)) await storyboardStore.jumpToScript(effectiveTarget.docId, effectiveTarget.blockIndex);
  }

  const hasShareContent = $derived(
    Boolean(session.doc && (session.doc.strokes.length || session.doc.frames.length || session.doc.underlay)),
  );
  const orphanedDrafts = $derived(panelDrafts.orphanedFor(effectiveTarget.docId, parsed, effectiveTarget.blockIndex));

  async function openDrawingHandoff(): Promise<void> {
    menuOpen = false;
    const ok = await session.flush({ closing: false });
    if (!ok || session.hasBlockingConflict) return;
    if (!android) return drawingExport.openDialog('page', effectiveTarget.blockIndex);
    if (!session.doc || !hasShareContent) return;
    drawingExport.openShare({
      docId: effectiveTarget.docId,
      blockIndex: effectiveTarget.blockIndex,
      folioHeading,
      kind: session.doc.kind,
      hasUnderlay: Boolean(session.relPath && session.doc.underlay),
      externalRough: Boolean(!session.relPath && session.doc.underlay),
    });
  }

  function onWindowKeydown(e: KeyboardEvent): void {
    if (drawingExport.dialogTarget !== null || drawingExport.shareTarget !== null) return;
    handleSketchKeydown(e, {
      setTool: (next) => selectTool(next),
      setColor: (next) => selectColor(next),
      stepSize: (delta) => selectSize(stepSketchSize(size, delta)),
      toggleLayer: () => selectLayer(activeLayer === 'rough' ? 'ink' : 'rough'),
      toggleGuides: () => (showGuides = !showGuides),
      toggleDimPaper: () => (dimPaper = !dimPaper),
      toggleHelp: () => {
        if (android || window.innerWidth < 720) return;
        const next = !helpOpen;
        closePopovers();
        helpOpen = next;
      },
      zoomIn: () => canvasRef?.zoomBy(1.25),
      zoomOut: () => canvasRef?.zoomBy(1 / 1.25),
      zoomFit: () => canvasRef?.resetZoom(),
      undo: () => session.undo(),
      redo: () => session.redo(),
      setSpaceDown: (down) => (spaceDown = down),
      onEscape: () => unwindOrClose(),
      focusSheet: () => sheetEl?.focus({ preventScroll: true }),
    });
  }

  function onWindowKeyup(e: KeyboardEvent): void {
    if (e.code === 'Space') spaceDown = false;
  }

  function onWindowBlur(): void {
    spaceDown = false;
  }

  function onSheetPointerDown(e: PointerEvent): void {
    const el = e.target instanceof Element ? e.target : null;
    if (el && (viewOpen || helpOpen || menuOpen || railPop !== null)) {
      if (!el.closest('.sk-pop-wrap, .opacity-wrap, .compact-wrap, .rail-pop')) {
        viewOpen = false;
        helpOpen = false;
        menuOpen = false;
        railPop = null;
        roughOpacityPreview = null;
      }
    }
    if (el && el.closest('.sk-top button, .sk-rail button, .sk-phone-pill button, .sk-zoom-pill button')) {
      e.preventDefault();
    }
  }

  onMount(() => {
    sheetEl?.focus({ preventScroll: true });
    window.addEventListener('keydown', onWindowKeydown, true);
    window.addEventListener('keyup', onWindowKeyup, true);
    window.addEventListener('blur', onWindowBlur);
    onregisterback?.(() => unwindOrClose());
    return () => {
      window.removeEventListener('keydown', onWindowKeydown, true);
      window.removeEventListener('keyup', onWindowKeyup, true);
      window.removeEventListener('blur', onWindowBlur);
      onregisterback?.(null);
    };
  });

  onDestroy(() => {
    hideWhisper();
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
  onpointerdown={onSheetPointerDown}
  onkeydown={(e) => e.stopPropagation()}
>
  <header class="sk-top">
    <div class="sk-left">
      <button
        type="button"
        class="sk-btn primary"
        data-testid="sketch-done"
        title={`${t('storyboard.sketchDone')} (Esc)`}
        onclick={() => void requestClose()}
      >{t('storyboard.sketchDone')}</button>

      <div class="sk-nav">
        <button
          type="button"
          class="sk-ghost-icon"
          aria-label={leftNavLabel}
          title={leftNavLabel}
          disabled={leftNavIndex === null}
          data-testid={isRtl ? 'sketch-next-page' : 'sketch-prev-page'}
          onclick={() => void navigateBlock(leftNavIndex)}
        ><Icon name="chev" size={14} class="flip-x" /></button>
        <span class="sk-folio" data-testid="sketch-folio">{folioHeading}</span>
        <button
          type="button"
          class="sk-ghost-icon"
          aria-label={rightNavLabel}
          title={rightNavLabel}
          disabled={rightNavIndex === null}
          data-testid={isRtl ? 'sketch-prev-page' : 'sketch-next-page'}
          onclick={() => void navigateBlock(rightNavIndex)}
        ><Icon name="chev" size={14} /></button>
      </div>
    </div>

    <div class="sk-mid">
      <button
        type="button"
        class="sk-ghost-icon"
        aria-label={t('storyboard.sketchUndo')}
        title={`${t('storyboard.sketchUndo')} (Ctrl+Z)`}
        disabled={!session.canUndo || session.resolving}
        data-testid="sketch-undo"
        onclick={() => session.undo()}
      ><Icon name="undo" size={15} /></button>
      <button
        type="button"
        class="sk-ghost-icon"
        aria-label={t('storyboard.sketchRedo')}
        title={`${t('storyboard.sketchRedo')} (Ctrl+Shift+Z)`}
        disabled={!session.canRedo || session.resolving}
        data-testid="sketch-redo"
        onclick={() => session.redo()}
      ><Icon name="redo" size={15} /></button>
    </div>

    <div class="sk-right">
      <button
        type="button"
        class="sk-ghost"
        class:active={scriptOpen}
        aria-label={t('storyboard.panels')}
        title={t('storyboard.panels')}
        aria-expanded={scriptOpen}
        data-testid="sketch-script-toggle"
        onclick={() => {
          closePopovers();
          scriptOpen = !scriptOpen;
        }}
      ><Icon name="script" size={14} /><span class="desktop-label">{t('storyboard.panelsCount', { count: currentBlock?.panels.length ?? 0 })}</span></button>

      <div class="sk-pop-wrap desktop-only">
        <button
          type="button"
          class="sk-ghost"
          class:active={viewOpen}
          aria-expanded={viewOpen}
          data-testid="sketch-view-btn"
          onclick={() => {
            const next = !viewOpen;
            closePopovers();
            viewOpen = next;
          }}
        ><span>{t('storyboard.sketchView')}</span><span class="caret" aria-hidden="true">▾</span></button>
        {#if viewOpen}
          <div class="sk-menu" role="menu" data-testid="sketch-view-menu">
            <button
              type="button"
              role="menuitemcheckbox"
              aria-checked={showGuides}
              data-testid="sketch-guides-toggle"
              onclick={() => { showGuides = !showGuides; }}
            ><span>{t('storyboard.sketchGuides')}</span><kbd aria-hidden="true">{'G'}</kbd></button>
            <button
              type="button"
              role="menuitemcheckbox"
              aria-checked={dimPaper}
              data-testid="sketch-dim-paper"
              onclick={() => { dimPaper = !dimPaper; }}
            ><span>{t('storyboard.sketchDimPaper')}</span><kbd aria-hidden="true">{'D'}</kbd></button>
            <button
              type="button"
              role="menuitemcheckbox"
              aria-checked={penMode}
              data-testid="sketch-pen-mode-toggle"
              onclick={() => { penMode = !penMode; }}
            ><span>{penMode ? t('storyboard.sketchPenModeOn') : t('storyboard.sketchPenModeOff')}</span></button>
            {#if session.doc?.underlay}
              <button
                type="button"
                role="menuitemcheckbox"
                aria-checked={session.doc.underlay_visible}
                onclick={() => session.toggleUnderlayVisible()}
              ><span>{t('storyboard.sketchUnderlay')}</span></button>
            {/if}
          </div>
        {/if}
      </div>

      {#if !android}
        <div class="sk-pop-wrap desktop-only">
          <button
            type="button"
            class="sk-ghost-icon"
            class:active={helpOpen}
            aria-label={t('storyboard.sketchShortcuts')}
            title={`${t('storyboard.sketchShortcuts')} (?)`}
            aria-expanded={helpOpen}
            data-testid="sketch-help-btn"
            onclick={() => {
              const next = !helpOpen;
              closePopovers();
              helpOpen = next;
            }}
          >?</button>
          {#if helpOpen}
            <SketchHelpPopover onclose={() => (helpOpen = false)} />
          {/if}
        </div>
      {/if}

      <div class="sk-pop-wrap">
        <button
          type="button"
          class="sk-ghost-icon"
          aria-label={t('storyboard.sketchMore')}
          title={t('storyboard.sketchMore')}
          aria-expanded={menuOpen}
          data-testid="sketch-more-btn"
          onclick={() => {
            const next = !menuOpen;
            closePopovers();
            menuOpen = next;
          }}
        ><Icon name="more" size={15} /></button>
        {#if menuOpen}
          <div class="sk-menu" role="menu" data-testid="sketch-more-menu">
            <button
              type="button"
              role="menuitem"
              data-testid="sketch-clear-layer"
              onclick={() => { session.clearLayer(activeLayer); menuOpen = false; }}
            ><span>{t('storyboard.sketchClearLayer')}</span></button>
            {#if session.doc?.underlay}
              <button
                type="button"
                role="menuitem"
                data-testid="sketch-underlay-clear"
                onclick={() => { void session.clearUnderlay(); menuOpen = false; }}
              ><span>{t('storyboard.sketchClearUnderlay')}</span></button>
            {/if}
            {#if android}
              <button type="button" role="menuitem" disabled={!hasShareContent} data-testid="sketch-share-page" onclick={() => void openDrawingHandoff()}><span>{t('storyboard.sketchSharePage')}</span></button>
            {:else}
              <button type="button" role="menuitem" data-testid="sketch-export-drawing" onclick={() => void openDrawingHandoff()}><span>{t('storyboard.sketchExportDrawing')}</span></button>
            {/if}
          </div>
        {/if}
      </div>
    </div>
  </header>

  <div class="sk-banners">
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
  </div>

  <div class="sk-body">
    <SketchRail
      {tool}
      {activeLayer}
      {color}
      {size}
      doc={session.doc}
      {roughOpacityPreview}
      {railPop}
      onselecttool={selectTool}
      onselectlayer={selectLayer}
      ontogglelayervisible={(l) => session.toggleLayerVisible(l)}
      onopacitypreview={(v) => (roughOpacityPreview = v)}
      onopacitycommit={(v) => session.setLayerOpacity('rough', v)}
      onrailpop={(next) => {
        closePopovers();
        railPop = next;
      }}
      ontoggleunderlay={() => session.toggleUnderlayVisible()}
      onselectcolor={selectColor}
      onselectsize={selectSize}
    />

    <div class="sk-main">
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
          roughOpacityOverride={roughOpacityPreview}
          oncommit={handleCommit}
          onpenmode={() => (penMode = true)}
          oncapwarn={() => (session.capWarning = t('storyboard.sketchCapReached'))}
          onensurevisible={handleEnsureVisible}
          onstrokestart={(pt) => {
            lastPointerTouch = pt === 'touch';
            hideWhisper();
            closePopovers();
          }}
          onzoomchange={(z) => (zoomPct = Math.round(z * 100))}
        />
        <div
          class="sk-whisper desktop-only"
          class:is-empty={!whisperText}
          role="status"
          aria-live="polite"
          data-testid="sketch-whisper"
        >{whisperText ?? ''}</div>
        <div class="sk-zoom-pill desktop-only" role="group" aria-label={t('storyboard.sketchZoom')}>
          <button
            type="button"
            class="zoom-btn"
            aria-label={t('storyboard.sketchZoomOut')}
            title={`${t('storyboard.sketchZoomOut')} (-)`}
            data-testid="sketch-zoom-out"
            onclick={() => canvasRef?.zoomBy(1 / 1.25)}
          ><Icon name="minus" size={12} /></button>
          <button
            type="button"
            class="zoom-pct"
            aria-label={`${zoomPct}% — ${t('storyboard.sketchZoomFit')}`}
            title={`${t('storyboard.sketchZoomFit')} (0)`}
            data-testid="sketch-zoom-fit"
            onclick={() => canvasRef?.resetZoom()}
          >{zoomPct}%</button>
          <button
            type="button"
            class="zoom-btn"
            aria-label={t('storyboard.sketchZoomIn')}
            title={`${t('storyboard.sketchZoomIn')} (+)`}
            data-testid="sketch-zoom-in"
            onclick={() => canvasRef?.zoomBy(1.25)}
          ><Icon name="plus" size={12} /></button>
        </div>
      {:else if session.status === 'error'}
        <div class="sk-state" data-testid="sketch-error-state">{session.errorMessage ?? t('storyboard.missingRough')}</div>
      {/if}
    </div>

    {#if scriptOpen && ((currentBlock && currentBlock.kind !== 'blank') || orphanedDrafts.length > 0)}
      <aside class="sk-script" aria-label={t('storyboard.panels')} data-testid="sketch-script-panel">
        <div class="sk-script-head">
          <strong>{folioHeading}</strong>
          <button
            type="button"
            class="sk-btn"
            data-testid="sketch-edit-script"
            onclick={() => void editScript()}
          ><span>{t('storyboard.sheetFull')}</span><span aria-hidden="true">→</span></button>
        </div>
        <div class="sk-script-body">
          <OrphanedPanelDrafts docId={effectiveTarget.docId} {parsed} blockIndex={effectiveTarget.blockIndex} />
          {#if currentBlock && currentBlock.kind !== 'blank'}
            <PanelNotesEditor
              docId={effectiveTarget.docId}
              {parsed}
              block={currentBlock}
              compact
              oncommit={refreshFingerprintAfterPanelEdit}
              onopenscript={() => void editScript()}
            />
          {/if}
        </div>
      </aside>
    {/if}

    {#if phoneSheetOpen && session.doc}
      <SketchPhoneLayerSheet
        doc={session.doc}
        {activeLayer}
        {showGuides}
        {dimPaper}
        {penMode}
        onselectlayer={selectLayer}
        ontogglevisible={(l) => session.toggleLayerVisible(l)}
        onsetopacity={(v) => session.setLayerOpacity('rough', v)}
        ontoggleunderlay={() => session.toggleUnderlayVisible()}
        onclearunderlay={() => void session.clearUnderlay()}
        ontoggleguides={() => (showGuides = !showGuides)}
        ontoggledim={() => (dimPaper = !dimPaper)}
        ontogglepenmode={() => (penMode = !penMode)}
        onfitzoom={() => canvasRef?.resetZoom()}
        onclose={() => (phoneSheetOpen = false)}
      />
    {/if}
  </div>

  <nav class="sk-phone-pill phone-only" aria-label={t('storyboard.sketchTools')} data-testid="sketch-phone-pill">
    {#each PHONE_TOOLS as item (item.id)}
      <button
        type="button"
        class="pill-btn"
        class:active={tool === item.id}
        aria-label={toolLabel(item.id)}
        aria-pressed={tool === item.id}
        data-testid={`sketch-phone-${item.id}`}
        onclick={() => selectTool(item.id)}
      ><Icon name={item.icon} size={17} /></button>
    {/each}
    <button
      type="button"
      class="pill-btn pill-swatch-btn"
      aria-label={t('storyboard.sketchInkColors')}
      data-testid="sketch-phone-color"
      onclick={() => {
        const idx = COLOR_CYCLE.indexOf(color);
        selectColor(COLOR_CYCLE[(idx + 1) % COLOR_CYCLE.length]);
      }}
    ><span class="phone-swatch-dot" style:background={SKETCH_PALETTE[color]}></span></button>
    <button
      type="button"
      class="pill-btn"
      aria-label={t('storyboard.sketchSizes')}
      data-testid="sketch-phone-size"
      onclick={() => {
        const idx = SIZES.indexOf(size);
        selectSize(SIZES[(idx + 1) % SIZES.length]);
      }}
    ><span class={`dot dot-${size}`}></span></button>
    <button
      type="button"
      class="pill-btn pill-layer"
      aria-expanded={phoneSheetOpen}
      data-testid="sketch-phone-layer"
      onclick={() => {
        const next = !phoneSheetOpen;
        closePopovers();
        phoneSheetOpen = next;
      }}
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
    padding: 6px 12px;
    border-bottom: 1px solid var(--line);
    background: var(--bg-rail);
    flex-shrink: 0;
  }
  .sk-left,
  .sk-mid,
  .sk-right,
  .sk-nav {
    display: flex;
    align-items: center;
    gap: 4px;
  }
  .sk-left {
    gap: 8px;
  }
  .sk-folio {
    font-size: 0.82rem;
    font-weight: 500;
    color: var(--ink-2);
    min-width: 50px;
    text-align: center;
    font-variant-numeric: tabular-nums;
  }
  .sk-btn,
  .sk-ghost,
  .sk-ghost-icon,
  .pill-btn {
    border: 1px solid transparent;
    border-radius: var(--radius-btn);
    background: transparent;
    color: var(--ink-2);
    padding: 5px 9px;
    font: inherit;
    font-size: 0.78rem;
    cursor: pointer;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 5px;
    transition: background-color 0.12s ease, border-color 0.12s ease, color 0.12s ease;
  }
  .sk-btn {
    border-color: var(--line);
    background: var(--bg);
    color: var(--ink);
  }
  .sk-btn:hover:not(:disabled),
  .sk-ghost:hover:not(:disabled),
  .sk-ghost-icon:hover:not(:disabled) {
    background: var(--bg-raise);
    color: var(--ink);
  }
  .sk-ghost-icon {
    width: 28px;
    height: 28px;
    padding: 0;
  }
  .sk-btn.primary {
    background: color-mix(in oklch, var(--akari) 16%, var(--bg));
    border-color: color-mix(in oklch, var(--akari) 52%, transparent);
    color: var(--ink);
    font-weight: 500;
    padding: 5px 12px;
  }
  .sk-btn.primary:hover:not(:disabled) {
    background: color-mix(in oklch, var(--akari) 24%, var(--bg));
  }
  .sk-ghost.active,
  .sk-ghost-icon.active,
  .pill-btn.active {
    border-color: color-mix(in oklch, var(--akari) 50%, transparent);
    background: color-mix(in oklch, var(--akari) 14%, var(--bg));
    color: var(--ink);
  }
  .sk-btn:disabled,
  .sk-ghost:disabled,
  .sk-ghost-icon:disabled {
    opacity: 0.35;
    cursor: default;
  }
  .sk-btn:focus-visible,
  .sk-ghost:focus-visible,
  .sk-ghost-icon:focus-visible,
  .sk-menu button:focus-visible,
  .zoom-btn:focus-visible,
  .zoom-pct:focus-visible,
  .pill-btn:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 2px;
  }
  .caret {
    font-size: 0.65rem;
    color: var(--ink-3);
  }
  :global(.flip-x) {
    transform: rotate(180deg);
  }
  .sk-pop-wrap {
    position: relative;
  }
  .sk-menu {
    position: absolute;
    right: 0;
    top: calc(100% + 5px);
    z-index: 25;
    min-width: 204px;
    border: 1px solid var(--line);
    border-radius: var(--radius-lg);
    background: var(--bg-raise);
    padding: 4px;
    display: flex;
    flex-direction: column;
    gap: 2px;
    box-shadow: 0 10px 26px color-mix(in oklch, var(--shadow) 34%, transparent);
  }
  .sk-menu button {
    border: 0;
    background: transparent;
    color: var(--ink);
    text-align: left;
    padding: 7px 10px;
    border-radius: var(--radius-sm);
    font: inherit;
    font-size: 0.78rem;
    cursor: pointer;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
  }
  .sk-menu button[aria-checked='true']::before {
    content: '✓';
    color: var(--akari);
    font-weight: 600;
    margin-right: 4px;
  }
  .sk-menu button:hover:not(:disabled) {
    background: var(--bg);
  }
  .sk-menu button:disabled {
    opacity: 0.4;
    cursor: default;
  }
  .sk-menu kbd {
    font-family: ui-monospace, monospace;
    font-size: 0.68rem;
    color: var(--ink-3);
  }
  .sk-banners {
    display: flex;
    flex-direction: column;
    flex-shrink: 0;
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
  .sk-main {
    flex: 1 1 auto;
    min-width: 0;
    min-height: 0;
    display: flex;
    position: relative;
  }
  .sk-whisper {
    position: absolute;
    bottom: 10px;
    left: 50%;
    transform: translateX(-50%);
    max-width: calc(100% - 210px);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    pointer-events: none;
    background: color-mix(in oklch, var(--bg-rail) 94%, transparent);
    border: 1px solid var(--line);
    border-radius: var(--radius-pill);
    padding: 4px 12px;
    font-size: 0.74rem;
    color: var(--ink-2);
    z-index: 8;
  }
  .sk-whisper.is-empty {
    opacity: 0;
    visibility: hidden;
  }
  .sk-zoom-pill {
    position: absolute;
    right: 12px;
    bottom: 10px;
    z-index: 9;
    display: inline-flex;
    align-items: center;
    background: color-mix(in oklch, var(--bg-rail) 94%, transparent);
    border: 1px solid var(--line);
    border-radius: var(--radius-btn);
    padding: 2px;
    gap: 1px;
  }
  .zoom-btn,
  .zoom-pct {
    border: 0;
    border-radius: var(--radius-sm);
    background: transparent;
    color: var(--ink-2);
    height: 24px;
    font: inherit;
    font-size: 0.72rem;
    font-variant-numeric: tabular-nums;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
  }
  .zoom-btn {
    width: 24px;
    padding: 0;
  }
  .zoom-pct {
    min-width: 44px;
    padding: 0 6px;
  }
  .zoom-btn:hover,
  .zoom-pct:hover {
    background: var(--bg-raise);
    color: var(--ink);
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
    width: 340px;
    flex-shrink: 0;
    border-left: 1px solid var(--line);
    background: var(--bg-rail);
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
  }
  .dot {
    border-radius: 999px;
    background: currentColor;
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
  .phone-only {
    display: none;
  }
  @media (max-width: 719px) {
    .desktop-only,
    .desktop-label {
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
      gap: 2px;
      padding: 4px;
      border-top: 1px solid var(--line);
      background: var(--bg-rail);
      flex-shrink: 0;
    }
    .pill-btn {
      min-width: 44px;
      min-height: 44px;
      padding: 0 6px;
      border-radius: var(--radius-lg);
      border-color: var(--line);
      background: var(--bg);
      color: var(--ink);
    }
    .pill-swatch-btn {
      padding: 0;
    }
    .phone-swatch-dot {
      width: 22px;
      height: 22px;
      border-radius: 999px;
      border: 1.5px solid var(--ink-3);
      display: inline-block;
    }
    .pill-layer {
      min-width: 56px;
      padding: 0 8px;
      font-size: 0.74rem;
      font-weight: 500;
    }
  }
</style>
