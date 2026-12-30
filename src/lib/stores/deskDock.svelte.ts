import { settings } from './settings.svelte';

interface DockPeer {
  yieldDock: () => void;
  restoreDock?: () => void;
  isActive?: () => boolean;
}

class DeskDockStore {
  #peers = new Map<string, DockPeer>();
  #yieldedBy = new Map<string, string>();
  #foldHolders = new Set<string>();
  #foldedContents = false;
  #clearLens: (() => boolean) | null = null;
  #hasSceneOpsModal: (() => boolean) | null = null;
  #dismissSceneOpsModal: (() => boolean) | null = null;
  #deskModals = new Map<string, { isOpen: () => boolean; dismiss: () => boolean }>();
  #deskModalRev = $state(0);
  #inDeskBack = new Map<string, { isOpen: () => boolean; dismiss: () => boolean }>();
  #inDeskBackRev = $state(0);
  #closeCuttings: (() => boolean) | null = null;
  #stopReadAloud: (() => boolean) | null = null;
  #chapterFlowOpen: (() => boolean) | null = null;
  #closeChapterFlow: (() => boolean) | null = null;

  registerLensClear(fn: () => boolean): void {
    this.#clearLens = fn;
  }

  clearActiveLens(): boolean {
    return this.#clearLens ? this.#clearLens() : false;
  }

  registerSceneOpsModal(fn: () => boolean, dismiss?: () => boolean): void {
    this.#hasSceneOpsModal = fn;
    this.#dismissSceneOpsModal = dismiss ?? null;
    this.registerDeskModal('sceneOps', fn, dismiss ?? (() => false));
  }

  registerDeskModal(id: string, isOpen: () => boolean, dismiss: () => boolean): () => void {
    const entry = { isOpen, dismiss };
    this.#deskModals.set(id, entry);
    this.#deskModalRev += 1;
    return () => {
      if (this.#deskModals.get(id) === entry && this.#deskModals.delete(id)) {
        this.#deskModalRev += 1;
      }
    };
  }

  hasDeskModal(): boolean {
    void this.#deskModalRev;
    for (const entry of this.#deskModals.values()) {
      if (entry.isOpen()) return true;
    }
    return false;
  }

  dismissDeskModal(): boolean {
    void this.#deskModalRev;
    const entries = [...this.#deskModals.values()].reverse();
    for (const entry of entries) {
      if (entry.isOpen() && entry.dismiss()) return true;
    }
    return false;
  }

  registerInDeskBack(id: string, isOpen: () => boolean, dismiss: () => boolean): () => void {
    const entry = { isOpen, dismiss };
    this.#inDeskBack.set(id, entry);
    this.#inDeskBackRev += 1;
    return () => {
      if (this.#inDeskBack.get(id) === entry && this.#inDeskBack.delete(id)) {
        this.#inDeskBackRev += 1;
      }
    };
  }

  hasInDeskBack(): boolean {
    void this.#inDeskBackRev;
    for (const entry of this.#inDeskBack.values()) {
      if (entry.isOpen()) return true;
    }
    return false;
  }

  dismissInDeskBack(): boolean {
    void this.#inDeskBackRev;
    const entries = [...this.#inDeskBack.values()].reverse();
    for (const entry of entries) {
      if (entry.isOpen() && entry.dismiss()) return true;
    }
    return false;
  }

  hasSceneOpsModal(): boolean {
    return this.#hasSceneOpsModal ? this.#hasSceneOpsModal() : false;
  }

  dismissSceneOpsModal(): boolean {
    return this.#dismissSceneOpsModal ? this.#dismissSceneOpsModal() : false;
  }

  registerCuttingsClose(fn: () => boolean): void {
    this.#closeCuttings = fn;
  }

  closeCuttingsIfActive(): boolean {
    return this.#closeCuttings ? this.#closeCuttings() : false;
  }

  registerReadAloudStop(fn: () => boolean): void {
    this.#stopReadAloud = fn;
  }

  stopReadAloudIfVisible(): boolean {
    return this.#stopReadAloud ? this.#stopReadAloud() : false;
  }

  registerChapterFlow(isOpen: () => boolean, close: () => boolean): void {
    this.#chapterFlowOpen = isOpen;
    this.#closeChapterFlow = close;
  }

  isChapterFlowOpen(): boolean {
    return this.#chapterFlowOpen ? this.#chapterFlowOpen() : false;
  }

  closeChapterFlowIfOpen(): boolean {
    return this.#closeChapterFlow ? this.#closeChapterFlow() : false;
  }

  registerPeer(
    id: string,
    yieldDock: () => void,
    restoreDock?: () => void,
    isActive?: () => boolean,
  ): () => void {
    const entry: DockPeer = { yieldDock, restoreDock, isActive };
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
    let yieldedActive: string | null = null;
    for (const [other, peer] of this.#peers) {
      if (other !== id) {
        const wasActive = Boolean(peer.restoreDock) && (peer.isActive ? peer.isActive() : false);
        if (wasActive && yieldedActive === null) {
          yieldedActive = other;
        }
        peer.yieldDock();
      }
    }
    if (yieldedActive !== null) {
      for (const [other, owner] of [...this.#yieldedBy]) {
        if (owner === id) this.#yieldedBy.delete(other);
      }
      this.#yieldedBy.set(yieldedActive, id);
    }
  }

  release(id: string): void {
    let winner: string | null = null;
    for (const [other, owner] of [...this.#yieldedBy]) {
      if (owner === id) {
        this.#yieldedBy.delete(other);
        if (winner === null) winner = other;
      }
    }
    if (winner !== null) {
      this.#peers.get(winner)?.restoreDock?.();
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
