import { tick } from 'svelte';
import { SvelteSet } from 'svelte/reactivity';
import { ipc, type BinderNode, type BinderTree, type Counts, type DocMeta, type MetaPatch, type NodeKind, type TrashDeleted } from '../ipc';
import { t } from '../i18n';
import { fileMatchesTitle } from '../naming';
import { settings } from './settings.svelte';
import { project } from './project.svelte';
import { assets } from './assets.svelte';
import { codex } from './codex.svelte';
import { collections } from './collections.svelte';
import { editorSession } from './editorSession.svelte';
import {
  ancestors,
  dropToMove,
  flatten,
  insertionPoint,
  isNoop,
  moveDelta,
  subtreeIds,
  type DropPosition,
  type Located,
  type MoveTarget,
  type Row,
} from './tree';
import { ui } from './ui.svelte';

const META_BUSY_TRIES = 5;
const META_BUSY_MS = 1000;

const isBusy = (e: unknown) => !!e && typeof e === 'object' && (e as { kind?: unknown }).kind === 'busy';

class BinderStore {
  tree = $state.raw<BinderTree | null>(null);
  selectedId = $state<string | null>(null);
  renamingId = $state<string | null>(null);
  collapsed = new SvelteSet<string>();
  #lastRows: Row[] = [];
  rows = $derived.by(() => {
    const rows = this.tree ? flatten(this.tree.manuscript, this.collapsed, this.#lastRows) : [];
    this.#lastRows = rows;
    return rows;
  });

  #index = $derived.by(() => {
    const map = new Map<string, Located>();
    const tree = this.tree;
    if (!tree) return map;
    map.set(tree.manuscript.id, { node: tree.manuscript, parent: null, index: 0, inTrash: false });
    const walk = (nodes: BinderNode[], parent: BinderNode | null, inTrash: boolean) => {
      for (let i = 0; i < nodes.length; i++) {
        const node = nodes[i];
        map.set(node.id, { node, parent, index: i, inTrash });
        if (node.children.length) walk(node.children, node, inTrash);
      }
    };
    walk(tree.manuscript.children, tree.manuscript, false);
    walk(tree.trash, null, true);
    return map;
  });

  setTree(tree: BinderTree): void {
    this.tree = tree;
    const idx = this.#index;
    if (this.selectedId && !idx.has(this.selectedId)) this.selectedId = null;
    if (this.renamingId && !idx.has(this.renamingId)) this.renamingId = null;
    for (const id of Object.keys(editorSession.docs)) {
      const at = idx.get(id);
      if (at) editorSession.setTitle(id, at.node.title);
      if (at && !at.inTrash) editorSession.revive(id);
    }
    collections.refreshSoon();
  }

  reset(): void {
    this.tree = null;
    this.selectedId = null;
    this.renamingId = null;
    this.collapsed.clear();
  }

  find(id: string) {
    return this.#index.get(id) ?? null;
  }

  async refresh(): Promise<void> {
    await this.#run(async () => this.setTree(await ipc.binderTree()));
  }

  async select(id: string, { holdInput = false } = {}): Promise<void> {
    this.selectedId = id;
    const at = this.find(id);
    if (at && at.node.kind === 'doc' && !at.inTrash) await editorSession.open(id, { holdInput });
  }

  toggle(id: string, open?: boolean): void {
    const isOpen = !this.collapsed.has(id);
    if ((open ?? !isOpen) === isOpen) return;
    if (isOpen) this.collapsed.add(id);
    else this.collapsed.delete(id);
  }

  expandTo(id: string): void {
    if (!this.tree) return;
    for (const folder of ancestors(this.tree, id)) this.toggle(folder, true);
  }

  async create(kind: NodeKind): Promise<string | null> {
    const tree = this.tree;
    if (!tree) return null;
    const at = insertionPoint(tree, this.selectedId);
    const title = kind === 'folder' ? t('binder.untitledFolder') : t('binder.untitledScene');
    const opening = kind === 'doc' ? editorSession.holdInputForCreation() : undefined;
    return this.#run(async () => {
      const created = await ipc.nodeCreate(at.parent, kind, title, at.index);
      this.setTree(created.tree);
      this.toggle(at.parent, true);
      if (opening) {
        if (opening.current()) await this.#openCreatedScene(created.id);
      } else {
        await this.select(created.id);
        this.renamingId = created.id;
      }
      return created.id;
    }).finally(opening?.release);
  }

  insertionParent(): string | null {
    return this.tree ? insertionPoint(this.tree, this.selectedId).parent : null;
  }

  async createFromTemplate(parent: string, template: string): Promise<string | null> {
    const opening = editorSession.holdInputForCreation();
    return this.#run(async () => {
      const created = await ipc.nodeCreate(parent, 'doc', t('binder.untitledScene'), null, template);
      this.setTree(created.tree);
      this.toggle(parent, true);
      if (opening.current()) await this.#openCreatedScene(created.id);
      return created.id;
    }).finally(opening.release);
  }

  async #openCreatedScene(id: string): Promise<void> {
    await this.select(id, { holdInput: true });
    if (editorSession.activeId !== id || this.selectedId !== id) return;
    ui.closeNarrowContents();
    ui.view = 'write';
    await tick();
    if (ui.view === 'write' && editorSession.activeId === id && this.selectedId === id) editorSession.focus();
  }

  async saveTemplate(id: string): Promise<void> {
    const title = this.find(id)?.node.title;
    if (!title) return;
    await this.#run(async () => {
      await editorSession.flush(id);
      await ipc.templateSave(id, title);
      ui.toast(t('codex.templateSaved', { title }));
    });
  }

  async createIn(parent: string, kind: NodeKind, index: number | null = null): Promise<string | null> {
    if (project.busy) return null;
    const title = kind === 'folder' ? t('binder.untitledFolder') : t('binder.untitledScene');
    const session = project.session;
    return this.#run(async () => {
      if (project.busy || session !== project.session) return null;
      const created = await ipc.nodeCreate(parent, kind, title, index);
      if (session !== project.session || project.busy) return null;
      this.setTree(created.tree);
      return created.id;
    });
  }

  async createWithMeta(parent: string, kind: NodeKind, title: string, index: number | null, meta?: MetaPatch, beforeTree?: (id: string) => void): Promise<string | null> {
    if (project.busy) return null;
    const session = project.session;
    return this.#run(async () => {
      if (project.busy || session !== project.session) return null;
      const created = await ipc.nodeCreate(parent, kind, title, index, null, meta);
      if (session !== project.session || project.busy) return null;
      beforeTree?.(created.id);
      this.setTree(created.tree);
      this.toggle(parent, true);
      return created.id;
    });
  }

  startRename(id: string): void {
    this.renamingId = id;
  }

  async rename(id: string, title: string): Promise<boolean> {
    this.renamingId = null;
    if (project.busy) return false;
    const clean = title.trim();
    const at = this.find(id);
    if (!at || !clean || clean === at.node.title) return true;
    const session = project.session;
    const follow = settings.fileNamesFollowTitles && at.node.kind === 'doc' && !at.inTrash;
    const ok = await this.#run(async () => {
      if (project.busy || session !== project.session) return false;
      const tree = await ipc.nodeRename(id, clean);
      if (session !== project.session || project.busy) return false;
      this.setTree(tree);
      const node = this.find(id)?.node;
      if (follow && node && !fileMatchesTitle(node)) await this.renameFile(id, false);
      return true;
    });
    return ok ?? false;
  }

  async renameFile(id: string, announce = true): Promise<void> {
    const session = project.session;
    await this.#run(async () => {
      const tree = await ipc.nodeRenameFile(id);
      if (session !== project.session) return;
      this.setTree(tree);
      const path = this.find(id)?.node.path;
      if (announce && path) ui.toast(t('toast.fileRenamed', { path }));
    });
  }

  async trash(id: string): Promise<boolean> {
    const at = this.find(id);
    if (!at || at.inTrash || !at.parent) return false;
    const session = project.session;
    const subtree = subtreeIds(at.node);
    const ids = subtree.filter((x) => editorSession.isOpen(x));
    const ok = await this.#run(async () => {
      const unsafe = await editorSession.secure(ids);
      if (session !== project.session) return false;
      if (unsafe.length) {
        const title = editorSession.docs[unsafe[0]]?.title ?? at.node.title;
        ui.toast(t('toast.trashRefused', { title }), 'error', { key: `trash:${id}` });
        return false;
      }
      const tree = await ipc.nodeTrash(id);
      if (session !== project.session) return false;
      this.setTree(tree);
      const stillOpen = subtree.filter((x) => editorSession.isOpen(x));
      if (stillOpen.length) await editorSession.secure(stillOpen);
      if (session !== project.session) return true;
      for (const x of stillOpen) editorSession.close(x);
      return true;
    });
    return ok ?? false;
  }

  setMeta(id: string, patch: MetaPatch | ((node: BinderNode) => MetaPatch | null)): Promise<boolean> {
    const session = project.session;
    const run = (this.#metaQueue.get(id) ?? Promise.resolve(true)).then(() => this.#setMetaNow(id, patch, session));
    this.#metaQueue.set(id, run);
    void run.then(() => {
      if (this.#metaQueue.get(id) === run) this.#metaQueue.delete(id);
    });
    return run;
  }

  async setCompile(id: string, include: boolean): Promise<boolean> {
    const session = project.session;
    const ok = await this.setMeta(id, { compile: include ? null : false });
    if (ok && session === project.session && this.tree) this.tree = patchTree(this.tree, id, (n) => ({ ...n, compile: include }));
    return ok;
  }

  async settleMeta(): Promise<void> {
    while (this.#metaQueue.size) await Promise.all([...this.#metaQueue.values()]);
  }

  #metaQueue = new Map<string, Promise<boolean>>();

  async #setMetaNow(id: string, patch: MetaPatch | ((node: BinderNode) => MetaPatch | null), session: number): Promise<boolean> {
    if (session !== project.session || project.busy) return false;
    let p: MetaPatch | null = patch as MetaPatch;
    if (typeof patch === 'function') {
      const node = this.find(id)?.node;
      p = node ? patch(node) : null;
      if (!p) return true;
    }
    for (let attempt = 1; ; attempt++) {
      if (session !== project.session || project.busy) return false;
      try {
        const meta = await ipc.docSetMeta(id, p);
        if (session !== project.session || project.busy) return false;
        this.applyMeta(id, meta);
        return true;
      } catch (e) {
        if (session !== project.session || project.busy) return false;
        if (isBusy(e) && attempt < META_BUSY_TRIES) {
          await new Promise((r) => setTimeout(r, META_BUSY_MS));
          continue;
        }
        ui.report(e);
        return false;
      }
    }
  }

  applyMeta(id: string, meta: DocMeta): void {
    if (this.tree) {
      this.tree = patchTree(this.tree, id, (n) => ({
        ...n,
        status: meta.status,
        label: meta.label,
        synopsis: meta.synopsis,
        keywords: [...meta.keywords],
        meta: { ...meta.meta },
        doc_type: meta.doc_type ?? null,
        compile: meta.compile,
        ...(meta.comic ? { comic: { ...meta.comic } } : { comic: undefined }),
      }));
    }
    collections.refreshSoon();
  }

  setCounts(id: string, counts: Counts): void {
    if (this.tree) this.tree = patchTree(this.tree, id, (n) => ({ ...n, counts: { ...counts } }));
    collections.refreshSoon();
  }

  async restore(id: string): Promise<boolean> {
    const session = project.session;
    if (project.busy) return false;
    const entry = !!this.tree?.trash.find((n) => n.id === id)?.trashed_from?.startsWith('codex-');
    const ok = await this.#run(async () => {
      if (session !== project.session || project.busy) return false;
      const tree = await ipc.nodeRestore(id);
      if (session !== project.session) return false;
      this.setTree(tree);
      return true;
    });
    if (ok && session === project.session) {
      ui.dismissKey(`trash-undo:${id}`);
      if (entry) await codex.refresh();
    }
    return ok ?? false;
  }

  deleteForever(id: string): Promise<boolean> {
    const node = this.tree?.trash.find((n) => n.id === id);
    if (!node) return Promise.resolve(false);
    return this.#deleteFromTrash([node], () => ipc.trashDelete(id));
  }

  emptyTrash(): Promise<boolean> {
    return this.#deleteFromTrash(this.tree?.trash ?? [], () => ipc.trashEmpty());
  }

  async #deleteFromTrash(nodes: readonly BinderNode[], call: () => Promise<TrashDeleted>): Promise<boolean> {
    const open = nodes.flatMap((n) => subtreeIds(n)).filter((id) => editorSession.isOpen(id));
    try {
      const unsafe = await editorSession.secure(open);
      if (unsafe.length) {
        ui.toast(t('trash.refused', { title: editorSession.docs[unsafe[0]]?.title ?? '' }), 'error', { key: 'trash-delete' });
        return false;
      }
      const result = await call();
      this.setTree(result.tree);
      for (const id of result.removed) {
        editorSession.close(id, { discard: true });
        ui.dismissKey(`trash-undo:${id}`);
      }
      const n = result.unused_assets.length;
      const unused = n ? ' ' + (n === 1 ? t('trash.unusedImages1') : t('trash.unusedImages', { count: n })) : '';
      const k = result.kept.length;
      const kept = k ? ' ' + (k === 1 ? t('trash.kept1') : t('trash.kept', { count: k })) : '';
      ui.toast((result.checkpoint ? t('trash.deleted') : t('trash.deletedNoHistory')) + unused + kept, 'info', result.checkpoint ? { ms: 0 } : { key: 'trash-delete' });
      void assets.load();
      return true;
    } catch (e) {
      ui.report(e);
      await this.refresh();
      return false;
    }
  }

  async move(id: string, target: MoveTarget | ((tree: BinderTree) => MoveTarget | null)): Promise<boolean> {
    return this.#queueMove(id, () => (typeof target === 'function' ? this.tree && target(this.tree) : target));
  }

  async moveBy(id: string, delta: -1 | 1): Promise<boolean> {
    return this.#queueMove(id, () => this.tree && moveDelta(this.tree, id, delta));
  }

  #moves: Promise<unknown> = Promise.resolve();
  #queueMove(id: string, targetOf: () => MoveTarget | null | undefined): Promise<boolean> {
    const run = this.#moves.then(async () => {
      const target = targetOf();
      if (!target || !this.tree || isNoop(this.tree, id, target)) return false;
      const ok = await this.#run(async () => {
        this.setTree(await ipc.nodeMove(id, target.parent, target.index));
        this.toggle(target.parent, true);
        return true;
      });
      return ok ?? false;
    });
    this.#moves = run.catch(() => {});
    return run;
  }

  canDrop(id: string, targetId: string, pos: DropPosition): boolean {
    return !!this.tree && dropToMove(this.tree, id, targetId, pos) !== null;
  }

  async drop(id: string, targetId: string, pos: DropPosition): Promise<boolean> {
    return this.#queueMove(id, () => this.tree && dropToMove(this.tree, id, targetId, pos));
  }

  async #run<T>(fn: () => Promise<T>): Promise<T | null> {
    try {
      return await fn();
    } catch (e) {
      ui.report(e);
      return null;
    }
  }
}

function patchTree(tree: BinderTree, id: string, fn: (n: BinderNode) => BinderNode): BinderTree {
  const manuscript = patchNode(tree.manuscript, id, fn);
  if (manuscript) return { ...tree, manuscript };
  for (let i = 0; i < tree.trash.length; i++) {
    const hit = patchNode(tree.trash[i], id, fn);
    if (hit) return { ...tree, trash: tree.trash.map((n, j) => (j === i ? hit : n)) };
  }
  return tree;
}

function patchNode(node: BinderNode, id: string, fn: (n: BinderNode) => BinderNode): BinderNode | null {
  if (node.id === id) return fn(node);
  for (let i = 0; i < node.children.length; i++) {
    const old = node.children[i];
    const hit = patchNode(old, id, fn);
    if (!hit) continue;
    const children = node.children.map((c, j) => (j === i ? hit : c));
    const counts = {
      words: node.counts.words + hit.counts.words - old.counts.words,
      chars: node.counts.chars + hit.counts.chars - old.counts.chars,
    };
    return { ...node, children, counts };
  }
  return null;
}

export const binder = new BinderStore();
