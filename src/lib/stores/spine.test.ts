import { describe, expect, it } from 'vitest';
import { beatTicks, deskSection, readingLine, sectionAt, spineMark, type SpineState } from './spine';

const base: SpineState = {
  history: false,
  searching: false,
  contentsOpen: true,
  contentsSection: 'manuscript',
  collectionBoard: false,
  trashedScene: false,
  codexDesk: false,
};

describe('spineMark', () => {
  it('History wins over everything', () => {
    expect(spineMark({ ...base, history: true, searching: true, contentsSection: 'trash', collectionBoard: true })).toBe('history');
  });

  it('then the search panel', () => {
    expect(spineMark({ ...base, searching: true, contentsSection: 'collections' })).toBe('search');
  });

  it('with Contents open, the section it is scrolled to, whatever the desk shows', () => {
    expect(spineMark(base)).toBe('manuscript');
    expect(spineMark({ ...base, contentsSection: 'collections' })).toBe('collections');
    expect(spineMark({ ...base, contentsSection: 'trash', collectionBoard: true })).toBe('trash');
    expect(spineMark({ ...base, contentsSection: 'manuscript', trashedScene: true })).toBe('manuscript');
  });

  it('with Contents folded, the desk', () => {
    const folded = { ...base, contentsOpen: false, contentsSection: 'trash' as const };
    expect(spineMark(folded)).toBe('manuscript');
    expect(spineMark({ ...folded, collectionBoard: true })).toBe('collections');
    expect(spineMark({ ...folded, trashedScene: true })).toBe('trash');
    expect(spineMark({ ...folded, collectionBoard: true, trashedScene: true })).toBe('collections');
  });

  it('deskSection: what the desk shows (a tile pin holds only while it agrees)', () => {
    const none = { collectionBoard: false, trashedScene: false, codexDesk: false };
    expect(deskSection(none)).toBe('manuscript');
    expect(deskSection({ ...none, collectionBoard: true })).toBe('collections');
    expect(deskSection({ ...none, trashedScene: true })).toBe('trash');
    expect(deskSection({ ...none, codexDesk: true })).toBe('codex');
  });

  it('M4: Codex takes the mark in order, scrolled to or (folded) with an entry on the desk', () => {
    expect(spineMark({ ...base, contentsSection: 'codex' })).toBe('codex');
    expect(spineMark({ ...base, contentsOpen: false, codexDesk: true })).toBe('codex');
    expect(spineMark({ ...base, contentsOpen: false, codexDesk: true, collectionBoard: true })).toBe('collections');
    expect(spineMark({ ...base, contentsOpen: true, codexDesk: true })).toBe('manuscript');
  });
});

describe('M6b: Research', () => {
  it('takes the mark scrolled to, or (folded) with a research note or file on the desk', () => {
    expect(spineMark({ ...base, contentsSection: 'research' })).toBe('research');
    expect(spineMark({ ...base, contentsOpen: false, researchDesk: true })).toBe('research');
    expect(spineMark({ ...base, contentsOpen: true, researchDesk: true })).toBe('manuscript');
    expect(spineMark({ ...base, history: true, researchDesk: true })).toBe('history');
  });

  it('deskSection: a board or a trashed scene first, then the Codex, then Research', () => {
    const none = { collectionBoard: false, trashedScene: false, codexDesk: false };
    expect(deskSection({ ...none, researchDesk: true })).toBe('research');
    expect(deskSection({ ...none, researchDesk: true, collectionBoard: true })).toBe('collections');
    expect(deskSection({ ...none, researchDesk: true, codexDesk: true })).toBe('codex');
    expect(deskSection({ ...none, researchDesk: false })).toBe('manuscript');
  });

  it('sectionAt: Manuscript → Codex → Research → Collections → Trash while scrolling', () => {
    const at = (offset: number) =>
      sectionAt(
        [
          { section: 'codex', top: 300 - offset },
          { section: 'research', top: 500 - offset },
          { section: 'collections', top: 700 - offset },
          { section: 'trash', top: 900 - offset },
        ],
        200,
      );
    expect([0, 150, 350, 550, 750].map(at)).toEqual(['manuscript', 'codex', 'research', 'collections', 'trash']);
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

  it('M4: Manuscript → Codex → Collections → Trash while scrolling', () => {
    const at = (offset: number) =>
      sectionAt(
        [
          { section: 'codex', top: 300 - offset },
          { section: 'collections', top: 600 - offset },
          { section: 'trash', top: 900 - offset },
        ],
        line,
      );
    expect([0, 150, 450, 750].map(at)).toEqual(['manuscript', 'codex', 'collections', 'trash']);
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
