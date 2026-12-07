import { t } from '../../../i18n';
import type { BinderNode, PlotStructure, PlotlineDef } from '../../../ipc';
import { beatName, beatOf, fieldValueLabel } from '../../../plot/beats';
import type { Column, GridModel, MoveKey } from '../../../plot/grid';
import { listValue } from '../../../stores/fields';
import type { MenuItem } from '../../binder/RowMenu.svelte';

interface CardMenuActions {
  onOpen: (id: string, row: string) => void;
  onTogglePlotline: (id: string, line: string) => void;
  onSetBeat: (id: string, beat: string | null) => void;
  onMoveByKey: (id: string, row: string, key: MoveKey) => void;
  onTrash: (id: string) => void;
}

export function buildCardMenu(
  node: BinderNode,
  row: string,
  plotlines: readonly PlotlineDef[],
  structure: PlotStructure | null,
  order: GridModel['order'],
  actions: CardMenuActions,
): MenuItem[] {
  const id = node.id;
  const has = new Set(listValue(node.meta.plotlines).map((x) => x.trim()));
  const items: MenuItem[] = [{ id: 'open', label: t('plot.menu.open'), run: () => actions.onOpen(id, row) }];
  if (plotlines.length) {
    items.push({
      kind: 'group',
      id: 'plotlines',
      label: t('plot.menu.plotlines'),
      multi: true,
      choices: plotlines.map((p) => ({
        id: p.id,
        label: p.name?.trim() || p.id,
        checked: has.has(p.id),
        run: () => actions.onTogglePlotline(id, p.id),
      })),
    });
  }
  if (structure) {
    const beat = beatOf(node);
    items.push({
      kind: 'group',
      id: 'beat',
      label: t('plot.menu.beat'),
      value: beat ? fieldValueLabel(structure, 'beat', beat) : undefined,
      choices: [
        ...structure.beats.map((b) => ({
          id: b.id,
          label: beatName(b, structure.template),
          checked: beat === b.id,
          run: () => actions.onSetBeat(id, b.id),
        })),
        { id: 'none', label: t('editor.beatNone'), checked: !beat, run: () => actions.onSetBeat(id, null) },
      ],
    });
  }
  if (order === 'manuscript') {
    items.push(
      {
        id: 'earlier',
        label: t('plot.menu.earlier'),
        keys: 'Alt+PgUp',
        ariaKeys: 'Alt+PageUp',
        separator: true,
        run: () => actions.onMoveByKey(id, row, 'earlier'),
      },
      {
        id: 'later',
        label: t('plot.menu.later'),
        keys: 'Alt+PgDn',
        ariaKeys: 'Alt+PageDown',
        run: () => actions.onMoveByKey(id, row, 'later'),
      },
    );
  }
  items.push({ id: 'trash', label: t('plot.menu.trash'), danger: true, separator: true, run: () => actions.onTrash(id) });
  return items;
}

export function buildRowMenu(
  id: string,
  plotlines: readonly PlotlineDef[],
  actions: {
    onRename: (id: string) => void;
    onMove: (id: string, dir: -1 | 1) => void;
    onRemove: (id: string) => void;
  },
): MenuItem[] {
  const i = plotlines.findIndex((p) => p.id === id);
  return [
    { id: 'rename', label: t('plot.menu.rename'), keys: 'F2', ariaKeys: 'F2', run: () => actions.onRename(id) },
    { id: 'up', label: t('plot.menu.moveUp'), keys: 'Alt+↑', ariaKeys: 'Alt+ArrowUp', disabled: i <= 0, run: () => actions.onMove(id, -1) },
    {
      id: 'down',
      label: t('plot.menu.moveDown'),
      keys: 'Alt+↓',
      ariaKeys: 'Alt+ArrowDown',
      disabled: i < 0 || i >= plotlines.length - 1,
      run: () => actions.onMove(id, 1),
    },
    { id: 'remove', label: t('plot.menu.remove'), danger: true, separator: true, run: () => actions.onRemove(id) },
  ];
}

export function buildColumnMenu(
  col: Column,
  index: number,
  columns: readonly Column[],
  actions: {
    onRename: (key: string) => void;
    onMove: (col: Column, dir: -1 | 1) => void;
    onRemove: (id: string) => void;
    onOpenBoard: (folder: string) => void;
  },
): MenuItem[] {
  if (col.kind === 'placeholder') {
    const left = columns[index - 1];
    const right = columns[index + 1];
    const id = col.placeholder!.id;
    return [
      { id: 'rename', label: t('plot.menu.rename'), keys: 'F2', ariaKeys: 'F2', run: () => actions.onRename(col.key) },
      { id: 'left', label: t('plot.menu.moveLeft'), disabled: !left || left.kind === 'loose', run: () => actions.onMove(col, -1) },
      { id: 'right', label: t('plot.menu.moveRight'), disabled: !right, run: () => actions.onMove(col, 1) },
      { id: 'remove', label: t('plot.menu.removeColumn'), danger: true, separator: true, run: () => actions.onRemove(id) },
    ];
  }
  return [
    { id: 'rename', label: t('plot.menu.rename'), keys: 'F2', ariaKeys: 'F2', run: () => actions.onRename(col.key) },
    { id: 'board', label: t('plot.menu.openBoard'), run: () => actions.onOpenBoard(col.folder!) },
  ];
}
