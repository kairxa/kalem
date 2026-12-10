import { t } from '../i18n';
import type { ComicFormat } from '../ipc/types/ComicFormat';
import { ui } from '../stores/ui.svelte';
import type { BlockKind } from './index';

export interface SketchTarget {
  docId: string;
  docPath: string;
  blockIndex: number;
  format: ComicFormat;
  initialUnderlayRel?: string | null;
  replaceRoughWithBlank?: boolean;
}

export interface SketchPrompt {
  docId: string;
  docPath: string;
  blockIndex: number;
  format: ComicFormat;
  roughRel: string;
  missing: boolean;
}

export type StoryboardViewMode = 'script' | 'storyboard' | 'read';

export interface HeldInspectorDraft {
  docId: string;
  blockIndex: number;
  blockKind: BlockKind;
  baseLabel: string | null;
  labelDraft: string;
}

export class HeldDraftBag {
  #map = new Map<string, HeldInspectorDraft>();
  #session = -1;

  #ensure(session: number): void {
    if (session !== this.#session) {
      this.#map.clear();
      this.#session = session;
    }
  }

  #key(docId: string, blockIndex: number, blockKind: BlockKind): string {
    return `${docId}:${blockIndex}:${blockKind}`;
  }

  get(session: number, docId: string, blockIndex: number, blockKind: BlockKind): HeldInspectorDraft | undefined {
    this.#ensure(session);
    return this.#map.get(this.#key(docId, blockIndex, blockKind));
  }

  set(session: number, entry: HeldInspectorDraft): void {
    this.#ensure(session);
    this.#map.set(this.#key(entry.docId, entry.blockIndex, entry.blockKind), entry);
  }

  delete(session: number, docId: string, blockIndex: number, blockKind: BlockKind): void {
    this.#ensure(session);
    this.#map.delete(this.#key(docId, blockIndex, blockKind));
  }

  remap(session: number, docId: string, mapIndex: (idx: number) => number | null): void {
    this.#ensure(session);
    const moved: HeldInspectorDraft[] = [];
    for (const [key, entry] of this.#map) {
      if (entry.docId !== docId) continue;
      this.#map.delete(key);
      const nextIdx = mapIndex(entry.blockIndex);
      if (nextIdx !== null && nextIdx >= 0) {
        moved.push({ ...entry, blockIndex: nextIdx });
      }
    }
    for (const entry of moved) {
      this.#map.set(this.#key(entry.docId, entry.blockIndex, entry.blockKind), entry);
    }
  }

  clear(): void {
    this.#map.clear();
    this.#session = -1;
  }
}

export function aspectRatioCss(format: ComicFormat, isSpread: boolean): string {
  const h = format === 'comic' ? 1500 : 1414;
  return `${isSpread ? 2000 : 1000} / ${h}`;
}

export function toRelativeRoughLink(docPath: string, assetRelPath: string): string {
  const docDir = docPath.split('/').slice(0, -1);
  const assetParts = assetRelPath.split('/');
  const assetDir = assetParts.slice(0, -1);
  let common = 0;
  while (common < docDir.length && common < assetDir.length && docDir[common] === assetDir[common]) {
    common++;
  }
  const ups = Array.from({ length: docDir.length - common }, () => '..');
  return [...ups, ...assetParts.slice(common)].join('/');
}

export function remapReorderIndex(index: number, from: number, to: number): number {
  if (index === from) return to;
  if (from < to && index > from && index <= to) return index - 1;
  if (to < from && index >= to && index < from) return index + 1;
  return index;
}

export function fileToBase64(file: File): Promise<string> {
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onerror = () => reject(new Error('Failed to read image file'));
    reader.onload = () => {
      const s = typeof reader.result === 'string' ? reader.result : '';
      const comma = s.indexOf(',');
      resolve(comma >= 0 ? s.slice(comma + 1) : s);
    };
    reader.readAsDataURL(file);
  });
}

export function reportRoughError(err: unknown): void {
  const msg = err instanceof Error ? err.message : typeof err === 'string' ? err : '';
  if (msg.includes('decode_too_large')) {
    ui.toast(t('storyboard.errDecodeTooLarge'), 'error');
    return;
  }
  if (msg.toLowerCase().includes('heic')) {
    ui.toast(t('storyboard.errHeic'), 'error');
    return;
  }
  ui.report(err);
}
