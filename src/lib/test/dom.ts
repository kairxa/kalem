const rect = { x: 0, y: 0, top: 0, left: 0, right: 0, bottom: 0, width: 0, height: 0, toJSON() {} } as DOMRect;
const rects = () => Object.assign([] as DOMRect[], { item: () => null }) as unknown as DOMRectList;

if (typeof Range !== 'undefined') {
  Range.prototype.getClientRects ??= rects;
  Range.prototype.getBoundingClientRect ??= () => rect;
}
if (typeof Element !== 'undefined') {
  Element.prototype.getClientRects ??= rects;
}
if (typeof document !== 'undefined' && !document.elementFromPoint) {
  document.elementFromPoint = () => null;
}

import { EditorView } from '@codemirror/view';
import type { EditorState } from '@codemirror/state';

export function makeView(state?: EditorState): EditorView {
  const parent = document.createElement('div');
  document.body.append(parent);
  return new EditorView({ parent, state });
}

export function setComposing(view: EditorView, on: boolean): void {
  (view as unknown as { inputState: { composing: number } }).inputState.composing = on ? 1 : -1;
}
