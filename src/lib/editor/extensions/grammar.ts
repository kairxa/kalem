import { StateEffect, StateField, type EditorState, type Extension, type Range, type Text } from '@codemirror/state';
import { Decoration, EditorView, type DecorationSet } from '@codemirror/view';
import type { GrammarKind, GrammarLint } from '../../writing/text';

export interface GrammarMarksPayload {
  doc: Text;
  lints: readonly GrammarLint[];
}

export const setGrammarLints = StateEffect.define<GrammarMarksPayload>();
export type WritingTargetKind = 'thesaurus' | GrammarKind;
export const setWritingTarget = StateEffect.define<{ from: number; to: number; kind: WritingTargetKind } | null>();

const TARGET_MARK: Record<WritingTargetKind, Decoration> = {
  thesaurus: Decoration.mark({ class: 'cm-writing-target' }),
  spelling: Decoration.mark({ class: 'cm-grammar-target-spelling' }),
  grammar: Decoration.mark({ class: 'cm-grammar-target-grammar' }),
  style: Decoration.mark({ class: 'cm-grammar-target-style' }),
};

export const writingTargetField = StateField.define<DecorationSet>({
  create: () => Decoration.none,
  update(value, tr) {
    let deco = tr.docChanged ? value.map(tr.changes) : value;
    for (const e of tr.effects) {
      if (e.is(setWritingTarget)) {
        if (!e.value) {
          deco = Decoration.none;
        } else {
          const len = tr.state.doc.length;
          const from = Math.max(0, Math.min(e.value.from, len));
          const to = Math.max(from, Math.min(e.value.to, len));
          deco = to > from ? Decoration.set([TARGET_MARK[e.value.kind].range(from, to)]) : Decoration.none;
        }
      }
    }
    return deco;
  },
  provide: (f) => EditorView.decorations.from(f),
});

const KIND_MARK: Record<GrammarKind, Decoration> = {
  spelling: Decoration.mark({ class: 'cm-grammar-mark cm-grammar-spelling', attributes: { 'data-grammar-kind': 'spelling' } }),
  grammar: Decoration.mark({ class: 'cm-grammar-mark cm-grammar-grammar', attributes: { 'data-grammar-kind': 'grammar' } }),
  style: Decoration.mark({ class: 'cm-grammar-mark cm-grammar-style', attributes: { 'data-grammar-kind': 'style' } }),
};

interface MappedLint extends GrammarLint {
  id: number;
}

interface GrammarFieldState {
  deco: DecorationSet;
  lints: MappedLint[];
}

function crlfToCmPositions(state: EditorState, lints: readonly GrammarLint[]): MappedLint[] {
  if (state.lineBreak !== '\r\n') {
    return lints.map((l, i) => ({ ...l, id: i }));
  }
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
  return [...lints]
    .sort((a, b) => a.from - b.from || a.to - b.to)
    .map((l, i) => ({ ...l, from: pos(l.from), to: pos(l.to), id: i }));
}

function buildDecorations(state: EditorState, lints: readonly MappedLint[]): DecorationSet {
  const len = state.doc.length;
  const ranges: Range<Decoration>[] = [];
  for (const l of lints) {
    const from = Math.max(0, Math.min(l.from, len));
    const to = Math.max(from, Math.min(l.to, len));
    if (to > from) ranges.push(KIND_MARK[l.kind].range(from, to));
  }
  return Decoration.set(ranges, true);
}

export const grammarField = StateField.define<GrammarFieldState>({
  create: () => ({ deco: Decoration.none, lints: [] }),
  update(value, tr) {
    let { deco, lints } = value;
    if (tr.docChanged) {
      deco = deco.map(tr.changes);
      const next: MappedLint[] = [];
      for (const l of lints) {
        const from = tr.changes.mapPos(l.from, 1);
        const to = tr.changes.mapPos(l.to, -1);
        if (to > from) next.push({ ...l, from, to });
      }
      lints = next;
    }
    for (const e of tr.effects) {
      if (e.is(setGrammarLints)) {
        if (e.value.doc !== tr.state.doc) continue;
        lints = crlfToCmPositions(tr.state, e.value.lints);
        deco = buildDecorations(tr.state, lints);
      }
    }
    return { deco, lints };
  },
  provide: (f) => EditorView.decorations.from(f, (v) => v.deco),
});

export function grammarLintsOf(state: EditorState): readonly GrammarLint[] {
  return state.field(grammarField, false)?.lints ?? [];
}

export function grammarLintAt(state: EditorState, pos: number): GrammarLint | null {
  const list = state.field(grammarField, false)?.lints;
  if (!list?.length) return null;
  for (const l of list) {
    if (pos >= l.from && pos <= l.to) return l;
  }
  return null;
}

export const NO_GRAMMAR: Extension = [];
export const grammarLayer: Extension = [grammarField];
