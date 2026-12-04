import { EditorView } from '@codemirror/view';

function scrollerHeight(view: EditorView): number {
  for (let el = view.dom.parentElement; el; el = el.parentElement) {
    const { overflowY } = getComputedStyle(el);
    if ((overflowY === 'auto' || overflowY === 'scroll') && el.clientHeight > 0) return el.clientHeight;
  }
  return window.innerHeight;
}

export const deskMargins = EditorView.scrollMargins.of((view) => ({ bottom: Math.max(96, scrollerHeight(view) * 0.12) }));

export const focusMargins = EditorView.scrollMargins.of((view) => {
  const h = scrollerHeight(view);
  return { top: h * 0.22, bottom: h * 0.28 };
});
