import { afterEach, describe, expect, it } from 'vitest';
import {
  anchorChanged,
  loadProjectDrafts,
  parseStoredDraft,
  remapAnchorRange,
  saveProjectDrafts,
  type MobileCommentDraft,
} from './drafts';

describe('mobile comment drafts helpers', () => {
  afterEach(() => {
    localStorage.clear();
  });

  it('parses valid drafts and rejects malformed or blank entries', () => {
    expect(parseStoredDraft(null)).toBeNull();
    expect(parseStoredDraft({ draftId: '1', docId: 'd1', text: '   ' })).toBeNull();
    expect(parseStoredDraft({ draftId: 1, docId: 'd1', text: 'ok' })).toBeNull();

    expect(
      parseStoredDraft({
        draftId: 'md-1',
        kind: 'footnote',
        docId: 'doc-1',
        quote: 'hello',
        from: 4,
        to: 9,
        prefix: 'pre',
        suffix: 'suf',
        text: 'note body',
      }),
    ).toEqual({
      draftId: 'md-1',
      kind: 'footnote',
      docId: 'doc-1',
      quote: 'hello',
      from: 4,
      to: 9,
      lo: 4,
      hi: 9,
      prefix: 'pre',
      suffix: 'suf',
      text: 'note body',
    });

    expect(
      parseStoredDraft({
        draftId: 'md-2',
        kind: 'other',
        docId: 'doc-2',
        from: Number.NaN,
        to: Number.POSITIVE_INFINITY,
        text: 'fallback',
      }),
    ).toMatchObject({
      draftId: 'md-2',
      kind: 'comment',
      quote: '',
      from: 0,
      to: 0,
      lo: 0,
      hi: 0,
      prefix: undefined,
      suffix: undefined,
    });
  });

  it('persists non-blank drafts and recovers cleanly from corrupted storage', () => {
    const valid: MobileCommentDraft = {
      draftId: 'md-1',
      kind: 'comment',
      docId: 'doc-1',
      quote: 'q',
      from: 1,
      to: 2,
      lo: 1,
      hi: 2,
      text: 'keep me',
    };
    const blank: MobileCommentDraft = { ...valid, draftId: 'md-2', text: '   ' };

    saveProjectDrafts('proj-a', new Map([['md-1', valid], ['md-2', blank]]));
    const loaded = loadProjectDrafts('proj-a');
    expect([...loaded.keys()]).toEqual(['md-1']);
    expect(loaded.get('md-1')).toEqual(valid);

    saveProjectDrafts('proj-a', new Map([['md-2', blank]]));
    expect(localStorage.getItem('kalem.mobileDrafts.proj-a')).toBeNull();

    localStorage.setItem('kalem.mobileDrafts.proj-bad', '{not-json');
    expect(loadProjectDrafts('proj-bad').size).toBe(0);
    expect(loadProjectDrafts(null).size).toBe(0);
  });

  it('remaps anchor ranges and detects anchor changes', () => {
    const base = { from: 5, to: 10, lo: 4, hi: 11, quote: 'abc' };
    expect(remapAnchorRange(base, (p) => p)).toBeNull();
    expect(remapAnchorRange(base, (p) => p + 3)).toEqual({ from: 8, to: 13, lo: 7, hi: 14, quote: 'abc' });
    expect(remapAnchorRange({ from: 5, to: 10 }, (p) => p)).toEqual({ from: 5, to: 10, lo: 5, hi: 10 });
    expect(remapAnchorRange({ from: 10, to: 5, lo: 10, hi: 5 }, (p) => p)).toEqual({ from: 10, to: 10, lo: 10, hi: 10 });

    expect(anchorChanged({ from: 2, to: 5, lo: 2, hi: 5, quote: 'hi' }, 2, 5, 'hi')).toBe(false);
    expect(anchorChanged({ from: 2, to: 5, lo: 1, hi: 5, quote: 'hi' }, 2, 5, 'hi')).toBe(true);
    expect(anchorChanged({ from: 2, to: 5, lo: 2, hi: 5, quote: 'hi' }, 2, 5, 'yo')).toBe(true);
  });
});
