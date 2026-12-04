import { describe, expect, it } from 'vitest';

import fixture from '../../../src-tauri/tests/fixtures/contract/plot.json';
import beatsData from '../../../src-tauri/resources/beats.v1.json';
import type { BeatDef, BinderNode, BinderTree, CountUnit, PlotStructure } from '../ipc';
import { setLocale } from '../i18n';
import { timing } from '../testing/timing';
import { beatName, beatPlaces, beatSlug, fieldValueLabel, formatPercent, parsePercent, rowsToBeats, type BeatRow } from './beats';

interface FxScene {
  id: string;
  words: number;
  chars: number;
  beat?: string;
}
interface FxFolder {
  folder: string;
  beat?: string;
  children: FxItem[];
}
type FxItem = FxScene | FxFolder;

let n = 0;
function node(item: FxItem): BinderNode {
  const base = { label: null, status: null, trashed_from: null, synopsis: null, keywords: [], doc_type: null, compile: true };
  if ('folder' in item) {
    const children = item.children.map(node);
    const sum = (k: 'words' | 'chars') => children.reduce((s, c) => s + c.counts[k], 0);
    return { ...base, id: `f${n++}`.padEnd(8, 'f'), kind: 'folder', title: item.folder, path: `manuscript/${item.folder}`, counts: { words: sum('words'), chars: sum('chars') }, meta: item.beat ? { beat: item.beat } : {}, children };
  }
  return { ...base, id: item.id, kind: 'doc', title: item.id, path: `manuscript/${item.id}.md`, counts: { words: item.words, chars: item.chars }, meta: item.beat ? { beat: item.beat } : {}, children: [] };
}

function treeOf(manuscript: FxItem[], trash: FxItem[]): BinderTree {
  const children = manuscript.map(node);
  return {
    manuscript: { ...node({ folder: 'Manuscript', children: [] }), id: 'mnscrpt1', children },
    trash: trash.map(node),
  };
}

function structureOf(s: { template: string; beats?: BeatDef[] } | null): PlotStructure | null {
  if (!s) return null;
  if (s.template === 'custom') return { template: 'custom', beats: s.beats ?? [] };
  const tpl = beatsData.templates.find((t) => t.id === s.template)!;
  return { template: s.template, beats: tpl.beats.map((b) => ({ id: b.id, name: null, at: b.at, end: 'end' in b ? (b.end as number) : null })) };
}

const near = (a: number | null, b: number | null) => (a === null || b === null ? a === b : Math.abs(a - b) < 0.0005);

describe('beatPlaces (contract/plot.json › beats)', () => {
  for (const c of fixture.beats) {
    it(c.name, () => {
      const got = beatPlaces(treeOf(c.manuscript as FxItem[], c.trash as FxItem[]), structureOf(c.structure as never), c.unit as CountUnit);
      expect(got.map((p) => p.beat.id)).toEqual(c.expect.map((e) => e.beat));
      got.forEach((p, i) => {
        const e = c.expect[i];
        const label = `${c.name} › ${e.beat}`;
        expect(near(p.expected, e.expected), `${label} expected ${p.expected} ≠ ${e.expected}`).toBe(true);
        expect(near(p.expectedEnd, e.expected_end), `${label} expectedEnd`).toBe(true);
        expect(near(p.actual, e.actual), `${label} actual ${p.actual} ≠ ${e.actual}`).toBe(true);
        expect(near(p.actualEnd, e.actual_end), `${label} actualEnd ${p.actualEnd} ≠ ${e.actual_end}`).toBe(true);
        expect(near(p.delta, e.delta), `${label} delta`).toBe(true);
        expect(p.scenes, label).toEqual(e.scenes);
      });
    });
  }

  it('the exit case: the midpoint is at 38 % (expected 50 %)', () => {
    const c = fixture.beats[0];
    const mid = beatPlaces(treeOf(c.manuscript as FxItem[], c.trash as FxItem[]), structureOf(c.structure as never), 'words').find((p) => p.beat.id === 'midpoint')!;
    expect(Math.round(mid.actual! * 100)).toBe(38);
    expect(Math.round(mid.expected * 100)).toBe(50);
  });
});

describe('names', () => {
  it('a custom beat keeps its name; a built-in one has none (the UI translates it)', () => {
    expect(beatName({ id: 'twist', name: 'The twist', at: 62.5, end: 70 }, 'custom')).toBe('The twist');
    expect(beatName({ id: 'nope', name: null, at: 1, end: null }, 'save-the-cat')).toBe('nope');
  });
  it('fieldValueLabel maps only the beat field', () => {
    const s: PlotStructure = { template: 'custom', beats: [{ id: 'hook', name: 'Hook', at: 0, end: null }] };
    expect(fieldValueLabel(s, 'beat', 'hook')).toBe('Hook');
    expect(fieldValueLabel(s, 'beat', 'gone')).toBe('gone');
    expect(fieldValueLabel(s, 'mood', 'hook')).toBe('hook');
    expect(fieldValueLabel(null, 'beat', 'hook')).toBe('hook');
  });
});

describe('speed (DoD #14)', () => {
  const big = () => {
    const stc = structureOf({ template: 'save-the-cat' })!;
    const chapters: FxItem[] = Array.from({ length: 100 }, (_, c) => ({
      folder: `Chapter ${c + 1}`,
      children: Array.from({ length: 20 }, (_, i) => {
        const k = c * 20 + i;
        const beat = k % 133 === 0 ? stc.beats[Math.min(14, k / 133)].id : undefined;
        return { id: `s${k}`.padEnd(8, '0'), words: 800 + (k % 400), chars: 4800 + (k % 2400), beat };
      }),
    }));
    return { stc, tree: treeOf(chapters, []) };
  };

  it('beatPlaces on 2,000 scenes in 100 chapters places all 15 beats', () => {
    const { stc, tree } = big();
    expect(beatPlaces(tree, stc, 'words').filter((p) => p.actual !== null)).toHaveLength(15);
  });

  timing('beatPlaces on 2,000 scenes in 100 chapters takes ≤ 5 ms', () => {
    const { stc, tree } = big();
    beatPlaces(tree, stc, 'words');
    const runs: number[] = [];
    for (let i = 0; i < 9; i++) {
      const t0 = performance.now();
      const places = beatPlaces(tree, stc, 'words');
      runs.push(performance.now() - t0);
      expect(places.filter((p) => p.actual !== null)).toHaveLength(15);
    }
    runs.sort((a, b) => a - b);
    const median = runs[4];
    console.log(`beatPlaces, 2,000 scenes: median ${median.toFixed(2)} ms (best ${runs[0].toFixed(2)} ms)`);
    expect(median).toBeLessThanOrEqual(5);
  });
});

describe('formatPercent', () => {
  it('formats a fraction in the UI language', () => {
    setLocale('en');
    expect(formatPercent(0.375)).toBe('38%');
    setLocale('id');
    expect(formatPercent(0.5)).toBe(new Intl.NumberFormat('id', { style: 'percent' }).format(0.5));
    setLocale('en');
  });
});

describe('the structure sheet rows', () => {
  const row = (name: string, at: string, end = '', id: string | null = null): BeatRow => ({ id, name, at, end });

  it('parses a percent typed with a dot or a comma, 0–100', () => {
    expect([parsePercent('62.5'), parsePercent(' 62,5 '), parsePercent('0'), parsePercent('100')]).toEqual([62.5, 62.5, 0, 100]);
    expect([parsePercent(''), parsePercent('140'), parsePercent('-1'), parsePercent('5%'), parsePercent('1e2')]).toEqual([null, null, null, null, null]);
  });

  it('slugs names to beat ids', () => {
    expect(beatSlug('The twist')).toBe('the-twist');
    expect(beatSlug("Kai's Return")).toBe('kais-return');
    expect(beatSlug('Titik Tengah — Café')).toBe('titik-tengah-cafe');
    expect(beatSlug('…')).toBe('beat');
    expect(beatSlug('x'.repeat(50)).length).toBe(40);
  });

  it('keeps the ids rows came with and slugs the new ones, unique', () => {
    const got = rowsToBeats([row('Opening Image', '0', '1', 'opening-image'), row('The twist', '62.5', '70'), row('The twist', '80'), row('Renamed', '90', '', 'opening-image')]);
    expect(got).toEqual({
      beats: [
        { id: 'opening-image', name: 'Opening Image', at: 0, end: 1 },
        { id: 'the-twist', name: 'The twist', at: 62.5, end: 70 },
        { id: 'the-twist-2', name: 'The twist', at: 80, end: null },
        { id: 'renamed', name: 'Renamed', at: 90, end: null },
      ],
    });
  });

  it('reports the first problem', () => {
    expect(rowsToBeats([])).toEqual({ error: 'errorEmpty', row: -1 });
    expect(rowsToBeats([row('A', '1'), row('  ', '2')])).toEqual({ error: 'errorName', row: 1 });
    expect(rowsToBeats([row('A', '140')])).toEqual({ error: 'errorAt', row: 0 });
    expect(rowsToBeats([row('A', '')])).toEqual({ error: 'errorAt', row: 0 });
    expect(rowsToBeats([row('A', '50', '40')])).toEqual({ error: 'errorEnd', row: 0 });
    expect(rowsToBeats([row('A', '50', '101')])).toEqual({ error: 'errorEnd', row: 0 });
  });
});
