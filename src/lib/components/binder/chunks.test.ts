import { describe, expect, it } from 'vitest';
import { chunkRows, type ChunkState } from './chunks';

const ids = (n: number, p = 'r') => Array.from({ length: n }, (_, i) => `${p}${i}`);
const sizes = (r: ReturnType<typeof chunkRows>) => r.chunks.map((c) => c.end - c.start);
const groups = (r: ReturnType<typeof chunkRows>) => r.state.of;

describe('chunkRows', () => {
  it('cuts a fresh list into groups of `size`', () => {
    const r = chunkRows(ids(150), null, 64);
    expect(sizes(r)).toEqual([64, 64, 22]);
    expect(r.chunks.map((c) => c.key)).toEqual([0, 1, 2]);
    expect(chunkRows([], null, 64).chunks).toEqual([]);
  });

  it('keeps every row in its group when a row is added or removed above it (rename regression)', () => {
    const a = chunkRows(ids(200), null, 64);
    for (const at of [0, 10, 63, 64, 100]) {
      const added = [...ids(200)];
      added.splice(at, 0, 'new');
      const b = chunkRows(added, a.state, 64);
      for (const id of ids(200)) expect(groups(b).get(id), `${id} after an insert at ${at}`).toBe(groups(a).get(id));
      const removed = ids(200).filter((_, i) => i !== at);
      const c = chunkRows(removed, a.state, 64);
      for (const id of removed) expect(groups(c).get(id), `${id} after a removal at ${at}`).toBe(groups(a).get(id));
    }
  });

  it('groups stay contiguous and cover every row in order', () => {
    let state: ChunkState | null = null;
    let list = ids(300);
    for (let round = 0; round < 20; round++) {
      const r = chunkRows(list, state, 64);
      let at = 0;
      for (const c of r.chunks) {
        expect(c.start).toBe(at);
        expect(c.end).toBeGreaterThan(c.start);
        at = c.end;
      }
      expect(at).toBe(list.length);
      expect(new Set(r.chunks.map((c) => c.key)).size).toBe(r.chunks.length);
      state = r.state;
      list = [...list];
      list.splice((round * 37) % list.length, 0, ...ids(7, `n${round}-`));
      list.splice((round * 53) % list.length, 3);
      const [moved] = list.splice((round * 71) % list.length, 1);
      list.splice((round * 13) % list.length, 0, moved);
    }
  });

  it('a folder opening inside a group: new rows fill it to twice the size, then a new group; no old row moves', () => {
    const a = chunkRows(ids(128), null, 64);
    const opened = [...ids(128)];
    opened.splice(11, 0, ...ids(100, 'child'));
    const b = chunkRows(opened, a.state, 64);
    for (const id of ids(128)) expect(groups(b).get(id)).toBe(groups(a).get(id));
    expect(sizes(b)).toEqual([11 + 100 + 53, 64]);
    const c = chunkRows([...ids(128), ...ids(200, 'tail')], a.state, 64);
    expect(sizes(c)).toEqual([64, 128, 64, 64, 8]);
  });

  it('a row dragged into another group joins it and leaves its old group in place', () => {
    const a = chunkRows(ids(192), null, 64);
    const list = ids(192).filter((id) => id !== 'r150');
    list.splice(5, 0, 'r150');
    const b = chunkRows(list, a.state, 64);
    expect(groups(b).get('r150')).toBe(groups(a).get('r0'));
    for (const id of list) if (id !== 'r150') expect(groups(b).get(id)).toBe(groups(a).get(id));
  });
});
