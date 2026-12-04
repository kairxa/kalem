import { describe, expect, it } from 'vitest';
import { findQuote } from './find';

describe('findQuote', () => {
  it('the first occurrence, offsets into the body', () => {
    const body = 'The ferry was late. The ferry left.';
    expect(findQuote(body, 'ferry')).toEqual({ start: 4, end: 9 });
    expect(body.slice(4, 9)).toBe('ferry');
  });

  it('after typing above it, the quote moves with the text', () => {
    expect(findQuote('New line.\n\nThe ferry was late.', 'ferry was')).toEqual({ start: 15, end: 24 });
  });

  it('runs of whitespace (a soft break, CRLF, tabs) match one space; the quote is trimmed', () => {
    const body = 'The ferry\r\nwas   late.';
    const at = findQuote(body, '  ferry was late ')!;
    expect(body.slice(at.start, at.end)).toBe('ferry\r\nwas   late');
  });

  it('NFC on both sides (a decomposed body, a composed quote)', () => {
    const body = 'Café on the pier';
    const at = findQuote(body, 'Café on')!;
    expect(at).toEqual({ start: 0, end: 8 });
    expect(findQuote('Café', 'Café')).toEqual({ start: 0, end: 4 });
  });

  it('UTF-16: an emoji and an em dash before the quote', () => {
    const body = '🌊 Waves — the ferry';
    const at = findQuote(body, 'the ferry')!;
    expect(body.slice(at.start, at.end)).toBe('the ferry');
  });

  it('not there, or blank: null', () => {
    expect(findQuote('The ferry was late.', 'the boat')).toBeNull();
    expect(findQuote('The ferry was late.', '   ')).toBeNull();
  });
});
