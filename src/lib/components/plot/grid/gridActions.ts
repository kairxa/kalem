import { tick } from 'svelte';
import { captureRects, playFlip } from '../../../actions/motion';
import { t } from '../../../i18n';
import type { PlotlineDef } from '../../../ipc';
import type { Column, GridModel } from '../../../plot/grid';
import { binder } from '../../../stores/binder.svelte';
import { board } from '../../../stores/board.svelte';
import { editorSession } from '../../../stores/editorSession.svelte';
import { listValue } from '../../../stores/fields';
import { plot } from '../../../stores/plot.svelte';
import { ui } from '../../../stores/ui.svelte';
import { focusEl, isGridKeysFree } from './gridDom';

export async function openPlotScene(model: GridModel, id: string, row: string): Promise<void> {
  plot.focus = { column: model.columnOf.get(id) ?? '', row, id };
  await binder.select(id, { holdInput: true });
  if (binder.selectedId !== id) return;
  ui.view = 'write';
  await tick();
  editorSession.focus();
}

export function toggleScenePlotline(id: string, line: string): void {
  void binder.setMeta(id, (node) => {
    const list = listValue(node.meta.plotlines);
    const next = list.includes(line) ? list.filter((x) => x !== line) : [...list, line];
    return { meta: { plotlines: next.length ? next : null } };
  });
}

export function confirmRemovePlotline(id: string, plotlines: readonly PlotlineDef[], afterRun: () => void): void {
  const def = plotlines.find((p) => p.id === id);
  if (!def) return;
  const name = def.name?.trim() || def.id;
  ui.confirm = {
    title: t('plot.removePlotline.title', { name }),
    items: [],
    more: 0,
    note: t('plot.removePlotline.body'),
    ok: t('plot.removePlotline.ok'),
    run: () => plot.removePlotline(id),
    afterRun,
  };
}

export function openColumnBoard(folder: string): void {
  board.open({ kind: 'folder', id: folder });
  ui.view = 'corkboard';
  board.showSeq++;
}

export async function focusRowHeaderEl(gridEl: HTMLElement | undefined, id: string): Promise<void> {
  await tick();
  gridEl?.querySelector<HTMLElement>(`[data-testid="plot-row-header"][data-plotline="${CSS.escape(id)}"]`)?.focus();
}

export async function focusColumnHeaderEl(gridEl: HTMLElement | undefined, key: string): Promise<void> {
  await tick();
  focusEl(gridEl?.querySelector<HTMLElement>(`[data-testid="plot-column"][data-column="${CSS.escape(key)}"]`) ?? null);
}

export function focusRowDyeLater(gridEl: HTMLElement | undefined, id: string): void {
  void tick().then(() =>
    gridEl?.querySelector<HTMLElement>(`[data-testid="plot-row-header"][data-plotline="${CSS.escape(id)}"] [data-testid="plot-row-dye"]`)?.focus(),
  );
}

export async function movePlotRow(getGridEl: () => HTMLElement | undefined, id: string, dir: -1 | 1): Promise<void> {
  await plot.movePlotline(id, dir);
  await focusRowHeaderEl(getGridEl(), id);
}

export async function movePlotColumn(getGridEl: () => HTMLElement | undefined, col: Column, dir: -1 | 1): Promise<void> {
  const before = captureRects(getGridEl());
  if (await plot.moveColumn(col.placeholder!.id, dir)) {
    await tick();
    playFlip(getGridEl(), before);
  }
  await focusColumnHeaderEl(getGridEl(), col.key);
}

export async function removePlotColumn(
  getModel: () => GridModel,
  getGridEl: () => HTMLElement | undefined,
  id: string,
  onEmpty: () => void,
): Promise<void> {
  const i = getModel().columns.findIndex((c) => c.key === `ph:${id}`);
  await plot.removeColumn(id);
  await tick();
  const cols = getModel().columns;
  const next = cols[Math.min(i, cols.length - 1)];
  if (next) await focusColumnHeaderEl(getGridEl(), next.key);
  else onEmpty();
}

export async function renamePlotColumn(getGridEl: () => HTMLElement | undefined, col: Column, title: string | null): Promise<void> {
  const clean = title?.replace(/\s+/g, ' ').trim();
  if (clean) {
    if (col.kind === 'placeholder') await plot.renameColumn(col.placeholder!.id, clean);
    else if (col.folder) await binder.rename(col.folder, clean);
  }
  await focusColumnHeaderEl(getGridEl(), col.key);
}

export async function addNewPlotRow(getGridEl: () => HTMLElement | undefined, name: string | null): Promise<void> {
  const clean = name?.trim();
  const id = clean ? await plot.addPlotline(clean) : null;
  if (id) await focusRowHeaderEl(getGridEl(), id);
  else document.querySelector<HTMLElement>('[data-testid="plot-add-plotline"]')?.focus();
}

export async function settlePlotMove(
  getGridEl: () => HTMLElement | undefined,
  run: () => Promise<boolean>,
  focusCurrent: () => Promise<void>,
): Promise<void> {
  const before = captureRects(getGridEl());
  const moved = await run();
  await tick();
  if (moved) playFlip(getGridEl(), before);
  if (isGridKeysFree(getGridEl())) await focusCurrent();
}
