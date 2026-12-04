import { redo, undo } from '@codemirror/commands';
import { MapMode, type Text } from '@codemirror/state';
import type { EditorView, ViewUpdate } from '@codemirror/view';
import { noteEdit, NoteSession } from '../../editor/noteSession';
import { focusedNote, setNoteFocus } from '../../editor/extensions/noteFocus';
import { onViewUpdate } from '../../editor/viewUpdates';

export interface NoteTarget {
  userEvent: string;
  text(view: EditorView): string | null;
  write(view: EditorView, text: string, session: NoteSession): void;
  remove(view: EditorView): void;
  caretAfter(view: EditorView): number | null;
  id: string;
  quiet?: boolean;
  relayout?: () => void;
  at?(view: EditorView): number | null;
  idAt?(view: EditorView, pos: number): string | null;
  resync?(text: string): void;
}

export class NoteEditing {
  #session: NoteSession | null = null;
  #created: Text | null = null;
  #bound: number | null = null;
  #off: (() => void) | null = null;

  constructor(
    readonly view: () => EditorView | null,
    readonly target: () => NoteTarget,
  ) {}

  get active(): boolean {
    return !!this.#session;
  }

  get bound(): number | null {
    return this.#session ? this.#bound : null;
  }

  begin(fresh: boolean): void {
    const view = this.view();
    if (!view || this.#session) return;
    this.#session = new NoteSession(view, this.target().userEvent);
    this.#created = fresh ? view.state.doc : null;
    const target = this.target();
    this.#bound = target.at?.(view) ?? null;
    this.#off?.();
    this.#off = onViewUpdate((u) => this.#follow(u));
    if (target.quiet) {
      view.dispatch({ effects: setNoteFocus.of(target.id) });
      target.relayout?.();
    }
  }

  input(text: string): void {
    const view = this.view();
    if (!view) return;
    if (!this.#session) this.begin(false);
    this.target().write(view, text, this.#session!);
  }

  end(next?: EventTarget | null): void {
    const view = this.view();
    const session = this.#session;
    this.#stop();
    const created = this.#created;
    this.#created = null;
    this.#unfocus();
    if (!view || !session) return;
    session.commit();
    const text = this.target().text(view);
    if (text === null || text.trim() !== '') return;
    const box = next instanceof Element ? next.closest('[data-note-id]') : null;
    if (created && view.state.doc.eq(created)) undo(view);
    else this.target().remove(view);
    if (box)
      requestAnimationFrame(() => {
        const a = document.activeElement;
        if (!a || a === document.body || !box.isConnected || box.contains(a)) view.focus();
      });
  }

  leave(): void {
    const view = this.view();
    const target = this.target();
    const caret = view && target.text(view) !== null && target.text(view)!.trim() !== '' ? target.caretAfter(view) : null;
    this.end();
    if (!view) return;
    if (caret !== null && caret <= view.state.doc.length) view.dispatch({ selection: { anchor: caret }, scrollIntoView: true, userEvent: 'select' });
    view.focus();
  }

  key(e: KeyboardEvent): boolean {
    if (e.isComposing || e.keyCode === 229) return false;
    const view = this.view();
    if (!view) return false;
    if (e.key === 'Enter' || e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      this.leave();
      return true;
    }
    const mod = e.ctrlKey || e.metaKey;
    const k = e.key.toLowerCase();
    if (mod && !e.altKey && (k === 'z' || k === 'y')) {
      e.preventDefault();
      this.#session?.commit();
      this.#created = null;
      if (k === 'y' || e.shiftKey) redo(view);
      else undo(view);
      return true;
    }
    return false;
  }

  settle(): void {
    this.#session?.commit();
    this.#stop();
    this.#created = null;
    this.#unfocus();
  }

  #stop(): void {
    this.#session = null;
    this.#off?.();
    this.#off = null;
  }

  #follow(u: ViewUpdate): void {
    const view = this.view();
    if (!this.#session || u.view !== view || !u.docChanged) return;
    if (this.#bound !== null) this.#bound = u.changes.mapPos(this.#bound, 1, MapMode.TrackDel);
    if (u.transactions.every((tr) => !tr.docChanged || tr.annotation(noteEdit))) return;
    queueMicrotask(() => this.#outside());
  }

  #outside(): void {
    const view = this.view();
    if (!view || !this.#session) return;
    const target = this.target();
    const text = target.text(view);
    const gone = text === null || (target.at ? this.#bound === null || target.idAt?.(view, this.#bound) !== target.id : false);
    if (gone) {
      this.#created = null;
      view.focus();
      return;
    }
    target.resync?.(text);
  }

  release(): void {
    this.view()?.focus();
  }

  #unfocus(): void {
    const view = this.view();
    const target = this.target();
    if (!view || focusedNote(view.state) !== target.id) return;
    view.dispatch({ effects: setNoteFocus.of(null) });
    target.relayout?.();
  }
}
