<script lang="ts">
  import { tick, untrack, type Component } from 'svelte';
  import { autosize } from '../actions/autosize';
  import { editorView } from '../editor/codemirror';
  import { addComment, cleanCommentText, setCommentText } from '../editor/comments';
  import { dialectOf } from '../editor/dialect/state';
  import { setNoteFocus } from '../editor/extensions/noteFocus';
  import { insertFootnote, setFootnoteText } from '../editor/footnotes';
  import { t, type MessageKey } from '../i18n';
  import { editorSession } from '../stores/editorSession.svelte';
  import { notes } from '../stores/notes.svelte';
  import { settings } from '../stores/settings.svelte';
  import { stats } from '../stores/stats.svelte';
  import { mobile } from './hooks.svelte';

  let { syncPill = null }: { syncPill?: Component | null } = $props();

  const SAVE_LABEL: Record<string, MessageKey> = {
    saved: 'save.saved',
    dirty: 'save.dirty',
    saving: 'save.saving',
    unsaved: 'save.unsaved',
  };

  const req = $derived(mobile.commentComposer);
  const active = $derived(editorSession.active);
  const isFootnote = $derived(req?.kind === 'footnote');
  const isLand = $derived(mobile.form === 'phone-land');
  const isTablet = $derived(mobile.form === 'tablet');
  const progressPct = $derived(Math.min(100, Math.round((stats.sessionProgress ?? 0) * 100)));
  let text = $state('');
  let errorMsg = $state('');
  let anchorMissing = $state(false);
  let cardEl = $state<HTMLElement>();
  let inputEl = $state<HTMLTextAreaElement>();
  let opener: HTMLElement | null = null;
  let leader = $state<
    | { mode: 'land'; x1: number; y1: number; w: number; h: number; elbow: boolean }
    | { mode: 'tablet'; x: number; y1: number; y2: number; w: number }
    | null
  >(null);

  const canSubmit = $derived.by(() => {
    if (!req || anchorMissing) return false;
    const clean = req.kind === 'comment' ? cleanCommentText(text).trim() : text.trim();
    return clean.length > 0;
  });

  const hasDraft = $derived(text.trim().length > 0);

  const saveText = $derived.by(() => {
    if (!active) return '';
    if (active.save === 'saved') return t('mobile.sceneSaved');
    return t(SAVE_LABEL[active.save]);
  });

  const WORD_CHAR = /(?![\p{Script=Han}\p{Script=Hiragana}\p{Script=Katakana}])[\p{L}\p{N}_]/u;

  function clipQuote(raw: string, max: number): string {
    const clean = raw.trim();
    if (clean.length <= max) return clean;
    const cut = clean.slice(0, max);
    const space = cut.lastIndexOf(' ');
    return `${(space > max * 0.5 ? cut.slice(0, space) : cut).trimEnd()}…`;
  }

  function hasValidEdges(doc: string, from: number, to: number, prefix?: string, suffix?: string): boolean {
    if (to <= from) return false;
    const leftChar = from > 0 ? doc[from - 1] : '';
    const origLeft = prefix && prefix.length > 0 ? prefix[prefix.length - 1] : '';
    if (WORD_CHAR.test(doc[from]) && leftChar && WORD_CHAR.test(leftChar) && leftChar !== origLeft) {
      return false;
    }
    const rightChar = to < doc.length ? doc[to] : '';
    const origRight = suffix && suffix.length > 0 ? suffix[0] : '';
    if (WORD_CHAR.test(doc[to - 1]) && rightChar && WORD_CHAR.test(rightChar) && rightChar !== origRight) {
      return false;
    }
    return true;
  }

  function matchesContext(doc: string, from: number, to: number, prefix?: string, suffix?: string): boolean {
    if (prefix && doc.slice(Math.max(0, from - prefix.length), from) !== prefix) return false;
    if (suffix && doc.slice(to, to + suffix.length) !== suffix) return false;
    return true;
  }

  function checkAnchor(current: NonNullable<typeof req>): { missing: boolean; from: number; to: number; quote: string } {
    const view = editorView();
    if (!view || !view.dom.isConnected) {
      return { missing: false, from: current.from, to: current.to, quote: current.quote };
    }
    const docText = view.state.doc.toString();
    const len = docText.length;
    const from = Math.max(0, Math.min(current.from, len));
    const to = Math.max(from, Math.min(current.to, len));
    const live = to > from ? docText.slice(from, to).trim() : '';
    const expected = current.quote.trim();
    if (
      to > from &&
      live.length > 0 &&
      (!expected || live === expected) &&
      hasValidEdges(docText, from, to, current.prefix, current.suffix)
    ) {
      return { missing: false, from, to, quote: live };
    }
    if (expected) {
      const lo = Math.max(0, Math.min(current.lo ?? current.from, len));
      const hi = Math.max(lo, Math.min(current.hi ?? current.to, len));
      const candidates: number[] = [];
      if (hi - lo >= expected.length) {
        let idx = docText.indexOf(expected, lo);
        while (idx !== -1 && idx + expected.length <= hi) {
          const end = idx + expected.length;
          if (
            hasValidEdges(docText, idx, end, current.prefix, current.suffix) &&
            matchesContext(docText, idx, end, current.prefix, current.suffix)
          ) {
            candidates.push(idx);
          }
          idx = docText.indexOf(expected, idx + 1);
        }
      }
      if (candidates.length === 1) {
        const found = candidates[0];
        return { missing: false, from: found, to: found + expected.length, quote: expected };
      }
    }
    return { missing: true, from, to, quote: current.quote };
  }

  function computeLeader(): void {
    if (!req || (!isLand && !isTablet) || !cardEl) {
      leader = null;
      return;
    }
    const view = editorView();
    if (!view || !view.dom.isConnected) {
      leader = null;
      return;
    }
    const pos = Math.max(0, Math.min(req.from, view.state.doc.length));
    const coords = view.coordsAtPos(pos);
    const cardRect = cardEl.getBoundingClientRect();
    const proseRect = view.contentDOM.getBoundingClientRect();
    if (!coords || cardRect.width <= 0) {
      leader = null;
      return;
    }
    const anchorY = Math.round((coords.top + coords.bottom) / 2);
    if (anchorY < 16 || anchorY > window.innerHeight - 16) {
      leader = null;
      return;
    }
    if (isTablet) {
      if (coords.bottom >= Math.round(cardRect.top) - 6) {
        leader = null;
        return;
      }
      const x = Math.max(10, Math.round(proseRect.left - 12));
      const targetY = Math.round(cardRect.top + Math.min(40, cardRect.height * 0.25));
      const w = Math.max(12, Math.round(cardRect.left - x));
      leader = { mode: 'tablet', x, y1: anchorY, y2: targetY, w };
      return;
    }
    const x1 = Math.round(Math.min(cardRect.left - 12, proseRect.right + 12));
    if (anchorY < cardRect.top) {
      const targetX = Math.round(cardRect.left + Math.min(28, cardRect.width * 0.15));
      const w = Math.max(12, targetX - x1);
      const h = Math.max(10, Math.round(cardRect.top - anchorY));
      leader = { mode: 'land', x1, y1: anchorY, w, h, elbow: true };
      return;
    }
    const w = Math.round(cardRect.left - x1);
    if (w < 8) {
      leader = null;
      return;
    }
    leader = { mode: 'land', x1, y1: anchorY, w, h: 1, elbow: false };
  }

  const activeDraftId = $derived(req?.draftId ?? null);

  $effect(() => {
    const draftId = activeDraftId;
    if (draftId) {
      const current = untrack(() => req);
      if (!current) return;
      let cancelled = false;
      errorMsg = '';
      const resolved = checkAnchor(current);
      anchorMissing = resolved.missing;
      if (!resolved.missing && (resolved.from !== current.from || resolved.to !== current.to)) {
        mobile.updateDraftAnchor(current.draftId, resolved.from, resolved.to, resolved.quote);
      }
      opener = document.activeElement instanceof HTMLElement ? document.activeElement : null;
      text = untrack(() => mobile.getCommentDraft(current));
      void tick().then(() => {
        if (cancelled) return;
        inputEl?.focus({ preventScroll: true });
        computeLeader();
      });
      const onScrollOrResize = () => requestAnimationFrame(computeLeader);
      const scroller = editorView()?.dom.closest('.scroller');
      scroller?.addEventListener('scroll', onScrollOrResize, { passive: true });
      window.addEventListener('resize', onScrollOrResize, { passive: true });
      return () => {
        cancelled = true;
        scroller?.removeEventListener('scroll', onScrollOrResize);
        window.removeEventListener('resize', onScrollOrResize);
        leader = null;
      };
    } else if (opener) {
      const target = opener;
      opener = null;
      if (target.isConnected && !target.closest('.cm-content')) {
        target.focus({ preventScroll: true });
      }
    }
  });

  $effect(() => {
    if (req) {
      void req.from;
      void req.to;
      requestAnimationFrame(computeLeader);
    }
  });

  function onTextInput(val: string): void {
    text = val;
    if (errorMsg) errorMsg = '';
    if (req) mobile.setCommentDraft(req, val);
  }

  function onScrimClick(): void {
    if (hasDraft) return;
    mobile.closeCommentComposer();
  }

  function cancel(): void {
    if (req) mobile.clearCommentDraft(req);
    text = '';
    errorMsg = '';
    mobile.closeCommentComposer();
  }

  function reselectWords(): void {
    if (req) mobile.reanchoringDraftId = req.draftId;
    opener = null;
    mobile.closeCommentComposer();
  }

  function onKeydown(e: KeyboardEvent): void {
    if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      mobile.closeCommentComposer();
      return;
    }
    if (e.key !== 'Tab' || !cardEl) return;
    const focusables = Array.from(
      cardEl.querySelectorAll<HTMLElement>('button:not([disabled]), textarea:not([disabled]), input:not([disabled])'),
    );
    if (!focusables.length) return;
    const first = focusables[0];
    const last = focusables[focusables.length - 1];
    const cur = document.activeElement;
    if (e.shiftKey && (cur === first || cur === cardEl || !cardEl.contains(cur))) {
      e.preventDefault();
      last.focus();
    } else if (!e.shiftKey && (cur === last || cur === cardEl || !cardEl.contains(cur))) {
      e.preventDefault();
      first.focus();
    }
  }

  function finishNoteSubmit(
    view: NonNullable<ReturnType<typeof editorView>>,
    current: NonNullable<typeof req>,
    id: string,
    caretPos: number,
  ): void {
    view.dispatch({
      selection: { anchor: caretPos, head: caretPos },
      effects: setNoteFocus.of(id),
    });
    if (view.hasFocus) view.contentDOM.blur();
    notes.refresh(view);
    mobile.clearCommentDraft(current);
    text = '';
    errorMsg = '';
    opener = null;
    mobile.closeCommentComposer();
    if (!settings.notesInline) mobile.openMargin(id);
  }

  function submit(): void {
    const current = req;
    const view = editorView();
    if (!current || !view) {
      errorMsg = t('mobile.commentFailed');
      return;
    }
    const resolved = checkAnchor(current);
    if (resolved.missing) {
      anchorMissing = true;
      return;
    }
    const clean = current.kind === 'comment' ? cleanCommentText(text).trim() : text.trim();
    if (!clean) return;
    const len = view.state.doc.length;
    const from = Math.max(0, Math.min(resolved.from, len));
    const to = Math.max(from, Math.min(resolved.to, len));
    view.dispatch({ selection: { anchor: from, head: to } });

    if (current.kind === 'footnote') {
      const res = insertFootnote(view);
      if (res && 'id' in res) {
        setFootnoteText(view, res.label, clean);
        const fn = dialectOf(view.state).footnotes.find((f) => f.id === res.id);
        const refTo = Math.min(view.state.doc.length, fn?.refs[0]?.to ?? to);
        finishNoteSubmit(view, current, res.id, refTo);
        return;
      }
      errorMsg = t('mobile.commentFailed');
      return;
    }

    const res = addComment(view);
    if (res && 'id' in res) {
      setCommentText(view, res.id, clean);
      const created = dialectOf(view.state).comments.find((c) => c.id === res.id);
      const endPos = Math.min(view.state.doc.length, created?.to ?? to);
      finishNoteSubmit(view, current, res.id, endPos);
      return;
    }
    errorMsg = t('mobile.commentFailed');
  }
</script>

{#if req}
  <div class="m-scrim" role="presentation" data-testid="mobile-comment-scrim" onclick={onScrimClick}></div>
  {#if leader && leader.mode === 'land'}
    <div
      class="m-cp-leader"
      class:elbow={leader.elbow}
      class:fn={isFootnote}
      aria-hidden="true"
      style="left:{leader.x1}px;top:{leader.y1}px;width:{leader.w}px;height:{leader.h}px"
    ></div>
  {:else if leader && leader.mode === 'tablet'}
    <div
      class="m-cp-leader-tab"
      class:fn={isFootnote}
      aria-hidden="true"
      style="left:{leader.x}px;top:{leader.y1}px;width:{leader.w}px;height:{Math.max(10, leader.y2 - leader.y1)}px"
    ></div>
  {/if}
  <div
    class="m-composer"
    class:phone-land={isLand}
    class:tablet={isTablet}
    class:fn={isFootnote}
    role="dialog"
    aria-modal="true"
    aria-label={isFootnote ? t('note.footnote') : t('note.commentText')}
    data-testid="mobile-comment-composer"
    data-kind={req.kind}
    tabindex="-1"
    bind:this={cardEl}
    onanimationend={computeLeader}
    onkeydown={onKeydown}
  >
    <header class="m-cp-head">
      <span class="m-cp-title">{isFootnote ? t('note.footnote') : t('note.comment')}</span>
      <div class="m-cp-acts" class:draft={hasDraft}>
        <button
          type="button"
          class="m-btn-cancel"
          data-testid="mobile-comment-cancel"
          onclick={cancel}
        >
          {hasDraft ? t('mobile.commentDiscard') : t('confirm.cancel')}
        </button>
        <button
          type="button"
          class="m-btn-ok"
          disabled={!canSubmit}
          data-testid="mobile-comment-submit"
          onclick={submit}
        >
          {t('mobile.commentSave')}
        </button>
      </div>
    </header>
    {#if req.quote && !anchorMissing}
      <p class="m-cp-quote"><mark>{clipQuote(req.quote, 180)}</mark></p>
    {/if}
    {#if anchorMissing}
      <div class="m-cp-missing" role="status" data-testid="mobile-comment-anchor-missing">
        <span>{t('mobile.anchorMissing')}</span>
        <button type="button" class="m-cp-reselect" onclick={reselectWords}>{t('mobile.selectNewWords')}</button>
      </div>
    {/if}
    <textarea
      class="m-cp-input"
      rows="2"
      use:autosize={text}
      bind:this={inputEl}
      data-testid="mobile-comment-composer-input"
      aria-label={isFootnote ? t('note.footnote') : t('note.commentText')}
      placeholder={isFootnote ? t('note.footnotePlaceholder') : t('note.commentPlaceholder')}
      value={text}
      oninput={(e) => onTextInput(e.currentTarget.value)}
    ></textarea>
    {#if errorMsg}
      <p class="m-cp-err" role="alert" data-testid="mobile-comment-error">{errorMsg}</p>
    {/if}
    {#if !isTablet}
      <div class="m-cp-foot">
        <div class="m-cp-status">
          {#if active}
            <span class="m-cp-save" data-state={active.save} data-testid="save-state">
              <i></i><span>{saveText}</span>
            </span>
          {/if}
          {#if syncPill && mobile.viewportWidth >= 400}
            {@const Pill = syncPill}
            <Pill modal={false} />
          {/if}
        </div>
        {#if settings.showTargets}
          <span class="m-cp-bar" aria-hidden="true"><i style="width:{progressPct}%"></i></span>
          <span class="m-cp-sess">{stats.mobileSessionText}</span>
        {/if}
      </div>
    {/if}
  </div>
{/if}

<style>
  .m-scrim {
    position: fixed;
    inset: 0;
    z-index: 30;
    background: color-mix(in srgb, var(--bg) 38%, transparent);
    animation: m-scrim-in 0.18s var(--ease);
  }
  .m-cp-leader {
    position: fixed;
    z-index: 31;
    pointer-events: none;
    border-top: 1px solid color-mix(in oklch, var(--shu) 60%, transparent);
    box-sizing: border-box;
  }
  .m-cp-leader.elbow {
    border-right: 1px solid color-mix(in oklch, var(--shu) 60%, transparent);
    border-top-right-radius: 6px;
  }
  .m-cp-leader::before {
    content: '';
    position: absolute;
    left: -3px;
    top: -3.5px;
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: var(--shu);
  }
  .m-cp-leader.fn {
    border-top-color: color-mix(in oklch, var(--akari) 60%, transparent);
  }
  .m-cp-leader.fn.elbow {
    border-right-color: color-mix(in oklch, var(--akari) 60%, transparent);
  }
  .m-cp-leader.fn::before {
    background: var(--akari);
  }
  .m-cp-leader-tab {
    position: fixed;
    z-index: 31;
    pointer-events: none;
    border-left: 1px solid color-mix(in oklch, var(--shu) 60%, transparent);
    border-bottom: 1px solid color-mix(in oklch, var(--shu) 60%, transparent);
    border-bottom-left-radius: 8px;
    box-sizing: border-box;
  }
  .m-cp-leader-tab::before {
    content: '';
    position: absolute;
    left: -3.5px;
    top: -3px;
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: var(--shu);
  }
  .m-cp-leader-tab.fn {
    border-left-color: color-mix(in oklch, var(--akari) 60%, transparent);
    border-bottom-color: color-mix(in oklch, var(--akari) 60%, transparent);
  }
  .m-cp-leader-tab.fn::before {
    background: var(--akari);
  }
  .m-composer {
    position: fixed;
    left: var(--safe-left, 0px);
    right: var(--safe-right, 0px);
    bottom: var(--kb, 0px);
    max-height: calc(100dvh - var(--kb, 0px) - var(--safe-top, 0px) - 24px);
    overflow-y: auto;
    z-index: 31;
    padding: 12px 16px calc(14px + var(--safe-bottom-eff, 0px));
    background: var(--bg-drawer);
    border-top: 1px solid var(--line-soft);
    border-radius: var(--radius-sheet) var(--radius-sheet) 0 0;
    box-shadow: 0 -14px 36px -18px var(--shadow);
    display: flex;
    flex-direction: column;
    gap: 8px;
    outline: none;
    animation: m-cp-up 0.22s var(--ease);
  }
  .m-composer.phone-land {
    left: auto;
    right: calc(12px + var(--safe-right, 0px));
    top: auto;
    bottom: calc(var(--kb, 0px) + var(--safe-bottom-eff, 0px) + 12px);
    width: min(352px, calc(100vw - 88px - var(--safe-left, 0px) - var(--safe-right, 0px)));
    max-height: calc(100dvh - var(--kb, 0px) - var(--safe-top, 0px) - var(--safe-bottom-eff, 0px) - 24px);
    padding-bottom: 14px;
    border: 1px solid var(--line);
    border-radius: var(--radius-sheet-float);
    box-shadow: 0 18px 42px -18px var(--shadow);
    animation: m-cp-pop 0.2s var(--ease);
  }
  .m-composer.tablet {
    left: auto;
    right: calc(14px + var(--safe-right, 0px));
    width: min(400px, calc(100vw - 28px - var(--safe-left, 0px) - var(--safe-right, 0px)));
    bottom: calc(var(--mobile-spine-h, 64px) + var(--safe-bottom-eff, 0px) + var(--kb, 0px) + 12px);
    padding-bottom: 14px;
    border: 1px solid var(--line);
    border-radius: var(--radius-sheet-float);
    animation: m-cp-pop 0.2s var(--ease);
  }
  .m-cp-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    flex-wrap: nowrap;
    min-width: 0;
  }
  .m-cp-title {
    font-size: 12px;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: var(--shu);
    flex: none;
  }
  .m-composer.fn .m-cp-title {
    color: var(--akari);
  }
  .m-cp-status {
    display: flex;
    align-items: center;
    gap: 6px;
    margin-right: auto;
    min-width: 0;
    overflow: hidden;
  }
  .m-cp-save {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    font-size: 12px;
    color: var(--ink-2);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .m-cp-save i {
    width: 5px;
    height: 5px;
    border-radius: 50%;
    display: none;
    flex: none;
  }
  .m-cp-save[data-state='dirty'] i {
    display: inline-block;
    background: var(--ink-3);
  }
  .m-cp-save[data-state='saving'] i {
    display: inline-block;
    background: var(--akari);
  }
  .m-cp-save[data-state='unsaved'] {
    color: var(--shu);
  }
  .m-cp-save[data-state='unsaved'] i {
    display: inline-block;
    background: var(--shu);
  }
  .m-cp-acts {
    display: flex;
    align-items: center;
    gap: 6px;
    flex: none;
  }
  .m-cp-acts.draft {
    gap: 18px;
  }
  .m-btn-cancel {
    min-height: 44px;
    min-width: 44px;
    padding: 0 10px;
    border-radius: var(--radius-lg);
    font-size: 13px;
    color: var(--ink-2);
    white-space: nowrap;
  }
  .m-btn-ok {
    position: relative;
    height: 32px;
    min-height: 32px;
    min-width: 56px;
    padding: 0 14px;
    border-radius: var(--radius-lg);
    border: 1px solid color-mix(in oklch, var(--akari) 55%, transparent);
    background: color-mix(in oklch, var(--akari) 14%, transparent);
    font-size: 13px;
    color: var(--ink);
    font-weight: 500;
  }
  .m-btn-ok::before {
    content: '';
    position: absolute;
    inset: -7px -4px;
  }
  .m-btn-ok:disabled {
    opacity: 0.42;
    cursor: not-allowed;
  }
  .m-cp-quote {
    margin: 0;
    font-family: var(--serif);
    font-size: 15px;
    line-height: 1.45;
    color: var(--ink-2);
  }
  .m-cp-quote mark {
    background: color-mix(in oklch, var(--shu) 18%, transparent);
    color: inherit;
    padding: 1px 4px;
    border-radius: 2px;
    border-bottom: 1px solid color-mix(in oklch, var(--shu) 50%, transparent);
  }
  .m-composer.fn .m-cp-quote mark {
    background: color-mix(in oklch, var(--akari) 16%, transparent);
    border-bottom-color: color-mix(in oklch, var(--akari) 50%, transparent);
  }
  .m-cp-missing {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    font-size: 13px;
    color: var(--ink-2);
  }
  .m-cp-reselect {
    flex: none;
    min-height: 44px;
    padding: 0 12px;
    border-radius: var(--radius-lg);
    border: 1px solid var(--line);
    font-size: 12px;
    color: var(--ink);
  }
  .m-cp-input {
    width: 100%;
    padding: 6px 2px 8px;
    border: 0;
    border-bottom: 1px solid var(--line);
    border-radius: 0;
    background: transparent;
    color: var(--ink);
    font-family: var(--sans);
    font-size: 15px;
    line-height: 1.5;
    resize: none;
    max-height: 140px;
  }
  .m-cp-input:focus {
    border-bottom-color: var(--akari);
  }
  .m-cp-input:focus:not(:focus-visible) {
    outline: none;
  }
  .m-cp-input:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 2px;
    border-radius: var(--radius-sm);
  }
  .m-cp-err {
    margin: 0;
    font-size: 12px;
    color: var(--shu);
  }
  .m-cp-foot {
    display: flex;
    align-items: center;
    gap: 10px;
    padding-top: 2px;
  }
  .m-cp-bar {
    flex: 1;
    max-width: 110px;
    height: 1px;
    background: color-mix(in oklch, var(--ink-3) 40%, transparent);
    overflow: visible;
    position: relative;
  }
  .m-cp-bar i {
    display: block;
    height: 2px;
    margin-top: -0.5px;
    background: var(--akari);
  }
  .m-cp-sess {
    font-size: 11px;
    color: var(--ink-3);
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }
  @keyframes m-scrim-in {
    from { opacity: 0; }
  }
  @keyframes m-cp-up {
    from { opacity: 0; transform: translateY(20px); }
  }
  @keyframes m-cp-pop {
    from { opacity: 0; transform: translateY(10px); }
  }
  @media (prefers-reduced-motion: reduce) {
    .m-scrim,
    .m-composer {
      animation: none;
    }
  }
</style>
