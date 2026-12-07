import { EditorSelection, Prec, type ChangeSpec, type Extension } from '@codemirror/state';
import { EditorView, keymap } from '@codemirror/view';
import { closeRun, INLINE, INLINE_ORDER, openRun, typingKinds, type InlineKind } from '../format';
import { isComposing } from '../ime';
import { pendingField, setPending, type Pending } from '../pendingFormats';
import { curlyQuote, smartQuotes } from './quotes';

const SPACES = /^[ \t]+$/;

const opening = (kinds: readonly InlineKind[]) =>
  INLINE_ORDER.filter((k) => kinds.includes(k))
    .map((k) => INLINE[k].mark)
    .join('');

function typeArmed(view: EditorView, pos: number, text: string, p: Pending): void {
  const open = opening(p.fresh);
  const word = open + text + [...open].reverse().join('');
  const rj = p.rejoin;
  let changes: ChangeSpec;
  let caret: number;
  if (rj?.side === 'close') {
    const marks = view.state.sliceDoc(rj.from, rj.to);
    changes = [
      { from: rj.from, to: rj.to },
      { from: pos, insert: word + marks },
    ];
    caret = pos - marks.length + open.length + text.length;
  } else if (rj) {
    changes = { from: rj.to, insert: word };
    caret = rj.to + open.length + text.length;
  } else {
    changes = { from: pos, insert: word };
    caret = pos + open.length + text.length;
  }
  view.dispatch({ changes, selection: EditorSelection.cursor(caret), effects: setPending.of(null), userEvent: 'input.type', scrollIntoView: true });
}

function stepOutOnSpace(view: EditorView, from: number, text: string): boolean {
  const run = closeRun(view.state, from);
  if (!run.length) return false;
  const end = run[run.length - 1].span.close.to;
  view.dispatch({
    changes: { from: end, insert: text },
    selection: EditorSelection.cursor(end + text.length),
    effects: setPending.of({ pos: end + text.length, fresh: [], rejoin: { from, to: end, kinds: run.map((s) => s.kind), side: 'close' } }),
    userEvent: 'input.type',
    scrollIntoView: true,
  });
  return true;
}

const typingInput = EditorView.inputHandler.of((view, from, to, text) => {
  const { state } = view;
  if (isComposing(view) || state.readOnly || state.selection.ranges.length !== 1 || !text) return false;
  const main = state.selection.main;
  if (!main.empty || from !== to || from !== main.head) return false;
  const p = state.field(pendingField, false);
  if (p === undefined) return false;
  if (SPACES.test(text)) return !p && stepOutOnSpace(view, from, text);
  if (!p || p.pos !== from || /^\s|\s$/.test(text)) return false;
  if ((text === '"' || text === "'") && smartQuotes.on) text = curlyQuote(state, from, text) ?? text;
  typeArmed(view, from, text, p);
  return true;
});

function enterOutOfSpan(view: EditorView): boolean {
  const { state } = view;
  const main = state.selection.main;
  if (isComposing(view) || state.readOnly || state.selection.ranges.length !== 1 || !main.empty) return false;
  const close = closeRun(state, main.head);
  const open = close.length ? [] : openRun(state, main.head);
  const at = close.length ? close[close.length - 1].span.close.to : open.length ? open[open.length - 1].span.open.from : -1;
  if (at >= 0) view.dispatch({ selection: EditorSelection.cursor(at), userEvent: 'select' });
  return false;
}

const caretLook = EditorView.editorAttributes.compute(['doc', 'selection', pendingField], (state): Record<string, string> => {
  const kinds = typingKinds(state);
  return kinds.length ? { 'data-typing': kinds.join(' ') } : {};
});

const caretTheme = EditorView.theme({
  '&[data-typing~="italic"] .cm-cursor': { transform: 'skewX(-14deg)' },
  '&[data-typing~="bold"] .cm-cursor': { borderLeftWidth: '3px' },
});

export const typingFormat: Extension = [pendingField, typingInput, Prec.highest(keymap.of([{ key: 'Enter', run: enterOutOfSpan }])), caretLook, caretTheme];
