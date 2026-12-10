<script lang="ts">
  import { onDestroy } from 'svelte';
  import { resolveAsset } from '../../assets';
  import { isEnabled } from '../../flags';
  import { t } from '../../i18n';
  import { ipc } from '../../ipc';
  import { open } from '../../ipc/dialog';
  import type { ComicFormat } from '../../ipc/types/ComicFormat';
  import { project } from '../../stores/project.svelte';
  import { ui } from '../../stores/ui.svelte';
  import type { PageBlock, StoryboardDoc } from '../../storyboard/index';
  import {
    evaluateBodyPrecheck,
    flushInspectorOnDestroy,
    outcomeToRefused,
    runInspectorEdit,
    stashInspectorDraft,
    type PendingBodySnap,
    type PendingLabelSnap,
    type TargetSnap,
  } from '../../storyboard/inspectorDraft';
  import {
    blockMutationBlocked,
    buildAddBlockSpec,
    buildDeleteBlockSpec,
    buildMergeSpreadSpec,
    buildReorderBlockSpec,
    buildSplitSpreadSpec,
    buildUpdateBlockSpec,
    extractBlockBodyText,
    type UpdateBlockOutcome,
  } from '../../storyboard/mutations';
  import { resolveSplitRoughs } from '../../storyboard/mutationsBlock';
  import { aspectForFormat, isSketchPath, isValidSketchRelPath } from '../../storyboard/sketch';
  import {
    remapReorderIndex,
    storyboardStore,
    toRelativeRoughLink,
    type InspectorRefusedState,
  } from '../../storyboard/store.svelte';
  import SketchThumb from './SketchThumb.svelte';

  let {
    docId,
    docPath,
    format,
    body,
    parsed,
    block,
    folioLabel,
    onselect,
  }: {
    docId: string;
    docPath: string;
    format: ComicFormat;
    body: string;
    parsed: StoryboardDoc;
    block: PageBlock | null;
    folioLabel: string;
    onselect: (idx: number | null) => void;
  } = $props();

  const sketchEnabled = isEnabled('storyboardCanvas');

  let labelDraft = $state('');
  let bodyDraft = $state('');
  let bodyBase = '';
  let bodyBaseLabel: string | null = null;
  let labelFocused = $state(false);
  let bodyFocused = $state(false);
  let bodySaving = $state(false);
  let bodyRefused = $state<InspectorRefusedState | null>(null);
  let lastTargetKey = '';
  let lastSnap: TargetSnap | null = null;
  let lastRemapVersion = storyboardStore.heldDraftVersion;
  let syncVersion = $state(0);
  let saveGen = 0;
  let labelTimer: ReturnType<typeof setTimeout> | null = null;
  let bodyTimer: ReturnType<typeof setTimeout> | null = null;
  let pendingLabel: PendingLabelSnap | null = null;
  let pendingBody: PendingBodySnap | null = null;
  let dragging = $state(false);

  onDestroy(() => {
    const labelSnap = labelTimer ? pendingLabel : null;
    const bodySnap = bodyTimer ? pendingBody : null;
    clearPendingTimers();
    flushInspectorOnDestroy({
      pendingLabel: labelSnap,
      pendingBody: bodySnap,
      lastSnap,
      bodyDraft,
      bodyBase,
      bodyBaseLabel,
      bodyRefused,
    });
  });

  function clearPendingTimers() {
    if (labelTimer) {
      clearTimeout(labelTimer);
      labelTimer = null;
    }
    if (bodyTimer) {
      clearTimeout(bodyTimer);
      bodyTimer = null;
    }
    pendingLabel = null;
    pendingBody = null;
  }

  function resetDraftState(clearCurrent = true) {
    clearPendingTimers();
    saveGen += 1;
    if (clearCurrent && lastSnap) {
      storyboardStore.deleteHeldDraft(lastSnap.docId, lastSnap.blockIndex, lastSnap.blockKind);
    }
    bodyRefused = null;
    bodySaving = false;
    lastTargetKey = '';
    lastSnap = null;
    lastRemapVersion = storyboardStore.heldDraftVersion;
    syncVersion += 1;
  }

  function loadTargetDraft(
    curBlock: PageBlock | null,
    liveBody: string,
    liveLabel: string | null,
  ) {
    clearPendingTimers();
    saveGen += 1;
    bodySaving = false;
    const held =
      curBlock && curBlock.kind !== 'blank'
        ? storyboardStore.getHeldDraft(docId, curBlock.index, curBlock.kind)
        : undefined;
    if (held && curBlock && curBlock.kind !== 'blank') {
      bodyDraft = held.draft;
      bodyBase = held.base;
      bodyBaseLabel = held.baseLabel;
      bodyRefused = liveBody !== held.base || liveLabel !== held.baseLabel ? 'changed' : held.refused;
      return;
    }
    bodyRefused = null;
    bodyDraft = liveBody;
    bodyBase = liveBody;
    bodyBaseLabel = liveLabel;
  }

  function syncInPlaceDraft(
    curBlock: PageBlock | null,
    liveBody: string,
    liveLabel: string | null,
  ) {
    if (!bodyFocused && !bodySaving && !bodyRefused) {
      bodyDraft = liveBody;
      bodyBase = liveBody;
      bodyBaseLabel = liveLabel;
      return;
    }
    const hasUnsaved = bodyRefused !== null || bodyDraft.trimEnd() !== bodyBase.trimEnd();
    if (!curBlock || curBlock.kind === 'blank' || !hasUnsaved || liveLabel === bodyBaseLabel) {
      return;
    }
    const existing = lastSnap
      ? storyboardStore.getHeldDraft(lastSnap.docId, lastSnap.blockIndex, lastSnap.blockKind)
      : undefined;
    bodyRefused = 'changed';
    stashInspectorDraft(
      lastSnap,
      bodyDraft,
      bodyBase,
      bodyBaseLabel,
      existing?.refused ?? 'changed',
    );
  }

  function handleTargetSync(
    switched: boolean,
    remapped: boolean,
    prevSnap: TargetSnap | null,
    curBlock: PageBlock | null,
    liveBody: string,
    liveLabel: string | null,
  ) {
    if (switched || remapped || !labelFocused) labelDraft = liveLabel ?? '';
    if (!switched && !remapped) {
      syncInPlaceDraft(curBlock, liveBody, liveLabel);
      return;
    }
    const hasUnsaved = bodyRefused !== null || bodyDraft.trimEnd() !== bodyBase.trimEnd();
    if (switched && !remapped && prevSnap && hasUnsaved) {
      stashInspectorDraft(prevSnap, bodyDraft, bodyBase, bodyBaseLabel, bodyRefused ?? 'changed');
    }
    loadTargetDraft(curBlock, liveBody, liveLabel);
  }

  $effect(() => {
    void syncVersion;
    const remapVer = storyboardStore.heldDraftVersion;
    const remapped = remapVer !== lastRemapVersion;
    lastRemapVersion = remapVer;
    const targetKey = `${docId}:${block?.index ?? -1}:${block?.kind ?? ''}`;
    const prevSnap = lastSnap;
    const switched = targetKey !== lastTargetKey;
    lastTargetKey = targetKey;
    lastSnap = block
      ? { session: project.session, docId, blockIndex: block.index, blockKind: block.kind }
      : null;
    const liveBody = block ? extractBlockBodyText(body, block, '\n') : '';
    const liveLabel = block?.label ?? null;
    handleTargetSync(switched, remapped, prevSnap, block, liveBody, liveLabel);
  });

  const blockedReason = $derived(block ? blockMutationBlocked(parsed, [block.index]) : null);

  const roughIsSketch = $derived(Boolean(block?.rough && storyboardStore.isSketchPath(block.rough.path)));
  const roughHasFile = $derived(Boolean(block?.rough && storyboardStore.hasRough(docPath, block.rough.path)));
  const roughSrc = $derived(
    block?.rough ? storyboardStore.roughImageSrc(docPath, block.rough.path) : null,
  );
  const roughMissing = $derived(Boolean(block?.rough && !roughHasFile));
  const canMerge = $derived(
    Boolean(
      block &&
        block.kind === 'page' &&
        parsed.blocks[block.index + 1]?.kind === 'page',
    ),
  );

  function runEdit(
    fn: (state: import('@codemirror/state').EditorState) => import('@codemirror/state').TransactionSpec | null,
    targetIndices?: number[],
  ) {
    return runInspectorEdit(docId, parsed, targetIndices ?? (block ? [block.index] : []), fn);
  }

  function scheduleLabelSave() {
    if (labelTimer) clearTimeout(labelTimer);
    pendingLabel = block
      ? {
          session: project.session,
          docId,
          blockIndex: block.index,
          blockKind: block.kind,
          blockLabel: block.label ?? null,
          labelDraft,
        }
      : null;
    labelTimer = setTimeout(() => {
      labelTimer = null;
      pendingLabel = null;
      saveLabel();
    }, 250);
  }

  function scheduleBodySave() {
    if (bodyTimer) clearTimeout(bodyTimer);
    pendingBody =
      block && block.kind !== 'blank'
        ? {
            session: project.session,
            docId,
            blockIndex: block.index,
            blockKind: block.kind,
            baseLabel: bodyBaseLabel,
            bodyDraft,
            bodyBase,
          }
        : null;
    bodyTimer = setTimeout(() => {
      bodyTimer = null;
      pendingBody = null;
      void saveBody();
    }, 250);
  }

  function saveLabel() {
    pendingLabel = null;
    if (!block) return;
    const expectedLabel = block.label ?? null;
    const nextLabel = labelDraft.trim() || null;
    if (nextLabel === expectedLabel) return;
    const snapDocId = docId;
    const snapIdx = block.index;
    const snapKind = block.kind;
    let outcome: UpdateBlockOutcome | null = null;
    void runEdit((state) =>
      buildUpdateBlockSpec(state, snapIdx, {
        label: labelDraft,
        expectedLabel,
        onOutcome: (o, _savedBody, savedLabel) => {
          outcome = o;
          if (o === 'applied') {
            const canonicalLabel = savedLabel !== undefined ? savedLabel : nextLabel;
            if (
              lastSnap &&
              lastSnap.docId === snapDocId &&
              lastSnap.blockIndex === snapIdx &&
              lastSnap.blockKind === snapKind &&
              bodyBaseLabel === expectedLabel
            ) {
              bodyBaseLabel = canonicalLabel;
            }
            storyboardStore.updateHeldDraftLabel(
              snapDocId,
              snapIdx,
              snapKind,
              expectedLabel,
              canonicalLabel,
            );
          }
        },
      }),
    ).then((ok) => {
      if (!ok && outcome === 'invalid') {
        ui.toast(t('storyboard.errBodyUnclosed'), 'warn');
      }
    });
  }

  function toggleReveal() {
    if (!block) return;
    void runEdit((state) =>
      buildUpdateBlockSpec(state, block.index, { hasReveal: !block.has_reveal }),
    );
  }

  async function saveBody() {
    pendingBody = null;
    if (!block || block.kind === 'blank') return;
    const snap: TargetSnap = {
      session: project.session,
      docId,
      blockIndex: block.index,
      blockKind: block.kind,
    };
    const live = extractBlockBodyText(body, block, '\n');
    const liveLabel = block.label ?? null;
    const draft = bodyDraft;
    const expectedBase = bodyBase;
    const expectedBaseLabel = bodyBaseLabel;
    const check = evaluateBodyPrecheck({ bodyRefused, draft, expectedBase, expectedBaseLabel, live, liveLabel });
    if (check.action === 'sync_live') {
      storyboardStore.deleteHeldDraft(snap.docId, snap.blockIndex, snap.blockKind);
      bodyDraft = live;
      bodyBase = live;
      bodyBaseLabel = liveLabel;
      return;
    }
    if (check.action === 'clear') {
      storyboardStore.deleteHeldDraft(snap.docId, snap.blockIndex, snap.blockKind);
      bodyRefused = null;
      return;
    }
    if (check.action === 'refuse') {
      bodyRefused = check.reason;
      stashInspectorDraft(snap, draft, expectedBase, expectedBaseLabel, check.reason);
      return;
    }
    const gen = ++saveGen;
    let outcome: UpdateBlockOutcome | null = null;
    let savedBody: string | undefined;
    bodySaving = true;
    try {
      const ok = await runEdit((state) =>
        buildUpdateBlockSpec(state, snap.blockIndex, {
          bodyText: draft,
          expectedBodyText: expectedBase,
          expectedLabel: expectedBaseLabel,
          onOutcome: (o, nextBody) => {
            outcome = o;
            savedBody = nextBody;
            if (o === 'applied' || o === 'noop') {
              storyboardStore.deleteHeldDraft(snap.docId, snap.blockIndex, snap.blockKind);
              if (gen === saveGen) {
                bodyRefused = null;
                bodyBase = nextBody ?? draft.trimEnd();
                bodyBaseLabel = liveLabel;
              }
            }
          },
        }),
      );
      if (gen !== saveGen) return;
      if (ok || outcome === 'noop') {
        storyboardStore.deleteHeldDraft(snap.docId, snap.blockIndex, snap.blockKind);
        bodyRefused = null;
        bodyBase = savedBody ?? draft.trimEnd();
        bodyBaseLabel = liveLabel;
      } else {
        const refused = outcomeToRefused(outcome);
        bodyRefused = refused;
        stashInspectorDraft(snap, draft, expectedBase, expectedBaseLabel, refused);
      }
    } finally {
      if (gen === saveGen) bodySaving = false;
    }
  }

  function reloadBodyDraft() {
    if (bodyTimer) {
      clearTimeout(bodyTimer);
      bodyTimer = null;
    }
    pendingBody = null;
    saveGen += 1;
    if (lastSnap) {
      storyboardStore.deleteHeldDraft(lastSnap.docId, lastSnap.blockIndex, lastSnap.blockKind);
    }
    const live = block ? extractBlockBodyText(body, block, '\n') : '';
    bodyDraft = live;
    bodyBase = live;
    bodyBaseLabel = block?.label ?? null;
    bodyRefused = null;
    bodySaving = false;
  }

  function addPanel() {
    if (!block) return;
    const next = bodyDraft.trim().length ? `${bodyDraft.trimEnd()}\n\n### Panel\n` : '### Panel\n';
    bodyDraft = next;
    void saveBody();
  }

  async function pickRough() {
    if (!block) return;
    const picked = await open({
      multiple: false,
      filters: [{ name: 'Images', extensions: ['png', 'jpg', 'jpeg', 'webp', 'gif', 'bmp', 'tif', 'tiff'] }],
    });
    if (typeof picked === 'string' && picked) {
      await storyboardStore.attachRoughFromPath(docId, block.index, picked);
    }
  }

  function onDrop(e: DragEvent) {
    e.preventDefault();
    dragging = false;
    if (!block || block.kind === 'blank') return;
    const files = e.dataTransfer?.files;
    if (files?.length) void storyboardStore.attachRoughFiles(docId, block.index, files);
  }

  async function runPreservingShift(
    edit: () => Promise<boolean>,
    remap: (i: number) => number | null,
    nextIdx: number,
  ) {
    const snap = lastSnap;
    const hadDraft = bodyRefused !== null || bodyDraft.trimEnd() !== bodyBase.trimEnd();
    const draft = bodyDraft;
    const base = bodyBase;
    const baseLabel = bodyBaseLabel;
    const refused = bodyRefused ?? 'changed';
    if (await edit()) {
      if (snap && hadDraft) stashInspectorDraft(snap, draft, base, baseLabel, refused);
      storyboardStore.remapHeldDrafts(docId, remap);
      resetDraftState(false);
      onselect(nextIdx);
    }
  }

  async function moveBlock(delta: -1 | 1) {
    if (!block) return;
    const from = block.index;
    const target = from + delta;
    if (target < 0 || target >= parsed.blocks.length) return;
    await runPreservingShift(
      () => runEdit((state) => buildReorderBlockSpec(state, from, target), [from, target]),
      (i) => remapReorderIndex(i, from, target),
      target,
    );
  }

  async function insertBlankBefore() {
    if (!block) return;
    const idx = block.index;
    await runPreservingShift(
      () => runEdit((state) => buildAddBlockSpec(state, 'blank', idx, true)),
      (i) => (i >= idx ? i + 1 : i),
      idx + 1,
    );
  }

  function hasPreservedPriorConflict(a: PageBlock, b: PageBlock): boolean {
    const check = (blk: PageBlock): boolean => {
      const active = blk.rough?.path ?? null;
      const lead = blk.prior_rough_leading?.path ?? null;
      const trail = blk.prior_rough_trailing?.path ?? null;
      return Boolean((lead && lead !== active) || (trail && trail !== active));
    };
    return check(a) || check(b);
  }

  async function executeMergeSpread(idx: number, a: PageBlock, b: PageBlock) {
    const aPath = a.rough?.path ?? null;
    const bPath = b.rough?.path ?? null;
    const aIsSketch = Boolean(aPath && isSketchPath(aPath));
    const bIsSketch = Boolean(bPath && isSketchPath(bPath));
    const aIsRaster = Boolean(aPath && !aIsSketch);
    const bIsRaster = Boolean(bPath && !bIsSketch);

    let seededRoughLink: string | null = null;
    if ((aIsSketch || bIsSketch) && !aIsRaster && !bIsRaster) {
      const leadRel = aPath ? resolveAsset(docPath, aPath) : null;
      const trailRel = bPath ? resolveAsset(docPath, bPath) : null;
      try {
        const created = await ipc.storyboardSketchCreate(
          'spread',
          aspectForFormat(format),
          null,
          {
            leading: leadRel && isValidSketchRelPath(leadRel) ? leadRel : null,
            trailing: trailRel && isValidSketchRelPath(trailRel) ? trailRel : null,
            is_rtl: format === 'manga',
          },
          null,
        );
        seededRoughLink = toRelativeRoughLink(docPath, created.rel_path);
        storyboardStore.updateSketchPreview(created.rel_path, created.rev_hash, created.sketch);
      } catch (e) {
        ui.report(e);
        return;
      }
    }

    const ok = await runEdit(
      (state) =>
        buildMergeSpreadSpec(state, idx, {
          roughPath: seededRoughLink,
          expectedLeadRough: aPath,
          expectedTrailRough: bPath,
        }),
      [idx, idx + 1],
    );
    if (ok) {
      storyboardStore.remapHeldDrafts(docId, (i) =>
        i === idx || i === idx + 1 ? null : i > idx + 1 ? i - 1 : i,
      );
      resetDraftState(false);
      onselect(idx);
      if (seededRoughLink) void storyboardStore.refreshRoughs();
    }
  }

  async function mergeSpread() {
    if (!block) return;
    const idx = block.index;
    const nextBlock = parsed.blocks[idx + 1];
    if (!nextBlock) return;
    if (
      bodyRefused !== null ||
      Boolean(storyboardStore.getHeldDraft(docId, idx + 1, nextBlock.kind))
    ) {
      ui.toast(t('storyboard.errBodySaveBlocked'), 'warn');
      return;
    }
    if (hasPreservedPriorConflict(block, nextBlock)) {
      const a = block;
      const b = nextBlock;
      ui.confirm = {
        title: t('storyboard.mergePriorWarnTitle'),
        items: [],
        more: 0,
        note: t('storyboard.mergePriorWarnNote'),
        ok: t('storyboard.mergeSpread'),
        tone: 'danger',
        run: () => void executeMergeSpread(idx, a, b),
      };
      return;
    }
    await executeMergeSpread(idx, block, nextBlock);
  }

  async function readSketchUnderlayLink(rawRoughPath: string | null): Promise<string | null> {
    if (!rawRoughPath || !isSketchPath(rawRoughPath)) return null;
    const resolved = resolveAsset(docPath, rawRoughPath);
    if (!resolved || !isValidSketchRelPath(resolved)) return null;
    try {
      const outcome = await ipc.storyboardSketchRead(resolved);
      if (outcome.status === 'loaded' && outcome.sketch.underlay) {
        return toRelativeRoughLink(docPath, `_assets/roughs/${outcome.sketch.underlay}`);
      }
    } catch {
    }
    return null;
  }

  async function splitSpread() {
    if (!block) return;
    if (bodyRefused !== null) {
      ui.toast(t('storyboard.errBodySaveBlocked'), 'warn');
      return;
    }
    const idx = block.index;
    const { p1Rough, p2Rough } = resolveSplitRoughs(block);
    const [p1Underlay, p2Underlay] = await Promise.all([
      readSketchUnderlayLink(p1Rough),
      readSketchUnderlayLink(p2Rough),
    ]);
    if (await runEdit((state) => buildSplitSpreadSpec(state, idx, { p1Underlay, p2Underlay }))) {
      storyboardStore.remapHeldDrafts(docId, (i) => (i === idx ? null : i > idx ? i + 1 : i));
      resetDraftState(false);
      onselect(idx);
    }
  }

  async function deletePage() {
    if (!block) return;
    const idx = block.index;
    const nextIdx = parsed.blocks.length <= 1 ? null : Math.max(0, Math.min(idx, parsed.blocks.length - 2));
    if (await runEdit((state) => buildDeleteBlockSpec(state, idx))) {
      storyboardStore.remapHeldDrafts(docId, (i) => (i === idx ? null : i > idx ? i - 1 : i));
      resetDraftState(false);
      onselect(nextIdx);
    }
  }
</script>

<aside class="sb-insp" aria-label={t('storyboard.selected')} data-testid="storyboard-inspector">
  {#if !block}
    <p class="empty-msg">{t('storyboard.selectPrompt')}</p>
  {:else}
    <div class="insp-head">
      <div>
        <div class="insp-kicker">{t('storyboard.selected')}</div>
        <h2 class="insp-title">{folioLabel}</h2>
      </div>
      <div class="move-btns">
        <button
          type="button"
          class="icon-btn"
          aria-label={t('storyboard.moveUp')}
          disabled={block.index === 0}
          data-testid="inspector-move-up"
          onclick={() => void moveBlock(-1)}
        >↑</button>
        <button
          type="button"
          class="icon-btn"
          aria-label={t('storyboard.moveDown')}
          disabled={block.index >= parsed.blocks.length - 1}
          data-testid="inspector-move-down"
          onclick={() => void moveBlock(1)}
        >↓</button>
      </div>
    </div>

    <div class="field">
      <label for="sb-page-label">{t('storyboard.pageLabel')}</label>
      <input
        id="sb-page-label"
        type="text"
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
    </div>

    {#if block.kind !== 'blank'}
      <label class="check-row">
        <input
          type="checkbox"
          checked={block.has_reveal}
          data-testid="inspector-reveal-toggle"
          onchange={toggleReveal}
        />
        <span>{t('storyboard.revealToggle')}</span>
      </label>

      <div
        class="rough-zone"
        class:is-drag={dragging}
        data-storyboard-drop
        data-testid="inspector-rough-drop"
        role="region"
        aria-label={t('storyboard.attachRough')}
        ondragover={(e) => { e.preventDefault(); dragging = true; }}
        ondragleave={() => (dragging = false)}
        ondrop={onDrop}
      >
        {#if roughIsSketch && roughHasFile && block.rough}
          <SketchThumb {docPath} rawPath={block.rough.path} alt={folioLabel} maxHeight="220px" testid="inspector-sketch-thumb" />
        {:else if roughSrc}
          <img class="rough-preview" src={roughSrc} alt={folioLabel} />
        {:else if roughMissing}
          <div class="missing-box" data-testid="inspector-rough-missing">
            <strong>{t('storyboard.missingRough')}</strong>
            <span>{t('storyboard.missingRoughHint')}</span>
          </div>
        {:else}
          <div class="drop-hint">{t('storyboard.dropRoughHint')}</div>
        {/if}

        <div class="rough-btns">
          {#if sketchEnabled}
            <button
              type="button"
              class="btn"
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
            >{roughIsSketch ? t('storyboard.editSketch') : t('storyboard.sketch')}</button>
          {/if}
          <button type="button" class="btn" data-testid="inspector-attach-rough" onclick={() => void pickRough()}>
            {block.rough ? t('storyboard.replaceRough') : t('storyboard.attachRough')}
          </button>
          {#if block.rough}
            <button
              type="button"
              class="btn"
              data-testid="inspector-remove-rough"
              onclick={() => void storyboardStore.removeRough(docId, block.index)}
            >{t('storyboard.removeRough')}</button>
          {/if}
        </div>
      </div>

      <div class="field">
        <div class="panels-head">
          <label for="sb-panels-body">{t('storyboard.panels')}</label>
          <button
            type="button"
            class="mini-btn"
            data-testid="inspector-add-panel"
            disabled={blockedReason !== null}
            onclick={addPanel}
          >
            {t('storyboard.addPanel')}
          </button>
        </div>
        <textarea
          id="sb-panels-body"
          rows="8"
          data-testid="inspector-panels-body"
          placeholder={t('storyboard.panelPlaceholder')}
          readonly={blockedReason !== null}
          bind:value={bodyDraft}
          onfocus={() => (bodyFocused = true)}
          oninput={scheduleBodySave}
          onblur={() => {
            bodyFocused = false;
            if (bodyTimer) { clearTimeout(bodyTimer); bodyTimer = null; }
            void saveBody();
          }}
        ></textarea>
        {#if blockedReason}
          <p class="body-err" role="alert" data-testid="inspector-body-blocked">
            {blockedReason === 'conflict'
              ? t('storyboard.conflictNotice')
              : blockedReason === 'unterminated'
                ? t('storyboard.unterminatedCommentNotice')
                : t('storyboard.criticBoundaryNotice')}
          </p>
        {:else if bodyRefused}
          <div class="body-err" role="alert" data-testid="inspector-body-error">
            <span>
              {bodyRefused === 'block_header'
                ? t('storyboard.errBodyBlockHeader')
                : bodyRefused === 'unclosed_block'
                  ? t('storyboard.errBodyUnclosed')
                  : bodyRefused === 'changed'
                    ? t('storyboard.errBodyChanged')
                    : t('storyboard.errBodySaveBlocked')}
            </span>
            {#if bodyRefused === 'changed'}
              <button
                type="button"
                class="mini-btn"
                data-testid="inspector-body-reload"
                onclick={reloadBodyDraft}
              >{t('storyboard.reloadDraft')}</button>
            {/if}
          </div>
        {/if}
      </div>
    {/if}

    <div class="struct-actions">
      <button type="button" class="btn" data-testid="inspector-blank-before" onclick={() => void insertBlankBefore()}>
        {t('storyboard.blankBefore')}
      </button>
      {#if canMerge}
        <button type="button" class="btn" data-testid="inspector-merge-spread" onclick={() => void mergeSpread()}>
          {t('storyboard.mergeSpread')}
        </button>
      {/if}
      {#if block.kind === 'spread'}
        <button type="button" class="btn" data-testid="inspector-split-spread" onclick={() => void splitSpread()}>
          {t('storyboard.splitSpread')}
        </button>
      {/if}
      <button type="button" class="btn danger" data-testid="inspector-delete-page" onclick={() => void deletePage()}>
        {t('storyboard.deletePage')}
      </button>
    </div>
  {/if}
</aside>

<style>
  .sb-insp {
    width: 300px;
    flex-shrink: 0;
    border-left: 1px solid var(--line);
    background: var(--bg-raise);
    color: var(--ink);
    padding: 14px;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 12px;
    font-family: var(--sans);
    font-size: 0.82rem;
  }
  .empty-msg {
    color: var(--ink-3);
    margin: 0;
  }
  .insp-head {
    display: flex;
    justify-content: space-between;
    align-items: flex-start;
    gap: 8px;
  }
  .insp-kicker {
    font-size: 0.7rem;
    text-transform: uppercase;
    letter-spacing: 0.06em;
    color: var(--ink-3);
  }
  .insp-title {
    margin: 2px 0 0;
    font-size: 1rem;
  }
  .move-btns {
    display: flex;
    gap: 4px;
  }
  .icon-btn {
    border: 1px solid var(--line);
    border-radius: 5px;
    background: var(--bg);
    color: var(--ink);
    padding: 3px 8px;
    cursor: pointer;
  }
  .icon-btn:disabled {
    opacity: 0.4;
    cursor: default;
  }
  .field {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .field label {
    color: var(--ink-2);
    font-size: 0.75rem;
  }
  .field input,
  .field textarea {
    border: 1px solid var(--line);
    border-radius: 5px;
    background: var(--bg);
    color: var(--ink);
    padding: 6px 8px;
    font: inherit;
  }
  .field textarea {
    font-family: ui-monospace, monospace;
    font-size: 0.78rem;
    line-height: 1.45;
    resize: vertical;
  }
  .check-row {
    display: flex;
    align-items: center;
    gap: 8px;
    cursor: pointer;
  }
  .rough-zone {
    border: 1px dashed var(--line);
    border-radius: 6px;
    padding: 8px;
    display: flex;
    flex-direction: column;
    gap: 8px;
    background: var(--bg);
  }
  .rough-zone.is-drag {
    border-color: var(--akari);
  }
  .rough-preview {
    width: 100%;
    max-height: 220px;
    object-fit: contain;
    border-radius: 4px;
    background: var(--bg-drawer);
  }
  .missing-box {
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding: 8px;
    border: 1px solid var(--shu);
    border-radius: 4px;
    color: var(--shu);
    font-size: 0.76rem;
  }
  .drop-hint {
    color: var(--ink-3);
    text-align: center;
    padding: 16px 8px;
    font-size: 0.76rem;
  }
  .rough-btns {
    display: flex;
    gap: 6px;
    flex-wrap: wrap;
  }
  .panels-head {
    display: flex;
    justify-content: space-between;
    align-items: center;
  }
  .mini-btn,
  .btn {
    border: 1px solid var(--line);
    border-radius: 5px;
    background: var(--bg);
    color: var(--ink);
    padding: 5px 9px;
    cursor: pointer;
    font: inherit;
    font-size: 0.78rem;
  }
  .btn:hover,
  .mini-btn:hover {
    border-color: var(--akari);
  }
  .btn.danger {
    color: var(--shu);
  }
  .body-err {
    margin: 4px 0 0;
    color: var(--shu);
    font-size: 0.76rem;
    line-height: 1.35;
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 6px;
  }
  .struct-actions {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding-top: 8px;
    border-top: 1px solid var(--line);
  }
</style>
