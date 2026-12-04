import { isolateHistory } from '@codemirror/commands';
import { syntaxTree } from '@codemirror/language';
import type { EditorState } from '@codemirror/state';
import { EditorView } from '@codemirror/view';
import type { SyntaxNode } from '@lezer/common';

const EM_DASH = '—';

export const VERBATIM = new Set([
  'InlineCode',
  'CodeText',
  'FencedCode',
  'CodeBlock',
  'HTMLBlock',
  'HTMLTag',
  'Comment',
  'CommentBlock',
  'ProcessingInstruction',
  'URL',
  'Autolink',
]);

const STRUCTURE = /^[\s>|:-]*$/;

function dashAllowed(state: EditorState, dash: number): boolean {
  const line = state.doc.lineAt(dash);
  const before = state.sliceDoc(line.from, dash);
  if (STRUCTURE.test(before)) return false;
  if (/(<!|\{)$/.test(before)) return false;
  if (before.lastIndexOf('<!--') > before.lastIndexOf('-->')) return false;
  if (before.lastIndexOf('{--') > before.lastIndexOf('--}')) return false;
  return !inside(state, dash, VERBATIM);
}

export function inside(state: EditorState, pos: number, names: ReadonlySet<string>): boolean {
  for (let node: SyntaxNode | null = syntaxTree(state).resolveInner(pos, 1); node; node = node.parent) {
    if (names.has(node.name)) return true;
  }
  return false;
}

export const smartDashes = { on: true };

export const dashInput = EditorView.inputHandler.of((view, from, _to, text, insert) => {
  if (text !== '-' || !smartDashes.on || view.composing || view.state.readOnly) return false;
  if (from < 1 || view.state.sliceDoc(from - 1, from) !== '-' || !dashAllowed(view.state, from - 1)) return false;
  view.dispatch(insert());
  view.dispatch({
    changes: { from: from - 1, to: from + 1, insert: EM_DASH },
    userEvent: 'input.dash',
    annotations: isolateHistory.of('full'),
  });
  return true;
});
