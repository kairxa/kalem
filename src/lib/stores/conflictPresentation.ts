import type { ConflictInfo } from '../ipc';

export interface ConflictPresentation {
  filter: string;
  all: string;
  gone: string;
  order: string;
  itemUnavailable: string;
  emptyOrder: string;
  invalidOrder: string;
  metadata: string;
  stale: string;
  failed: string;
  cleanup: string;
  retryCleanup: string;
  prepared: (choice: string) => string;
  finishPrepared: string;
  discardPrepared: string;
  firstPending: string;
  unsafe: string;
  labels: (info: ConflictInfo, recoveryOnly: boolean) => {
    current: string;
    saved: string;
    keep: string;
    take: string;
    confirmKeep: string;
    confirmTake: string;
    kept: string;
    taken: string;
    intro: string;
  };
  position: (title: string, position: number, total: number) => string;
}
