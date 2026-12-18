<script lang="ts">
  import { onMount } from 'svelte';
  import { redo, undo } from '@codemirror/commands';
  import { t } from '../../i18n';
  import type { ComicFormat } from '../../ipc/types/ComicFormat';
  import { isMobileOs } from '../../platform';
  import { editorSession } from '../../stores/editorSession.svelte';
  import { project } from '../../stores/project.svelte';
  import { ui } from '../../stores/ui.svelte';
  import {
    resolveBoardKeyAction,
    trailingOpenSide,
    visualRowSlots,
    type BoardKeyAction,
  } from '../../storyboard/boardNav';
  import type { PageBlock, SpreadLayout, StoryboardDoc } from '../../storyboard/index';
  import {
    blockMutationBlocked,
    buildAddBlockSpec,
    buildReorderBlockSpec,
    hasUnterminatedComment,
  } from '../../storyboard/mutations';
  import { panelDrafts } from '../../storyboard/panelDrafts.svelte';
  import { aspectRatioCss, remapReorderIndex, storyboardStore } from '../../storyboard/store.svelte';
  import Icon from '../ui/Icon.svelte';
  import SketchThumb from './SketchThumb.svelte';
  import StoryboardInspector from './StoryboardInspector.svelte';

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
    body?: string;
    parsed: StoryboardDoc;
    spreadLayout: SpreadLayout;
  } = $props();

  const android = isMobileOs();
  let boardEl = $state<HTMLDivElement>();
  let dragFrom = $state<number | null>(null);
  let dropTarget = $state<number | null>(null);
  let fileHoverBlock = $state<number | null>(null);
  let drawerOpen = $state(false);

  onMount(() => {
    boardEl?.focus({ preventScroll: true });
    if (!boardEl || typeof ResizeObserver === 'undefined') return;
    const wideAt = android ? 780 : 920;
    const ro = new ResizeObserver(() => {
      if (drawerOpen && boardEl && boardEl.clientWidth >= wideAt) {
        drawerOpen = false;
      }
    });
    ro.observe(boardEl);
    return () => ro.disconnect();
  });

  $effect(() => {
    const focusBoard = () => {
      if (editorSession.activeId !== docId || storyboardStore.mode !== 'storyboard' || !boardEl?.isConnected) {
        return false;
      }
      const idx = storyboardStore.selectedBlock ?? 0;
      const target = boardEl.querySelector<HTMLButtonElement>(`[data-testid="storyboard-card-${idx}"] .card-select`) ?? boardEl;
      target.focus({ preventScroll: true });
      const active = document.activeElement;
      return active === target || (!!active && boardEl.contains(active));
    };
    ui.comicFocusBoard = focusBoard;
    if (ui.pendingComicBoardFocus === docId && focusBoard()) {
      ui.pendingComicBoardFocus = null;
    }
    return () => {
      if (ui.comicFocusBoard === focusBoard) ui.comicFocusBoard = null;
    };
  });

  $effect(() => {
    if (ui.settingsOpen && drawerOpen) drawerOpen = false;
  });

  $effect(() => {
    if (!drawerOpen) return;
    const close = () => { drawerOpen = false; };
    storyboardStore.menuClose = close;
    return () => {
      if (storyboardStore.menuClose === close) storyboardStore.menuClose = null;
    };
  });

  const selectedBlock = $derived.by<PageBlock | null>(() => {
    const idx = storyboardStore.selectedBlock;
    if (idx === null || idx < 0 || idx >= parsed.blocks.length) {
      return parsed.blocks[0] ?? null;
    }
    return parsed.blocks[idx] ?? null;
  });

  const hasUnterminated = $derived(hasUnterminatedComment(parsed));
  const hasCriticCrossing = $derived(parsed.blocks.some((b) => b.critic_crosses_boundary));
  const trailing = $derived(trailingOpenSide(spreadLayout));
  const pageAspect = $derived(aspectRatioCss(format, false));
  const spreadAspect = $derived(aspectRatioCss(format, true));

  function folioLabelFor(blockIndex: number): string {
    for (const row of spreadLayout.rows) {
      for (const slot of row.slots) {
        if (slot.kind === 'block' && slot.block_index === blockIndex) {
          return slot.folio_start === slot.folio_end
            ? t('storyboard.pageHeading', { folio: slot.folio_start })
            : t('storyboard.spreadHeading', { start: slot.folio_start, end: slot.folio_end });
        }
      }
    }
    return '';
  }

  async function runEdit(
    fn: (state: import('@codemirror/state').EditorState) => import('@codemirror/state').TransactionSpec | null,
    targetIndices: number[] = [],
  ) {
    if (storyboardStore.attaching) return false;
    const blocked = blockMutationBlocked(parsed, targetIndices);
    if (blocked === 'conflict') {
      ui.toast(t('storyboard.conflictNotice'), 'warn');
      return false;
    }
    if (blocked === 'unterminated') {
      ui.toast(t('storyboard.unterminatedCommentNotice'), 'warn');
      return false;
    }
    if (blocked === 'critic') {
      ui.toast(t('storyboard.criticBoundaryNotice'), 'warn');
      return false;
    }
    await panelDrafts.flushDoc(docId);
    const expected = project.session;
    return editorSession.edit(docId, fn, () => project.session === expected);
  }

  async function addBlockAfter(kind: 'page' | 'blank', anchorIdx: number | null, before = false) {
    const insertAt = anchorIdx === null ? parsed.blocks.length : before ? anchorIdx : anchorIdx + 1;
    const targets = anchorIdx === null ? [] : [anchorIdx];
    if (await runEdit((state) => buildAddBlockSpec(state, kind, anchorIdx, before), targets)) {
      storyboardStore.remapHeldDrafts(docId, (i) => (i >= insertAt ? i + 1 : i));
      storyboardStore.selectedBlock = insertAt;
    }
  }

  async function appendBlockAtEnd(kind: 'page' | 'blank') {
    const lastIdx = parsed.blocks.length ? parsed.blocks.length - 1 : null;
    await addBlockAfter(kind, lastIdx, false);
  }

  async function reorderBlock(from: number, to: number) {
    if (from === to || to < 0 || to >= parsed.blocks.length) return;
    if (await runEdit((state) => buildReorderBlockSpec(state, from, to), [from, to])) {
      storyboardStore.remapHeldDrafts(docId, (i) => remapReorderIndex(i, from, to));
      storyboardStore.selectedBlock = to;
    }
  }

  async function fixInsertBlankBefore(blockIndex: number) {
    if (await runEdit((state) => buildAddBlockSpec(state, 'blank', blockIndex, true), [blockIndex])) {
      storyboardStore.remapHeldDrafts(docId, (i) => (i >= blockIndex ? i + 1 : i));
      storyboardStore.selectedBlock = blockIndex + 1;
    }
  }

  async function fixMovePrevAfter(blockIndex: number) {
    if (blockIndex <= 0) return;
    if (await runEdit((state) => buildReorderBlockSpec(state, blockIndex - 1, blockIndex), [blockIndex - 1, blockIndex])) {
      storyboardStore.remapHeldDrafts(docId, (i) => remapReorderIndex(i, blockIndex - 1, blockIndex));
      storyboardStore.selectedBlock = blockIndex - 1;
    }
  }

  async function openSketchFor(blk: PageBlock) {
    if (blk.kind === 'blank') return;
    await panelDrafts.flushDoc(docId);
    storyboardStore.requestSketchForBlock(docId, docPath, blk.index, format, blk.rough?.path ?? null);
  }

  function handleUndoKey(e: KeyboardEvent): boolean {
    if (!e.metaKey && !e.ctrlKey) return false;
    const key = e.key.toLowerCase();
    if (key !== 'z' && key !== 'y') return false;
    const view = editorSession.view;
    if (!view) return true;
    e.preventDefault();
    if (key === 'y' || e.shiftKey) redo(view);
    else undo(view);
    return true;
  }

  function applyBoardAction(action: NonNullable<BoardKeyAction>, cur: PageBlock | null) {
    if (action.kind === 'reorder' && cur) void reorderBlock(cur.index, cur.index + action.delta);
    else if (action.kind === 'select') {
      storyboardStore.selectedBlock = action.next;
      const btn = boardEl?.querySelector<HTMLButtonElement>(
        `[data-testid="storyboard-card-${action.next}"] .card-select`,
      );
      btn?.focus();
    } else if (action.kind === 'add_page') void addBlockAfter('page', cur?.index ?? null, false);
    else if (action.kind === 'add_blank') void addBlockAfter('blank', cur?.index ?? null, action.before);
    else if (action.kind === 'preview') storyboardStore.enterPreview();
    else if (action.kind === 'sketch' && cur) void openSketchFor(cur);
  }

  function onBoardKeydown(e: KeyboardEvent) {
    const tag = (e.target as HTMLElement | null)?.tagName;
    if (tag === 'INPUT' || tag === 'TEXTAREA' || tag === 'SELECT') return;
    if (handleUndoKey(e)) return;
    const cur = selectedBlock;
    const action = resolveBoardKeyAction(
      e,
      spreadLayout,
      cur?.index ?? null,
      cur?.kind === 'blank',
      parsed.blocks.length,
    );
    if (!action) return;
    e.preventDefault();
    applyBoardAction(action, cur);
  }

  function onCardDragOver(e: DragEvent, blockIndex: number) {
    if (e.dataTransfer?.types.includes('Files')) {
      if (android) return;
      e.preventDefault();
      fileHoverBlock = blockIndex;
      return;
    }
    if (dragFrom !== null && dragFrom !== blockIndex) {
      e.preventDefault();
      dropTarget = blockIndex;
    }
  }

  function onCardDrop(e: DragEvent, blockIndex: number) {
    e.preventDefault();
    fileHoverBlock = null;
    dropTarget = null;
    if (e.dataTransfer?.files?.length) {
      if (android) return;
      if (parsed.blocks[blockIndex]?.kind === 'blank') {
        ui.toast(t('storyboard.blankDropRefused'), 'info');
        return;
      }
      void storyboardStore.attachRoughFiles(docId, blockIndex, e.dataTransfer.files);
      return;
    }
    if (dragFrom !== null && dragFrom !== blockIndex) {
      const from = dragFrom;
      dragFrom = null;
      void reorderBlock(from, blockIndex);
    }
  }
</script>

<!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
<div
  class="sb-board-wrap"
  tabindex="0"
  role="region"
  aria-label={t('storyboard.modePages')}
  data-testid="storyboard-board"
  bind:this={boardEl}
  onkeydown={onBoardKeydown}
>
  <div class="sb-main">
    <div class="narrow-bar">
      <button
        type="button"
        class="narrow-btn"
        aria-expanded={drawerOpen}
        data-testid="storyboard-drawer-toggle"
        onclick={() => {
          const next = !drawerOpen;
          if (next) storyboardStore.layoutOpen = false;
          drawerOpen = next;
        }}
      >
        <Icon name="aside" size={14} />
        <span>
          {#if selectedBlock && selectedBlock.kind !== 'blank'}
            {folioLabelFor(selectedBlock.index)} · {t('storyboard.panelsCount', { count: selectedBlock.panels.length })}
          {:else}
            {t('storyboard.selected')}
          {/if}
        </span>
      </button>
    </div>

    {#if parsed.has_conflict_markers}
      <div class="notice warn" data-testid="storyboard-conflict-notice">
        <span>{t('storyboard.conflictNotice')}</span>
        <button type="button" class="notice-btn" onclick={() => storyboardStore.setMode('script')}>
          {t('storyboard.openInScript')}
        </button>
      </div>
    {:else if hasUnterminated}
      <div class="notice warn" data-testid="storyboard-unterminated-notice">
        <span>{t('storyboard.unterminatedCommentNotice')}</span>
        <button type="button" class="notice-btn" onclick={() => storyboardStore.setMode('script')}>
          {t('storyboard.openInScript')}
        </button>
      </div>
    {:else if spreadLayout.script_only}
      <div class="notice" data-testid="storyboard-webtoon-notice">
        <span>{t('storyboard.webtoonNotice')}</span>
        <button type="button" class="notice-btn" onclick={() => storyboardStore.setMode('script')}>
          {t('storyboard.openInScript')}
        </button>
      </div>
    {:else if parsed.blocks.length === 0}
      <div class="empty-book" data-testid="storyboard-empty-guide">
        <p>{t(android ? 'storyboard.emptyGuideAndroid' : 'storyboard.emptyGuide')}</p>
        <div class="empty-actions">
          <button
            type="button"
            class="empty-btn primary"
            data-testid="storyboard-add-first-page"
            onclick={() => void appendBlockAtEnd('page')}
          >{t('storyboard.addFirstPage')}</button>
          <button
            type="button"
            class="empty-btn"
            onclick={() => storyboardStore.setMode('script')}
          >{t('storyboard.writeInScript')}</button>
        </div>
      </div>
    {:else}
      {#if hasCriticCrossing}
        <div class="notice warn" data-testid="storyboard-critic-notice">
          <span>{t('storyboard.criticBoundaryNotice')}</span>
          <button type="button" class="notice-btn" onclick={() => storyboardStore.setMode('script')}>
            {t('storyboard.openInScript')}
          </button>
        </div>
      {/if}

      <div class="book-stack">
        {#each spreadLayout.rows as row, rowIdx (rowIdx)}
          {@const isLastRow = rowIdx === spreadLayout.rows.length - 1}
          <div
            class="spread-row"
            class:is-pair={row.kind === 'pair'}
            class:is-span={row.kind === 'span'}
            class:is-diag={row.kind === 'diag'}
            data-testid={`spread-row-${rowIdx}`}
          >
            {#if row.kind === 'pair'}
              <span class="book-spine" aria-hidden="true"></span>
            {/if}

            {#each visualRowSlots(row, spreadLayout.lead_side) as slot, sIdx (sIdx)}
              {@const colClass = row.kind === 'pair' ? (slot.side === 'left' ? 'col-left' : 'col-right') : 'col-span'}
              {#if slot.kind === 'ghost'}
                <div
                  class={`b5-card ghost ${colClass}`}
                  class:is-straddle={slot.ghost === 'straddle_end'}
                  style:aspect-ratio={pageAspect}
                  data-testid={slot.ghost === 'straddle_end' ? 'storyboard-straddle-ghost' : 'storyboard-prev-ghost'}
                >
                  <span>{slot.ghost === 'straddle_end' ? t('storyboard.straddleGhost') : t('storyboard.prevGhost')}</span>
                </div>
              {:else}
                {@const blk = parsed.blocks[slot.block_index]}
                {#if blk}
                  {@const isSketch = Boolean(blk.rough && storyboardStore.isSketchPath(blk.rough.path))}
                  {@const src = blk.rough ? storyboardStore.roughImageSrc(docPath, blk.rough.path) : null}
                  {@const hasFile = Boolean(blk.rough && storyboardStore.hasRough(docPath, blk.rough.path))}
                  {@const missing = Boolean(blk.rough && !hasFile)}
                  {@const heading = slot.folio_start === slot.folio_end
                    ? t('storyboard.pageHeading', { folio: slot.folio_start })
                    : t('storyboard.spreadHeading', { start: slot.folio_start, end: slot.folio_end })}
                  <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
                  <article
                    class={`b5-card ${colClass}`}
                    class:is-selected={selectedBlock?.index === blk.index}
                    class:is-blank={blk.kind === 'blank'}
                    class:is-spread={blk.kind === 'spread'}
                    class:is-diag-card={row.kind === 'diag'}
                    class:is-drop={dropTarget === blk.index || fileHoverBlock === blk.index}
                    draggable={!android}
                    data-storyboard-drop
                    data-testid={`storyboard-card-${blk.index}`}
                    ondragstart={() => (dragFrom = blk.index)}
                    ondragend={() => { dragFrom = null; dropTarget = null; }}
                    ondragover={(e) => onCardDragOver(e, blk.index)}
                    ondragleave={() => { if (dropTarget === blk.index) dropTarget = null; if (fileHoverBlock === blk.index) fileHoverBlock = null; }}
                    ondrop={(e) => onCardDrop(e, blk.index)}
                  >
                    <button
                      type="button"
                      class="card-select"
                      onclick={() => {
                        void panelDrafts.flushDoc(docId);
                        storyboardStore.selectedBlock = blk.index;
                      }}
                      ondblclick={() => void openSketchFor(blk)}
                    >
                      <div class="b5-head">
                        <span class="folio">{heading}</span>
                        {#if blk.kind === 'blank'}
                          <span class="card-lbl">{t('storyboard.blankPage')}</span>
                        {:else if blk.label}
                          <span class="card-lbl">{blk.label}</span>
                        {/if}
                        <span class="head-meta">
                          {#if slot.reveal === 'pass'}
                            <span class="reveal-dot pass" role="img" data-testid="reveal-badge-pass" title={t('storyboard.revealPass')} aria-label={t('storyboard.revealPass')}></span>
                          {:else if slot.reveal === 'warn'}
                            <span class="reveal-dot warn" role="img" data-testid="reveal-badge-warn" title={t('storyboard.revealWarn')} aria-label={t('storyboard.revealWarn')}></span>
                          {/if}
                          {#if blk.kind !== 'blank'}
                            <span class="panel-cnt">{t('storyboard.panelsCompact', { count: blk.panels.length })}</span>
                          {/if}
                        </span>
                      </div>

                      <div
                        class="b5-stage"
                        class:has-art={Boolean((isSketch && hasFile) || src)}
                        style:aspect-ratio={blk.kind === 'spread' ? spreadAspect : pageAspect}
                      >
                        {#if blk.kind === 'spread'}
                          <span class="spread-fold" aria-hidden="true"></span>
                        {/if}
                        {#if blk.kind === 'blank'}
                          <div class="blank-body">{t('storyboard.blankPage')}</div>
                        {:else if isSketch && hasFile && blk.rough}
                          <SketchThumb
                            {docPath}
                            rawPath={blk.rough.path}
                            alt={heading}
                            aspect={blk.kind === 'spread' ? spreadAspect : pageAspect}
                            fill
                            showBadge={false}
                            testid={`card-sketch-thumb-${blk.index}`}
                          />
                        {:else if src}
                          <img class="thumb" src={src} alt={heading} loading="lazy" />
                        {:else}
                          <div class="wari-body">
                            {#if missing}
                              <div class="missing-badge" data-testid={`card-missing-rough-${blk.index}`}>
                                {t('storyboard.missingRough')}
                              </div>
                            {/if}
                            {#each blk.panels.slice(0, 4) as panel, pIdx (pIdx)}
                              {@const first = panel.lines[0]}
                              <div class="wari-panel">
                                <span class="wari-num">{t('storyboard.panelShort', { n: panel.index + 1 })}</span>
                                <span class="wari-line">
                                  {#if first?.speaker}<strong>{first.speaker}:</strong> {/if}{first?.text ?? ''}
                                </span>
                              </div>
                            {/each}
                          </div>
                        {/if}
                      </div>
                    </button>
                  </article>
                {/if}
              {/if}
            {/each}

            {#if isLastRow && trailing.inLastRow}
              <div
                class={`b5-card add-slot ${trailing.side === 'left' ? 'col-left' : 'col-right'}`}
                style:aspect-ratio={pageAspect}
              >
                <button
                  type="button"
                  class="add-main"
                  data-testid="storyboard-add-page-ghost"
                  onclick={() => void appendBlockAtEnd('page')}
                ><span>{t('storyboard.addPageGhost')}</span></button>
                <button
                  type="button"
                  class="add-blank-sub"
                  data-testid="storyboard-add-blank-ghost"
                  onclick={() => void appendBlockAtEnd('blank')}
                >{t('storyboard.addBlank')}</button>
              </div>
            {/if}

            {#if row.kind === 'diag'}
              {@const diagSlot = row.slots[0]}
              {#if diagSlot?.kind === 'block'}
                <div class="diag-banner col-span" data-testid="storyboard-straddle-banner">
                  <span>{t('storyboard.straddleWarn')}</span>
                  <div class="diag-actions">
                    <button
                      type="button"
                      class="mini-btn primary"
                      data-testid="straddle-fix-blank"
                      onclick={() => void fixInsertBlankBefore(diagSlot.block_index)}
                    >{t('storyboard.fixInsertBlank')}</button>
                    {#if diagSlot.block_index > 0}
                      <button
                        type="button"
                        class="mini-btn"
                        data-testid="straddle-fix-move"
                        onclick={() => void fixMovePrevAfter(diagSlot.block_index)}
                      >{t('storyboard.fixMovePrevAfter')}</button>
                    {/if}
                  </div>
                </div>
              {/if}
            {/if}
          </div>
        {/each}

        {#if !trailing.inLastRow}
          <div class="spread-row is-pair is-trailing">
            <span class="book-spine" aria-hidden="true"></span>
            <div
              class={`b5-card add-slot ${trailing.side === 'left' ? 'col-left' : 'col-right'}`}
              style:aspect-ratio={pageAspect}
            >
              <button
                type="button"
                class="add-main"
                data-testid="storyboard-add-page-ghost"
                onclick={() => void appendBlockAtEnd('page')}
              ><span>{t('storyboard.addPageGhost')}</span></button>
              <button
                type="button"
                class="add-blank-sub"
                data-testid="storyboard-add-blank-ghost"
                onclick={() => void appendBlockAtEnd('blank')}
              >{t('storyboard.addBlank')}</button>
            </div>
          </div>
        {/if}
      </div>
    {/if}
  </div>

  {#if drawerOpen}
    <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
    <div class="insp-backdrop" data-testid="storyboard-drawer-backdrop" onclick={() => (drawerOpen = false)}></div>
  {/if}

  <div class="insp-slot" class:is-open={drawerOpen}>
    <StoryboardInspector
      {docId}
      {docPath}
      {format}
      {parsed}
      {spreadLayout}
      block={selectedBlock}
      folioLabel={selectedBlock ? folioLabelFor(selectedBlock.index) : ''}
      onselect={(idx) => (storyboardStore.selectedBlock = idx)}
      onfixblank={(idx) => void fixInsertBlankBefore(idx)}
      onfixmove={(idx) => void fixMovePrevAfter(idx)}
      onclose={() => (drawerOpen = false)}
    />
  </div>
</div>

<style>
  .sb-board-wrap {
    container-type: inline-size;
    container-name: sb-wrap;
    display: flex;
    flex: 1 1 auto;
    min-height: 0;
    position: relative;
    overflow: hidden;
    outline: none;
    background: var(--bg);
    color: var(--ink);
    font-family: var(--sans);
  }
  .sb-main {
    container-type: inline-size;
    flex: 1 1 auto;
    min-width: 0;
    overflow-y: auto;
    padding: 20px 20px 48px;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 16px;
    --sb-spine-w: 16px;
    --sb-card-w: clamp(160px, calc((100cqw - var(--sb-spine-w) - 40px) / 2), 390px);
  }
  .narrow-bar {
    display: none;
    width: 100%;
    justify-content: flex-end;
  }
  .narrow-btn {
    border: 1px solid var(--line);
    border-radius: var(--radius-btn);
    background: var(--bg-raise);
    color: var(--ink);
    padding: 4px 9px;
    font: inherit;
    font-size: 0.76rem;
    cursor: pointer;
    display: inline-flex;
    align-items: center;
    gap: 5px;
  }
  .notice {
    width: 100%;
    max-width: calc(var(--sb-card-w) * 2 + var(--sb-spine-w));
    padding: 12px 14px;
    border: 1px solid var(--line);
    border-radius: 6px;
    background: var(--bg-raise);
    color: var(--ink-2);
    font-size: 0.84rem;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    flex-wrap: wrap;
  }
  .notice.warn {
    border-color: var(--shu);
    color: var(--shu);
  }
  .notice-btn,
  .empty-btn {
    border: 1px solid var(--line);
    border-radius: var(--radius-btn);
    background: var(--bg);
    color: var(--ink);
    padding: 5px 11px;
    font: inherit;
    font-size: 0.78rem;
    cursor: pointer;
  }
  .empty-btn.primary,
  .mini-btn.primary {
    background: color-mix(in oklch, var(--akari) 16%, var(--bg));
    border-color: color-mix(in oklch, var(--akari) 52%, transparent);
    color: var(--ink);
    font-weight: 500;
  }
  .empty-book {
    margin: 48px auto 0;
    max-width: 440px;
    text-align: center;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 14px;
    color: var(--ink-2);
    font-size: 0.86rem;
    line-height: 1.5;
  }
  .empty-book p {
    margin: 0;
  }
  .empty-actions {
    display: flex;
    gap: 8px;
    flex-wrap: wrap;
    justify-content: center;
  }
  .book-stack {
    display: flex;
    flex-direction: column;
    gap: 20px;
  }
  .spread-row {
    display: grid;
    grid-template-columns: var(--sb-card-w) var(--sb-spine-w) var(--sb-card-w);
    align-items: stretch;
    row-gap: 8px;
  }
  .book-spine {
    grid-column: 2;
    grid-row: 1;
    position: relative;
  }
  .book-spine::after {
    content: '';
    position: absolute;
    left: 50%;
    top: 4px;
    bottom: 4px;
    width: 1px;
    background: var(--line);
    transform: translateX(-50%);
  }
  .col-left {
    grid-column: 1;
    grid-row: 1;
  }
  .col-right {
    grid-column: 3;
    grid-row: 1;
  }
  .col-span {
    grid-column: 1 / -1;
  }
  .b5-card {
    position: relative;
    border: 1px solid var(--line);
    border-radius: var(--radius-card);
    background: var(--bg-raise);
    display: flex;
    flex-direction: column;
    overflow: hidden;
    transition: border-color 0.12s ease;
  }
  .b5-card.is-selected {
    border-color: color-mix(in oklch, var(--akari) 55%, transparent);
  }
  .b5-card.is-diag-card {
    border-style: dashed;
    border-color: var(--shu);
  }
  .b5-card.is-blank {
    background: var(--bg-drawer);
  }
  .b5-card.is-drop {
    border-style: dashed;
    border-color: var(--akari);
  }
  .b5-card.ghost {
    border-style: dashed;
    background: transparent;
    align-items: center;
    justify-content: center;
    color: var(--ink-3);
    font-size: 0.78rem;
    padding: 12px;
    text-align: center;
  }
  .b5-card.ghost.is-straddle {
    border-color: color-mix(in oklch, var(--shu) 45%, var(--line));
    color: var(--shu);
  }
  .card-select {
    flex: 1 1 auto;
    border: 0;
    background: transparent;
    color: inherit;
    text-align: left;
    padding: 0;
    display: flex;
    flex-direction: column;
    cursor: pointer;
    font: inherit;
    min-width: 0;
  }
  .b5-head {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 6px 9px;
    background: var(--bg-raise);
    color: var(--ink-2);
    border-bottom: 1px solid var(--line);
    font-size: 0.74rem;
    min-height: 28px;
    box-sizing: border-box;
  }
  .b5-card.is-blank .b5-head {
    background: var(--bg-drawer);
  }
  .folio {
    font-weight: 600;
    color: var(--ink);
    flex-shrink: 0;
    font-variant-numeric: tabular-nums;
  }
  .card-lbl {
    color: var(--ink-2);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .head-meta {
    margin-left: auto;
    display: inline-flex;
    align-items: center;
    gap: 6px;
    flex-shrink: 0;
  }
  .panel-cnt {
    font-size: 0.7rem;
    color: var(--ink-3);
    font-variant-numeric: tabular-nums;
  }
  .reveal-dot {
    width: 6px;
    height: 6px;
    border-radius: 999px;
    display: inline-block;
    flex-shrink: 0;
  }
  .reveal-dot.pass {
    background: var(--koke);
  }
  .reveal-dot.warn {
    background: var(--shu);
  }
  .b5-stage {
    position: relative;
    width: 100%;
    flex: 1 1 auto;
    display: flex;
    align-items: stretch;
    justify-content: center;
    background: var(--bg);
    overflow: hidden;
  }
  .b5-card.is-blank .b5-stage {
    background: var(--bg-drawer);
  }
  .b5-stage.has-art {
    border-top: 0;
    background: var(--bg-drawer);
  }
  .spread-fold {
    position: absolute;
    top: 0;
    bottom: 0;
    left: 50%;
    width: 1px;
    background: color-mix(in oklch, var(--ink-3) 32%, transparent);
    pointer-events: none;
    z-index: 2;
  }
  .thumb {
    width: 100%;
    height: 100%;
    object-fit: contain;
    display: block;
  }
  .blank-body {
    flex: 1;
    display: flex;
    align-items: center;
    justify-content: center;
    color: var(--ink-3);
    font-size: 0.78rem;
  }
  .wari-body {
    flex: 1;
    padding: 10px;
    display: flex;
    flex-direction: column;
    gap: 6px;
    overflow: hidden;
  }
  .missing-badge {
    font-size: 0.7rem;
    padding: 2px 6px;
    border-radius: 3px;
    border: 1px solid var(--shu);
    color: var(--shu);
    align-self: flex-start;
  }
  .wari-panel {
    display: flex;
    gap: 6px;
    align-items: baseline;
    font-family: var(--serif);
    font-size: 0.78rem;
    line-height: 1.4;
    color: var(--ink);
    padding: 4px 6px;
    border-radius: 3px;
    background: var(--bg-raise);
    border: 1px solid var(--line);
  }
  .wari-num {
    color: var(--ink-3);
    font-family: ui-monospace, monospace;
    font-size: 0.68rem;
    flex-shrink: 0;
  }
  .wari-line {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--ink-2);
  }
  .wari-line strong {
    color: var(--ink);
    font-weight: 600;
  }
  .add-slot {
    border-style: dashed;
    background: transparent;
    align-items: stretch;
    justify-content: center;
  }
  .add-main {
    flex: 1;
    border: 0;
    background: transparent;
    color: var(--ink-2);
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 6px;
    font: inherit;
    font-size: 0.8rem;
    cursor: pointer;
    padding: 12px;
  }
  .add-main:hover {
    color: var(--ink);
  }
  .add-blank-sub {
    border: 0;
    border-top: 1px dashed var(--line);
    background: transparent;
    color: var(--ink-3);
    padding: 7px 10px;
    font: inherit;
    font-size: 0.72rem;
    cursor: pointer;
  }
  .add-blank-sub:hover {
    color: var(--ink);
    background: var(--bg-raise);
  }
  .diag-banner {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    flex-wrap: wrap;
    padding: 8px 12px;
    border: 1px solid var(--shu);
    border-radius: 4px;
    background: var(--bg-raise);
    color: var(--shu);
    font-size: 0.78rem;
  }
  .diag-actions {
    display: flex;
    gap: 6px;
    flex-wrap: wrap;
  }
  .mini-btn {
    border: 1px solid var(--line);
    border-radius: var(--radius-btn);
    background: var(--bg);
    color: var(--ink);
    padding: 3px 8px;
    cursor: pointer;
    font: inherit;
    font-size: 0.74rem;
  }
  .insp-slot {
    width: clamp(420px, 34%, 520px);
    flex-shrink: 0;
    display: flex;
  }
  .card-select:focus-visible,
  .add-main:focus-visible,
  .add-blank-sub:focus-visible,
  .mini-btn:focus-visible,
  .notice-btn:focus-visible,
  .empty-btn:focus-visible,
  .narrow-btn:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 2px;
  }
  .insp-backdrop {
    display: none;
  }
  @container sb-wrap (max-width: 1279px) {
    .insp-slot {
      width: clamp(330px, 38%, 420px);
    }
  }
  @container sb-wrap (max-width: 911px) {
    .narrow-bar {
      display: flex;
    }
    .insp-backdrop {
      display: block;
      position: absolute;
      inset: 0;
      z-index: 19;
      background: color-mix(in oklch, var(--shadow) 32%, transparent);
    }
    .insp-slot {
      display: none;
      width: min(380px, 92cqw);
      position: absolute;
      top: 0;
      right: 0;
      bottom: 0;
      z-index: 20;
      box-shadow: -8px 0 24px color-mix(in oklch, var(--shadow) 34%, transparent);
    }
    .insp-slot.is-open {
      display: flex;
    }
  }
</style>
