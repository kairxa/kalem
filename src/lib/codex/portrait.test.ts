import { describe, expect, it } from 'vitest';
import { DEFAULT_PORTRAIT_FOCUS, portraitMonogram, portraitPosition } from './portrait';

describe('portraitPosition', () => {
  it('defaults to upper-portrait focus when unset', () => {
    expect(portraitPosition(null)).toBe('50% 22%');
    expect(portraitPosition(undefined)).toBe('50% 22%');
    expect(portraitPosition(DEFAULT_PORTRAIT_FOCUS)).toBe('50% 22%');
  });

  it('rounds and clamps focus coordinates to 0..100%', () => {
    expect(portraitPosition([0.334, 0.678])).toBe('33% 68%');
    expect(portraitPosition([-0.2, 1.4])).toBe('0% 100%');
  });
});

describe('portraitMonogram', () => {
  it('extracts two-word Latin initials', () => {
    expect(portraitMonogram({ title: 'Mara Kisaragi', name: null })).toEqual({ glyph: 'MK', cjk: false });
    expect(portraitMonogram({ title: 'The Brass Lantern', name: null })).toEqual({ glyph: 'BL', cjk: false });
  });

  it('handles single-word and blank titles', () => {
    expect(portraitMonogram({ title: 'Tokio', name: null })).toEqual({ glyph: 'T', cjk: false });
    expect(portraitMonogram({ title: '   ', name: null })).toEqual({ glyph: '·', cjk: false });
  });

  it('prefers native CJK glyph when present', () => {
    expect(
      portraitMonogram({
        title: 'Satō Yūki',
        name: { culture: 'ja', given: 'Yūki', family: 'Satō', single: null, patronym: null, native: '佐藤 悠希' },
      }),
    ).toEqual({ glyph: '悠', cjk: true });
    expect(portraitMonogram({ title: '佐藤', name: null })).toEqual({ glyph: '佐', cjk: true });
  });
});
