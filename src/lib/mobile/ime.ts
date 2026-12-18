import { editorView } from '../editor/codemirror';
import { isComposing } from '../editor/ime';
import { shouldTypewriterCenter } from '../editor/extensions/typewriter';
import { onViewUpdate } from '../editor/viewUpdates';
import { settings } from '../stores/settings.svelte';
import { ui } from '../stores/ui.svelte';
import { mobile } from './hooks.svelte';

declare global {
  interface Window {
    __kalemOnImeInset?: (imePx: number, nativeResized?: boolean, fullHeightDp?: number) => void;
  }
}

const STORYBOARD_SCROLL_ROOTS =
  '[data-testid="storyboard-inspector"], [data-testid="sketch-script-panel"], [data-testid="storyboard-layout-popover"]';

function findScrollContainer(el: HTMLElement, stopAt: HTMLElement): HTMLElement | null {
  let cur: HTMLElement | null = el.parentElement;
  while (cur) {
    const oy = getComputedStyle(cur).overflowY;
    if (oy === 'auto' || oy === 'scroll') return cur;
    if (cur === stopAt) break;
    cur = cur.parentElement;
  }
  return null;
}

function positionStoryboardField(): boolean {
  if (!mobile.kbOpen) return false;
  const active = document.activeElement;
  if (!(active instanceof HTMLInputElement || active instanceof HTMLTextAreaElement)) return false;
  const root = active.closest<HTMLElement>(STORYBOARD_SCROLL_ROOTS);
  if (!root) return false;
  const scroller = findScrollContainer(active, root);
  if (!scroller) return true;
  const sRect = scroller.getBoundingClientRect();
  if (sRect.height <= 0) return true;
  const fRect = active.getBoundingClientRect();
  if (fRect.top >= sRect.top + 12 && fRect.bottom <= sRect.bottom - 12) return true;
  const fieldMid = (fRect.top + fRect.bottom) / 2;
  const targetY = sRect.top + sRect.height * 0.5;
  const delta = fieldMid - targetY;
  const maxScroll = Math.max(0, scroller.scrollHeight - scroller.clientHeight);
  scroller.scrollTop = Math.max(0, Math.min(maxScroll, scroller.scrollTop + delta));
  return true;
}

function positionCaret(): void {
  if (positionStoryboardField()) return;
  const view = editorView();
  if (!view || !view.dom.isConnected || !mobile.kbOpen || mobile.marginOpen) return;
  const scroller = view.dom.closest<HTMLElement>('.scroller');
  if (!scroller) return;
  const head = view.state.selection.main.head;
  const coords = view.coordsAtPos(head);
  if (!coords) return;
  const rect = scroller.getBoundingClientRect();
  if (rect.height <= 0) return;
  const targetRatio = settings.typewriterScroll ? 0.45 : ui.focus ? 0.5 : 0.65;
  const targetY = rect.top + rect.height * targetRatio;
  const caretMid = (coords.top + coords.bottom) / 2;
  const delta = caretMid - targetY;
  if (Math.abs(delta) > 6) {
    const maxScroll = Math.max(0, scroller.scrollHeight - scroller.clientHeight);
    mobile.imeScrollAt = performance.now();
    scroller.scrollTop = Math.max(0, Math.min(maxScroll, scroller.scrollTop + delta));
    mobile.imeScrollTick += 1;
  }
}

function keepCaretVisible(): void {
  requestAnimationFrame(() => {
    requestAnimationFrame(() => {
      positionCaret();
    });
  });
}

export function installImeBridge(): () => void {
  const root = document.documentElement;
  let nativeBridgeActive = false;
  let lastFullWidth = window.innerWidth;
  let lastFullHeight = window.innerHeight;

  const isEditingFocused = (): boolean => {
    const el = document.activeElement;
    return (
      el instanceof HTMLInputElement ||
      el instanceof HTMLTextAreaElement ||
      (el instanceof HTMLElement && el.isContentEditable)
    );
  };

  const applyInset = (imePx: number, nativeResized: boolean, fullHeightDp?: number): void => {
    const px = Math.max(0, Math.round(imePx));
    const prevPx = mobile.kbPx;
    const wasOpen = mobile.kbOpen;
    mobile.kbPx = px;
    mobile.kbOffsetPx = nativeResized ? 0 : px;
    mobile.kbOpen = px > 0;
    mobile.imeFreeHeight = px > 0 && nativeResized && fullHeightDp && fullHeightDp > 0 ? Math.round(fullHeightDp) : null;
    if (wasOpen && px === 0) mobile.markKbClosed();
    root.style.setProperty('--kb-inset', `${px}px`);
    root.style.setProperty('--kb', nativeResized ? '0px' : `${px}px`);
    root.dataset.kb = px > 0 ? 'open' : 'closed';
    mobile.syncViewport();
    if (px > prevPx) keepCaretVisible();
  };

  window.__kalemOnImeInset = (imePx: number, nativeResized = false, fullHeightDp?: number) => {
    nativeBridgeActive = true;
    applyInset(imePx, nativeResized, fullHeightDp);
  };

  const resetWindowScroll = (): void => {
    if (window.scrollY !== 0 || window.scrollX !== 0) {
      window.scrollTo(0, 0);
    }
  };

  const syncVisualViewport = (): void => {
    if (nativeBridgeActive) return;
    const vv = window.visualViewport;
    if (!vv) return;
    if (window.scrollY !== 0 || vv.offsetTop > 0) {
      resetWindowScroll();
      requestAnimationFrame(resetWindowScroll);
    }
    const w = window.innerWidth;
    const h = window.innerHeight;
    if (w !== lastFullWidth) {
      lastFullWidth = w;
      lastFullHeight = h;
    } else if (h >= lastFullHeight) {
      lastFullHeight = h;
    }
    const delta = Math.max(0, Math.round(h - vv.height));
    if (delta > 60) {
      applyInset(delta, false);
      return;
    }
    const resizedDelta = Math.max(0, Math.round(lastFullHeight - h));
    if (resizedDelta > 120 && (isEditingFocused() || mobile.kbOpen)) {
      applyInset(resizedDelta, true, lastFullHeight);
      return;
    }
    applyInset(0, false);
  };

  const offView = onViewUpdate((u) => {
    if (!mobile.kbOpen) return;
    if (settings.typewriterScroll) {
      if (isComposing(u.view) || !shouldTypewriterCenter(u.transactions)) return;
      keepCaretVisible();
      return;
    }
    if (!u.docChanged) return;
    keepCaretVisible();
  });

  root.style.setProperty('--kb', '0px');
  root.style.setProperty('--kb-inset', '0px');
  root.dataset.kb = 'closed';

  const onFocusIn = (e: FocusEvent): void => {
    if (!mobile.kbOpen) return;
    const el = e.target;
    if (!(el instanceof HTMLInputElement || el instanceof HTMLTextAreaElement)) return;
    if (!el.closest(STORYBOARD_SCROLL_ROOTS)) return;
    keepCaretVisible();
  };

  const vv = window.visualViewport;
  vv?.addEventListener('resize', syncVisualViewport);
  vv?.addEventListener('scroll', syncVisualViewport);
  window.addEventListener('scroll', resetWindowScroll, { passive: true });
  document.addEventListener('focusin', onFocusIn);

  return () => {
    offView();
    vv?.removeEventListener('resize', syncVisualViewport);
    vv?.removeEventListener('scroll', syncVisualViewport);
    window.removeEventListener('scroll', resetWindowScroll);
    document.removeEventListener('focusin', onFocusIn);
    delete window.__kalemOnImeInset;
  };
}
