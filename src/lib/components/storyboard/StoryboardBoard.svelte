<script lang="ts">
  import { redo, undo } from '@codemirror/commands';
  import { isEnabled } from '../../flags';
  import { t } from '../../i18n';
  import { open } from '../../ipc/dialog';
  import type { ComicFormat } from '../../ipc/types/ComicFormat';
  import { editorSession } from '../../stores/editorSession.svelte';
  import { project } from '../../stores/project.svelte';
  import { ui } from '../../stores/ui.svelte';
  import type { PageBlock, SpreadLayout, SpreadRow, SpreadSlot, StoryboardDoc } from '../../storyboard/index';
  import {
    blockMutationBlocked,
    buildAddBlockSpec,
    buildReorderBlockSpec,
    hasUnterminatedComment,
  } from '../../storyboard/mutations';
  import { remapReorderIndex, storyboardStore } from '../../storyboard/store.svelte';
  import SketchThumb from './SketchThumb.svelte';
  import StoryboardInspector from './StoryboardInspector.svelte';

  let {
    docId,
    docPath,
    format,
    body,
    parsed,
    spreadLayout,
  }: {
    docId: string;
    docPath: string;
    format: ComicFormat;
    body: string;
    parsed: StoryboardDoc;
    spreadLayout: SpreadLayout;
  } = $props();

  const sketchEnabled = isEnabled('storyboardCanvas');

  let dragFrom = $state<number | null>(null);
  let dropTarget = $state<number | null>(null);
  let fileHoverBlock = $state<number | null>(null);

  const selectedBlock = $derived.by<PageBlock | null>(() => {
    const idx = storyboardStore.selectedBlock;
    if (idx === null || idx < 0 || idx >= parsed.blocks.length) {
      return parsed.blocks[0] ?? null;
    }
    return parsed.blocks[idx] ?? null;
  });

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

  const hasUnterminated = $derived(hasUnterminatedComment(parsed));
  const hasCriticCrossing = $derived(parsed.blocks.some((b) => b.critic_crosses_boundary));

  function runEdit(
    fn: (state: import('@codemirror/state').EditorState) => import('@codemirror/state').TransactionSpec | null,
    targetIndices: number[] = [],
  ) {
    if (storyboardStore.attaching) return Promise.resolve(false);
    const blocked = blockMutationBlocked(parsed, targetIndices);
    if (blocked === 'conflict') {
      ui.toast(t('storyboard.conflictNotice'), 'warn');
      return Promise.resolve(false);
    }
    if (blocked === 'unterminated') {
      ui.toast(t('storyboard.unterminatedCommentNotice'), 'warn');
      return Promise.resolve(false);
    }
    if (blocked === 'critic') {
      ui.toast(t('storyboard.criticBoundaryNotice'), 'warn');
      return Promise.resolve(false);
    }
    const expected = project.session;
    return editorSession.edit(docId, fn, () => project.session === expected);
  }

  async function addPage() {
    const idx = selectedBlock?.index ?? null;
    const insertAt = idx === null ? parsed.blocks.length : idx + 1;
    if (await runEdit((state) => buildAddBlockSpec(state, 'page', idx, false), idx === null ? [] : [idx])) {
      storyboardStore.remapHeldDrafts(docId, (i) => (i >= insertAt ? i + 1 : i));
      storyboardStore.selectedBlock = insertAt;
    }
  }

  async function addBlank(before = false) {
    const idx = selectedBlock?.index ?? null;
    const insertAt = idx === null ? parsed.blocks.length : before ? idx : idx + 1;
    if (await runEdit((state) => buildAddBlockSpec(state, 'blank', idx, before), idx === null ? [] : [idx])) {
      storyboardStore.remapHeldDrafts(docId, (i) => (i >= insertAt ? i + 1 : i));
      storyboardStore.selectedBlock = insertAt;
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

  async function pickRoughFor(blockIndex: number) {
    const picked = await open({
      multiple: false,
      filters: [{ name: 'Images', extensions: ['png', 'jpg', 'jpeg', 'webp', 'gif', 'bmp', 'tif', 'tiff'] }],
    });
    if (typeof picked === 'string' && picked) {
      await storyboardStore.attachRoughFromPath(docId, blockIndex, picked);
    }
  }

  function visualSlots(row: SpreadRow): SpreadSlot[] {
    if (row.kind !== 'pair' || row.slots.length !== 2) return row.slots;
    return spreadLayout.lead_side === 'right' ? [row.slots[1], row.slots[0]] : row.slots;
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

  function onBoardKeydown(e: KeyboardEvent) {
    const tag = (e.target as HTMLElement | null)?.tagName;
    if (tag === 'INPUT' || tag === 'TEXTAREA' || tag === 'SELECT') return;
    if (handleUndoKey(e)) return;
    if (e.metaKey || e.ctrlKey || e.altKey) return;
    const key = e.key.toLowerCase();
    if (key === 'p') {
      e.preventDefault();
      void addPage();
    } else if (key === 'b') {
      e.preventDefault();
      void addBlank(e.shiftKey);
    }
  }

  function onCardDragOver(e: DragEvent, blockIndex: number) {
    if (e.dataTransfer?.types.includes('Files')) {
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
      if (parsed.blocks[blockIndex]?.kind === 'blank') return;
      void storyboardStore.attachRoughFiles(docId, blockIndex, e.dataTransfer.files);
      return;
    }
    if (dragFrom !== null && dragFrom !== blockIndex) {
      const from = dragFrom;
      dragFrom = null;
      void runEdit((state) => buildReorderBlockSpec(state, from, blockIndex), [from, blockIndex]).then((ok) => {
        if (ok) {
          storyboardStore.remapHeldDrafts(docId, (i) => remapReorderIndex(i, from, blockIndex));
          storyboardStore.selectedBlock = blockIndex;
        }
      });
    }
  }
</script>

<!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
<div
  class="sb-board-wrap"
  tabindex="0"
  role="region"
  aria-label={t('storyboard.modeBoard')}
  data-testid="storyboard-board"
  onkeydown={onBoardKeydown}
>
  <div class="sb-main">
    <div class="sb-toolbar">
      <button type="button" class="tb-btn" data-testid="storyboard-add-page" onclick={() => void addPage()}>
        {t('storyboard.addPage')} <kbd>{t('storyboard.keyP')}</kbd>
      </button>
      <button type="button" class="tb-btn" data-testid="storyboard-add-blank" onclick={() => void addBlank(false)}>
        {t('storyboard.addBlank')} <kbd>{t('storyboard.keyB')}</kbd>
      </button>
    </div>

    {#if parsed.has_conflict_markers}
      <div class="notice warn" data-testid="storyboard-conflict-notice">{t('storyboard.conflictNotice')}</div>
    {:else if hasUnterminated}
      <div class="notice warn" data-testid="storyboard-unterminated-notice">{t('storyboard.unterminatedCommentNotice')}</div>
    {:else if spreadLayout.script_only}
      <div class="notice" data-testid="storyboard-webtoon-notice">{t('storyboard.webtoonNotice')}</div>
    {:else}
      {#if hasCriticCrossing}
        <div class="notice warn" data-testid="storyboard-critic-notice">{t('storyboard.criticBoundaryNotice')}</div>
      {/if}
      <div class="spread-list">
        {#each spreadLayout.rows as row, rowIdx (rowIdx)}
          <div
            class="spread-row"
            class:is-span={row.kind === 'span'}
            class:is-diag={row.kind === 'diag'}
            data-testid={`spread-row-${rowIdx}`}
          >
            {#if row.kind === 'diag'}
              {@const diagSlot = row.slots[0]}
              {#if diagSlot?.kind === 'block'}
                <div class="diag-banner" data-testid="storyboard-straddle-banner">
                  <span>{t('storyboard.straddleWarn')}</span>
                  <div class="diag-actions">
                    <button
                      type="button"
                      class="mini-btn"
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

            <div class="slots" class:two={row.kind === 'pair'}>
              {#each visualSlots(row) as slot, sIdx (sIdx)}
                {#if slot.kind === 'ghost'}
                  <div class="card ghost" data-testid="storyboard-prev-ghost">
                    <span>{t('storyboard.prevGhost')}</span>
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
                      class="card"
                      class:is-selected={selectedBlock?.index === blk.index}
                      class:is-blank={blk.kind === 'blank'}
                      class:is-drop={dropTarget === blk.index || fileHoverBlock === blk.index}
                      draggable="true"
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
                        onclick={() => (storyboardStore.selectedBlock = blk.index)}
                      >
                        <div class="card-head">
                          <span class="folio">{heading}</span>
                          {#if blk.label}
                            <span class="card-lbl">{blk.label}</span>
                          {/if}
                          {#if slot.reveal === 'pass'}
                            <span class="badge pass" data-testid="reveal-badge-pass" title={t('storyboard.revealPass')}>{t('storyboard.revealTag')}</span>
                          {:else if slot.reveal === 'warn'}
                            <span class="badge warn" data-testid="reveal-badge-warn" title={t('storyboard.revealWarn')}>{t('storyboard.revealTag')}</span>
                          {/if}
                        </div>

                        {#if blk.kind === 'blank'}
                          <div class="blank-body">{t('storyboard.blankPage')}</div>
                        {:else if isSketch && hasFile && blk.rough}
                          <div class="thumb-wrap">
                            <SketchThumb {docPath} rawPath={blk.rough.path} alt={heading} testid={`card-sketch-thumb-${blk.index}`} />
                          </div>
                        {:else if src}
                          <div class="thumb-wrap">
                            <img class="thumb" src={src} alt={heading} loading="lazy" />
                          </div>
                        {:else}
                          <div class="wari-body">
                            {#if missing}
                              <div class="missing-badge" data-testid={`card-missing-rough-${blk.index}`}>
                                {t('storyboard.missingRough')}
                              </div>
                            {/if}
                            {#each blk.panels.slice(0, 4) as panel, pIdx (pIdx)}
                              <div class="wari-panel">
                                <span class="wari-num">{t('storyboard.panelShort', { n: panel.index + 1 })}</span>
                                <span class="wari-line">{panel.lines[0]?.text ?? ''}</span>
                              </div>
                            {/each}
                          </div>
                        {/if}
                      </button>

                      {#if blk.kind !== 'blank'}
                        <div class="card-foot">
                          {#if sketchEnabled}
                            <button
                              type="button"
                              class="foot-btn"
                              data-testid={`card-sketch-${blk.index}`}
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
                          <button
                            type="button"
                            class="foot-btn"
                            data-testid={`card-attach-${blk.index}`}
                            onclick={() => void pickRoughFor(blk.index)}
                          >{blk.rough ? t('storyboard.replaceRough') : t('storyboard.attachRough')}</button>
                        </div>
                      {/if}
                    </article>
                  {/if}
                {/if}
              {/each}
            </div>
          </div>
        {/each}

        <button
          type="button"
          class="add-ghost"
          data-testid="storyboard-add-page-ghost"
          onclick={() => void addPage()}
        >{t('storyboard.addPageGhost')}</button>
      </div>
    {/if}
  </div>

  <StoryboardInspector
    {docId}
    {docPath}
    {format}
    {body}
    {parsed}
    block={selectedBlock}
    folioLabel={selectedBlock ? folioLabelFor(selectedBlock.index) : ''}
    onselect={(idx) => (storyboardStore.selectedBlock = idx)}
  />
</div>

<style>
  .sb-board-wrap {
    display: flex;
    flex: 1 1 auto;
    min-height: 0;
    overflow: hidden;
    outline: none;
    background: var(--bg);
    color: var(--ink);
    font-family: var(--sans);
  }
  .sb-main {
    flex: 1 1 auto;
    min-width: 0;
    overflow-y: auto;
    padding: 16px 20px 40px;
    display: flex;
    flex-direction: column;
    gap: 14px;
  }
  .sb-toolbar {
    display: flex;
    gap: 8px;
    align-items: center;
  }
  .tb-btn {
    border: 1px solid var(--line);
    border-radius: 6px;
    background: var(--bg-raise);
    color: var(--ink);
    padding: 5px 10px;
    font-size: 0.8rem;
    cursor: pointer;
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }
  .tb-btn:hover {
    border-color: var(--akari);
  }
  .tb-btn kbd {
    font-size: 0.7rem;
    color: var(--ink-3);
    font-family: ui-monospace, monospace;
  }
  .notice {
    padding: 14px 16px;
    border: 1px solid var(--line);
    border-radius: 8px;
    background: var(--bg-raise);
    color: var(--ink-2);
    font-size: 0.86rem;
    max-width: 640px;
  }
  .notice.warn {
    border-color: var(--shu);
    color: var(--shu);
  }
  .spread-list {
    display: flex;
    flex-direction: column;
    gap: 16px;
    max-width: 960px;
  }
  .spread-row {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .diag-banner {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    flex-wrap: wrap;
    padding: 8px 12px;
    border: 1px solid var(--shu);
    border-radius: 6px;
    background: var(--bg-raise);
    color: var(--shu);
    font-size: 0.8rem;
  }
  .diag-actions {
    display: flex;
    gap: 6px;
  }
  .mini-btn {
    border: 1px solid var(--line);
    border-radius: 4px;
    background: var(--bg);
    color: var(--ink);
    padding: 3px 8px;
    cursor: pointer;
    font: inherit;
    font-size: 0.76rem;
  }
  .slots {
    display: grid;
    grid-template-columns: 1fr;
    gap: 10px;
  }
  .slots.two {
    grid-template-columns: 1fr 1fr;
  }
  .card {
    border: 1px solid var(--line);
    border-radius: 8px;
    background: var(--bg-raise);
    display: flex;
    flex-direction: column;
    min-height: 220px;
    overflow: hidden;
  }
  .card.is-selected {
    border-color: var(--akari);
    box-shadow: 0 0 0 1px var(--akari);
  }
  .card.is-drop {
    border-style: dashed;
    border-color: var(--akari);
  }
  .card.ghost {
    border-style: dashed;
    background: transparent;
    align-items: center;
    justify-content: center;
    color: var(--ink-3);
    font-size: 0.8rem;
  }
  .card-select {
    flex: 1 1 auto;
    border: 0;
    background: transparent;
    color: inherit;
    text-align: left;
    padding: 10px;
    display: flex;
    flex-direction: column;
    gap: 8px;
    cursor: pointer;
    font: inherit;
  }
  .card-head {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 0.76rem;
  }
  .folio {
    font-weight: 600;
    color: var(--ink);
  }
  .card-lbl {
    color: var(--ink-2);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .badge {
    margin-left: auto;
    font-size: 0.68rem;
    padding: 1px 6px;
    border-radius: 4px;
    font-family: ui-monospace, monospace;
  }
  .badge.pass {
    background: color-mix(in oklch, var(--koke) 16%, transparent);
    color: var(--ink);
  }
  .badge.warn {
    background: color-mix(in oklch, var(--shu) 16%, transparent);
    color: var(--shu);
  }
  .thumb-wrap {
    flex: 1 1 auto;
    display: flex;
    align-items: center;
    justify-content: center;
    background: var(--bg-drawer);
    border-radius: 4px;
    overflow: hidden;
  }
  .thumb {
    max-width: 100%;
    max-height: 240px;
    object-fit: contain;
    display: block;
  }
  .blank-body {
    flex: 1 1 auto;
    display: flex;
    align-items: center;
    justify-content: center;
    color: var(--ink-3);
    font-size: 0.78rem;
  }
  .wari-body {
    flex: 1 1 auto;
    display: flex;
    flex-direction: column;
    gap: 5px;
  }
  .missing-badge {
    font-size: 0.72rem;
    padding: 3px 6px;
    border-radius: 4px;
    border: 1px solid var(--shu);
    color: var(--shu);
  }
  .wari-panel {
    display: flex;
    gap: 6px;
    padding: 5px 7px;
    border: 1px solid var(--line);
    border-radius: 4px;
    background: var(--bg);
    font-size: 0.75rem;
  }
  .wari-num {
    color: var(--ink-3);
    font-family: ui-monospace, monospace;
    flex-shrink: 0;
  }
  .wari-line {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--ink-2);
  }
  .card-foot {
    padding: 6px 10px;
    border-top: 1px solid var(--line);
    display: flex;
    justify-content: flex-end;
    gap: 6px;
  }
  .foot-btn {
    border: 1px solid var(--line);
    border-radius: 4px;
    background: var(--bg);
    color: var(--ink-2);
    padding: 3px 8px;
    font-size: 0.72rem;
    cursor: pointer;
  }
  .foot-btn:hover {
    border-color: var(--akari);
    color: var(--ink);
  }
  .add-ghost {
    border: 1px dashed var(--line);
    border-radius: 8px;
    background: transparent;
    color: var(--ink-2);
    padding: 16px;
    cursor: pointer;
    font: inherit;
    font-size: 0.84rem;
  }
  .add-ghost:hover {
    border-color: var(--akari);
    color: var(--ink);
  }
</style>
