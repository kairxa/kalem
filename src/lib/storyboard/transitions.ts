import type { EditorView } from '@codemirror/view';
import { editorSession } from '../stores/editorSession.svelte';
import { project } from '../stores/project.svelte';
import { flushStoryboardDrafts } from '../stores/sketchFlush';
import { parseStoryboard } from './index';
import { blockMutationBlocked } from './mutations';
import { panelDrafts } from './panelDrafts.svelte';
import { storyboardStore } from './store.svelte';
import { rawOffsetToCmPos } from './storeOps';

export interface GuardedTransitionOptions {
  allowBlocked?: boolean;
  onRevealUnresolved?: (blockIndex: number | null) => void;
}

function blurActiveInspectorField(): void {
  const active = document.activeElement;
  if (!(active instanceof HTMLElement)) return;
  if (active.closest('[data-testid="storyboard-inspector"]')) {
    active.blur();
  }
}

function revealBlockedUnresolved(
  liveParsed: ReturnType<typeof parseStoryboard>,
  unresolved: NonNullable<ReturnType<typeof panelDrafts.firstUnresolved>>,
  opts?: GuardedTransitionOptions,
): boolean {
  const targetBlocked = blockMutationBlocked(liveParsed, [unresolved.blockIndex]) !== null;
  if (opts?.allowBlocked && (unresolved.reason === 'blocked' || targetBlocked)) return true;
  const revealIdx =
    unresolved.blockIndex < liveParsed.blocks.length
      ? unresolved.blockIndex
      : liveParsed.blocks.length > 0
        ? 0
        : null;
  if (revealIdx !== null) storyboardStore.selectedBlock = revealIdx;
  opts?.onRevealUnresolved?.(revealIdx);
  panelDrafts.toastUnresolved(unresolved);
  return false;
}

export async function runGuardedStoryboardTransition(
  docId: string,
  action: () => void | Promise<void>,
  opts?: GuardedTransitionOptions,
): Promise<boolean> {
  const session = project.session;
  const openSeq = editorSession.openSeq;
  blurActiveInspectorField();
  const flushOk = await flushStoryboardDrafts();
  if (project.session !== session || editorSession.openSeq !== openSeq || editorSession.activeId !== docId) {
    return false;
  }
  const liveParsed = parseStoryboard(editorSession.bodyOf(docId) ?? '');
  const unresolved = panelDrafts.firstUnresolved(docId, storyboardStore.selectedBlock);
  if (unresolved) {
    if (!revealBlockedUnresolved(liveParsed, unresolved, opts)) return false;
  } else if (!flushOk) {
    const selIdx = storyboardStore.selectedBlock;
    const docBlocked = selIdx !== null && blockMutationBlocked(liveParsed, [selIdx]) !== null;
    if (!(opts?.allowBlocked && docBlocked)) {
      opts?.onRevealUnresolved?.(selIdx);
      return false;
    }
  }
  await action();
  return true;
}

export type SketchDraftGuardResult =
  | { ok: true }
  | { ok: false; redirectBlockIndex: number | null };

export async function checkSketchSheetDrafts(
  docId: string,
  activeBlockIndex: number,
  allowBlocked = false,
): Promise<SketchDraftGuardResult> {
  await panelDrafts.flushDoc(docId);
  const unresolved = panelDrafts.firstUnresolved(docId, activeBlockIndex);
  if (!unresolved) return { ok: true };
  const liveParsed = parseStoryboard(editorSession.bodyOf(docId) ?? '');
  const targetBlocked = blockMutationBlocked(liveParsed, [unresolved.blockIndex]) !== null;
  if (allowBlocked && (unresolved.reason === 'blocked' || targetBlocked)) {
    return { ok: true };
  }
  panelDrafts.toastUnresolved(unresolved);
  const liveBlk = liveParsed.blocks[unresolved.blockIndex];
  const canRedirect =
    unresolved.blockIndex !== activeBlockIndex &&
    Boolean(liveBlk && liveBlk.kind !== 'blank' && liveBlk.kind === unresolved.blockKind);
  return { ok: false, redirectBlockIndex: canRedirect ? unresolved.blockIndex : null };
}

export function openSketchFromScriptChip(
  view: EditorView,
  docId: string,
  rawPath: string,
  chipEl: HTMLElement,
): boolean {
  let pos: number;
  try {
    pos = view.posAtDOM(chipEl);
  } catch {
    return false;
  }
  const src = view.state.sliceDoc();
  const ast = parseStoryboard(src);
  const block = ast.blocks.find((b) => {
    if (b.kind === 'blank' || !b.rough || b.rough.path !== rawPath) return false;
    const from = rawOffsetToCmPos(src, b.rough.from);
    const to = rawOffsetToCmPos(src, b.rough.to);
    return from <= pos && pos <= to;
  });
  if (!block) return false;
  if (docId !== editorSession.activeId || storyboardStore.activeDocId !== docId) return false;
  const unresolved = panelDrafts.firstUnresolved(docId, block.index);
  if (unresolved) {
    storyboardStore.selectedBlock = unresolved.blockIndex < ast.blocks.length ? unresolved.blockIndex : block.index;
    panelDrafts.toastUnresolved(unresolved);
    return false;
  }
  storyboardStore.requestSketchForBlock(
    docId,
    storyboardStore.activeDocPath,
    block.index,
    storyboardStore.activeFormat,
    rawPath,
  );
  return true;
}
