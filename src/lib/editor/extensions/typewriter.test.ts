import { describe, expect, it } from 'vitest';
import { EditorState, Transaction } from '@codemirror/state';
import { noteEdit } from '../noteSession';
import { isRecentProgrammaticEditorScroll, markProgrammaticEditorScroll, shouldTypewriterCenter } from './typewriter';

describe('Typewriter scrolling predicate', () => {
  const base = EditorState.create({ doc: 'Hello world\nSecond line' });

  it('triggers on typing, deleting, undo, redo, and keyboard selection', () => {
    expect(shouldTypewriterCenter([base.update({ changes: { from: 0, insert: 'A' }, userEvent: 'input.type' })])).toBe(true);
    expect(shouldTypewriterCenter([base.update({ changes: { from: 0, to: 1 }, userEvent: 'delete.backward' })])).toBe(true);
    expect(shouldTypewriterCenter([base.update({ userEvent: 'undo' })])).toBe(true);
    expect(shouldTypewriterCenter([base.update({ userEvent: 'redo' })])).toBe(true);
    expect(shouldTypewriterCenter([base.update({ selection: { anchor: 6 }, userEvent: 'select' })])).toBe(true);
  });

  it('ignores pointer clicks, search jumps, and noteEdit dispatches', () => {
    expect(shouldTypewriterCenter([base.update({ selection: { anchor: 6 }, userEvent: 'select.pointer' })])).toBe(false);
    expect(shouldTypewriterCenter([base.update({ selection: { anchor: 6 }, userEvent: 'select.search' })])).toBe(false);
    expect(
      shouldTypewriterCenter([
        base.update({
          changes: { from: 0, insert: '{>>note<<}' },
          userEvent: 'input',
          annotations: [Transaction.userEvent.of('input'), noteEdit.of(true)],
        }),
      ]),
    ).toBe(false);
    expect(shouldTypewriterCenter([base.update({ changes: { from: 0, insert: 'remote' } })])).toBe(false);
  });

  it('tracks programmatic editor scroll window', () => {
    markProgrammaticEditorScroll();
    expect(isRecentProgrammaticEditorScroll(240)).toBe(true);
  });
});
