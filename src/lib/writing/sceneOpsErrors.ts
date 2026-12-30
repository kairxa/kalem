import { t, type MessageKey } from '../i18n';
import { KalemError } from '../ipc';

const CODE_KEYS: Record<string, MessageKey> = {
  split_inside_critic_markup: 'sceneOps.errSplitInsideCritic',
  split_inside_markup: 'sceneOps.errSplitInsideMarkup',
  split_invalid_offset: 'sceneOps.errInvalidSplitOffset',
  invalid_split_offset: 'sceneOps.errInvalidSplitOffset',
  split_empty_half: 'sceneOps.moveCursorBetween',
  split_requires_prose_scene: 'sceneOps.proseOnly',
  merge_requires_prose_scenes: 'sceneOps.proseOnly',
  merge_target_folder_excluded: 'sceneOps.folderLeftOut',
  merge_mixed_compile: 'sceneOps.mixedCompileHeading',
  merge_exceeds_size_cap: 'sceneOps.errMergeTooLarge',
  ambiguous_duplicate_footnotes: 'cuttings.duplicateFootnotes',
  scene_changed: 'sceneOps.sceneChanged',
  folder_order_changed: 'sceneOps.sceneChanged',
  split_destination_exists: 'sceneOps.sceneChanged',
  cutting_changed: 'sceneOps.sceneChanged',
  cutting_already_exists: 'sceneOps.sceneChanged',
  undo_expired: 'sceneOps.undoRefused',
  scene_changed_since_operation: 'sceneOps.undoRefused',
  cuttings_quota_exceeded: 'cuttings.errQuotaExceeded',
  cutting_too_large: 'cuttings.errTooLarge',
  cutting_body_empty: 'cuttings.errEmptyBody',
  cutting_unreadable: 'cuttings.errUnreadable',
  invalid_cutting_title: 'cuttings.errInvalidTitle',
  cutting_splits_critic_markup: 'cuttings.splitsCritic',
  project_changed: 'sceneOps.sceneChanged',
  checkpoint_incomplete: 'sceneOps.errCheckpointIncomplete',
};

const FIELD_KEYS: Record<string, MessageKey> = {
  label: 'binder.label',
  status: 'binder.status',
  synopsis: 'meta.synopsis',
  keywords: 'meta.keywords',
  target: 'targets.project',
  pov: 'field.pov',
  story_date: 'field.story_date',
  story_sort: 'field.story_sort',
  location: 'field.location',
  plotlines: 'field.plotlines',
  beat: 'field.beat',
  author_note_before: 'authorNotes.before',
  author_note_after: 'authorNotes.after',
};

function extractErrorCode(err: unknown): string | null {
  const raw = err instanceof KalemError ? err.message.trim() : err instanceof Error ? err.message.trim() : '';
  if (!raw) return null;
  if (CODE_KEYS[raw]) return raw;
  for (const code of Object.keys(CODE_KEYS)) {
    if (raw.includes(code)) return code;
  }
  return null;
}

export function describeSceneOpsError(err: unknown): string {
  const code = extractErrorCode(err);
  if (code && CODE_KEYS[code]) return t(CODE_KEYS[code]);
  if (err instanceof KalemError) return t('sceneOps.operationFailed');
  return err instanceof Error && err.message ? err.message : t('sceneOps.operationFailed');
}

export function labelForMetadataDiff(
  key: string,
  customFields?: { key: string; name?: string | null }[],
): string {
  const custom = customFields?.find((f) => f.key === key);
  if (custom?.name) return custom.name;
  const i18nKey = FIELD_KEYS[key];
  if (i18nKey) return t(i18nKey);
  return key.replace(/_/g, ' ');
}
