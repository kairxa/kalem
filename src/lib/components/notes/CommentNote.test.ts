import { afterEach, describe, expect, it } from 'vitest';
import { cleanup, render, screen } from '@testing-library/svelte';
import { flushSync } from 'svelte';
import '../../test/resize-observer';
import type { CommentInfo } from '../../editor/dialect/state';
import { registerNoteTag } from '../../editor/extensions';
import NoteDesk from './test/NoteDesk.svelte';

function comment(text: string): CommentInfo {
  const to = 6 + text.length;
  return { id: 'comment-1', k: 1, comment: { kind: 'comment', from: 0, to, innerFrom: 3, innerTo: 3 + text.length }, highlight: null, text, anchor: 0, from: 0, to };
}

const offs: (() => void)[] = [];
afterEach(() => {
  cleanup();
  for (const off of offs.splice(0)) off();
});

const note = () => screen.getByTestId('comment-note');
const box = () => screen.getByTestId<HTMLTextAreaElement>('comment-text');
const header = () => note().querySelector('.nh > span')!.textContent;

describe('a tagged comment note', () => {
  it('a registered tag: data-tag, its label, no prefix, read-only; Resolve stays', () => {
    offs.push(registerNoteTag('x', { label: () => 'X note' }));
    render(NoteDesk, { props: { comment: comment('@x: the tide is wrong') } });
    expect(note().dataset.tag).toBe('x');
    expect(note().getAttribute('aria-label')).toBe('X note');
    expect(header()).toBe('X note');
    expect(box().value).toBe('the tide is wrong');
    expect(box().readOnly).toBe(true);
    expect(screen.getByTestId('comment-resolve')).toBeTruthy();
  });

  it('registering later updates a note already on screen, and the removal undoes it', () => {
    render(NoteDesk, { props: { comment: comment('@x: later') } });
    expect(header()).toBe('Comment');
    const off = registerNoteTag('x', { label: () => 'X note' });
    flushSync();
    expect(header()).toBe('X note');
    expect(box().value).toBe('later');
    off();
    flushSync();
    expect(header()).toBe('Comment');
    expect(box().value).toBe('@x: later');
  });

  it('an unregistered tag: data-tag only; the text as written, editable', () => {
    render(NoteDesk, { props: { comment: comment('@y: mine') } });
    expect(note().dataset.tag).toBe('y');
    expect(header()).toBe('Comment');
    expect(box().value).toBe('@y: mine');
    expect(box().readOnly).toBe(false);
  });

  for (const text of ['@X: shout', ' @x: late', 'plain words']) {
    it(`"${text}" is no tag: a plain comment`, () => {
      offs.push(registerNoteTag('x', { label: () => 'X note' }));
      render(NoteDesk, { props: { comment: comment(text) } });
      expect(note().dataset.tag).toBeUndefined();
      expect(header()).toBe('Comment');
      expect(box().value).toBe(text);
      expect(box().readOnly).toBe(false);
    });
  }
});
