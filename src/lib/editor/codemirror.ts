import { EditorView } from '@codemirror/view';
import type { Action } from 'svelte/action';
import { isMobileOs } from '../platform';
import { editorSession, type EditorSession } from '../stores/editorSession.svelte';
import { emptyState, registerView } from './setup';

let current: EditorView | null = null;

export function editorView(): EditorView | null {
  return current;
}

export const codemirror: Action<HTMLElement, EditorSession | undefined> = (host, param) => {
  const session = param ?? editorSession;
  const view = new EditorView({
    parent: host,
    state: emptyState(),
    dispatchTransactions(trs, v) {
      v.update(trs);
      session.onTransactions(trs);
    },
  });
  const start = () => session.setComposing(true);
  const end = () => session.setComposing(false);
  if (!isMobileOs()) {
    view.contentDOM.addEventListener('compositionstart', start);
    view.contentDOM.addEventListener('compositionend', end);
  }
  session.attach(view);
  const unregister = registerView(view);
  current = view;

  return {
    destroy() {
      if (!isMobileOs()) {
        view.contentDOM.removeEventListener('compositionstart', start);
        view.contentDOM.removeEventListener('compositionend', end);
      }
      session.detach(view);
      unregister();
      if (current === view) current = null;
      view.destroy();
    },
  };
};
