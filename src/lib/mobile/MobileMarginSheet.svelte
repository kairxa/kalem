<script lang="ts">
  import { EditorView } from '@codemirror/view';
  import { tick, untrack } from 'svelte';
  import { autosize } from '../actions/autosize';
  import { editorView } from '../editor/codemirror';
  import { cleanCommentText, resolveComment, setCommentText } from '../editor/comments';
  import type { CommentInfo, FootnoteInfo } from '../editor/dialect/state';
  import { setNoteFocus } from '../editor/extensions/noteFocus';
  import { deleteFootnote, setFootnoteText } from '../editor/footnotes';
  import { t, type MessageKey } from '../i18n';
  import { formatIsoDate } from '../i18n/dates';
  import { binder } from '../stores/binder.svelte';
  import { codex } from '../stores/codex.svelte';
  import { editorSession } from '../stores/editorSession.svelte';
  import { displayValue } from '../stores/fields';
  import { notes } from '../stores/notes.svelte';
  import { settings } from '../stores/settings.svelte';
  import { stats } from '../stores/stats.svelte';
  import { ui } from '../stores/ui.svelte';
  import Glyph from '../components/format/Glyph.svelte';
  import Inspector from '../components/inspector/Inspector.svelte';
  import RevisionPill from '../components/revision/RevisionPill.svelte';
  import Icon from '../components/ui/Icon.svelte';
  import { mobile, type MobileCommentDraft } from './hooks.svelte';
  import { splitFootnoteAnchor } from './inlineNotes';

  const SAVE_LABEL: Record<string, MessageKey> = {
    saved: 'save.saved',
    dirty: 'save.dirty',
    saving: 'save.saving',
    unsaved: 'save.unsaved',
  };

  const activeId = $derived(editorSession.activeId);
  const active = $derived(editorSession.active);
  const at = $derived(activeId ? binder.find(activeId) : null);
  const doc = $derived(at && at.node.kind === 'doc' && !at.inTrash ? at.node : null);
  const inWrite = $derived(ui.view === 'write');
  const sceneDrafts = $derived(mobile.getSceneDrafts(activeId));
  const progressPct = $derived(Math.min(100, Math.round((stats.sessionProgress ?? 0) * 100)));

  type NoteItem =
    | { kind: 'comment'; at: number; id: string; c: CommentInfo }
    | { kind: 'footnote'; at: number; id: string; f: FootnoteInfo };

  const items = $derived<NoteItem[]>(
    [
      ...notes.comments.map((c): NoteItem => ({ kind: 'comment', at: c.anchor, id: c.id, c })),
      ...notes.footnotes.map((f): NoteItem => ({ kind: 'footnote', at: f.refs[0]?.from ?? 0, id: f.id, f })),
    ].sort((a, b) => a.at - b.at),
  );

  const metaSummary = $derived.by(() => {
    if (!doc) return '';
    const pov = codex.refText(displayValue(doc.meta.pov));
    const rawWhen = displayValue(doc.meta.story_date);
    const when = formatIsoDate(rawWhen.trim()) ?? rawWhen;
    const where = displayValue(doc.meta.location);
    return [pov, when, where].map((v) => v.trim()).filter(Boolean).join(' · ');
  });

  function clipQuote(raw: string, max: number): string {
    const clean = raw.trim();
    if (clean.length <= max) return clean;
    const cut = clean.slice(0, max);
    const space = cut.lastIndexOf(' ');
    return `${(space > max * 0.5 ? cut.slice(0, space) : cut).trimEnd()}…`;
  }

  function resolveAddTarget(): { from: number; to: number; quote: string; prefix: string; suffix: string } | null {
    const view = editorView();
    if (!view || !inWrite) return null;
    const docLen = view.state.doc.length;
    const sel = view.state.selection.main;
    if (!sel.empty) {
      const raw = view.state.sliceDoc(sel.from, sel.to);
      const leadWs = raw.length - raw.trimStart().length;
      const trailWs = raw.length - raw.trimEnd().length;
      const from = Math.min(sel.to, sel.from + leadWs);
      const to = Math.max(from, sel.to - trailWs);
      const quote = view.state.sliceDoc(from, to);
      if (quote) {
        return {
          from,
          to,
          quote,
          prefix: view.state.sliceDoc(Math.max(0, from - 24), from),
          suffix: view.state.sliceDoc(to, Math.min(docLen, to + 24)),
        };
      }
    }
    if (sel.head > 0) {
      const word = view.state.wordAt(sel.head);
      if (word && word.to > word.from) {
        const quote = view.state.sliceDoc(word.from, word.to).trim();
        if (quote) {
          return {
            from: word.from,
            to: word.to,
            quote,
            prefix: view.state.sliceDoc(Math.max(0, word.from - 24), word.from),
            suffix: view.state.sliceDoc(word.to, Math.min(docLen, word.to + 24)),
          };
        }
      }
    }
    return null;
  }

  let canAddComment = $state(false);
  let sheetEl = $state<HTMLElement>();
  let bodyEl = $state<HTMLElement>();
  let bodyFadeBottom = $state(false);
  let dragOffset = $state(0);
  let dragStartY = 0;
  let dragStartTime = 0;
  let dragging = false;
  let opener: HTMLElement | null = null;
  let leader = $state<
    | { orient: 'v'; x: number; y1: number; y2: number; w?: number; kind: 'comment' | 'footnote' }
    | { orient: 'h'; x1: number; x2: number; y1: number; y2: number; kind: 'comment' | 'footnote' }
    | null
  >(null);

  const isPhonePortrait = $derived(mobile.form === 'phone');
  const isLand = $derived(mobile.form === 'phone-land');
  const isTablet = $derived(mobile.form === 'tablet');
  const isDocked = $derived(mobile.marginDocked);

  function syncBodyChrome(): void {
    const el = bodyEl;
    if (el) {
      const remaining = el.scrollHeight - el.clientHeight - el.scrollTop;
      bodyFadeBottom = remaining > 4;
    } else {
      bodyFadeBottom = false;
    }
    if (typeof document !== 'undefined') {
      if (mobile.marginOpen && isPhonePortrait && mobile.kbOpen && sheetEl) {
        const scroller = editorView()?.dom.closest<HTMLElement>('.scroller');
        const exposed = scroller
          ? Math.max(72, Math.round(sheetEl.getBoundingClientRect().top - scroller.getBoundingClientRect().top))
          : 98;
        document.documentElement.style.setProperty('--mobile-margin-exposed', `${exposed}px`);
      } else {
        document.documentElement.style.removeProperty('--mobile-margin-exposed');
      }
    }
  }

  function quoteFor(item: NoteItem): { lead: string; mark: string; sup?: number } {
    const view = editorView();
    if (!view) return { lead: '', mark: '' };
    if (item.kind === 'comment') {
      const h = item.c.highlight;
      if (!h) return { lead: '', mark: '' };
      return { lead: '', mark: clipQuote(view.state.sliceDoc(h.innerFrom, h.innerTo), 140) };
    }
    const ref = item.f.refs[0];
    if (!ref) return { lead: '', mark: '' };
    const parts = splitFootnoteAnchor(view.state, ref.from);
    return { lead: parts.lead, mark: parts.word, sup: item.f.number };
  }

  function computeLeader(): void {
    if (!mobile.marginOpen || !sheetEl || !bodyEl || !inWrite) {
      leader = null;
      return;
    }
    const view = editorView();
    if (!view || !view.dom.isConnected) {
      leader = null;
      return;
    }
    const target = items.find((i) => i.id === mobile.marginHighlightId) ?? items[0];
    if (!target) {
      leader = null;
      return;
    }
    const pos = Math.min(target.at, view.state.doc.length);
    const coords = view.coordsAtPos(pos);
    const sheetRect = sheetEl.getBoundingClientRect();
    const bodyRect = bodyEl.getBoundingClientRect();
    const proseRect = view.contentDOM.getBoundingClientRect();
    if (!coords || sheetRect.height <= 0) {
      leader = null;
      return;
    }

    const activeCard = sheetEl.querySelector<HTMLElement>(`[data-note-id="${CSS.escape(target.id)}"]`);
    const cardRect = activeCard?.getBoundingClientRect() ?? null;
    const cardVisible =
      !!cardRect &&
      cardRect.bottom > bodyRect.top + 8 &&
      cardRect.top < bodyRect.bottom - 8;

    const sideBySide = isLand || (isTablet && sheetRect.left > proseRect.right + 8);
    if (sideBySide) {
      if (!cardVisible || !cardRect) {
        leader = null;
        return;
      }
      const anchorY = Math.round((coords.top + coords.bottom) / 2);
      const cardY = Math.round(
        Math.max(bodyRect.top + 14, Math.min(bodyRect.bottom - 14, cardRect.top + 20)),
      );
      const x1 = Math.round(Math.min(sheetRect.left - 12, proseRect.right + 10));
      const x2 = Math.round(sheetRect.left);
      if (anchorY < 16 || anchorY > window.innerHeight - 16 || x2 - x1 < 8) {
        leader = null;
        return;
      }
      leader = { orient: 'h', x1, x2, y1: anchorY, y2: cardY, kind: target.kind };
      return;
    }

    const anchorY = Math.round((coords.top + coords.bottom) / 2);
    if (anchorY < 16 || coords.bottom >= Math.round(sheetRect.top) - 6) {
      leader = null;
      return;
    }
    const x = Math.max(10, Math.round(proseRect.left - 12));
    if (isTablet) {
      if (!cardVisible || !cardRect) {
        leader = null;
        return;
      }
      const headRect = activeCard?.querySelector<HTMLElement>('.m-nkind')?.getBoundingClientRect();
      const rawY = headRect ? (headRect.top + headRect.bottom) / 2 : cardRect.top + 16;
      const targetY = Math.round(
        Math.max(bodyRect.top + 10, Math.min(bodyRect.bottom - 10, rawY)),
      );
      const elbowW = sheetRect.left > x + 16 ? Math.round(sheetRect.left - x) : undefined;
      leader = { orient: 'v', x, y1: anchorY, y2: targetY, w: elbowW, kind: target.kind };
      return;
    }
    if (!cardVisible) {
      leader = null;
      return;
    }
    leader = { orient: 'v', x, y1: anchorY, y2: Math.round(sheetRect.top), kind: target.kind };
  }

  function scrollAnchorAndNote(): void {
    const view = editorView();
    const target = items.find((i) => i.id === mobile.marginHighlightId) ?? items[0];
    if (view && sheetEl && inWrite) {
      const rawPos = target ? target.at : mobile.kbOpen ? view.state.selection.main.head : null;
      if (rawPos !== null) {
        const pos = Math.min(rawPos, view.state.doc.length);
        const sheetRect = sheetEl.getBoundingClientRect();
        const proseRect = view.contentDOM.getBoundingClientRect();
        const sideBySide = isLand || (isTablet && sheetRect.left > proseRect.right + 8);
        if (!sideBySide) {
          const scroller = view.dom.closest<HTMLElement>('.scroller');
          const coords = view.coordsAtPos(pos);
          if (scroller && coords && sheetRect.top > 80) {
            if (mobile.kbOpen) {
              const scrollerRect = scroller.getBoundingClientRect();
              const exposedH = sheetRect.top - scrollerRect.top;
              const lineH = Math.max(18, coords.bottom - coords.top);
              const desiredTop =
                exposedH <= 130
                  ? scrollerRect.top + 8
                  : exposedH > lineH + 24
                    ? scrollerRect.top + Math.min(28, Math.max(12, Math.round((exposedH - lineH) / 2)))
                    : scrollerRect.top + 10;
              const delta = coords.top - desiredTop;
              if (Math.abs(delta) > 4) {
                scroller.scrollTop = Math.max(0, scroller.scrollTop + delta);
              }
            } else {
              const desiredBottom = isTablet
                ? Math.min(sheetRect.top - 36, Math.round(sheetRect.top * 0.72))
                : sheetRect.top - 32;
              if (coords.bottom > desiredBottom || coords.top < 48) {
                const delta = coords.bottom - desiredBottom;
                scroller.scrollTop = Math.max(0, scroller.scrollTop + delta);
              }
            }
          } else {
            view.dispatch({ effects: EditorView.scrollIntoView(pos, { y: 'start', yMargin: 56 }) });
          }
        } else {
          const scroller = view.dom.closest<HTMLElement>('.scroller');
          const coords = view.coordsAtPos(pos);
          const scrollerRect = scroller?.getBoundingClientRect();
          const alreadyVisible =
            !!coords &&
            !!scrollerRect &&
            coords.top >= scrollerRect.top + 8 &&
            coords.bottom <= scrollerRect.bottom - 20;
          if (!alreadyVisible) {
            view.dispatch({ effects: EditorView.scrollIntoView(pos, { y: 'center' }) });
          }
        }
      }
    }
    if (target && bodyEl) {
      if (isDocked && mobile.kbOpen) {
        const notesHead = bodyEl.querySelector<HTMLElement>('.m-notes-head');
        if (notesHead) notesHead.scrollIntoView({ block: 'start' });
      } else {
        const card = bodyEl.querySelector<HTMLElement>(`[data-note-id="${CSS.escape(target.id)}"]`);
        card?.scrollIntoView({ block: 'nearest' });
      }
    }
    requestAnimationFrame(() => {
      computeLeader();
      syncBodyChrome();
    });
  }

  $effect(() => {
    if (mobile.marginOpen) {
      let cancelled = false;
      dragOffset = 0;
      untrack(() => {
        canAddComment = !!resolveAddTarget();
        if (!mobile.marginHighlightId && items.length > 0) {
          mobile.marginHighlightId = items[0].id;
        }
        const view = editorView();
        if (view && mobile.marginHighlightId) {
          view.dispatch({ effects: setNoteFocus.of(mobile.marginHighlightId) });
        }
      });
      opener = document.activeElement instanceof HTMLElement ? document.activeElement : null;
      let ro: ResizeObserver | null = null;
      let scroller: Element | null = null;
      let observedBody: HTMLElement | null = null;
      let settleTimer: ReturnType<typeof setTimeout> | null = null;
      const onScrollOrResize = () =>
        requestAnimationFrame(() => {
          computeLeader();
          syncBodyChrome();
        });
      void tick().then(() => {
        if (cancelled) return;
        const keepEditorFocus = isDocked && mobile.kbOpen;
        if (!keepEditorFocus) {
          const firstFocus =
            sheetEl?.querySelector<HTMLElement>('[data-testid="mobile-margin-close"]') ??
            sheetEl?.querySelector<HTMLElement>('button:not([disabled]), textarea:not([disabled])');
          (firstFocus ?? sheetEl)?.focus({ preventScroll: true });
        }
        if (sheetEl && typeof ResizeObserver !== 'undefined') {
          ro = new ResizeObserver(onScrollOrResize);
          ro.observe(sheetEl);
          if (bodyEl) {
            ro.observe(bodyEl);
            for (const child of Array.from(bodyEl.children)) ro.observe(child);
          }
        }
        scroller = editorView()?.dom.closest('.scroller') ?? null;
        observedBody = bodyEl ?? null;
        scroller?.addEventListener('scroll', onScrollOrResize, { passive: true });
        scroller?.addEventListener('transitionend', onScrollOrResize, { passive: true });
        observedBody?.addEventListener('scroll', onScrollOrResize, { passive: true });
        window.addEventListener('resize', onScrollOrResize, { passive: true });
        syncBodyChrome();
        scrollAnchorAndNote();
        settleTimer = setTimeout(onScrollOrResize, 240);
      });
      return () => {
        cancelled = true;
        if (settleTimer) clearTimeout(settleTimer);
        ro?.disconnect();
        scroller?.removeEventListener('scroll', onScrollOrResize);
        scroller?.removeEventListener('transitionend', onScrollOrResize);
        observedBody?.removeEventListener('scroll', onScrollOrResize);
        window.removeEventListener('resize', onScrollOrResize);
        if (typeof document !== 'undefined') {
          document.documentElement.style.removeProperty('--mobile-margin-exposed');
        }
        const v = editorView();
        if (v && v.dom.isConnected) v.dispatch({ effects: setNoteFocus.of(null) });
        leader = null;
        bodyFadeBottom = false;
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
    if (mobile.marginOpen) {
      void mobile.marginHighlightId;
      void items.length;
      void mobile.kbPx;
      const view = editorView();
      if (view && mobile.marginHighlightId) {
        view.dispatch({ effects: setNoteFocus.of(mobile.marginHighlightId) });
      }
      void tick().then(scrollAnchorAndNote);
    }
  });

  function onGrabDown(e: PointerEvent): void {
    if (!isPhonePortrait) return;
    if ((e.target as Element | null)?.closest('button')) return;
    dragging = true;
    dragStartY = e.clientY;
    dragStartTime = performance.now();
    dragOffset = 0;
    (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
  }

  function onGrabMove(e: PointerEvent): void {
    if (!dragging) return;
    dragOffset = Math.max(0, e.clientY - dragStartY);
  }

  function onGrabUp(e: PointerEvent): void {
    if (!dragging) return;
    dragging = false;
    const dy = Math.max(0, e.clientY - dragStartY);
    const dt = Math.max(1, performance.now() - dragStartTime);
    if (dy > 90 || dy / dt > 0.55) {
      dragOffset = 0;
      mobile.closeMargin();
    } else {
      dragOffset = 0;
    }
  }

  function onKeydown(e: KeyboardEvent): void {
    if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      mobile.closeMargin();
      return;
    }
    if (isDocked || e.key !== 'Tab' || !sheetEl) return;
    const focusables = Array.from(
      sheetEl.querySelectorAll<HTMLElement>(
        'button:not([disabled]), textarea:not([disabled]), input:not([disabled]), select:not([disabled]), [tabindex]:not([tabindex="-1"])',
      ),
    ).filter((el) => el.offsetParent !== null);
    if (!focusables.length) return;
    const first = focusables[0];
    const last = focusables[focusables.length - 1];
    const cur = document.activeElement;
    if (e.shiftKey && (cur === first || cur === sheetEl || !sheetEl.contains(cur))) {
      e.preventDefault();
      last.focus();
    } else if (!e.shiftKey && (cur === last || cur === sheetEl || !sheetEl.contains(cur))) {
      e.preventDefault();
      first.focus();
    }
  }

  function addNewComment(): void {
    const target = resolveAddTarget();
    if (!target || !activeId) return;
    mobile.openCommentComposer(target.quote, target.from, target.to, activeId, 'comment', undefined, target.prefix, target.suffix);
  }

  function resumeDraft(draft: MobileCommentDraft): void {
    mobile.reanchoringDraftId = null;
    const view = editorView();
    let from = draft.from;
    let to = draft.to;
    if (view && inWrite) {
      const len = view.state.doc.length;
      from = Math.max(0, Math.min(draft.from, len));
      to = Math.max(from, Math.min(draft.to, len));
    }
    mobile.openCommentComposer(draft.quote, from, to, draft.docId, draft.kind, draft.draftId, draft.prefix, draft.suffix);
  }

  function jumpTo(pos: number, id: string): void {
    mobile.marginHighlightId = id;
    const view = editorView();
    if (!view) return;
    view.dispatch({ effects: setNoteFocus.of(id) });
    if (isLand) {
      view.dispatch({ effects: EditorView.scrollIntoView(Math.min(pos, view.state.doc.length), { y: 'center' }) });
      requestAnimationFrame(computeLeader);
    } else {
      scrollAnchorAndNote();
    }
  }

  function updateComment(id: string, value: string): void {
    const view = editorView();
    if (view) setCommentText(view, id, cleanCommentText(value));
  }

  function resolve(id: string): void {
    const view = editorView();
    if (view) resolveComment(view, id);
  }

  function updateFootnote(label: string, value: string): void {
    const view = editorView();
    if (view) setFootnoteText(view, label, value);
  }

  function removeFootnote(label: string): void {
    const view = editorView();
    if (view) deleteFootnote(view, label);
  }
</script>

{#if mobile.marginOpen}
  {#if !isDocked}
    <div
      class="m-scrim"
      class:phone-land={isLand}
      class:tablet={isTablet}
      role="presentation"
      onclick={() => mobile.closeMargin()}
    ></div>
  {/if}
  {#if leader && leader.orient === 'v'}
    <div
      class="m-leader v"
      class:elbow={!!leader.w}
      class:fn={leader.kind === 'footnote'}
      aria-hidden="true"
      style="left:{leader.x}px;top:{leader.y1}px;height:{Math.max(10, leader.y2 - leader.y1)}px;{leader.w ? `width:${leader.w}px;` : ''}"
    ></div>
  {:else if leader && leader.orient === 'h'}
    {@const top = Math.min(leader.y1, leader.y2)}
    {@const h = Math.max(2, Math.abs(leader.y2 - leader.y1) + 2)}
    {@const w = Math.max(12, leader.x2 - leader.x1)}
    {@const yA = leader.y1 - top + 1}
    {@const yB = leader.y2 - top + 1}
    {@const midX = Math.max(6, w - 10)}
    <svg
      class="m-leader-svg"
      class:fn={leader.kind === 'footnote'}
      aria-hidden="true"
      style="left:{leader.x1 - 3}px;top:{top - 3}px;width:{w + 4}px;height:{h + 6}px"
      viewBox="0 0 {w + 4} {h + 6}"
    >
      <circle cx="3" cy={yA + 3} r="3" />
      <path d="M 3 {yA + 3} H {midX + 3} V {yB + 3} H {w + 3}" fill="none" stroke-width="1" />
    </svg>
  {/if}
  <div
    class="m-margin"
    class:phone-land={isLand}
    class:tablet={isTablet}
    class:docked={isDocked}
    role={isDocked ? 'complementary' : 'dialog'}
    aria-modal={isDocked ? undefined : 'true'}
    aria-label={t('margin.header')}
    data-testid="mobile-margin-sheet"
    tabindex="-1"
    bind:this={sheetEl}
    style={dragOffset > 0 ? `transform: translateY(${dragOffset}px); transition: none;` : undefined}
    onanimationend={computeLeader}
    onkeydown={onKeydown}
  >
    <div
      class="m-drag-zone"
      role="presentation"
      onpointerdown={onGrabDown}
      onpointermove={onGrabMove}
      onpointerup={onGrabUp}
      onpointercancel={onGrabUp}
    >
      {#if isPhonePortrait}
        <div class="m-grab" aria-hidden="true"><i></i></div>
      {/if}
      <header class="m-head">
        <h2>{t('margin.header')}</h2>
        <div class="m-head-acts">
          {#if doc}
            <RevisionPill testid="mobile-margin-revision" scene={true} idleLabel={t('mobile.startRevision')} />
          {/if}
          {#if mobile.kbOpen}
            <button
              type="button"
              class="m-icon"
              class:on={settings.notesInline}
              aria-pressed={settings.notesInline}
              aria-label={t('mobile.notesInline')}
              title={t('mobile.notesInline')}
              data-testid="notes-inline-toggle"
              onclick={() => settings.set('notesInline', !settings.notesInline)}
            >
              <Icon name="aside" size={16} />
            </button>
          {/if}
          <button
            type="button"
            class="m-icon"
            aria-label={t('mobile.closeSheet')}
            data-testid="mobile-margin-close"
            onclick={() => mobile.closeMargin()}
          >
            <Icon name="close" size={16} />
          </button>
        </div>
      </header>
    </div>

    <div class="m-body" class:fade-b={bodyFadeBottom} bind:this={bodyEl}>
      {#if !mobile.kbOpen}
        <div class="m-inline-row">
          <button
            type="button"
            class="m-inline-tog"
            aria-pressed={settings.notesInline}
            data-testid="notes-inline-toggle"
            onclick={() => settings.set('notesInline', !settings.notesInline)}
          >
            <span class="m-inline-lbl">{t('mobile.notesInline')}</span>
            <span class="m-switch" class:on={settings.notesInline} aria-hidden="true"><i></i></span>
          </button>
        </div>
      {/if}

      {#if doc}
        <div class="m-insp">
          <Inspector node={doc} summary={isTablet ? '' : metaSummary} />
        </div>
      {/if}

      <div class="m-notes-head">
        <span class="m-notes-lbl">{t('mobile.notesLabel')}</span>
        {#if doc && inWrite}
          <button
            type="button"
            class="m-add-inline"
            disabled={!canAddComment}
            data-testid="mobile-margin-add-comment"
            title={canAddComment ? t('mobile.addComment') : t('mobile.selectWordsFirst')}
            onclick={addNewComment}
          >
            <Glyph name="comment" size={14} />
            <span>{canAddComment ? t('mobile.addComment') : t('mobile.selectWordsFirst')}</span>
          </button>
        {/if}
      </div>

      {#if sceneDrafts.length && inWrite}
        <div class="m-drafts" data-testid="mobile-margin-drafts">
          {#each sceneDrafts as draft (draft.draftId)}
            <div
              class="m-draft-row"
              class:comment={draft.kind === 'comment'}
              data-testid="mobile-margin-draft"
              data-draft-id={draft.draftId}
            >
              <div class="m-draft-info">
                <span class="m-draft-tag">
                  <span class="m-draft-kind">{draft.kind === 'footnote' ? t('mobile.footnoteDraft') : t('mobile.commentDraft')}</span>{#if draft.quote}<span class="m-draft-sep" aria-hidden="true">·</span><span class="m-draft-q">“{clipQuote(draft.quote, 28)}”</span>{/if}
                </span>
                <span class="m-draft-preview">{draft.text}</span>
              </div>
              <button
                type="button"
                class="m-draft-btn"
                data-testid="mobile-resume-draft"
                onclick={() => resumeDraft(draft)}
              >
                {t('mobile.resumeDraft')}
              </button>
            </div>
          {/each}
        </div>
      {/if}

      {#if items.length}
        <div class="m-notes" data-testid="mobile-margin-notes">
          {#each items as item (item.id)}
            {@const q = quoteFor(item)}
            {#if item.kind === 'comment'}
              <article
                class="m-note comment"
                class:hot={mobile.marginHighlightId === item.id}
                data-note-id={item.id}
                data-testid="mobile-note-comment"
              >
                <div class="m-nhead">
                  <button type="button" class="m-nkind" onclick={() => jumpTo(item.at, item.id)}>
                    {t('note.comment')}
                  </button>
                  <button
                    type="button"
                    class="m-nact"
                    data-testid="mobile-note-resolve"
                    onclick={() => resolve(item.id)}
                  >
                    <span aria-hidden="true">✓</span>{t('note.resolve')}
                  </button>
                </div>
                {#if q.mark}
                  <p class="m-nquote"><mark>{q.mark}</mark></p>
                {/if}
                <textarea
                  class="m-ninput"
                  rows="1"
                  use:autosize={item.c.text}
                  value={item.c.text}
                  aria-label={t('note.commentText')}
                  placeholder={t('note.commentPlaceholder')}
                  onfocus={() => (mobile.marginHighlightId = item.id)}
                  oninput={(e) => updateComment(item.id, e.currentTarget.value)}
                ></textarea>
              </article>
            {:else}
              <article
                class="m-note footnote"
                class:hot={mobile.marginHighlightId === item.id}
                data-note-id={item.id}
                data-testid="mobile-note-footnote"
              >
                <div class="m-nhead">
                  <button type="button" class="m-nkind fn" onclick={() => jumpTo(item.at, item.id)}>
                    {t('note.footnote')} {item.f.number}
                  </button>
                  <button
                    type="button"
                    class="m-nact"
                    aria-label={t('note.footnoteDelete', { n: item.f.number })}
                    data-testid="mobile-note-delete"
                    onclick={() => removeFootnote(item.f.label)}
                  >
                    <Icon name="trash" size={13} />
                  </button>
                </div>
                {#if q.mark}
                  <p class="m-nquote fn">{q.lead}<mark>{q.mark}{#if q.sup}<sup>{q.sup}</sup>{/if}</mark></p>
                {/if}
                <textarea
                  class="m-ninput"
                  rows="1"
                  use:autosize={item.f.text}
                  value={item.f.text}
                  aria-label={t('note.footnote')}
                  placeholder={t('note.footnotePlaceholder')}
                  onfocus={() => (mobile.marginHighlightId = item.id)}
                  oninput={(e) => updateFootnote(item.f.label, e.currentTarget.value)}
                ></textarea>
              </article>
            {/if}
          {/each}
        </div>
      {:else if !sceneDrafts.length}
        <p class="m-empty">{t('mobile.noNotes')}</p>
      {/if}
    </div>

    {#if isLand && active}
      <footer class="m-land-foot">
        <span class="m-lf-save" data-state={active.save}>
          <i></i><span>{t(SAVE_LABEL[active.save])}</span>
        </span>
        {#if settings.showTargets}
          <span class="m-lf-bar"><i style="width:{progressPct}%"></i></span>
          <span class="m-lf-sess">{stats.sessionText}</span>
        {/if}
      </footer>
    {/if}
  </div>
{/if}

<style>
  .m-scrim {
    position: fixed;
    inset: 0;
    z-index: 24;
    background: color-mix(in srgb, var(--bg) 32%, transparent);
    animation: m-scrim-in 0.18s var(--ease);
  }
  .m-scrim.phone-land {
    background: transparent;
  }
  @media (min-width: 820px) and (max-height: 760px) {
    .m-scrim.tablet {
      background: transparent;
    }
  }
  .m-leader {
    position: fixed;
    z-index: 26;
    pointer-events: none;
  }
  .m-leader.v {
    width: 1px;
    background: color-mix(in oklch, var(--shu) 38%, transparent);
  }
  .m-leader.v.elbow {
    background: transparent;
    border-left: 1px solid color-mix(in oklch, var(--shu) 22%, transparent);
    border-bottom: 1px solid color-mix(in oklch, var(--shu) 50%, transparent);
    border-bottom-left-radius: 8px;
    box-sizing: border-box;
  }
  .m-leader.v::before {
    content: '';
    position: absolute;
    left: -2px;
    top: -2.5px;
    width: 5px;
    height: 5px;
    border-radius: 50%;
    background: var(--shu);
  }
  .m-leader.v.elbow::before {
    left: -3px;
  }
  .m-leader.fn {
    background: color-mix(in oklch, var(--akari) 38%, transparent);
  }
  .m-leader.v.elbow.fn {
    background: transparent;
    border-left-color: color-mix(in oklch, var(--akari) 22%, transparent);
    border-bottom-color: color-mix(in oklch, var(--akari) 50%, transparent);
  }
  .m-leader.fn::before {
    background: var(--akari);
  }
  .m-leader-svg {
    position: fixed;
    z-index: 26;
    pointer-events: none;
    overflow: visible;
  }
  .m-leader-svg circle {
    fill: var(--shu);
  }
  .m-leader-svg path {
    stroke: color-mix(in oklch, var(--shu) 60%, transparent);
  }
  .m-leader-svg.fn circle {
    fill: var(--akari);
  }
  .m-leader-svg.fn path {
    stroke: color-mix(in oklch, var(--akari) 60%, transparent);
  }
  .m-margin {
    position: fixed;
    left: var(--safe-left, 0px);
    right: var(--safe-right, 0px);
    bottom: calc(var(--mobile-spine-h, 56px) + var(--safe-bottom-eff, 0px) + var(--kb, 0px));
    max-height: min(64dvh, calc(100dvh - var(--mobile-spine-h, 56px) - var(--safe-bottom-eff, 0px) - var(--safe-top, 0px) - var(--kb, 0px) - 88px));
    z-index: 25;
    display: flex;
    flex-direction: column;
    background: var(--bg-drawer);
    border-top: 1px solid var(--line-soft);
    border-radius: 16px 16px 0 0;
    box-shadow: 0 -16px 40px -18px var(--shadow);
    overflow: hidden;
    outline: none;
    transition: transform 0.2s var(--ease);
    animation: m-sheet-up 0.24s var(--ease);
  }
  :global(html[data-kb='open']) .m-margin:not(.phone-land):not(.tablet) {
    max-height: min(64dvh, calc(100dvh - var(--mobile-spine-h, 56px) - var(--safe-top, 0px) - var(--kb, 0px) - 98px));
  }
  :global(html[data-platform='ios'][data-mobile-form='phone']:is([data-duo-rail='trailing'], [data-duo-rail='leading'])) .m-margin:not(.phone-land):not(.tablet) {
    bottom: calc(var(--mobile-spine-h, 0px) + var(--kb, 0px));
    padding-bottom: var(--safe-bottom-eff, 0px);
    max-height: min(64dvh, calc(100dvh - var(--mobile-spine-h, 0px) - var(--safe-top, 0px) - var(--kb, 0px) - 88px));
  }
  :global(html[data-platform='ios'][data-mobile-form='phone'][data-duo-rail='trailing']) .m-margin:not(.phone-land):not(.tablet) {
    right: var(--duo-rail-w, var(--safe-right, 84px));
  }
  :global(html[data-platform='ios'][data-mobile-form='phone'][data-duo-rail='leading']) .m-margin:not(.phone-land):not(.tablet) {
    left: var(--duo-rail-w, var(--safe-left, 84px));
  }
  .m-margin.phone-land {
    left: auto;
    right: var(--safe-right, 0px);
    top: var(--safe-top, 0px);
    bottom: calc(var(--kb, 0px) + var(--safe-bottom-eff, 0px));
    width: min(46vw, 360px);
    max-height: none;
    border-top: 0;
    border-left: 1px solid var(--line);
    border-radius: 0;
    animation: m-sheet-right 0.22s var(--ease);
  }
  .m-margin.tablet {
    left: auto;
    right: calc(14px + var(--safe-right, 0px));
    top: auto;
    bottom: calc(var(--mobile-spine-h, 64px) + var(--safe-bottom-eff, 0px) + var(--kb, 0px) + 12px);
    width: var(--mobile-margin-w, min(440px, calc(100vw - 28px - var(--safe-left, 0px) - var(--safe-right, 0px))));
    max-height: min(56dvh, calc(100dvh - var(--mobile-spine-h, 64px) - var(--safe-bottom-eff, 0px) - var(--safe-top, 0px) - var(--kb, 0px) - 96px));
    border: 1px solid var(--line);
    border-radius: 14px;
    box-shadow: 0 20px 50px -20px var(--shadow);
    animation: m-sheet-pop 0.2s var(--ease);
  }
  :global(html[data-kb='open']) .m-margin.tablet {
    max-height: min(62dvh, calc(100dvh - var(--mobile-spine-h, 64px) - var(--safe-top, 0px) - var(--kb, 0px) - 108px));
  }
  @media (min-width: 820px) and (max-height: 760px) {
    .m-margin.tablet {
      max-height: calc(100dvh - var(--mobile-spine-h, 64px) - var(--safe-bottom-eff, 0px) - var(--safe-top, 0px) - var(--kb, 0px) - 20px);
    }
    :global(html[data-kb='open']) .m-margin.tablet {
      top: calc(var(--safe-top, 0px) + 8px);
      bottom: calc(var(--mobile-spine-h, 64px) + var(--kb, 0px) + 8px);
      max-height: none;
    }
  }
  .m-grab {
    display: grid;
    place-items: center;
    height: 5px;
    padding: 2px 0 0;
    margin: 0;
    flex: none;
    touch-action: none;
    cursor: grab;
  }
  .m-grab i {
    width: 36px;
    height: 3px;
    border-radius: 999px;
    background: var(--line);
  }
  .m-head {
    position: relative;
    z-index: 3;
    display: flex;
    align-items: center;
    justify-content: space-between;
    height: 44px;
    box-sizing: border-box;
    padding: 0 8px 0 16px;
    border-bottom: 1px solid var(--line-soft);
    flex: none;
    touch-action: none;
  }
  .m-head h2 {
    margin: 0;
    font-family: var(--serif);
    font-weight: 400;
    font-size: 19px;
    color: var(--ink);
  }
  .m-head-acts {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .m-icon {
    min-width: 44px;
    min-height: 44px;
    border-radius: 8px;
    display: grid;
    place-items: center;
    color: var(--ink-2);
  }
  .m-icon.on {
    background: var(--bg-raise);
    color: var(--akari);
  }
  .m-inline-row {
    height: 44px;
    box-sizing: border-box;
    margin: 0 -16px;
    padding: 0 14px 0 16px;
    border-bottom: 1px solid var(--line-soft);
    flex: none;
  }
  .m-inline-tog {
    position: relative;
    width: 100%;
    height: 43px;
    min-height: 44px;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    color: var(--ink-2);
    font-size: 13px;
  }
  .m-switch {
    width: 34px;
    height: 20px;
    border-radius: 999px;
    background: var(--line);
    position: relative;
    transition: background-color 0.16s var(--ease);
    flex: none;
  }
  .m-switch i {
    position: absolute;
    top: 2px;
    left: 2px;
    width: 16px;
    height: 16px;
    border-radius: 50%;
    background: var(--ink);
    transition: transform 0.16s var(--ease);
  }
  .m-switch.on {
    background: var(--akari);
  }
  .m-switch.on i {
    transform: translateX(14px);
    background: var(--bg);
  }
  .m-body {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: 0 16px 18px;
    display: flex;
    flex-direction: column;
    gap: 0;
  }
  .m-body.fade-b {
    mask-image: linear-gradient(to bottom, #000 calc(100% - 16px), transparent 100%);
    -webkit-mask-image: linear-gradient(to bottom, #000 calc(100% - 16px), transparent 100%);
  }
  .m-insp {
    display: flex;
    flex-direction: column;
    gap: 0;
  }
  .m-notes-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    min-height: 44px;
    border-top: 1px solid var(--line-soft);
    margin-bottom: 0;
  }
  .m-notes-lbl {
    font-size: 11px;
    letter-spacing: 0.1em;
    text-transform: uppercase;
    color: var(--ink-3);
  }
  .m-add-inline {
    position: relative;
    height: 44px;
    min-height: 44px;
    padding: 0 8px;
    margin-right: -8px;
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-size: 13px;
    color: var(--shu);
  }
  .m-add-inline:disabled {
    color: var(--ink-3);
    opacity: 1;
    cursor: default;
  }
  .m-drafts {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin-bottom: 8px;
  }
  .m-draft-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    padding: 6px 10px;
    border: 1px solid var(--line-soft);
    border-radius: 6px;
    background: color-mix(in oklch, var(--akari) 8%, transparent);
  }
  .m-draft-row.comment {
    background: color-mix(in oklch, var(--shu) 8%, transparent);
  }
  .m-draft-info {
    display: flex;
    flex-direction: column;
    min-width: 0;
    gap: 2px;
  }
  .m-draft-tag {
    display: flex;
    align-items: baseline;
    gap: 5px;
    min-width: 0;
    color: var(--akari);
  }
  .m-draft-kind {
    flex: none;
    font-size: 10px;
    letter-spacing: 0.08em;
    text-transform: uppercase;
  }
  .m-draft-sep {
    flex: none;
    font-size: 11px;
    color: var(--ink-3);
  }
  .m-draft-q {
    font-family: var(--serif);
    font-size: 12px;
    letter-spacing: 0;
    text-transform: none;
    color: var(--ink-2);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .m-draft-row.comment .m-draft-tag {
    color: var(--shu);
  }
  .m-draft-preview {
    font-size: 13px;
    color: var(--ink-2);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .m-draft-btn {
    position: relative;
    flex: none;
    height: 32px;
    min-height: 32px;
    padding: 0 12px;
    border-radius: 999px;
    border: 1px solid color-mix(in oklch, var(--akari) 55%, transparent);
    font-size: 12px;
    color: var(--ink);
    white-space: nowrap;
  }
  .m-draft-btn::before {
    content: '';
    position: absolute;
    inset: -7px -4px;
  }
  .m-draft-row.comment .m-draft-btn {
    border-color: color-mix(in oklch, var(--shu) 55%, transparent);
  }
  .m-notes {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .m-note {
    position: relative;
    padding: 6px 0 10px;
    border-bottom: 1px solid var(--line-soft);
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .m-note:last-child {
    border-bottom: 0;
    padding-bottom: 2px;
  }
  .m-nhead {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    height: 26px;
    margin-bottom: 2px;
  }
  .m-nkind {
    position: relative;
    height: 26px;
    min-height: 26px;
    display: inline-flex;
    align-items: center;
    font-size: 11px;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: var(--shu);
  }
  .m-nkind::after {
    content: '';
    position: absolute;
    inset: -9px -4px;
  }
  .m-nkind.fn {
    color: var(--akari);
  }
  .m-nact {
    position: relative;
    height: 26px;
    min-height: 26px;
    min-width: 44px;
    padding: 0 8px;
    margin-right: -8px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 5px;
    font-size: 12px;
    color: var(--ink-2);
  }
  .m-nact::after {
    content: '';
    position: absolute;
    inset: -9px -4px;
  }
  .m-nquote {
    margin: 0;
    font-family: var(--serif);
    font-size: 14px;
    line-height: 1.45;
    color: var(--ink-2);
  }
  .m-nquote mark {
    background: color-mix(in oklch, var(--shu) 18%, transparent);
    color: inherit;
    padding: 1px 4px;
    border-radius: 2px;
  }
  .m-nquote.fn mark {
    background: color-mix(in oklch, var(--akari) 16%, transparent);
  }
  .m-ninput {
    width: 100%;
    padding: 4px 0;
    border: 0;
    border-bottom: 1px solid transparent;
    border-radius: 0;
    background: transparent;
    color: var(--ink);
    font-family: var(--sans);
    font-size: 14px;
    line-height: 1.5;
    resize: none;
    outline: none;
  }
  .m-ninput:focus {
    border-bottom-color: var(--akari);
  }
  .m-empty {
    margin: 4px 0;
    font-size: 13px;
    color: var(--ink-3);
  }
  .m-land-foot {
    flex: none;
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 10px 16px;
    border-top: 1px solid var(--line-soft);
    background: var(--bg-rail);
  }
  .m-lf-save {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    font-size: 12px;
    color: var(--ink-2);
    white-space: nowrap;
  }
  .m-lf-save i {
    width: 5px;
    height: 5px;
    border-radius: 50%;
    display: none;
  }
  .m-lf-save[data-state='dirty'] i {
    display: inline-block;
    background: var(--ink-3);
  }
  .m-lf-save[data-state='saving'] i {
    display: inline-block;
    background: var(--akari);
  }
  .m-lf-save[data-state='unsaved'] {
    color: var(--shu);
  }
  .m-lf-save[data-state='unsaved'] i {
    display: inline-block;
    background: var(--shu);
  }
  .m-lf-bar {
    flex: 1;
    height: 1px;
    background: color-mix(in oklch, var(--ink-3) 40%, transparent);
    overflow: visible;
    position: relative;
  }
  .m-lf-bar i {
    display: block;
    height: 2px;
    margin-top: -0.5px;
    background: var(--akari);
  }
  .m-lf-sess {
    font-size: 11px;
    color: var(--ink-3);
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }
  @keyframes m-scrim-in {
    from { opacity: 0; }
  }
  @keyframes m-sheet-up {
    from { opacity: 0; transform: translateY(24px); }
  }
  @keyframes m-sheet-right {
    from { opacity: 0; transform: translateX(20px); }
  }
  @keyframes m-sheet-pop {
    from { opacity: 0; transform: translateY(12px); }
  }
  @media (prefers-reduced-motion: reduce) {
    .m-scrim,
    .m-margin {
      animation: none;
      transition: none;
    }
  }
</style>
