import { describe, expect, it } from 'vitest';
import { findChunkAtOffset, prepareReadAloudChunks } from './readAloudText';

describe('readAloudText', () => {
  it('rejoins EN and ID dialogue tags and keeps abbreviations intact', () => {
    const en = '“Go now!” she whispered. Dr. Smith waited outside.';
    const enChunks = prepareReadAloudChunks(en, 'en');
    expect(enChunks.map((c) => c.text)).toEqual([
      '“Go now!” she whispered.',
      'Dr. Smith waited outside.',
    ]);

    const id = '“Pergi!” katanya pelan. Bp. Budi dan dkk. sudah menunggu.';
    const idChunks = prepareReadAloudChunks(id, 'id');
    expect(idChunks.map((c) => c.text)).toEqual([
      '“Pergi!” katanya pelan.',
      'Bp. Budi dan dkk. sudah menunggu.',
    ]);
  });

  it('strips CriticMarkup deletions/comments, footnotes, images, and code fences while speaking insertions and substitutions', () => {
    const md = [
      '## Chapter One',
      '',
      'She {--walked--}{++ran++} to the {~~old~>new~~} [pier](https://example.com)[^1]. {==Quietly.==}{>>cut this?<<}',
      '',
      '![alt text](img.png)',
      '',
      '```ts',
      'const ignored = true;',
      '```',
      '',
      '[^1]: Never read aloud.',
    ].join('\n');
    const chunks = prepareReadAloudChunks(md, 'en');
    const joined = chunks.map((c) => c.text).join(' ');
    expect(joined).toContain('Chapter One');
    expect(joined).toContain('She ran to the new pier.');
    expect(joined).toContain('Quietly.');
    expect(joined).not.toContain('walked');
    expect(joined).not.toContain('old');
    expect(joined).not.toContain('cut this');
    expect(joined).not.toContain('ignored');
    expect(joined).not.toContain('Never read aloud');
    expect(joined).not.toContain('alt text');
    for (const c of chunks) {
      expect(c.from).toBeGreaterThanOrEqual(0);
      expect(c.to).toBeGreaterThan(c.from);
      expect(c.to).toBeLessThanOrEqual(md.length);
    }
  });

  it('soft-splits long sentences into <= 280 char chunks and resolves cursor offsets', () => {
    const longSentence = `${'word '.repeat(90).trim()}.`;
    const chunks = prepareReadAloudChunks(longSentence, 'en');
    expect(chunks.length).toBeGreaterThan(1);
    for (const c of chunks) {
      expect(c.text.length).toBeLessThanOrEqual(280);
    }
    const midPos = Math.floor(longSentence.length / 2);
    const idx = findChunkAtOffset(chunks, midPos);
    expect(idx).toBeGreaterThanOrEqual(0);
    expect(idx).toBeLessThan(chunks.length);
  });
});
