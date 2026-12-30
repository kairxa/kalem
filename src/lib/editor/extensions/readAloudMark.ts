import { Annotation, EditorState, StateEffect, StateField, type Extension } from '@codemirror/state';
import { Decoration, EditorView, type DecorationSet } from '@codemirror/view';
import { imeSafeDecorations } from '../ime';

export const sceneOpAdoptAnnotation = Annotation.define<boolean>();

let sceneOpFrozen = false;
const unfreezeListeners = new Set<() => void>();

export function isSceneOpFrozen(): boolean {
  return sceneOpFrozen;
}

export function onSceneOpUnfreeze(fn: () => void): () => void {
  unfreezeListeners.add(fn);
  return () => {
    unfreezeListeners.delete(fn);
  };
}

export function setSceneOpFrozen(on: boolean): void {
  const was = sceneOpFrozen;
  sceneOpFrozen = on;
  if (was && !on) {
    for (const fn of [...unfreezeListeners]) fn();
  }
}

const sceneOpFreezeExt: Extension = [
  EditorView.inputHandler.of(() => sceneOpFrozen),
  EditorState.transactionFilter.of((tr) => {
    if (!sceneOpFrozen || !tr.docChanged) return tr;
    if (tr.annotation(sceneOpAdoptAnnotation)) return tr;
    return [];
  }),
];

export interface ReadAloudRange {
  from: number;
  to: number;
}

export const setReadAloudRange = StateEffect.define<ReadAloudRange | null>();

const activeMark = Decoration.mark({ class: 'cm-read-aloud-active' });

function buildDeco(range: ReadAloudRange | null, docLen: number): DecorationSet {
  if (!range) return Decoration.none;
  const from = Math.max(0, Math.min(range.from, docLen));
  const to = Math.max(from, Math.min(range.to, docLen));
  if (from >= to) return Decoration.none;
  return Decoration.set([activeMark.range(from, to)]);
}

const readAloudRangeField = StateField.define<ReadAloudRange | null>({
  create: () => null,
  update(value, tr) {
    let next = value;
    for (const eff of tr.effects) {
      if (eff.is(setReadAloudRange)) next = eff.value;
    }
    if (next && tr.docChanged) {
      const from = tr.changes.mapPos(next.from, 1);
      const to = tr.changes.mapPos(next.to, -1);
      next = from < to ? { from, to } : { from, to: Math.min(from, tr.state.doc.length) };
    }
    return next;
  },
});

const readAloudDecoExt = imeSafeDecorations(
  (view) => buildDeco(view.state.field(readAloudRangeField, false) ?? null, view.state.doc.length),
  {
    needsRebuild: (u) =>
      u.docChanged || u.transactions.some((tr) => tr.effects.some((e) => e.is(setReadAloudRange))),
  },
);

const readAloudTheme = EditorView.baseTheme({
  '.cm-read-aloud-active': {
    backgroundColor: 'color-mix(in oklch, var(--akari) 18%, transparent)',
    borderRadius: '3px',
  },
});

export const readAloudMark: Extension = [
  readAloudRangeField,
  readAloudDecoExt,
  readAloudTheme,
  sceneOpFreezeExt,
];
