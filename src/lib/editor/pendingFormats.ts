import { StateEffect, StateField } from '@codemirror/state';
import type { InlineKind } from './format';

interface Rejoin {
  from: number;
  to: number;
  kinds: readonly InlineKind[];
  side: 'open' | 'close';
}

export interface Pending {
  pos: number;
  fresh: readonly InlineKind[];
  rejoin: Rejoin | null;
}

export const setPending = StateEffect.define<Pending | null>();

export function pendingKinds(p: Pending | null): InlineKind[] {
  if (!p) return [];
  return [...p.fresh, ...(p.rejoin?.kinds ?? [])];
}

export function toggled(p: Pending, kind: InlineKind): Pending | null {
  let { fresh, rejoin } = p;
  if (rejoin?.kinds.includes(kind)) rejoin = null;
  else if (fresh.includes(kind)) fresh = fresh.filter((k) => k !== kind);
  else fresh = [...fresh, kind];
  return fresh.length || rejoin ? { pos: p.pos, fresh, rejoin } : null;
}

const SPACES = /^[ \t]+$/;

export const pendingField = StateField.define<Pending | null>({
  create: () => null,
  update(value, tr) {
    let set: Pending | null | undefined;
    for (const e of tr.effects) if (e.is(setPending)) set = e.value;
    if (set !== undefined) return set;
    if (!value) return null;
    const sel = tr.newSelection;
    let pos = value.pos;
    let shift = 0;
    if (tr.docChanged) {
      let ok = true;
      let count = 0;
      tr.changes.iterChanges((fromA, toA, _fromB, _toB, inserted) => {
        count++;
        const text = inserted.toString();
        if (fromA !== value.pos || toA !== fromA || !SPACES.test(text)) ok = false;
        else shift = text.length;
      });
      if (!ok || count !== 1) return null;
      pos += shift;
    }
    if (sel.ranges.length !== 1 || !sel.main.empty || sel.main.head !== pos) return null;
    if (!shift) return value;
    const rejoin = value.rejoin?.side === 'open' ? { ...value.rejoin, from: value.rejoin.from + shift, to: value.rejoin.to + shift } : value.rejoin;
    return { pos, fresh: value.fresh, rejoin };
  },
});
