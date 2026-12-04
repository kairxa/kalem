import { EditorView } from '@codemirror/view';
import type { Action } from 'svelte/action';
import { os } from '../platform';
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
  if (os !== 'android') {
    view.contentDOM.addEventListener('compositionstart', start);
    view.contentDOM.addEventListener('compositionend', end);
  }
  session.attach(view);
  const unregister = registerView(view);
  current = view;

  return {
    destroy() {
      if (os !== 'android') {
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
