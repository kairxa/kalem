import { isolateHistory } from '@codemirror/commands';
import { ChangeSet, EditorSelection, Transaction, type ChangeSpec, type EditorState, type Text } from '@codemirror/state';
import type { EditorView } from '@codemirror/view';
import { dialectFull, dialectOf } from './dialect/state';
import type { CriticSpan } from './dialect/types';
import { isComposing } from './ime';
import { noteTag, resolveListeners, type Resolve } from './extensions';

export type SuggestionKind = 'insert' | 'delete' | 'substitute';
export type Suggestion = CriticSpan & { kind: SuggestionKind };

const isSuggestion = (s: CriticSpan): s is Suggestion => s.kind === 'insert' || s.kind === 'delete' || s.kind === 'substitute';

export function suggestionsOf(state: EditorState, whole = false): Suggestion[] {
  return (whole ? dialectFull(state) : dialectOf(state, 50)).critic.filter(isSuggestion);
}

export function suggestionAt(state: EditorState, pos = state.selection.main.head): Suggestion | null {
  return suggestionsOf(state).find((s) => s.from <= pos && pos <= s.to) ?? null;
}

function result(state: EditorState, s: Suggestion, accept: boolean): string {
  const old = s.kind === 'substitute' ? state.sliceDoc(s.innerFrom, s.arrow!) : state.sliceDoc(s.innerFrom, s.innerTo);
  const neu = s.kind === 'substitute' ? state.sliceDoc(s.arrow! + 2, s.innerTo) : old;
  if (s.kind === 'insert') return accept ? neu : '';
  if (s.kind === 'delete') return accept ? '' : old;
  return accept ? neu : old;
}

function tidyAt(doc: Text, p: number): { from: number; to: number } | null {
  const line = doc.lineAt(p);
  const before = p > line.from ? doc.sliceString(p - 1, p) : '';
  const after = p < line.to ? doc.sliceString(p, p + 1) : '';
  const sp = (c: string) => c === ' ' || c === '\t';
  if ((sp(before) || !before) && sp(after)) return { from: p, to: p + 1 };
  if (!after && sp(before)) return { from: p - 1, to: p };
  return null;
}

function settle(state: EditorState, list: Suggestion[], accept: boolean, extra: ChangeSpec[] = []): ChangeSet {
  const raw = list.map((s) => ({ from: s.from, to: s.to, insert: result(state, s, accept) }));
  let changes = state.changes([...raw, ...extra]);
  let doc = changes.apply(state.doc);
  let points = raw.filter((c) => !c.insert).map((c) => changes.mapPos(c.from, -1));
  for (let i = 0; i < points.length; i++) {
    const fix = tidyAt(doc, points[i]);
    if (!fix) continue;
    const f = ChangeSet.of([fix], doc.length);
    doc = f.apply(doc);
    changes = changes.compose(f);
    points = points.map((p) => f.mapPos(p, -1));
  }
  return changes;
}

function blocked(view: EditorView): boolean {
  return view.state.readOnly || isComposing(view);
}

function run(view: EditorView, list: Suggestion[], accept: boolean, event: string): boolean {
  if (blocked(view) || !list.length) return false;
  const { state } = view;
  const { commentAt } = dialectFull(state);
  const r: Resolve = {
    view,
    state,
    accept,
    spans: list.map((span) => {
      const c = commentAt.get(span.to);
      return { span, follower: c && !c.highlight && noteTag(c.text) ? c : null };
    }),
    undoable: true,
  };
  const ls = [...resolveListeners];
  const set = settle(state, list, accept, ls.flatMap((l) => l.changes?.(r) ?? []));
  const head = state.selection.main.head;
  view.dispatch({
    changes: set,
    selection: EditorSelection.cursor(set.mapPos(head, 1)),
    userEvent: `input.suggestion.${event}`,
    annotations: r.undoable ? isolateHistory.of('full') : Transaction.addToHistory.of(false),
  });
  r.applied = set;
  for (const l of ls) void l.after?.(r, view.state);
  return true;
}

export function acceptSuggestion(view: EditorView, at?: number): boolean {
  const s = suggestionAt(view.state, at);
  return !!s && run(view, [s], true, 'accept');
}

export function rejectSuggestion(view: EditorView, at?: number): boolean {
  const s = suggestionAt(view.state, at);
  return !!s && run(view, [s], false, 'reject');
}

export function acceptAll(view: EditorView): boolean {
  return run(view, suggestionsOf(view.state, true), true, 'accept');
}

export function rejectAll(view: EditorView): boolean {
  return run(view, suggestionsOf(view.state, true), false, 'reject');
}
