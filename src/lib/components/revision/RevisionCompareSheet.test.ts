import { afterEach, describe, expect, it, vi } from 'vitest';
import { cleanup, fireEvent, render } from '@testing-library/svelte';
import { tick } from 'svelte';
import '../../test/dom';
import { ipc, type Diff } from '../../ipc';
import { editorSession } from '../../stores/editorSession.svelte';
import { revision } from '../../stores/revision.svelte';
import RevisionCompareSheet from './RevisionCompareSheet.svelte';

const settle = async () => {
  for (let i = 0; i < 5; i++) await Promise.resolve();
  await tick();
};
const tid = (id: string) => document.querySelector<HTMLElement>(`[data-testid="${id}"]`)!;

function openCompare() {
  revision.compare = {
    id: 's1',
    round: 2,
    granularity: 'word',
    layout: 'inline',
    diff: { ops: [{ kind: 'insert', text: 'New words.' }], inserted: { words: 2, chars: 10 }, deleted: { words: 0, chars: 0 } },
  };
}

afterEach(() => {
  cleanup();
  revision.compare = null;
  vi.restoreAllMocks();
  document.body.innerHTML = '';
});

describe('the revision compare sheet', () => {
  it('a layout switch keeps the focus where it is', async () => {
    render(RevisionCompareSheet);
    openCompare();
    await settle();
    expect(document.activeElement).toBe(tid('revision-compare-close'));
    const layout = tid('compare-layout');
    layout.focus();
    revision.setLayout('side');
    await settle();
    expect(document.activeElement).toBe(layout);
  });

  it('closed with no pill showing, the keys go to the text', async () => {
    const focus = vi.spyOn(editorSession, 'focus').mockImplementation(() => {});
    render(RevisionCompareSheet);
    openCompare();
    await settle();
    tid('revision-compare-close').click();
    await settle();
    expect(revision.compare).toBeNull();
    expect(focus).toHaveBeenCalledTimes(1);
  });

  it('Tab wraps cleanly inside the sheet with Words selected and with Letters selected', async () => {
    render(RevisionCompareSheet);
    openCompare();
    await settle();
    const sheet = tid('revision-compare-sheet');
    const closeBtn = tid('revision-compare-close');
    const wordBtn = tid('compare-granularity-word');
    const charBtn = tid('compare-granularity-char');

    expect(wordBtn.tabIndex).toBe(0);
    expect(charBtn.tabIndex).toBe(-1);
    wordBtn.focus();
    const tabForward = new KeyboardEvent('keydown', { key: 'Tab', bubbles: true, cancelable: true });
    sheet.dispatchEvent(tabForward);
    expect(tabForward.defaultPrevented).toBe(true);
    expect(document.activeElement).toBe(closeBtn);

    const shiftTabFromClose = new KeyboardEvent('keydown', { key: 'Tab', shiftKey: true, bubbles: true, cancelable: true });
    sheet.dispatchEvent(shiftTabFromClose);
    expect(shiftTabFromClose.defaultPrevented).toBe(true);
    expect(document.activeElement).toBe(wordBtn);

    revision.compare = { ...revision.compare!, granularity: 'char' };
    await settle();
    expect(wordBtn.tabIndex).toBe(-1);
    expect(charBtn.tabIndex).toBe(0);
    charBtn.focus();
    const tabFromChar = new KeyboardEvent('keydown', { key: 'Tab', bubbles: true, cancelable: true });
    sheet.dispatchEvent(tabFromChar);
    expect(tabFromChar.defaultPrevented).toBe(true);
    expect(document.activeElement).toBe(closeBtn);

    const shiftTabToChar = new KeyboardEvent('keydown', { key: 'Tab', shiftKey: true, bubbles: true, cancelable: true });
    sheet.dispatchEvent(shiftTabToChar);
    expect(shiftTabToChar.defaultPrevented).toBe(true);
    expect(document.activeElement).toBe(charBtn);
  });

  it('rapidly arrowing Words -> Letters -> Words while Letters is pending settles on Words', async () => {
    const pending: { granularity: string; resolve: (d: Diff) => void }[] = [];
    vi.spyOn(ipc, 'revisionCompare').mockImplementation(
      (_id, _round, granularity) =>
        new Promise<Diff>((resolve) => {
          pending.push({ granularity, resolve });
        }),
    );
    render(RevisionCompareSheet);
    openCompare();
    await settle();
    const wordBtn = tid('compare-granularity-word');
    const charBtn = tid('compare-granularity-char');

    wordBtn.focus();
    await fireEvent.keyDown(wordBtn, { key: 'ArrowRight' });
    await settle();
    expect(document.activeElement).toBe(charBtn);
    expect(revision.compare?.granularity).toBe('char');

    await fireEvent.keyDown(charBtn, { key: 'ArrowLeft' });
    await settle();
    expect(document.activeElement).toBe(wordBtn);
    expect(revision.compare?.granularity).toBe('word');
    expect(pending.map((p) => p.granularity)).toEqual(['char', 'word']);

    const charDiff: Diff = { ops: [{ kind: 'insert', text: 'CHAR' }], inserted: { words: 1, chars: 4 }, deleted: { words: 0, chars: 0 } };
    const wordDiff: Diff = { ops: [{ kind: 'insert', text: 'WORD' }], inserted: { words: 1, chars: 4 }, deleted: { words: 0, chars: 0 } };
    pending[0].resolve(charDiff);
    await settle();
    expect(revision.compare?.granularity).toBe('word');
    expect(wordBtn.getAttribute('aria-checked')).toBe('true');

    pending[1].resolve(wordDiff);
    await settle();
    expect(revision.compare?.granularity).toBe('word');
    expect(revision.compare?.diff).toEqual(wordDiff);
    expect(document.activeElement).toBe(wordBtn);
  });
});
