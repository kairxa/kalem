<script lang="ts">
  import { onMount, untrack } from 'svelte';
  import { EditorSelection } from '@codemirror/state';
  import type { EditorView, ViewUpdate } from '@codemirror/view';
  import { editorView } from '../../editor/codemirror';
  import { isComposing, isImeKey } from '../../editor/ime';
  import { acceptSuggestion, rejectSuggestion, suggestionAt, type Suggestion, type SuggestionKind } from '../../editor/suggestions';
  import { onViewUpdate } from '../../editor/viewUpdates';
  import { t, type MessageKey } from '../../i18n';
  import { editorSession } from '../../stores/editorSession.svelte';
  import { ui } from '../../stores/ui.svelte';
  import { EDGE, GAP, placeBubble, type Placement } from './place';

  const SETTLE_MS = 140;
  const BAR_H = 32;
  const SIDE_GAP = 14;
  const MENU_KEY = 'Shift+F10';
  const guess = () => 2 + 8 + 2 * 20 + 14 + 6.5 * (t('suggest.accept').length + t('suggest.reject').length);
  const LABEL: Record<SuggestionKind, MessageKey> = { insert: 'suggest.insert', delete: 'suggest.delete', substitute: 'suggest.substitute' };

  let shown = $state(false);
  let kind = $state<SuggestionKind>('insert');
  let place = $state<Placement>({ left: 0, top: 0, below: false });
  let barEl = $state<HTMLDivElement>();
  let known = { labels: '', width: 0 };
  const labels = () => `${t('suggest.accept')}\u0000${t('suggest.reject')}`;
  let dismissed = false;
  let pointerDown = false;
  let timer: ReturnType<typeof setTimeout> | undefined;
  const MEASURE = {};

  function eligible(view: EditorView): boolean {
    const { state } = view;
    return ui.view === 'write' && !!editorSession.activeId && !state.readOnly && !isComposing(view) && state.selection.main.empty && view.hasFocus && !ui.editorMenu;
  }

  function hide(): void {
    clearTimeout(timer);
    shown = false;
  }

  function schedule(delay: number): void {
    clearTimeout(timer);
    timer = setTimeout(measure, delay);
  }

  function measureWidth(): { width: number; guessed: boolean } {
    const drawn = barEl?.offsetWidth ?? 0;
    if (drawn) known = { labels: labels(), width: drawn };
    const guessed = !drawn && known.labels !== labels();
    return { width: drawn || (guessed ? guess() : known.width), guessed };
  }

  function placeAroundProse(
    v: EditorView,
    a: { left: number; top: number; bottom: number },
    b: { bottom: number },
    right: number,
    top: number,
    bottom: number,
    width: number,
    lo: number,
    hi: number,
    minTop: number,
  ): Placement | null {
    const vw = window.innerWidth;
    const vh = window.innerHeight;
    const lineRects = [...v.contentDOM.querySelectorAll('.cm-line')].flatMap((el) => {
      const range = document.createRange();
      range.selectNodeContents(el);
      return [...range.getClientRects()].filter((r) => r.width > 1 && r.height > 1);
    });
    const hitsProse = (lx: number, ty: number) =>
      lineRects.some((r) => lx < r.right + 2 && lx + width > r.left - 2 && ty < r.bottom + 2 && ty + BAR_H > r.top - 2);
    const maxRight = Math.max(right, a.left);
    const centre = (a.left + maxRight) / 2;
    const cx = Math.max(lo, Math.min(centre - width / 2, Math.max(lo, hi - width)));
    const belowTop = b.bottom + GAP;
    const aboveTop = top - GAP - BAR_H;
    if (belowTop + BAR_H <= vh - EDGE && !hitsProse(cx, belowTop)) {
      return { left: cx, top: Math.max(minTop + EDGE, belowTop), below: true };
    }
    if (aboveTop >= minTop + EDGE && !hitsProse(cx, aboveTop)) {
      return { left: cx, top: aboveTop, below: false };
    }
    return placeBubble({
      first: { left: a.left, right: maxRight, top, bottom },
      pitch: v.defaultLineHeight,
      lastBottom: b.bottom,
      width,
      height: BAR_H,
      viewport: { width: vw, height: vh },
      minTop,
    });
  }

  function trySidePlacement(
    aLeft: number,
    right: number,
    content: DOMRect,
    lineEndCoords: { right: number } | null,
    sideY: number,
    width: number,
    lo: number,
    hi: number,
  ): Placement | null {
    if (aLeft - content.left <= 32 && content.left - SIDE_GAP - width >= lo) {
      return { left: Math.round(content.left - SIDE_GAP - width), top: sideY, below: false };
    }
    if (lineEndCoords && lineEndCoords.right - Math.max(right, aLeft) <= 90 && lineEndCoords.right + SIDE_GAP + width <= Math.min(hi, content.right)) {
      return { left: Math.round(lineEndCoords.right + SIDE_GAP), top: sideY, below: false };
    }
    return null;
  }

  function visibleSuggestionCoords(v: EditorView, s: Suggestion) {
    const a = v.coordsAtPos(s.from, 1) ?? v.coordsAtPos(s.from, -1);
    const b = v.coordsAtPos(s.to, -1) ?? v.coordsAtPos(s.to, 1);
    if (!a || !b) return null;
    const multi = b.top - a.top > 2;
    const top = multi ? a.top : Math.min(a.top, b.top);
    const bottom = multi ? a.bottom : Math.max(a.bottom, b.bottom);
    const desk = v.dom.closest('[data-testid="write-view"]')?.getBoundingClientRect();
    const clip = v.dom.closest('.scroller')?.getBoundingClientRect() ?? desk;
    if (bottom < 0 || top > window.innerHeight) return null;
    if (clip && (bottom < clip.top + 4 || top > clip.bottom - 4)) return null;
    return { a, b, multi, top, bottom, desk };
  }

  function readSuggestionPlacement(v: EditorView): { p: Placement; kind: Suggestion['kind']; guessed: boolean } | null {
    if (!eligible(v)) return null;
    const s = suggestionAt(v.state);
    if (!s) return null;
    const coords = visibleSuggestionCoords(v, s);
    if (!coords) return null;
    const { a, b, multi, top, bottom, desk } = coords;
    const lineEnd = v.moveToLineBoundary(EditorSelection.cursor(s.from, 1), true, true).head;
    const lineEndCoords = v.coordsAtPos(lineEnd, -1);
    const right = multi ? (lineEndCoords ?? a).right : b.right;
    const content = v.contentDOM.getBoundingClientRect();
    const { width, guessed } = measureWidth();
    const minTop = desk?.top ?? 0;
    const lo = Math.max(EDGE, desk ? desk.left + EDGE : EDGE);
    const hi = Math.min(window.innerWidth - EDGE, desk ? desk.right - EDGE : window.innerWidth - EDGE);
    const sideY = Math.max(minTop + EDGE, Math.min(Math.round((top + bottom - BAR_H) / 2), window.innerHeight - BAR_H - EDGE));

    const p =
      trySidePlacement(a.left, right, content, lineEndCoords, sideY, width, lo, hi) ??
      placeAroundProse(v, a, b, right, top, bottom, width, lo, hi, minTop);
    return p ? { p, kind: s.kind, guessed } : null;
  }

  function measure(): void {
    const view = editorView();
    if (!view || pointerDown || dismissed || !eligible(view)) return hide();
    view.requestMeasure({
      key: MEASURE,
      read: readSuggestionPlacement,
      write(r) {
        if (!r) return hide();
        place = r.p;
        kind = r.kind;
        shown = true;
        if (r.guessed) requestAnimationFrame(() => shown && measure());
      },
    });
  }

  function onUpdate(u: ViewUpdate): void {
    if (!shown && !u.selectionSet && !u.focusChanged) return;
    if (isComposing(u.view)) return hide();
    if (u.docChanged) return hide();
    if (u.focusChanged && !u.view.hasFocus) return hide();
    if (u.selectionSet) dismissed = false;
    if (!u.state.selection.main.empty) return hide();
    if (pointerDown) return;
    if (u.selectionSet || u.focusChanged || u.geometryChanged) schedule(shown ? 0 : SETTLE_MS);
  }

  function act(accept: boolean): void {
    const view = editorView();
    if (!view) return;
    if (accept) acceptSuggestion(view);
    else rejectSuggestion(view);
    hide();
    schedule(SETTLE_MS);
  }

  onMount(() => {
    const off = onViewUpdate(onUpdate);
    const down = (e: PointerEvent) => {
      const view = editorView();
      if (view && e.button === 0 && view.dom.contains(e.target as Node)) {
        pointerDown = true;
        hide();
      }
    };
    const up = () => {
      if (!pointerDown) return;
      pointerDown = false;
      schedule(0);
    };
    const key = (e: KeyboardEvent) => {
      if (!shown || e.key !== 'Escape' || isImeKey(e) || !editorView()?.hasFocus) return;
      e.preventDefault();
      e.stopPropagation();
      dismissed = true;
      hide();
    };
    const follow = () => {
      if (shown) measure();
    };
    window.addEventListener('pointerdown', down, true);
    window.addEventListener('pointerup', up, true);
    window.addEventListener('keydown', key, true);
    window.addEventListener('scroll', follow, { capture: true, passive: true });
    window.addEventListener('resize', follow);
    return () => {
      off();
      clearTimeout(timer);
      window.removeEventListener('pointerdown', down, true);
      window.removeEventListener('pointerup', up, true);
      window.removeEventListener('keydown', key, true);
      window.removeEventListener('scroll', follow, true);
      window.removeEventListener('resize', follow);
    };
  });

  $effect(() => {
    void ui.view;
    void editorSession.activeId;
    void ui.settingsOpen;
    void ui.compileOpen;
    void ui.editorMenu;
    untrack(hide);
  });
</script>

{#if shown}
  <div
    bind:this={barEl}
    class="bar"
    class:below={place.below}
    role="toolbar"
    data-chrome="popover"
    aria-label={t(LABEL[kind])}
    data-testid="suggestion-bar"
    data-kind={kind}
    style:left="{place.left}px"
    style:top="{place.top}px"
  >
    <button
      type="button"
      tabindex="-1"
      class="accept"
      data-testid="suggestion-accept"
      aria-label={t('suggest.acceptOne')}
      title="{t('suggest.acceptOne')} · {MENU_KEY}"
      onmousedown={(e) => e.preventDefault()}
      onclick={() => act(true)}
    >
      {t('suggest.accept')}
    </button>
    <span class="dot" aria-hidden="true">·</span>
    <button
      type="button"
      tabindex="-1"
      class="reject"
      data-testid="suggestion-reject"
      aria-label={t('suggest.rejectOne')}
      title="{t('suggest.rejectOne')} · {MENU_KEY}"
      onmousedown={(e) => e.preventDefault()}
      onclick={() => act(false)}
    >
      {t('suggest.reject')}
    </button>
  </div>
{/if}

<style>
  .bar {
    position: fixed;
    z-index: 30;
    display: flex;
    align-items: center;
    gap: 1px;
    height: 32px;
    padding: 0 2px;
    white-space: nowrap;
    background: var(--bg-raise);
    border: 1px solid var(--line);
    border-radius: 8px;
    box-shadow:
      0 0 0 2px var(--bg),
      0 12px 26px -16px var(--shadow);
    animation: bar-in 0.14s var(--ease);
  }
  .bar.below {
    animation-name: bar-in-below;
  }
  @keyframes bar-in {
    from {
      opacity: 0;
      transform: translateY(3px);
    }
  }
  @keyframes bar-in-below {
    from {
      opacity: 0;
      transform: translateY(-3px);
    }
  }
  button {
    min-height: 28px;
    height: 28px;
    padding: 0 10px;
    border-radius: var(--radius-btn);
    font-size: 12px;
    color: var(--ink-2);
  }
  .dot {
    font-size: 12px;
    color: var(--ink-3);
  }
  button:hover {
    background: var(--bg-hover);
  }
  .accept:hover {
    color: var(--koke);
  }
  .reject:hover {
    color: var(--shu);
  }
  @media (prefers-reduced-motion: reduce) {
    .bar,
    .bar.below {
      animation: none;
    }
  }
</style>
