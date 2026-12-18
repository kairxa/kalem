import { describe, expect, it } from 'vitest';
import { EditorState } from '@codemirror/state';
import { extractQuoteText } from './extract';
import { canvasToPngBlob } from './export';
import { wrapQuoteLines } from './render';
import { QUOTE_CARD_THEMES } from '../themes/quoteCards';

function hexToRgb(hex: string): [number, number, number] {
  const clean = hex.replace('#', '');
  const n = parseInt(clean, 16);
  return [(n >> 16) & 255, (n >> 8) & 255, n & 255];
}

function relLuminance([r, g, b]: [number, number, number]): number {
  const ch = [r, g, b].map((v) => {
    const s = v / 255;
    return s <= 0.03928 ? s / 12.92 : Math.pow((s + 0.055) / 1.055, 2.4);
  });
  return 0.2126 * ch[0]! + 0.7152 * ch[1]! + 0.0722 * ch[2]!;
}

function contrastRatio(a: string, b: string): number {
  const la = relLuminance(hexToRgb(a));
  const lb = relLuminance(hexToRgb(b));
  const hi = Math.max(la, lb);
  const lo = Math.min(la, lb);
  return (hi + 0.05) / (lo + 0.05);
}

describe('Quote Card extraction', () => {
  it('strips Markdown, CriticMarkup comments and deletions, and keeps substitution new text', () => {
    const doc =
      '## Chapter\n\nThe **lantern** ferry {--waited--}{++drifted++} {~~slowly~>quietly~~} across the *harbour*{>>note to self<<}[^1].\n\n![ferry](ferry.png)\n\n[^1]: Harbor footnote.';
    const state = EditorState.create({ doc });
    const text = extractQuoteText(state, 0, doc.length);
    expect(text).toContain('The lantern ferry drifted quietly across the harbour.');
    expect(text).not.toContain('**');
    expect(text).not.toContain('waited');
    expect(text).not.toContain('slowly');
    expect(text).not.toContain('note to self');
    expect(text).not.toContain('[^1]');
    expect(text).not.toContain('ferry.png');
  });

  it('excludes partial selections inside CriticMarkup comments using full-document parsing', () => {
    const doc = 'Before {>>secret editorial note<<} after.';
    const state = EditorState.create({ doc });
    const from = doc.indexOf('editorial');
    const to = from + 'editorial'.length;
    expect(extractQuoteText(state, from, to)).toBe('');
  });

  it('excludes continued footnotes, HTML comments, hard-break backslashes, and preserves bare URLs', () => {
    const doc = [
      'Visit https://kalem.ink tonight\\',
      'with lanterns {--dim--}, bright<!-- private html note -->[^1].',
      '',
      '[^1]: First note paragraph.',
      '',
      '    Private second note paragraph.',
    ].join('\n');
    const state = EditorState.create({ doc });
    const full = extractQuoteText(state, 0, doc.length);
    expect(full).toContain('https://kalem.ink');
    expect(full).toContain('lanterns, bright.');
    expect(full).not.toContain('private html note');
    expect(full).not.toContain('Private second note');
    expect(full).not.toContain('\\');

    const contFrom = doc.indexOf('Private second');
    expect(extractQuoteText(state, contFrom, contFrom + 14)).toBe('');
  });

  it('decodes HTML entities and strips raw HTML tags without destroying escaped prose or inline code', () => {
    const doc = 'She&nbsp;said &ldquo;hello&rdquo; &mdash; <em>quietly</em>&#x2019;s <span class="x">world</span>.';
    const state = EditorState.create({ doc });
    expect(extractQuoteText(state, 0, doc.length)).toBe('She said “hello” — quietly’s world.');

    const sign = 'The sign read &lt;keep out&gt; in red.';
    expect(extractQuoteText(EditorState.create({ doc: sign }), 0, sign.length)).toBe(
      'The sign read <keep out> in red.',
    );

    const code = 'Type `a <b> c` carefully.';
    expect(extractQuoteText(EditorState.create({ doc: code }), 0, code.length)).toBe('Type a <b> c carefully.');

    const escaped = String.raw`Literal \<b\> tag.`;
    expect(extractQuoteText(EditorState.create({ doc: escaped }), 0, escaped.length)).toBe('Literal <b> tag.');

    const blockHtml = '<div>Block <!-- secret --> inner text</div>';
    expect(extractQuoteText(EditorState.create({ doc: blockHtml }), 0, blockHtml.length)).toBe('Block inner text');
  });
});

describe('Quote Card wrapping and export safety', () => {
  it('wraps CJK and never splits combining grapheme clusters', () => {
    const combining = `e\u0301`.repeat(6);
    const lines = wrapQuoteLines(combining, 3, (s) => [...new Intl.Segmenter(undefined, { granularity: 'grapheme' }).segment(s)].length);
    expect(lines).toEqual([`e\u0301`.repeat(3), `e\u0301`.repeat(3)]);

    const cjk = wrapQuoteLines('提灯の明かりが静かに揺れる', 4, (s) => s.length);
    expect(cjk).toEqual(['提灯の明', 'かりが静', 'かに揺れ', 'る']);
  });

  it('rejects when canvas.toBlob returns null', async () => {
    const fakeCanvas = { toBlob: (cb: (b: Blob | null) => void) => cb(null) } as unknown as HTMLCanvasElement;
    await expect(canvasToPngBlob(fakeCanvas)).rejects.toThrow();
  });
});

describe('Quote Card stationery themes', () => {
  it('provides 16 curated themes that all meet WCAG AA 4.5:1 contrast for body, attribution, and colophon', () => {
    expect(QUOTE_CARD_THEMES).toHaveLength(16);
    const ids = new Set(QUOTE_CARD_THEMES.map((th) => th.id));
    expect(ids.size).toBe(16);
    for (const theme of QUOTE_CARD_THEMES) {
      expect(contrastRatio(theme.ink, theme.bg), `${theme.id} ink`).toBeGreaterThanOrEqual(4.5);
      expect(contrastRatio(theme.inkSecondary, theme.bg), `${theme.id} secondary`).toBeGreaterThanOrEqual(4.5);
      expect(contrastRatio(theme.colophon, theme.bg), `${theme.id} colophon`).toBeGreaterThanOrEqual(4.5);
    }
  });
});

describe('Module boot order (no circular import TDZ)', () => {
  it('imports core entry points, navigation, drafting, sprint, and App cleanly', async () => {
    const mods = await Promise.all([
      import('../stores/ui.svelte'),
      import('../stores/settings.svelte'),
      import('../stores/project.svelte'),
      import('../app/navigation'),
      import('../stores/drafting.svelte'),
      import('../stores/sprint.svelte'),
      import('../../App.svelte'),
    ]);
    for (const m of mods) expect(m).toBeTruthy();
  });
});
