export interface Chunk {
  key: number;
  start: number;
  end: number;
}

export interface ChunkState {
  of: Map<string, number>;
  next: number;
}

export function chunkRows(ids: readonly string[], prev: ChunkState | null, size: number): { chunks: Chunk[]; state: ChunkState } {
  const old = prev?.of ?? new Map<string, number>();
  let next = prev?.next ?? 0;
  const live = new Set(ids);
  const firstOf = new Map<number, string>();
  for (const [id, key] of old) if (live.has(id) && !firstOf.has(key)) firstOf.set(key, id);

  const chunks: Chunk[] = [];
  const of = new Map<string, number>();
  const used = new Set<number>();
  let curOld = false;
  ids.forEach((id, i) => {
    const key = old.get(id);
    const cur = chunks.at(-1);
    if (key !== undefined && !used.has(key) && firstOf.get(key) === id) {
      chunks.push({ key, start: i, end: i + 1 });
      used.add(key);
      curOld = true;
    } else if (cur && (key === cur.key || cur.end - cur.start < (curOld ? 2 * size : size))) {
      cur.end = i + 1;
    } else {
      chunks.push({ key: next, start: i, end: i + 1 });
      used.add(next++);
      curOld = false;
    }
    of.set(id, chunks.at(-1)!.key);
  });
  return { chunks, state: { of, next } };
}
