import type { AiModelRef } from './ipc';

export const FRESH_IDLE_MS = 60_000;
export const FRESH_BACKOFF_MS = 5 * 60_000;
export const FRESH_BACKOFF_MAX_MS = 60 * 60_000;

export type FreshReady = AiModelRef | 'wait' | null;

export interface FreshDeps {
  ready(): Promise<FreshReady>;
  run(model: AiModelRef): Promise<void>;
  setTimeout(fn: () => void, ms: number): number;
  clearTimeout(id: number): void;
}

export class KeepFresh {
  #deps: FreshDeps;
  #timer: number | null = null;

  constructor(deps: FreshDeps) {
    this.#deps = deps;
  }

  get pending(): boolean {
    return this.#timer !== null;
  }

  async saved(): Promise<void> {
    let ready: FreshReady = null;
    try {
      ready = await this.#deps.ready();
    } catch {
      ready = null;
    }
    if (ready) this.#arm();
  }

  key(): void {
    if (this.#timer !== null) this.#arm();
  }

  stop(): void {
    if (this.#timer !== null) this.#deps.clearTimeout(this.#timer);
    this.#timer = null;
  }

  #arm(): void {
    this.stop();
    this.#timer = this.#deps.setTimeout(() => void this.#fire(), FRESH_IDLE_MS);
  }

  async #fire(): Promise<void> {
    this.#timer = null;
    let ready: FreshReady = null;
    try {
      ready = await this.#deps.ready();
    } catch {
      return;
    }
    if (this.#timer !== null || !ready) return;
    if (ready === 'wait') this.#arm();
    else await this.#deps.run(ready);
  }
}
