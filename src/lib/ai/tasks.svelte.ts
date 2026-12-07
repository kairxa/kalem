import { untrack } from 'svelte';
import { KalemError, type BinderNode } from '../ipc';
import { binder } from '../stores/binder.svelte';
import { editorSession } from '../stores/editorSession.svelte';
import { project } from '../stores/project.svelte';
import { ui } from '../stores/ui.svelte';
import type { EditorView } from '@codemirror/view';
import { errorText } from './format';
import { ta } from './i18n';
import { aiIpc, onAiTaskProgress, type AiCite, type AiCodexCandidate, type AiCodexIdea, type AiPlaceItem, type AiRange, type AiSend, type AiTask, type AiTaskAnswer, type AiTaskEstimate, type AiTaskProgress, type AiTaskState, type AiThink } from './ipc';
import { aiStore } from './store.svelte';
import { later } from '../timers';
import { aliasCodexFromCandidate, applySynopsisProposals, buildMemoryProposal, createCodexFromCandidate, createSelectionTracker, dismissCodexCandidate, isProposalStale, liveTrackedRange, loadCodexOpenState, openAiCite, placeTaskItems, readMemorySummary, resolveTaskContext, unmarkScenes } from './taskActions';
import { buildTaskRequest, estimateReasonText, findCodexIdea, persistThink, PROMPT_MS, savedThink, scopeIds, scopeMatchesContext, SCOPES, sentRangeTarget, THINK_LEVELS, THINKS, type PanelTask, type Phase, type Proposal, type ResultRow, type Scope, type TaskContext, type TrackedSelection } from './taskHelpers';

export { PROMPT_MS, THINK_LEVELS, THINKS, type PanelTask, type Proposal, type Scope };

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

  #ctx: TaskContext = { doc: null, range: null, chapter: null, part: null };
  #job = 0;
  #stopped = false;
  #estimateSeq = 0;
  #promptTimer: (() => void) | undefined;
  #promptDirty = false;
  #clock: ReturnType<typeof setInterval> | undefined;
  #projectId: string | null = null;
  #tracked: TrackedSelection | null = null;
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
    this.#ctx = resolveTaskContext(view, (doc, v, from, to) => this.#track(doc, v, from, to));
    this.selected = !!this.#ctx.range;
    this.scopes = SCOPES[task].filter((s) => scopeMatchesContext(this.#ctx, s));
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
    persistThink(t);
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
    this.#tracked = createSelectionTracker(doc, view, from, to);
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

  request(): AiTask | null {
    const c = this.#ctx;
    if (this.scope === 'selection') c.range = liveTrackedRange(this.#tracked) ?? c.range;
    const range = this.scope === 'selection' ? c.range : null;
    return buildTaskRequest(this.task, c, this.scope, this.prompt, range);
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
    return estimateReasonText(this.estimate);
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

  #beginRun(job: number): ReturnType<typeof setInterval> {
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
    return clock;
  }

  #reportRunError(job: number, e: unknown): void {
    if (job !== this.#job) return;
    this.state = null;
    ui.toast(ta('ai.panel.failed', { reason: errorText(e) }), 'warn', { key: 'ai-task' });
    if (!(e instanceof KalemError)) console.warn('[kalem] ai_task_run', e);
  }

  #finishRun(job: number, unlisten: (() => void) | null, clock: ReturnType<typeof setInterval>): void {
    unlisten?.();
    clearInterval(clock);
    if (job !== this.#job) return;
    this.phase = this.state ? 'result' : 'estimate';
    if (this.phase === 'result' && !this.open) this.unseen = true;
  }

  async run(): Promise<void> {
    const model = aiStore.model;
    const task = this.request();
    if (!model || !task || this.running) return;
    const job = aiStore.nextJob();
    const clock = this.#beginRun(job);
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
      this.#sent = sentRangeTarget(sent);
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
      this.#reportRunError(job, e);
    } finally {
      this.#finishRun(job, unlisten, clock);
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
    const { rows, restoredVersion } = await placeTaskItems({
      task: this.task,
      doc,
      baseHash,
      items,
      sent: this.#sent,
      tracked: this.#tracked,
      isActive: () => !this.#stopped && job === this.#job,
    });
    if (restoredVersion !== null) this.restore = restoredVersion;
    return rows;
  }

  async #unmark(): Promise<void> {
    const ids = scopeIds(this.#ctx, this.scope, this.task);
    if (!ids.length) return;
    this.phase = 'running';
    this.startedAt = this.now = Date.now();
    const res = await unmarkScenes(ids);
    if (!res) {
      this.phase = 'estimate';
      return;
    }
    this.removed = res.removed;
    this.state = res.removed ? 'done' : 'empty';
    this.restore = res.removed ? !!res.version : null;
    this.phase = 'result';
  }

  async #readMemory(id: string): Promise<void> {
    const summary = await readMemorySummary(id);
    if (this.#ctx.doc === id) this.memorySummary = summary;
  }

  fromMemory(): void {
    const id = this.#ctx.doc;
    if (!id || !this.memorySummary || !this.estimate?.memory_fresh || this.running) return;
    this.proposals = [buildMemoryProposal(id, this.title(id), this.memorySummary)];
    this.state = 'done';
    this.phase = 'result';
  }

  stale(p: Proposal): boolean {
    return isProposalStale(p);
  }

  async use(list: Proposal[]): Promise<void> {
    const done = await applySynopsisProposals(list);
    if (done) this.proposals = this.proposals.map((p) => (done.includes(p.id) ? { ...p, state: 'used' } : p));
  }

  discard(p: Proposal): void {
    this.proposals = this.proposals.map((x) => (x === p ? { ...x, state: 'discarded' } : x));
  }

  async #codexOpen(): Promise<void> {
    this.phase = 'result';
    this.state = null;
    const res = await loadCodexOpenState();
    if (!res) return;
    if (res.kind === 'no_memory') {
      this.noMemory = true;
      this.openMemorySheet();
      return;
    }
    this.candidates = res.candidates;
    this.state = this.candidates.length ? 'done' : 'empty';
  }

  async askModel(): Promise<void> {
    if (this.running) return;
    this.asking = true;
    this.phase = 'estimate';
    this.state = null;
    await this.reestimate();
  }

  idea(name: string): AiCodexIdea | null {
    return findCodexIdea(this.ideas, name);
  }

  #drop(name: string): void {
    this.candidates = this.candidates.filter((c) => c.name !== name);
  }

  async create(c: AiCodexCandidate): Promise<void> {
    if (await createCodexFromCandidate(c, this.idea(c.name))) this.#drop(c.name);
  }

  async alias(c: AiCodexCandidate): Promise<void> {
    if (await aliasCodexFromCandidate(c, this.idea(c.name))) this.#drop(c.name);
  }

  async dismiss(c: AiCodexCandidate): Promise<void> {
    if (await dismissCodexCandidate(c)) this.#drop(c.name);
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

  openCite(c: AiCite): Promise<void> {
    return openAiCite(c);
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
