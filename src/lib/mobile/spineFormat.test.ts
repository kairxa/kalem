import { describe, expect, it } from 'vitest';
import type { FormatItem } from '../editor/formatItems';
import {
  computeOverflowFormatIds,
  computeViewsFade,
  DISMISS_RESERVE,
  formatBarWidth,
  splitFormatBarItems,
  trimSelectionRange,
} from './spineFormat';

function item(id: string): FormatItem {
  return { id, label: id, group: 'mark', run: () => {} } as unknown as FormatItem;
}

describe('spineFormat', () => {
  it('computes bar widths with note/mark divider gap and overflow trigger', () => {
    expect(formatBarWidth([], false)).toBe(0);
    expect(formatBarWidth([item('bold'), item('italic')], false)).toBe(2 * 44 + 2);
    expect(formatBarWidth([item('bold'), item('comment')], false)).toBe(2 * 44 + 2 + 3);
    expect(formatBarWidth([item('comment'), item('footnote')], true)).toBe(3 * 44 + 4);
  });

  it('moves items into overflow in priority order while reserving space for dismiss', () => {
    const all = [
      item('bold'),
      item('italic'),
      item('heading'),
      item('quote'),
      item('link'),
      item('codex'),
      item('comment'),
      item('footnote'),
    ];
    const thesaurus = item('thesaurus');

    expect([...computeOverflowFormatIds(all, 0, true)]).toEqual([]);
    expect([...computeOverflowFormatIds(all, 600, true)]).toEqual([]);

    const tight = splitFormatBarItems(all, thesaurus, 386);
    expect(tight.overflow.map((i) => i.id)).toEqual(['link', 'codex', 'thesaurus']);
    expect(tight.primary.map((i) => i.id)).toEqual(['bold', 'italic', 'heading', 'quote', 'comment', 'footnote']);
    expect(tight.firstNoteIdx).toBe(4);
    expect(formatBarWidth(tight.primary, true) + DISMISS_RESERVE).toBeLessThanOrEqual(386);

    const narrow320 = splitFormatBarItems(all, undefined, 308, true);
    expect(narrow320.primary.map((i) => i.id)).toEqual(['bold', 'italic', 'comment', 'footnote']);
    expect(narrow320.overflow.map((i) => i.id)).toEqual(['heading', 'quote', 'link', 'codex']);
    expect(formatBarWidth(narrow320.primary, true) + DISMISS_RESERVE).toBeLessThanOrEqual(308);
  });

  it('trims leading and trailing selection whitespace without inverting range', () => {
    expect(trimSelectionRange('  hello  ', 10, 19)).toEqual({ from: 12, to: 17 });
    expect(trimSelectionRange('word', 4, 8)).toEqual({ from: 4, to: 8 });
    expect(trimSelectionRange('   ', 5, 8)).toEqual({ from: 8, to: 8 });
  });

  it('computes horizontal view-strip scroll fades with 2px threshold', () => {
    expect(computeViewsFade(300, 300, 0)).toEqual({ left: false, right: false });
    expect(computeViewsFade(400, 300, 0)).toEqual({ left: false, right: true });
    expect(computeViewsFade(400, 300, 50)).toEqual({ left: true, right: true });
    expect(computeViewsFade(400, 300, 99)).toEqual({ left: true, right: false });
  });
});
