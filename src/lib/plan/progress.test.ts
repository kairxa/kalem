import { describe, expect, it } from 'vitest';
import type { BinderNode, BinderTree, CodexEntry, CodexKind, JsonValue } from '../ipc';
import { firstOpenStep, planProgress, stateOf, type StepProgress } from './progress';
import { chartDone, countWords, planFolders, sceneGroups } from './steps';
import { timing } from '../testing/timing';

const ZERO = { words: 0, chars: 0 };
const node = (id: string, kind: 'doc' | 'folder', title: string, extra: Partial<BinderNode> = {}, children: BinderNode[] = []): BinderNode => ({
  id,
  kind,
  title,
  path: `manuscript/${id}`,
  label: null,
  status: kind === 'doc' ? 'draft' : null,
  trashed_from: null,
  counts: { ...ZERO },
  synopsis: null,
  keywords: [],
  meta: {},
  doc_type: null,
  compile: true,
  children,
  ...extra,
});
const doc = (id: string, synopsis: string | null = null, extra: Partial<BinderNode> = {}) => node(id, 'doc', `Scene ${id}`, { synopsis, ...extra });
const folder = (id: string, children: BinderNode[] = [], synopsis: string | null = null) => node(id, 'folder', `Folder ${id}`, { synopsis }, children);
const tree = (children: BinderNode[], trash: BinderNode[] = []): BinderTree => ({ manuscript: folder('root', children), trash });
const entry = (id: string, kind: CodexKind = 'character', summary: string | null = null, meta: Record<string, JsonValue> = {}): CodexEntry => ({
  id,
  kind,
  title: `Entry ${id}`,
  aliases: [],
  summary,
  tint: null,
  meta,
  path: `codex/${id}.md`,
  link: true,
  family: [],
  name: null,
});
const info = (logline: string | null = null, synopsis: string | null = null) => ({ logline, synopsis });

const table = (p: StepProgress[]) => p.map((s) => [s.state, s.done, s.total]);
const step = (p: StepProgress[], n: number) => p[n - 1];

describe('planProgress (DoD #7)', () => {
  it('an empty project: steps 1–7 empty, opens on step 1', () => {
    const p = planProgress(tree([]), info(), []);
    expect(table(p)).toEqual([
      ['empty', 0, 1],
      ['empty', 0, 1],
      ['empty', 0, 0],
      ['empty', 0, 0],
      ['empty', 0, 0],
      ['empty', 0, 0],
      ['empty', 0, 0],
    ]);
    expect(firstOpenStep(p)).toBe(1);
  });

  it('no tree and no info: every step empty', () => {
    expect(planProgress(null, null, []).every((s) => s.state === 'empty')).toBe(true);
  });

  it('step 1 is done with a logline, blank does not count', () => {
    expect(step(planProgress(tree([]), info('A woman waits.'), []), 1).state).toBe('done');
    expect(step(planProgress(tree([]), info('   '), []), 1).state).toBe('empty');
  });

  it('step 2 is done with a synopsis', () => {
    expect(step(planProgress(tree([]), info(null, 'One paragraph.'), []), 2)).toEqual({ step: 2, state: 'done', done: 1, total: 1 });
  });

  it('step 3: characters with a summary of the character entries (partial)', () => {
    const p = planProgress(tree([]), info(), [entry('a', 'character', 'Back home.'), entry('b'), entry('c', 'character', '  ')]);
    expect(step(p, 3)).toEqual({ step: 3, state: 'partial', done: 1, total: 3 });
  });

  it('step 3 counts characters only (places, items, lore never)', () => {
    const p = planProgress(tree([]), info(), [entry('a', 'character', 'x'), entry('p', 'place'), entry('i', 'item'), entry('l', 'lore')]);
    expect(step(p, 3)).toEqual({ step: 3, state: 'done', done: 1, total: 1 });
  });

  it('no character: steps 3 and 5 empty', () => {
    const p = planProgress(tree([]), info(), [entry('p', 'place', 'A harbour.', { era: '1989' })]);
    expect(step(p, 3).state).toBe('empty');
    expect(step(p, 5).state).toBe('empty');
    expect(step(p, 5).total).toBe(0);
  });

  it('step 4: folders with a synopsis of the parts and chapters; the root never', () => {
    const t = tree([folder('p1', [folder('c1', [doc('s1')], 'The festival.'), folder('c2', [doc('s2')])], 'Part one.')]);
    t.manuscript.synopsis = 'the root never counts';
    expect(step(planProgress(t, info(), []), 4)).toEqual({ step: 4, state: 'partial', done: 2, total: 3 });
  });

  it('step 4 counts a part that holds only folders', () => {
    const t = tree([folder('p1', [folder('c1')], 'Part.')]);
    expect(step(planProgress(t, info(), []), 4)).toEqual({ step: 4, state: 'partial', done: 1, total: 2 });
  });

  it('step 4 done when every folder has a synopsis', () => {
    const t = tree([folder('c1', [], 'a'), folder('c2', [], 'b')]);
    expect(step(planProgress(t, info(), []), 4).state).toBe('done');
  });

  it('step 4: trashed folders never count', () => {
    const t = tree([folder('c1', [], 'a')], [folder('gone', [doc('g1', 'syn')], null)]);
    expect(step(planProgress(t, info(), []), 4)).toEqual({ step: 4, state: 'done', done: 1, total: 1 });
  });

  it('step 5: a character with meta keys and no blank value is done', () => {
    const p = planProgress(tree([]), info(), [entry('a', 'character', null, { age: '34', role: 'Mechanic' }), entry('b', 'character', null, { age: '40', role: '' })]);
    expect(step(p, 5)).toEqual({ step: 5, state: 'partial', done: 1, total: 2 });
  });

  it('step 5: a character whose meta is empty is not done', () => {
    const p = planProgress(tree([]), info(), [entry('a', 'character', 'x', {})]);
    expect(step(p, 5)).toEqual({ step: 5, state: 'empty', done: 0, total: 1 });
  });

  it('step 5: only blank values (null, spaces, [], {}) is not done; numbers and booleans are values', () => {
    expect(chartDone({ meta: { a: null, b: '  ', c: [], d: {} } })).toBe(false);
    expect(chartDone({ meta: { age: 34, alive: false, tags: ['x'] } })).toBe(true);
    expect(chartDone({ meta: { age: 34, role: null } })).toBe(false);
  });

  it('step 6: done with at least one scene, the count is the scenes', () => {
    const p = planProgress(tree([folder('c1', [doc('s1'), doc('s2')]), doc('s3')]), info(), []);
    expect(step(p, 6)).toEqual({ step: 6, state: 'done', done: 3, total: 3 });
  });

  it('step 6: a chapter without scenes is still empty', () => {
    expect(step(planProgress(tree([folder('c1')]), info(), []), 6).state).toBe('empty');
  });

  it('steps 6 and 7: trashed scenes never count', () => {
    const t = tree([folder('c1', [doc('s1', 'Mara waits.')])], [doc('t1', 'gone'), folder('tf', [doc('t2', 'gone')])]);
    const p = planProgress(t, info(), []);
    expect(step(p, 6)).toEqual({ step: 6, state: 'done', done: 1, total: 1 });
    expect(step(p, 7)).toEqual({ step: 7, state: 'done', done: 1, total: 1 });
  });

  it('step 7: scenes with a synopsis of the scenes', () => {
    const p = planProgress(tree([folder('c1', [doc('s1', 'a'), doc('s2'), doc('s3', ' ')]), doc('s4', 'b')]), info(), []);
    expect(step(p, 7)).toEqual({ step: 7, state: 'partial', done: 2, total: 4 });
  });

  it('Codex entries never count as scenes or folders', () => {
    const p = planProgress(tree([]), info(), [entry('a', 'character', 'x', { age: '1' }), entry('l', 'lore', 'y')]);
    expect(step(p, 6).total).toBe(0);
    expect(step(p, 4).total).toBe(0);
    expect(step(p, 7).total).toBe(0);
  });

  it('opens on the first step that is not done', () => {
    const t = tree([folder('c1', [doc('s1', 'syn')], 'chap')]);
    const full = planProgress(t, info('one', 'two'), [entry('a', 'character', 'sum', { age: '3' })]);
    expect(full.every((s) => s.state === 'done')).toBe(true);
    expect(firstOpenStep(full)).toBe(1);
    const noChart = planProgress(t, info('one', 'two'), [entry('a', 'character', 'sum', { age: '' })]);
    expect(firstOpenStep(noChart)).toBe(5);
    const noLog = planProgress(t, info(null, 'two'), []);
    expect(firstOpenStep(noLog)).toBe(1);
    const noSyn = planProgress(t, info('one'), []);
    expect(firstOpenStep(noSyn)).toBe(2);
  });

  it('stateOf: empty, partial, done', () => {
    expect([stateOf(0, 0), stateOf(0, 3), stateOf(1, 3), stateOf(3, 3)]).toEqual(['empty', 'empty', 'partial', 'done']);
  });

  it('the "plan" seed shape: steps 3 and 5 partial (one summary missing, one blank role)', () => {
    const t = tree([folder('p1', [folder('c1', [doc('s1', 'a'), doc('s2', 'b')], 'Chapter.'), folder('c2', [doc('s3', 'c')], 'Chapter two.')], 'Part.')]);
    const chars = [
      entry('mara', 'character', 'Back for Obon.', { age: '34', occupation: 'Archivist', origin: 'Shiomi', role: 'Protagonist' }),
      entry('kai', 'character', 'The man who never came.', { age: '35', occupation: 'Mechanic', origin: 'Shiomi', role: '' }),
      entry('tokio', 'character', null, { age: '70', occupation: 'Ferryman', origin: 'Shiomi', role: 'Mentor' }),
      entry('pier', 'place', 'The pier.', { era: '' }),
    ];
    const p = planProgress(t, info('A woman waits.', 'Mara comes home.'), chars);
    expect(table(p)).toEqual([
      ['done', 1, 1],
      ['done', 1, 1],
      ['partial', 2, 3],
      ['done', 3, 3],
      ['partial', 2, 3],
      ['done', 3, 3],
      ['done', 3, 3],
    ]);
    expect(firstOpenStep(p)).toBe(3);
  });

  timing('speed: 2,000 scenes and 300 entries in ≤ 5 ms', () => {
    const chapters: BinderNode[] = [];
    for (let c = 0; c < 100; c++) {
      const scenes: BinderNode[] = [];
      for (let i = 0; i < 20; i++) scenes.push(doc(`s${c}-${i}`, i % 3 ? 'syn' : null));
      chapters.push(folder(`c${c}`, scenes, c % 2 ? 'chap' : null));
    }
    const t = tree([folder('part', chapters, 'part')]);
    const entries: CodexEntry[] = [];
    for (let i = 0; i < 300; i++) entries.push(entry(`e${i}`, (['character', 'place', 'item'] as const)[i % 3], i % 2 ? 'x' : null, { age: String(i), role: i % 5 ? 'r' : '' }));
    planProgress(t, info('a', 'b'), entries);
    const runs: number[] = [];
    for (let k = 0; k < 20; k++) {
      const t0 = performance.now();
      planProgress(t, info('a', 'b'), entries);
      runs.push(performance.now() - t0);
    }
    runs.sort((a, b) => a - b);
    const median = runs[Math.floor(runs.length / 2)];
    console.log(`[plan progress] 2,000 scenes, 300 entries: median ${median.toFixed(3)} ms, worst ${runs[runs.length - 1].toFixed(3)} ms (budget 5 ms)`);
    expect(median).toBeLessThanOrEqual(5);
  });
});

describe('plan lists', () => {
  it('planFolders: binder pre-order with depth, the root never', () => {
    const t = tree([folder('p1', [folder('c1'), folder('c2', [folder('deep')])]), folder('p2'), doc('s1')]);
    expect(planFolders(t).map((f) => [f.node.id, f.depth])).toEqual([
      ['p1', 0],
      ['c1', 1],
      ['c2', 1],
      ['deep', 2],
      ['p2', 0],
    ]);
  });

  it('sceneGroups: the grid chapter columns; Loose scenes only while the root holds a scene or there is no chapter', () => {
    const t = tree([folder('p1', [folder('c1', [doc('s1'), doc('s2')]), folder('c2')]), doc('s3')]);
    const groups = sceneGroups(t, null);
    expect(groups.map((g) => [g.folder, g.loose, g.scenes.map((s) => s.id)])).toEqual([
      ['root', true, ['s3']],
      ['c1', false, ['s1', 's2']],
      ['c2', false, []],
    ]);
    expect(groups[1].kicker).toBe('Folder p1');
    expect(sceneGroups(tree([folder('c1', [doc('s1')])]), null).map((g) => g.folder)).toEqual(['c1']);
    expect(sceneGroups(tree([]), null).map((g) => [g.folder, g.loose])).toEqual([['root', true]]);
  });

  it('sceneGroups: an empty folder a placeholder names as its parent is a part, not a group', () => {
    const t = tree([folder('p1')]);
    expect(sceneGroups(t, { structure: null, columns: [{ id: 'ph1', title: 'Chapter 3', parent: 'p1', after: null }] }).map((g) => g.folder)).toEqual(['root']);
  });

  it('countWords: words as the counting rules split them', () => {
    expect(countWords('A woman waits for a ferry that stopped running.')).toBe(9);
    expect(countWords('anak-anak — pulang… 3,000 !')).toBe(3);
    expect(countWords('   ')).toBe(0);
  });
});
