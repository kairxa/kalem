import { describe, expect, it } from 'vitest';

import type { DiffGranularity } from '../lib/ipc/types/DiffGranularity';
import fixture from '../../src-tauri/tests/fixtures/contract/diff.json';
import { charTokens, diffTexts, sides, wordTokens } from './mock-diff';

describe('mock diff: contract cases (diff.json)', () => {
  for (const c of fixture.cases) {
    it(c.name, () => {
      const d = diffTexts(c.old, c.new, c.granularity as DiffGranularity);
      expect(d.ops).toEqual(c.ops);
      expect(d.inserted).toEqual(c.inserted);
      expect(d.deleted).toEqual(c.deleted);
    });
  }
});

describe('mock diff: tokens', () => {
  it('splits words, whitespace, CJK and punctuation', () => {
    expect(wordTokens("anak-anak don't  run, 駅の")).toEqual(['anak-anak', ' ', "don't", '  ', 'run', ',', ' ', '駅', 'の']);
    expect(wordTokens('-x- a’b')).toEqual(['-', 'x', '-', ' ', 'a’b']);
  });
  it('keeps grapheme clusters whole in char mode', () => {
    expect(charTokens('a👋🏽é')).toEqual(['a', '👋🏽', 'é']);
  });
});

function rng(seed: number) {
  return () => {
    seed = (seed + 0x6d2b79f5) | 0;
    let t = Math.imul(seed ^ (seed >>> 15), 1 | seed);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

const PIECES = [
  'the', 'ferry', 'lantern', 'Mara', "don't", 'anak-anak', 'kapal', 'dermaga', 'yang', 'sepi',
  '雨', 'が', 'ホーム', 'の', '駅', '静かに', ' ', ' ', ' ', '  ', '\n', '\n\n', '.', ',', '“', '”', '👋🏽', 'é', '—', '-',
];

function randomText(r: () => number, max: number): string {
  let s = '';
  const n = Math.floor(r() * max);
  for (let i = 0; i < n; i++) s += PIECES[Math.floor(r() * PIECES.length)];
  return s;
}

function mutate(r: () => number, s: string): string {
  const toks = wordTokens(s);
  const out: string[] = [];
  for (const t of toks) {
    const x = r();
    if (x < 0.15) continue;
    if (x < 0.3) out.push(PIECES[Math.floor(r() * PIECES.length)]);
    out.push(t);
  }
  if (r() < 0.3) out.push(randomText(r, 4));
  return out.join('');
}

describe('mock diff: property (both sides reconstruct)', () => {
  for (const granularity of ['word', 'char'] as const) {
    it(`random EN+ID+JA texts, ${granularity}`, () => {
      const r = rng(granularity === 'word' ? 42 : 7);
      for (let i = 0; i < 400; i++) {
        const a = randomText(r, 30);
        const b = r() < 0.2 ? randomText(r, 30) : mutate(r, a);
        const d = diffTexts(a, b, granularity);
        const s = sides(d);
        expect(s.old, `case ${i}`).toBe(a);
        expect(s.new, `case ${i}`).toBe(b);
        for (let k = 0; k < d.ops.length; k++) {
          expect(d.ops[k].text).not.toBe('');
          if (k > 0) {
            expect(d.ops[k].kind).not.toBe(d.ops[k - 1].kind);
            expect([d.ops[k - 1].kind, d.ops[k].kind]).not.toEqual(['insert', 'delete']);
          }
        }
        if (a === b) expect(d.ops.every((o) => o.kind === 'equal')).toBe(true);
      }
    });
  }
});
