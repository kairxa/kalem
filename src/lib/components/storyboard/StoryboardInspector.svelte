<script lang="ts">
  import { onDestroy, onMount, tick, untrack } from 'svelte';
  import { t } from '../../i18n';
  import type { ComicFormat } from '../../ipc/types/ComicFormat';
  import { editorSession } from '../../stores/editorSession.svelte';
  import { project } from '../../stores/project.svelte';
  import { ui } from '../../stores/ui.svelte';
  import { findPairMergeLead } from '../../storyboard/boardNav';
  import { parseStoryboard, type PageBlock, type SpreadLayout, type StoryboardDoc } from '../../storyboard/index';
  import {
    flushPendingLabelDraft,
    loadSyncedLabel,
    runInspectorEdit,
    stashLabelDraft,
    type PendingLabelSnap,
    type TargetSnap,
  } from '../../storyboard/inspectorDraft';
  import {
    hasPreservedPriorConflict,
    pickRoughForBlock,
    promptMergePriorConflict,
    runDeletePageAction,
    runMergeSpreadAction,
    runSplitSpreadAction,
  } from '../../storyboard/inspectorSpread';
  import {
    blockMutationBlocked,
    buildAddBlockSpec,
    buildReorderBlockSpec,
    buildUpdateBlockSpec,
    extractBlockBodyText,
    type UpdateBlockOutcome,
  } from '../../storyboard/mutations';
  import { remapReorderIndex, storyboardStore } from '../../storyboard/store.svelte';
  import Icon from '../ui/Icon.svelte';

  let {
    docId,
    docPath,
    format,
    parsed,
    spreadLayout,
    block,
    folioLabel,
    onselect,
    onfixblank,
    onfixmove,
    onclose,
  }: {
    docId: string;
    docPath: string;
    format: ComicFormat;
    parsed: StoryboardDoc;
    spreadLayout: SpreadLayout;
    block: PageBlock | null;
    folioLabel: string;
    onselect: (idx: number | null) => void;
    onfixblank: (idx: number) => void;
    onfixmove: (idx: number) => void;
    onclose?: () => void;
  } = $props();

  let labelDraft = $state('');
  let labelBase = $state<string | null>(null);
  let labelFocused = $state(false);
  let moreOpen = $state(false);
  let moreWrapEl = $state<HTMLDivElement>();
  let lastTargetKey = '';
  let lastSnap: TargetSnap | null = null;
  let lastRemapVersion = storyboardStore.heldDraftVersion;
  let labelTimer: ReturnType<typeof setTimeout> | null = null;
  let pendingLabel: PendingLabelSnap | null = null;

  function clearLabelTimer(): void {
    if (labelTimer) {
      clearTimeout(labelTimer);
      labelTimer = null;
    }
    pendingLabel = null;
  }

  onMount(() => {
    const onDown = (e: PointerEvent) => {
      if (!moreOpen) return;
      if (moreWrapEl && e.target instanceof Node && moreWrapEl.contains(e.target)) return;
      moreOpen = false;
    };
    window.addEventListener('pointerdown', onDown, true);
    return () => window.removeEventListener('pointerdown', onDown, true);
  });

  onDestroy(() => {
    const snap = labelTimer ? pendingLabel : null;
    clearLabelTimer();
    if (snap) {
      flushPendingLabelDraft(snap);
    } else if (lastSnap) {
      stashLabelDraft(lastSnap, labelDraft, labelBase);
    }
  });

  $effect(() => {
    if (!moreOpen) return;
    const prev = untrack(() => storyboardStore.menuClose);
    const close = () => { moreOpen = false; };
    storyboardStore.menuClose = close;
    return () => {
      if (storyboardStore.menuClose === close) storyboardStore.menuClose = prev;
    };
  });

  function stashOnSwitch(prevSnap: TargetSnap | null): void {
    if (!prevSnap) return;
    const prevPending = labelTimer ? pendingLabel : null;
    clearLabelTimer();
    stashLabelDraft(
      prevSnap,
      prevPending ? prevPending.labelDraft : labelDraft,
      prevPending ? prevPending.blockLabel : labelBase,
    );
    moreOpen = false;
  }

  function applyLabelSync(
    switched: boolean,
    remapped: boolean,
    idx: number | null,
    kind: PageBlock['kind'] | null,
    liveLabel: string | null,
  ): void {
    if (switched || remapped) {
      const synced = loadSyncedLabel(docId, idx, kind, liveLabel);
      labelDraft = synced.draft;
      labelBase = synced.base;
    } else if (!labelFocused && !labelTimer) {
      labelDraft = liveLabel ?? '';
      labelBase = liveLabel;
    }
  }

  $effect(() => {
    const remapVer = storyboardStore.heldDraftVersion;
    const remapped = remapVer !== lastRemapVersion;
    lastRemapVersion = remapVer;
    const idx = block?.index ?? null;
    const kind = block?.kind ?? null;
    const targetKey = `${docId}:${idx ?? -1}:${kind ?? ''}`;
    const switched = targetKey !== lastTargetKey;
    const liveLabel = block?.label ?? null;

    if (switched && !remapped) stashOnSwitch(lastSnap);
    else if (remapped) clearLabelTimer();

    lastTargetKey = targetKey;
    lastSnap = idx !== null && kind !== null ? { session: project.session, docId, blockIndex: idx, blockKind: kind } : null;

    applyLabelSync(switched, remapped, idx, kind, liveLabel);
  });

  const blockedReason = $derived(block ? blockMutationBlocked(parsed, [block.index]) : null);
  const roughIsSketch = $derived(Boolean(block?.rough && storyboardStore.isSketchPath(block.rough.path)));
  const mergeLeadIndex = $derived(block ? findPairMergeLead(spreadLayout, block.index) : null);
  const isStraddle = $derived(Boolean(block && spreadLayout.straddle_blocks.includes(block.index)));

  function runEdit(
    fn: (state: import('@codemirror/state').EditorState) => import('@codemirror/state').TransactionSpec | null,
    targetIndices?: number[],
  ) {
    return runInspectorEdit(docId, parsed, targetIndices ?? (block ? [block.index] : []), fn);
  }

  function scheduleLabelSave(): void {
    if (labelTimer) clearTimeout(labelTimer);
    if (!block) return;
    pendingLabel = {
      session: project.session,
      docId,
      blockIndex: block.index,
      blockKind: block.kind,
      blockLabel: labelBase,
      labelDraft,
    };
    stashLabelDraft(lastSnap, labelDraft, labelBase);
    labelTimer = setTimeout(() => {
      labelTimer = null;
      pendingLabel = null;
      saveLabel();
    }, 250);
  }

  function saveLabel(): void {
    pendingLabel = null;
    if (!block) return;
    const expectedLabel = labelBase;
    const nextLabel = labelDraft.trim() || null;
    const snapIdx = block.index;
    const snapKind = block.kind;
    if (nextLabel === expectedLabel) {
      storyboardStore.deleteHeldDraft(docId, snapIdx, snapKind);
      return;
    }
    let outcome: UpdateBlockOutcome | null = null;
    void runEdit((state) =>
      buildUpdateBlockSpec(state, snapIdx, {
        label: labelDraft,
        expectedLabel,
        onOutcome: (o, _savedBody, savedLabel) => {
          outcome = o;
          if (o === 'applied' || o === 'noop') {
            storyboardStore.deleteHeldDraft(docId, snapIdx, snapKind);
            if (lastSnap && lastSnap.blockIndex === snapIdx && lastSnap.blockKind === snapKind) {
              labelBase = savedLabel !== undefined ? savedLabel : nextLabel;
            }
          }
        },
      }),
    ).then((ok) => {
      if (!ok && outcome === 'invalid') {
        ui.toast(t('storyboard.errBodyUnclosed'), 'warn');
      }
    });
  }

  function toggleReveal(): void {
    if (!block) return;
    void runEdit((state) =>
      buildUpdateBlockSpec(state, block.index, { hasReveal: !block.has_reveal }),
    );
  }

  async function addPanelAndJump(): Promise<void> {
    if (!block || block.kind === 'blank') return;
    const idx = block.index;
    const ok = await runEdit((state) => {
      const src = state.sliceDoc();
      const cur = parseStoryboard(src).blocks[idx];
      if (!cur || cur.kind === 'blank') return null;
      const existing = extractBlockBodyText(src, cur, '\n');
      const nextBody = existing.trim().length ? `${existing.trimEnd()}\n\n### Panel\n` : '### Panel\n';
      return buildUpdateBlockSpec(state, idx, {
        bodyText: nextBody,
        expectedBodyText: existing,
      });
    }, [idx]);
    if (ok) {
      const freshBody = editorSession.bodyOf(docId) ?? '';
      const latest = parseStoryboard(freshBody).blocks[idx];
      const lastPanel = latest?.panels[latest.panels.length - 1];
      await storyboardStore.jumpToScript(docId, idx, lastPanel ? lastPanel.to : latest?.to);
    }
  }

  async function runWithRemap(
    edit: () => Promise<boolean>,
    remap: (i: number) => number | null,
    nextIdx: number,
  ): Promise<void> {
    if (lastSnap) stashLabelDraft(lastSnap, labelDraft, labelBase);
    clearLabelTimer();
    if (await edit()) {
      storyboardStore.remapHeldDrafts(docId, remap);
      onselect(nextIdx);
    }
  }

  async function moveBlock(delta: -1 | 1): Promise<void> {
    if (!block) return;
    const from = block.index;
    const target = from + delta;
    if (target < 0 || target >= parsed.blocks.length) return;
    await runWithRemap(
      () => runEdit((state) => buildReorderBlockSpec(state, from, target), [from, target]),
      (i) => remapReorderIndex(i, from, target),
      target,
    );
  }

  async function insertPageAfter(): Promise<void> {
    if (!block) return;
    moreOpen = false;
    const idx = block.index;
    await runWithRemap(
      () => runEdit((state) => buildAddBlockSpec(state, 'page', idx, false)),
      (i) => (i > idx ? i + 1 : i),
      idx + 1,
    );
  }

  async function insertBlankBefore(): Promise<void> {
    if (!block) return;
    moreOpen = false;
    const idx = block.index;
    await runWithRemap(
      () => runEdit((state) => buildAddBlockSpec(state, 'blank', idx, true)),
      (i) => (i >= idx ? i + 1 : i),
      idx + 1,
    );
  }

  async function executeMergeSpread(leadIdx: number, a: PageBlock, b: PageBlock): Promise<void> {
    await runMergeSpreadAction(docId, docPath, format, leadIdx, a, b, runEdit, (nextIdx) => {
      onselect(nextIdx);
    });
  }

  async function mergeSpread(): Promise<void> {
    if (mergeLeadIndex === null) return;
    const a = parsed.blocks[mergeLeadIndex];
    const b = parsed.blocks[mergeLeadIndex + 1];
    if (!a || !b) return;
    if (hasPreservedPriorConflict(a, b)) {
      promptMergePriorConflict(() => void executeMergeSpread(mergeLeadIndex, a, b));
      return;
    }
    await executeMergeSpread(mergeLeadIndex, a, b);
  }

  async function splitSpread(): Promise<void> {
    if (!block || block.kind !== 'spread') return;
    await runSplitSpreadAction(docId, docPath, block, runEdit, (nextIdx) => {
      onselect(nextIdx);
    });
  }

  async function deletePage(): Promise<void> {
    if (!block) return;
    moreOpen = false;
    await runDeletePageAction(docId, parsed.blocks.length, block.index, runEdit, (nextIdx) => {
      onselect(nextIdx);
    });
  }
</script>

<aside class="sb-insp" aria-label={t('storyboard.selected')} data-testid="storyboard-inspector">
  {#if !block}
    <p class="empty-msg">{t('storyboard.selectPrompt')}</p>
  {:else}
    <div class="insp-top">
      <div class="insp-row1">
        <span class="folio-pill">{folioLabel}</span>
        <input
          id="sb-page-label"
          class="label-input"
          type="text"
          aria-label={t('storyboard.pageLabel')}
          data-testid="inspector-page-label"
          placeholder={t('storyboard.pageLabelPlaceholder')}
          bind:value={labelDraft}
          onfocus={() => (labelFocused = true)}
          oninput={scheduleLabelSave}
          onblur={() => {
            labelFocused = false;
            if (labelTimer) { clearTimeout(labelTimer); labelTimer = null; }
            saveLabel();
          }}
          onkeydown={(e) => e.key === 'Enter' && saveLabel()}
        />
        <div class="step-btns">
          <button
            type="button"
            class="icon-btn"
            aria-label={t('storyboard.prevPage')}
            title={t('storyboard.prevPage')}
            disabled={block.index === 0}
            data-testid="inspector-prev-page"
            onclick={() => onselect(block.index - 1)}
          >‹</button>
          <button
            type="button"
            class="icon-btn"
            aria-label={t('storyboard.nextPage')}
            title={t('storyboard.nextPage')}
            disabled={block.index >= parsed.blocks.length - 1}
            data-testid="inspector-next-page"
            onclick={() => onselect(block.index + 1)}
          >›</button>
          {#if onclose}
            <button
              type="button"
              class="icon-btn narrow-close"
              aria-label={t('storyboard.close')}
              title={t('storyboard.close')}
              data-testid="inspector-drawer-close"
              onclick={onclose}
            >×</button>
          {/if}
        </div>
      </div>

      <div class="insp-row2">
        {#if block.kind !== 'blank'}
          <button
            type="button"
            class="btn primary"
            data-testid="inspector-sketch-btn"
            onclick={() =>
              storyboardStore.requestSketchForBlock(
                docId,
                docPath,
                block.index,
                format,
                block.rough?.path ?? null,
              )
            }
          ><Icon name="pen" size={13} /><span>{roughIsSketch ? t('storyboard.editSketch') : t('storyboard.sketch')}</span></button>
          <label class="check-row" title={t('storyboard.revealTooltip')}>
            <input
              type="checkbox"
              checked={block.has_reveal}
              data-testid="inspector-reveal-toggle"
              onchange={toggleReveal}
            />
            <span>{t('storyboard.revealToggle')}</span>
          </label>
        {:else}
          <span class="blank-tag">{t('storyboard.blankPage')}</span>
        {/if}

        <div class="more-wrap" bind:this={moreWrapEl}>
          <button
            type="button"
            class="btn icon-only"
            aria-label={t('storyboard.moreActions')}
            title={t('storyboard.moreActions')}
            aria-haspopup="menu"
            aria-expanded={moreOpen}
            data-testid="inspector-more-btn"
            onclick={() => (moreOpen = !moreOpen)}
          ><Icon name="more" size={14} /></button>
          {#if moreOpen}
            <div class="insp-menu" role="menu" data-testid="inspector-more-menu">
              {#if block.kind !== 'blank'}
                <button
                  type="button"
                  role="menuitem"
                  data-testid="inspector-attach-rough"
                  onclick={() => {
                    moreOpen = false;
                    void pickRoughForBlock(docId, block.index);
                  }}
                >{block.rough ? t('storyboard.replaceRough') : t('storyboard.attachRough')}</button>
              {/if}
              {#if block.rough}
                <button
                  type="button"
                  role="menuitem"
                  data-testid="inspector-remove-rough"
                  onclick={() => {
                    moreOpen = false;
                    void storyboardStore.removeRough(docId, block.index);
                  }}
                >{t('storyboard.removeRough')}</button>
              {/if}
              {#if mergeLeadIndex !== null}
                <button
                  type="button"
                  role="menuitem"
                  data-testid="inspector-merge-spread"
                  onclick={() => {
                    moreOpen = false;
                    void mergeSpread();
                  }}
                >{t('storyboard.mergeSpread')}</button>
              {:else if block.kind === 'spread'}
                <button
                  type="button"
                  role="menuitem"
                  data-testid="inspector-split-spread"
                  onclick={() => {
                    moreOpen = false;
                    void splitSpread();
                  }}
                >{t('storyboard.splitSpread')}</button>
              {/if}
              <button
                type="button"
                role="menuitem"
                disabled={block.index === 0}
                data-testid="inspector-move-up"
                onclick={() => {
                  moreOpen = false;
                  void moveBlock(-1);
                }}
              >{t('storyboard.moveUp')}</button>
              <button
                type="button"
                role="menuitem"
                disabled={block.index >= parsed.blocks.length - 1}
                data-testid="inspector-move-down"
                onclick={() => {
                  moreOpen = false;
                  void moveBlock(1);
                }}
              >{t('storyboard.moveDown')}</button>
              <button type="button" role="menuitem" data-testid="inspector-insert-after" onclick={() => void insertPageAfter()}>
                {t('storyboard.insertPageAfter')}
              </button>
              <button type="button" role="menuitem" data-testid="inspector-blank-before" onclick={() => void insertBlankBefore()}>
                {t('storyboard.blankBefore')}
              </button>
              <button type="button" role="menuitem" class="danger" data-testid="inspector-delete-page" onclick={() => void deletePage()}>
                {t('storyboard.deletePage')}
              </button>
            </div>
          {/if}
        </div>
      </div>
    </div>

    <div class="insp-body">
      {#if isStraddle}
        <div class="straddle-box">
          <span>{t('storyboard.straddleWarn')}</span>
          <div class="straddle-btns">
            <button type="button" class="btn primary" onclick={() => onfixblank(block.index)}>
              {t('storyboard.fixInsertBlank')}
            </button>
            {#if block.index > 0}
              <button type="button" class="btn" onclick={() => onfixmove(block.index)}>
                {t('storyboard.fixMovePrevAfter')}
              </button>
            {/if}
          </div>
        </div>
      {/if}

      {#if block.kind !== 'blank'}
        <div class="panels-sec">
          <div class="panels-head">
            <span class="panels-label">{t('storyboard.panelsCount', { count: block.panels.length })}</span>
            <button
              type="button"
              class="mini-btn"
              data-testid="inspector-add-panel"
              disabled={blockedReason !== null}
              onclick={() => void addPanelAndJump()}
            >{t('storyboard.addPanel')}</button>
          </div>

          {#if block.panels.length > 0}
            <div class="panels-list" data-testid="inspector-panels-list">
              {#each block.panels as panel, pIdx (pIdx)}
                {@const first = panel.lines[0]}
                <button
                  type="button"
                  class="panel-row"
                  data-testid={`inspector-panel-${panel.index}`}
                  onclick={() => void storyboardStore.jumpToScript(docId, block.index, panel.from)}
                >
                  <span class="panel-num">{t('storyboard.panelShort', { n: panel.index + 1 })}</span>
                  <span class="panel-txt">
                    {#if first?.speaker}<strong>{first.speaker}:</strong> {/if}{first?.text || t('storyboard.panelEmpty')}
                  </span>
                </button>
              {/each}
            </div>
          {/if}
        </div>
      {/if}
    </div>
  {/if}

  <footer class="studio-foot">
    <button
      type="button"
      class="foot-link"
      data-testid="studio-chapter-notes"
      onclick={async () => {
        ui.revealComicScript(docId, 'notes');
        await tick();
        const syn = document.querySelector<HTMLElement>('[data-testid="inspector-synopsis"]');
        if (syn) syn.focus();
        else editorSession.focus();
      }}
    ><span>{t('storyboard.chapterNotes')}</span><span aria-hidden="true">→</span></button>
    <button
      type="button"
      class="foot-link"
      data-testid="studio-full-script"
      onclick={() => (block ? void storyboardStore.jumpToScript(docId, block.index) : storyboardStore.setMode('script'))}
    ><span>{t('storyboard.sheetFull')}</span><span aria-hidden="true">→</span></button>
  </footer>
</aside>

<style>
  .sb-insp {
    width: 100%;
    height: 100%;
    box-sizing: border-box;
    border-left: 1px solid var(--line);
    background: var(--bg-raise);
    color: var(--ink);
    display: flex;
    flex-direction: column;
    min-height: 0;
    font-family: var(--sans);
    font-size: 0.82rem;
  }
  .empty-msg {
    flex: 1 1 auto;
    color: var(--ink-3);
    margin: 0;
    padding: 16px;
  }
  .insp-top {
    padding: 14px 16px 12px;
    border-bottom: 1px solid var(--line);
    display: flex;
    flex-direction: column;
    gap: 10px;
    flex-shrink: 0;
  }
  .insp-row1 {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .folio-pill {
    font-size: 0.76rem;
    font-weight: 600;
    color: var(--ink);
    background: var(--bg);
    border: 1px solid var(--line);
    border-radius: 4px;
    padding: 3px 8px;
    flex-shrink: 0;
    font-variant-numeric: tabular-nums;
  }
  .label-input {
    flex: 1 1 auto;
    min-width: 0;
    border: 1px solid transparent;
    border-bottom-color: var(--line);
    border-radius: 3px;
    background: transparent;
    color: var(--ink);
    padding: 4px 6px;
    font-family: var(--sans);
    font-size: 0.9rem;
    font-weight: 500;
  }
  .label-input:hover {
    border-color: var(--line);
    background: var(--bg);
  }
  .label-input:focus {
    outline: none;
    border-color: color-mix(in oklch, var(--akari) 55%, transparent);
    background: var(--bg);
  }
  .step-btns {
    display: flex;
    gap: 4px;
    flex-shrink: 0;
  }
  .insp-row2 {
    display: flex;
    align-items: center;
    gap: 10px;
  }
  .blank-tag {
    color: var(--ink-3);
    font-size: 0.78rem;
  }
  .insp-body {
    flex: 1 1 auto;
    min-height: 0;
    overflow-y: auto;
    padding: 14px 16px;
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  .icon-btn {
    border: 1px solid var(--line);
    border-radius: 4px;
    background: var(--bg);
    color: var(--ink-2);
    width: 26px;
    height: 26px;
    padding: 0;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
    font: inherit;
  }
  .icon-btn:hover:not(:disabled) {
    border-color: color-mix(in oklch, var(--akari) 55%, transparent);
    color: var(--ink);
  }
  .icon-btn:disabled {
    opacity: 0.38;
    cursor: default;
  }
  .narrow-close {
    display: none;
  }
  @container sb-wrap (max-width: 919px) {
    .narrow-close {
      display: inline-flex;
    }
  }
  .straddle-box {
    border: 1px solid var(--shu);
    border-radius: 4px;
    padding: 8px 10px;
    color: var(--shu);
    font-size: 0.76rem;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .straddle-btns {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .check-row {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    cursor: pointer;
    font-size: 0.78rem;
    color: var(--ink-2);
  }
  .panels-sec {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .panels-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 6px;
  }
  .panels-label {
    font-size: 0.72rem;
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.05em;
    color: var(--ink-3);
  }
  .mini-btn {
    border: 1px solid var(--line);
    border-radius: 4px;
    background: var(--bg);
    color: var(--ink-2);
    padding: 3px 8px;
    cursor: pointer;
    font: inherit;
    font-size: 0.74rem;
  }
  .mini-btn:hover:not(:disabled) {
    border-color: color-mix(in oklch, var(--akari) 55%, transparent);
    color: var(--ink);
  }
  .panels-list {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .panel-row {
    border: 1px solid var(--line);
    border-radius: 4px;
    background: var(--bg);
    color: var(--ink);
    padding: 7px 9px;
    text-align: left;
    cursor: pointer;
    font: inherit;
    font-size: 0.78rem;
    display: flex;
    align-items: baseline;
    gap: 8px;
  }
  .panel-row:hover {
    border-color: color-mix(in oklch, var(--akari) 55%, transparent);
  }
  .panel-num {
    font-family: ui-monospace, monospace;
    font-size: 0.7rem;
    color: var(--ink-3);
    flex-shrink: 0;
  }
  .panel-txt {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--ink-2);
  }
  .panel-txt strong {
    color: var(--ink);
    font-weight: 600;
  }
  .studio-foot {
    padding: 8px 16px;
    border-top: 1px solid var(--line);
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    flex-shrink: 0;
  }
  .foot-link {
    border: 0;
    background: transparent;
    color: var(--ink-3);
    padding: 3px 4px;
    border-radius: 4px;
    font: inherit;
    font-size: 0.76rem;
    cursor: pointer;
    display: inline-flex;
    align-items: center;
    gap: 4px;
  }
  .foot-link:hover {
    color: var(--ink);
  }
  .btn {
    border: 1px solid var(--line);
    border-radius: 4px;
    background: var(--bg);
    color: var(--ink);
    padding: 5px 10px;
    font: inherit;
    font-size: 0.78rem;
    cursor: pointer;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 5px;
  }
  .btn.primary {
    background: color-mix(in oklch, var(--akari) 15%, var(--bg));
    border-color: color-mix(in oklch, var(--akari) 52%, transparent);
    font-weight: 500;
  }
  .btn:hover:not(:disabled) {
    border-color: color-mix(in oklch, var(--akari) 55%, transparent);
  }
  .icon-only {
    padding: 5px 7px;
  }
  .more-wrap {
    position: relative;
    margin-left: auto;
  }
  .insp-menu {
    position: absolute;
    right: 0;
    top: calc(100% + 4px);
    z-index: 30;
    min-width: 176px;
    border: 1px solid var(--line);
    border-radius: 6px;
    background: var(--bg-raise);
    padding: 4px;
    display: flex;
    flex-direction: column;
    gap: 2px;
    box-shadow: 0 10px 24px color-mix(in oklch, var(--shadow) 34%, transparent);
  }
  .insp-menu button {
    border: 0;
    border-radius: 4px;
    background: transparent;
    color: var(--ink);
    text-align: left;
    padding: 6px 9px;
    font: inherit;
    font-size: 0.78rem;
    cursor: pointer;
  }
  .insp-menu button:hover:not(:disabled) {
    background: var(--bg);
  }
  .insp-menu button:disabled {
    opacity: 0.4;
    cursor: default;
  }
  .insp-menu button.danger {
    color: var(--shu);
  }
  .icon-btn:focus-visible,
  .label-input:focus-visible,
  .mini-btn:focus-visible,
  .panel-row:focus-visible,
  .foot-link:focus-visible,
  .btn:focus-visible,
  .insp-menu button:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 2px;
  }
</style>
