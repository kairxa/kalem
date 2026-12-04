import { untrack } from 'svelte';
import { ipc, KalemError, type BinderNode, type CodexKind } from '../ipc';
import { binder } from '../stores/binder.svelte';
import { codex } from '../stores/codex.svelte';
import { editorSession } from '../stores/editorSession.svelte';
import { history } from '../stores/history.svelte';
import { project } from '../stores/project.svelte';
import { locate } from '../stores/tree';
import { ui } from '../stores/ui.svelte';
import { openEntry, openMention } from '../components/codex/open';
import type { Text } from '@codemirror/state';
import type { EditorView } from '@codemirror/view';
import { onViewUpdate } from '../editor/viewUpdates';
import { errorText } from './format';
import { findQuote } from './find';
import { ta } from './i18n';
import {
  aiIpc,
  onAiTaskProgress,
  type AiCite,
  type AiCodexCandidate,
  type AiCodexIdea,
  type AiPlaceItem,
  type AiPlaceOutcome,
  type AiRange,
  type AiSend,
  type AiTask,
  type AiTaskAnswer,
  type AiTaskEstimate,
  type AiTaskProgress,
  type AiTaskState,
  type AiThink,
} from './ipc';
import { aiStore } from './store.svelte';
import { later } from '../timers';

export type PanelTask = AiTask['kind'] | 'unmark';
export type Scope = 'selection' | 'scene' | 'chapter' | 'part' | 'book';
export type Phase = 'estimate' | 'running' | 'result';

export interface ResultRow {
  outcome: AiPlaceOutcome | 'unreadable';
  text: string;
  replacement?: string;
}

export interface Proposal {
  id: string;
  title: string;
  text: string;
  current: string | null;
  base: string | null;
  state: 'open' | 'used' | 'discarded';
}

interface Context {
  doc: string | null;
  range: AiRange | null;
  chapter: BinderNode | null;
  part: BinderNode | null;
}

interface Tracked {
  doc: string;
  from: number;
  to: number;
  text: Text;
  off: () => void;
}

export const PROMPT_MS = 300;

const SCOPES: Record<PanelTask, Scope[]> = {
  edit: ['selection', 'scene'],
  feedback: ['selection', 'scene'],
  continuity: ['selection', 'scene', 'chapter', 'part'],
  synopsis: ['scene', 'chapter', 'part'],
  unmark: ['scene', 'chapter', 'part'],
  ask: ['book'],
  codex: ['book'],
};

export const THINKS: readonly PanelTask[] = ['ask', 'feedback', 'edit', 'continuity'];
export const THINK_LEVELS: readonly AiThink[] = ['low', 'medium', 'high'];
const THINK_KEY = 'kalem.ai.think';

function savedThink(): AiThink {
  try {
    const v = localStorage.getItem(THINK_KEY);
    return THINK_LEVELS.includes(v as AiThink) ? (v as AiThink) : 'low';
  } catch {
    return 'low';
  }
}

const VERSION_TITLE = {
  continuity: 'ai.version.continuity',
  feedback: 'ai.version.feedback',
  edit: 'ai.version.edit',
} as const;

function scenesOf(node: BinderNode): BinderNode[] {
  return node.children.flatMap((c) => (c.kind === 'doc' ? [c] : scenesOf(c)));
}

const sameText = (a: string | null | undefined, b: string | null | undefined) => (a ?? '').trim() === (b ?? '').trim();

function composed(): Promise<void> {
  if (!editorSession.composing) return Promise.resolve();
  return new Promise((resolve) => document.addEventListener('compositionend', () => setTimeout(resolve, 0), { once: true, capture: true }));
}

export class AiTasks {
  open = $state(false);
  task = $state<PanelTask>('edit');
  scope = $state<Scope>('scene');
  scopes = $state.raw<Scope[]>([]);
  prompt = $state('');
  phase = $state<Phase>('estimate');
  estimate = $state.raw<AiTaskEstimate | null>(null);
  answer = $state.raw<AiTaskAnswer | null>(null);
  state = $state<AiTaskState | null>(null);
  rows = $state.raw<ResultRow[]>([]);
  restore = $state<boolean | null>(null);
  removed = $state<number | null>(null);
  progress = $state.raw<AiTaskProgress | null>(null);
  startedAt = $state(0);
  now = $state(0);
  consent = $state.raw<AiSend[] | null>(null);
  proposals = $state.raw<Proposal[]>([]);
  candidates = $state.raw<AiCodexCandidate[]>([]);
  ideas = $state.raw<AiCodexIdea[]>([]);
  noMemory = $state(false);
  asking = $state(false);
  memorySummary = $state<string | null>(null);
  memorySheet = $state(false);
  opened = $state(0);
  stopped = $state(false);
  home = $state(false);
  picked = $state<PanelTask | null>(null);
  think = $state<AiThink>(savedThink());
  folded = $state(false);
  selected = $state(false);
  unseen = $state(false);
  refreshing = $state(false);

  #ctx: Context = { doc: null, range: null, chapter: null, part: null };
  #job = 0;
  #stopped = false;
  #estimateSeq = 0;
  #promptTimer: (() => void) | undefined;
  #promptDirty = false;
  #clock: ReturnType<typeof setInterval> | undefined;
  #projectId: string | null = null;
  #tracked: Tracked | null = null;
  #sent: { doc: string; range: AiRange } | null = null;

  get running(): boolean {
    return this.phase === 'running';
  }

  get doc(): string | null {
    return this.#ctx.doc;
  }

  get hasSelection(): boolean {
    return this.selected;
  }

  get chapter(): BinderNode | null {
    return this.#ctx.chapter;
  }

  get part(): BinderNode | null {
    return this.#ctx.part;
  }

  title(id: string | null): string {
    return (id && binder.find(id)?.node.title) || ta('ai.sheet.untitled');
  }

  async start(task: PanelTask, view: EditorView | null, opts: { prompt?: string } = {}): Promise<void> {
    if (this.running) {
      this.home = false;
      this.open = true;
      this.opened++;
      return;
    }
    this.#reset();
    this.home = false;
    this.#projectId = project.info?.id ?? null;
    this.task = task;
    if (opts.prompt) this.prompt = opts.prompt;
    this.#ctx = this.#context(view);
    this.selected = !!this.#ctx.range;
    this.scopes = SCOPES[task].filter((s) => this.#scopeOk(s));
    const sel = this.#ctx.range && this.scopes.includes('selection');
    this.scope = sel ? 'selection' : (this.scopes.find((s) => s !== 'selection') ?? 'book');
    this.open = true;
    this.opened++;
    if (task === 'codex') return this.#codexOpen();
    if (task === 'synopsis' && this.#ctx.doc) void this.#readMemory(this.#ctx.doc);
    if (task !== 'unmark') await this.reestimate();
  }

  openHome(): void {
    if (this.running || (this.unseen && this.phase === 'result')) {
      this.unseen = false;
      this.home = false;
      this.open = true;
      this.opened++;
      return;
    }
    this.#reset();
    this.#projectId = project.info?.id ?? null;
    this.home = true;
    this.picked = null;
    this.open = true;
    this.opened++;
    void aiStore.refreshMemory();
  }

  pick(task: PanelTask, view: EditorView | null): Promise<void> {
    this.picked = task;
    return this.start(task, view);
  }

  back(): void {
    if (this.running || !this.open) return;
    this.#promptTimer?.();
    this.#reset();
    this.consent = null;
    this.home = true;
    this.opened++;
  }

  setThink(t: AiThink): void {
    if (this.think === t || this.running) return;
    this.think = t;
    try {
      localStorage.setItem(THINK_KEY, t);
    } catch {
    }
  }

  #thinkArg(): AiThink | undefined {
    return THINKS.includes(this.task) && this.think !== 'low' ? this.think : undefined;
  }

  close(): void {
    this.#promptTimer?.();
    this.open = false;
    this.consent = null;
    this.memorySheet = false;
  }

  #reset(): void {
    this.#promptTimer?.();
    this.prompt = '';
    this.phase = 'estimate';
    this.estimate = null;
    this.refreshing = false;
    this.answer = null;
    this.state = null;
    this.rows = [];
    this.restore = null;
    this.removed = null;
    this.progress = null;
    this.consent = null;
    this.proposals = [];
    this.candidates = [];
    this.ideas = [];
    this.noMemory = false;
    this.asking = false;
    this.memorySummary = null;
    this.memorySheet = false;
    this.#stopped = false;
    this.stopped = false;
    this.#untrack();
    this.#sent = null;
  }

  #untrack(): void {
    this.#tracked?.off();
    this.#tracked = null;
  }

  #track(doc: string, view: EditorView, from: number, to: number): void {
    this.#untrack();
    const t: Tracked = { doc, from, to, text: view.state.doc, off: () => {} };
    t.off = onViewUpdate((u) => {
      if (!u.docChanged || u.startState.doc !== t.text) return;
      t.from = u.changes.mapPos(t.from, 1);
      t.to = Math.max(t.from, u.changes.mapPos(t.to, -1));
      t.text = u.state.doc;
    });
    this.#tracked = t;
  }

  #liveRange(): AiRange | null {
    const t = this.#tracked;
    const state = t && editorSession.stateOf(t.doc);
    if (!t || !state || state.doc !== t.text) return null;
    const start = state.sliceDoc(0, t.from).length;
    return { start, end: start + state.sliceDoc(t.from, t.to).length };
  }

  projectChanged(id: string | null): void {
    if (id === this.#projectId) return;
    this.#projectId = id;
    if (this.running) {
      void this.stop();
      this.#job = 0;
      clearInterval(this.#clock);
    }
    this.#reset();
    this.home = false;
    this.picked = null;
    this.open = false;
  }

  #context(view: EditorView | null): Context {
    const doc = editorSession.activeId;
    const tree = binder.tree;
    const at = doc && tree ? locate(tree, doc) : null;
    if (!doc || !at || at.inTrash || at.node.kind !== 'doc') return { doc: null, range: null, chapter: null, part: null };
    const root = tree!.manuscript.id;
    const chapter = at.parent && at.parent.id !== root ? at.parent : null;
    const up = chapter ? locate(tree!, chapter.id) : null;
    const part = up?.parent && up.parent.id !== root ? up.parent : null;
    let range: AiRange | null = null;
    const sel = view?.state.selection.main;
    if (view && sel && !sel.empty) {
      const start = view.state.sliceDoc(0, sel.from).length;
      range = { start, end: start + view.state.sliceDoc(sel.from, sel.to).length };
      this.#track(doc, view, sel.from, sel.to);
    }
    return { doc, range, chapter, part };
  }

  #scopeOk(s: Scope): boolean {
    const c = this.#ctx;
    if (s === 'book') return true;
    if (!c.doc) return false;
    if (s === 'selection') return !!c.range;
    if (s === 'chapter') return !!c.chapter;
    if (s === 'part') return !!c.part;
    return true;
  }

  #ids(): string[] {
    const c = this.#ctx;
    const folder = this.scope === 'chapter' ? c.chapter : this.scope === 'part' ? c.part : null;
    if (!folder) return c.doc ? [c.doc] : [];
    if (this.task !== 'synopsis') return [folder.id];
    const kids = this.scope === 'chapter' ? scenesOf(folder) : folder.children.filter((n) => n.kind === 'folder');
    return [...kids.map((n) => n.id), folder.id];
  }

  request(): AiTask | null {
    const c = this.#ctx;
    if (this.scope === 'selection') c.range = this.#liveRange() ?? c.range;
    const range = this.scope === 'selection' ? c.range : null;
    const text = this.prompt.trim() || null;
    switch (this.task) {
      case 'edit':
        return c.doc ? { kind: 'edit', id: c.doc, range, instruction: text } : null;
      case 'feedback':
        return c.doc ? { kind: 'feedback', id: c.doc, range, focus: text } : null;
      case 'continuity':
        return c.doc ? { kind: 'continuity', ids: this.#ids(), range } : null;
      case 'synopsis':
        return c.doc ? { kind: 'synopsis', ids: this.#ids() } : null;
      case 'ask':
        return { kind: 'ask', question: this.prompt.trim() };
      case 'codex':
        return { kind: 'codex' };
      case 'unmark':
        return null;
    }
  }

  setScope(s: Scope): void {
    if (this.scope === s || this.running) return;
    this.scope = s;
    if (this.task !== 'unmark') {
      this.refreshing = true;
      void this.reestimate();
    }
  }

  setPrompt(text: string): void {
    this.prompt = text;
    this.#promptDirty = true;
    this.#promptTimer?.();
    this.#promptTimer = later('ai.prompt', PROMPT_MS, () => void this.reestimate());
  }

  async reestimate(): Promise<void> {
    const model = aiStore.model;
    const task = this.request();
    if (!model || !task) {
      this.refreshing = false;
      return;
    }
    this.#promptTimer?.();
    this.#promptDirty = false;
    const seq = ++this.#estimateSeq;
    if (task.kind === 'ask' && !task.question) {
      this.estimate = null;
      this.refreshing = false;
      return;
    }
    try {
      await editorSession.flushAll();
      const e = await aiIpc.aiTaskEstimate(model, task, this.#thinkArg());
      if (seq === this.#estimateSeq && this.open) this.estimate = e;
    } catch (e) {
      if (seq === this.#estimateSeq) {
        this.estimate = null;
        ui.report(e);
      }
    } finally {
      if (seq === this.#estimateSeq) this.refreshing = false;
    }
  }

  get reason(): string | null {
    const e = this.estimate;
    if (!e) return null;
    if (e.reason) return ta(`ai.reason.${e.reason}`);
    return e.fits ? null : ta('ai.reason.too_long');
  }

  get blocked(): boolean {
    if (this.task === 'unmark') return false;
    return !this.estimate || this.refreshing || !!this.reason || (this.task === 'ask' && !this.prompt.trim());
  }

  async go(): Promise<void> {
    if (this.running || this.consent) return;
    if (this.task === 'unmark') return this.#unmark();
    if (this.#promptDirty) await this.reestimate();
    if (this.blocked) return;
    const e = this.estimate!;
    if (e.consent_needed) {
      this.consent = e.missing_sends.length ? e.missing_sends : e.sends;
      return;
    }
    await this.run();
  }

  allowed(): void {
    this.consent = null;
    void this.run();
  }

  notNow(): void {
    this.consent = null;
  }

  async run(): Promise<void> {
    const model = aiStore.model;
    const task = this.request();
    if (!model || !task || this.running) return;
    const job = aiStore.nextJob();
    this.#job = job;
    this.#stopped = false;
    this.stopped = false;
    this.phase = 'running';
    this.state = null;
    this.rows = [];
    this.restore = null;
    this.progress = null;
    this.startedAt = this.now = Date.now();
    const clock = setInterval(() => (this.now = Date.now()), 1000);
    this.#clock = clock;
    let unlisten: (() => void) | null = null;
    try {
      unlisten = await onAiTaskProgress((p) => {
        if (p.job === job) this.progress = p;
      });
      await editorSession.flushAll();
      if (job !== this.#job) return;
      if (this.#stopped) {
        this.state = 'cancelled';
        return;
      }
      const sent = this.request() ?? task;
      const range = 'range' in sent ? sent.range : null;
      const one = sent.kind === 'feedback' || sent.kind === 'edit' ? sent.id : sent.kind === 'continuity' && sent.ids.length === 1 ? sent.ids[0] : null;
      this.#sent = range && one ? { doc: one, range } : null;
      const answer = await aiIpc.aiTaskRun(model, sent, job, this.#thinkArg());
      if (job !== this.#job) return;
      this.answer = answer;
      if (this.#stopped) {
        this.state = 'cancelled';
        return;
      }
      await this.#land(answer, job);
      this.state = answer.state;
    } catch (e) {
      if (job !== this.#job) return;
      this.state = null;
      ui.toast(ta('ai.panel.failed', { reason: errorText(e) }), 'warn', { key: 'ai-task' });
      if (!(e instanceof KalemError)) console.warn('[kalem] ai_task_run', e);
    } finally {
      unlisten?.();
      clearInterval(clock);
      if (job === this.#job) {
        this.phase = this.state ? 'result' : 'estimate';
        if (this.phase === 'result' && !this.open) this.unseen = true;
      }
    }
  }

  async stop(): Promise<void> {
    if (!this.running || this.#stopped) return;
    this.#stopped = true;
    this.stopped = true;
    try {
      await aiIpc.aiTaskCancel(this.#job);
    } catch (e) {
      ui.report(e);
    }
  }

  async #land(answer: AiTaskAnswer, job: number): Promise<void> {
    const r = answer.result;
    const rows: ResultRow[] = [];
    if (r?.kind === 'notes') {
      for (const d of r.docs) rows.push(...(await this.#place(job, d.doc, d.base_hash, d.items)));
    } else if (r?.kind === 'edits') {
      rows.push(...(await this.#place(job, r.doc, r.base_hash, r.items)));
    } else if (r?.kind === 'synopsis') {
      this.proposals = r.items.map((i) => ({ id: i.id, title: this.title(i.id), text: i.text, current: i.current, base: i.base_hash, state: 'open' }));
    } else if (r?.kind === 'codex') {
      this.ideas = r.ideas;
    }
    if (job !== this.#job) return;
    if (answer.unreadable) rows.push({ outcome: 'unreadable', text: ta('ai.outcome.unreadable', { n: answer.unreadable }) });
    this.rows = rows;
  }

  async #place(job: number, doc: string, baseHash: string, items: AiPlaceItem[]): Promise<ResultRow[]> {
    if (!items.length) return [];
    const kind = this.task === 'edit' ? 'edit' : this.task === 'feedback' ? 'feedback' : 'continuity';
    try {
      await composed();
      const placed = await editorSession.rewriting(async () => {
        if (this.#stopped || job !== this.#job) return null;
        const entry = editorSession.docs[doc];
        const body = entry && !entry.dirty ? editorSession.bodyOf(doc) : undefined;
        const scoped = this.#sent?.doc === doc ? this.#sent.range : null;
        const live = scoped ? this.#liveRange() : null;
        let hash = baseHash;
        let range: AiRange | null = scoped;
        let end: number | null = null;
        if (entry && body !== undefined && (!scoped || (live && this.#tracked?.doc === doc))) {
          hash = entry.hash;
          range = live;
          end = live ? live.end : body.length;
        }
        const send = end === null ? items : items.map((i) => (i.kind === 'note' && !i.anchor && i.at !== null ? { ...i, at: end } : i));
        const res = await aiIpc.aiPlace(doc, hash, send, ta(VERSION_TITLE[kind]), range);
        await composed();
        if (res.change) await editorSession.applyChanges([res.change]);
        return res;
      });
      if (!placed) return [];
      if (placed.items.some((i) => i.outcome === 'placed')) this.restore = !!placed.version;
      return placed.items.map((i) => {
        const item = items[i.index];
        return item?.kind === 'edit' ? { outcome: i.outcome, text: item.old, replacement: item.new } : { outcome: i.outcome, text: item?.anchor ?? item?.text ?? '' };
      });
    } catch (e) {
      ui.report(e);
      return [];
    }
  }

  async #unmark(): Promise<void> {
    const ids = this.#ids();
    if (!ids.length) return;
    this.phase = 'running';
    this.startedAt = this.now = Date.now();
    try {
      const res = await editorSession.rewriting(async () => {
        const res = await aiIpc.aiUnmark(ids, ta('ai.version.unmark'));
        await composed();
        await editorSession.applyChanges(res.changes);
        return res;
      });
      this.removed = res.removed;
      this.state = res.removed ? 'done' : 'empty';
      this.restore = res.removed ? !!res.version : null;
      this.phase = 'result';
    } catch (e) {
      ui.report(e);
      this.phase = 'estimate';
    }
  }

  async #readMemory(id: string): Promise<void> {
    try {
      const m = await aiIpc.aiMemoryRead(id);
      if (this.#ctx.doc === id) this.memorySummary = m?.summary.trim() || null;
    } catch {
      this.memorySummary = null;
    }
  }

  fromMemory(): void {
    const id = this.#ctx.doc;
    if (!id || !this.memorySummary || !this.estimate?.memory_fresh || this.running) return;
    const d = editorSession.docs[id];
    this.proposals = [{ id, title: this.title(id), text: this.memorySummary, current: binder.find(id)?.node.synopsis ?? null, base: d && !d.dirty ? d.hash : null, state: 'open' }];
    this.state = 'done';
    this.phase = 'result';
  }

  stale(p: Proposal): boolean {
    const node = binder.find(p.id)?.node;
    if (!node) return true;
    if (!sameText(node.synopsis, p.current)) return true;
    const d = editorSession.docs[p.id];
    return !!d && (d.dirty || (p.base !== null && p.base !== d.hash));
  }

  async #staleOnDisk(p: Proposal): Promise<boolean> {
    if (this.stale(p)) return true;
    if (p.base === null || editorSession.docs[p.id]) return false;
    try {
      return (await ipc.docRead(p.id)).hash !== p.base;
    } catch {
      return true;
    }
  }

  async use(list: Proposal[]): Promise<void> {
    const open = list.filter((p) => p.state === 'open');
    const gone = await Promise.all(open.map((p) => this.#staleOnDisk(p)));
    const take = open.filter((_, i) => !gone[i]);
    if (!take.length) return;
    const before = take.map((p) => ({ id: p.id, synopsis: binder.find(p.id)?.node.synopsis ?? null }));
    try {
      if (await history.checkEnabled()) await ipc.historyCheckpoint('before_apply');
      const done: string[] = [];
      for (const p of take) if (await binder.setMeta(p.id, { synopsis: p.text })) done.push(p.id);
      await aiIpc.aiCommit(ta('ai.version.synopsis'));
      this.proposals = this.proposals.map((p) => (done.includes(p.id) ? { ...p, state: 'used' } : p));
      const text = done.length === 1 ? ta('ai.synopsis.replaced') : ta('ai.synopsis.replacedMany', { n: done.length });
      ui.toast(text, 'info', {
        key: 'ai-synopsis',
        action: {
          label: ta('ai.synopsis.undo'),
          run: () => {
            for (const b of before) if (done.includes(b.id)) void binder.setMeta(b.id, { synopsis: b.synopsis });
          },
        },
      });
    } catch (e) {
      ui.report(e);
    }
  }

  discard(p: Proposal): void {
    this.proposals = this.proposals.map((x) => (x === p ? { ...x, state: 'discarded' } : x));
  }

  async #codexOpen(): Promise<void> {
    this.phase = 'result';
    this.state = null;
    try {
      const status = await aiIpc.aiMemoryStatus();
      if (!status.built && !status.stale) {
        this.noMemory = true;
        this.openMemorySheet();
        return;
      }
      this.candidates = await aiIpc.aiCodexCandidates();
      this.state = this.candidates.length ? 'done' : 'empty';
    } catch (e) {
      ui.report(e);
    }
  }

  async askModel(): Promise<void> {
    if (this.running) return;
    this.asking = true;
    this.phase = 'estimate';
    this.state = null;
    await this.reestimate();
  }

  idea(name: string): AiCodexIdea | null {
    const key = name.normalize('NFC').toLowerCase();
    return this.ideas.find((i) => i.name.normalize('NFC').toLowerCase() === key) ?? null;
  }

  #drop(name: string): void {
    this.candidates = this.candidates.filter((c) => c.name !== name);
  }

  async create(c: AiCodexCandidate): Promise<void> {
    const kind = (this.idea(c.name)?.kind ?? 'character') as CodexKind;
    try {
      if (await history.checkEnabled()) await ipc.historyCheckpoint('before_apply');
      const id = await codex.create(kind, c.name);
      if (!id) return;
      await aiIpc.aiCommit(ta('ai.version.codex'));
      this.#drop(c.name);
      ui.toast(ta('ai.codex.created', { title: c.name }), 'info', { key: 'ai-codex' });
    } catch (e) {
      ui.report(e);
    }
  }

  async alias(c: AiCodexCandidate): Promise<void> {
    const of = this.idea(c.name)?.of;
    const entry = of ? codex.find(of) : null;
    if (!entry) return;
    try {
      if (await history.checkEnabled()) await ipc.historyCheckpoint('before_apply');
      if (!(await codex.set(entry.id, { aliases: [...entry.aliases, { text: c.name, case: 'auto', disabled: false }] }))) return;
      await aiIpc.aiCommit(ta('ai.version.codex'));
      this.#drop(c.name);
      ui.toast(ta('ai.codex.aliased', { name: c.name, title: entry.title }), 'info', { key: 'ai-codex' });
    } catch (e) {
      ui.report(e);
    }
  }

  async dismiss(c: AiCodexCandidate): Promise<void> {
    try {
      await aiIpc.aiCodexDismiss([c.name]);
      this.#drop(c.name);
    } catch (e) {
      ui.report(e);
    }
  }

  openMemorySheet(): void {
    aiStore.sheetOpen = true;
    this.memorySheet = true;
  }

  async memoryClosed(): Promise<void> {
    this.memorySheet = false;
    aiStore.sheetOpen = false;
    if (this.task === 'codex' && this.noMemory && !this.home) {
      this.noMemory = false;
      await this.#codexOpen();
    }
  }

  async openCite(c: AiCite): Promise<void> {
    try {
      await editorSession.flushAll();
      const body = editorSession.bodyOf(c.doc) ?? (c.found ? (await ipc.docRead(c.doc)).body : null);
      const at = c.found && body !== null ? findQuote(body, c.quote) : null;
      if (at) await openMention(c.doc, at.start, at.end);
      else {
        binder.selectedId = c.doc;
        await openEntry(c.doc);
      }
    } catch (e) {
      ui.report(e);
    }
  }

  resetAll(): void {
    untrack(() => {
      this.#reset();
      this.open = false;
      this.home = false;
      this.picked = null;
      this.#job = 0;
      this.#projectId = null;
      clearInterval(this.#clock);
    });
  }
}

export const aiTasks = new AiTasks();

$effect.root(() => {
  $effect(() => {
    const id = project.info?.id ?? null;
    untrack(() => aiTasks.projectChanged(id));
  });
});
