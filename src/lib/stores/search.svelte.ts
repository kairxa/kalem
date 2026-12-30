import { t } from '../i18n';
import { ipc, KalemError, type HitRef, type SearchHit, type SearchQuery, type SearchResults, type SearchScope, type TextScope, type Version } from '../ipc';
import { binder } from './binder.svelte';
import { collections } from './collections.svelte';
import { editorSession } from './editorSession.svelte';
import { afterProjectRestore } from './projectRestore';
import { flushStyle } from './sketchFlush';
import { formatNumber } from './stats.svelte';
import { ui } from './ui.svelte';
import { later } from '../timers';

export const SEARCH_DEBOUNCE_MS = 250;
const CONTEXT_MAX = 40;

export function clipBefore(text: string): string {
  if ([...text].length < CONTEXT_MAX) return text;
  const i = text.search(/\s/);
  return i >= 0 && i < text.length - 1 ? `…${text.slice(i + 1)}` : `…${text}`;
}

export function clipAfter(text: string): string {
  if ([...text].length < CONTEXT_MAX) return text;
  const i = text.search(/\s\S*$/);
  return i > 0 ? `${text.slice(0, i)}…` : `${text}…`;
}

type ScopeValue = string;

class SearchStore {
  open = $state(false);
  text = $state('');
  replacement = $state('');
  regex = $state(false);
  matchCase = $state(false);
  wholeWord = $state(false);
  scope = $state<ScopeValue>('manuscript');
  alsoTitle = $state(false);
  alsoSynopsis = $state(false);
  results = $state.raw<SearchResults | null>(null);
  error = $state<string | null>(null);
  searching = $state(false);
  confirming = $state(false);
  busy = $state(false);
  replaceMode = $state(false);
  undo = $state.raw<{ checkpoint: Version; version: Version | null } | null>(null);
  replaced = $state(0);
  #timer: (() => void) | null = null;
  #token = 0;
  #refreshing = false;
  #dirty = false;

  focusSeq = $state(0);
  jumpToken = $state(0);

  beginJump(): number {
    return ++this.jumpToken;
  }

  isJumpCurrent(token: number): boolean {
    return token === this.jumpToken;
  }

  invalidateJump(): void {
    this.jumpToken++;
  }

  show(forceRefresh = false): void {
    const wasOpen = this.open;
    this.open = true;
    this.focusSeq++;
    if ((!wasOpen || forceRefresh || this.#dirty) && this.text && !this.busy) {
      this.#dirty = false;
      this.confirming = false;
      this.results = null;
      void this.run();
    }
  }

  hide(): void {
    this.open = false;
    this.confirming = false;
    this.undo = null;
    this.replaced = 0;
  }

  onCommitted(version: Version): void {
    const u = this.undo;
    if (u && version.id !== u.checkpoint.id && version.id !== u.version?.id) {
      this.undo = null;
      this.replaced = 0;
    }
  }

  onSaved(_id: string): void {
    if (!this.open) {
      this.#dirty = true;
      return;
    }
    if (!this.busy && !this.#refreshing && this.text) this.schedule();
  }

  get query(): SearchQuery {
    const fields: TextScope[] = [];
    if (this.alsoTitle) fields.push('title');
    if (this.alsoSynopsis) fields.push('synopsis');
    if (fields.length) fields.push('body');
    return { text: this.text, regex: this.regex, case: this.matchCase, whole_word: this.wholeWord, fields, scope: this.scopeOf(this.scope) };
  }

  scopeOf(value: ScopeValue): SearchScope {
    if (value.startsWith('folder:')) return { kind: 'folders', ids: [value.slice(7)] };
    if (value.startsWith('collection:')) return { kind: 'collection', id: value.slice(11) };
    return { kind: 'manuscript' };
  }

  get validScope(): boolean {
    if (this.scope.startsWith('folder:')) {
      const at = binder.find(this.scope.slice(7));
      return !!at && !at.inTrash;
    }
    if (this.scope.startsWith('collection:')) return !!collections.find(this.scope.slice(11));
    return true;
  }

  get total(): number {
    return this.results?.total ?? 0;
  }

  get scenes(): number {
    return this.results?.docs.length ?? 0;
  }

  get summary(): string {
    if (!this.results) return '';
    if (!this.total) return t('search.none');
    const matches = this.total === 1 ? t('search.match1') : t('search.matches', { n: formatNumber(this.total) });
    const scenes = this.scenes === 1 ? t('search.scene1') : t('search.scenes', { n: formatNumber(this.scenes) });
    return t(this.results.truncated ? 'search.summaryTruncated' : 'search.summary', { matches, scenes });
  }

  schedule(): void {
    this.confirming = false;
    this.invalidateJump();
    this.#timer?.();
    this.#timer = later('search.debounce', SEARCH_DEBOUNCE_MS, () => {
      this.#timer = null;
      void this.run();
    });
  }

  async run(): Promise<void> {
    this.invalidateJump();
    await this.#run();
  }

  async #run(): Promise<void> {
    this.#timer?.();
    this.#timer = null;
    const token = ++this.#token;
    if (!this.validScope) this.scope = 'manuscript';
    const query = this.query;
    const replacement = this.replacement;
    if (!query.text) {
      this.results = null;
      this.error = null;
      this.searching = false;
      this.invalidateJump();
      editorSession.clearSearchSelection();
      return;
    }
    this.#dirty = false;
    this.searching = true;
    try {
      if (query.regex) {
        const problem = await ipc.regexCheck(query.text);
        if (token !== this.#token) return;
        if (problem !== null) {
          this.error = problem;
          this.results = null;
          this.invalidateJump();
          editorSession.clearSearchSelection();
          return;
        }
      }
      await editorSession.flushAll();
      if (token !== this.#token) return;
      const results = this.replaceMode ? await ipc.replacePreview(query, replacement) : await ipc.search(query);
      if (token !== this.#token) return;
      this.error = null;
      this.results = results;
    } catch (e) {
      if (token !== this.#token) return;
      if (e instanceof KalemError && e.kind === 'invalid') {
        this.error = e.message;
        this.invalidateJump();
        editorSession.clearSearchSelection();
      } else if (e instanceof KalemError && e.kind === 'not_found') this.scope = 'manuscript';
      else ui.report(e);
      this.results = null;
    } finally {
      if (token === this.#token) this.searching = false;
    }
  }

  async replace(hits: HitRef[] | null): Promise<boolean> {
    if (!this.text || this.busy || this.searching || this.error) return false;
    this.busy = true;
    this.confirming = false;
    try {
      const res = await editorSession.rewriting(async () => {
        const res = await ipc.replaceApply(this.query, this.replacement, hits);
        await editorSession.applyChanges(res.changed);
        binder.setTree(res.tree);
        return res;
      });
      if (res.replaced) {
        const checkpoint = res.checkpoint ?? (await versionBefore(res.version));
        this.undo = checkpoint ? { checkpoint, version: res.version } : null;
        this.replaced = res.replaced;
      }
      if (res.skipped) ui.toast(t(res.skipped === 1 ? 'search.skipped1' : 'search.skipped', { n: formatNumber(res.skipped) }), 'info', { key: 'search-skipped' });
      if (res.skipped_ruby_boundary) {
        ui.toast(
          t(res.skipped_ruby_boundary === 1 ? 'furigana.replaceSkipped1' : 'furigana.replaceSkipped', {
            n: formatNumber(res.skipped_ruby_boundary),
          }),
          'warn',
          { key: 'search-ruby-skipped' },
        );
      }
      await this.run();
      return res.replaced > 0;
    } catch (e) {
      ui.report(e);
      return false;
    } finally {
      this.busy = false;
    }
  }

  async undoReplace(): Promise<boolean> {
    const undo = this.undo;
    if (!undo || this.busy) return false;
    this.busy = true;
    try {
      return await editorSession.rewriting(async () => {
        if (!(await flushStyle())) {
          ui.toast(t('history.restoreUnsaved'), 'error', { key: 'restore' });
          return false;
        }
        const status = await ipc.historyStatus();
        if (!undo.version || status.last?.id !== undo.version.id || status.pending) {
          this.undo = null;
          this.replaced = 0;
          ui.toast(t('search.undoGone'), 'info', { key: 'search-undo' });
          return false;
        }
        const res = await ipc.historyRestore(null, undo.checkpoint.id);
        await editorSession.applyChanges(res.changed);
        binder.setTree(res.tree);
        await afterProjectRestore();
        this.undo = null;
        this.replaced = 0;
        ui.toast(t('search.undone'), 'info', { key: 'search-undo' });
        await this.run();
        return true;
      });
    } catch (e) {
      ui.report(e);
      return false;
    } finally {
      this.busy = false;
    }
  }

  async fresh(docId: string, hit: SearchHit, jumpToken?: number): Promise<SearchHit | null> {
    if (!editorSession.docs[docId]?.dirty) return hit;
    const before = this.results?.docs.find((d) => d.id === docId)?.hits ?? [];
    const i = before.findIndex((h) => h.field === hit.field && h.start === hit.start && h.end === hit.end);
    this.#refreshing = true;
    try {
      await editorSession.flush(docId);
    } finally {
      this.#refreshing = false;
    }
    if (jumpToken !== undefined && jumpToken !== this.jumpToken) return null;
    await this.#run();
    if (jumpToken !== undefined && jumpToken !== this.jumpToken) return null;
    const now = this.results?.docs.find((d) => d.id === docId)?.hits ?? [];
    return now[Math.max(0, i)] ?? null;
  }

  reset(): void {
    this.#timer?.();
    this.#timer = null;
    this.#token++;
    this.#refreshing = false;
    this.#dirty = false;
    this.invalidateJump();
    this.open = false;
    this.text = '';
    this.replacement = '';
    this.regex = false;
    this.matchCase = false;
    this.wholeWord = false;
    this.scope = 'manuscript';
    this.alsoTitle = false;
    this.alsoSynopsis = false;
    this.results = null;
    this.error = null;
    this.searching = false;
    this.confirming = false;
    this.busy = false;
    this.replaceMode = false;
    this.undo = null;
    this.replaced = 0;
  }
}

async function versionBefore(version: Version | null): Promise<Version | null> {
  if (!version) return null;
  const list = await ipc.historyList(null);
  const i = list.findIndex((v) => v.id === version.id);
  return i >= 0 ? (list[i + 1] ?? null) : null;
}

export const search = new SearchStore();
