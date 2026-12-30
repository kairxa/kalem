import { SvelteSet } from 'svelte/reactivity';
import { t } from '../i18n';
import { ipc, type DiffGranularity, type Diff, type HistoryTrouble, type Version, type VersionDoc } from '../ipc';
import { versionLabel } from '../components/history/labels';
import { binder } from './binder.svelte';
import { editorSession } from './editorSession.svelte';
import { foldOf, groupVersions } from './history';
import { project } from './project.svelte';
import { afterProjectRestore } from './projectRestore';
import { flushStyle } from './sketchFlush';
import { ui } from './ui.svelte';

export type HistoryScope = 'scene' | 'project';
export type HistoryTab = 'versions' | 'writing' | 'conflicts' | 'online';
export type CompareLayout = 'inline' | 'side';

class HistoryStore {
  #tab = $state<HistoryTab>('versions');
  get tab(): HistoryTab {
    return this.#tab;
  }
  set tab(next: HistoryTab) {
    if (next !== this.#tab) this.confirming = false;
    this.#tab = next;
  }
  scopeChoice = $state<HistoryScope>('scene');
  versions = $state.raw<Version[]>([]);
  loadedKey = $state<string | null>(null);
  loading = $state(false);
  failed = $state(false);
  selectedId = $state<string | null>(null);
  compareToId = $state<string | null>(null);
  openFolds = new SvelteSet<string>();
  layout = $state<CompareLayout>('inline');
  granularity = $state<DiffGranularity>('word');
  diff = $state.raw<Diff | null>(null);
  diffKey = $state<string | null>(null);
  changes = $state.raw<VersionDoc[] | null>(null);
  docId = $state<string | null>(null);
  confirming = $state(false);
  busy = $state(false);
  trouble = $state.raw<HistoryTrouble | null>(null);
  get storeTrouble(): boolean {
    return this.trouble !== null;
  }
  range = $state<30 | 90 | 365>(30);
  enabled = $state<boolean | null>(null);
  onlineBack: (() => boolean) | null = null;
  #epoch = 0;
  #token = 0;
  #compareToken = 0;

  get sceneId(): string | null {
    const id = editorSession.activeId;
    const at = id ? binder.find(id) : null;
    return at && at.node.kind === 'doc' && !at.inTrash ? id : null;
  }

  get scope(): HistoryScope {
    return this.scopeChoice === 'scene' && this.sceneId ? 'scene' : 'project';
  }

  get key(): string {
    return this.scope === 'scene' ? `doc:${this.sceneId}` : 'project';
  }

  get days() {
    return groupVersions(this.versions);
  }

  get selected(): Version | null {
    return this.versions.find((v) => v.id === this.selectedId) ?? null;
  }

  get compareTo(): Version | null {
    return this.compareToId ? (this.versions.find((v) => v.id === this.compareToId) ?? null) : null;
  }

  get comparePair(): { older: Version; newer: Version | null } | null {
    const sel = this.selected;
    if (!sel) return null;
    const target = this.compareTo;
    if (!target) return { older: sel, newer: null };
    const si = this.versions.findIndex((v) => v.id === sel.id);
    const ti = this.versions.findIndex((v) => v.id === target.id);
    if (si < 0 || ti < 0 || si === ti) return { older: sel, newer: null };
    return si > ti ? { older: sel, newer: target } : { older: target, newer: sel };
  }

  canCompareWith(candidate: Version): boolean {
    const sel = this.selected;
    if (!sel || candidate.id === sel.id) return false;
    if (this.scope === 'scene' && sel.absent && candidate.absent) return false;
    return true;
  }

  #normalizeCompareTo(): void {
    const target = this.compareTo;
    if (!target || !this.canCompareWith(target)) this.compareToId = null;
  }

  get compareDoc(): string | null {
    return this.scope === 'scene' ? this.sceneId : this.docId;
  }

  setScope(scope: HistoryScope): void {
    if (scope === this.scopeChoice) return;
    this.scopeChoice = scope;
    this.#clearSelection();
  }

  async load(): Promise<void> {
    if (!project.info) return;
    const key = this.key;
    const token = ++this.#token;
    const same = key === this.loadedKey;
    if (!same) {
      this.#clearSelection();
      this.versions = [];
    }
    this.loading = true;
    try {
      const [list, status] = await Promise.all([
        ipc.historyList(this.scope === 'scene' ? this.sceneId : null),
        ipc.historyStatus().catch(() => null),
      ]);
      if (token !== this.#token) return;
      this.versions = list;
      this.trouble = status?.enabled ? (status.trouble ?? (status.error ? { kind: 'store' } : null)) : null;
      if (status) this.enabled = status.enabled;
      this.loadedKey = key;
      this.failed = false;
    } catch (e) {
      if (token !== this.#token) return;
      console.warn('[kalem] history_list', e);
      this.versions = [];
      this.loadedKey = key;
      this.failed = true;
    } finally {
      if (token === this.#token) this.loading = false;
    }
    if (this.selectedId && !this.selected) this.#clearSelection();
    else if (same && this.selectedId) {
      this.#normalizeCompareTo();
      const fold = foldOf(this.days, this.selectedId);
      if (fold) this.openFolds.add(fold);
      await this.#refreshCompare(false);
    }
  }

  async checkEnabled(opts?: { fresh?: boolean }): Promise<boolean | null> {
    const epoch = this.#epoch;
    try {
      const enabled = (await ipc.historyStatus()).enabled;
      if (epoch !== this.#epoch) return null;
      this.enabled = enabled;
    } catch (e) {
      if (epoch === this.#epoch) console.warn('[kalem] history_status', e);
      if (opts?.fresh) return null;
    }
    return this.enabled;
  }

  onCommitted(): void {
    if (ui.view === 'history' && project.info) void this.load();
  }

  async select(id: string): Promise<void> {
    if (!this.versions.some((v) => v.id === id)) return;
    this.selectedId = id;
    this.#normalizeCompareTo();
    this.confirming = false;
    this.changes = null;
    this.diff = null;
    this.diffKey = null;
    const fold = foldOf(this.days, id);
    if (fold) this.openFolds.add(fold);
    await this.#refreshCompare(true);
  }

  async setCompareTo(id: string | null): Promise<void> {
    const next = id && id !== this.selectedId ? id : null;
    if (next === this.compareToId) return;
    if (next) {
      const cand = this.versions.find((v) => v.id === next);
      if (!cand || !this.canCompareWith(cand)) return;
    }
    this.compareToId = next;
    this.confirming = false;
    this.changes = null;
    this.diff = null;
    this.diffKey = null;
    await this.#refreshCompare(true);
  }

  async chooseDoc(id: string): Promise<void> {
    if (this.scope !== 'project' || this.docId === id) return;
    this.docId = id;
    await this.#compare(true);
  }

  async setGranularity(g: DiffGranularity): Promise<void> {
    if (g === this.granularity) return;
    this.granularity = g;
    await this.#compare(false);
  }

  setLayout(layout: CompareLayout): void {
    this.layout = layout;
  }

  toggleFold(key: string): void {
    if (this.openFolds.has(key)) this.openFolds.delete(key);
    else this.openFolds.add(key);
  }

  async #refreshCompare(fresh: boolean): Promise<void> {
    const pair = this.comparePair;
    if (!pair) return;
    const selId = this.selectedId;
    const targetId = this.compareToId;
    const token = ++this.#compareToken;
    if (this.scope === 'project') {
      if (!pair.newer) await editorSession.flushAll();
      if (token !== this.#compareToken) return;
      try {
        const changes = await ipc.historyChanges(pair.older.id, pair.newer?.id ?? null);
        if (token !== this.#compareToken || this.selectedId !== selId || this.compareToId !== targetId) return;
        this.changes = changes;
        if (!this.docId || !changes.some((c) => c.id === this.docId)) this.docId = changes[0]?.id ?? null;
      } catch (e) {
        if (token === this.#compareToken) {
          this.changes = null;
          this.diff = null;
          this.diffKey = null;
          ui.report(e);
        }
        return;
      }
    }
    if (token !== this.#compareToken) return;
    await this.#compare(fresh);
  }

  async #compare(fresh: boolean): Promise<void> {
    const pair = this.comparePair;
    const doc = this.compareDoc;
    const token = ++this.#compareToken;
    if (!pair || !doc) {
      this.diff = null;
      this.diffKey = null;
      return;
    }
    if (!pair.newer && editorSession.isOpen(doc)) await editorSession.flush(doc);
    if (token !== this.#compareToken) return;
    try {
      const diff = await ipc.historyCompare(doc, pair.older.id, pair.newer?.id ?? null, this.granularity);
      if (token !== this.#compareToken) return;
      this.diff = diff;
      if (fresh || this.diffKey === null) this.diffKey = `${pair.older.id}:${pair.newer?.id ?? 'now'}:${doc}`;
    } catch (e) {
      if (token === this.#compareToken) {
        this.diff = null;
        this.diffKey = null;
        ui.report(e);
      }
    }
  }

  async restore(): Promise<boolean> {
    const v = this.selected;
    if (!v || this.busy) return false;
    const id = this.scope === 'scene' ? this.sceneId : null;
    if (id && v.absent) return false;
    this.busy = true;
    try {
      return await editorSession.rewriting(async () => {
        if (Object.values(editorSession.docs).some((d) => d.dirty && !d.orphan && d.error)) {
          ui.toast(t('history.restoreUnsaved'), 'error', { key: 'restore' });
          return false;
        }
        let res;
        try {
          if (id === null && !(await flushStyle())) {
            ui.toast(t('history.restoreUnsaved'), 'error', { key: 'restore' });
            return false;
          }
          res = await ipc.historyRestore(id, v.id);
        } catch (e) {
          ui.report(e);
          return false;
        }
        await editorSession.applyChanges(res.changed);
        binder.setTree(res.tree);
        if (id === null) await afterProjectRestore();
        this.confirming = false;
        ui.toast(t('history.restoredToast', { label: versionLabel(v) }), 'info', { ms: 0 });
        await this.load();
        return true;
      });
    } finally {
      this.busy = false;
    }
  }

  clearSelection(): void {
    this.#clearSelection();
  }

  #clearSelection(): void {
    this.selectedId = null;
    this.compareToId = null;
    this.diff = null;
    this.diffKey = null;
    this.changes = null;
    this.docId = null;
    this.confirming = false;
    this.#compareToken++;
  }

  reset(): void {
    this.#epoch++;
    this.#token++;
    this.#clearSelection();
    this.tab = 'versions';
    this.scopeChoice = 'scene';
    this.versions = [];
    this.loadedKey = null;
    this.loading = false;
    this.failed = false;
    this.trouble = null;
    this.openFolds.clear();
    this.layout = 'inline';
    this.granularity = 'word';
    this.busy = false;
    this.range = 30;
    this.enabled = null;
    this.onlineBack = null;
  }
}

export const history = new HistoryStore();
