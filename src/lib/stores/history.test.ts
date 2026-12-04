import { describe, expect, it } from 'vitest';
import type { Version, VersionKind } from '../ipc';
import { cleanDiffOps, foldOf, groupVersions, listMove, localDay, paragraphRows, sides, signed, splitReplace, visibleVersions } from './history';

let n = 0;
function v(kind: VersionKind, at: string, extra: Partial<Version> = {}): Version {
  return {
    id: `v${++n}`,
    kind,
    reason: kind === 'checkpoint' ? 'idle' : null,
    title: null,
    at,
    counts: { words: 0, chars: 0 },
    delta: { words: 0, chars: 0 },
    files: 1,
    device: 'mock-device',
    absent: false,
    origin: null,
    ...extra,
  };
}

describe('groupVersions', () => {
  it('groups by local day, newest first, with snapshots single and the rest folded per run', () => {
    const list = [
      v('checkpoint', '2026-10-22T21:10:00'),
      v('checkpoint', '2026-10-22T20:40:00'),
      v('snapshot', '2026-10-22T20:00:00', { title: 'Before rooftop' }),
      v('restore', '2026-10-22T19:00:00', { title: 'Draft one' }),
      v('checkpoint', '2026-10-22T18:00:00'),
      v('checkpoint', '2026-10-21T23:00:00'),
      v('snapshot', '2026-10-20T09:00:00'),
    ];
    const days = groupVersions(list);
    expect(days.map((d) => d.key)).toEqual(['2026-10-22', '2026-10-21', '2026-10-20']);
    expect(days[0].items.map((i) => (i.kind === 'snapshot' ? 'S' : `F${i.versions.length}`))).toEqual(['F2', 'S', 'F2']);
    expect(days[1].items.map((i) => i.kind)).toEqual(['fold']);
    expect(days[2].items.map((i) => i.kind)).toEqual(['snapshot']);
    const flat = days.flatMap((d) => d.items.flatMap((i) => (i.kind === 'snapshot' ? [i.version] : i.versions)));
    expect(flat.map((x) => x.id)).toEqual(list.map((x) => x.id));
  });

  it('fold keys stay stable when newer versions arrive (an open fold stays open)', () => {
    const old = [v('checkpoint', '2026-10-22T10:00:00'), v('checkpoint', '2026-10-22T09:00:00')];
    const before = groupVersions(old)[0].items[0];
    const after = groupVersions([v('snapshot', '2026-10-22T11:00:00'), ...old])[0].items[1];
    expect(after.kind === 'fold' && before.kind === 'fold' && after.key === before.key).toBe(true);
  });

  it('a fold keeps its key when a version joins its run at the top (a restore, an idle checkpoint)', () => {
    const old = [v('checkpoint', '2026-10-22T10:00:00'), v('checkpoint', '2026-10-22T09:00:00')];
    const before = groupVersions(old)[0].items[0];
    const joined = groupVersions([v('restore', '2026-10-22T11:00:00'), v('checkpoint', '2026-10-22T10:59:00'), ...old]);
    expect(joined[0].items).toHaveLength(1);
    const after = joined[0].items[0];
    expect(after.kind === 'fold' && before.kind === 'fold' && after.key === before.key).toBe(true);
    expect(foldOf(joined, old[0].id)).toBe(before.kind === 'fold' ? before.key : null);
  });

  it('foldOf and visibleVersions follow the open folds', () => {
    const list = [v('checkpoint', '2026-10-22T10:00:00'), v('snapshot', '2026-10-22T09:00:00'), v('checkpoint', '2026-10-22T08:00:00')];
    const days = groupVersions(list);
    const fold = foldOf(days, list[2].id)!;
    expect(fold).toBeTruthy();
    expect(foldOf(days, list[1].id)).toBeNull();
    expect(visibleVersions(days, new Set()).map((x) => x.id)).toEqual([list[1].id]);
    expect(visibleVersions(days, new Set([fold])).map((x) => x.id)).toEqual([list[1].id, list[2].id]);
  });

  it('empty list → no days', () => {
    expect(groupVersions([])).toEqual([]);
  });
});

describe('labels', () => {
  it('localDay reads the viewer zone; a bad date falls back to its text', () => {
    expect(localDay('2026-10-22T23:59:00')).toBe('2026-10-22');
    expect(localDay('nonsense-date')).toBe('nonsense-d');
  });

  it('signed deltas use a real minus and the locale grouping', () => {
    const fmt = (x: number) => new Intl.NumberFormat('id-ID').format(x);
    expect(signed({ words: 1840, chars: 0 }, 'words', fmt)).toBe('+1.840');
    expect(signed({ words: -38, chars: 0 }, 'words', fmt)).toBe('−38');
    expect(signed({ words: 5, chars: 0 }, 'chars', fmt)).toBe('±0');
  });

  it('splitReplace reads "find → replacement"', () => {
    expect(splitReplace('ferry → boat')).toEqual({ find: 'ferry', repl: 'boat' });
    expect(splitReplace('no arrow')).toBeNull();
    expect(splitReplace(null)).toBeNull();
  });

  it('sides rebuild the old and new texts', () => {
    const ops = [
      { kind: 'equal', text: 'The ' },
      { kind: 'delete', text: 'ferry' },
      { kind: 'insert', text: 'boat' },
      { kind: 'equal', text: ' was late.' },
    ] as const;
    const { old, now } = sides([...ops]);
    expect(old.map((o) => o.text).join('')).toBe('The ferry was late.');
    expect(now.map((o) => o.text).join('')).toBe('The boat was late.');
  });

  it('listMove clamps arrows and jumps Home/End', () => {
    expect(listMove('ArrowDown', 2, 3)).toBe(2);
    expect(listMove('ArrowUp', 0, 3)).toBe(0);
    expect(listMove('End', 0, 3)).toBe(2);
    expect(listMove('Home', 2, 3)).toBe(0);
    expect(listMove('a', 0, 3)).toBeNull();
    expect(listMove('ArrowDown', 0, 0)).toBeNull();
  });

  it('cleanDiffOps coalesces split insertions across coincidental equal bridges', () => {
    const midWord = cleanDiffOps([
      { kind: 'equal', text: 'on ' },
      { kind: 'insert', text: 't' },
      { kind: 'equal', text: 'he' },
      { kind: 'insert', text: ' back of he' },
      { kind: 'equal', text: 'r ticket.' },
    ]);
    expect(midWord).toEqual([
      { kind: 'equal', text: 'on ' },
      { kind: 'insert', text: 'the back of ' },
      { kind: 'equal', text: 'her ticket.' },
    ]);

    const loneToken = cleanDiffOps([
      { kind: 'equal', text: 'behind her.\n\n' },
      { kind: 'insert', text: 'She didn’t turn. “Hello, ' },
      { kind: 'equal', text: 'Kai' },
      { kind: 'insert', text: '.”\n\nKai' },
      { kind: 'equal', text: ' Asano came.' },
    ]);
    expect(loneToken).toEqual([
      { kind: 'equal', text: 'behind her.\n\n' },
      { kind: 'insert', text: 'She didn’t turn. “Hello, Kai.”\n\n' },
      { kind: 'equal', text: 'Kai Asano came.' },
    ]);
  });

  it('paragraphRows gives whole inserted paragraphs their own aligned row', () => {
    const rows = paragraphRows([
      { kind: 'equal', text: 'First.\n\n' },
      { kind: 'insert', text: 'Inserted paragraph.\n\n' },
      { kind: 'equal', text: 'Second.' },
    ]);
    expect(rows).toEqual([
      [{ kind: 'equal', text: 'First.' }],
      [{ kind: 'insert', text: 'Inserted paragraph.' }],
      [{ kind: 'equal', text: 'Second.' }],
    ]);

    const appended = paragraphRows([
      { kind: 'equal', text: 'Last line.' },
      { kind: 'insert', text: '\n\nAdded on laptop.' },
      { kind: 'equal', text: '\n' },
    ]);
    expect(appended).toEqual([
      [{ kind: 'equal', text: 'Last line.' }],
      [{ kind: 'insert', text: 'Added on laptop.' }, { kind: 'equal', text: '\n' }],
    ]);

    const mixed = paragraphRows([
      { kind: 'delete', text: 'Edited ' },
      { kind: 'insert', text: 'Para one.\n\nPara two ' },
      { kind: 'equal', text: 'after' },
      { kind: 'delete', text: ' compare.' },
    ]);
    expect(mixed).toHaveLength(1);
    expect(mixed[0].filter((op) => op.kind !== 'insert').map((op) => op.text).join('')).toBe('Edited after compare.');
  });

  it('paragraphRows does not invent paragraph breaks on the opposite side and preserves whitespace-only edits, CRLF, and cross-op breaks', () => {
    const oldText = (rows: ReturnType<typeof paragraphRows>) =>
      rows.map((r) => r.filter((op) => op.kind !== 'insert').map((op) => op.text).join(''));
    const newText = (rows: ReturnType<typeof paragraphRows>) =>
      rows.map((r) => r.filter((op) => op.kind !== 'delete').map((op) => op.text).join(''));

    const splitSingle = paragraphRows([
      { kind: 'equal', text: 'A' },
      { kind: 'insert', text: '\n\nB' },
      { kind: 'equal', text: 'C' },
    ]);
    expect(splitSingle).toEqual([[{ kind: 'equal', text: 'A' }, { kind: 'insert', text: '\n\nB' }, { kind: 'equal', text: 'C' }]]);
    expect(oldText(splitSingle)).toEqual(['AC']);
    expect(newText(splitSingle)).toEqual(['A\n\nBC']);

    const trailingWsDel = paragraphRows([
      { kind: 'equal', text: 'First.\n\n' },
      { kind: 'delete', text: '   ' },
    ]);
    expect(trailingWsDel).toEqual([[{ kind: 'equal', text: 'First.' }], [{ kind: 'delete', text: '   ' }]]);
    expect(oldText(trailingWsDel)).toEqual(['First.', '   ']);
    expect(newText(trailingWsDel)).toEqual(['First.', '']);

    const trailingBlankDel = paragraphRows([
      { kind: 'equal', text: 'First.' },
      { kind: 'delete', text: '\n\n' },
    ]);
    expect(trailingBlankDel).toEqual([[{ kind: 'equal', text: 'First.' }, { kind: 'delete', text: '\n\n' }]]);
    expect(oldText(trailingBlankDel)).toEqual(['First.\n\n']);
    expect(newText(trailingBlankDel)).toEqual(['First.']);

    const crlf = paragraphRows([
      { kind: 'equal', text: 'First.\r\n\r\n' },
      { kind: 'insert', text: 'Middle.\r\n\r\n' },
      { kind: 'equal', text: 'Third.' },
    ]);
    expect(crlf).toEqual([
      [{ kind: 'equal', text: 'First.' }],
      [{ kind: 'insert', text: 'Middle.' }],
      [{ kind: 'equal', text: 'Third.' }],
    ]);
    expect(oldText(crlf).filter(Boolean).join('\r\n\r\n')).toBe('First.\r\n\r\nThird.');
    expect(newText(crlf).filter(Boolean).join('\r\n\r\n')).toBe('First.\r\n\r\nMiddle.\r\n\r\nThird.');

    const crossOpInsert = paragraphRows([
      { kind: 'equal', text: 'First.\n' },
      { kind: 'insert', text: '\nInserted.\n' },
      { kind: 'equal', text: '\nSecond.' },
    ]);
    expect(crossOpInsert).toEqual([
      [{ kind: 'equal', text: 'First.' }],
      [{ kind: 'insert', text: 'Inserted.' }],
      [{ kind: 'equal', text: 'Second.' }],
    ]);
    expect(oldText(crossOpInsert).filter(Boolean).join('\n\n')).toBe('First.\n\nSecond.');
    expect(newText(crossOpInsert).filter(Boolean).join('\n\n')).toBe('First.\n\nInserted.\n\nSecond.');

    const crossOpCrlfReplace = paragraphRows([
      { kind: 'equal', text: 'Para 1.\r\n' },
      { kind: 'delete', text: 'old\r\n' },
      { kind: 'insert', text: 'new\r\n' },
      { kind: 'equal', text: '\r\nPara 2.' },
    ]);
    expect(crossOpCrlfReplace).toEqual([
      [
        { kind: 'equal', text: 'Para 1.\r\n' },
        { kind: 'delete', text: 'old' },
        { kind: 'insert', text: 'new' },
      ],
      [{ kind: 'equal', text: 'Para 2.' }],
    ]);
    expect(oldText(crossOpCrlfReplace).join('\r\n\r\n')).toBe('Para 1.\r\nold\r\n\r\nPara 2.');
    expect(newText(crossOpCrlfReplace).join('\r\n\r\n')).toBe('Para 1.\r\nnew\r\n\r\nPara 2.');
  });

  it('cleanDiffOps stays lossless and runs in linear time on a large diff', () => {
    const raw: { kind: 'equal' | 'insert' | 'delete'; text: string }[] = [];
    for (let i = 0; i < 12_000; i++) {
      raw.push({ kind: 'insert', text: `w${i} ` });
      raw.push({ kind: 'equal', text: ' ' });
    }
    const rawOld = raw.filter((o) => o.kind !== 'insert').map((o) => o.text).join('');
    const rawNew = raw.filter((o) => o.kind !== 'delete').map((o) => o.text).join('');

    const t0 = performance.now();
    const cleaned = cleanDiffOps(raw);
    const ms = performance.now() - t0;

    const cleanOld = cleaned.filter((o) => o.kind !== 'insert').map((o) => o.text).join('');
    const cleanNew = cleaned.filter((o) => o.kind !== 'delete').map((o) => o.text).join('');
    expect(cleanOld).toBe(rawOld);
    expect(cleanNew).toBe(rawNew);
    expect(ms).toBeLessThan(200);
  });
});
