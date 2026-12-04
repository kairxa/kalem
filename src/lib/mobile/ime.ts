import { editorView } from '../editor/codemirror';
import { onViewUpdate } from '../editor/viewUpdates';
import { ui } from '../stores/ui.svelte';
import { mobile } from './hooks.svelte';

declare global {
  interface Window {
    __kalemOnImeInset?: (imePx: number, nativeResized?: boolean, fullHeightDp?: number) => void;
  }
}

function positionCaret(): void {
  const view = editorView();
  if (!view || !view.dom.isConnected || !mobile.kbOpen || mobile.marginOpen) return;
  const scroller = view.dom.closest<HTMLElement>('.scroller');
  if (!scroller) return;
  const head = view.state.selection.main.head;
  const coords = view.coordsAtPos(head);
  if (!coords) return;
  const rect = scroller.getBoundingClientRect();
  if (rect.height <= 0) return;
  const targetRatio = ui.focus ? 0.5 : 0.65;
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

  const applyInset = (imePx: number, nativeResized: boolean, fullHeightDp?: number): void => {
    const px = Math.max(0, Math.round(imePx));
    const prevPx = mobile.kbPx;
    mobile.kbPx = px;
    mobile.kbOffsetPx = nativeResized ? 0 : px;
    mobile.kbOpen = px > 0;
    mobile.imeFreeHeight = px > 0 && nativeResized && fullHeightDp && fullHeightDp > 0 ? Math.round(fullHeightDp) : null;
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

  const syncVisualViewport = (): void => {
    if (nativeBridgeActive) return;
    const vv = window.visualViewport;
    if (!vv) return;
    const delta = Math.max(0, Math.round(window.innerHeight - vv.height - vv.offsetTop));
    applyInset(delta > 60 ? delta : 0, false);
  };

  const offView = onViewUpdate((u) => {
    if (!mobile.kbOpen || !u.docChanged) return;
    keepCaretVisible();
  });

  root.style.setProperty('--kb', '0px');
  root.style.setProperty('--kb-inset', '0px');
  root.dataset.kb = 'closed';

  const vv = window.visualViewport;
  vv?.addEventListener('resize', syncVisualViewport);
  vv?.addEventListener('scroll', syncVisualViewport);

  return () => {
    offView();
    vv?.removeEventListener('resize', syncVisualViewport);
    vv?.removeEventListener('scroll', syncVisualViewport);
    delete window.__kalemOnImeInset;
  };
}
