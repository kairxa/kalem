import { setVeilMode } from '../editor/setup';
import type { VeilScope } from '../editor/extensions/veil';
import { later } from '../timers';
import { project } from './project.svelte';
import { settings } from './settings.svelte';
import { ui } from './ui.svelte';

const PEEK_HOLD_MS = 180;

class DraftingStore {
  veilActive = $state(false);
  veilPeeking = $state(false);
  veilOwnedBySprint = false;
  #cancelPeekTimer: (() => void) | null = null;
  #veilListeners = new Set<(active: boolean) => void>();

  onVeilChange(fn: (active: boolean) => void): () => void {
    this.#veilListeners.add(fn);
    return () => this.#veilListeners.delete(fn);
  }

  #notifyVeil(): void {
    for (const fn of this.#veilListeners) fn(this.veilActive);
  }

  constructor() {
    ui.registerFocusListener((on) => {
      if (!on) this.clearVeil();
      else this.#syncEditor();
    });
    project.onSession(() => {
      this.reset();
    });
  }

  get effectiveVeil(): VeilScope | null {
    return ui.focus && this.veilActive && !this.veilPeeking ? settings.veilScope : null;
  }

  #syncEditor(): void {
    setVeilMode(ui.focus && this.veilActive ? settings.veilScope : null);
  }

  #cancelPeekHold(): void {
    this.#cancelPeekTimer?.();
    this.#cancelPeekTimer = null;
  }

  setVeil(on: boolean, bySprint = false): void {
    if (!on) {
      this.veilOwnedBySprint = false;
      this.clearVeil();
      return;
    }
    if (!bySprint) this.veilOwnedBySprint = false;
    this.veilActive = true;
    this.veilPeeking = false;
    this.#cancelPeekHold();
    this.#syncEditor();
    this.#notifyVeil();
  }

  toggleVeil(): void {
    this.setVeil(!this.veilActive);
  }

  setVeilScope(scope: VeilScope): void {
    settings.set('veilScope', scope);
    this.veilOwnedBySprint = false;
    if (this.veilActive) this.#syncEditor();
  }

  claimVeilForSprint(): void {
    if (!this.veilActive) {
      this.veilOwnedBySprint = true;
      this.setVeil(true, true);
    }
  }

  releaseVeilFromSprint(): void {
    if (!this.veilOwnedBySprint) return;
    this.veilOwnedBySprint = false;
    this.clearVeil();
  }

  armAltPeek(): void {
    if (!ui.focus || !this.veilActive || this.veilPeeking || this.#cancelPeekTimer) return;
    this.#cancelPeekTimer = later('drafting.peekHold', PEEK_HOLD_MS, () => {
      this.#cancelPeekTimer = null;
      if (ui.focus && this.veilActive) this.veilPeeking = true;
    });
  }

  startImmediatePeek(): void {
    if (!ui.focus || !this.veilActive) return;
    this.#cancelPeekHold();
    this.veilPeeking = true;
  }

  stopPeek(): void {
    this.#cancelPeekHold();
    if (this.veilPeeking) this.veilPeeking = false;
  }

  clearVeil(): void {
    this.#cancelPeekHold();
    this.veilActive = false;
    this.veilPeeking = false;
    this.veilOwnedBySprint = false;
    ui.veilPopoverOpen = false;
    this.#syncEditor();
    this.#notifyVeil();
  }

  reset(): void {
    this.clearVeil();
  }
}

export const drafting = new DraftingStore();
