import { isolateHistory } from '@codemirror/commands';
import { Annotation, ChangeSet, Transaction, type ChangeSpec, type Text } from '@codemirror/state';
import type { EditorView } from '@codemirror/view';

export const noteEdit = Annotation.define<boolean>();

export class NoteSession {
  #start: Text;
  #doc: Text;
  #changes: ChangeSet;

  constructor(
    readonly view: EditorView,
    readonly userEvent: string,
  ) {
    this.#start = this.#doc = view.state.doc;
    this.#changes = ChangeSet.empty(this.#start.length);
  }

  get changed(): boolean {
    return !this.#changes.empty;
  }

  #sync(): void {
    const doc = this.view.state.doc;
    if (doc === this.#doc) return;
    this.#start = this.#doc = doc;
    this.#changes = ChangeSet.empty(doc.length);
  }

  edit(changes: ChangeSpec): void {
    this.#sync();
    const state = this.view.state;
    const set = state.changes(changes);
    if (set.empty) return;
    this.view.dispatch({ changes: set, userEvent: this.userEvent, annotations: [Transaction.addToHistory.of(false), noteEdit.of(true)] });
    this.#changes = this.#changes.compose(set);
    this.#doc = this.view.state.doc;
  }

  commit(): void {
    if (this.view.state.doc !== this.#doc || this.#changes.empty) {
      this.#sync();
      return;
    }
    const net = this.#changes;
    const sel = this.view.state.selection;
    this.view.dispatch({ changes: net.invert(this.#start), annotations: [Transaction.addToHistory.of(false), noteEdit.of(true)] });
    this.view.dispatch({ changes: net, selection: sel, userEvent: this.userEvent, annotations: [isolateHistory.of('full'), noteEdit.of(true)] });
    this.#start = this.#doc = this.view.state.doc;
    this.#changes = ChangeSet.empty(this.#start.length);
  }
}
