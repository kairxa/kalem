import { ipc, type BinderNode } from '../ipc';
import { binder } from './binder.svelte';
import { deskDock } from './deskDock.svelte';
import { editorSession } from './editorSession.svelte';
import { project } from './project.svelte';
import { readAloud } from './readAloud.svelte';

const CHAPTER_FLOW_MAX_SCENES = 120;
const CHAPTER_FLOW_MAX_BYTES = 2 * 1024 * 1024;
const LOAD_CONCURRENCY = 4;

interface FlowSceneEntry {
  id: string;
  title: string;
  path: string;
  headings: string[];
  excluded: boolean;
  loadError: boolean;
  body: string;
}

interface CollectedDoc {
  node: BinderNode;
  folderTrail: string[];
  excluded: boolean;
}

function collectProseDocs(
  root: BinderNode,
  parentExcluded: boolean,
  folderTrail: string[],
  out: CollectedDoc[],
): void {
  for (const child of root.children) {
    if (child.kind === 'folder') {
      const excluded = parentExcluded || child.compile === false;
      collectProseDocs(child, excluded, [...folderTrail, child.title], out);
    } else if (child.kind === 'doc') {
      if (child.doc_type && child.doc_type !== 'prose') continue;
      const excluded = parentExcluded || child.compile === false;
      out.push({ node: child, folderTrail, excluded });
    }
  }
}

function diffFolderHeadings(prevTrail: string[], nextTrail: string[]): string[] {
  let shared = 0;
  while (shared < prevTrail.length && shared < nextTrail.length && prevTrail[shared] === nextTrail[shared]) {
    shared++;
  }
  return nextTrail.slice(shared);
}

function ancestorExcluded(folderId: string): boolean {
  let cur: string | null = folderId;
  while (cur) {
    const hit = binder.find(cur);
    if (!hit) break;
    if (hit.node.compile === false) return true;
    if (cur === binder.tree?.manuscript.id) break;
    cur = hit.parent?.id ?? null;
  }
  return false;
}

class ChapterFlowStore {
  open = $state(false);
  folderId = $state<string | null>(null);
  folderTitle = $state('');
  showExcluded = $state(false);
  loading = $state(false);
  truncated = $state(false);
  totalScenes = $state(0);
  scenes = $state<FlowSceneEntry[]>([]);

  #loadGen = 0;

  constructor() {
    const hook = () => this.reset();
    if (typeof project?.onSession === 'function') project.onSession(hook);
    else queueMicrotask(() => project?.onSession?.(hook));
    deskDock.registerChapterFlow(
      () => this.open,
      () => {
        if (!this.open) return false;
        this.close();
        return true;
      },
    );
  }

  async openFor(folderId: string): Promise<boolean> {
    const hit = binder.find(folderId);
    if (!hit || hit.inTrash || hit.node.kind !== 'folder') return false;
    readAloud.stop();
    if (this.folderId !== folderId) {
      this.scenes = [];
      this.totalScenes = 0;
      this.truncated = false;
    }
    this.folderId = folderId;
    this.folderTitle = hit.node.title;
    this.open = true;
    await this.reload();
    return true;
  }

  openForActiveScene(): Promise<boolean> {
    const activeId = editorSession.activeId;
    if (!activeId) {
      const msId = binder.tree?.manuscript.id;
      return msId ? this.openFor(msId) : Promise.resolve(false);
    }
    const hit = binder.find(activeId);
    const folderId = hit?.parent?.id ?? binder.tree?.manuscript.id;
    return folderId ? this.openFor(folderId) : Promise.resolve(false);
  }

  setShowExcluded(show: boolean): void {
    if (this.showExcluded === show) return;
    this.showExcluded = show;
    if (this.open) void this.reload();
  }

  close(): void {
    if (!this.open) return;
    readAloud.stop();
    this.#loadGen++;
    this.open = false;
    this.loading = false;
    this.scenes = [];
    this.totalScenes = 0;
    this.truncated = false;
  }

  async reload(): Promise<void> {
    const folderId = this.folderId;
    if (!folderId || !binder.tree) return;
    const hit = binder.find(folderId);
    if (!hit || hit.inTrash || hit.node.kind !== 'folder') {
      this.close();
      return;
    }
    const gen = ++this.#loadGen;
    this.folderTitle = hit.node.title;
    this.loading = true;
    this.truncated = false;

    const collected: CollectedDoc[] = [];
    const baseExcl = ancestorExcluded(folderId);
    collectProseDocs(hit.node, baseExcl, [], collected);

    const visible = this.showExcluded ? collected : collected.filter((c) => !c.excluded);
    this.totalScenes = visible.length;
    const capped = visible.slice(0, CHAPTER_FLOW_MAX_SCENES);
    if (visible.length > CHAPTER_FLOW_MAX_SCENES) this.truncated = true;

    const bodies = new Array<string>(capped.length).fill('');
    const errors = new Array<boolean>(capped.length).fill(false);
    let cursor = 0;
    const worker = async () => {
      while (cursor < capped.length) {
        const idx = cursor++;
        if (gen !== this.#loadGen) return;
        const item = capped[idx];
        const live = editorSession.bodyOf(item.node.id);
        if (live !== undefined) {
          bodies[idx] = live;
          continue;
        }
        try {
          const read = await ipc.docRead(item.node.id);
          if (gen !== this.#loadGen) return;
          bodies[idx] = read.body;
        } catch {
          errors[idx] = true;
          bodies[idx] = '';
        }
      }
    };
    const workers = Array.from({ length: Math.min(LOAD_CONCURRENCY, capped.length) }, () => worker());
    await Promise.all(workers);
    if (gen !== this.#loadGen) return;

    const built: FlowSceneEntry[] = [];
    let bytes = 0;
    let prevTrail: string[] = [];
    for (let i = 0; i < capped.length; i++) {
      const body = bodies[i];
      if (bytes + body.length > CHAPTER_FLOW_MAX_BYTES && built.length > 0) {
        this.truncated = true;
        break;
      }
      bytes += body.length;
      const headings = diffFolderHeadings(prevTrail, capped[i].folderTrail);
      prevTrail = capped[i].folderTrail;
      built.push({
        id: capped[i].node.id,
        title: capped[i].node.title,
        path: capped[i].node.path,
        headings,
        excluded: capped[i].excluded,
        loadError: errors[i],
        body,
      });
    }
    this.scenes = built;
    this.loading = false;
  }

  async jumpToEdit(sceneId: string): Promise<void> {
    this.close();
    await editorSession.open(sceneId);
  }

  reset(): void {
    this.#loadGen++;
    this.open = false;
    this.folderId = null;
    this.folderTitle = '';
    this.showExcluded = false;
    this.loading = false;
    this.truncated = false;
    this.totalScenes = 0;
    this.scenes = [];
  }
}

export const chapterFlow = new ChapterFlowStore();
