import type { ChangeSet, ChangeSpec, EditorState } from '@codemirror/state';
import type { EditorView } from '@codemirror/view';
import { SvelteSet } from 'svelte/reactivity';
import type { CommentInfo } from './dialect/state';
import type { CompileScope } from '../ipc';
import type { Suggestion } from './suggestions';

export interface NoteTag {
  label: () => string;
}

const tags = new SvelteSet<NoteTag & { tag: string }>();

export function registerNoteTag(tag: string, def: NoteTag): () => void {
  const t = { ...def, tag };
  tags.add(t);
  return () => void tags.delete(t);
}

export function noteTag(text: string): { tag: string; def?: NoteTag; rest: string } | null {
  const m = /^@([a-z]{1,16}):/.exec(text);
  return m && { tag: m[1], def: [...tags].find((t) => t.tag === m[1]), rest: text.slice(m[0].length).trimStart() };
}

export interface Resolve {
  view: EditorView;
  state: EditorState;
  accept: boolean;
  spans: { span: Suggestion; follower: CommentInfo | null }[];
  undoable: boolean;
  applied?: ChangeSet;
}

export interface ResolveListener {
  changes?: (r: Resolve) => ChangeSpec[];
  after?: (r: Resolve, state: EditorState) => unknown;
}

export const resolveListeners = new Set<ResolveListener>();

export function onSuggestionResolve(l: ResolveListener): () => void {
  resolveListeners.add(l);
  return () => void resolveListeners.delete(l);
}

export type CompileCheck = (scope: CompileScope) => Promise<string[]>;

export const compileChecks = new Set<CompileCheck>();

export function registerCompileCheck(fn: CompileCheck): () => void {
  compileChecks.add(fn);
  return () => void compileChecks.delete(fn);
}
