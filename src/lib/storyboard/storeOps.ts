import { EditorView } from '@codemirror/view';
import { tick } from 'svelte';
import { editorView } from '../editor/codemirror';
import { t } from '../i18n';
import { ipc } from '../ipc';
import type { ComicDocMeta } from '../ipc/types/ComicDocMeta';
import type { ComicMetaPatch } from '../ipc/types/ComicMetaPatch';
import type { RefreshDecision } from '../ipc/types/RefreshDecision';
import type { RefreshScanPlan } from '../ipc/types/RefreshScanPlan';
import type { UnusedRoughInfo } from '../ipc/types/UnusedRoughInfo';
import { mobile } from '../mobile/hooks.svelte';
import { binder } from '../stores/binder.svelte';
import { editorSession } from '../stores/editorSession.svelte';
import { project } from '../stores/project.svelte';
import { ui } from '../stores/ui.svelte';
import { parseStoryboard, type StoryboardDoc } from './index';
import { blockMutationBlocked, buildRefreshTransaction, refreshAlreadyApplied } from './mutations';

export function checkAttachAllowedOp(docId: string, blockIndex: number): boolean {
  const body = editorSession.stateOf(docId)?.sliceDoc();
  if (body === undefined) return true;
  const parsed = parseStoryboard(body);
  const blk = parsed.blocks[blockIndex];
  if (!blk || blk.kind === 'blank') return false;
  const blocked = blockMutationBlocked(parsed, [blockIndex]);
  if (blocked === 'conflict') {
    ui.toast(t('storyboard.conflictNotice'), 'warn');
    return false;
  }
  if (blocked === 'unterminated') {
    ui.toast(t('storyboard.unterminatedCommentNotice'), 'warn');
    return false;
  }
  if (blocked === 'critic') {
    ui.toast(t('storyboard.criticBoundaryNotice'), 'warn');
    return false;
  }
  return true;
}

export function blockIndexAtCaret(parsed: StoryboardDoc | null, pos: number): number | null {
  const blocks = parsed?.blocks;
  if (!blocks || !blocks.length) return null;
  let found = 0;
  for (let i = 0; i < blocks.length; i++) {
    if (blocks[i].from <= pos) found = i;
    else break;
  }
  return found;
}

export function rawOffsetToCmPos(rawText: string, rawOffset: number): number {
  const clamped = Math.max(0, Math.min(rawText.length, rawOffset));
  let crlf = 0;
  for (let i = 0; i < clamped; i++) {
    if (rawText.charCodeAt(i) === 13 && rawText.charCodeAt(i + 1) === 10) crlf++;
  }
  return clamped - crlf;
}

export async function scrollScriptToBlock(
  docId: string,
  blockIndex: number,
  cachedParsed: StoryboardDoc | null,
  posOverride?: number,
): Promise<void> {
  await tick();
  if (editorSession.activeId !== docId) return;
  const view = editorView();
  if (!view) return;
  const rawBody = view.state.sliceDoc();
  const cur = cachedParsed ?? parseStoryboard(rawBody);
  const blk = cur.blocks[blockIndex];
  const rawPos = posOverride ?? blk?.from ?? 0;
  const cmPos = rawOffsetToCmPos(rawBody, rawPos);
  const clamped = Math.max(0, Math.min(view.state.doc.length, cmPos));
  view.dispatch({
    selection: { anchor: clamped },
    effects: EditorView.scrollIntoView(clamped, { y: 'center' }),
  });
  if (!mobile.active) view.focus();
}

export async function updateLayoutOp(docId: string, patch: ComicMetaPatch): Promise<boolean> {
  const node = binder.find(docId)?.node;
  if (!node) return false;
  const prev: ComicDocMeta = { ...(node.comic ?? {}) };
  const ok = await binder.setMeta(docId, { comic: patch });
  if (!ok) return false;
  ui.toast(t('storyboard.layoutUpdated'), 'info', {
    action: {
      label: t('storyboard.undoLayout'),
      run: () => {
        void binder.setMeta(docId, {
          comic: {
            format: prev.format ?? null,
            first_page_side: prev.first_page_side ?? null,
            first_folio: prev.first_folio ?? null,
            page_target: prev.page_target ?? null,
          },
        });
      },
    },
  });
  return true;
}

export async function scanLinkedFolderOp(docId: string): Promise<RefreshScanPlan | null> {
  if (editorSession.isPaused) {
    ui.toast(t('storyboard.busyPaused'), 'info');
    return null;
  }
  const flushed = await editorSession.flush(docId, { force: true });
  if (!flushed || editorSession.isPaused) {
    ui.toast(t('storyboard.busyPaused'), 'error');
    return null;
  }
  return ipc.storyboardScanLinkedFolder(docId);
}

export async function applyAndCommitRefreshOp(
  docId: string,
  scanId: string,
  decisions: RefreshDecision[],
  refreshRoughs: () => Promise<void>,
): Promise<boolean> {
  const expectedSession = project.session;
  const docPath = binder.find(docId)?.node.path;
  if (!docPath) return false;
  if (editorSession.isPaused) {
    ui.toast(t('storyboard.busyPaused'), 'info');
    return false;
  }
  const res = await ipc.storyboardApplyRefresh(docId, scanId, decisions);
  const applied = await editorSession.edit(
    docId,
    (state) => buildRefreshTransaction(state, docPath, res.replacements),
    () => project.session === expectedSession,
  );
  const liveBody = editorSession.bodyOf(docId) ?? '';
  const readyToSave = applied || refreshAlreadyApplied(liveBody, docPath, res.replacements);
  if (!readyToSave || editorSession.isPaused) {
    ui.toast(t('storyboard.refreshFailedSave'), 'error');
    return false;
  }
  const saved = await editorSession.flush(docId, { force: true });
  const entry = editorSession.docs[docId];
  const postBody = editorSession.bodyOf(docId) ?? '';
  const verified =
    saved &&
    !editorSession.isPaused &&
    project.session === expectedSession &&
    Boolean(entry && !entry.dirty && !entry.orphan && entry.save === 'saved') &&
    refreshAlreadyApplied(postBody, docPath, res.replacements);
  if (!verified) {
    ui.toast(t('storyboard.refreshFailedSave'), 'error');
    return false;
  }
  await ipc.storyboardCommitRefresh(res.token);
  await refreshRoughs();
  ui.toast(t('storyboard.refreshDone', { count: res.replacements.length }), 'info');
  return true;
}

async function ensureAllSavedForPrune(): Promise<boolean> {
  if (editorSession.isPaused) {
    ui.toast(t('storyboard.busyPaused'), 'info');
    return false;
  }
  const ok = await editorSession.flushAll({ force: true });
  const dirty = Object.values(editorSession.docs).find((d) => d.dirty || d.orphan);
  if (!ok || editorSession.isPaused || dirty) {
    ui.toast(
      dirty ? t('storyboard.pruneUnsavedRefusal', { title: dirty.title }) : t('storyboard.busyPaused'),
      'error',
    );
    return false;
  }
  return true;
}

export async function listUnusedRoughsOp(): Promise<UnusedRoughInfo[] | null> {
  if (!(await ensureAllSavedForPrune())) return null;
  return ipc.storyboardUnusedRoughs(editorSession.pinnedRoughs());
}

export async function pruneUnusedRoughsOp(
  paths: string[],
  refreshRoughs: () => Promise<void>,
): Promise<boolean> {
  if (!(await ensureAllSavedForPrune())) return false;
  const exclude = editorSession.pinnedRoughs();
  const excludeSet = new Set(exclude);
  const safePaths = paths.filter((p) => !excludeSet.has(p));
  if (!safePaths.length) return false;
  const res = await ipc.storyboardPruneUnusedRoughs(safePaths, exclude);
  await refreshRoughs();
  if (res.history_on && res.deleted.length > 0) {
    ui.toast(t('storyboard.pruneDoneDeleted', { count: res.deleted.length }), 'info');
  } else if (res.kept.length > 0) {
    ui.toast(t('storyboard.pruneDoneKept', { count: res.kept.length }), 'info');
  }
  return true;
}
