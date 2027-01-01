import { KalemError } from '../ipc';
import { onSyncAccountChange, sync } from '../ipc/sync';
import type { SyncBook } from '../ipc/types/SyncBook';
import type { SyncSnapshot } from '../ipc/types/SyncSnapshot';
import { project } from '../stores/project.svelte';
import { editorSession } from '../stores/editorSession.svelte';
import { update } from '../update/update.svelte';
import { later } from '../timers';
import { askJobs } from './askJobs.svelte';
import { assertNever } from './assertNever';
import { enableError, fetchError } from './books';
import { ts, type SyncMessageKey } from './i18n';
import { syncStatus } from './status.svelte';
import { openBookBinding } from './storage';

type Context = { account: number; project: number; id: string | null };
type Answer = { question: number; submission: number };
type JoinAsk = Extract<NonNullable<SyncSnapshot['ask']>, { kind: 'join_existing' }>;
type OpenBook = { root: string; fetched: boolean; recovery?: boolean };

class BookJobs {
  busy = $state(false);
  busyText = $state('');
  line = $state('');
  retryBook = $state.raw<OpenBook | null>(null);
  recoveryOpening = $state<string | null>(null);
  listVersion = $state(0);
  openVersion = $state(0);
  #context = $state.raw<Context | null>(null);
  #join = $state.raw<{ context: Context; question: number; worker: number; handle: string; recovery: boolean } | null>(null);
  #submission = 0;
  #cancelTimer: (() => void) | null = null;

  #capture(): Context {
    return { account: syncStatus.accountEpoch, project: project.session, id: project.info?.id ?? null };
  }

  #current(context: Context | null): boolean {
    return context !== null && context.account === syncStatus.accountEpoch &&
      context.project === project.session && context.id === (project.info?.id ?? null);
  }

  get current(): boolean {
    return this.#current(this.#context) && syncStatus.snapshot?.account != null;
  }

  get stoppedLine(): string {
    return syncStatus.snapshot?.run.kind === 'off' && this.#current(this.#context) ? this.line : '';
  }

  get join(): JoinAsk | null {
    const snapshot = syncStatus.snapshot;
    const discovered = this.#join;
    if (!snapshot || snapshot.ask?.kind !== 'join_existing') return null;
    const ask = snapshot.ask;
    return discovered && this.#current(discovered.context) &&
      discovered.worker === snapshot.worker_session && discovered.question === ask.question &&
      ask.id.kind === 'join_existing' && discovered.handle === ask.id.handle && ask.project_id === discovered.context.id ? ask : null;
  }

  get localSave() {
    const save = editorSession.syncSave;
    return save?.instance === project.openContext?.instance ? save ?? undefined : undefined;
  }

  get pillSnapshot(): SyncSnapshot | null {
    const snapshot = syncStatus.snapshot;
    if (!snapshot) return null;
    const ask = snapshot.ask?.kind === 'join_existing' ? this.join : askJobs.displayAsk;
    const book = snapshot.book;
    if (book?.thinning_until != null && openBookBinding(book, project.openContext?.instance ?? null) === null) {
      return { ...snapshot, ask, book: { ...book, thinning_until: null } };
    }
    return ask === snapshot.ask ? snapshot : { ...snapshot, ask };
  }

  phase(text: string, timeout: SyncMessageKey): void {
    this.#cancelTimer?.();
    this.busyText = text;
    this.#cancelTimer = text ? later('sync.booksCall', 8_000, () => {
      this.busyText = '';
      if (this.current) this.line = ts(timeout);
    }) : null;
  }

  async run(text: string, timeout: SyncMessageKey, job: () => Promise<void>, waitForOutcome = false): Promise<void> {
    if (this.busy) return;
    this.#context = this.#capture();
    this.busy = true;
    this.line = '';
    if (waitForOutcome) this.busyText = text;
    else this.phase(text, timeout);
    try {
      await job();
    } finally {
      this.phase('', timeout);
      this.busy = false;
    }
  }

  async #workerReply(lane: 'fetch_done' | Answer | { request: string }, send: () => Promise<void>, strictSession = false): Promise<SyncSnapshot | null> {
    let session = syncStatus.snapshot?.worker_session;
    let baseline = typeof lane === 'object' ? 0 : syncStatus.snapshot?.[lane] ?? 0;
    let finish!: (value: SyncSnapshot | 'stopped' | null) => void;
    const reply = new Promise<SyncSnapshot | 'stopped' | null>((resolve) => { finish = resolve; });
    const stop = syncStatus.observe((value) => {
      if (value.run.kind === 'off') finish(value);
      else if (value.account === null) finish(null);
      else if (typeof lane === 'object' && 'request' in lane) {
        if (strictSession && value.worker_session !== session) finish('stopped');
        else if (value.enable_request === lane.request) finish(value);
      } else if (typeof lane === 'object') {
        if (value.worker_session !== session) finish('stopped');
        else if (value.answer_done?.question === lane.question && value.answer_done.submission === lane.submission) finish(value);
      } else {
        if (value.worker_session !== session) {
          session = value.worker_session;
          baseline = 0;
        }
        if (value[lane] > baseline) finish(value);
      }
    });
    const stopAccount = onSyncAccountChange(() => finish(null));
    const context = this.#context;
    const stopContext = $effect.root(() => {
      $effect(() => { if (!this.#current(context)) finish(null); });
    });
    try {
      const result = await Promise.race([send().then(() => reply), reply]);
      if (result === 'stopped' || result?.run.kind === 'off') throw new Error('Sync worker stopped');
      return result;
    } finally {
      stop();
      stopAccount();
      stopContext();
    }
  }

  async change(root: string, stopping: boolean, recovering: boolean, allowUpload: boolean): Promise<boolean> {
    this.retryBook = null;
    let needsUpload = false;
    const timeout = stopping ? 'sync.flow.io' : 'sync.books.enableIo';
    await this.run(ts(stopping ? 'sync.books.turningOff' : 'sync.books.turningOn'), timeout, async () => {
      try {
        const request = crypto.randomUUID();
        const reply = await this.#workerReply({ request },
          () => stopping ? sync.syncDisable(root, request) : sync.syncEnable(root, request, allowUpload), !stopping);
        if (!reply || !this.current) return;
        this.line = '';
        const ask = reply.ask;
        if (!stopping && ask?.kind === 'join_existing' && ask.id.kind === 'join_existing' && ask.project_id === project.info?.id) {
          this.#join = {
            context: this.#capture(), question: ask.question, worker: reply.worker_session,
            handle: ask.id.handle, recovery: recovering,
          };
          this.listVersion++;
        }
        needsUpload = await this.#applyEnable(reply, root, stopping, recovering) === 'needs_upload';
      } catch (error) {
        if (this.#current(this.#context)) {
          this.line = ts(recovering && error instanceof KalemError ? enableError(error.kind, false) : timeout);
        }
      }
    }, !stopping);
    return needsUpload;
  }

  async answerJoin(question: JoinAsk, root: string, choice: 'join' | 'cancel'): Promise<void> {
    const joining = choice === 'join';
    const timeout = 'sync.ask.sendFailed';
    const recovery = this.#join?.recovery ?? false;
    await this.run(joining ? ts('sync.ask.sending') : '', timeout, async () => {
      this.phase('', timeout);
      this.busyText = joining ? ts('sync.ask.sending') : '';
      if (joining) {
        this.#cancelTimer = later('sync.answerFeedback', 8_000, () => {
          if (this.current) this.busyText = ts('sync.ask.stillSending');
        });
      }
      try {
        const worker = this.#join?.worker;
        if (worker === undefined || this.join !== question) return;
        const submission = ++this.#submission;
        const reply = await this.#workerReply({ question: question.question, submission },
          () => sync.syncAnswer(question.id, choice, worker, question.question, submission));
        if (!reply || !this.current) return;
        if (reply.answer_done?.result !== 'accepted') {
          this.line = ts(reply.answer_done?.result === 'refused_stale' ? 'sync.ask.stale' : 'sync.ask.refused');
          return;
        }
        this.#join = null;
        this.line = '';
        if (joining) await this.#applyEnable(reply, root, false, recovery);
        else this.listVersion++;
      } catch {
        if (this.#current(this.#context)) this.line = ts(timeout);
      }
    });
  }

  async #applyEnable(reply: SyncSnapshot, root: string, stopping: boolean, recovery: boolean): Promise<'needs_upload' | void> {
    const enable = reply.enable;
    switch (enable.kind) {
      case 'working': return;
      case 'needs_upload': return 'needs_upload';
      case 'idle':
        if (stopping || !reply.ask) this.listVersion++;
        return;
      case 'reopen':
        if (!stopping) await this.#open({ root, fetched: false, recovery });
        return;
      case 'elsewhere':
        this.line = ts('sync.books.elsewhere');
        return;
      case 'failed':
        this.line = ts(enableError(enable.error.kind, stopping));
        return;
      default: assertNever(enable);
    }
  }

  async fetch(book: SyncBook, root: string, title: string): Promise<void> {
    this.phase(ts('sync.books.downloading', { title }), 'sync.books.fetchIo');
    try {
      const reply = await this.#workerReply('fetch_done', () => sync.syncFetchBook(book.handle, root));
      if (!reply || !this.current) return;
      this.line = '';
      const fetch = reply.fetch;
      switch (fetch.kind) {
        case 'idle':
        case 'fetching': return;
        case 'ready':
          await this.#open({ root: fetch.root, fetched: true });
          return;
        case 'elsewhere':
          this.line = ts('sync.books.elsewhere');
          return;
        case 'failed':
          this.line = ts(fetchError(fetch.error.kind));
          if (fetch.error.kind === 'not_found') this.listVersion++;
          return;
        default: assertNever(fetch);
      }
    } catch {
      if (this.#current(this.#context)) {
        this.line = ts('sync.books.fetchIo');
      }
    }
  }

  async #open(book: OpenBook): Promise<void> {
    const { root, fetched } = book;
    const failed = fetched ? 'sync.books.openFailed' : 'sync.books.reopenFailed';
    if (fetched) this.phase(ts('sync.busy.opening'), failed);
    else {
      this.phase('', failed);
      this.busyText = ts('sync.books.reopening');
    }
    let refusal: string | undefined;
    if (book.recovery) this.recoveryOpening = root;
    const opened = await project.open(root, {
      quiet: true,
      allowDiscard: false,
      onCloseRefused: (message) => { refusal = message; },
    }).catch(() => false);
    if (opened) {
      void update.markNoteSeen();
      this.line = '';
      this.retryBook = null;
      this.openVersion++;
      this.listVersion++;
    } else if (this.current) {
      this.retryBook = book;
      this.line = refusal ?? ts(failed);
    }
    this.recoveryOpening = null;
  }

  async retryOpen(): Promise<void> {
    const book = this.retryBook;
    if (!book || !this.current) return;
    await this.run('', 'sync.books.openFailed', () => this.#open(book));
  }
}

export const bookJobs = new BookJobs();
