import { Text } from '@codemirror/state';
import { EditorView } from '@codemirror/view';
import { isImeKey } from './ime';

type EditKey = 'Enter' | 'Backspace' | 'Delete';
type TextEvent = 'input.type' | 'input.type.compose' | 'input.paste';
type Edit =
  | { key: EditKey; shift: boolean }
  | { text: string; userEvent: TextEvent };

function isEditKey(key: string): key is EditKey {
  return key === 'Enter' || key === 'Backspace' || key === 'Delete';
}

function consume(event: Event): void {
  event.preventDefault();
  event.stopImmediatePropagation();
}

export class HeldSceneInput {
  #events = new AbortController();
  #edits: Edit[] = [];
  #origin = document.activeElement;
  #pointer: Element | null = null;
  #movingFocus = false;
  #composing = false;
  #compositionCommit: string | null = null;

  constructor(private readonly view: EditorView) {
    const options = { capture: true, signal: this.#events.signal };
    window.addEventListener('keydown', this.#keydown, options);
    window.addEventListener('beforeinput', this.#beforeInput, options);
    window.addEventListener('paste', this.#paste, options);
    window.addEventListener('compositionstart', this.#compositionStart, options);
    window.addEventListener('compositionend', this.#compositionEnd, options);
    window.addEventListener('focusin', this.#focusIn, options);
    window.addEventListener('focusout', this.#focusOut, options);
    window.addEventListener('blur', this.#blur, options);
    window.addEventListener('pointerdown', this.#pointerDown, options);
    window.addEventListener('pointerup', this.#pointerEnd, options);
    window.addEventListener('pointercancel', this.#pointerEnd, options);
  }

  retarget(): boolean {
    if (this.#events.signal.aborted) return false;
    this.#origin = document.activeElement;
    this.#pointer = null;
    this.#movingFocus = false;
    return true;
  }

  get active(): boolean {
    return !this.#events.signal.aborted && !this.#movingFocus;
  }

  cancel = (): void => {
    this.#edits = [];
    this.#events.abort();
  };

  finish(): Edit[] {
    const edits = this.active ? this.#edits : [];
    this.cancel();
    return edits;
  }

  holdEditorChange(from: number, to: number, text: string): boolean {
    if (!this.active) return false;
    if (this.#composing || this.view.compositionStarted) return true;
    if (text) {
      this.#insert(text, 'input.type');
    } else if (from !== to) {
      const { from: cursor } = this.view.state.selection.main;
      this.#edits.push({ key: from < cursor ? 'Backspace' : 'Delete', shift: false });
    }
    return true;
  }

  #insert(text: string, userEvent: TextEvent): void {
    this.#edits.push({ text, userEvent });
  }

  #accept(target: EventTarget | null): boolean {
    if (!this.active || !(target instanceof Element)) return false;
    if (this.view.contentDOM.contains(target)) return true;
    return !target.closest('input, textarea, select, [contenteditable="true"], [contenteditable="plaintext-only"]');
  }

  #keydown = (event: KeyboardEvent): void => {
    const altGraph = event.getModifierState('AltGraph');
    if (event.metaKey || (!altGraph && (event.ctrlKey || event.altKey))) return;
    if (event.key === 'Escape') this.cancel();
    if (isImeKey(event) || this.#composing || !event.cancelable || !this.#accept(event.target)) return;
    this.#compositionCommit = null;
    if (isEditKey(event.key)) {
      this.#edits.push({ key: event.key, shift: event.shiftKey });
    } else if ([...event.key].length === 1 && !this.view.contentDOM.contains(event.target as Element)) {
      this.#edits.push({ text: event.key, userEvent: 'input.type' });
    } else {
      return;
    }
    consume(event);
  };

  #recordBeforeInput(event: InputEvent, kind: string): boolean {
    if (kind === 'insertText' || kind === 'insertReplacementText' || kind === 'insertFromComposition') {
      if (!event.data) return false;
      this.#insert(event.data, this.#composing || kind === 'insertFromComposition' ? 'input.type.compose' : 'input.type');
      this.#composing = false;
      return true;
    }
    if (kind === 'insertFromPaste') {
      const text = event.dataTransfer?.getData('text/plain') ?? event.data;
      if (!text) return false;
      this.#edits.push({ text, userEvent: 'input.paste' });
      return true;
    }
    if (kind === 'insertParagraph' || kind === 'insertLineBreak' || kind === 'deleteContentBackward' || kind === 'deleteContentForward') {
      this.#edits.push({
        key: kind === 'deleteContentBackward' ? 'Backspace' : kind === 'deleteContentForward' ? 'Delete' : 'Enter',
        shift: kind === 'insertLineBreak',
      });
      return true;
    }
    return false;
  }

  #beforeInput = (event: InputEvent): void => {
    if (!this.#accept(event.target) || !event.cancelable) return;
    const kind = event.inputType;
    if (event.isComposing || kind === 'insertCompositionText' || kind === 'deleteCompositionText') {
      consume(event);
      return;
    }
    if (kind === 'insertFromComposition' && event.data === this.#compositionCommit) {
      this.#compositionCommit = null;
      consume(event);
      return;
    }
    if (this.#recordBeforeInput(event, kind)) consume(event);
  };

  #paste = (event: ClipboardEvent): void => {
    if (!this.#accept(event.target)) return;
    const text = event.clipboardData?.getData('text/plain');
    if (!text) return;
    this.#edits.push({ text, userEvent: 'input.paste' });
    consume(event);
  };

  #compositionStart = (event: CompositionEvent): void => {
    if (!this.#accept(event.target)) return;
    this.#composing = true;
    this.#compositionCommit = null;
    event.stopImmediatePropagation();
  };

  #compositionEnd = (event: CompositionEvent): void => {
    if (!this.#composing || !this.#accept(event.target)) return;
    this.#composing = false;
    this.#compositionCommit = event.data;
    if (event.data) this.#edits.push({ text: event.data, userEvent: 'input.type.compose' });
    event.stopImmediatePropagation();
  };

  #focusIn = (event: FocusEvent): void => {
    if (event.target === this.#origin) return;
    if (event.target instanceof Element && event.target.contains(this.#pointer)) {
      this.#movingFocus = true;
    } else {
      this.cancel();
    }
  };

  #focusOut = (event: FocusEvent): void => {
    if (event.target === this.#origin && !event.relatedTarget && !this.#pointer) this.cancel();
  };

  #blur = (event: FocusEvent): void => {
    if (event.target === window) this.cancel();
  };

  #pointerDown = (event: PointerEvent): void => {
    if (this.#movingFocus) this.cancel();
    this.#pointer = event.target instanceof Element ? event.target : null;
  };

  #pointerEnd = (): void => {
    const pointer = this.#pointer;
    setTimeout(() => {
      if (this.#pointer !== pointer) return;
      this.#pointer = null;
      if (this.#movingFocus || document.activeElement !== this.#origin) this.cancel();
    }, 0);
  };
}

export function replaySceneInput(view: EditorView, edits: Edit[]): void {
  for (const edit of edits) {
    if ('key' in edit) {
      view.contentDOM.dispatchEvent(new KeyboardEvent('keydown', { key: edit.key, shiftKey: edit.shift, cancelable: true }));
      continue;
    }
    const state = view.state;
    if (state.readOnly) return;
    const paste = edit.userEvent === 'input.paste';
    const text = paste
      ? state.facet(EditorView.clipboardInputFilter).reduce((value, filter) => filter(value, state), edit.text)
      : edit.text;
    const insert = () => state.update(state.replaceSelection(Text.of(text.split(/\r\n?|\n/))), {
      userEvent: edit.userEvent,
      scrollIntoView: true,
    });
    const { from, to } = state.selection.main;
    if (edit.userEvent !== 'input.type' || !state.facet(EditorView.inputHandler).some((handler) => handler(view, from, to, text, insert))) {
      view.dispatch(insert());
    }
  }
}
