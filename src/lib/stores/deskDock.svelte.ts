import { settings } from './settings.svelte';

interface DockPeer {
  yieldDock: () => void;
  restoreDock?: () => void;
}

class DeskDockStore {
  #peers = new Map<string, DockPeer>();
  #yieldedBy = new Map<string, string>();
  #foldHolders = new Set<string>();
  #foldedContents = false;
  #clearLens: (() => boolean) | null = null;

  registerLensClear(fn: () => boolean): void {
    this.#clearLens = fn;
  }

  clearActiveLens(): boolean {
    return this.#clearLens ? this.#clearLens() : false;
  }

  registerPeer(id: string, yieldDock: () => void, restoreDock?: () => void): () => void {
    const entry: DockPeer = { yieldDock, restoreDock };
    this.#peers.set(id, entry);
    return () => {
      if (this.#peers.get(id) === entry) this.#peers.delete(id);
      this.#yieldedBy.delete(id);
      this.release(id);
    };
  }

  claim(id: string, opts: { holdFold?: boolean } = {}): void {
    this.#yieldedBy.delete(id);
    if (opts.holdFold) {
      this.holdContentsFold(id);
    }
    for (const [other, peer] of this.#peers) {
      if (other !== id) {
        this.#yieldedBy.set(other, id);
        peer.yieldDock();
      }
    }
  }

  release(id: string): void {
    const toRestore: string[] = [];
    for (const [other, owner] of this.#yieldedBy) {
      if (owner === id) toRestore.push(other);
    }
    for (const other of toRestore) {
      this.#yieldedBy.delete(other);
      this.#peers.get(other)?.restoreDock?.();
    }
    this.releaseContentsFold(id);
  }

  holdContentsFold(id: string): void {
    this.#foldHolders.add(id);
    if (settings.contentsOpen) {
      settings.hold('contentsOpen', false);
      this.#foldedContents = true;
    }
  }

  releaseContentsFold(id: string): void {
    if (!this.#foldHolders.delete(id)) return;
    if (this.#foldHolders.size === 0 && this.#foldedContents && !settings.contentsOpen) {
      settings.hold('contentsOpen', true);
    }
    if (this.#foldHolders.size === 0) {
      this.#foldedContents = false;
    }
  }

  userOpenedContents(): void {
    if (settings.contentsOpen) {
      this.#foldedContents = false;
    }
  }

  get hasFoldedContents(): boolean {
    return this.#foldedContents;
  }

  resetForTests(): void {
    this.#yieldedBy.clear();
    this.#foldHolders.clear();
    this.#foldedContents = false;
  }
}

export const deskDock = new DeskDockStore();
