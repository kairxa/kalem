<script lang="ts">
  import { onDestroy, tick } from 'svelte';
  import { redo, undo } from '@codemirror/commands';
  import { autosize } from '../../actions/autosize';
  import { editorView } from '../../editor/codemirror';
  import { t } from '../../i18n';
  import { shortcutsFor } from '../../platform';
  import { editorSession } from '../../stores/editorSession.svelte';
  import { project } from '../../stores/project.svelte';
  import { ui } from '../../stores/ui.svelte';
  import type { PageBlock, StoryboardDoc } from '../../storyboard/index';
  import { blockMutationBlocked } from '../../storyboard/mutations';
  import {
    buildAddPanelSpec,
    buildDeletePanelSpec,
    buildReorderPanelSpec,
    extractLeadingNotesText,
    extractPanelBodyText,
    panelTextIssue,
  } from '../../storyboard/mutationsPanel';
  import { issueMessageFor, panelDrafts, type PanelDraftKey } from '../../storyboard/panelDrafts.svelte';
  import { remapReorderIndex } from '../../storyboard/storeHelpers';

  let {
    docId,
    parsed,
    block,
    compact = false,
    oncommit,
    onopenscript,
  }: {
    docId: string;
    parsed: StoryboardDoc;
    block: PageBlock;
    compact?: boolean;
    oncommit?: () => void;
    onopenscript?: () => void;
  } = $props();

  let wrapEl = $state<HTMLDivElement>();
  let focusedKey = $state<PanelDraftKey | null>(null);

  const src = $derived.by(() => {
    void editorSession.docRev;
    return editorSession.bodyOf(docId) ?? '';
  });

  const blockedReason = $derived(blockMutationBlocked(parsed, [block.index]));
  const leadingLive = $derived(extractLeadingNotesText(src, parsed, block.index));
  const leadingDraft = $derived(panelDrafts.get(docId, block.index, block.kind, 'leading'));
  const showLeading = $derived(leadingLive.trim().length > 0 || leadingDraft !== undefined);

  onDestroy(() => {
    panelDrafts.clearCommitCallbacks(docId);
    void panelDrafts.flushDoc(docId);
  });

  function liveTextFor(panelKey: PanelDraftKey): string {
    return panelKey === 'leading'
      ? leadingLive
      : extractPanelBodyText(src, parsed, block.index, panelKey);
  }

  function valueFor(panelKey: PanelDraftKey): string {
    void panelDrafts.forceSyncRev;
    const held = panelDrafts.get(docId, block.index, block.kind, panelKey);
    return held ? held.draft : liveTextFor(panelKey);
  }

  function handleInput(panelKey: PanelDraftKey, nextVal: string): void {
    panelDrafts.edit({
      docId,
      block,
      panelKey,
      baseBody: liveTextFor(panelKey),
      draft: nextVal,
      onCommit: oncommit,
    });
  }

  function handleFocus(panelKey: PanelDraftKey): void {
    focusedKey = panelKey;
    panelDrafts.setFocused(docId, block.index, block.kind, panelKey);
  }

  function handleBlur(panelKey: PanelDraftKey): void {
    if (focusedKey === panelKey) focusedKey = null;
    void panelDrafts.blur(docId, block.index, block.kind, panelKey);
  }

  async function focusPanelCard(panelIdx: number): Promise<void> {
    await tick();
    const ta = wrapEl?.querySelector<HTMLTextAreaElement>(`[data-testid="panel-textarea-${panelIdx}"]`);
    if (ta) {
      ta.focus();
      ta.setSelectionRange(ta.value.length, ta.value.length);
    }
  }

  async function runStructEdit(
    fn: (state: import('@codemirror/state').EditorState) => import('@codemirror/state').TransactionSpec | null,
  ): Promise<boolean> {
    if (blockedReason) return false;
    if (!(await panelDrafts.flushDoc(docId))) {
      const unresolved = panelDrafts.firstUnresolved(docId, block.index);
      if (unresolved) panelDrafts.toastUnresolved(unresolved);
      return false;
    }
    const expected = project.session;
    const ok = await editorSession.edit(docId, fn, () => project.session === expected);
    if (ok) oncommit?.();
    return ok;
  }

  async function addPanel(): Promise<void> {
    const nextIdx = block.panels.length;
    if (await runStructEdit((state) => buildAddPanelSpec(state, block.index))) {
      await focusPanelCard(nextIdx);
    }
  }

  async function runCmHistory(dir: 'undo' | 'redo', activeEl?: HTMLTextAreaElement | null): Promise<void> {
    const view = editorView();
    if (!view || editorSession.activeId !== docId) return;
    const selPos = activeEl ? activeEl.selectionStart : null;
    if (dir === 'undo') undo(view);
    else redo(view);
    panelDrafts.bumpForceSync();
    await tick();
    if (activeEl?.isConnected && selPos !== null) {
      const clamped = Math.min(selPos, activeEl.value.length);
      activeEl.setSelectionRange(clamped, clamped);
    }
  }

  async function deletePanel(panelIdx: number): Promise<void> {
    const hadText = valueFor(panelIdx).trim().length > 0;
    const prevCount = block.panels.length;
    const ok = await runStructEdit((state) => buildDeletePanelSpec(state, block.index, panelIdx));
    if (!ok) return;
    panelDrafts.remapPanels(docId, block.index, block.kind, (i) =>
      i === panelIdx ? null : i > panelIdx ? i - 1 : i,
    );
    const neighbor = Math.min(panelIdx, prevCount - 2);
    if (neighbor >= 0) await focusPanelCard(neighbor);
    if (hadText) {
      ui.toast(t('storyboard.panelRemoved'), 'info', {
        action: {
          label: t('storyboard.undoLayout'),
          run: () => void runCmHistory('undo'),
        },
      });
    }
  }

  async function movePanel(fromIdx: number, delta: -1 | 1): Promise<void> {
    const toIdx = fromIdx + delta;
    if (toIdx < 0 || toIdx >= block.panels.length) return;
    if (await runStructEdit((state) => buildReorderPanelSpec(state, block.index, fromIdx, toIdx))) {
      panelDrafts.remapPanels(docId, block.index, block.kind, (i) => remapReorderIndex(i, fromIdx, toIdx));
      await focusPanelCard(toIdx);
    }
  }

  async function handleHistoryKey(
    panelKey: PanelDraftKey,
    dir: 'undo' | 'redo',
    ta: HTMLTextAreaElement,
  ): Promise<void> {
    const entry = panelDrafts.get(docId, block.index, block.kind, panelKey);
    if (entry?.stale) return;
    const tailSlot =
      block.index === parsed.blocks.length - 1 &&
      (panelKey === 'leading' ? block.panels.length === 0 : panelKey === block.panels.length - 1);
    if (entry && panelTextIssue(entry.draft, tailSlot) !== null) {
      if (dir === 'undo') panelDrafts.useLatest(docId, block.index, block.kind, panelKey);
      return;
    }
    if (entry?.dirty) {
      if (!(await panelDrafts.flushOne(docId, block.index, block.kind, panelKey))) return;
    }
    if (panelDrafts.get(docId, block.index, block.kind, panelKey)) {
      panelDrafts.useLatest(docId, block.index, block.kind, panelKey);
    }
    await runCmHistory(dir, ta);
  }

  async function handleKeydown(panelKey: PanelDraftKey, e: KeyboardEvent): Promise<void> {
    const mod = e.metaKey || e.ctrlKey;
    const key = e.key.toLowerCase();
    if (mod && key === 'enter') {
      e.preventDefault();
      e.stopPropagation();
      await addPanel();
      return;
    }
    if (mod && (key === 'z' || key === 'y')) {
      e.preventDefault();
      e.stopPropagation();
      const dir: 'undo' | 'redo' = key === 'y' || e.shiftKey ? 'redo' : 'undo';
      await handleHistoryKey(panelKey, dir, e.currentTarget as HTMLTextAreaElement);
    }
  }

  async function copyLostDraft(text: string): Promise<void> {
    try {
      await navigator.clipboard.writeText(text);
      ui.toast(t('storyboard.sheetCopied'), 'info');
    } catch {
      ui.toast(t('storyboard.errBodyChanged'), 'warn');
    }
  }

  function blockedMessage(): string {
    if (blockedReason === 'conflict') return t('storyboard.conflictNotice');
    if (blockedReason === 'unterminated') return t('storyboard.unterminatedCommentNotice');
    return t('storyboard.criticBoundaryNotice');
  }
</script>

<div class="pn-wrap" class:is-compact={compact} class:is-blocked={blockedReason !== null} bind:this={wrapEl} data-testid="panel-notes-editor">
  {#if showLeading}
    {@const entry = leadingDraft}
    <div class="pn-card is-leading" class:is-stale={entry?.stale} data-testid="panel-page-notes">
      {#if entry?.stale}
        <div class="pn-stale" data-testid="panel-stale-banner-leading">
          <span class="stale-dot" aria-hidden="true"></span>
          <span class="stale-msg">{t('storyboard.panelChangedElsewhere')}</span>
          <div class="stale-acts">
            {#if entry.anchorLost}
              <button type="button" class="stale-btn" onclick={() => void copyLostDraft(entry.draft)}>{t('storyboard.copyMyText')}</button>
            {:else}
              <button type="button" class="stale-btn primary" onclick={() => void panelDrafts.keepMine(docId, block.index, block.kind, 'leading', oncommit)}>{t('storyboard.keepMine')}</button>
            {/if}
            <button type="button" class="stale-btn" onclick={() => panelDrafts.useLatest(docId, block.index, block.kind, 'leading')}>{t('storyboard.useLatest')}</button>
          </div>
        </div>
      {/if}
      <div class="pn-head">
        <span class="pn-title">{t('storyboard.pageNotes')}</span>
      </div>
      <textarea
        class="pn-ta"
        rows="1"
        spellcheck="true"
        disabled={blockedReason !== null}
        aria-label={t('storyboard.pageNotes')}
        data-testid="panel-textarea-leading"
        value={valueFor('leading')}
        use:autosize={valueFor('leading')}
        onfocus={() => handleFocus('leading')}
        oninput={(e) => handleInput('leading', (e.currentTarget as HTMLTextAreaElement).value)}
        onblur={() => handleBlur('leading')}
        onkeydown={(e) => void handleKeydown('leading', e)}
      ></textarea>
      {#if entry?.invalidReason && !entry.stale}
        <p class="pn-invalid" data-testid="panel-invalid-leading">{issueMessageFor(entry.invalidReason)}</p>
      {/if}
    </div>
  {/if}

  {#each block.panels as panel, pIdx (pIdx)}
    {@const entry = panelDrafts.get(docId, block.index, block.kind, pIdx)}
    {@const heading = panel.label
      ? t('storyboard.panelHeadingNamed', { n: pIdx + 1, label: panel.label })
      : t('storyboard.panelHeading', { n: pIdx + 1 })}
    {@const val = valueFor(pIdx)}
    <div
      class="pn-card"
      class:is-stale={entry?.stale}
      class:is-focused={focusedKey === pIdx}
      data-testid={`panel-card-${pIdx}`}
    >
      {#if entry?.stale}
        <div class="pn-stale" data-testid={`panel-stale-banner-${pIdx}`}>
          <span class="stale-dot" aria-hidden="true"></span>
          <span class="stale-msg">{t('storyboard.panelChangedElsewhere')}</span>
          <div class="stale-acts">
            {#if entry.anchorLost}
              <button
                type="button"
                class="stale-btn"
                data-testid={`panel-copy-mine-${pIdx}`}
                onclick={() => void copyLostDraft(entry.draft)}
              >{t('storyboard.copyMyText')}</button>
            {:else}
              <button
                type="button"
                class="stale-btn primary"
                data-testid={`panel-keep-mine-${pIdx}`}
                onclick={() => void panelDrafts.keepMine(docId, block.index, block.kind, pIdx, oncommit)}
              >{t('storyboard.keepMine')}</button>
            {/if}
            <button
              type="button"
              class="stale-btn"
              data-testid={`panel-use-latest-${pIdx}`}
              onclick={() => panelDrafts.useLatest(docId, block.index, block.kind, pIdx)}
            >{t('storyboard.useLatest')}</button>
          </div>
        </div>
      {/if}

      <div class="pn-head">
        <span class="pn-title">{heading}</span>
        {#if !entry?.stale && blockedReason === null}
          <div class="pn-acts">
            <button
              type="button"
              class="pn-act"
              aria-label={t('storyboard.movePanelUp')}
              title={t('storyboard.movePanelUp')}
              disabled={pIdx === 0}
              data-testid={`panel-move-up-${pIdx}`}
              onclick={() => void movePanel(pIdx, -1)}
            >↑</button>
            <button
              type="button"
              class="pn-act"
              aria-label={t('storyboard.movePanelDown')}
              title={t('storyboard.movePanelDown')}
              disabled={pIdx >= block.panels.length - 1}
              data-testid={`panel-move-down-${pIdx}`}
              onclick={() => void movePanel(pIdx, 1)}
            >↓</button>
            <button
              type="button"
              class="pn-act danger"
              aria-label={t('storyboard.deletePanel')}
              title={t('storyboard.deletePanel')}
              data-testid={`panel-delete-${pIdx}`}
              onclick={() => void deletePanel(pIdx)}
            >×</button>
          </div>
        {/if}
      </div>

      <textarea
        class="pn-ta"
        rows="1"
        spellcheck="true"
        disabled={blockedReason !== null}
        aria-label={heading}
        placeholder={t('storyboard.panelPlaceholder')}
        data-testid={`panel-textarea-${pIdx}`}
        value={val}
        use:autosize={val}
        onfocus={() => handleFocus(pIdx)}
        oninput={(e) => handleInput(pIdx, (e.currentTarget as HTMLTextAreaElement).value)}
        onblur={() => handleBlur(pIdx)}
        onkeydown={(e) => void handleKeydown(pIdx, e)}
      ></textarea>
      {#if entry?.invalidReason && !entry.stale}
        <p class="pn-invalid" data-testid={`panel-invalid-${pIdx}`}>{issueMessageFor(entry.invalidReason)}</p>
      {/if}
    </div>
  {/each}

  {#if blockedReason !== null}
    <div class="pn-blocked" data-testid="panel-blocked-banner">
      <span>{blockedMessage()}</span>
      {#if onopenscript}
        <button type="button" class="blocked-btn" onclick={onopenscript}>
          <span>{t('storyboard.sheetFull')}</span><span aria-hidden="true">→</span>
        </button>
      {/if}
    </div>
  {:else}
    <button
      type="button"
      class="pn-add"
      data-testid="inspector-add-panel"
      onclick={() => void addPanel()}
    >
      <span>{t('storyboard.addPanelFull')}</span>
      {#if !compact}
        <kbd aria-hidden="true">{shortcutsFor('Ctrl+Enter')}</kbd>
      {/if}
    </button>
  {/if}
</div>

<style>
  .pn-wrap {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .pn-wrap.is-blocked .pn-card {
    opacity: 0.55;
  }
  .pn-card {
    border: 1px solid var(--line);
    border-radius: 4px;
    background: var(--bg);
    padding: 9px 11px 10px;
    display: flex;
    flex-direction: column;
    gap: 6px;
    transition: border-color 0.12s ease, background-color 0.12s ease;
  }
  .pn-card.is-leading {
    border-style: dashed;
  }
  .pn-card:focus-within,
  .pn-card.is-focused {
    border-color: color-mix(in oklch, var(--akari) 55%, transparent);
    background: color-mix(in oklch, var(--bg-raise) 70%, var(--bg));
  }
  .pn-card.is-stale {
    border-color: color-mix(in oklch, var(--akari) 65%, transparent);
  }
  .pn-stale {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-wrap: wrap;
    padding-bottom: 6px;
    border-bottom: 1px solid var(--line);
    font-size: 0.74rem;
    color: var(--ink-2);
  }
  .stale-dot {
    width: 6px;
    height: 6px;
    border-radius: 999px;
    background: var(--akari);
    flex-shrink: 0;
  }
  .stale-msg {
    flex: 1 1 auto;
    min-width: 110px;
  }
  .stale-acts {
    display: inline-flex;
    gap: 4px;
  }
  .stale-btn {
    border: 1px solid var(--line);
    border-radius: var(--radius-sm);
    background: var(--bg-raise);
    color: var(--ink-2);
    padding: 2px 7px;
    font: inherit;
    font-size: 0.72rem;
    cursor: pointer;
  }
  .stale-btn.primary {
    border-color: color-mix(in oklch, var(--akari) 55%, transparent);
    color: var(--ink);
  }
  .stale-btn:hover {
    border-color: color-mix(in oklch, var(--akari) 55%, transparent);
    color: var(--ink);
  }
  .pn-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    min-height: 20px;
  }
  .pn-title {
    font-size: 0.72rem;
    font-weight: 600;
    color: var(--ink-3);
    letter-spacing: 0.02em;
  }
  .pn-card:focus-within .pn-title {
    color: var(--ink-2);
  }
  .pn-acts {
    display: inline-flex;
    align-items: center;
    gap: 2px;
    opacity: 0;
    transition: opacity 0.12s ease;
  }
  .pn-card:hover .pn-acts,
  .pn-card:focus-within .pn-acts {
    opacity: 1;
  }
  .pn-act {
    border: 1px solid transparent;
    border-radius: var(--radius-sm);
    background: transparent;
    color: var(--ink-3);
    width: 22px;
    height: 20px;
    padding: 0;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    font: inherit;
    font-size: 0.72rem;
    cursor: pointer;
  }
  .pn-act:hover:not(:disabled) {
    border-color: var(--line);
    background: var(--bg-raise);
    color: var(--ink);
  }
  .pn-act.danger:hover:not(:disabled) {
    color: var(--shu);
  }
  .pn-act:disabled {
    opacity: 0.3;
    cursor: default;
  }
  .pn-ta {
    width: 100%;
    border: 0;
    padding: 0;
    margin: 0;
    background: transparent;
    color: var(--ink);
    font-family: var(--sans);
    font-size: 0.85rem;
    line-height: 1.55;
    resize: none;
    overflow: hidden;
    outline: none;
    box-sizing: border-box;
  }
  .pn-ta::placeholder {
    color: var(--ink-3);
  }
  .pn-ta:disabled {
    cursor: default;
  }
  .pn-invalid {
    margin: 0;
    font-size: 0.72rem;
    color: var(--shu);
    line-height: 1.4;
  }
  .pn-add {
    border: 1px dashed var(--line);
    border-radius: var(--radius-btn);
    background: transparent;
    color: var(--ink-2);
    padding: 8px 10px;
    font: inherit;
    font-size: 0.78rem;
    cursor: pointer;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }
  .pn-wrap.is-compact .pn-add {
    justify-content: center;
  }
  .pn-add:hover {
    border-color: color-mix(in oklch, var(--akari) 55%, transparent);
    color: var(--ink);
  }
  .pn-add kbd {
    font-family: ui-monospace, monospace;
    font-size: 0.68rem;
    color: var(--ink-3);
    border: 1px solid var(--line);
    border-radius: var(--radius-sm);
    padding: 1px 5px;
  }
  .pn-blocked {
    border: 1px solid var(--shu);
    border-radius: 4px;
    padding: 9px 10px;
    color: var(--shu);
    font-size: 0.76rem;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
  }
  .blocked-btn {
    border: 1px solid var(--line);
    border-radius: var(--radius-btn);
    background: var(--bg);
    color: var(--ink);
    padding: 4px 8px;
    font: inherit;
    font-size: 0.74rem;
    cursor: pointer;
    display: inline-flex;
    align-items: center;
    gap: 4px;
    flex-shrink: 0;
  }
  .pn-add:focus-visible,
  .pn-act:focus-visible,
  .stale-btn:focus-visible,
  .blocked-btn:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 2px;
  }
</style>
