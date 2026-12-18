import { type Extension, type Transaction } from '@codemirror/state';
import { EditorView, ViewPlugin, type ViewUpdate } from '@codemirror/view';
import { isComposing } from '../ime';
import { noteEdit } from '../noteSession';

let programmaticScrollAt = -Infinity;

export function markProgrammaticEditorScroll(): void {
  programmaticScrollAt = performance.now();
}

export function isRecentProgrammaticEditorScroll(windowMs = 240): boolean {
  return performance.now() - programmaticScrollAt < windowMs;
}

export function shouldTypewriterCenter(transactions: readonly Transaction[]): boolean {
  for (const tr of transactions) {
    if (tr.annotation(noteEdit)) continue;
    if (tr.isUserEvent('input') || tr.isUserEvent('delete') || tr.isUserEvent('undo') || tr.isUserEvent('redo')) {
      return true;
    }
    if (tr.isUserEvent('select') && !tr.isUserEvent('select.pointer') && !tr.isUserEvent('select.search')) {
      return true;
    }
  }
  return false;
}

export function createTypewriterExtension(isMobileKbOpen: () => boolean): Extension {
  return ViewPlugin.fromClass(
    class {
      #raf: number | null = null;
      #pendingAfterCompose = false;
      #scroller: HTMLElement | null = null;
      #cancelScroll = () => {
        if (this.#raf !== null) {
          cancelAnimationFrame(this.#raf);
          this.#raf = null;
        }
      };

      constructor(view: EditorView) {
        this.#attachScroller(view);
      }

      #attachScroller(view: EditorView): void {
        const next = view.dom.closest<HTMLElement>('.scroller');
        if (next === this.#scroller) return;
        this.#detachScroller();
        this.#scroller = next;
        if (!next) return;
        next.addEventListener('wheel', this.#cancelScroll, { passive: true });
        next.addEventListener('touchmove', this.#cancelScroll, { passive: true });
        next.addEventListener('pointerdown', this.#cancelScroll, { passive: true });
      }

      #detachScroller(): void {
        if (!this.#scroller) return;
        this.#scroller.removeEventListener('wheel', this.#cancelScroll);
        this.#scroller.removeEventListener('touchmove', this.#cancelScroll);
        this.#scroller.removeEventListener('pointerdown', this.#cancelScroll);
        this.#scroller = null;
      }

      #scheduleCenter(view: EditorView): void {
        if (isMobileKbOpen()) return;
        if (this.#raf !== null) cancelAnimationFrame(this.#raf);
        this.#raf = requestAnimationFrame(() => {
          this.#raf = null;
          if (!view.dom.isConnected || isMobileKbOpen() || isComposing(view)) return;
          this.#attachScroller(view);
          const scroller = this.#scroller;
          if (!scroller) return;
          const rect = scroller.getBoundingClientRect();
          if (rect.height <= 0) return;
          const sel = view.state.selection.main;
          const coords = view.coordsAtPos(sel.head, sel.assoc === 0 ? undefined : sel.assoc);
          if (!coords) return;
          const targetY = rect.top + rect.height * 0.45;
          const caretMid = (coords.top + coords.bottom) / 2;
          const delta = caretMid - targetY;
          if (Math.abs(delta) <= 6) return;
          const maxScroll = Math.max(0, scroller.scrollHeight - scroller.clientHeight);
          const nextTop = Math.max(0, Math.min(maxScroll, scroller.scrollTop + delta));
          if (Math.abs(nextTop - scroller.scrollTop) <= 1) return;
          markProgrammaticEditorScroll();
          scroller.scrollTop = nextTop;
        });
      }

      update(u: ViewUpdate): void {
        if (!shouldTypewriterCenter(u.transactions)) return;
        if (isComposing(u.view)) {
          this.#pendingAfterCompose = true;
          return;
        }
        this.#pendingAfterCompose = false;
        this.#scheduleCenter(u.view);
      }

      reconcileAfterCompose(view: EditorView): void {
        if (!this.#pendingAfterCompose) return;
        this.#pendingAfterCompose = false;
        this.#scheduleCenter(view);
      }

      destroy(): void {
        this.#cancelScroll();
        this.#detachScroller();
      }
    },
    {
      eventHandlers: {
        compositionend(_e, view) {
          this.reconcileAfterCompose(view);
        },
      },
    },
  );
}
