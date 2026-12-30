import { untrack } from 'svelte';
import { t } from '../i18n';
import { ipc, type BinderNode, type CodexEntry, type ResearchItem } from '../ipc';
import { binder } from './binder.svelte';
import { codex } from './codex.svelte';
import { deskDock } from './deskDock.svelte';
import { editorSession } from './editorSession.svelte';
import { project } from './project.svelte';
import { registerProjectRestoreHook } from './projectRestore';
import { research } from './research.svelte';
import { settings } from './settings.svelte';
import { ui } from './ui.svelte';

export const KEEP_BESIDE_TEXT_MIN = 420;
export const KEEP_BESIDE_PANE_MIN = 320;
const KEEP_BESIDE_PANE_DEFAULT = 380;
export const KEEP_BESIDE_PANE_MAX = 560;
export const KEEP_BESIDE_GUTTER = 48;
export const KEEP_BESIDE_HOST_MIN = KEEP_BESIDE_TEXT_MIN + KEEP_BESIDE_PANE_MIN + KEEP_BESIDE_GUTTER;
export const KEEP_BESIDE_DEFAULT_NEED = KEEP_BESIDE_TEXT_MIN + KEEP_BESIDE_PANE_DEFAULT + KEEP_BESIDE_GUTTER;

type KeepBesideTarget =
  | { kind: 'scene'; id: string }
  | { kind: 'codex'; id: string }
  | { kind: 'research'; key: string; path: string; id: string | null };

export type ResolvedKeepBeside =
  | { kind: 'scene'; id: string; docId: string; title: string; path: string; comic: boolean; node: BinderNode }
  | { kind: 'codex'; id: string; docId: string; title: string; path: string; entry: CodexEntry }
  | { kind: 'research'; key: string; docId: string | null; title: string; path: string; item: ResearchItem };

export function clampKeepBesideWidth(saved: number, fullW: number): number {
  const maxForHost = Math.max(KEEP_BESIDE_PANE_MIN, Math.min(KEEP_BESIDE_PANE_MAX, fullW - (KEEP_BESIDE_TEXT_MIN + KEEP_BESIDE_GUTTER)));
  return Math.max(KEEP_BESIDE_PANE_MIN, Math.min(maxForHost, Math.round(saved)));
}

function resolveActiveTarget(): KeepBesideTarget | null {
  const activeId = editorSession.activeId;
  if (!activeId) return null;
  const at = binder.find(activeId);
  if (at && at.node.kind === 'doc' && !at.inTrash) return { kind: 'scene', id: activeId };
  const entry = codex.find(activeId);
  if (entry) return { kind: 'codex', id: activeId };
  const note = research.items.find((item) => item.kind === 'note' && item.id === activeId);
  if (note && note.id) return { kind: 'research', key: note.id, path: note.path, id: note.id };
  return null;
}

class KeepBesideStore {
  target = $state<KeepBesideTarget | null>(null);
  hiddenByDock = $state(false);
  reloadSeq = $state(0);
  pinSeq = $state(0);
  deskWidth = $state(0);
  swapping = $state(false);

  #opSeq = 0;

  constructor() {
    project.onSession(() => {
      this.reset();
    });
    deskDock.registerPeer(
      'keepBeside',
      () => {
        if (this.target) {
          this.hiddenByDock = true;
          deskDock.releaseContentsFold('keepBeside');
        }
      },
      () => {
        if (this.target && this.hiddenByDock) {
          this.hiddenByDock = false;
          this.pinSeq++;
          this.#maybeHoldContentsFold();
        }
      },
      () => this.active,
    );
    registerProjectRestoreHook(() => {
      this.bumpReload();
      this.clearIfGone();
    });
  }

  get active(): boolean {
    return this.target !== null && !this.hiddenByDock;
  }

  get canSwap(): boolean {
    if (!this.active || this.swapping) return false;
    const resolved = this.resolveTarget();
    return Boolean(resolved?.docId && resolved.docId !== editorSession.activeId);
  }

  #shouldFoldContentsFor(fullW: number): boolean {
    return (
      (settings.contentsOpen || deskDock.hasFoldedContents) &&
      fullW > 0 &&
      fullW < KEEP_BESIDE_DEFAULT_NEED &&
      fullW + 300 >= KEEP_BESIDE_DEFAULT_NEED
    );
  }

  #maybeHoldContentsFold(): boolean {
    if (this.#shouldFoldContentsFor(this.deskWidth)) {
      deskDock.holdContentsFold('keepBeside');
      return true;
    }
    return false;
  }

  pin(target: KeepBesideTarget, opts: { fromRoom?: boolean } = {}): void {
    this.#opSeq++;
    this.target = target;
    this.hiddenByDock = false;
    this.pinSeq++;
    const wasContentsOpen = settings.contentsOpen;
    const willFold = this.#shouldFoldContentsFor(this.deskWidth);
    deskDock.claim('keepBeside', { holdFold: willFold });

    if (opts.fromRoom && ui.view !== 'write') {
      ui.toast(t('keepBeside.keptInRoom'), 'info', {
        action: {
          label: t('keepBeside.goToWrite'),
          run: () => {
            ui.view = 'write';
          },
        },
      });
    } else if (this.deskWidth > 0) {
      const effectiveW = this.deskWidth + (wasContentsOpen && willFold ? 300 : 0);
      if (effectiveW < KEEP_BESIDE_HOST_MIN) {
        ui.toast(t('keepBeside.widenToSee'));
      }
    }
  }

  pinScene(id: string, opts?: { fromRoom?: boolean }): void {
    const at = binder.find(id);
    if (!at || at.node.kind !== 'doc' || at.inTrash) {
      ui.toast(t('keepBeside.missing'));
      return;
    }
    this.pin({ kind: 'scene', id }, opts);
  }

  pinCodex(id: string, opts?: { fromRoom?: boolean }): void {
    if (!codex.find(id)) {
      ui.toast(t('keepBeside.missing'));
      return;
    }
    this.pin({ kind: 'codex', id }, opts);
  }

  pinResearch(item: ResearchItem, opts?: { fromRoom?: boolean }): void {
    this.pin({ kind: 'research', key: item.id ?? item.path, path: item.path, id: item.id }, opts);
  }

  pinActive(): boolean {
    const current = resolveActiveTarget();
    if (!current) return false;
    this.pin(current);
    return true;
  }

  reveal(): void {
    if (!this.target) return;
    this.hiddenByDock = false;
    this.pinSeq++;
    deskDock.claim('keepBeside', { holdFold: this.#shouldFoldContentsFor(this.deskWidth) });
  }

  close(): void {
    this.#opSeq++;
    this.target = null;
    this.hiddenByDock = false;
    deskDock.release('keepBeside');
  }

  bumpReload(): void {
    this.reloadSeq++;
  }

  setWidth(width: number): void {
    const clamped = Math.max(KEEP_BESIDE_PANE_MIN, Math.min(KEEP_BESIDE_PANE_MAX, Math.round(width)));
    settings.set('keepBesideWidth', clamped);
  }

  resolveTarget(): ResolvedKeepBeside | null {
    const cur = this.target;
    if (!cur) return null;
    if (cur.kind === 'scene') {
      const at = binder.find(cur.id);
      if (!at || at.node.kind !== 'doc' || at.inTrash) return null;
      return {
        kind: 'scene',
        id: cur.id,
        docId: cur.id,
        title: at.node.title,
        path: at.node.path,
        comic: at.node.doc_type === 'comic',
        node: at.node,
      };
    }
    if (cur.kind === 'codex') {
      const entry = codex.find(cur.id);
      if (!entry) return null;
      return {
        kind: 'codex',
        id: entry.id,
        docId: entry.id,
        title: entry.title,
        path: entry.path,
        entry,
      };
    }
    const item = cur.id
      ? (research.items.find((r) => r.id === cur.id) ?? null)
      : (research.items.find((r) => r.path === cur.path) ?? null);
    if (!item) return null;
    return {
      kind: 'research',
      key: item.id ?? item.path,
      docId: item.kind === 'note' ? item.id : null,
      title: item.title,
      path: item.path,
      item,
    };
  }

  clearIfGone(): boolean {
    if (!this.target) return false;
    if (this.resolveTarget()) return false;
    this.close();
    ui.toast(t('keepBeside.clearedMissing'));
    return true;
  }

  async swap(): Promise<boolean> {
    if (this.swapping) return false;
    const resolved = this.resolveTarget();
    if (!resolved) {
      this.clearIfGone();
      return false;
    }
    if (!resolved.docId) return false;
    if (resolved.docId === editorSession.activeId) return false;

    const inst = project.openContext?.instance ?? null;
    const prevTarget = resolveActiveTarget();
    const opSeq = ++this.#opSeq;
    this.swapping = true;
    try {
      await editorSession.open(resolved.docId, {
        shouldApply: () => this.#opSeq === opSeq && (project.openContext?.instance ?? null) === inst,
      });
      if (this.#opSeq !== opSeq || (project.openContext?.instance ?? null) !== inst) return false;
      if (editorSession.activeId !== resolved.docId) return false;

      if (resolved.kind === 'scene') {
        binder.selectedId = resolved.id;
      } else if (resolved.kind === 'research') {
        const latest = research.items.find((r) => r.id === resolved.docId);
        if (latest) research.current = latest.path;
      }

      if (prevTarget) {
        this.target = prevTarget;
        this.hiddenByDock = false;
      } else {
        this.close();
      }
      ui.view = 'write';
      editorSession.focus();
      return true;
    } finally {
      this.swapping = false;
    }
  }

  openInResearch(): void {
    const resolved = this.resolveTarget();
    if (!resolved || resolved.kind !== 'research') return;
    void research.open(resolved.item);
  }

  async readUnopenedDoc(docId: string, inst: string | null): Promise<string | null> {
    const read = await ipc.docRead(docId);
    if ((project.openContext?.instance ?? null) !== inst) return null;
    return read.body;
  }

  reset(): void {
    this.#opSeq++;
    untrack(() => {
      this.target = null;
      this.hiddenByDock = false;
      this.swapping = false;
      deskDock.release('keepBeside');
    });
  }
}

export const keepBeside = new KeepBesideStore();
