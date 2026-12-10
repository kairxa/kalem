import type { PageSide } from '../ipc/types/PageSide';
import type { SpreadLayout, SpreadRow, SpreadSlot } from './index';

export function visualRowSlots(row: SpreadRow, leadSide: PageSide): SpreadSlot[] {
  if (row.kind !== 'pair' || row.slots.length !== 2) return row.slots;
  return leadSide === 'right' ? [row.slots[1], row.slots[0]] : row.slots;
}

export function trailingOpenSide(layout: SpreadLayout): { inLastRow: boolean; side: PageSide } {
  const last = layout.rows[layout.rows.length - 1];
  if (last && last.kind === 'pair' && last.slots.length === 1) {
    return {
      inLastRow: true,
      side: last.slots[0].side === 'left' ? 'right' : 'left',
    };
  }
  return { inLastRow: false, side: layout.next_chapter.side };
}

export function findPairMergeLead(layout: SpreadLayout, blockIndex: number): number | null {
  for (const row of layout.rows) {
    if (row.kind !== 'pair' || row.slots.length !== 2) continue;
    const [a, b] = row.slots;
    if (a.kind !== 'block' || b.kind !== 'block') continue;
    if (a.block_kind !== 'page' || b.block_kind !== 'page') continue;
    if (a.block_index === blockIndex || b.block_index === blockIndex) {
      return Math.min(a.block_index, b.block_index);
    }
  }
  return null;
}

export type BoardKeyAction =
  | { kind: 'reorder'; delta: -1 | 1 }
  | { kind: 'select'; next: number }
  | { kind: 'add_page' }
  | { kind: 'add_blank'; before: boolean }
  | { kind: 'preview' }
  | { kind: 'sketch' }
  | null;

const ARROW_KEYS = new Set(['ArrowLeft', 'ArrowRight', 'ArrowUp', 'ArrowDown']);

function resolveArrowKey(
  e: KeyboardEvent,
  layout: SpreadLayout,
  curIndex: number | null,
  blockCount: number,
): BoardKeyAction {
  if (curIndex === null) return null;
  if (e.altKey && !e.metaKey && !e.ctrlKey) {
    if (e.key === 'ArrowUp') return { kind: 'reorder', delta: -1 };
    if (e.key === 'ArrowDown') return { kind: 'reorder', delta: 1 };
    return null;
  }
  if (e.metaKey || e.ctrlKey || e.altKey) return null;
  const next = adjacentBlockByArrow(
    layout,
    curIndex,
    e.key as 'ArrowLeft' | 'ArrowRight' | 'ArrowUp' | 'ArrowDown',
    blockCount,
  );
  return next !== null ? { kind: 'select', next } : null;
}

export function resolveBoardKeyAction(
  e: KeyboardEvent,
  layout: SpreadLayout,
  curIndex: number | null,
  curIsBlank: boolean,
  blockCount: number,
): BoardKeyAction {
  if (ARROW_KEYS.has(e.key)) {
    return resolveArrowKey(e, layout, curIndex, blockCount);
  }
  if (e.metaKey || e.ctrlKey || e.altKey) return null;
  const key = e.key.toLowerCase();
  if (key === 'p') return { kind: 'add_page' };
  if (key === 'b') return { kind: 'add_blank', before: e.shiftKey };
  if (key === 'v' || (e.key === 'Enter' && e.shiftKey)) return { kind: 'preview' };
  const canSketch = e.key === 'Enter' && curIndex !== null && !curIsBlank;
  const isNonCardButton =
    e.target instanceof HTMLButtonElement && !e.target.classList.contains('card-select');
  if (canSketch && !isNonCardButton) return { kind: 'sketch' };
  return null;
}

export function adjacentBlockByArrow(
  layout: SpreadLayout,
  currentIndex: number,
  key: 'ArrowLeft' | 'ArrowRight' | 'ArrowUp' | 'ArrowDown',
  blockCount: number,
): number | null {
  if (blockCount <= 0) return null;
  const rtl = layout.lead_side === 'right';
  if (key === 'ArrowLeft' || key === 'ArrowRight') {
    const step = key === 'ArrowLeft' ? (rtl ? 1 : -1) : (rtl ? -1 : 1);
    const next = currentIndex + step;
    return next >= 0 && next < blockCount ? next : null;
  }
  const rowIdx = layout.rows.findIndex((r) =>
    r.slots.some((s) => s.kind === 'block' && s.block_index === currentIndex),
  );
  if (rowIdx < 0) return null;
  const curRow = layout.rows[rowIdx];
  const curSlot = curRow.slots.find((s) => s.kind === 'block' && s.block_index === currentIndex);
  const wantSide = curSlot?.side ?? layout.lead_side;
  const delta = key === 'ArrowUp' ? -1 : 1;
  for (let i = rowIdx + delta; i >= 0 && i < layout.rows.length; i += delta) {
    const blocks = layout.rows[i].slots.filter((s) => s.kind === 'block');
    if (!blocks.length) continue;
    const sameSide = blocks.find((s) => s.side === wantSide);
    return (sameSide ?? blocks[0]).block_index;
  }
  return null;
}
