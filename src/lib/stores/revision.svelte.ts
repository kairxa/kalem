import { untrack } from 'svelte';
import type { EditorState, Extension } from '@codemirror/state';
import type { ViewUpdate } from '@codemirror/view';
import { imageDocId } from '../editor/extensions/images';
import { NO_REVISION, revisionField, revisionLayer, setRevisionMarks } from '../editor/extensions/revision';
import { isComposing } from '../editor/ime';
import { setRevisionMode } from '../editor/setup';
import { onViewUpdate } from '../editor/viewUpdates';
import { t } from '../i18n';
import { ipc, type Diff, type DiffGranularity, type RevisionStatus } from '../ipc';
import { binder } from './binder.svelte';
import { editorSession } from './editorSession.svelte';
import { history } from './history.svelte';
import type { CompareLayout } from './history.svelte';
import { settings } from './settings.svelte';
import { ui } from './ui.svelte';

export const MARKS_MS = 400;
const APPLY_MEASURE = 'kalem:revision-apply';

const NONE: RevisionStatus = { rounds: [], current: null };

interface RevisionCompare {
  id: string;
  round: number;
  diff: Diff;
  granularity: DiffGranularity;
  layout: CompareLayout;
}

class RevisionStore {
  status = $state.raw<RevisionStatus>(NONE);
  compare = $state.raw<RevisionCompare | null>(null);
  busy = $state(false);
  #timer: ReturnType<typeof setTimeout> | null = null;
  #afterCompose = false;
  #seq = new Map<string, number>();
  #shownKey = '';
  #epoch = 0;
  #compareToken = 0;
  #settledGranularity: DiffGranularity = 'word';

  #installed = false;

  install(): void {
    if (this.#installed) return;
    this.#installed = true;
    setRevisionMode((state) => this.layerFor(state));
    editorSession.onShow((id) => this.shown(id));
    onViewUpdate((u) => this.#onUpdate(u));
  }

  get current(): number | null {
    return this.status.current;
  }

  colourable(id: string | null | undefined): boolean {
    if (!id) return false;
    const at = untrack(() => binder.find(id));
    return !!at && at.node.kind === 'doc' && !at.inTrash;
  }

  layerFor(state: EditorState): Extension {
    const n = untrack(() => (settings.revisionMarks ? this.status.current : null));
    if (n === null || !this.colourable(state.facet(imageDocId))) return NO_REVISION;
    return revisionLayer(n);
  }

  async load(): Promise<void> {
    this.install();
    const epoch = this.#epoch;
    try {
      const status = await ipc.revisionStatus();
      if (epoch === this.#epoch) this.replace(status);
    } catch (e) {
      console.warn('[kalem] revision_status', e);
    }
  }

  replace(status: RevisionStatus): void {
    this.install();
    this.status = status;
    this.refresh();
  }

  refresh(): void {
    setRevisionMode((state) => this.layerFor(state));
    this.#shownKey = '';
    const id = editorSession.activeId;
    if (id) this.shown(id);
  }

  sync(): void {
    setRevisionMode((state) => this.layerFor(state));
    const id = editorSession.activeId;
    if (id) this.shown(id);
  }

  shown(id: string): void {
    const on = untrack(() => settings.revisionMarks) && this.status.current !== null && this.colourable(id);
    const key = on ? `${id}|${this.status.current}` : '';
    if (key === this.#shownKey) return;
    this.#shownKey = key;
    this.#clear();
    if (on) void this.#fetch(id);
  }

  #onUpdate(u: ViewUpdate): void {
    if (u.view !== editorSession.view) return;
    const id = editorSession.activeId;
    if (!id || !u.state.field(revisionField, false)) return;
    if (u.docChanged) {
      if (isComposing(u.view)) {
        this.#clear();
        this.#afterCompose = true;
        return;
      }
      this.#schedule(id);
    } else if (this.#afterCompose && !isComposing(u.view)) {
      this.#afterCompose = false;
      this.#schedule(id);
    }
  }

  #schedule(id: string): void {
    this.#clear();
    this.#timer = setTimeout(() => {
      this.#timer = null;
      const view = editorSession.view;
      if (view && isComposing(view)) {
        this.#afterCompose = true;
        return;
      }
      void this.#fetch(id);
    }, MARKS_MS);
  }

  #clear(): void {
    if (this.#timer) clearTimeout(this.#timer);
    this.#timer = null;
  }

  async #fetch(id: string): Promise<void> {
    const state = editorSession.stateOf(id);
    if (!state?.field(revisionField, false)) return;
    const body = state.sliceDoc();
    const seq = (this.#seq.get(id) ?? 0) + 1;
    this.#seq.set(id, seq);
    const epoch = this.#epoch;
    let res;
    try {
      res = await ipc.revisionMarks(id, body);
    } catch (e) {
      console.warn('[kalem] revision_marks', id, e);
      return;
    }
    if (epoch !== this.#epoch || this.#seq.get(id) !== seq) return;
    const effects = setRevisionMarks.of({ text: body, marks: res.marks, current: this.status.current });
    const mark = typeof performance !== 'undefined' && typeof performance.mark === 'function';
    if (mark) performance.mark(`${APPLY_MEASURE}:start`);
    editorSession.update(id, { effects });
    if (mark) performance.measure(APPLY_MEASURE, `${APPLY_MEASURE}:start`);
  }

  setShow(on: boolean): void {
    if (settings.revisionMarks === on) return;
    settings.set('revisionMarks', on);
    this.refresh();
  }

  async start(): Promise<void> {
    if (this.busy) return;
    this.busy = true;
    try {
      await editorSession.flushAll();
      const status = await ipc.revisionStart();
      this.replace(status);
      if (status.current !== null) ui.toast(t('revision.started', { n: status.current }), 'info', { key: 'revision' });
    } catch (e) {
      ui.report(e);
    } finally {
      this.busy = false;
    }
  }

  confirmStart(): void {
    const cur = this.status.current;
    if (cur === null) {
      void this.start();
      return;
    }
    const n = cur + 1;
    ui.confirm = {
      title: t('revision.startTitle', { n }),
      items: [],
      more: 0,
      note: t('revision.startNote', { n }),
      ok: t('revision.startOk', { n }),
      tone: 'plain',
      run: () => this.start(),
    };
  }

  async confirmEnd(): Promise<void> {
    if (this.status.current === null) return;
    const enabled = await history.checkEnabled();
    ui.confirm = {
      title: t('revision.endTitle'),
      items: [],
      more: 0,
      note: enabled === false ? t('confirm.noteNoHistory') : t('revision.endNote'),
      ok: t('revision.endOk'),
      run: () => this.end(),
    };
  }

  async end(): Promise<void> {
    if (this.busy) return;
    this.busy = true;
    try {
      await editorSession.flushAll();
      const res = await ipc.revisionEnd();
      this.replace(res.status);
      ui.toast(t('revision.ended'), 'info', { key: 'revision' });
    } catch (e) {
      ui.report(e);
    } finally {
      this.busy = false;
    }
  }

  async openCompare(granularity: DiffGranularity = 'word'): Promise<boolean> {
    const id = editorSession.activeId;
    const round = this.status.current;
    if (!id || round === null || !this.colourable(id)) return false;
    const token = ++this.#compareToken;
    const epoch = this.#epoch;
    await editorSession.flushAll();
    if (token !== this.#compareToken || epoch !== this.#epoch) return false;
    try {
      const diff = await ipc.revisionCompare(id, round, granularity);
      if (token !== this.#compareToken || epoch !== this.#epoch) return false;
      this.#settledGranularity = granularity;
      this.compare = { id, round, diff, granularity, layout: this.compare?.layout ?? 'inline' };
      return true;
    } catch (e) {
      if (token === this.#compareToken && epoch === this.#epoch) ui.report(e);
      return false;
    }
  }

  setLayout(layout: CompareLayout): void {
    if (this.compare) this.compare = { ...this.compare, layout };
  }

  async setGranularity(granularity: DiffGranularity): Promise<void> {
    const c = this.compare;
    if (!c || c.granularity === granularity) return;
    const token = ++this.#compareToken;
    const epoch = this.#epoch;
    const { id, round } = c;
    this.compare = { ...c, granularity };
    try {
      const diff = await ipc.revisionCompare(id, round, granularity);
      if (token !== this.#compareToken || epoch !== this.#epoch) return;
      const cur = this.compare;
      if (!cur || cur.id !== id || cur.round !== round) return;
      this.#settledGranularity = granularity;
      this.compare = { ...cur, diff, granularity };
    } catch (e) {
      if (token !== this.#compareToken || epoch !== this.#epoch) return;
      const cur = this.compare;
      if (cur && cur.id === id && cur.round === round) {
        this.compare = { ...cur, granularity: this.#settledGranularity };
      }
      ui.report(e);
    }
  }

  closeCompare(): void {
    this.#compareToken++;
    this.compare = null;
  }

  reset(): void {
    this.#epoch++;
    this.#compareToken++;
    this.#settledGranularity = 'word';
    this.#clear();
    this.#afterCompose = false;
    this.#seq.clear();
    this.#shownKey = '';
    this.status = NONE;
    this.compare = null;
    this.busy = false;
    setRevisionMode((state) => this.layerFor(state));
  }
}

export const revision = new RevisionStore();
