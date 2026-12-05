import type { GrammarLint } from './text';
import type { WorkerConfig, WorkerRequest, WorkerResponse } from './grammarWorker';

export type { GrammarLint, WorkerConfig };

export interface GrammarLintResult {
  docId: string;
  seq: number;
  body: string;
  lints: GrammarLint[];
  skippedIndonesian: number;
}

export class GrammarClient {
  #worker: Worker | null = null;
  #ready = false;
  #readyPromise: Promise<void> | null = null;
  #resolveReady: (() => void) | null = null;
  #rejectReady: ((err: Error) => void) | null = null;
  #onLints: (res: GrammarLintResult) => void;
  #onError: (message: string) => void;

  constructor(onLints: (res: GrammarLintResult) => void, onError: (message: string) => void) {
    this.#onLints = onLints;
    this.#onError = onError;
  }

  get ready(): boolean {
    return this.#ready;
  }

  async init(wasmBase64: string | null, idGrammarJson: string | null, config: WorkerConfig): Promise<void> {
    this.terminate();
    const worker = new Worker(new URL('./grammarWorker.ts', import.meta.url), { type: 'module' });
    this.#worker = worker;
    this.#ready = false;
    this.#readyPromise = new Promise<void>((resolve, reject) => {
      this.#resolveReady = resolve;
      this.#rejectReady = reject;
    });

    worker.onmessage = (event: MessageEvent<WorkerResponse>) => {
      const msg = event.data;
      if (msg.type === 'ready') {
        this.#ready = true;
        this.#resolveReady?.();
        this.#resolveReady = null;
        this.#rejectReady = null;
      } else if (msg.type === 'lints') {
        this.#onLints({
          docId: msg.docId,
          seq: msg.seq,
          body: msg.body,
          lints: msg.lints,
          skippedIndonesian: msg.skippedIndonesian,
        });
      } else if (msg.type === 'error') {
        const wasReady = this.#ready;
        if (!wasReady && this.#rejectReady) {
          this.#rejectReady(new Error(msg.message));
          this.#resolveReady = null;
          this.#rejectReady = null;
        }
        this.terminate();
        this.#onError(msg.message);
      }
    };

    worker.onerror = (event) => {
      const message = event.message || 'grammar worker error';
      if (!this.#ready && this.#rejectReady) {
        this.#rejectReady(new Error(message));
        this.#resolveReady = null;
        this.#rejectReady = null;
      }
      this.terminate();
      this.#onError(message);
    };

    worker.onmessageerror = () => {
      const message = 'grammar worker message error';
      if (!this.#ready && this.#rejectReady) {
        this.#rejectReady(new Error(message));
        this.#resolveReady = null;
        this.#rejectReady = null;
      }
      this.terminate();
      this.#onError(message);
    };

    const req: WorkerRequest = { type: 'init', wasmBase64, idGrammarJson, config };
    worker.postMessage(req);
    return this.#readyPromise;
  }

  configure(config: WorkerConfig): void {
    if (!this.#worker || !this.#ready) return;
    const req: WorkerRequest = { type: 'configure', config };
    this.#worker.postMessage(req);
  }

  lint(docId: string, seq: number, body: string): void {
    if (!this.#worker || !this.#ready) return;
    const req: WorkerRequest = { type: 'lint', docId, seq, body };
    this.#worker.postMessage(req);
  }

  terminate(): void {
    this.#worker?.terminate();
    this.#worker = null;
    this.#ready = false;
    this.#readyPromise = null;
    this.#resolveReady = null;
    this.#rejectReady = null;
  }
}
