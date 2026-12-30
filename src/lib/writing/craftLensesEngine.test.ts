import { EditorState, Text } from '@codemirror/state';
import { EditorView } from '@codemirror/view';
import { describe, expect, it } from 'vitest';
import { proseDialect } from '../editor/setup';
import {
  compileWordMatcher,
  docHasAnyDialogue,
  isIndonesianReduplication,
  normalizeRepeatStem,
  scanCraftLens,
  scanParagraphDialogue,
  scanWordsInSlice,
  tokenizeCodexNames,
} from './craftLensesEngine';

function makeView(doc: string): EditorView {
  const parent = document.createElement('div');
  const state = EditorState.create({ doc, extensions: [proseDialect()] });
  return new EditorView({ state, parent });
}

describe('craftLensesEngine', () => {
  it('scans dialogue across straight, curly, single (with apostrophe guards), guillemet, and CJK quotes', () => {
    expect(scanParagraphDialogue('He said, "Hello."', 0).spans).toEqual([{ from: 9, to: 17 }]);
    expect(scanParagraphDialogue('She whispered, \u201cRun.\u201d', 0).spans).toEqual([{ from: 15, to: 21 }]);
    expect(scanParagraphDialogue("He muttered, \u2018Don\u2019t go.\u2019", 0).spans).toEqual([{ from: 13, to: 24 }]);
    expect(scanParagraphDialogue('Dogs\u2019 bowls don\u2019t rattle.', 0).spans).toEqual([]);
    expect(scanParagraphDialogue('«Bonjour,» dit-il.', 0).spans).toEqual([{ from: 0, to: 10 }]);
    expect(scanParagraphDialogue('「静かに」と言った。', 0).spans).toEqual([{ from: 0, to: 5 }]);
  });

  it('guards empty-dialogue scenes without dimming and ignores quotes inside CriticMarkup comments', () => {
    const view = makeView('Rain fell steadily. {>>"hidden quote"<<} Shadows stretched across the hall.');
    try {
      expect(docHasAnyDialogue(view.state.doc)).toBe(false);
      const res = scanCraftLens(view, {
        id: 'dialogue',
        dialogueInvert: false,
        words: [],
        codexWords: [],
        version: 1,
      });
      expect(res.noDialogue).toBe(true);
      expect(res.spans).toEqual([]);
    } finally {
      view.destroy();
    }
  });

  it('dims narration in dialogue mode and dims dialogue in narration-only flip mode', () => {
    const view = makeView('He paused. "Stay here," she said.');
    try {
      const normal = scanCraftLens(view, {
        id: 'dialogue',
        dialogueInvert: false,
        words: [],
        codexWords: [],
        version: 1,
      });
      expect(normal.noDialogue).toBe(false);
      expect(normal.spans.map((s) => view.state.sliceDoc(s.from, s.to))).toEqual(['He paused. ', ' she said.']);

      const flipped = scanCraftLens(view, {
        id: 'dialogue',
        dialogueInvert: true,
        words: [],
        codexWords: [],
        version: 2,
      });
      expect(flipped.spans.map((s) => view.state.sliceDoc(s.from, s.to))).toEqual(['"Stay here,"']);
    } finally {
      view.destroy();
    }
  });

  it('normalizes stems safely, skips Indonesian reduplication & Codex names, and flags both echo occurrences', () => {
    expect(normalizeRepeatStem('buku')).toBe('buku');
    expect(normalizeRepeatStem('kamu')).toBe('kamu');
    expect(normalizeRepeatStem('masalah')).toBe('masalah');
    expect(normalizeRepeatStem('lenteranya')).toBe('lentera');
    expect(normalizeRepeatStem('lanterns')).toBe('lantern');

    expect(isIndonesianReduplication('kata-kata')).toBe(true);
    expect(isIndonesianReduplication('berlari-lari')).toBe(true);
    expect(isIndonesianReduplication('sehari-hari')).toBe(true);
    expect(isIndonesianReduplication('melihat-lihat')).toBe(true);

    const codexWords = tokenizeCodexNames([
      {
        title: 'Siti Nurhaliza',
        aliases: [
          { text: 'Bunda', disabled: false },
          { text: 'Lentera', disabled: true },
        ],
      },
    ]);
    expect(codexWords).toContain('siti');
    expect(codexWords).toContain('bunda');
    expect(codexWords).not.toContain('lentera');

    const view = makeView(
      'Siti lifted the lantern near the stone wall while Siti watched the lanterns flicker and berlari-lari home.',
    );
    try {
      const res = scanCraftLens(view, {
        id: 'repeats',
        dialogueInvert: false,
        words: [],
        codexWords,
        version: 1,
      });
      const hitTexts = res.spans.map((s) => view.state.sliceDoc(s.from, s.to));
      expect(hitTexts).toEqual(['lantern', 'lanterns']);
    } finally {
      view.destroy();
    }
  });

  it('matches 500 phrases over 100K chars in bounded time and preserves UTF-16 offsets across İ and emoji', () => {
    const words = Array.from({ length: 500 }, (_, i) => (i === 0 ? 'seemed to' : `phrase${i} tail`));
    const matcher = compileWordMatcher(words);
    const sample = 'İstanbul 🌧️ café\u0301 seemed to glow across the harbor.';
    const hits = scanWordsInSlice(sample, 0, matcher, 0, sample.length);
    expect(hits).toHaveLength(1);
    expect(sample.slice(hits[0].from, hits[0].to)).toBe('seemed to');

    const huge = 'quiet stone alley '.repeat(5_600) + 'seemed to echo.';
    const t0 = performance.now();
    const hugeHits = scanWordsInSlice(huge, 0, matcher, 0, huge.length);
    expect(performance.now() - t0).toBeLessThan(1000);
    expect(hugeHits).toHaveLength(1);
  });

  it('stays bounded on adversarial substitutions, unmatched single quotes, same-prefix tries, and multi-paragraph quotes', () => {
    const badSubs = '{~~x~~}'.repeat(15_000);
    const badSingle = '\u2018a '.repeat(25_000);
    const t0 = performance.now();
    expect(docHasAnyDialogue(Text.of([badSubs, badSingle]))).toBe(false);
    expect(performance.now() - t0).toBeLessThan(1000);

    const samePrefixWords = Array.from({ length: 500 }, (_, i) => `very long shared prefix word${i}`);
    const matcher = compileWordMatcher(samePrefixWords);
    const corpus = 'very long shared prefix nope '.repeat(3_500) + 'very long shared prefix word499.';
    const t1 = performance.now();
    const hits = scanWordsInSlice(corpus, 0, matcher, 0, corpus.length);
    expect(performance.now() - t1).toBeLessThan(1000);
    expect(hits).toHaveLength(1);
    expect(corpus.slice(hits[0].from, hits[0].to)).toBe('very long shared prefix word499');

    const v2 = makeView('"First paragraph without closing\n\n"Second paragraph closes."');
    const v3 = makeView('```\n"code quote"\n```\n{>>\n"comment quote"\n<<}\nPlain text.');
    try {
      expect(docHasAnyDialogue(v2.state.doc)).toBe(true);
      expect(docHasAnyDialogue(v3.state.doc)).toBe(false);
    } finally {
      v2.destroy();
      v3.destroy();
    }

    const overHyphen = `${'a'.repeat(129)}-tail`;
    const mTail = compileWordMatcher(['tail']);
    expect(scanWordsInSlice(overHyphen, 0, mTail, 0, overHyphen.length)).toEqual([]);
  });

  it('stays bounded on a 100K-char single paragraph and 100K-char single token', () => {
    const hugePara = `"Hello" ` + 'a'.repeat(100_000);
    const view = makeView(hugePara);
    try {
      const t0 = performance.now();
      const d = scanCraftLens(view, { id: 'dialogue', dialogueInvert: false, words: [], codexWords: [], version: 1 });
      const r = scanCraftLens(view, { id: 'repeats', dialogueInvert: false, words: [], codexWords: [], version: 2 });
      expect(performance.now() - t0).toBeLessThan(1000);
      expect(d.noDialogue).toBe(false);
      expect(r.spans).toEqual([]);
    } finally {
      view.destroy();
    }
  });
});
