import { describe, expect, it } from 'vitest';
import { dedupeLints, looksIndonesian, maskForGrammar, matchCase, splitParagraphs, wordAtPos } from './text';

describe('writing/text', () => {
  it('masks CriticMarkup, footnotes, code, and links while keeping exact UTF-16 offsets', () => {
    const raw = 'She walked {--slowly--}{++quickly++} past [the pier](https://example.com)[^1]. {>>check tone<<}\n\n[^1]: Note here.';
    const masked = maskForGrammar(raw);
    expect(masked.length).toBe(raw.length);
    expect(masked).not.toContain('slowly');
    expect(masked).toContain('quickly');
    expect(masked).toContain('the pier');
    expect(masked).not.toContain('https://example.com');
    expect(masked).not.toContain('check tone');
    expect(masked).not.toContain('Note here');
    expect(masked.indexOf('quickly')).toBe(raw.indexOf('quickly'));
    expect(masked.indexOf('the pier')).toBe(raw.indexOf('the pier'));
  });

  it('keeps the replacement side of CriticMarkup substitutions at its exact offset', () => {
    const raw = 'He saw {~~teh~>the~~} lantern.';
    const masked = maskForGrammar(raw);
    expect(masked.length).toBe(raw.length);
    expect(masked).not.toContain('teh');
    expect(masked.slice(raw.indexOf('the'), raw.indexOf('the') + 3)).toBe('the');
  });

  it('preserves UTF-16 offsets when masking around emoji surrogate pairs', () => {
    const comment = '😀 hi <!-- note --> text';
    const maskedComment = maskForGrammar(comment);
    expect(maskedComment.length).toBe(comment.length);
    expect(maskedComment).not.toContain('<!--');
    expect(maskedComment).not.toContain('note');
    expect(maskedComment.indexOf('text')).toBe(comment.indexOf('text'));

    const deleted = 'Hi {--gone 😀--} stay';
    const maskedDeleted = maskForGrammar(deleted);
    expect(maskedDeleted.length).toBe(deleted.length);
    expect(maskedDeleted).not.toContain('gone');
    expect(maskedDeleted.indexOf('stay')).toBe(deleted.indexOf('stay'));
  });

  it('detects Indonesian prose and passes English prose', () => {
    expect(looksIndonesian('Kapal feri itu berderit di dermaga saat Mara merapikan mantelnya dan melihat ke laut.')).toBe(true);
    expect(looksIndonesian('The ferry groaned against the pilings as Mara adjusted her coat by the lantern.')).toBe(false);
    expect(looksIndonesian('Short line.')).toBe(false);
  });

  it('splits paragraphs with accurate offsets and hashes', () => {
    const body = 'First paragraph here.\n\nSecond paragraph here.\n\nKapal itu berderit di dermaga malam ini dengan tenang.';
    const parts = splitParagraphs(body);
    expect(parts).toHaveLength(3);
    expect(parts[0].offset).toBe(0);
    expect(parts[1].offset).toBe(body.indexOf('Second'));
    expect(parts[1].indonesian).toBe(false);
    expect(parts[2].indonesian).toBe(true);
  });

  it('matches capitalization on thesaurus replacements', () => {
    expect(matchCase('quiet', 'hushed')).toBe('hushed');
    expect(matchCase('Quiet', 'hushed')).toBe('Hushed');
    expect(matchCase('QUIET', 'hushed')).toBe('HUSHED');
  });

  it('finds word at caret or single-word selection', () => {
    const text = 'The quiet lantern glowed.';
    expect(wordAtPos(text, 6, 6)).toEqual({ from: 4, to: 9, word: 'quiet' });
    expect(wordAtPos(text, 4, 9)).toEqual({ from: 4, to: 9, word: 'quiet' });
    expect(wordAtPos(text, 4, 17)).toBeNull();
  });

  it('deduplicates overlapping lints on identical spans', () => {
    const out = dedupeLints([
      { from: 5, to: 8, kind: 'spelling', rule: 'SpellCheck', message: 'typo', suggestions: ['the', 'tea'] },
      { from: 5, to: 8, kind: 'grammar', rule: 'The', message: 'definite article', suggestions: ['the'] },
    ]);
    expect(out).toHaveLength(1);
    expect(out[0].rule).toBe('The');
    expect(out[0].suggestions).toEqual(['the', 'tea']);
  });
});
