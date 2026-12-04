export const GLYPHS = {
  comment: 'M3 3.5h10v6.6H7.4L4.8 12.5v-2.4H3z',
  footnote: 'M2.5 12.5h8M2.5 9h6M11.8 2.6v4.6M10.5 3.8l1.3-1.2',
  check: 'M3.5 8.6l2.9 2.9 6.1-6.9',
  cross: 'M4.6 4.6l6.8 6.8M11.4 4.6l-6.8 6.8',
} as const;

export type GlyphName = keyof typeof GLYPHS;
