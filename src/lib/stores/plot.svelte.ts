import { columnLabel, rowLabel } from '../components/plot/grid/labels';
import { getLocale, t } from '../i18n';
import { ipc, type BinderNode, type PlotColumn, type PlotConfig, type PlotStructure } from '../ipc';
import { beatName, beatOf } from '../plot/beats';
import { setColor, type Dye } from '../plot/dyes';
import {
  NEW_FOLDER,
  addPlaceholder,
  cardMove,
  cellCreate,
  gridModel,
  keyMove,
  movePlaceholder,
  placeholderKey,
  plotlinesPatch,
  plotlineAdd,
  plotlineMove,
  plotlineRemove,
  plotlineRename,
  removePlaceholder,
  renamePlaceholder,
  resolvePlot,
  restorePlaceholder,
  withoutPlaceholder,
  type Call,
  type CardTarget,
  type Focus,
  type GridModel,
  type MoveKey,
} from '../plot/grid';
import { binder } from './binder.svelte';
import { listValue } from './fields';
import { project } from './project.svelte';
import { settings, type PlotOrder } from './settings.svelte';
import { ui } from './ui.svelte';

interface RunResult {
  ok: boolean;
  created: string | null;
  folder: string | null;
}

interface Card {
  id: string;
  row: string;
}

interface Realisation {
  folder: string;
  placeholder: PlotColumn;
  index: number;
}

interface UndoStep {
  label: string;
  run: () => Promise<unknown>;
  session: number;
}

const UNDO_MAX = 50;

class PlotStore {
  focus = $state.raw<Focus | null>(null);
  announcement = $state('');
  realising = $state.raw<ReadonlySet<string>>(new Set());
  realised = $state.raw<ReadonlyMap<string, string>>(new Map());
  selected = $state<string | null>(null);
  armed = $state<string | null>(null);
  guide = $state(false);
  stubAt = $state.raw<{ column: string; row: string } | null>(null);
  undoCount = $state(0);
  #undo: UndoStep[] = [];
  #undoing = false;
  #queue: Promise<unknown> = Promise.resolve();

  constructor() {
    project.onSession(() => {
      this.reset();
      ui.dismissKey('plot-undo');
    });
  }

  get order(): PlotOrder {
    const id = project.info?.id;
    return (id && settings.plotOrders[id]) || 'manuscript';
  }

  setOrder(order: PlotOrder): void {
    const id = project.info?.id;
    if (!id || this.order === order) return;
    settings.set('plotOrders', { ...settings.plotOrders, [id]: order });
  }

  visiblePlot(plot: PlotConfig): PlotConfig {
    return this.realising.size ? { ...plot, columns: plot.columns.filter((c) => !this.realising.has(c.id)) } : plot;
  }

  model(order: PlotOrder = this.order): GridModel | null {
    const tree = binder.tree;
    const info = project.info;
    if (!tree || !info) return null;
    return gridModel(tree, info.plotlines, this.visiblePlot(info.plot), order, getLocale());
  }

  columnKey(key: string): string {
    return this.realised.get(key) ?? key;
  }

  placeholderOf(folder: string): string | null {
    for (const [ph, f] of this.realised) if (f === folder) return ph;
    return null;
  }

  show(): void {
    ui.view = 'plot';
    ui.plotShowSeq++;
  }

  say(text: string): void {
    this.announcement = this.announcement === text ? `${text} ` : text;
  }

  reset(): void {
    this.focus = null;
    this.announcement = '';
    this.realising = new Set();
    this.realised = new Map();
    this.selected = null;
    this.armed = null;
    this.guide = false;
    this.stubAt = null;
    this.#undo = [];
    this.undoCount = 0;
  }

  pushUndo(label: string, run: () => Promise<unknown>, session = project.session): void {
    if (session !== project.session) return;
    this.#undo = [...this.#undo.slice(1 - UNDO_MAX), { label, run, session }];
    this.undoCount = this.#undo.length;
    ui.toast(label, 'info', { key: 'plot-undo', action: { label: t('plot.undo'), run: () => void this.undo() } });
  }

  async undo(): Promise<boolean> {
    if (this.#undoing) return false;
    const step = this.#undo.at(-1);
    ui.dismissKey('plot-undo');
    if (!step) return false;
    if (step.session !== project.session) {
      this.#undo = [];
      this.undoCount = 0;
      return false;
    }
    this.#undoing = true;
    let ok: boolean;
    try {
      ok = (await step.run()) !== false;
    } catch (e) {
      ui.report(e);
      ok = false;
    } finally {
      this.#undoing = false;
    }
    if (step.session !== project.session) return false;
    if (!ok) return false;
    this.#undo = this.#undo.filter((x) => x !== step);
    this.undoCount = this.#undo.length;
    this.say(t('plot.announce.undone', { what: step.label }));
    return true;
  }

  async placeBeat(beat: string, scene: string, structure: PlotStructure): Promise<boolean> {
    const node = binder.find(scene)?.node;
    const def = structure.beats.find((b) => b.id === beat);
    if (!node || !def) return false;
    const before = beatOf(node);
    if (before === beat) return true;
    const session = project.session;
    if (!(await binder.setMeta(scene, { meta: { beat } }))) return false;
    const name = beatName(def, structure.template);
    const old = before ? structure.beats.find((b) => b.id === before) : null;
    const said = old
      ? t('plot.announce.beatReplaced', { beat: name, title: node.title, old: beatName(old, structure.template) })
      : t('plot.announce.beatPlaced', { beat: name, title: node.title });
    this.say(said);
    this.pushUndo(said, () => binder.setMeta(scene, { meta: { beat: before } }), session);
    return true;
  }

  async clearBeat(scene: string, structure: PlotStructure): Promise<boolean> {
    const node = binder.find(scene)?.node;
    const before = node ? beatOf(node) : null;
    if (!node || !before) return false;
    const session = project.session;
    if (!(await binder.setMeta(scene, { meta: { beat: null } }))) return false;
    const def = structure.beats.find((b) => b.id === before);
    const said = t('plot.announce.beatCleared', { beat: def ? beatName(def, structure.template) : before, title: node.title });
    this.say(said);
    this.pushUndo(said, () => binder.setMeta(scene, { meta: { beat: before } }), session);
    return true;
  }

  async setPlotlineColor(id: string, color: Dye): Promise<boolean> {
    const list = project.info?.plotlines ?? [];
    const def = list.find((p) => p.id === id);
    if (!def || def.color === color) return false;
    const before = def.color ?? null;
    const session = project.session;
    if (!(await project.setPlotlines((cur) => setColor(cur, id, color)))) return false;
    const said = t('plot.announce.dyed', { plotline: def.name?.trim() || def.id, dye: t(`plot.dye.${color}`) });
    this.say(said);
    this.pushUndo(said, () => project.setPlotlines((cur) => setColor(cur, id, before as Dye | null)), session);
    return true;
  }

  async setScenePlotlines(scene: string, next: string[], said: string): Promise<boolean> {
    const node = binder.find(scene)?.node;
    if (!node) return false;
    const before = listValue(node.meta.plotlines);
    if (before.length === next.length && before.every((x, i) => x === next[i])) return false;
    const session = project.session;
    if (!(await binder.setMeta(scene, { meta: { plotlines: next.length ? next : null } }))) return false;
    this.say(said);
    this.pushUndo(said, () => binder.setMeta(scene, { meta: { plotlines: before.length ? before : null } }), session);
    return true;
  }

  async toggleScenePlotline(scene: string, line: string, lineName: string): Promise<boolean> {
    const session = project.session;
    let removed = false;
    let title = '';
    let changed = false;
    const ok = await binder.setMeta(scene, (node) => {
      const list = listValue(node.meta.plotlines);
      removed = list.includes(line);
      title = node.title;
      changed = true;
      const next = removed ? list.filter((x) => x !== line) : [...list, line];
      return { meta: { plotlines: next.length ? next : null } };
    });
    if (!ok || !changed || session !== project.session) return false;
    const said = t(removed ? 'plot.announce.removedFrom' : 'plot.announce.added', { title, plotline: lineName });
    this.say(said);
    const restorePresent = removed;
    this.pushUndo(
      said,
      () =>
        binder.setMeta(scene, (node) => {
          const list = listValue(node.meta.plotlines);
          const has = list.includes(line);
          if (restorePresent === has) return null;
          const next = restorePresent ? [...list, line] : list.filter((x) => x !== line);
          return { meta: { plotlines: next.length ? next : null } };
        }),
      session,
    );
    return true;
  }

  makePrimary(scene: string, line: string, name: string): Promise<boolean> {
    const node = binder.find(scene)?.node;
    if (!node) return Promise.resolve(false);
    const list = listValue(node.meta.plotlines).map((x) => x.trim());
    if (!list.includes(line) || list[0] === line) return Promise.resolve(false);
    return this.setScenePlotlines(scene, [line, ...list.filter((x) => x !== line)], t('plot.announce.primary', { title: node.title, plotline: name }));
  }

  #enqueue<T>(job: () => Promise<T>): Promise<T> {
    const run = this.#queue.then(job);
    this.#queue = run.catch(() => {});
    return run;
  }

  settle(): Promise<unknown> {
    return this.#queue;
  }

  #opts() {
    return { untitled: t('plot.untitledColumn') };
  }

  create(column: string, row: string, title: string): Promise<string | null> {
    return this.#enqueue(async () => {
      const m = this.model();
      const tree = binder.tree;
      const info = project.info;
      if (!m || !tree || !info) return null;
      const session = project.session;
      const key = this.columnKey(column);
      const col = m.columns.find((c) => c.key === key);
      if (!col) return null;
      const ph = col.kind === 'placeholder' ? col.placeholder : null;
      const index = ph ? info.plot.columns.findIndex((c) => c.id === ph.id) : -1;
      const res = await this.run(cellCreate(m, tree, info.plot, key, row, title, this.#opts()));
      const id = res.created;
      if (!res.ok || !id) return null;
      this.focus = { column: res.folder ?? key, row, id };
      this.say(t('plot.announce.created', { title: title.trim(), column: columnLabel(col) }));
      const made = ph && res.folder ? { folder: res.folder, placeholder: ph, index: Math.max(index, 0) } : null;
      this.pushUndo(t('plot.announce.stubAdded', { title: title.trim() }), () => this.#unstub(id, made, row, session), session);
      return id;
    });
  }

  async #refreshTree(session: number): Promise<boolean> {
    try {
      const live = await ipc.binderTree();
      if (session !== project.session) return false;
      binder.setTree(live);
      return true;
    } catch (e) {
      ui.report(e);
      return false;
    }
  }

  #shouldTrashOnlyScene(at: ReturnType<typeof binder.find>, id: string): boolean {
    if (at?.inTrash) return false;
    const kids = at ? at.node.children : [];
    return !at?.parent || kids.length !== 1 || kids[0].id !== id;
  }

  #unstub(id: string, made: Realisation | null, row: string, session: number): Promise<boolean> {
    if (!made) return binder.trash(id);
    return this.#enqueue(async () => {
      await binder.settleMeta();
      if (session !== project.session || !(await this.#refreshTree(session))) return false;
      const at = binder.find(made.folder);
      if (this.#shouldTrashOnlyScene(at, id)) return binder.trash(id);
      const alreadyTrashed = !!at?.inTrash;
      const home = at?.parent ? { parent: at.parent.id, index: at.index } : null;
      if (!alreadyTrashed && !(await binder.trash(made.folder))) return false;
      const realised = this.realised;
      const focus = this.focus;
      this.realised = new Map([...realised].filter(([, f]) => f !== made.folder));
      if (focus?.column === made.folder) this.focus = { column: placeholderKey(made.placeholder.id), row, id: null };
      if (await project.setPlot((cur) => restorePlaceholder(cur, made.placeholder, made.index, made.folder))) return true;
      if (session !== project.session) return false;
      this.realised = realised;
      this.focus = focus;
      if (!alreadyTrashed && home && (await binder.restore(made.folder))) await binder.move(made.folder, home);
      return false;
    });
  }

  move(card: Card, target: CardTarget, mode: 'move' | 'add'): Promise<boolean> {
    return this.#enqueue(async () => {
      const m = this.model();
      const tree = binder.tree;
      const info = project.info;
      if (!m || !tree || !info) return false;
      const to = { ...target, column: this.columnKey(target.column) };
      const calls = cardMove(m, tree, info.plot, card, to, mode, this.#opts());
      return this.#moved(card, mode === 'add' ? card.row : to.row, to.row, mode, calls);
    });
  }

  keyMove(card: Card, key: MoveKey): Promise<boolean> {
    return this.#enqueue(async () => {
      const m = this.model();
      const tree = binder.tree;
      const info = project.info;
      if (!m || !tree || !info) return false;
      const calls = keyMove(m, tree, info.plot, card, key, this.#opts());
      const r = m.rows.findIndex((x) => x.id === card.row);
      const row = key === 'up' || key === 'add-up' ? m.rows[r - 1]?.id : key === 'down' || key === 'add-down' ? m.rows[r + 1]?.id : card.row;
      const add = key === 'add-up' || key === 'add-down';
      return this.#moved(card, add ? card.row : (row ?? card.row), row ?? card.row, add ? 'add' : 'move', calls);
    });
  }

  async #moved(card: Card, focusRow: string, targetRow: string, mode: 'move' | 'add', calls: Call[]): Promise<boolean> {
    if (!calls.length) return false;
    const before = this.model();
    const title = before?.nodes.get(card.id)?.title ?? '';
    const rowDef = before?.rows.find((r) => r.id === targetRow);
    const res = await this.run(calls);
    if (!res.ok) return false;
    const after = this.model();
    const column = after?.columnOf.get(card.id) ?? '';
    this.focus = { column, row: focusRow, id: card.id };
    const moved = calls.some((c) => c.cmd === 'node_move' || (c.cmd === 'doc_set_meta' && c.patch.meta && 'story_sort' in c.patch.meta));
    const lines = calls.some((c) => c.cmd === 'doc_set_meta' && c.patch.meta && 'plotlines' in c.patch.meta);
    const parts: string[] = [];
    const col = after?.columns.find((c) => c.key === column);
    if (moved && col) parts.push(t('plot.announce.moved', { title, column: columnLabel(col) }));
    if (lines && rowDef) parts.push(t(mode === 'add' ? 'plot.announce.added' : 'plot.announce.plotline', { title, plotline: rowLabel(rowDef) }));
    if (parts.length) this.say(parts.join(' '));
    return true;
  }

  async #runCreate(c: Extract<Call, { cmd: 'node_create' }>, realise: string | null, res: RunResult): Promise<boolean> {
    const parent = c.parent === NEW_FOLDER ? res.folder : c.parent;
    const take =
      c.kind === 'folder' && realise
        ? (folder: string) => {
            this.realised = new Map([...this.realised, [placeholderKey(realise), folder]]);
            this.realising = new Set([...this.realising, realise]);
          }
        : undefined;
    const id = parent ? await binder.createWithMeta(parent, c.kind, c.title, c.index, c.meta, take) : null;
    if (!id) return false;
    if (c.kind === 'folder') res.folder = id;
    else res.created = id;
    return true;
  }

  async #rollbackStubFolder(folder: string, realise: string, res: RunResult, calls: readonly Call[]): Promise<void> {
    if (!res.created || calls.some((x) => x.cmd === 'node_move')) return;
    const folderNode = binder.find(folder)?.node;
    const onlyNewStub = !!folderNode && folderNode.children.length === 1 && folderNode.children[0].id === res.created;
    if (!onlyNewStub || !(await binder.trash(folder))) return;
    this.realised = new Map([...this.realised].filter(([k]) => k !== placeholderKey(realise)));
    res.folder = null;
    res.created = null;
  }

  async #runCall(c: Call, realise: string | null, res: RunResult, calls: readonly Call[]): Promise<boolean> {
    if (c.cmd === 'node_create') return this.#runCreate(c, realise, res);
    if (c.cmd === 'node_move') {
      const parent = c.parent === NEW_FOLDER ? res.folder : c.parent;
      return !!parent && (await binder.move(c.id, { parent, index: c.index }));
    }
    if (c.cmd === 'doc_set_meta') {
      const lines = c.lines;
      const patch = lines ? (node: BinderNode) => plotlinesPatch(node, lines.from, lines.to, lines.mode) : c.patch;
      return binder.setMeta(c.id, patch);
    }
    const folder = res.folder;
    const ok = await project.setPlot((cur) => (folder ? resolvePlot(withoutPlaceholder(cur, c.placeholder, NEW_FOLDER), folder) : c.plot));
    if (!ok && folder && realise) await this.#rollbackStubFolder(folder, realise, res, calls);
    return ok;
  }

  async run(calls: readonly Call[]): Promise<RunResult> {
    const res: RunResult = { ok: false, created: null, folder: null };
    const realise = calls.find((c) => c.cmd === 'plot_set')?.placeholder ?? null;
    try {
      for (const c of calls) {
        if (!(await this.#runCall(c, realise, res, calls))) return res;
      }
      res.ok = true;
      return res;
    } finally {
      if (realise && this.realising.has(realise)) this.realising = new Set([...this.realising].filter((x) => x !== realise));
    }
  }

  async addPlotline(name: string): Promise<string | null> {
    if (!name.trim()) return null;
    let id: string | null = null;
    const ok = await project.setPlotlines((list) => {
      const next = plotlineAdd(list, name);
      id = next.at(-1)!.id;
      return next;
    });
    return ok ? id : null;
  }

  async renamePlotline(id: string, name: string): Promise<boolean> {
    const clean = name.trim();
    const now = project.info?.plotlines.find((p) => p.id === id);
    if (!clean || !now || (now.name ?? now.id) === clean) return false;
    const before = now.name;
    const session = project.session;
    if (!(await project.setPlotlines((list) => plotlineRename(list, id, clean)))) return false;
    this.pushUndo(t('plot.announce.renamed', { name: clean }), () => project.setPlotlines((list) => list.map((p) => (p.id === id ? { ...p, name: before } : p))), session);
    return true;
  }

  movePlotline(id: string, dir: -1 | 1): Promise<boolean> {
    const list = project.info?.plotlines ?? [];
    if (!plotlineMove(list, id, dir)) return Promise.resolve(false);
    return project.setPlotlines((cur) => plotlineMove(cur, id, dir) ?? cur);
  }

  removePlotline(id: string): Promise<boolean> {
    return project.setPlotlines((list) => plotlineRemove(list, id));
  }

  async addColumn(): Promise<string | null> {
    const tree = binder.tree;
    const info = project.info;
    if (!tree || !info) return null;
    let before = new Set<string>();
    const ok = await project.setPlot((cur) => {
      before = new Set(cur.columns.map((c) => c.id));
      const m = gridModel(tree, info.plotlines, cur, 'manuscript', getLocale());
      return addPlaceholder(m, binder.tree ?? tree, cur, t('plot.columnTitle', { n: m.columns.length + 1 }));
    });
    return ok ? (project.info?.plot.columns.find((c) => !before.has(c.id))?.id ?? null) : null;
  }

  renameColumn(id: string, title: string): Promise<boolean> {
    const clean = title.trim();
    const now = project.info?.plot.columns.find((c) => c.id === id);
    if (!clean || !now || now.title === clean) return Promise.resolve(false);
    return project.setPlot((cur) => renamePlaceholder(cur, id, clean));
  }

  moveColumn(id: string, dir: -1 | 1): Promise<boolean> {
    const tree = binder.tree;
    const info = project.info;
    if (!tree || !info) return Promise.resolve(false);
    const m = gridModel(tree, info.plotlines, info.plot, 'manuscript', getLocale());
    if (!movePlaceholder(m, tree, info.plot, id, dir)) return Promise.resolve(false);
    return project.setPlot((cur) => {
      const now = binder.tree ?? tree;
      return movePlaceholder(gridModel(now, info.plotlines, cur, 'manuscript', getLocale()), now, cur, id, dir) ?? cur;
    });
  }

  removeColumn(id: string): Promise<boolean> {
    return project.setPlot((cur) => removePlaceholder(cur, id));
  }

  setStructure(template: string | null): Promise<boolean> {
    const structure: PlotStructure | null = template ? { template, beats: [] } : null;
    return project.setPlot((cur) => ({ ...cur, structure }));
  }
}

export const plot = new PlotStore();
