import { syntaxTree } from '@codemirror/language';
import { Facet, StateEffect, StateField, type EditorState, type Extension, type Range, type Transaction } from '@codemirror/state';
import { Decoration, EditorView, ViewPlugin, type DecorationSet } from '@codemirror/view';
import { messages } from '../../i18n';
import { imeRebuild, isComposing } from '../ime';
import { editorLocale } from '../locale';

export interface RevisionMarkRange {
  from: number;
  to: number;
  round: number;
}

export interface RevisionMarksValue {
  text: string;
  marks: readonly RevisionMarkRange[];
  current: number | null;
}

export const setRevisionMarks = StateEffect.define<RevisionMarksValue>();

const revisionRound = Facet.define<number | null, number | null>({ combine: (v) => v[0] ?? null });

export const slotOf = (n: number) => ((((n - 1) % 4) + 4) % 4) + 1;

const markCache = new Map<string, Decoration>();
function markOf(round: number, state: EditorState): Decoration {
  const locale = state.facet(editorLocale);
  const key = `${locale}|${round}`;
  let deco = markCache.get(key);
  if (!deco) {
    const title = messages[locale]['revision.markTitle'].replace('{n}', String(round));
    deco = Decoration.mark({ class: `cm-rev cm-rev-${slotOf(round)}`, attributes: { 'data-round': String(round), title }, round });
    markCache.set(key, deco);
  }
  return deco;
}
const roundOf = (deco: Decoration): number => deco.spec.round as number;

const PENDING = Decoration.mark({});

interface RevisionState {
  deco: DecorationSet;
  current: number | null;
  pending: DecorationSet;
}

const viewOfState = new WeakMap<EditorState, EditorView>();
const stateTracker = ViewPlugin.define((view) => {
  viewOfState.set(view.state, view);
  return {
    update(u) {
      viewOfState.set(u.state, u.view);
    },
  };
});

function composingAt(tr: Transaction): boolean {
  if (tr.isUserEvent('input.type.compose')) return true;
  const view = viewOfState.get(tr.startState);
  return !!view && isComposing(view);
}

function positionsOf(state: EditorState, marks: readonly RevisionMarkRange[]): RevisionMarkRange[] {
  if (state.lineBreak !== '\r\n') return marks.map((m) => ({ ...m }));
  const text = state.sliceDoc();
  let next = text.indexOf('\r\n');
  let crlf = 0;
  const pos = (offset: number) => {
    while (next >= 0 && next + 2 <= offset) {
      crlf++;
      next = text.indexOf('\r\n', next + 2);
    }
    return offset - crlf;
  };
  return [...marks].sort((a, b) => a.from - b.from).map((m) => ({ from: pos(m.from), to: pos(m.to), round: m.round }));
}

function buildMarks(state: EditorState, marks: readonly RevisionMarkRange[]): DecorationSet {
  const len = state.doc.length;
  const ranges: Range<Decoration>[] = [];
  for (const m of positionsOf(state, marks)) {
    const from = Math.max(0, Math.min(m.from, len));
    const to = Math.max(from, Math.min(m.to, len));
    if (to > from) ranges.push(markOf(m.round, state).range(from, to));
  }
  return Decoration.set(ranges, true);
}

const blank = (text: string) => !/[^ \t]/.test(text);

function annotations(state: EditorState, from: number, to: number): [number, number][] {
  const out: [number, number][] = [];
  syntaxTree(state).iterate({
    from,
    to,
    enter: (node) => {
      if (node.to <= from || node.from >= to) return;
      if (node.name === 'CriticComment') {
        out.push([node.from, node.to]);
        return false;
      }
      if (node.name === 'CriticMark' && node.node.parent?.name === 'CriticHighlight') out.push([node.from, node.to]);
    },
  });
  return out;
}

function without(parts: [number, number][], holes: [number, number][]): [number, number][] {
  if (!holes.length) return parts;
  const out: [number, number][] = [];
  for (const [a0, b] of parts) {
    let a = a0;
    for (const [h0, h1] of holes) {
      if (h1 <= a || h0 >= b) continue;
      if (h0 > a) out.push([a, h0]);
      a = Math.max(a, h1);
    }
    if (a < b) out.push([a, b]);
  }
  return out;
}

function textParts(state: EditorState, from: number, to: number): [number, number][] {
  const out: [number, number][] = [];
  const doc = state.doc;
  let line = doc.lineAt(from);
  for (;;) {
    const isBlank = blank(line.text);
    const a = Math.max(from, line.from);
    const b = Math.min(to, line.to);
    if (!isBlank && b > a) out.push([a, b]);
    if (line.to < to && line.number < doc.lines) {
      const next = doc.line(line.number + 1);
      if (line.to >= from && !isBlank && !blank(next.text)) out.push([line.to, line.to + 1]);
      line = next;
    } else break;
  }
  const joined: [number, number][] = [];
  for (const p of out) {
    const last = joined[joined.length - 1];
    if (last && last[1] === p[0]) last[1] = p[1];
    else joined.push([...p]);
  }
  if (!joined.length) return joined;
  return without(joined, annotations(state, joined[0][0], joined[joined.length - 1][1]));
}

function colour(set: DecorationSet, state: EditorState, from: number, to: number, round: number): DecorationSet {
  const remove = new Set<string>();
  const add: Range<Decoration>[] = [];
  const mark = markOf(round, state);
  let lo = from;
  let hi = to;
  const parts = textParts(state, from, to);
  set.between(Math.max(0, from - 1), Math.min(state.doc.length, to + 1), (a, b, deco) => {
    const r = roundOf(deco);
    const overlaps = a < to && b > from;
    const touches = b === from || a === to;
    if (!overlaps && !touches) return;
    if (r === round && (overlaps || (touches && parts.length))) {
      remove.add(`${a}:${b}:${r}`);
      if (a < lo) lo = a;
      if (b > hi) hi = b;
      if (a < from) add.push(mark.range(a, from));
      if (b > to) add.push(mark.range(to, b));
    } else if (overlaps) {
      remove.add(`${a}:${b}:${r}`);
      if (a < from) add.push(deco.range(a, from));
      if (b > to) add.push(deco.range(to, b));
    }
  });
  for (const [a, b] of parts) add.push(mark.range(a, b));
  const own = add.filter((r) => r.value === mark).sort((x, y) => x.from - y.from);
  const merged: Range<Decoration>[] = add.filter((r) => r.value !== mark);
  for (const r of own) {
    const last = merged.length ? merged[merged.length - 1] : null;
    if (last && last.value === mark && last.to >= r.from) merged[merged.length - 1] = mark.range(last.from, Math.max(last.to, r.to));
    else merged.push(r);
  }
  if (!remove.size && !merged.length) return set;
  return set.update({
    filter: (a, b, deco) => !remove.has(`${a}:${b}:${roundOf(deco)}`),
    filterFrom: Math.max(0, lo - 1),
    filterTo: Math.min(state.doc.length, hi + 1),
    add: merged.filter((r) => r.to > r.from),
    sort: true,
  });
}

function retitle(set: DecorationSet, state: EditorState): DecorationSet {
  const ranges: Range<Decoration>[] = [];
  for (let it = set.iter(); it.value; it.next()) ranges.push(markOf(roundOf(it.value), state).range(it.from, it.to));
  return Decoration.set(ranges);
}

function applyRevisionDocChange(
  tr: Transaction,
  deco: DecorationSet,
  pending: DecorationSet,
  current: number | null,
): { deco: DecorationSet; pending: DecorationSet } {
  deco = deco.map(tr.changes);
  pending = pending.map(tr.changes);
  if (composingAt(tr)) {
    const add: Range<Decoration>[] = [];
    tr.changes.iterChangedRanges((_fa, _ta, fb, tb) => {
      if (tb > fb) add.push(PENDING.range(fb, tb));
    });
    if (add.length) pending = pending.update({ add, sort: true });
    return { deco, pending };
  }
  const restored = tr.isUserEvent('undo') || tr.isUserEvent('redo') || tr.isUserEvent('move.drop');
  if (current !== null && !restored) {
    const inserted: [number, number][] = [];
    tr.changes.iterChangedRanges((_fa, _ta, fb, tb) => {
      if (tb > fb) inserted.push([fb, tb]);
    });
    for (const [a, b] of inserted) deco = colour(deco, tr.state, a, b, current);
  }
  return { deco, pending };
}

export const revisionField = StateField.define<RevisionState>({
  create: (state) => ({ deco: Decoration.none, current: state.facet(revisionRound), pending: Decoration.none }),
  update(value, tr) {
    let { deco, current, pending } = value;
    const round = tr.state.facet(revisionRound);
    if (round !== tr.startState.facet(revisionRound)) current = round;
    let answered = false;
    for (const e of tr.effects) {
      if (!e.is(setRevisionMarks)) continue;
      if (e.value.text !== tr.state.sliceDoc()) continue;
      deco = buildMarks(tr.state, e.value.marks);
      current = e.value.current;
      pending = Decoration.none;
      answered = true;
    }
    if (tr.docChanged && !answered) ({ deco, pending } = applyRevisionDocChange(tr, deco, pending, current));
    const ended = !answered && pending.size > 0 && (tr.effects.some((e) => e.is(imeRebuild)) || (tr.docChanged && !composingAt(tr)));
    if (ended) {
      if (current !== null) for (let it = pending.iter(); it.value; it.next()) deco = colour(deco, tr.state, it.from, it.to, current);
      pending = Decoration.none;
    }
    if (tr.startState.facet(editorLocale) !== tr.state.facet(editorLocale)) deco = retitle(deco, tr.state);
    if (deco === value.deco && current === value.current && pending === value.pending) return value;
    return { deco, current, pending };
  },
  provide: (f) => EditorView.decorations.from(f, (v) => v.deco),
});

export function revisionRanges(state: EditorState): RevisionMarkRange[] {
  const value = state.field(revisionField, false);
  const out: RevisionMarkRange[] = [];
  if (!value) return out;
  for (let it = value.deco.iter(); it.value; it.next()) out.push({ from: it.from, to: it.to, round: roundOf(it.value) });
  return out;
}

export function revisionDecorations(state: EditorState): DecorationSet | null {
  return state.field(revisionField, false)?.deco ?? null;
}

export const NO_REVISION: Extension = [];

const layers = new Map<number, Extension>();
export function revisionLayer(current: number): Extension {
  let ext = layers.get(current);
  if (!ext) layers.set(current, (ext = [revisionRound.of(current), revisionField, stateTracker]));
  return ext;
}
