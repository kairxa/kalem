import { stripToBase } from '../editor/dialect/furigana';
import type { BinderNode, BinderTree, CodexEntry, JsonValue, PlotConfig } from '../ipc';
import { manuscriptColumns } from '../plot/grid';

export type StepNo = 1 | 2 | 3 | 4 | 5 | 6 | 7;
export const STEPS: readonly StepNo[] = [1, 2, 3, 4, 5, 6, 7];

export interface PlanFolder {
  node: BinderNode;
  depth: number;
}

export function planFolders(tree: BinderTree | null): PlanFolder[] {
  const out: PlanFolder[] = [];
  const walk = (nodes: readonly BinderNode[], depth: number) => {
    for (const n of nodes) {
      if (n.kind !== 'folder') continue;
      out.push({ node: n, depth });
      walk(n.children, depth + 1);
    }
  };
  if (tree) walk(tree.manuscript.children, 0);
  return out;
}

export function planScenes(tree: BinderTree | null): BinderNode[] {
  const out: BinderNode[] = [];
  const walk = (nodes: readonly BinderNode[]) => {
    for (const n of nodes) {
      if (n.kind === 'doc') out.push(n);
      else walk(n.children);
    }
  };
  if (tree) walk(tree.manuscript.children);
  return out;
}

export interface SceneGroup {
  folder: string;
  title: string | null;
  kicker: string | null;
  loose: boolean;
  scenes: BinderNode[];
}

const NO_PLOT: PlotConfig = { structure: null, columns: [] };

interface PlannedGroup {
  planned: true;
  column: string;
  title: string | null;
  kicker: string | null;
}

export type PlanSection = (SceneGroup & { planned?: false }) | PlannedGroup;

export function planSections(tree: BinderTree | null, plot: PlotConfig | null): PlanSection[] {
  if (!tree) return [];
  const root = tree.manuscript;
  const byId = new Map<string, BinderNode>();
  const walk = (n: BinderNode) => {
    byId.set(n.id, n);
    for (const c of n.children) if (c.kind === 'folder') walk(c);
  };
  walk(root);
  const docsOf = (n: BinderNode | undefined) => (n ? n.children.filter((c) => c.kind === 'doc') : []);
  const out: PlanSection[] = [];
  for (const col of manuscriptColumns(tree, plot ?? NO_PLOT)) {
    if (col.kind === 'loose') out.push({ folder: root.id, title: null, kicker: null, loose: true, scenes: docsOf(root) });
    else if (col.kind === 'chapter' && col.folder) {
      out.push({ folder: col.folder, title: col.title, kicker: col.kicker, loose: false, scenes: docsOf(byId.get(col.folder)) });
    } else if (col.kind === 'placeholder') out.push({ planned: true, column: col.key, title: col.title, kicker: col.kicker });
  }
  if (!out.some((g) => !g.planned)) {
    out.unshift({ folder: root.id, title: null, kicker: null, loose: true, scenes: [] });
  }
  return out;
}

export function sceneGroups(tree: BinderTree | null, plot: PlotConfig | null): SceneGroup[] {
  return planSections(tree, plot).filter((g): g is SceneGroup & { planned?: false } => !g.planned);
}

export const characterEntries = (entries: readonly CodexEntry[]): CodexEntry[] => entries.filter((e) => e.kind === 'character');

function isBlankValue(v: JsonValue | undefined): boolean {
  if (v === null || v === undefined) return true;
  if (typeof v === 'string') return v.trim() === '';
  if (Array.isArray(v)) return v.length === 0;
  if (typeof v === 'object') return Object.keys(v).length === 0;
  return false;
}

export function chartDone(entry: Pick<CodexEntry, 'meta'>): boolean {
  const values = Object.values(entry.meta);
  return values.length > 0 && values.every((v) => !isBlankValue(v));
}

export const filled = (s: string | null | undefined): boolean => typeof s === 'string' && s.trim() !== '';

export function countWords(text: string): number {
  return stripToBase(text).split(/[\s—–…]+/u).filter((w) => /[\p{L}\p{N}]/u.test(w)).length;
}
