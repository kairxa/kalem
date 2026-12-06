import { GrammarEngine, type WorkerConfig } from './grammarEngine';
import type { GrammarLint } from './text';

export type { WorkerConfig };

export type WorkerRequest =
  | { type: 'init'; wasmBase64: string | null; idGrammarJson: string | null; config: WorkerConfig }
  | { type: 'configure'; config: WorkerConfig }
  | { type: 'lint'; docId: string; seq: number; body: string };

export type WorkerResponse =
  | { type: 'ready' }
  | { type: 'error'; message: string }
  | { type: 'lints'; docId: string; seq: number; lints: GrammarLint[]; skippedIndonesian: number };

const engine = new GrammarEngine();

const errorOf = (err: unknown): WorkerResponse => ({
  type: 'error',
  message: err instanceof Error ? err.message : String(err),
});

self.onmessage = (event: MessageEvent<WorkerRequest>) => {
  const msg = event.data;
  if (msg.type === 'init') {
    void engine
      .init(msg.wasmBase64, msg.idGrammarJson, msg.config)
      .then(() => self.postMessage({ type: 'ready' } satisfies WorkerResponse))
      .catch((err: unknown) => self.postMessage(errorOf(err)));
  } else if (msg.type === 'configure') {
    engine.configure(msg.config);
  } else if (msg.type === 'lint') {
    try {
      const { lints, skippedIndonesian } = engine.lintBody(msg.body);
      self.postMessage({ type: 'lints', docId: msg.docId, seq: msg.seq, lints, skippedIndonesian } satisfies WorkerResponse);
    } catch (err: unknown) {
      self.postMessage(errorOf(err));
    }
  }
};
