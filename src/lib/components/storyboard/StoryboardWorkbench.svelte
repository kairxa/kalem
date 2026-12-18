<script lang="ts">
  import { onDestroy, onMount, tick, untrack, type Component } from 'svelte';
  import { editorView } from '../../editor/codemirror';
  import { setComicExtension } from '../../editor/setup';
  import { comicEditorExtension } from '../../editor/extensions/comic';
  import { onViewUpdate } from '../../editor/viewUpdates';
  import { t } from '../../i18n';
  import type { BinderNode } from '../../ipc';
  import type { ComicFormat } from '../../ipc/types/ComicFormat';
  import type { PageSide } from '../../ipc/types/PageSide';
  import { isMobileOs } from '../../platform';
  import { mobile } from '../../mobile/hooks.svelte';
  import { codex } from '../../stores/codex.svelte';
  import { editorSession } from '../../stores/editorSession.svelte';
  import { project } from '../../stores/project.svelte';
  import { registerStoryboardDraftFlush } from '../../stores/sketchFlush';
  import { ui } from '../../stores/ui.svelte';
  import { drawingExport } from '../../storyboard/drawingExport.svelte';
  import { layoutStoryboard, parseStoryboard, type SpreadLayout, type StoryboardDoc } from '../../storyboard/index';
  import { panelDrafts } from '../../storyboard/panelDrafts.svelte';
  import { insertPageFromScript, insertPanelFromScript } from '../../storyboard/scriptInsert';
  import { storyboardStore, type SketchTarget } from '../../storyboard/store.svelte';
  import { runGuardedStoryboardTransition } from '../../storyboard/transitions';
  import Icon from '../ui/Icon.svelte';
  import ChapterSheetDialog from './ChapterSheetDialog.svelte';
  import ComicPdfDialog from './ComicPdfDialog.svelte';
  import DrawingExportDialog from './DrawingExportDialog.svelte';
  import RefreshRoughsDialog from './RefreshRoughsDialog.svelte';
  import ScriptCompanion from './ScriptCompanion.svelte';
  import SketchShareSheet from './SketchShareSheet.svelte';
  import StoryboardBar from './StoryboardBar.svelte';
  import StoryboardBoard from './StoryboardBoard.svelte';
  import StoryboardRead from './StoryboardRead.svelte';

  type SketchSheetComponent = Component<{
    target: SketchTarget;
    parsed: StoryboardDoc;
    spreadLayout: SpreadLayout;
    onclose: () => void;
    onregisterback?: (fn: (() => void) | null) => void;
  }>;

  let { doc }: { doc: BinderNode } = $props();
  let SketchSheetComp = $state.raw<SketchSheetComponent | null>(null);
  let sketchBackHandler = $state.raw<(() => void) | null>(null);
  let boardDrawerClose = $state.raw<(() => void) | null>(null);
  let boardRevealInspector = $state.raw<((idx: number | null) => void) | null>(null);
  let companionExpanded = $state(false);
  let promptEl = $state<HTMLElement>();
  let promptOpener: HTMLElement | null = null;
  let caretTimer: ReturnType<typeof setTimeout> | null = null;
  const isCompactMobile = $derived(mobile.active && mobile.isCompact);
  const isPhoneLand = $derived(mobile.active && mobile.form === 'phone-land');
  const showQuickInsert = $derived(
    isCompactMobile &&
      storyboardStore.mode === 'script' &&
      !ui.focus &&
      !mobile.hasSelection &&
      !(isPhoneLand && mobile.kbOpen),
  );
  const scriptReadOnly = $derived(Boolean(editorSession.isPaused));

  function revealUnresolvedOnBoard(blockIndex: number | null): void {
    if (blockIndex !== null) storyboardStore.selectedBlock = blockIndex;
    if (storyboardStore.mode !== 'storyboard' && format !== 'webtoon') {
      storyboardStore.setMode('storyboard');
    }
    void tick().then(() => {
      boardRevealInspector?.(blockIndex);
    });
  }

  $effect(() => {
    if (storyboardStore.sketchPrompt) {
      if (!promptOpener) {
        promptOpener = document.activeElement instanceof HTMLElement ? document.activeElement : null;
      }
      void tick().then(() => {
        const first = promptEl?.querySelector<HTMLElement>('button:not([disabled])');
        (first ?? promptEl)?.focus({ preventScroll: true });
      });
    } else if (promptOpener) {
      const target = promptOpener;
      promptOpener = null;
      if (target.isConnected && !untrack(() => storyboardStore.sketchTarget)) {
        void tick().then(() => target.focus({ preventScroll: true }));
      }
    }
  });

  function onPromptKeydown(e: KeyboardEvent): void {
    if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      storyboardStore.sketchPrompt = null;
      return;
    }
    if (e.key !== 'Tab' || !promptEl) return;
    const focusables = Array.from(promptEl.querySelectorAll<HTMLElement>('button:not([disabled])')).filter(
      (el) => el.offsetParent !== null,
    );
    if (!focusables.length) return;
    const first = focusables[0];
    const last = focusables[focusables.length - 1];
    const cur = document.activeElement;
    if (e.shiftKey && (cur === first || cur === promptEl || !promptEl.contains(cur))) {
      e.preventDefault();
      last.focus();
    } else if (!e.shiftKey && (cur === last || cur === promptEl || !promptEl.contains(cur))) {
      e.preventDefault();
      first.focus();
    }
  }

  onMount(() => {
    setComicExtension(comicEditorExtension);
    void storyboardStore.ensureListening();
    const off = onViewUpdate((u) => {
      if (u.view !== editorView() || (!u.selectionSet && !u.docChanged)) return;
      if (storyboardStore.mode !== 'script') return;
      const head = u.state.selection.main.head;
      const rawPos = u.state.sliceDoc(0, head).length;
      const curId = doc.id;
      if (caretTimer) clearTimeout(caretTimer);
      caretTimer = setTimeout(() => {
        caretTimer = null;
        storyboardStore.syncBlockFromCaret(curId, rawPos);
      }, 120);
    });
    return () => {
      off();
      if (caretTimer) {
        clearTimeout(caretTimer);
        caretTimer = null;
      }
    };
  });

  onDestroy(() => {
    storyboardStore.clearDoc();
  });

  $effect(() => {
    void doc.id;
    return () => {
      drawingExport.reset();
    };
  });

  $effect(() => {
    const req = storyboardStore.pendingExport;
    const curId = doc.id;
    if (!req) return;
    const stillCurrent = () =>
      req.session === project.session &&
      req.docId === curId &&
      editorSession.activeId === curId &&
      editorSession.openSeq === req.openSeq &&
      ui.view === 'write';
    if (!stillCurrent()) {
      if (req.session !== project.session || editorSession.openSeq !== req.openSeq || editorSession.activeId !== req.docId) {
        storyboardStore.pendingExport = null;
      }
      return;
    }
    storyboardStore.pendingExport = null;
    void runGuardedStoryboardTransition(
      curId,
      async () => {
        if (!stillCurrent()) return;
        if (req.kind === 'pdf') {
          storyboardStore.pdfOpen = true;
        } else if (req.kind === 'sheet') {
          storyboardStore.sheetOpen = true;
        } else if (!isMobileOs()) {
          await editorSession.flush(curId, { force: true });
          if (!stillCurrent()) return;
          drawingExport.openDialog('chapter', null);
        }
      },
      { onRevealUnresolved: revealUnresolvedOnBoard },
    );
  });

  const defaults = $derived(project.info?.storyboard);
  const format = $derived<ComicFormat>(doc.comic?.format ?? defaults?.format ?? 'manga');
  const firstSide = $derived<PageSide>(
    doc.comic?.first_page_side ?? defaults?.first_page_side ?? (format === 'manga' ? 'left' : 'right'),
  );
  const firstFolio = $derived(doc.comic?.first_folio ?? 1);
  const pageTarget = $derived(doc.comic?.page_target ?? defaults?.page_target ?? 16);

  const codexNames = $derived(
    codex.entries
      .filter((e) => e.kind === 'character')
      .flatMap((e) => [e.title, ...e.aliases.filter((a) => !a.disabled).map((a) => a.text)]),
  );

  const body = $derived.by(() => {
    void editorSession.docRev;
    return editorSession.bodyOf(doc.id) ?? '';
  });

  const parsed = $derived(parseStoryboard(body, codexNames));
  const spreadLayout = $derived(layoutStoryboard(parsed, format, firstSide, firstFolio, pageTarget));
  const selectedBlock = $derived(
    parsed.blocks[storyboardStore.selectedBlock ?? 0] ?? parsed.blocks[0] ?? null,
  );
  const selectedRoughIsSketch = $derived(Boolean(selectedBlock?.rough && storyboardStore.isSketchPath(selectedBlock.rough.path)));
  const selectedFolio = $derived.by(() => {
    if (!selectedBlock) return '';
    for (const row of spreadLayout.rows) {
      for (const slot of row.slots) {
        if (slot.kind === 'block' && slot.block_index === selectedBlock.index) {
          return slot.folio_start === slot.folio_end
            ? t('storyboard.pageHeading', { folio: slot.folio_start })
            : t('storyboard.spreadHeading', { start: slot.folio_start, end: slot.folio_end });
        }
      }
    }
    return '';
  });
  const canInsertPanel = $derived(Boolean(!scriptReadOnly && selectedBlock && selectedBlock.kind !== 'blank'));
  const scriptSketchLabel = $derived.by(() => {
    if (!selectedFolio) return selectedRoughIsSketch ? t('storyboard.editSketch') : t('storyboard.sketch');
    return selectedRoughIsSketch
      ? t('storyboard.editSketchPageFolio', { folio: selectedFolio })
      : t('storyboard.sketchPageFolio', { folio: selectedFolio });
  });

  $effect(() => {
    storyboardStore.syncDoc(doc.id, doc.path, format, parsed, spreadLayout);
  });

  let wasFocused = ui.focus;
  $effect(() => {
    const focused = ui.focus;
    if (focused === wasFocused) return;
    wasFocused = focused;
    if (focused) storyboardStore.enterFocus(doc.id);
    else storyboardStore.exitFocus(doc.id);
  });

  $effect(() => {
    const exit = (targetId: string, opts?: { marginTab?: 'page' | 'notes' }) => {
      if (targetId !== doc.id) return null;
      if (ui.comicScriptIntent === doc.id) ui.comicScriptIntent = null;
      if (opts?.marginTab) ui.comicMarginTab = opts.marginTab;
      return storyboardStore.exitToScriptSilent() ? 'exited' : 'already-script';
    };
    ui.comicExitToScript = exit;
    return () => {
      if (ui.comicExitToScript === exit) ui.comicExitToScript = null;
    };
  });

  $effect(() => {
    if (storyboardStore.sketchTarget !== null && !SketchSheetComp) {
      void (async () => {
        const { default: SketchSheet } = await import('./SketchSheet.svelte');
        SketchSheetComp = SketchSheet;
      })();
    }
  });

  $effect(() => {
    const id = doc.id;
    return registerStoryboardDraftFlush(() => panelDrafts.flushDoc(id));
  });

  let lastMobileForm = $state(mobile.form);
  $effect(() => {
    const curForm = mobile.form;
    if (curForm === lastMobileForm) return;
    lastMobileForm = curForm;
    storyboardStore.layoutOpen = false;
    storyboardStore.menuClose?.();
  });

  $effect(() => {
    let close: (() => void) | null = null;
    if (drawingExport.dialogTarget !== null) {
      close = () => drawingExport.closeDialog();
    } else if (drawingExport.shareTarget !== null) {
      close = () => drawingExport.closeShare();
    } else if (storyboardStore.sketchTarget !== null) {
      close = sketchBackHandler ?? (() => { storyboardStore.closeSketch(); });
    } else if (storyboardStore.sketchPrompt !== null) {
      close = () => { storyboardStore.sketchPrompt = null; };
    } else if (storyboardStore.pdfOpen) {
      close = () => { storyboardStore.pdfOpen = false; };
    } else if (storyboardStore.sheetOpen) {
      close = () => { storyboardStore.sheetOpen = false; };
    } else if (storyboardStore.refreshOpen) {
      close = () => { storyboardStore.refreshOpen = false; };
    } else if (storyboardStore.menuClose !== null) {
      close = storyboardStore.menuClose;
    } else if (storyboardStore.layoutOpen) {
      close = () => { storyboardStore.layoutOpen = false; };
    } else if (boardDrawerClose !== null) {
      close = boardDrawerClose;
    }
    ui.comicDialogClose = close;
    return () => {
      if (close && ui.comicDialogClose === close) ui.comicDialogClose = null;
    };
  });

  $effect(() => {
    const exit = storyboardStore.mode === 'read'
      ? () => { storyboardStore.exitPreview(); }
      : null;
    ui.comicReadExit = exit;
    return () => {
      if (exit && ui.comicReadExit === exit) ui.comicReadExit = null;
    };
  });

  $effect(() => {
    const back =
      isCompactMobile && format !== 'webtoon' && storyboardStore.mode === 'script' && !ui.focus
        ? () => {
            storyboardStore.setMode('storyboard');
          }
        : null;
    ui.comicScriptBack = back;
    return () => {
      if (back && ui.comicScriptBack === back) ui.comicScriptBack = null;
    };
  });
</script>

{#if storyboardStore.mode !== 'read' && !ui.focus}
  <StoryboardBar
    docId={doc.id}
    {format}
    {firstSide}
    {firstFolio}
    {pageTarget}
    totalPages={spreadLayout.page_count}
    {selectedFolio}
    onSketch={selectedBlock && selectedBlock.kind !== 'blank'
      ? () =>
          storyboardStore.requestSketchForBlock(
            doc.id,
            doc.path,
            selectedBlock.index,
            format,
            selectedBlock.rough?.path ?? null,
          )
      : null}
    sketchIsEdit={selectedRoughIsSketch}
    onRevealUnresolved={revealUnresolvedOnBoard}
  />
{/if}

{#if storyboardStore.mode === 'script'}
  {#if !isCompactMobile && !ui.focus}
    <ScriptCompanion
      docId={doc.id}
      docPath={doc.path}
      {format}
      block={selectedBlock}
      folioLabel={selectedFolio}
      bind:expanded={companionExpanded}
    />
  {/if}
  {#if showQuickInsert}
    <div class="sb-quick-insert" role="toolbar" aria-label={t('storyboard.modeScript')} data-testid="script-quick-insert">
      <button
        type="button"
        class="qi-btn"
        disabled={scriptReadOnly}
        data-testid="script-insert-page"
        onclick={() => void insertPageFromScript(doc.id)}
      >{t('storyboard.insertPageShort')}</button>
      <button
        type="button"
        class="qi-btn"
        disabled={!canInsertPanel}
        data-testid="script-insert-panel"
        onclick={() => void insertPanelFromScript(doc.id)}
      >{t('storyboard.insertPanelShort')}</button>
      {#if selectedBlock && selectedBlock.kind !== 'blank'}
        <button
          type="button"
          class="qi-btn is-sketch"
          data-testid="script-bar-sketch"
          onclick={() =>
            void runGuardedStoryboardTransition(
              doc.id,
              () =>
                storyboardStore.requestSketchForBlock(
                  doc.id,
                  doc.path,
                  selectedBlock.index,
                  format,
                  selectedBlock.rough?.path ?? null,
                ),
              { onRevealUnresolved: revealUnresolvedOnBoard },
            )
          }
        >
          <Icon name="pen" size={13} />
          <span>{scriptSketchLabel}</span>
        </button>
      {/if}
    </div>
  {/if}
{:else}
  <div class="sb-surface" data-testid="storyboard-surface">
    <h1 class="visually-hidden">{doc.title}</h1>
    {#if storyboardStore.mode === 'storyboard'}
      {#key doc.id}
        <StoryboardBoard
          docId={doc.id}
          docPath={doc.path}
          {format}
          {body}
          {parsed}
          {spreadLayout}
          onregisterdrawerclose={(fn) => (boardDrawerClose = fn)}
          onregisterreveal={(fn) => (boardRevealInspector = fn)}
        />
      {/key}
    {:else}
      <StoryboardRead docId={doc.id} docPath={doc.path} {format} {parsed} {spreadLayout} />
    {/if}
  </div>
{/if}

{#if storyboardStore.refreshOpen}
  <RefreshRoughsDialog
    docId={doc.id}
    {parsed}
    onclose={() => (storyboardStore.refreshOpen = false)}
  />
{/if}

{#if storyboardStore.sheetOpen}
  <ChapterSheetDialog
    docId={doc.id}
    title={doc.title}
    {parsed}
    {spreadLayout}
    onclose={() => (storyboardStore.sheetOpen = false)}
  />
{/if}

{#if storyboardStore.pdfOpen}
  <ComicPdfDialog
    docId={doc.id}
    title={doc.title}
    onclose={() => (storyboardStore.pdfOpen = false)}
  />
{/if}

{#if storyboardStore.sketchPrompt}
  {@const prompt = storyboardStore.sketchPrompt}
  <div class="sk-prompt-back" role="presentation" onclick={(e) => e.target === e.currentTarget && (storyboardStore.sketchPrompt = null)}>
    <div
      class="sk-prompt"
      bind:this={promptEl}
      role="dialog"
      aria-modal="true"
      tabindex="-1"
      aria-label={t('storyboard.sketchUnderlayPromptTitle')}
      data-testid="sketch-underlay-prompt"
      onkeydown={onPromptKeydown}
    >
      <h3>{t('storyboard.sketchUnderlayPromptTitle')}</h3>
      <p>{t('storyboard.sketchUnderlayPromptBody')}</p>
      <div class="sk-prompt-actions">
        <button
          type="button"
          class="sk-pbtn primary"
          disabled={prompt.missing}
          data-testid="sketch-trace-underlay"
          onclick={() =>
            storyboardStore.openSketch({
              docId: prompt.docId,
              docPath: prompt.docPath,
              blockIndex: prompt.blockIndex,
              format: prompt.format,
              initialUnderlayRel: prompt.roughRel,
            })
          }
        >{t('storyboard.sketchTraceOverUnderlay')}</button>
        <button
          type="button"
          class="sk-pbtn"
          data-testid="sketch-start-blank"
          onclick={() =>
            storyboardStore.openSketch({
              docId: prompt.docId,
              docPath: prompt.docPath,
              blockIndex: prompt.blockIndex,
              format: prompt.format,
              replaceRoughWithBlank: true,
            })
          }
        >{t('storyboard.sketchStartBlank')}</button>
        <button
          type="button"
          class="sk-pbtn quiet"
          data-testid="sketch-prompt-cancel"
          onclick={() => (storyboardStore.sketchPrompt = null)}
        >{t('storyboard.cancelScan')}</button>
      </div>
    </div>
  </div>
{/if}

{#if storyboardStore.sketchTarget && SketchSheetComp}
  <SketchSheetComp
    target={storyboardStore.sketchTarget}
    {parsed}
    {spreadLayout}
    onclose={() => storyboardStore.closeSketch()}
    onregisterback={(fn) => (sketchBackHandler = fn)}
  />
{/if}

{#if drawingExport.dialogTarget}
  <DrawingExportDialog
    docId={doc.id}
    docPath={doc.path}
    title={doc.title}
    {format}
    {parsed}
    {spreadLayout}
    initialScope={drawingExport.dialogTarget.scope}
    initialBlockIndex={drawingExport.dialogTarget.blockIndex}
    onclose={() => drawingExport.closeDialog()}
  />
{/if}

{#if drawingExport.shareTarget}
  <SketchShareSheet
    target={drawingExport.shareTarget}
    {format}
    onclose={() => drawingExport.closeShare()}
  />
{/if}

<style>
  :global(.write[data-comic]) {
    display: flex;
    flex-direction: column;
  }
  :global(.write[data-comic] > .scroller) {
    position: relative;
    inset: auto;
    flex: 1 1 auto;
    min-height: 0;
  }
  .sb-quick-insert {
    order: 2;
    flex-shrink: 0;
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 6px 10px;
    border-top: 1px solid var(--line);
    background: var(--bg-raise);
    font-family: var(--sans);
  }
  .qi-btn {
    min-height: 44px;
    border: 1px solid var(--line);
    border-radius: var(--radius-btn);
    background: var(--bg);
    color: var(--ink);
    padding: 6px 12px;
    font: inherit;
    font-size: 0.8rem;
    font-weight: 500;
    cursor: pointer;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 5px;
    white-space: nowrap;
  }
  .qi-btn.is-sketch {
    margin-left: auto;
    border-color: color-mix(in oklch, var(--akari) 52%, var(--line));
    background: color-mix(in oklch, var(--akari) 10%, var(--bg));
  }
  .qi-btn:disabled {
    opacity: 0.42;
    cursor: default;
  }
  .qi-btn:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 2px;
  }
  .sb-surface {
    flex: 1 1 auto;
    min-height: 0;
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }
  .sk-prompt-back {
    position: fixed;
    inset: 0;
    z-index: 90;
    background: color-mix(in oklch, var(--shadow) 45%, transparent);
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 20px;
  }
  .sk-prompt {
    width: 100%;
    max-width: 420px;
    border: 1px solid var(--line);
    border-radius: var(--radius-lg);
    background: var(--bg-raise);
    color: var(--ink);
    padding: 16px 18px;
    display: flex;
    flex-direction: column;
    gap: 10px;
    font-family: var(--sans);
    font-size: 0.84rem;
  }
  .sk-prompt h3 {
    margin: 0;
    font-size: 0.98rem;
  }
  .sk-prompt p {
    margin: 0;
    color: var(--ink-2);
    line-height: 1.45;
  }
  .sk-prompt-actions {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin-top: 4px;
  }
  .sk-pbtn {
    border: 1px solid var(--line);
    border-radius: var(--radius-btn);
    background: var(--bg);
    color: var(--ink);
    padding: 7px 12px;
    cursor: pointer;
    font: inherit;
    transition: background-color 0.16s var(--ease), color 0.16s var(--ease);
  }
  @media (prefers-reduced-motion: reduce) {
    .sk-pbtn {
      transition: none;
    }
  }
  .sk-pbtn:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 1px;
  }
  .sk-pbtn.primary {
    background: transparent;
    border-color: color-mix(in oklch, var(--akari) 55%, transparent);
    color: var(--akari);
    font-weight: 500;
  }
  .sk-pbtn.primary:hover:not(:disabled),
  .sk-pbtn.primary:focus-visible {
    background: color-mix(in oklch, var(--akari) 12%, transparent);
    color: var(--ink);
  }
  .sk-pbtn.quiet {
    background: transparent;
    color: var(--ink-2);
  }
  .sk-pbtn:disabled {
    opacity: 0.45;
    cursor: default;
  }
</style>
