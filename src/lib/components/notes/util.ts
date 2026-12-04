import { editorView } from '../../editor/codemirror';

export function anchorsOf(id: string): Element[] {
  const content = editorView()?.contentDOM;
  return content ? [...content.querySelectorAll(`[data-note-id="${CSS.escape(id)}"]`)] : [];
}

export function focusWhenShown(el: HTMLElement, frames = 8): void {
  const attempt = (left: number) => {
    if (!el.isConnected) return;
    el.focus({ preventScroll: true });
    if (document.activeElement === el || left <= 0) return;
    requestAnimationFrame(() => attempt(left - 1));
  };
  attempt(frames);
}

export function pasteOneLine(e: ClipboardEvent & { currentTarget: HTMLTextAreaElement }): void {
  const text = e.clipboardData?.getData('text/plain');
  if (!text || !/[\r\n\t]/.test(text)) return;
  e.preventDefault();
  const el = e.currentTarget;
  el.setRangeText(text.replace(/[ \t]*[\r\n]+[ \t]*/g, ' ').replace(/\t/g, ' '), el.selectionStart, el.selectionEnd, 'end');
  el.dispatchEvent(new Event('input', { bubbles: true }));
}
