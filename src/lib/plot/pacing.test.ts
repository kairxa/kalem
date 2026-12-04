import { afterEach, describe, expect, it } from 'vitest';
import type { BeatDef, BinderNode, BinderTree, PlotStructure } from '../ipc';
import { setLocale } from '../i18n';
import type { BeatPlace } from './beats';
import type { Column } from './grid';
import { beatSpan, chapterShares, drift, driftShort, driftText, pacingNote, percentOf, placedBeats, previewText, ringOf, sceneStarts, spanLabel } from './pacing';

const beat = (id: string, at: number, end: number | null = null): BeatDef => ({ id, name: null, at, end });
const S: PlotStructure = { template: 'three-act', beats: [beat('inciting', 12), beat('debate', 10, 20), beat('midpoint', 50)] };

const node = (id: string, kind: 'doc' | 'folder', words: number, children: BinderNode[] = []): BinderNode => ({
  id,
  kind,
  title: id.toUpperCase(),
  path: `manuscript/${id}`,
  label: null,
  status: null,
  trashed_from: null,
  counts: { words, chars: words * 5 },
  synopsis: null,
  keywords: [],
  meta: {},
  doc_type: null,
  compile: true,
  children,
});
const D = (id: string, words: number) => node(id, 'doc', words);
const F = (id: string, children: BinderNode[]) => node(id, 'folder', 0, children);
const tree = (children: BinderNode[]): BinderTree => ({ manuscript: F('root', children), trash: [] });
const col = (key: string, kind: Column['kind'], scenes: string[], title: string | null = key): Column => ({
  key,
  kind,
  title,
  kicker: null,
  folder: kind === 'chapter' ? key : null,
  parent: null,
  placeholder: null,
  sortKey: null,
  scenes,
});
const place = (b: BeatDef, actual: number | null): BeatPlace => ({
  beat: b,
  expected: b.at / 100,
  expectedEnd: b.end === null ? null : b.end / 100,
  actual,
  actualEnd: actual,
  scenes: actual === null ? [] : ['s'],
  delta: null,
});

afterEach(() => setLocale('en'));

describe('drift against a point or a span', () => {
  it('a point beat drifts from its point', () => {
    expect(drift(12, beat('x', 12))).toEqual({ points: 0, kind: 'on' });
    expect(drift(17.4, beat('x', 12))).toEqual({ points: 5, kind: 'late' });
    expect(drift(9, beat('x', 12))).toEqual({ points: 3, kind: 'early' });
  });

  it('anywhere inside a span is on pace; outside counts from the near edge', () => {
    const b = beat('debate', 10, 20);
    expect(beatSpan(b)).toEqual([10, 20]);
    for (const at of [10, 15, 20]) expect(drift(at, b).kind).toBe('on');
    expect(drift(27, b)).toEqual({ points: 7, kind: 'late' });
    expect(drift(4, b)).toEqual({ points: 6, kind: 'early' });
  });

  it('a backwards span counts as its start point', () => {
    expect(beatSpan(beat('x', 30, 20))).toEqual([30, 30]);
  });

  it('#49: the expected ring sits at a span\'s midpoint, a point beat at its point', () => {
    expect(ringOf(beat('debate', 10, 20))).toBe(15);
    expect(ringOf(beat('catalyst', 10))).toBe(10);
    expect(ringOf(beat('x', 30, 20))).toBe(30);
  });

  it('labels the span, the short drift, and the sentence (singular at 1)', () => {
    expect(spanLabel(beat('x', 12))).toBe('12%');
    expect(spanLabel(beat('x', 10, 20))).toBe('10–20%');
    expect(driftShort({ points: 4, kind: 'late' })).toBe('+4');
    expect(driftShort({ points: 4, kind: 'early' })).toBe('−4');
    expect(driftText({ points: 1, kind: 'late' })).toBe('+1 point late');
    expect(driftText({ points: 6, kind: 'early' })).toBe('−6 points early');
    expect(driftText({ points: 0, kind: 'on' })).toBe('on pace');
  });

  it('percentOf clamps to 0–100', () => {
    expect([-0.2, 0, 0.126, 1, 1.4].map(percentOf)).toEqual([0, 0, 13, 100, 100]);
  });
});

describe('previewText', () => {
  it('says where the beat would land against its span', () => {
    expect(previewText(S.beats[1], S, 0.27, null)).toBe('Would land at 27% against 10–20%: +7 points late');
  });

  it('names the beat it replaces, but not itself', () => {
    expect(previewText(S.beats[1], S, 0.15, 'inciting')).toMatch(/^Would land at 15% against 10–20%: on pace · replaces .+/);
    expect(previewText(S.beats[1], S, 0.15, 'debate')).toBe('Would land at 15% against 10–20%: on pace');
    expect(previewText(S.beats[1], S, 0.15, 'gone')).toBe('Would land at 15% against 10–20%: on pace');
  });
});

describe('sceneStarts and chapterShares', () => {
  const t = tree([F('c1', [D('a', 100), D('b', 300)]), F('c2', [D('c', 600)]), F('c3', [])]);

  it('a scene starts at the share of manuscript words before it', () => {
    expect([...sceneStarts(t, 'words')]).toEqual([
      ['a', 0],
      ['b', 0.1],
      ['c', 0.4],
    ]);
  });

  it('an empty manuscript spaces scenes evenly', () => {
    expect([...sceneStarts(tree([D('a', 0), D('b', 0)]), 'words')]).toEqual([
      ['a', 0],
      ['b', 0.5],
    ]);
  });

  it('each chapter with scenes owns its stretch of the ruler; planned and empty ones none', () => {
    const nodes = new Map<string, BinderNode>([
      ['a', D('a', 100)],
      ['b', D('b', 300)],
      ['c', D('c', 600)],
    ]);
    const shares = chapterShares([col('c1', 'chapter', ['a', 'b']), col('ph:x', 'placeholder', []), col('c2', 'chapter', ['c']), col('c3', 'chapter', [])], nodes, 'words');
    expect(shares).toEqual([
      { key: 'c1', title: 'c1', from: 0, to: 0.4, count: 400, scenes: 2 },
      { key: 'c2', title: 'c2', from: 0.4, to: 1, count: 600, scenes: 1 },
    ]);
  });

  it('with no words yet, shares follow the scene count', () => {
    const nodes = new Map<string, BinderNode>([
      ['a', D('a', 0)],
      ['b', D('b', 0)],
      ['c', D('c', 0)],
    ]);
    const shares = chapterShares([col('c1', 'chapter', ['a']), col('c2', 'chapter', ['b', 'c'])], nodes, 'words');
    expect(shares.map((s) => [s.from, s.to])).toEqual([
      [0, 1 / 3],
      [1 / 3, 1],
    ]);
  });
});

describe('placedBeats and pacingNote', () => {
  it('skips unplaced beats and measures drift in whole percent', () => {
    const got = placedBeats([place(S.beats[0], 0.18), place(S.beats[1], null)]);
    expect(got).toHaveLength(1);
    expect(got[0]).toMatchObject({ at: 18, drift: { points: 6, kind: 'late' } });
  });

  it('nothing placed: the how-to note', () => {
    expect(pacingNote(S, [place(S.beats[0], null)], null)).toMatch(/^No beats placed yet/);
  });

  it('all on pace', () => {
    expect(pacingNote(S, [place(S.beats[0], 0.12), place(S.beats[1], 0.18)], null)).toBe('Every placed beat sits where Three-Act expects it.');
  });

  it('close: names the worst drift in points', () => {
    expect(pacingNote(S, [place(S.beats[0], 0.12), place(S.beats[2], 0.58)], null)).toBe('Placed beats sit within 8 points of where Three-Act expects them.');
  });

  it('far late: names the beat, and the empty chapter when there is one', () => {
    const note = pacingNote(S, [place(S.beats[2], 0.71)], 'Chapter 9');
    expect(note).toMatch(/lands at 71%, 21 points later than Three-Act expects \(50%\)\./);
    expect(note).toMatch(/Chapter 9 is still empty/);
  });

  it('far early never blames an empty chapter', () => {
    const note = pacingNote(S, [place(S.beats[2], 0.3)], 'Chapter 9');
    expect(note).toMatch(/20 points earlier/);
    expect(note).not.toMatch(/Chapter 9/);
  });

  it('speaks Indonesian too', () => {
    setLocale('id');
    expect(driftText({ points: 3, kind: 'late' })).not.toBe('+3 points late');
  });
});
