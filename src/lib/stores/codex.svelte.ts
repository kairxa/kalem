import { buildMatcher } from '../codex/matcher';
import { buildPatterns } from '../codex/patterns';
import { codexExtension, type CodexData, type CodexHoverRender, type CodexMarkEntry } from '../editor/extensions/codex';
import { setCodexExtension, withCodex } from '../editor/setup';
import { t } from '../i18n';
import { ipc, type Alias, type CodexEntry, type CodexKindDef, type CodexPatch, type CodexPattern, type FamilyRelation, type GeneratedName, type JsonValue, type Mention } from '../ipc';
import { BUILTIN_ICON, BUILTIN_INK, BUILTIN_KINDS, CUSTOM_ICON, DEFAULT_INK, compareKinds, customId, entryKey, isBuiltin, keyOf, pairOf, type BuiltinKind, type CodexInk, type KindKey } from '../codex/kinds';
import { binder } from './binder.svelte';
import { collections } from './collections.svelte';
import { editorSession } from './editorSession.svelte';
import { ui } from './ui.svelte';
import { later } from '../timers';

export const KIND_ICON = BUILTIN_ICON;
export const MENTIONS_MS = 150;

export const inkOf = (e: Pick<CodexEntry, 'kind' | 'tint'> & { custom_kind?: string | null }): CodexInk => e.tint ?? codex.inkFor(entryKey(e));

export function sortEntries(list: readonly CodexEntry[], kinds: readonly CodexKindDef[] = codex.kinds): CodexEntry[] {
  const cmp = (a: string, b: string) => (a < b ? -1 : a > b ? 1 : 0);
  const rank = new Map<string, number>();
  BUILTIN_KINDS.forEach((k, i) => rank.set(k, i));
  kinds.forEach((k, i) => {
    const key = keyOf('custom', k.id);
    if (!rank.has(key)) rank.set(key, BUILTIN_KINDS.length + i);
  });
  const decorated = list.map((e) => {
    const key = entryKey(e);
    return { e, key, r: rank.get(key) ?? Number.MAX_SAFE_INTEGER, low: e.title.toLowerCase() };
  });
  decorated.sort((a, b) => a.r - b.r || cmp(a.key, b.key) || cmp(a.low, b.low) || cmp(a.e.title, b.e.title) || cmp(a.e.id, b.e.id));
  return decorated.map((d) => d.e);
}

const GROUP_KEY = { character: 'codex.characters', place: 'codex.places', item: 'codex.items', lore: 'codex.lore' } as const;

export function foldName(s: string): string {
  return s
    .normalize('NFD')
    .replace(/̄/g, '')
    .normalize('NFC')
    .trim()
    .replace(/\s+/g, ' ')
    .toLowerCase();
}

class CodexStore {
  entries = $state.raw<CodexEntry[]>([]);
  patterns = $state.raw<CodexPattern[]>([]);
  renamingId = $state<string | null>(null);
  filter = $state<KindKey | null>(null);
  #listed = $state.raw<CodexKindDef[]>([]);

  #kinds = $derived.by<CodexKindDef[]>(() => {
    const seen = new Set(this.#listed.map((k) => k.id));
    const adopted: string[] = [];
    for (const e of this.entries) {
      if (e.kind === 'custom' && e.custom_kind && !seen.has(e.custom_kind)) {
        seen.add(e.custom_kind);
        adopted.push(e.custom_kind);
      }
    }
    if (!adopted.length) return this.#listed;
    adopted.sort();
    return [...this.#listed, ...adopted.map((id) => ({ id, name: id, color: DEFAULT_INK, listed: false }))];
  });

  #kindMap = $derived(new Map(this.#kinds.map((k) => [k.id, k])));
  #byId = $derived(new Map(this.entries.map((e) => [e.id, e])));
  #byKind = $derived.by(() => {
    const map = new Map<KindKey, CodexEntry[]>();
    for (const e of this.entries) {
      const k = entryKey(e);
      let bucket = map.get(k);
      if (!bucket) {
        bucket = [];
        map.set(k, bucket);
      }
      bucket.push(e);
    }
    return map;
  });

  get kinds(): readonly CodexKindDef[] {
    return this.#kinds;
  }

  set kinds(all: CodexKindDef[]) {
    const listed = all.filter((k) => k.listed);
    const recolour =
      listed.length !== this.#listed.length ||
      listed.some((k, i) => k.id !== this.#listed[i]?.id || k.color !== this.#listed[i]?.color);
    this.#listed = listed;
    if (recolour) this.#apply();
  }
  mentions = $state.raw<Record<string, Mention[]>>({});
  #hover: CodexHoverRender | undefined;
  #matcherPatterns: readonly CodexPattern[] | null = null;
  #matcher = buildMatcher([]);
  #patternsToken = 0;
  #mentionsFetching = new Map<string, Promise<void>>();
  #mentionsStale = new Set<string>();
  #mentionsTimer: (() => void) | null = null;
  #epoch = 0;

  find(id: string | null | undefined): CodexEntry | null {
    return (id && this.#byId.get(id)) || null;
  }

  isEntry(id: string | null | undefined): boolean {
    return !!id && this.#byId.has(id);
  }

  ofKind(key: KindKey): readonly CodexEntry[] {
    return this.#byKind.get(key) ?? [];
  }

  def(key: KindKey): CodexKindDef | null {
    const id = customId(key);
    return id === null ? null : (this.#kindMap.get(id) ?? null);
  }

  allKeys(): KindKey[] {
    const keys: KindKey[] = [...BUILTIN_KINDS, ...this.kinds.map((k) => keyOf('custom', k.id))];
    for (const e of this.entries) if (!keys.includes(entryKey(e))) keys.push(entryKey(e));
    return keys.sort((a, b) => compareKinds(a, b, this.kinds));
  }

  inkFor(key: KindKey): CodexInk {
    return isBuiltin(key) ? BUILTIN_INK[key] : (this.def(key)?.color ?? DEFAULT_INK);
  }

  labelFor(key: KindKey): string {
    return isBuiltin(key) ? t(`codex.kind.${key}`) : (this.def(key)?.name ?? customId(key) ?? key);
  }

  groupFor(key: KindKey): string {
    return isBuiltin(key) ? t(GROUP_KEY[key]) : this.labelFor(key);
  }

  iconFor(key: KindKey): (typeof BUILTIN_ICON)[BuiltinKind] | typeof CUSTOM_ICON {
    return isBuiltin(key) ? BUILTIN_ICON[key] : CUSTOM_ICON;
  }

  refText(value: string): string {
    const e = this.find(value.trim());
    return e ? e.title : value;
  }

  reveal(key: KindKey): void {
    if (this.filter && this.filter !== key) this.filter = null;
  }

  clash(name: string): CodexEntry | null {
    const want = foldName(name);
    if (!want) return null;
    return this.entries.find((e) => foldName(e.title) === want || e.aliases.some((a) => !a.disabled && foldName(a.text) === want)) ?? null;
  }

  setHover(render: CodexHoverRender): void {
    this.#hover = render;
    this.#apply();
  }

  async load(): Promise<void> {
    const epoch = this.#epoch;
    try {
      const list = await ipc.codexList();
      if (epoch !== this.#epoch) return;
      this.#setEntries(list);
    } catch (e) {
      console.warn('[kalem] codex unavailable', e);
    }
  }

  reset(): void {
    this.#epoch++;
    this.#patternsToken++;
    this.entries = [];
    this.patterns = [];
    this.#built = null;
    this.renamingId = null;
    this.filter = null;
    this.mentions = {};
    this.#mentionsFetching.clear();
    this.#mentionsStale.clear();
    this.#mentionsTimer?.();
    this.#mentionsTimer = null;
    this.#apply();
  }

  refresh(): Promise<void> {
    return this.load();
  }

  replace(list: CodexEntry[]): void {
    const sorted = sortEntries(list);
    if (JSON.stringify(sorted) === JSON.stringify(this.entries)) return this.#reviveOpen();
    this.#setEntries(sorted, true);
  }

  #live(epoch: number): boolean {
    return epoch === this.#epoch;
  }

  #report(epoch: number, e: unknown): void {
    if (this.#live(epoch)) ui.report(e);
  }

  async create(key: KindKey, title: string, aliases: Alias[] = [], template: string | null = null): Promise<string | null> {
    const epoch = this.#epoch;
    try {
      const { kind, custom_kind } = pairOf(key);
      const res = await ipc.codexCreate(kind, custom_kind, title, aliases, template);
      if (!this.#live(epoch)) return null;
      this.reveal(key);
      this.#setEntries(res.entries);
      return res.id;
    } catch (e) {
      this.#report(epoch, e);
      return null;
    }
  }

  async fromName(name: GeneratedName): Promise<string | null> {
    const epoch = this.#epoch;
    try {
      const res = await ipc.codexFromName(name);
      if (!this.#live(epoch)) return null;
      this.reveal('character');
      this.#setEntries(res.entries);
      return res.id;
    } catch (e) {
      this.#report(epoch, e);
      return null;
    }
  }

  adopt(list: readonly CodexEntry[]): void {
    this.reveal('character');
    this.#setEntries(list);
  }

  async familyLink(fromId: string, relation: FamilyRelation, ofId: string): Promise<boolean> {
    const epoch = this.#epoch;
    try {
      const list = await ipc.codexFamilyLink(fromId, relation, ofId);
      if (!this.#live(epoch)) return false;
      this.#setEntries(list);
      return true;
    } catch (e) {
      this.#report(epoch, e);
      return false;
    }
  }

  async familyUnlink(aId: string, bId: string, relation?: FamilyRelation | null): Promise<boolean> {
    const epoch = this.#epoch;
    try {
      const list = await ipc.codexFamilyUnlink(aId, bId, relation ?? null);
      if (!this.#live(epoch)) return false;
      this.#setEntries(list);
      return true;
    } catch (e) {
      this.#report(epoch, e);
      return false;
    }
  }

  async set(id: string, patch: CodexPatch): Promise<boolean> {
    const epoch = this.#epoch;
    try {
      const entry = await ipc.codexSet(id, patch);
      if (!this.#live(epoch)) return false;
      if (patch.kind) this.reveal(keyOf(patch.kind, patch.custom_kind));
      this.#setEntries(this.entries.map((e) => (e.id === id ? entry : e)));
      return true;
    } catch (e) {
      this.#report(epoch, e);
      return false;
    }
  }

  async rename(id: string, title: string): Promise<void> {
    this.renamingId = null;
    const entry = this.find(id);
    const clean = title.replace(/\s*\n\s*/g, ' ').trim();
    if (!entry || !clean || clean === entry.title) return;
    const epoch = this.#epoch;
    let tree;
    try {
      tree = await ipc.nodeRename(id, clean);
    } catch (e) {
      this.#report(epoch, e);
      return;
    }
    if (!this.#live(epoch)) return;
    binder.setTree(tree);
    this.#setEntries(this.entries.map((e) => (e.id === id ? { ...e, title: clean } : e)));
    void this.refresh();
  }

  async setField(id: string, key: string, value: JsonValue | null): Promise<boolean> {
    const epoch = this.#epoch;
    try {
      const meta = await ipc.docSetMeta(id, { meta: { [key]: value } });
      if (!this.#live(epoch)) return false;
      this.#setEntries(this.entries.map((e) => (e.id === id ? { ...e, meta: { ...meta.meta } } : e)));
      return true;
    } catch (e) {
      this.#report(epoch, e);
      return false;
    }
  }

  async trash(id: string): Promise<boolean> {
    const entry = this.find(id);
    if (!entry) return false;
    const epoch = this.#epoch;
    const open = editorSession.isOpen(id) ? [id] : [];
    const unsafe = await editorSession.secure(open);
    if (!this.#live(epoch)) return false;
    if (unsafe.length) {
      ui.toast(t('toast.trashRefused', { title: entry.title }), 'error', { key: `trash:${id}` });
      return false;
    }
    let tree;
    try {
      tree = await ipc.nodeTrash(id);
    } catch (e) {
      this.#report(epoch, e);
      return false;
    }
    if (!this.#live(epoch)) return false;
    binder.setTree(tree);
    if (editorSession.isOpen(id)) {
      await editorSession.secure([id]);
      if (!this.#live(epoch)) return true;
      editorSession.close(id);
    }
    this.#setEntries(this.entries.filter((e) => e.id !== id));
    void this.refresh();
    return true;
  }

  async saveTemplate(id: string, title: string): Promise<boolean> {
    const epoch = this.#epoch;
    try {
      await editorSession.flush(id);
      if (!this.#live(epoch)) return false;
      await ipc.templateSave(id, title);
      if (!this.#live(epoch)) return false;
      ui.toast(t('codex.templateSaved', { title }));
      return true;
    } catch (e) {
      this.#report(epoch, e);
      return false;
    }
  }

  ensureMentions(id: string): Promise<void> {
    if (id in this.mentions && !this.#mentionsStale.has(id)) return Promise.resolve();
    return this.#fetchMentions(id);
  }

  onMentionsUpdated(ids: readonly string[]): void {
    let any = false;
    for (const id of ids) {
      if (!(id in this.mentions) && !this.#mentionsFetching.has(id)) continue;
      this.#mentionsStale.add(id);
      any = true;
    }
    collections.refreshSoon();
    if (!any) return;
    this.#mentionsTimer?.();
    this.#mentionsTimer = later('codex.mentions', MENTIONS_MS, () => {
      this.#mentionsTimer = null;
      for (const id of [...this.#mentionsStale]) void this.#fetchMentions(id);
    });
  }

  #fetchMentions(id: string): Promise<void> {
    const running = this.#mentionsFetching.get(id);
    if (running) return running;
    const epoch = this.#epoch;
    this.#mentionsStale.delete(id);
    const run = ipc
      .mentions(id)
      .then(
        (list) => {
          if (epoch === this.#epoch) this.mentions = { ...this.mentions, [id]: list };
        },
        (e) => console.warn('[kalem] mentions', id, e),
      )
      .finally(() => {
        if (this.#mentionsFetching.get(id) === run) this.#mentionsFetching.delete(id);
      });
    this.#mentionsFetching.set(id, run);
    return run;
  }

  #setEntries(list: readonly CodexEntry[], presorted = false): void {
    this.entries = presorted ? [...list] : sortEntries(list);
    for (const e of this.entries) if (editorSession.isOpen(e.id)) editorSession.setTitle(e.id, e.title);
    this.#reviveOpen();
    if (this.renamingId && !this.find(this.renamingId)) this.renamingId = null;
    const built = buildPatterns(this.entries);
    const builtJson = JSON.stringify(built);
    const same = this.#built !== null && builtJson === this.#built;
    this.#built = builtJson;
    if (!same) this.patterns = built;
    this.#apply();
    if (!same) void this.#confirmPatterns();
  }

  #built: string | null = null;

  #reviveOpen(): void {
    for (const e of this.entries) if (editorSession.isOpen(e.id)) editorSession.revive(e.id);
  }

  async #confirmPatterns(): Promise<void> {
    const token = ++this.#patternsToken;
    if (!this.entries.length) return;
    let list: CodexPattern[];
    try {
      list = await ipc.codexPatterns();
    } catch (e) {
      console.warn('[kalem] codex_patterns', e);
      return;
    }
    if (token !== this.#patternsToken) return;
    if (JSON.stringify(list) === JSON.stringify(this.patterns)) return;
    this.patterns = list;
    this.#apply();
  }

  #apply(): void {
    if (this.#matcherPatterns !== this.patterns) {
      this.#matcher = buildMatcher(this.patterns);
      this.#matcherPatterns = this.patterns;
    }
    const entries = new Map<string, CodexMarkEntry>(this.entries.map((e) => [e.id, { id: e.id, kind: e.kind, ink: inkOf(e) }]));
    const data: CodexData = { matcher: this.#matcher, entries, hover: this.#hover };
    setCodexExtension(codexExtension(data));
    editorSession.updateCached(withCodex);
  }
}

export const codex = new CodexStore();
