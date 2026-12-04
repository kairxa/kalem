import { untrack } from 'svelte';
import { sync } from '../ipc/sync';
import type { SyncAsk } from '../ipc/types/SyncAsk';
import type { SyncChoice } from '../ipc/types/SyncChoice';
import type { SyncSnapshot } from '../ipc/types/SyncSnapshot';
import { project } from '../stores/project.svelte';
import { ui } from '../stores/ui.svelte';
import { later } from '../timers';
import { assertNever } from './assertNever';
import { ts, type SyncMessageKey } from './i18n';
import { syncStatus } from './status.svelte';

type EngineAsk = Exclude<SyncAsk, { kind: 'join_existing' }>;
type EngineChoice = Exclude<SyncChoice, 'join' | 'cancel'>;

const acceptedLine = {
  keep_both: 'sync.first.keptBoth',
  use_synced: 'sync.first.usedSynced',
  use_this: 'sync.first.usedThis',
  keep_them: 'sync.bulk.kept',
  delete_them: 'sync.bulk.deleted',
  reupload: 'sync.missing.uploaded',
  upload_older: 'sync.older.uploaded',
  dismiss: 'sync.missing.dismissed',
} satisfies Record<EngineChoice, SyncMessageKey>;

function eligible(ask: EngineAsk, choice: EngineChoice): boolean {
  switch (ask.kind) {
    case 'first_sync': return choice === 'keep_both' || choice === 'use_this' ||
      (choice === 'use_synced' && ask.cover.kind === 'verified');
    case 'bulk_delete': return choice === 'keep_them' || choice === 'delete_them';
    case 'remote_missing': return choice === 'reupload' || choice === 'dismiss';
    case 'older_copy': return choice === 'upload_older' || choice === 'dismiss';
    default: return assertNever(ask);
  }
}

type Pending = { context: string; key: string; worker: number; ask: EngineAsk; submission: number; choice: EngineChoice };

class AskJobs {
  aside = $state<string | null>(null);
  pending = $state.raw<Pending | null>(null);
  feedback = $state.raw<{ context: string; question: string | null; key: SyncMessageKey } | null>(null);
  announcement = $state('');
  #next = 0;
  #cancelDelay: (() => void) | undefined;
  #seen = $state.raw<{ number: string; project: number } | null>(null);

  get context(): string {
    return [project.session, syncStatus.accountEpoch, syncStatus.snapshot?.worker_session].join(':');
  }

  get ask(): EngineAsk | null {
    const snapshot = syncStatus.snapshot;
    const ask = snapshot?.ask;
    if (!project.info || project.busy || !snapshot?.account || snapshot.run.kind !== 'running' ||
      snapshot.stop === 'client_too_old' || !ask || ask.kind === 'join_existing') return null;
    if (this.#seen?.number === this.#number(snapshot) && this.#seen?.project !== project.session) return null;
    return ask;
  }

  get displayAsk(): EngineAsk | null {
    return this.ask ?? (this.pending?.context === this.context && !project.busy &&
      syncStatus.snapshot?.stop !== 'client_too_old' ? this.pending.ask : null);
  }

  get wrong(): 'live' | 'off' | null {
    const snapshot = syncStatus.snapshot;
    if (!project.info || !snapshot?.account || snapshot.run.kind !== 'running' ||
      snapshot.stop === 'client_too_old' || snapshot.ask) return null;
    if (project.openContext?.binding === 'mismatched' && !snapshot.bound) return 'off';
    return snapshot.book?.pause?.kind === 'different_book' ? (snapshot.bound ? 'live' : 'off') : null;
  }

  get key(): string | null {
    const ask = this.displayAsk;
    if (ask) return `${this.context}:${ask.question}`;
    if (this.wrong) return `${this.context}:wrong`;
    return null;
  }

  get line(): string {
    const feedback = this.feedback;
    return feedback?.context === this.context && (!this.key || feedback.question === this.key) ? ts(feedback.key) : '';
  }

  get sheetLine(): string {
    return this.feedback?.question === this.key ? this.line : '';
  }

  #number(snapshot: SyncSnapshot): string {
    return `${syncStatus.accountEpoch}:${snapshot.worker_session}:${snapshot.ask?.question}`;
  }

  start(): () => void {
    const stop = syncStatus.observe((snapshot) => this.#receive(snapshot));
    const dispose = $effect.root(() => {
      $effect(() => {
        const context = this.context;
        const snapshot = syncStatus.snapshot;
        const session = project.session;
        const opening = project.busy;
        const key = this.key;
        untrack(() => {
          if (this.pending && (this.pending.context !== context || !snapshot?.account ||
            snapshot.run.kind !== 'running')) this.#finish();
          if (this.aside !== key && (!opening || key || !this.aside?.startsWith(`${context}:`))) this.aside = null;
          if (this.feedback && (this.feedback.context !== context || (key && this.feedback.question !== key))) {
            this.feedback = null;
            this.announcement = '';
          }
          if (!opening && project.info && snapshot?.ask && snapshot.ask.kind !== 'join_existing' &&
            this.#seen?.number !== this.#number(snapshot)) {
            this.#seen = { number: this.#number(snapshot), project: session };
          }
        });
      });
    });
    return () => { stop(); dispose(); this.#finish(); };
  }

  async send(ask: EngineAsk, choice: EngineChoice): Promise<void> {
    const snapshot = syncStatus.snapshot;
    const key = this.key;
    if (!snapshot || !key || this.pending || this.ask !== ask || !eligible(ask, choice)) return;
    const pending = { context: this.context, key, worker: snapshot.worker_session,
      ask, submission: ++this.#next, choice };
    this.pending = pending;
    this.feedback = { context: pending.context, question: pending.key, key: 'sync.ask.sending' };
    this.announcement = '';
    this.#cancelDelay = later('sync.answerFeedback', 8_000, () => {
      if (this.pending === pending) this.feedback = { context: pending.context, question: pending.key, key: 'sync.ask.stillSending' };
    });
    try {
      await sync.syncAnswer(ask.id, choice, pending.worker, pending.ask.question, pending.submission);
    } catch {
      if (this.pending !== pending) return;
      this.#finish();
      if (pending.context === this.context) this.#say(pending, 'sync.ask.sendFailed');
    }
  }

  #receive(snapshot: SyncSnapshot): void {
    const pending = this.pending;
    if (!pending) return;
    if (pending.context !== this.context || snapshot.worker_session !== pending.worker ||
      snapshot.run.kind !== 'running' || !snapshot.account || snapshot.stop === 'client_too_old') {
      this.#finish();
      return;
    }
    const done = snapshot.answer_done;
    if (!done || done.question !== pending.ask.question || done.submission !== pending.submission) return;
    this.#finish();
    this.#say(pending, done.result === 'accepted' ? acceptedLine[pending.choice] :
      done.result === 'refused_stale' || this.key !== pending.key ? 'sync.ask.stale' : 'sync.ask.refused');
  }

  #say(pending: Pending, key: SyncMessageKey): void {
    this.feedback = { context: pending.context, question: key === 'sync.ask.stale' ? this.key : pending.key, key };
    if (!ui.settingsOpen || ui.settingsPage !== 'sync') this.announcement = ts(key);
  }

  #finish(): void {
    this.#cancelDelay?.();
    this.#cancelDelay = undefined;
    this.pending = null;
  }
}

export const askJobs = new AskJobs();
