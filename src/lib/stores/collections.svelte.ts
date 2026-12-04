import { ipc, type Collection, type CollectionKind, type Ink, type SmartQuery } from '../ipc';
import { t } from '../i18n';
import { ui } from './ui.svelte';

export const EVAL_MS = 300;

export const EMPTY_QUERY: SmartQuery = { text: null, regex: false, case: false, scope: [], filters: {} };

class CollectionsStore {
  list = $state.raw<Collection[]>([]);
  shownId = $state<string | null>(null);
  ids = $state.raw<string[]>([]);
  error = $state<string | null>(null);
  errorKind = $state<string | null>(null);
  editing = $state.raw<Collection | null>(null);
  renamingId = $state<string | null>(null);
  #timer: ReturnType<typeof setTimeout> | null = null;
  #token = 0;

  find(id: string | null | undefined): Collection | null {
    return (id && this.list.find((c) => c.id === id)) || null;
  }

  get shown(): Collection | null {
    return this.find(this.shownId);
  }

  async load(): Promise<void> {
    try {
      this.list = await ipc.collectionsList();
    } catch (e) {
      console.warn('[kalem] collections unavailable', e);
      this.list = [];
    }
    this.refreshSoon();
  }

  reset(): void {
    this.#cancel();
    this.#token++;
    this.list = [];
    this.shownId = null;
    this.ids = [];
    this.error = null;
    this.errorKind = null;
    this.editing = null;
    this.renamingId = null;
  }

  openEditor(collection?: Collection): void {
    this.editing = collection ?? {
      id: '',
      name: t('collections.untitledSmart'),
      kind: 'smart',
      color: 'fuji',
      items: [],
      query: structuredClone(EMPTY_QUERY),
    };
  }

  closeEditor(): void {
    this.editing = null;
  }

  replace(list: Collection[]): void {
    this.list = list;
    this.refreshSoon();
  }

  show(id: string | null): Promise<void> {
    if (id !== this.shownId) {
      this.shownId = id;
      this.ids = [];
      this.error = null;
      this.errorKind = null;
    }
    return this.evaluate();
  }

  refreshSoon(): void {
    if (!this.shownId) return;
    this.#cancel();
    this.#timer = setTimeout(() => void this.evaluate(), EVAL_MS);
  }

  async evaluate(): Promise<void> {
    this.#cancel();
    const id = this.shownId;
    const token = ++this.#token;
    if (!id || !this.find(id)) {
      this.ids = [];
      return;
    }
    try {
      const ids = await ipc.collectionEval(id);
      if (token !== this.#token) return;
      this.ids = ids;
      this.error = null;
      this.errorKind = null;
    } catch (e) {
      if (token !== this.#token) return;
      this.ids = [];
      this.error = e instanceof Error ? e.message : String(e);
      this.errorKind = e && typeof e === 'object' && 'kind' in e ? String((e as { kind: unknown }).kind) : null;
      console.warn('[kalem] collection_eval failed', e);
    }
  }

  async saveOrThrow(collection: Collection): Promise<string> {
    const res = await ipc.collectionSave(collection);
    this.list = res.collections;
    if (res.id === this.shownId) await this.evaluate();
    return res.id;
  }

  async save(collection: Collection): Promise<string | null> {
    try {
      return await this.saveOrThrow(collection);
    } catch (e) {
      ui.report(e);
      return null;
    }
  }

  create(kind: CollectionKind, query: SmartQuery = EMPTY_QUERY): Promise<string | null> {
    const name = t(kind === 'smart' ? 'collections.untitledSmart' : 'collections.untitled');
    return this.save({ id: '', name, kind, color: 'fuji', items: [], query: kind === 'smart' ? query : null });
  }

  async rename(id: string, name: string): Promise<void> {
    const c = this.find(id);
    const clean = name.trim();
    if (c && clean && clean !== c.name) await this.save({ ...c, name: clean });
  }

  async setColor(id: string, color: Ink): Promise<void> {
    const c = this.find(id);
    if (c && c.color !== color) await this.save({ ...c, color });
  }

  async setItems(id: string, items: string[]): Promise<boolean> {
    const c = this.find(id);
    if (!c || c.kind !== 'manual') return false;
    return (await this.save({ ...c, items })) !== null;
  }

  has(id: string, nodeId: string): boolean {
    return !!this.find(id)?.items.includes(nodeId);
  }

  toggleMember(id: string, nodeId: string): Promise<boolean> {
    const c = this.find(id);
    if (!c || c.kind !== 'manual') return Promise.resolve(false);
    const items = c.items.includes(nodeId) ? c.items.filter((x) => x !== nodeId) : [...c.items, nodeId];
    return this.setItems(id, items);
  }

  async remove(id: string): Promise<void> {
    try {
      this.list = await ipc.collectionDelete(id);
    } catch (e) {
      ui.report(e);
      return;
    }
    if (this.shownId === id) await this.show(null);
  }

  #cancel(): void {
    if (this.#timer) clearTimeout(this.#timer);
    this.#timer = null;
  }
}

export const collections = new CollectionsStore();
