import { t } from '../../../i18n';
import type { BinderNode, CountUnit, Counts, PlotStructure, PlotlineDef, TagDef } from '../../../ipc';
import { beatName, beatOf, fieldValueLabel } from '../../../plot/beats';
import type { Dye } from '../../../plot/dyes';
import { NO_PLOTLINE, rowsOf, type Column, type GridModel } from '../../../plot/grid';
import { displayValue, listValue } from '../../../stores/fields';
import { formatCount } from '../../../stores/stats.svelte';
import { findTag, sameTag, tagName } from '../../../stores/tags';
import type { MenuItem } from '../../binder/RowMenu.svelte';
import { sceneWhen } from '../grid/labels';

export function scenesForPhoneColumn(
  model: GridModel | null,
  col: Column,
  filterLine: string | null,
  known: ReadonlySet<string>,
): BinderNode[] {
  if (!model) return [];
  const list = col.scenes.map((id) => model.nodes.get(id)).filter((n): n is BinderNode => !!n);
  if (filterLine === null) return list;
  return list.filter((n) => rowsOf(n, known).includes(filterLine));
}

export function chapterWordCount(
  model: GridModel | null,
  col: Column,
  pickCount: (counts: Counts | null | undefined) => number,
): number {
  if (!model) return 0;
  let total = 0;
  for (const id of col.scenes) {
    const n = model.nodes.get(id);
    if (n) total += pickCount(n.counts);
  }
  return total;
}

export function plotlineDisplayName(id: string, plotlines: readonly PlotlineDef[]): string {
  if (id === NO_PLOTLINE) return t('plot.noPlotline');
  return plotlines.find((p) => p.id === id)?.name?.trim() || id;
}

export function sanitizePhoneSceneTitle(raw: string): string {
  return raw.replace(/[\r\n]+/g, ' ').trim().slice(0, 200);
}

export function sanitizePhoneRename(raw: string): string {
  return raw.replace(/\s+/g, ' ').trim();
}

export function resolveCreateSceneRow(filterLine: string | null, plotlines: readonly PlotlineDef[]): string {
  return filterLine !== null ? filterLine : (plotlines[0]?.id ?? NO_PLOTLINE);
}

export function onBackEvent(handler: () => void) {
  return (el: HTMLElement) => {
    el.addEventListener('kalem-back', handler);
    return () => el.removeEventListener('kalem-back', handler);
  };
}

export interface PhoneCardView {
  rows: string[];
  primary: string;
  dye: Dye;
  statusColor: string;
  statusUnset: boolean;
  statusText: string;
  stub: boolean;
  countText: string;
  beatId: string | null;
  beatLabel: string | null;
  synopsis: string;
  whenText: string;
  pov: string;
  plotlineLabel: string;
}

export function buildPhoneCardView(
  node: BinderNode,
  opts: {
    known: ReadonlySet<string>;
    plotlines: readonly PlotlineDef[];
    dyes: ReadonlyMap<string, Dye>;
    statuses: readonly TagDef[];
    structure: PlotStructure | null;
    unit: CountUnit;
    pickCount: (counts: Counts | null | undefined) => number;
  },
): PhoneCardView {
  const rows = rowsOf(node, opts.known);
  const primary = rows[0];
  const dye = opts.dyes.get(primary) ?? 'nezumi';
  const status = findTag(opts.statuses, node.status);
  const statusText = status ? tagName(status, 'status') : t('status.none');
  const count = opts.pickCount(node.counts);
  const stub = sameTag(node.status, 'idea') && count === 0;
  const countText = stub ? t('plot.stub') : formatCount(count, opts.unit);
  const beatId = beatOf(node);
  const beatDef = beatId && opts.structure ? opts.structure.beats.find((b) => b.id === beatId) : null;
  const beatLabel = beatDef && opts.structure ? beatName(beatDef, opts.structure.template) : null;
  const synopsis = node.synopsis?.trim() ?? '';
  const when = sceneWhen(displayValue(node.meta.story_date), displayValue(node.meta.story_sort));
  const pov = displayValue(node.meta.pov).trim();
  const baseName = plotlineDisplayName(primary, opts.plotlines);
  const plotlineLabel = rows.length > 1 ? `${baseName} +${rows.length - 1}` : baseName;
  return {
    rows,
    primary,
    dye,
    statusColor: status?.color ?? 'none',
    statusUnset: !status,
    statusText,
    stub,
    countText,
    beatId,
    beatLabel,
    synopsis,
    whenText: when.text,
    pov,
    plotlineLabel,
  };
}

export function buildPhoneCardMenu(
  node: BinderNode,
  opts: {
    known: ReadonlySet<string>;
    plotlines: readonly PlotlineDef[];
    structure: PlotStructure | null;
    order: GridModel['order'] | undefined;
    onOpen: (id: string) => void;
    onInspect: (id: string) => void;
    onRename: (id: string, title: string) => void;
    onTogglePlotline: (id: string, line: string) => void;
    onPlaceBeat: (beatId: string, sceneId: string, structure: PlotStructure) => void;
    onClearBeat: (sceneId: string, structure: PlotStructure) => void;
    onMoveOrder: (id: string, row: string, dir: 'earlier' | 'later') => void;
    onTrash: (id: string) => void;
  },
): MenuItem[] {
  const id = node.id;
  const row = rowsOf(node, opts.known)[0];
  const has = new Set(listValue(node.meta.plotlines).map((x) => x.trim()));
  const items: MenuItem[] = [
    { id: 'open', label: t('plot.menu.open'), run: () => opts.onOpen(id) },
    { id: 'inspect', label: t('plot.phone.inspect'), run: () => opts.onInspect(id) },
    { id: 'rename', label: t('plot.menu.rename'), run: () => opts.onRename(id, node.title) },
  ];
  if (opts.plotlines.length) {
    items.push({
      kind: 'group',
      id: 'plotlines',
      label: t('plot.menu.plotlines'),
      multi: true,
      choices: opts.plotlines.map((p) => ({
        id: p.id,
        label: p.name?.trim() || p.id,
        checked: has.has(p.id),
        run: () => opts.onTogglePlotline(id, p.id),
      })),
    });
  }
  if (opts.structure) {
    const structure = opts.structure;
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
          run: () => opts.onPlaceBeat(b.id, id, structure),
        })),
        {
          id: 'none',
          label: t('editor.beatNone'),
          checked: !beat,
          run: () => opts.onClearBeat(id, structure),
        },
      ],
    });
  }
  if (opts.order === 'manuscript') {
    items.push(
      { id: 'earlier', label: t('plot.menu.earlier'), separator: true, run: () => opts.onMoveOrder(id, row, 'earlier') },
      { id: 'later', label: t('plot.menu.later'), run: () => opts.onMoveOrder(id, row, 'later') },
    );
  }
  items.push({ id: 'trash', label: t('plot.menu.trash'), danger: true, separator: true, run: () => opts.onTrash(id) });
  return items;
}
