import { tick } from 'svelte';
import type { BinderNode, BinderTree, MetaPatch, ProjectInfo, TrashDeleted } from '../ipc';
import { t } from '../i18n';
import { firstManuscriptDoc } from '../app/navigation';

export function isComicProject(info: ProjectInfo | null | undefined): boolean {
  return !!info?.storyboard;
}

function collectComicTitles(nodes: readonly BinderNode[], titles: Set<string>, count: { n: number }): void {
  for (const node of nodes) {
    if (node.kind === 'doc') {
      titles.add(node.title.trim().toLowerCase());
      if (node.doc_type === 'comic') count.n++;
    }
    if (node.children.length) collectComicTitles(node.children, titles, count);
  }
}

function nextComicChapterTitle(tree: BinderTree | null): string {
  const titles = new Set<string>();
  const count = { n: 0 };
  if (tree) collectComicTitles(tree.manuscript.children, titles, count);
  let n = count.n + 1;
  while (n < 10_000) {
    const candidate = t('binder.comicChapterTitle', { n });
    if (!titles.has(candidate.trim().toLowerCase())) return candidate;
    n++;
  }
  return t('binder.comicChapterTitle', { n });
}

export function hasAnyLiveDoc(node: BinderNode | null | undefined): boolean {
  if (!node) return false;
  for (const child of node.children) {
    if (child.kind === 'doc') return true;
    if (child.children.length && hasAnyLiveDoc(child)) return true;
  }
  return false;
}

export function resolveCreateDocSpec(
  info: ProjectInfo | null | undefined,
  tree: BinderTree | null,
  docType?: 'prose' | 'comic',
): { title: string; meta: MetaPatch | undefined } {
  const effective = docType ?? (isComicProject(info) ? 'comic' : 'prose');
  if (effective === 'comic') {
    return { title: nextComicChapterTitle(tree), meta: { doc_type: 'comic' } };
  }
  if (docType === 'prose') {
    return { title: t('binder.untitledScene'), meta: { doc_type: 'prose' } };
  }
  return { title: t('binder.untitledScene'), meta: undefined };
}

export function formatTrashDeletedMessage(result: TrashDeleted): string {
  const n = result.unused_assets.length;
  const unused = n ? ' ' + (n === 1 ? t('trash.unusedImages1') : t('trash.unusedImages', { count: n })) : '';
  const k = result.kept.length;
  const kept = k ? ' ' + (k === 1 ? t('trash.kept1') : t('trash.kept', { count: k })) : '';
  return (result.checkpoint ? t('trash.deleted') : t('trash.deletedNoHistory')) + unused + kept;
}

export interface StarterOpenDeps {
  session: number;
  getSession: () => number;
  navSeq: number;
  getNavSeq: () => number;
  getView: () => string;
  isCompact: () => boolean;
  isBlocked: () => boolean;
  tree: BinderTree | null;
  findNode: (id: string) => { node: BinderNode; inTrash: boolean } | null;
  setSelected: (id: string) => void;
  getActiveId: () => string | null;
  openDoc: (id: string, opts: { shouldApply: () => boolean }) => Promise<unknown>;
  focusEditor: () => void;
  focusComicBoard: (id: string) => void;
}

export async function openStarterManuscriptDoc(d: StarterOpenDeps): Promise<void> {
  const first = firstManuscriptDoc(d.tree?.manuscript);
  if (!first) return;
  const canApply = () =>
    d.getSession() === d.session &&
    d.getNavSeq() === d.navSeq &&
    d.getView() === 'write' &&
    !d.getActiveId() &&
    !d.isBlocked();
  if (!canApply()) return;
  await d.openDoc(first, { shouldApply: canApply });
  if (d.getSession() !== d.session || d.getActiveId() !== first) return;
  d.setSelected(first);
  if (d.isCompact()) return;
  if (d.findNode(first)?.node.doc_type === 'comic') {
    d.focusComicBoard(first);
    return;
  }
  await tick();
  if (d.getSession() === d.session && d.getView() === 'write' && d.getActiveId() === first) d.focusEditor();
}

export interface MobileAutoOpenDeps extends StarterOpenDeps {
  savedId: string | null;
  openContents: () => void;
}

export async function openInitialMobileDoc(d: MobileAutoOpenDeps): Promise<void> {
  const canApply = (id?: string) => {
    if (d.getSession() !== d.session || d.getNavSeq() !== d.navSeq || !d.isCompact() || d.getView() !== 'write' || d.getActiveId() || d.isBlocked()) {
      return false;
    }
    if (!id) return true;
    const live = d.findNode(id);
    return !!live && !live.inTrash && live.node.kind === 'doc';
  };
  if (!canApply()) return;
  const savedHit = d.savedId ? d.findNode(d.savedId) : null;
  const target = savedHit && !savedHit.inTrash && savedHit.node.kind === 'doc' ? d.savedId : firstManuscriptDoc(d.tree?.manuscript);
  if (!target) {
    d.openContents();
    return;
  }
  await d.openDoc(target, { shouldApply: () => canApply(target) });
  if (d.getSession() === d.session && d.getActiveId() === target) d.setSelected(target);
}
