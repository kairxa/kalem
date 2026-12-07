import { RangeSetBuilder, StateEffect, StateField, type EditorState } from '@codemirror/state';
import { Decoration, type DecorationSet, EditorView, ViewPlugin } from '@codemirror/view';
import { imeSafeDecorations } from '../ime';

interface MarkQuery {
  text: string;
  regex: boolean;
  matchCase: boolean;
  wholeWord: boolean;
}

export type SearchMarks = { query: MarkQuery } | { ranges: readonly { from: number; to: number }[] } | null;

const MAX_MARKS = 1000;

let query: RegExp | null = null;

const escape = (text: string) => text.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
function compile(q: MarkQuery): RegExp {
  const body = escape(q.text);
  return new RegExp(q.wholeWord ? `(?<![\\p{L}\\p{N}_])${body}(?![\\p{L}\\p{N}_])` : body, q.matchCase ? 'gu' : 'giu');
}
const views = new Set<EditorView>();
const refresh = StateEffect.define<null>();
const setHits = StateEffect.define<readonly { from: number; to: number }[] | null>();

const hitsField = StateField.define<readonly { from: number; to: number }[] | null>({
  create: () => null,
  update(value, tr) {
    for (const e of tr.effects) if (e.is(setHits)) return e.value;
    if (!value || !tr.docChanged) return value;
    return value.map((r) => ({ from: tr.changes.mapPos(r.from, 1), to: tr.changes.mapPos(r.to, -1) })).filter((r) => r.to > r.from);
  },
});

export function setSearchMarks(what: SearchMarks): void {
  const next = what && 'query' in what && what.query.text ? compile(what.query) : null;
  const hits = what && 'ranges' in what ? what.ranges : null;
  const sameQuery = next === query || (!!next && !!query && next.source === query.source && next.flags === query.flags);
  query = next;
  for (const view of views) {
    const effects: StateEffect<unknown>[] = [];
    if (view.state.field(hitsField, false) !== hits) effects.push(setHits.of(hits));
    if (!sameQuery) effects.push(refresh.of(null));
    if (effects.length) view.dispatch({ effects });
  }
}

const hit = Decoration.mark({ class: 'cm-search-hit' });
const current = Decoration.mark({ class: 'cm-search-hit cm-search-current' });

function scanLineMatches(
  lineFrom: number,
  lineText: string,
  re: RegExp,
  hasBudget: () => boolean,
  add: (from: number, to: number) => void,
) {
  re.lastIndex = 0;
  for (let m = re.exec(lineText); m && hasBudget(); m = re.exec(lineText)) {
    if (!m[0].length) {
      re.lastIndex++;
      continue;
    }
    add(lineFrom + m.index, lineFrom + m.index + m[0].length);
  }
}

function build(view: EditorView): DecorationSet {
  const { state } = view;
  const hits = state.field(hitsField, false) ?? null;
  if (!query && !hits) return Decoration.none;
  const sel = state.selection.main;
  const out = new RangeSetBuilder<Decoration>();
  let n = 0;
  let last = -1;
  const add = (from: number, to: number) => {
    if (from === to || from < last || n >= MAX_MARKS) return;
    out.add(from, to, from === sel.from && to === sel.to ? current : hit);
    last = to;
    n++;
  };
  for (const { from, to } of view.visibleRanges) {
    if (query) {
      for (let pos = from; pos <= to && n < MAX_MARKS; ) {
        const line = state.doc.lineAt(pos);
        scanLineMatches(line.from, line.text, query, () => n < MAX_MARKS, add);
        pos = line.to + 1;
      }
    } else {
      for (const r of hits!) if (r.to > from && r.from < to) add(r.from, r.to);
    }
  }
  return out.finish();
}

const active = (state: EditorState) => !!query || !!state.field(hitsField, false);

const decorations = imeSafeDecorations(build, {
  needsRebuild: (u) =>
    u.transactions.some((tr) => tr.effects.some((e) => e.is(refresh) || e.is(setHits))) ||
    ((active(u.startState) || active(u.state)) && (u.docChanged || u.viewportChanged || u.selectionSet)),
});

const registry = ViewPlugin.fromClass(
  class {
    constructor(readonly view: EditorView) {
      views.add(view);
    }
    destroy() {
      views.delete(this.view);
    }
  },
);

export const searchMarks = [hitsField, decorations, registry];
