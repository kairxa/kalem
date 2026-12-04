import type { BinderTree, ProjectInfo } from '../ipc';
import { locate } from '../stores/tree';

export type ContextLevel = 'book' | 'part' | 'chapter';

export interface ContextItem {
  level: ContextLevel;
  id: string;
  title: string;
  text: string;
}

const filled = (s: string | null | undefined): s is string => typeof s === 'string' && s.trim() !== '';

export function contextLevels(tree: BinderTree | null, info: Pick<ProjectInfo, 'logline'> | null, docId: string): ContextItem[] {
  if (!tree) return [];
  const at = locate(tree, docId);
  if (!at || at.inTrash || at.node.kind !== 'doc') return [];
  const root = tree.manuscript.id;
  const chapter = at.parent && at.parent.id !== root ? at.parent : null;
  const up = chapter ? locate(tree, chapter.id) : null;
  const part = up?.parent && up.parent.id !== root ? up.parent : null;
  const out: ContextItem[] = [];
  if (filled(info?.logline)) out.push({ level: 'book', id: '', title: '', text: info.logline.trim() });
  if (part && filled(part.synopsis)) out.push({ level: 'part', id: part.id, title: part.title, text: part.synopsis.trim() });
  if (chapter && filled(chapter.synopsis)) out.push({ level: 'chapter', id: chapter.id, title: chapter.title, text: chapter.synopsis.trim() });
  return out;
}
