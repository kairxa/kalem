import { t, type MessageKey } from '../../i18n';
import type {
  DocxApplyMode,
  DocxChangeItem,
  DocxReviewPlan,
  DocxReviewScene,
} from '../../ipc';

const CODE_KEYS: Record<string, MessageKey> = {
  'warn:tables_flattened': 'docxReview.warn.tablesFlattened',
  'warn:text_boxes_skipped': 'docxReview.warn.textBoxesSkipped',
  'adv:chapter_order_changed': 'docxReview.advisory.chapterOrderChanged',
  'reason:direct_only': 'docxReview.reason.directOnly',
  'reason:conflict_both_edited': 'docxReview.reason.conflictBothEdited',
  'reason:footnote_advisory': 'docxReview.reason.footnoteAdvisory',
  'reason:move_ambiguous': 'docxReview.reason.moveAmbiguous',
  'reason:lossy_complex_markdown': 'docxReview.reason.lossyComplexMarkdown',
  'reason:lossy_table_or_ambiguous': 'docxReview.reason.lossyTableOrAmbiguous',
  'reason:paragraph_deleted_locally': 'docxReview.reason.paragraphDeletedLocally',
  'reason:fallback_manual_review': 'docxReview.reason.fallbackManualReview',
  'err:review_session_inactive': 'docxReview.err.sessionInactive',
  'err:history_required': 'docxReview.err.historyRequired',
  'err:project_changed': 'docxReview.err.projectChanged',
  'err:project_mismatch_existing': 'docxReview.projectMismatch',
  'err:review_apply_in_flight': 'docxReview.err.applyInFlight',
  'err:checkpoint_incomplete': 'docxReview.err.checkpointIncomplete',
  'err:commit_failed': 'docxReview.err.commitFailed',
  'err:duplicate_decision': 'docxReview.err.invalidDecision',
  'err:unknown_scene': 'docxReview.err.invalidDecision',
  'err:unknown_change': 'docxReview.err.invalidDecision',
  'err:duplicate_change': 'docxReview.err.invalidDecision',
  'err:duplicate_rename': 'docxReview.err.invalidDecision',
  'err:unknown_rename': 'docxReview.err.invalidDecision',
  'err:advisory_cannot_apply': 'docxReview.err.advisoryCannotApply',
  'err:structural_requires_direct': 'docxReview.err.structuralRequiresDirect',
  'err:lossy_requires_direct': 'docxReview.err.lossyRequiresSuggestions',
  'err:non_reversible_requires_suggestions': 'docxReview.err.lossyRequiresSuggestions',
  'err:direct_not_allowed': 'docxReview.err.directNotAllowed',
  'err:overlapping_edits': 'docxReview.err.overlappingEdits',
  'err:span_mismatch': 'docxReview.err.spanMismatch',
  'err:anchor_missing': 'docxReview.err.anchorMissing',
  'err:invalid_utf8_range': 'docxReview.err.spanMismatch',
  'err:critic_verification_failed': 'docxReview.err.criticVerifyFailed',
  'err:frontmatter_verify_failed': 'docxReview.err.frontmatterFailed',
  'err:order_update_failed': 'docxReview.err.orderUpdateFailed',
  'err:scene_unreadable': 'docxReview.err.sceneUnreadable',
  'err:scene_id_mismatch': 'docxReview.err.projectChanged',
  'err:not_docx': 'import.why.not_docx',
  'err:legacy_or_encrypted_doc': 'import.why.legacy_or_encrypted_doc',
};

export function translateReviewCode(prefix: string, code: string): string {
  const key = CODE_KEYS[`${prefix}:${code}`];
  return key ? t(key) : code;
}

export function formatReviewError(e: unknown): string {
  const raw = (e instanceof Error ? e.message : String(e))
    .replace(/^[a-z0-9_]+:\s*/i, '')
    .trim();
  return translateReviewCode('err', raw);
}

function isChangeBlocked(mode: DocxApplyMode, ch: DocxChangeItem): boolean {
  if (ch.advisory_only) return true;
  if (mode === 'import_as_critic_markup' && ch.structural) return true;
  return mode === 'apply_direct' && ch.lossy;
}

export function toggleChangeWithPeer(
  plan: DocxReviewPlan | null,
  sceneModes: Record<string, DocxApplyMode>,
  included: Record<string, Set<string>>,
  scene: DocxReviewScene,
  ch: DocxChangeItem,
): Record<string, Set<string>> | null {
  const mode = sceneModes[scene.key] ?? scene.default_mode;
  if (isChangeBlocked(mode, ch)) return null;
  const cur = new Set(included[scene.key] ?? []);
  const willInclude = !cur.has(ch.id);
  if (willInclude) cur.add(ch.id);
  else cur.delete(ch.id);
  const next: Record<string, Set<string>> = { ...included, [scene.key]: cur };
  if (!ch.move_group || !ch.move_peer_scene_id || !plan) return next;
  const peerScene = plan.scenes.find((s) => s.key === ch.move_peer_scene_id);
  const peerChange = peerScene?.changes.find((c) => c.move_group === ch.move_group);
  if (!peerScene || !peerChange) return next;
  const peerMode = sceneModes[peerScene.key] ?? peerScene.default_mode;
  if (isChangeBlocked(peerMode, peerChange)) return next;
  const peerSet = new Set(next[peerScene.key] ?? []);
  if (willInclude) peerSet.add(peerChange.id);
  else peerSet.delete(peerChange.id);
  next[peerScene.key] = peerSet;
  return next;
}

export function computeSafeInclusions(
  plan: DocxReviewPlan,
  sceneModes: Record<string, DocxApplyMode>,
): Record<string, Set<string>> {
  const next: Record<string, Set<string>> = {};
  for (const s of plan.scenes) {
    if (s.match_kind !== 'anchored' && s.match_kind !== 'title_fallback') {
      next[s.key] = new Set();
      continue;
    }
    const mode = sceneModes[s.key] ?? s.default_mode;
    const commentsOnly = s.match_kind === 'title_fallback' || !plan.manifest_found;
    const set = new Set<string>();
    for (const ch of s.changes) {
      if (ch.kind === 'conflict' || ch.lossy || isChangeBlocked(mode, ch)) continue;
      if (commentsOnly && ch.kind !== 'comment') continue;
      set.add(ch.id);
    }
    next[s.key] = set;
  }
  return next;
}
