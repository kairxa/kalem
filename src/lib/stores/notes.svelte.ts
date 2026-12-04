import { syntaxTree } from '@codemirror/language';
import type { EditorView, ViewUpdate } from '@codemirror/view';
import { dialectOf, type CommentInfo, type FootnoteInfo } from '../editor/dialect/state';
import { onViewUpdate } from '../editor/viewUpdates';

class NotesStore {
  comments = $state.raw<CommentInfo[]>([]);
  footnotes = $state.raw<FootnoteInfo[]>([]);
  focus = $state.raw<{ id: string; fresh: boolean } | null>(null);
  writing = $state<string | null>(null);

  #view: EditorView | null = null;
  #frame = 0;
  #none = false;

  refresh(view: EditorView | null): void {
    cancelAnimationFrame(this.#frame);
    this.#frame = 0;
    this.#view = view;
    if (!view || !view.dom.isConnected) {
      if (this.comments.length) this.comments = [];
      if (this.footnotes.length) this.footnotes = [];
      return;
    }
    const index = dialectOf(view.state);
    this.#none = index.complete && !index.comments.length && !index.footnotes.length;
    const { from, to } = view.viewport;
    const near = (pos: number) => pos >= from && pos <= to;
    const keep = (id: string) => id === this.focus?.id || id === this.writing;
    const comments = index.comments.filter((c) => near(c.anchor) || keep(c.id));
    const footnotes = index.footnotes.filter((f) => near(f.refs[0].from) || keep(f.id));
    if (!sameComments(comments, this.comments)) this.comments = comments;
    if (!sameFootnotes(footnotes, this.footnotes)) this.footnotes = footnotes;
  }

  schedule(view: EditorView | null): void {
    this.#view = view;
    if (this.#frame) return;
    this.#frame = requestAnimationFrame(() => {
      this.#frame = 0;
      this.refresh(this.#view);
    });
  }

  requestFocus(id: string, fresh: boolean): void {
    this.focus = { id, fresh };
  }

  follow(view: () => EditorView | null): () => void {
    const off = onViewUpdate((u) => {
      if (this.#none && !this.#frame && !u.viewportChanged && plainEdit(u)) return;
      if (u.docChanged || u.viewportChanged || syntaxTree(u.startState) !== syntaxTree(u.state)) this.schedule(u.view);
    });
    this.schedule(view());
    return () => {
      off();
      cancelAnimationFrame(this.#frame);
      this.#frame = 0;
    };
  }
}

const DIALECT = /[{}[\]^<>+\-~=\n]/;

function plainEdit(u: ViewUpdate): boolean {
  let plain = true;
  u.changes.iterChanges((fromA, toA, _fromB, _toB, text) => {
    if (!plain) return;
    if ((text.length && DIALECT.test(text.sliceString(0))) || (toA > fromA && DIALECT.test(u.startState.sliceDoc(fromA, toA)))) plain = false;
  });
  return plain;
}

function sameComments(a: CommentInfo[], b: CommentInfo[]): boolean {
  return a.length === b.length && a.every((c, i) => c.id === b[i].id && c.anchor === b[i].anchor && c.from === b[i].from && c.to === b[i].to && c.text === b[i].text);
}

function sameFootnotes(a: FootnoteInfo[], b: FootnoteInfo[]): boolean {
  return a.length === b.length && a.every((f, i) => f.id === b[i].id && f.number === b[i].number && f.text === b[i].text && f.refs[0].from === b[i].refs[0].from && f.def?.textFrom === b[i].def?.textFrom && f.continued === b[i].continued);
}

export const notes = new NotesStore();
