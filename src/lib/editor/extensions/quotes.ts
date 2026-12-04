import { isolateHistory } from '@codemirror/commands';
import type { EditorState } from '@codemirror/state';
import { EditorView } from '@codemirror/view';
import { inside, VERBATIM } from './dashes';

const SKIP = new Set([...VERBATIM, 'LinkTitle']);

const OPENS_AFTER = /[\s([{<“‘]/;
const DASH = /[—–-]/;
const LINK_TITLE = /\]\([^)\s]*\s+(?:"[^"]*|'[^']*|\([^)]*)?$/;
const CRITIC_OPEN = /(\{(==|>>|\+\+|--|~~)|~>)$/;
const OPEN_TAG = /<\/?[A-Za-z][^<>]*$/;
const EMPHASIS = /[*_~]/;

export function curlyQuote(state: EditorState, pos: number, quote: string): string | null {
  const line = state.doc.lineAt(pos);
  const before = state.sliceDoc(line.from, pos);
  if (before.endsWith('\\')) return null;
  if (LINK_TITLE.test(before) || OPEN_TAG.test(before) || count(before, '`') % 2 === 1) return null;
  if (inside(state, pos, SKIP)) return null;
  let i = before.length;
  while (i > 0 && EMPHASIS.test(before[i - 1])) i--;
  const [open, close] = quote === '"' ? ['“', '”'] : ['‘', '’'];
  if (CRITIC_OPEN.test(before.slice(0, i))) return open;
  if (i > 0 && DASH.test(before[i - 1])) return count(before, open) > closings(before, close) ? close : open;
  return i === 0 || OPENS_AFTER.test(before[i - 1]) ? open : close;
}

const count = (text: string, ch: string) => text.split(ch).length - 1;
const closings = (text: string, ch: string) => (ch === '’' ? (text.match(/’(?!\p{L})/gu)?.length ?? 0) : count(text, ch));

export const smartQuotes = { on: true };

export const quoteInput = EditorView.inputHandler.of((view, from, _to, text, insert) => {
  if ((text !== '"' && text !== "'") || !smartQuotes.on || view.composing || view.state.readOnly) return false;
  view.dispatch(insert());
  const curly = curlyQuote(view.state, from, text);
  if (curly === null || view.state.sliceDoc(from, from + 1) !== text) return true;
  view.dispatch({
    changes: { from, to: from + 1, insert: curly },
    userEvent: 'input.quote',
    annotations: isolateHistory.of('full'),
  });
  return true;
});
