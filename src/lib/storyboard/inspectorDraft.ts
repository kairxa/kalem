import type { EditorState, TransactionSpec } from '@codemirror/state';
import { t } from '../i18n';
import { editorSession } from '../stores/editorSession.svelte';
import { project } from '../stores/project.svelte';
import { ui } from '../stores/ui.svelte';
import type { BlockKind, StoryboardDoc } from './index';
import {
  blockMutationBlocked,
  bodyTextIssue,
  buildUpdateBlockSpec,
  type UpdateBlockOutcome,
} from './mutations';
import { storyboardStore, type InspectorRefusedState } from './store.svelte';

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

export interface PendingBodySnap extends TargetSnap {
  baseLabel: string | null;
  bodyDraft: string;
  bodyBase: string;
}

export type BodyPrecheckResult =
  | { action: 'save' }
  | { action: 'sync_live' }
  | { action: 'clear' }
  | { action: 'refuse'; reason: InspectorRefusedState };

export function evaluateBodyPrecheck(args: {
  bodyRefused: InspectorRefusedState | null;
  draft: string;
  expectedBase: string;
  expectedBaseLabel: string | null;
  live: string;
  liveLabel: string | null;
}): BodyPrecheckResult {
  if (!args.bodyRefused && args.draft.trimEnd() === args.expectedBase.trimEnd()) {
    return args.live !== args.expectedBase || args.liveLabel !== args.expectedBaseLabel
      ? { action: 'sync_live' }
      : { action: 'clear' };
  }
  const issue = bodyTextIssue(args.draft);
  if (issue) return { action: 'refuse', reason: issue };
  if (args.live !== args.expectedBase || args.liveLabel !== args.expectedBaseLabel) {
    return { action: 'refuse', reason: 'changed' };
  }
  if (args.draft.trimEnd() === args.live.trimEnd()) return { action: 'clear' };
  return { action: 'save' };
}

export function outcomeToRefused(outcome: UpdateBlockOutcome | null): InspectorRefusedState {
  if (outcome === 'stale') return 'changed';
  if (outcome === 'invalid') return 'unclosed_block';
  return 'blocked';
}

export function stashInspectorDraft(
  snap: TargetSnap | null,
  draft: string,
  base: string,
  baseLabel: string | null,
  refused: InspectorRefusedState,
): void {
  if (!snap || snap.blockKind === 'blank') return;
  if (project.session !== snap.session) return;
  storyboardStore.setHeldDraft({
    docId: snap.docId,
    blockIndex: snap.blockIndex,
    blockKind: snap.blockKind,
    baseLabel,
    draft,
    base,
    refused,
  });
}

function flushPendingLabel(snap: PendingLabelSnap): string | null | undefined {
  const nextLabel = snap.labelDraft.trim() || null;
  if (nextLabel === snap.blockLabel) return undefined;
  let flushedLabel: string | null | undefined;
  void editorSession.edit(
    snap.docId,
    (state) =>
      buildUpdateBlockSpec(state, snap.blockIndex, {
        label: snap.labelDraft,
        expectedLabel: snap.blockLabel,
        onOutcome: (o, _savedBody, savedLabel) => {
          if (o === 'applied') {
            const canonicalLabel = savedLabel !== undefined ? savedLabel : nextLabel;
            flushedLabel = canonicalLabel;
            storyboardStore.updateHeldDraftLabel(
              snap.docId,
              snap.blockIndex,
              snap.blockKind,
              snap.blockLabel,
              canonicalLabel,
            );
          }
        },
      }),
    () => project.session === snap.session,
  );
  return flushedLabel;
}

function flushPendingBody(snap: PendingBodySnap, flushedLabel: string | null | undefined): void {
  if (snap.blockKind === 'blank') return;
  const effectiveLabel = flushedLabel !== undefined ? flushedLabel : snap.baseLabel;
  const issue = bodyTextIssue(snap.bodyDraft);
  if (issue) {
    stashInspectorDraft(snap, snap.bodyDraft, snap.bodyBase, effectiveLabel, issue);
    return;
  }
  if (snap.bodyDraft.trimEnd() === snap.bodyBase.trimEnd()) {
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
          bodyText: snap.bodyDraft,
          expectedBodyText: snap.bodyBase,
          expectedLabel: effectiveLabel,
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
        stashInspectorDraft(
          snap,
          snap.bodyDraft,
          snap.bodyBase,
          effectiveLabel,
          outcomeToRefused(outcome),
        );
      }
    });
}

export function flushInspectorOnDestroy(args: {
  pendingLabel: PendingLabelSnap | null;
  pendingBody: PendingBodySnap | null;
  lastSnap: TargetSnap | null;
  bodyDraft: string;
  bodyBase: string;
  bodyBaseLabel: string | null;
  bodyRefused: InspectorRefusedState | null;
}): void {
  const flushedLabel = args.pendingLabel ? flushPendingLabel(args.pendingLabel) : undefined;
  if (args.pendingBody) {
    flushPendingBody(args.pendingBody, flushedLabel);
    return;
  }
  if (
    args.lastSnap &&
    (args.bodyRefused !== null || args.bodyDraft.trimEnd() !== args.bodyBase.trimEnd())
  ) {
    const effectiveLabel = flushedLabel !== undefined ? flushedLabel : args.bodyBaseLabel;
    stashInspectorDraft(
      args.lastSnap,
      args.bodyDraft,
      args.bodyBase,
      effectiveLabel,
      args.bodyRefused ?? 'changed',
    );
  }
}
