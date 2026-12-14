import { describe, expect, it } from 'vitest';
import { activeRoom, beatTicks, readingLine, sectionAt } from './spine';

describe('activeRoom', () => {
  it('maps each desk view to its unified Spine room', () => {
    expect(activeRoom({ view: 'write', codexDesk: false })).toBe('write');
    expect(activeRoom({ view: 'write', codexDesk: true })).toBe('codex');
    expect(activeRoom({ view: 'corkboard', codexDesk: false })).toBe('board');
    expect(activeRoom({ view: 'outliner', codexDesk: false })).toBe('board');
    expect(activeRoom({ view: 'plot', codexDesk: false })).toBe('plot');
    expect(activeRoom({ view: 'plan', codexDesk: false })).toBe('plot');
    expect(activeRoom({ view: 'timeline', codexDesk: false })).toBe('plot');
    expect(activeRoom({ view: 'codex', codexDesk: false })).toBe('codex');
    expect(activeRoom({ view: 'names', codexDesk: false })).toBe('codex');
    expect(activeRoom({ view: 'history', codexDesk: false })).toBe('history');
  });

  it('lights no room pill on research files or welcome', () => {
    expect(activeRoom({ view: 'research', codexDesk: false })).toBeNull();
    expect(activeRoom({ view: 'welcome', codexDesk: false })).toBeNull();
  });
});

describe('sectionAt', () => {
  const line = 200;

  it('is Manuscript at the top, while the later headings are below the line', () => {
    expect(sectionAt([], line)).toBe('manuscript');
    expect(sectionAt([{ section: 'collections', top: 900 }, { section: 'trash', top: 1300 }], line)).toBe('manuscript');
  });

  it('follows the last heading at or above the line, both ways', () => {
    expect(sectionAt([{ section: 'collections', top: 200 }, { section: 'trash', top: 600 }], line)).toBe('collections');
    expect(sectionAt([{ section: 'collections', top: -300 }, { section: 'trash', top: 120 }], line)).toBe('trash');
    expect(sectionAt([{ section: 'collections', top: 201 }, { section: 'trash', top: 600 }], line)).toBe('manuscript');
  });

  it('tracks Manuscript → Codex → Research → Collections → Trash while scrolling', () => {
    const at = (offset: number) =>
      sectionAt(
        [
          { section: 'codex', top: 300 - offset },
          { section: 'research', top: 500 - offset },
          { section: 'collections', top: 700 - offset },
          { section: 'trash', top: 900 - offset },
        ],
        line,
      );
    expect([0, 150, 350, 550, 750].map(at)).toEqual(['manuscript', 'codex', 'research', 'collections', 'trash']);
  });

  it('takes headings in any order and skips a missing section', () => {
    expect(sectionAt([{ section: 'trash', top: -40 }, { section: 'collections', top: -400 }], line)).toBe('trash');
    expect(sectionAt([{ section: 'trash', top: 10 }], line)).toBe('trash');
  });
});

describe('readingLine', () => {
  it('is a third of the sheet, sliding to its bottom over the last two thirds of a long scroll', () => {
    expect(readingLine(600, 0, 10_000)).toBe(200);
    expect(readingLine(600, 5_000, 10_000)).toBe(200);
    expect(readingLine(600, 9_400 - 400, 10_000)).toBe(200);
    expect(readingLine(600, 9_400 - 200, 10_000)).toBe(400);
    expect(readingLine(600, 9_400, 10_000)).toBe(600);
  });

  it('keeps the third on a sheet that does not scroll, and slides less on a short scroll', () => {
    expect(readingLine(600, 0, 500)).toBe(200);
    expect(readingLine(600, 0, 700)).toBe(200);
    expect(readingLine(600, 100, 700)).toBe(300);
  });
});

describe('beatTicks (M7a)', () => {
  const place = (id: string, expected: number, actual: number | null) => ({ beat: { id }, expected, actual });
  it('a hairline per expected place, a filled tick per placed beat, in template order', () => {
    const t = beatTicks([place('hook', 0, 0.02), place('b-story', 0.22, null), place('midpoint', 0.5, 0.38)]);
    expect(t.targets).toEqual([
      { id: 'hook', at: 0 },
      { id: 'b-story', at: 0.22 },
      { id: 'midpoint', at: 0.5 },
    ]);
    expect(t.placed).toEqual([
      { id: 'hook', at: 0.02 },
      { id: 'midpoint', at: 0.38 },
    ]);
  });
  it('stays on the rule; nothing without places', () => {
    expect(beatTicks([place('x', 1.2, -0.1)])).toEqual({ targets: [{ id: 'x', at: 1 }], placed: [{ id: 'x', at: 0 }] });
    expect(beatTicks([])).toEqual({ targets: [], placed: [] });
  });
});
