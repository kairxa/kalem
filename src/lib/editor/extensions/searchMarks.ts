import { RangeSetBuilder, StateEffect, StateField, type EditorState } from '@codemirror/state';
import { Decoration, type DecorationSet, EditorView, ViewPlugin } from '@codemirror/view';
import { scanFurigana } from '../dialect/furigana';
import { imeSafeDecorations } from '../ime';

interface MarkQuery {
  text: string;
  regex: boolean;
  matchCase: boolean;
  wholeWord: boolean;
}

export type SearchMarks =
  | { query: MarkQuery; activeRange?: { from: number; to: number } | null }
  | { ranges: readonly { from: number; to: number }[]; activeRange?: { from: number; to: number } | null }
  | null;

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
const setActiveRange = StateEffect.define<{ from: number; to: number } | null>();

const activeRangeField = StateField.define<{ from: number; to: number } | null>({
  create: () => null,
  update(value, tr) {
    for (const e of tr.effects) if (e.is(setActiveRange)) return e.value;
    if (!value || !tr.docChanged) return value;
    if (value.from < 0 || value.to > tr.changes.length) return null;
    const from = tr.changes.mapPos(value.from, 1);
    const to = tr.changes.mapPos(value.to, -1);
    return to > from ? { from, to } : null;
  },
});

const hitsField = StateField.define<readonly { from: number; to: number }[] | null>({
  create: () => null,
  update(value, tr) {
    for (const e of tr.effects) if (e.is(setHits)) return e.value;
    if (!value || !tr.docChanged) return value;
    const len = tr.changes.length;
    return value
      .filter((r) => r.from >= 0 && r.to <= len)
      .map((r) => ({ from: tr.changes.mapPos(r.from, 1), to: tr.changes.mapPos(r.to, -1) }))
      .filter((r) => r.to > r.from);
  },
});

type MarkRange = { from: number; to: number };

function isSameQuery(a: RegExp | null, b: RegExp | null): boolean {
  if (a === b) return true;
  return !!a && !!b && a.source === b.source && a.flags === b.flags;
}

function sameRange(a: MarkRange | null, b: MarkRange | null): boolean {
  return a?.from === b?.from && a?.to === b?.to;
}

function nextQuery(what: SearchMarks): RegExp | null {
  return what && 'query' in what && what.query.text ? compile(what.query) : null;
}

export function setSearchMarks(what: SearchMarks): void {
  const next = nextQuery(what);
  const hits = what && 'ranges' in what ? what.ranges : null;
  const activeHit = what?.activeRange ?? null;
  const sameQuery = isSameQuery(next, query);
  query = next;
  for (const view of views) {
    const effects: StateEffect<unknown>[] = [];
    if (view.state.field(hitsField, false) !== hits) effects.push(setHits.of(hits));
    const prevActive = view.state.field(activeRangeField, false) ?? null;
    if (!sameRange(prevActive, activeHit)) effects.push(setActiveRange.of(activeHit));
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

function firstHitIndex(hits: readonly MarkRange[], from: number): number {
  let lo = 0;
  let hi = hits.length;
  while (lo < hi) {
    const mid = (lo + hi) >>> 1;
    if (hits[mid].to <= from) lo = mid + 1;
    else hi = mid;
  }
  return lo;
}

function splitOutsideRuby(state: EditorState, from: number, to: number): [number, number][] {
  const slice = state.doc.sliceString(from, to);
  if (!slice.includes('{') && !slice.includes('|') && !slice.includes('}')) return [[from, to]];
  const line = state.doc.lineAt(from);
  if (to > line.to || !line.text.includes('{') || !line.text.includes('|')) return [[from, to]];
  const spans = scanFurigana(line.text);
  if (!spans.length) return [[from, to]];
  const segs: [number, number][] = [];
  let cur = from;
  for (const sp of spans) {
    const spFrom = line.from + sp.from;
    const spTo = line.from + sp.to;
    if (spTo <= cur) continue;
    if (spFrom >= to) break;
    if (cur < spFrom) segs.push([cur, Math.min(to, spFrom)]);
    const bStart = Math.max(cur, line.from + sp.baseFrom);
    const bEnd = Math.min(to, line.from + sp.baseTo);
    if (bStart < bEnd) segs.push([bStart, bEnd]);
    cur = Math.max(cur, spTo);
  }
  if (cur < to) segs.push([cur, to]);
  return segs;
}

function build(view: EditorView): DecorationSet {
  const { state } = view;
  const hits = state.field(hitsField, false) ?? null;
  if (!query && !hits) return Decoration.none;
  const sel = state.selection.main;
  const activeHit = state.field(activeRangeField, false) ?? null;
  const docLen = state.doc.length;
  const out = new RangeSetBuilder<Decoration>();
  let n = 0;
  let last = -1;
  const add = (from: number, to: number) => {
    if (from < 0 || to > docLen || from >= to || from < last || n >= MAX_MARKS) return;
    const isCur = activeHit ? from === activeHit.from && to === activeHit.to : from === sel.from && to === sel.to;
    const deco = isCur ? current : hit;
    for (const [sFrom, sTo] of splitOutsideRuby(state, from, to)) {
      if (sFrom < last || n >= MAX_MARKS) continue;
      out.add(sFrom, sTo, deco);
      last = sTo;
      n++;
    }
  };
  for (const { from, to } of view.visibleRanges) {
    if (query) {
      for (let pos = from; pos <= to && n < MAX_MARKS; ) {
        const line = state.doc.lineAt(pos);
        scanLineMatches(line.from, line.text, query, () => n < MAX_MARKS, add);
        pos = line.to + 1;
      }
    } else if (hits) {
      for (let i = firstHitIndex(hits, from); i < hits.length && hits[i].from < to && n < MAX_MARKS; i++) {
        add(hits[i].from, hits[i].to);
      }
    }
  }
  return out.finish();
}

const active = (state: EditorState) => !!query || !!state.field(hitsField, false);

const decorations = imeSafeDecorations(build, {
  needsRebuild: (u) =>
    u.transactions.some((tr) => tr.effects.some((e) => e.is(refresh) || e.is(setHits) || e.is(setActiveRange))) ||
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

export const searchMarks = [hitsField, activeRangeField, decorations, registry];
