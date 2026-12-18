import { afterEach, describe, expect, it } from 'vitest';
import { EditorSelection, EditorState } from '@codemirror/state';
import type { EditorView } from '@codemirror/view';
import { makeView } from '../../test/dom';
import { focusDim } from './focus';
import { NO_VEIL, veilExtensionFor } from './veil';
import { editorExtensions } from '../setup';

let view: EditorView | null = null;
afterEach(() => {
  view?.destroy();
  view = null;
});

const DOC = 'First paragraph line one.\n\nSecond paragraph line one.\nSecond paragraph line two.\n\nThird paragraph.';

describe('Focus Veil extension', () => {
  it('mounts line, paragraph, and full scopes without throwing during update', () => {
    for (const scope of ['line', 'paragraph', 'full'] as const) {
      view?.destroy();
      view = makeView(
        EditorState.create({
          doc: DOC,
          selection: EditorSelection.cursor(DOC.indexOf('Second')),
          extensions: [veilExtensionFor(scope)],
        }),
      );
      expect(view.state.doc.toString()).toBe(DOC);
    }
  });

  it('paragraph scope uses focusDim to keep the active paragraph clear while dimming others', () => {
    view = makeView(
      EditorState.create({
        doc: DOC,
        selection: EditorSelection.cursor(DOC.indexOf('Second paragraph line one')),
        extensions: [focusDim, veilExtensionFor('paragraph')],
      }),
    );
    const lines = [...view.contentDOM.querySelectorAll('.cm-line')];
    const dimmedTexts = lines.filter((el) => el.classList.contains('cm-focus-dim')).map((el) => el.textContent);
    const clearTexts = lines.filter((el) => !el.classList.contains('cm-focus-dim')).map((el) => el.textContent);
    expect(dimmedTexts).toContain('First paragraph line one.');
    expect(dimmedTexts).toContain('Third paragraph.');
    expect(clearTexts).toContain('Second paragraph line one.');
    expect(clearTexts).toContain('Second paragraph line two.');
  });

  it('line scope blurs non-active document lines cleanly without empty mark errors', () => {
    view = makeView(
      EditorState.create({
        doc: DOC,
        selection: EditorSelection.cursor(DOC.indexOf('Second paragraph line two')),
        extensions: [veilExtensionFor('line')],
      }),
    );
    const lines = [...view.contentDOM.querySelectorAll('.cm-line')];
    const blurredTexts = lines.filter((el) => el.classList.contains('cm-veil-blur')).map((el) => el.textContent);
    const clearTexts = lines.filter((el) => !el.classList.contains('cm-veil-blur')).map((el) => el.textContent);
    expect(blurredTexts).toContain('First paragraph line one.');
    expect(blurredTexts).toContain('Second paragraph line one.');
    expect(clearTexts).toContain('Second paragraph line two.');
  });

  it('full scope disables spellcheck/autocorrect on contentDOM and leaves no per-line blur classes', () => {
    view = makeView(
      EditorState.create({
        doc: DOC,
        selection: EditorSelection.cursor(5),
        extensions: [veilExtensionFor('full')],
      }),
    );
    expect(view.contentDOM.getAttribute('spellcheck')).toBe('false');
    expect(view.contentDOM.getAttribute('autocorrect')).toBe('off');
    expect(view.contentDOM.getAttribute('writingsuggestions')).toBe('false');
    expect(view.contentDOM.querySelectorAll('.cm-veil-blur').length).toBe(0);
  });

  it('returns the shared NO_VEIL constant when veil is off or paragraph-scoped', () => {
    expect(veilExtensionFor(null)).toBe(NO_VEIL);
    expect(veilExtensionFor('paragraph')).toBe(NO_VEIL);
    view = makeView(
      EditorState.create({
        doc: DOC,
        selection: EditorSelection.cursor(5),
        extensions: [...editorExtensions(), veilExtensionFor('full')],
      }),
    );
    expect(view.contentDOM.getAttribute('spellcheck')).toBe('false');
  });

  it('freezes line-veil decorations during IME composition even when selection changes', () => {
    view = makeView(
      EditorState.create({
        doc: 'First line.\nSecond line.',
        selection: EditorSelection.cursor(24),
        extensions: [veilExtensionFor('line')],
      }),
    );
    const blurred = () => [...view!.contentDOM.querySelectorAll('.cm-line')].map((el) => el.classList.contains('cm-veil-blur'));
    expect(blurred()).toEqual([true, false]);
    view.contentDOM.dispatchEvent(new Event('compositionstart', { bubbles: true }));
    view.dispatch({ selection: EditorSelection.cursor(2) });
    expect(blurred()).toEqual([true, false]);
    view.contentDOM.dispatchEvent(new Event('compositionend', { bubbles: true }));
    view.dispatch({ selection: EditorSelection.cursor(3) });
    expect(blurred()).toEqual([false, true]);
  });

  it('keeps back-to-back IME syllable commits clear on an empty row', async () => {
    view = makeView(
      EditorState.create({
        doc: 'First line.\n',
        selection: EditorSelection.cursor(12),
        extensions: [veilExtensionFor('line')],
      }),
    );
    await new Promise((r) => setTimeout(r, 30));
    view.contentDOM.dispatchEvent(new Event('compositionstart', { bubbles: true }));
    view.dispatch({ changes: { from: 12, insert: '한' }, selection: EditorSelection.cursor(13) });
    view.contentDOM.dispatchEvent(new Event('compositionend', { bubbles: true }));
    view.contentDOM.dispatchEvent(new Event('compositionstart', { bubbles: true }));
    view.dispatch({ changes: { from: 13, insert: 'ㄱ' }, selection: EditorSelection.cursor(14) });
    expect(view.contentDOM.querySelectorAll('span.cm-veil-blur').length).toBe(0);
    view.contentDOM.dispatchEvent(new Event('compositionend', { bubbles: true }));
  });
});
