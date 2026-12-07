import { cellOf, type GridModel } from './grid';

export interface Focus {
  column: string;
  row: string;
  id: string | null;
}

export type NavKey = 'left' | 'right' | 'up' | 'down' | 'home' | 'end' | 'first' | 'last';

function slots(model: GridModel, column: string, row: string): (string | null)[] {
  return [...cellOf(model, column, row), null];
}

export function resolveFocus(model: GridModel, focus: Focus | null): Focus | null {
  const first =
    model.columns[0] && model.rows[0]
      ? { column: model.columns[0].key, row: model.rows[0].id, id: cellOf(model, model.columns[0].key, model.rows[0].id)[0] ?? null }
      : null;
  if (!focus) return first;
  const hasRow = model.rows.some((r) => r.id === focus.row);
  const hasCol = model.columns.some((c) => c.key === focus.column);
  if (focus.id === null) return hasRow && hasCol ? focus : first;
  const col = model.columnOf.get(focus.id);
  if (col) {
    if (cellOf(model, col, focus.row).includes(focus.id)) return { column: col, row: focus.row, id: focus.id };
    const row = model.rows.find((r) => cellOf(model, col, r.id).includes(focus.id!));
    if (row) return { column: col, row: row.id, id: focus.id };
  }
  return hasRow && hasCol ? { column: focus.column, row: focus.row, id: null } : first;
}

const lastCard = (s: (string | null)[]) => Math.max(0, s.length - 2);

function stopAt(model: GridModel, ci: number, ri: number, pick: (s: (string | null)[]) => number): Focus {
  const column = model.columns[ci].key;
  const row = model.rows[ri].id;
  const s = slots(model, column, row);
  return { column, row, id: s[pick(s)] };
}

function navHorizontal(model: GridModel, c: number, r: number, dir: -1 | 1, focus: Focus, here: (string | null)[], i: number): Focus | null {
  const ci = c + dir;
  if (ci < 0 || ci >= model.columns.length) return null;
  const fromAdd = focus.id === null && here.length > 1;
  return stopAt(model, ci, r, (s) => (fromAdd || s.length === 1 ? s.length - 1 : Math.min(i, s.length - 2)));
}

function navVertical(model: GridModel, c: number, r: number, dir: -1 | 1, focus: Focus, here: (string | null)[], i: number): Focus | null {
  const nextIdx = i + dir;
  if (nextIdx >= 0 && nextIdx < here.length) return { ...focus, id: here[nextIdx] };
  const nextRow = r + dir;
  if (nextRow < 0 || nextRow >= model.rows.length) return null;
  return stopAt(model, c, nextRow, dir === -1 ? lastCard : () => 0);
}

export function gridNav(model: GridModel, focus: Focus, key: NavKey): Focus | null {
  const c = model.columns.findIndex((x) => x.key === focus.column);
  const r = model.rows.findIndex((x) => x.id === focus.row);
  if (c < 0 || r < 0) return null;
  const here = slots(model, focus.column, focus.row);
  const i = Math.max(0, here.indexOf(focus.id));
  switch (key) {
    case 'left':
    case 'right':
      return navHorizontal(model, c, r, key === 'left' ? -1 : 1, focus, here, i);
    case 'up':
    case 'down':
      return navVertical(model, c, r, key === 'up' ? -1 : 1, focus, here, i);
    case 'home':
      return stopAt(model, 0, r, () => 0);
    case 'end':
      return stopAt(model, model.columns.length - 1, r, () => 0);
    case 'first':
      return stopAt(model, 0, 0, () => 0);
    case 'last':
      return stopAt(model, model.columns.length - 1, model.rows.length - 1, lastCard);
  }
}

export const sameFocus = (a: Focus | null, b: Focus | null) => !!a && !!b && a.column === b.column && a.row === b.row && a.id === b.id;
