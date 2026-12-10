import type { EditorState, TransactionSpec } from '@codemirror/state';
import { t } from '../i18n';
import { editorSession } from '../stores/editorSession.svelte';
import { project } from '../stores/project.svelte';
import { ui } from '../stores/ui.svelte';
import type { BlockKind, StoryboardDoc } from './index';
import { blockMutationBlocked, buildUpdateBlockSpec, type UpdateBlockOutcome } from './mutations';
import { storyboardStore } from './store.svelte';

export function runInspectorEdit(
  docId: string,
  parsed: StoryboardDoc,
  targets: number[],
  fn: (state: EditorState) => TransactionSpec | null,
): Promise<boolean> {
  if (storyboardStore.attaching) return Promise.resolve(false);
  const blocked = blockMutationBlocked(parsed, targets);
  if (blocked === 'conflict') {
    ui.toast(t('storyboard.conflictNotice'), 'warn');
    return Promise.resolve(false);
  }
  if (blocked === 'unterminated') {
    ui.toast(t('storyboard.unterminatedCommentNotice'), 'warn');
    return Promise.resolve(false);
  }
  if (blocked === 'critic') {
    ui.toast(t('storyboard.criticBoundaryNotice'), 'warn');
    return Promise.resolve(false);
  }
  const expected = project.session;
  return editorSession.edit(docId, fn, () => project.session === expected);
}

export interface TargetSnap {
  session: number;
  docId: string;
  blockIndex: number;
  blockKind: BlockKind;
}

export interface PendingLabelSnap extends TargetSnap {
  blockLabel: string | null;
  labelDraft: string;
}

export function stashLabelDraft(
  snap: TargetSnap | null,
  labelDraft: string,
  baseLabel: string | null,
): void {
  if (!snap || project.session !== snap.session) return;
  const trimmed = labelDraft.trim() || null;
  if (trimmed === baseLabel) {
    storyboardStore.deleteHeldDraft(snap.docId, snap.blockIndex, snap.blockKind);
    return;
  }
  storyboardStore.setHeldDraft({
    docId: snap.docId,
    blockIndex: snap.blockIndex,
    blockKind: snap.blockKind,
    baseLabel,
    labelDraft,
  });
}

export function loadSyncedLabel(
  docId: string,
  blockIndex: number | null,
  blockKind: BlockKind | null,
  liveLabel: string | null,
): { draft: string; base: string | null } {
  if (blockIndex === null || blockKind === null) return { draft: '', base: null };
  const held = storyboardStore.getHeldDraft(docId, blockIndex, blockKind);
  if (held && held.baseLabel === liveLabel) {
    return { draft: held.labelDraft, base: held.baseLabel };
  }
  if (held) storyboardStore.deleteHeldDraft(docId, blockIndex, blockKind);
  return { draft: liveLabel ?? '', base: liveLabel };
}

export function flushPendingLabelDraft(snap: PendingLabelSnap): void {
  const nextLabel = snap.labelDraft.trim() || null;
  if (nextLabel === snap.blockLabel) {
    if (project.session === snap.session) {
      storyboardStore.deleteHeldDraft(snap.docId, snap.blockIndex, snap.blockKind);
    }
    return;
  }
  let outcome: UpdateBlockOutcome | null = null;
  void editorSession
    .edit(
      snap.docId,
      (state) =>
        buildUpdateBlockSpec(state, snap.blockIndex, {
          label: snap.labelDraft,
          expectedLabel: snap.blockLabel,
          onOutcome: (o) => {
            outcome = o;
            if (o === 'applied' || o === 'noop') {
              storyboardStore.deleteHeldDraft(snap.docId, snap.blockIndex, snap.blockKind);
            }
          },
        }),
      () => project.session === snap.session,
    )
    .then((ok) => {
      if (!ok && outcome !== 'noop') {
        stashLabelDraft(snap, snap.labelDraft, snap.blockLabel);
      }
    });
}
