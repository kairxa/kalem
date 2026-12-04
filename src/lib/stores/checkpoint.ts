import { ipc } from '../ipc';
import { later } from '../timers';

export const BLUR_CHECKPOINT_MS = 60_000;

export class BlurCheckpoint {
  #timer: (() => void) | null = null;

  constructor(
    private readonly active: () => boolean,
    private readonly ms = BLUR_CHECKPOINT_MS,
    private readonly run: () => Promise<unknown> = () => ipc.historyCheckpoint('blur'),
  ) {}

  blur(): void {
    this.cancel();
    if (!this.active()) return;
    this.#timer = later('history.blurCheckpoint', this.ms, () => {
      this.#timer = null;
      if (!this.active()) return;
      this.run().catch((e) => console.warn('[kalem] blur checkpoint', e));
    });
  }

  cancel(): void {
    this.#timer?.();
    this.#timer = null;
  }

  get pending(): boolean {
    return this.#timer !== null;
  }
}
