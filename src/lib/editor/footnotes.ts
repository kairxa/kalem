import { isolateHistory } from '@codemirror/commands';
import { syntaxTree } from '@codemirror/language';
import { EditorSelection, EditorState, Prec, Transaction, type ChangeSpec, type Extension, type Text, type TransactionSpec } from '@codemirror/state';
import type { EditorView } from '@codemirror/view';
import type { SyntaxNode } from '@lezer/common';
import { blockAt, inVerbatim } from './comments';
import { dialectFull, dialectOf, footnoteId, type DialectIndex } from './dialect/state';
import type { FootnoteDef } from './dialect/types';
import { isComposing } from './ime';
import { noteEdit, type NoteSession } from './noteSession';

export function footnoteNumbers(state: EditorState): Map<string, number> {
  return dialectOf(state, 50).numbers;
}

export function footnoteTarget(state: EditorState, index: DialectIndex = dialectOf(state, 50)): { pos: number } | { refused: 'here' } {
  const pos = state.selection.main.to;
  if ((!blockAt(state, pos, -1) && !blockAt(state, pos, 1)) || inVerbatim(state, pos)) return { refused: 'here' };
  for (let n: SyntaxNode | null = syntaxTree(state).resolveInner(pos, 1); n; n = n.parent) {
    if (n.name === 'FootnoteDefinition') return { refused: 'here' };
    if ((n.name === 'CriticMark' || n.name === 'CriticArrow' || n.name === 'FootnoteReference' || n.name === 'Furigana') && n.from < pos && pos < n.to) return { refused: 'here' };
  }
  if (index.critic.some((s) => s.kind === 'comment' && s.from < pos && pos < s.to)) return { refused: 'here' };
  if (index.defs.some((d) => d.from <= pos && pos <= d.to)) return { refused: 'here' };
  return { pos };
}

export function nextLabel(index: DialectIndex): string {
  let max = 0;
  for (const l of [...index.refs.map((r) => r.label), ...index.defs.map((d) => d.label)]) if (/^\d+$/.test(l)) max = Math.max(max, Number(l));
  return String(max + 1);
}

export interface InsertFootnoteResult {
  label: string;
  id: string;
  textPos: number;
}

export function insertFootnote(view: EditorView): InsertFootnoteResult | { refused: 'here' } | null {
  const { state } = view;
  if (state.readOnly || isComposing(view)) return null;
  const index = dialectFull(state);
  const target = footnoteTarget(state, index);
  if ('refused' in target) return target;
  const pos = target.pos;
  const label = nextLabel(index);
  const ref = `[^${label}]`;
  const def = `[^${label}]: `;
  const place = definitionPlace(state, index, pos);
  const defAt = place.at;
  const defText = place.before + def + place.after;
  const textOffset = state.toText(defText.slice(0, defText.indexOf(def) + def.length)).length;
  const changes: ChangeSpec[] = defAt === pos ? [{ from: pos, insert: ref + defText }] : [{ from: pos, insert: ref }, { from: defAt, insert: defText }];
  const set = state.changes(changes);
  const defStart = defAt === pos ? set.mapPos(pos, -1) + ref.length : set.mapPos(defAt, -1);
  view.dispatch({
    changes: set,
    selection: EditorSelection.cursor(set.mapPos(pos, -1) + ref.length),
    userEvent: 'input.footnote',
    annotations: isolateHistory.of('full'),
    scrollIntoView: true,
  });
  return { label, id: footnoteId(label), textPos: defStart + textOffset };
}

function definitionPlace(state: EditorState, index: DialectIndex, refPos: number): { at: number; before: string; after: string } {
  const nl = state.lineBreak;
  const firstRef = new Map<string, number>();
  for (const r of index.refs) if (!firstRef.has(r.label)) firstRef.set(r.label, r.from);
  const next = index.defs.find((d) => (firstRef.get(d.label) ?? Infinity) >= refPos);
  if (next) return { at: state.doc.lineAt(next.from).from, before: '', after: nl + nl };
  if (index.defs.length) return { at: continuationEnd(state.doc, index.defs[index.defs.length - 1].to), before: nl + nl, after: '' };
  const at = state.doc.length;
  const tail = /(\r?\n)*$/.exec(state.sliceDoc(Math.max(0, at - 8), at))![0];
  const breaks = (tail.match(/\n/g) ?? []).length;
  return breaks >= 2 ? { at, before: '', after: nl } : breaks === 1 ? { at, before: nl, after: nl } : { at, before: nl + nl, after: '' };
}

const INDENTED = /^(?: {4}|\t)/;
const BLANK = /^[ \t]*$/;

export function continuationEnd(doc: Text, defTo: number): number {
  let end = defTo;
  let n = doc.lineAt(defTo).number + 1;
  for (;;) {
    while (n <= doc.lines && BLANK.test(doc.line(n).text)) n++;
    if (n > doc.lines || !INDENTED.test(doc.line(n).text)) return end;
    while (n <= doc.lines && !BLANK.test(doc.line(n).text)) end = doc.line(n++).to;
  }
}

function cleanFootnoteText(state: EditorState, text: string): string {
  return text
    .replace(/\r\n?/g, '\n')
    .replace(/\n[ \t]*(?=\n)/g, '')
    .replace(/^\n+|\n+$/g, '')
    .replace(/\n/g, state.lineBreak);
}

export function definitionOf(state: EditorState, label: string): FootnoteDef | null {
  return dialectFull(state).defs.find((d) => d.label === label) ?? null;
}

export function setFootnoteText(view: EditorView, label: string, text: string, session?: NoteSession): boolean {
  if (view.state.readOnly || isComposing(view)) return false;
  const def = definitionOf(view.state, label);
  if (!def) return false;
  const insert = cleanFootnoteText(view.state, text);
  if (insert === view.state.sliceDoc(def.textFrom, def.textTo)) return true;
  const spaced = def.textFrom === def.from + label.length + 4 && insert ? ' ' + insert : insert;
  const change = { from: def.textFrom, to: def.textTo, insert: spaced };
  if (session) session.edit(change);
  else view.dispatch({ changes: change, userEvent: 'input.footnote', annotations: isolateHistory.of('full') });
  return true;
}

function definitionRemoval(state: EditorState, def: { from: number; to: number }): { from: number; to: number } {
  const doc = state.doc;
  const blank = (n: number) => BLANK.test(doc.line(n).text);
  const first = doc.lineAt(def.from);
  const to = continuationEnd(doc, def.to);
  let n = first.number - 1;
  while (n >= 1 && blank(n)) n--;
  if (n >= 1) return { from: doc.line(n).to, to };
  let m = doc.lineAt(to).number + 1;
  while (m <= doc.lines && blank(m)) m++;
  return { from: first.from, to: m <= doc.lines ? doc.line(m).from : doc.length };
}

export function deleteFootnote(view: EditorView, label: string): boolean {
  const { state } = view;
  if (state.readOnly || isComposing(view)) return false;
  const index = dialectFull(state);
  const def = index.defs.find((d) => d.label === label);
  const refs = index.refs.filter((r) => r.label === label);
  if (!def && !refs.length) return false;
  const changes: ChangeSpec[] = refs.map((r) => ({ from: r.from, to: r.to }));
  if (def) changes.push(definitionRemoval(state, def));
  const set = state.changes(changes);
  view.dispatch({
    changes: set,
    selection: EditorSelection.cursor(set.mapPos(refs[0]?.from ?? state.selection.main.head, -1)),
    userEvent: 'input.footnote.delete',
    annotations: isolateHistory.of('full'),
  });
  return true;
}

let cutDefs = new Map<string, string>();

const REF_IN = /\[\^([\p{L}\p{N}_-]+)\](?!:)/gu;

export const footnoteCleanup: Extension = Prec.high(
  EditorState.transactionFilter.of((tr) => {
    if (!tr.docChanged || tr.annotation(noteEdit) || !tr.annotation(Transaction.userEvent)) return tr;
    if (tr.isUserEvent('undo') || tr.isUserEvent('redo') || tr.isUserEvent('input.type.compose')) return tr;
    if (tr.isUserEvent('input.paste') && cutDefs.size) {
      const restored = restoreCut(tr);
      if (restored) return restored;
    }
    return removeOrphans(tr);
  }),
);

function restoreCut(tr: Transaction): readonly TransactionSpec[] | null {
  const labels = new Set<string>();
  tr.changes.iterChanges((_a, _b, _c, _d, text) => {
    for (const m of text.sliceString(0).matchAll(REF_IN)) if (cutDefs.has(m[1])) labels.add(m[1]);
  });
  if (!labels.size) return null;
  const before = dialectFull(tr.startState);
  for (const d of before.defs) labels.delete(d.label);
  if (!labels.size) return null;
  const state = tr.state;
  const index = dialectFull(state);
  const inserts: { from: number; insert: string }[] = [];
  for (const label of labels) {
    if (index.defs.some((d) => d.label === label)) continue;
    const ref = index.refs.find((r) => r.label === label);
    if (!ref) continue;
    const place = definitionPlace(state, index, ref.from);
    const src = cutDefs.get(label)!.replace(/\r?\n/g, state.lineBreak);
    inserts.push({ from: place.at, insert: place.before + src + place.after });
  }
  if (!inserts.length) return null;
  return [tr, { changes: inserts, sequential: true }];
}

function removeOrphans(tr: Transaction): Transaction | readonly TransactionSpec[] {
  const start = tr.startState;
  const deleted: [number, number][] = [];
  tr.changes.iterChanges((fromA, toA) => {
    if (toA > fromA) deleted.push([fromA, toA]);
  });
  if (!deleted.some(([a, b]) => start.sliceDoc(Math.max(0, a - 1), b).includes('[^'))) return tr;
  const index = dialectFull(start, 20);
  const inside = (r: { from: number; to: number }) => deleted.some(([a, b]) => a <= r.from && r.to <= b);
  const overlaps = (r: { from: number; to: number }) => deleted.some(([a, b]) => a < r.to && r.from < b);
  const gone = new Set(index.refs.filter(inside).map((r) => r.label));
  if (!gone.size) return tr;
  const inserted: string[] = [];
  tr.changes.iterChanges((_a, _b, _c, _d, text) => void inserted.push(text.sliceString(0)));
  const removals: { from: number; to: number }[] = [];
  const taken = new Map<string, string>();
  for (const label of gone) {
    if (index.refs.some((r) => r.label === label && !inside(r))) continue;
    if (inserted.some((t) => t.includes(`[^${label}]`))) continue;
    const def = index.defs.find((d) => d.label === label);
    if (!def || overlaps(def)) continue;
    const r = definitionRemoval(start, def);
    taken.set(label, start.sliceDoc(def.from, continuationEnd(start.doc, def.to)));
    const from = tr.changes.mapPos(r.from, 1);
    const to = tr.changes.mapPos(r.to, -1);
    if (to > from) removals.push({ from, to });
  }
  if (tr.isUserEvent('delete.cut') && taken.size) cutDefs = taken;
  if (!removals.length) return tr;
  return [tr, { changes: removals, sequential: true }];
}
