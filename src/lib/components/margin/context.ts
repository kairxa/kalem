import type { AnchorAlign } from './layout';

export type NoteAnchor =
  | { type: 'pos'; pos: number }
  | { type: 'el'; el: () => Element | null; align: AnchorAlign };

export interface NoteSpec {
  id: string;
  kind: string;
  ink: string;
  anchor: NoteAnchor;
  order: number;
  pinned?: boolean;
  anchorEls?: () => Element[];
}

export type HotSource = 'anchor' | 'note' | 'focus' | 'api';

export interface NoteView {
  top: number;
  hidden: boolean;
  placed: boolean;
  hot: boolean;
  instant: boolean;
}

export interface NotesLayer {
  register(spec: () => NoteSpec, el: HTMLElement, view: NoteView): () => void;
  schedule(instant?: boolean): void;
  setHot(id: string, on: boolean, source?: HotSource): void;
}

export const NOTES_LAYER = Symbol('kalem.margin-notes');
