import { binder } from '../../stores/binder.svelte';
import { isMobileOs } from '../../platform';
import { mobile } from '../../mobile/hooks.svelte';
import { trackInlineSave } from '../../stores/sketchFlush';
import type { Row } from '../../stores/tree';

export function commitBinderRename(id: string, value: string): Promise<boolean> {
  return trackInlineSave(binder.rename(id, value), `rename:${id}`);
}

export function attachRenameCommit(input: HTMLInputElement, id: string) {
  const onCommit = (e: Event) => {
    e.preventDefault();
    const cb = (e as CustomEvent<{ done?: (ok: Promise<boolean> | boolean) => void }>).detail?.done;
    const p = binder.renamingId === id ? commitBinderRename(id, input.value) : Promise.resolve(true);
    cb?.(p);
  };
  input.addEventListener('kalem-commit', onCommit);
  return {
    destroy() {
      input.removeEventListener('kalem-commit', onCommit);
    },
  };
}

export function canMultiSelect(): boolean {
  return !mobile.active && !isMobileOs();
}

export function handleBinderMultiClick(
  e: MouseEvent,
  id: string,
  rows: readonly Row[],
): boolean {
  if (!canMultiSelect()) return false;
  if (!e.shiftKey && !e.ctrlKey && !e.metaKey) return false;
  e.preventDefault();
  window.getSelection()?.removeAllRanges();
  const visible = rows.map((r) => r.node.id);
  const valid = new Set(visible);
  if (e.shiftKey) {
    binder.rangeMulti('binder', visible, id, e.ctrlKey || e.metaKey, valid);
  } else {
    binder.toggleMulti('binder', id, valid);
  }
  return true;
}

function isShiftVerticalArrow(e: KeyboardEvent): -1 | 1 | 0 {
  if (!e.shiftKey || e.altKey || e.ctrlKey || e.metaKey) return 0;
  if (e.key === 'ArrowDown') return 1;
  if (e.key === 'ArrowUp') return -1;
  return 0;
}

function isPlainSpace(e: KeyboardEvent): boolean {
  return e.key === ' ' && !e.altKey && !e.ctrlKey && !e.metaKey;
}

export function handleBinderMultiKey(
  e: KeyboardEvent,
  id: string,
  rows: readonly Row[],
  focusRow: (target: string | null) => Promise<void>,
): boolean {
  if (!canMultiSelect()) return false;
  const visible = rows.map((r) => r.node.id);
  const valid = new Set(visible);
  const dir = isShiftVerticalArrow(e);
  if (dir !== 0) {
    const idx = visible.indexOf(id);
    const nextId = visible[Math.max(0, Math.min(visible.length - 1, idx + dir))];
    if (!nextId) return true;
    e.preventDefault();
    binder.rangeMulti('binder', visible, nextId, false, valid, id);
    void focusRow(nextId);
    return true;
  }
  if (isPlainSpace(e)) {
    e.preventDefault();
    binder.toggleMulti('binder', id, valid, binder.selectedId ?? id);
    return true;
  }
  if (!binder.isMulti || binder.multiSurface !== 'binder') return false;
  if (e.key === 'Delete') {
    e.preventDefault();
    const target = e.currentTarget as HTMLElement | null;
    const selected = visible.filter((x) => binder.multiIds.has(x));
    void import('../../app/batchTrash').then((m) => m.confirmBatchTrash(selected, target));
    return true;
  }
  if (e.key === 'F2' || (e.altKey && (e.key === 'ArrowUp' || e.key === 'ArrowDown'))) {
    e.preventDefault();
    return true;
  }
  return false;
}

export function handleOutlinerMultiClick(
  e: MouseEvent,
  rowId: string,
  prevRow: string | null,
  sceneIds: readonly string[],
): boolean {
  if (!canMultiSelect()) return false;
  if (!e.shiftKey && !e.ctrlKey && !e.metaKey) return false;
  const el = e.target as Element | null;
  if (el?.closest('input, textarea, select, button')) return false;
  e.preventDefault();
  window.getSelection()?.removeAllRanges();
  const valid = new Set(sceneIds);
  if (e.shiftKey) {
    binder.rangeMulti('outliner', sceneIds, rowId, e.ctrlKey || e.metaKey, valid, prevRow);
  } else {
    binder.toggleMulti('outliner', rowId, valid, prevRow);
  }
  return true;
}

export function handleOutlinerMultiKey(
  e: KeyboardEvent,
  rowId: string,
  col: string,
  sceneIds: readonly string[],
  focusCell: (row: string, col: string) => Promise<void>,
): boolean {
  if (!canMultiSelect()) return false;
  const valid = new Set(sceneIds);
  const dir = isShiftVerticalArrow(e);
  if (dir !== 0) {
    const r = sceneIds.indexOf(rowId);
    const nextId = sceneIds[Math.max(0, Math.min(sceneIds.length - 1, r + dir))];
    if (!nextId) return true;
    e.preventDefault();
    binder.rangeMulti('outliner', sceneIds, nextId, false, valid, rowId);
    void focusCell(nextId, col);
    return true;
  }
  if (isPlainSpace(e)) {
    e.preventDefault();
    binder.toggleMulti('outliner', rowId, valid, rowId);
    return true;
  }
  if (!binder.isMulti || binder.multiSurface !== 'outliner') return false;
  if (e.key === 'Escape') {
    e.preventDefault();
    binder.clearMulti();
    return true;
  }
  if (e.key === 'Delete') {
    e.preventDefault();
    const target = e.currentTarget as HTMLElement | null;
    const selected = sceneIds.filter((x) => binder.multiIds.has(x));
    void import('../../app/batchTrash').then((m) => m.confirmBatchTrash(selected, target, (sole) => void focusCell(sole, col)));
    return true;
  }
  return false;
}
