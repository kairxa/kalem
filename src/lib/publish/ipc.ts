import { call, on } from '../ipc/index';
import { PUBLISH_PROGRESS, PUBLISH_STATE, SYNC_STATUS } from '../ipc/types/events';
import type { PublishAccountView } from '../ipc/types/PublishAccountView';
import type { PublishBookMeta } from '../ipc/types/PublishBookMeta';
import type { PublishCreateSiteInput } from '../ipc/types/PublishCreateSiteInput';
import type { PublishDeleteQuoteLinkOutcome } from '../ipc/types/PublishDeleteQuoteLinkOutcome';
import type { PublishPlanSummary } from '../ipc/types/PublishPlanSummary';
import type { PublishProgressEvent } from '../ipc/types/PublishProgressEvent';
import type { PublishQuoteLinkInput } from '../ipc/types/PublishQuoteLinkInput';
import type { PublishQuoteLinkOutcome } from '../ipc/types/PublishQuoteLinkOutcome';
import type { PublishQuoteLinksListOutcome } from '../ipc/types/PublishQuoteLinksListOutcome';
import type { PublishRollbackOutcome } from '../ipc/types/PublishRollbackOutcome';
import type { PublishRunInput } from '../ipc/types/PublishRunInput';
import type { PublishRunOutcome } from '../ipc/types/PublishRunOutcome';
import type { PublishStatusSnapshot } from '../ipc/types/PublishStatusSnapshot';
import type { PublishStudioHandoffResult } from '../ipc/types/PublishStudioHandoffResult';
import type { PublishUpdateMetaInput } from '../ipc/types/PublishUpdateMetaInput';
import type { SyncSnapshot } from '../ipc/types/SyncSnapshot';

const PUBLISH_PROGRESS_EVENT = PUBLISH_PROGRESS;
const PUBLISH_STATE_EVENT = PUBLISH_STATE;
const SYNC_STATUS_EVENT = SYNC_STATUS;

export const publishIpc = {
  status: () => call<PublishStatusSnapshot>('publish_status'),
  account: () => call<PublishAccountView | null>('publish_account'),
  signInSync: () => call<PublishStatusSnapshot>('publish_sign_in_sync'),
  signOut: () => call<PublishStatusSnapshot>('publish_sign_out'),
  createSite: (input: PublishCreateSiteInput) => call<PublishRunOutcome>('publish_create_site', { input }),
  updateMetadata: (patch: PublishUpdateMetaInput) => call<PublishBookMeta>('publish_update_metadata', { patch }),
  plan: () => call<PublishPlanSummary>('publish_plan'),
  run: (input: PublishRunInput) => call<PublishRunOutcome>('publish_run', { input }),
  rollback: (confirmWholeSite?: boolean) =>
    call<PublishRollbackOutcome>('publish_rollback', { confirmWholeSite: confirmWholeSite ?? false }),
  unpublish: () => call<PublishStatusSnapshot>('publish_unpublish'),
  deleteSite: () => call<PublishStatusSnapshot>('publish_delete_site'),
  unlinkSite: () => call<PublishStatusSnapshot>('publish_unlink_site'),
  refreshSnapshot: () => call<PublishStatusSnapshot>('publish_refresh_snapshot'),
  studioHandoff: () => call<PublishStudioHandoffResult>('publish_studio_handoff'),
  openLiveUrl: (url?: string) => call<void>('publish_open_live_url', { url: url ?? null }),
  createQuoteLink: (input: PublishQuoteLinkInput) => call<PublishQuoteLinkOutcome>('publish_create_quote_link', { input }),
  listQuoteLinks: () => call<PublishQuoteLinksListOutcome>('publish_list_quote_links'),
  deleteQuoteLink: (quoteId: string) => call<PublishDeleteQuoteLinkOutcome>('publish_delete_quote_link', { quoteId }),
  onProgress: (handler: (ev: PublishProgressEvent) => void) => on<PublishProgressEvent>(PUBLISH_PROGRESS_EVENT, handler),
  onState: (handler: (ev: PublishStatusSnapshot) => void) => on<PublishStatusSnapshot>(PUBLISH_STATE_EVENT, handler),
  onSyncStatus: (handler: (ev: SyncSnapshot) => void) => on<SyncSnapshot>(SYNC_STATUS_EVENT, handler),
};
