import type { PublishClashChapter } from '../ipc/types/PublishClashChapter';
import type { PublishCreateSiteInput } from '../ipc/types/PublishCreateSiteInput';
import type { PublishNodeCue } from '../ipc/types/PublishNodeCue';
import type { PublishPlanSummary } from '../ipc/types/PublishPlanSummary';
import type { PublishProgressEvent } from '../ipc/types/PublishProgressEvent';
import type { PublishRollbackOutcome } from '../ipc/types/PublishRollbackOutcome';
import type { PublishRunInput } from '../ipc/types/PublishRunInput';
import type { PublishRunOutcome } from '../ipc/types/PublishRunOutcome';
import type { PublishStatusSnapshot } from '../ipc/types/PublishStatusSnapshot';
import type { PublishUiError } from '../ipc/types/PublishUiError';
import type { PublishUpdateMetaInput } from '../ipc/types/PublishUpdateMetaInput';
import { ui } from '../stores/ui.svelte';
import { publishErrorText, tp } from './i18n';
import { publishIpc } from './ipc';

interface PublishReceipt {
  releaseId: string;
  liveUrl: string;
  publishedCount: number;
  removedCount: number;
  canUndo: boolean;
}

interface PublishClashState {
  chapters: PublishClashChapter[];
  metadataChanged: boolean;
  remoteState: string;
}

interface OfflineConfirmState {
  remoteState: string;
  pendingInput: PublishRunInput;
}

class PublishStore {
  status = $state<PublishStatusSnapshot | null>(null);
  plan = $state<PublishPlanSummary | null>(null);
  progress = $state<PublishProgressEvent | null>(null);
  busy = $state(false);
  refreshing = $state(false);
  signingIn = $state(false);
  error = $state<PublishUiError | null>(null);
  receipt = $state<PublishReceipt | null>(null);
  clash = $state<PublishClashState | null>(null);
  offlineConfirm = $state<OfflineConfirmState | null>(null);
  rollbackWholeSitePending = $state(false);
  slugTakenBanner = $state(false);
  focusChapterId = $state<string | null>(null);
  focusIntent = $state<'publish' | 'takedown' | null>(null);
  studioBaseUrl = $state('https://studio.kalem.ink');
  #started = false;

  get signedIn(): boolean {
    return this.status?.signed_in ?? false;
  }

  get isLinked(): boolean {
    return this.status?.site !== null && this.status?.site !== undefined;
  }

  nodeCue(id: string): PublishNodeCue | null {
    return this.status?.node_cues?.[id] ?? null;
  }

  async startListeners(): Promise<void> {
    if (this.#started) return;
    this.#started = true;
    try {
      await publishIpc.onProgress((ev) => {
        this.progress = ev;
      });
      await publishIpc.onState((snap) => {
        this.status = snap;
      });
    } catch {
      this.#started = false;
    }
    await this.refreshStatus();
  }

  async refreshStatus(): Promise<void> {
    try {
      this.status = await publishIpc.status();
    } catch {
      this.status = null;
    }
  }

  onProjectChanged(): void {
    this.plan = null;
    this.receipt = null;
    this.clash = null;
    this.offlineConfirm = null;
    this.rollbackWholeSitePending = false;
    this.slugTakenBanner = false;
    this.focusChapterId = null;
    this.focusIntent = null;
    this.error = null;
    void this.refreshStatus();
  }

  async refreshAll(): Promise<void> {
    this.refreshing = true;
    this.error = null;
    try {
      this.status = await publishIpc.status();
      if (this.status.signed_in && this.status.site) {
        try {
          this.status = await publishIpc.refreshSnapshot();
        } catch (err) {
          this.error = toUiError(err);
        }
      }
      this.plan = await publishIpc.plan();
    } catch (err) {
      this.error = toUiError(err);
    } finally {
      this.refreshing = false;
    }
  }

  async refreshPlanOnly(): Promise<void> {
    try {
      this.plan = await publishIpc.plan();
    } catch (err) {
      this.error = toUiError(err);
    }
  }

  openSheet(chapterId?: string, intent: 'publish' | 'takedown' = 'publish'): void {
    this.focusChapterId = chapterId ?? null;
    this.focusIntent = chapterId ? intent : null;
    this.receipt = null;
    this.clash = null;
    this.offlineConfirm = null;
    this.rollbackWholeSitePending = false;
    this.slugTakenBanner = false;
    this.error = null;
    ui.settingsOpen = false;
    ui.publishOpen = true;
    void this.refreshAll();
  }

  clearFocusIntent(): void {
    this.focusChapterId = null;
    this.focusIntent = null;
  }

  async signInSync(): Promise<void> {
    this.signingIn = true;
    this.error = null;
    try {
      this.status = await publishIpc.signInSync();
      this.plan = await publishIpc.plan();
    } catch (err) {
      this.error = toUiError(err);
    } finally {
      this.signingIn = false;
    }
  }

  async signInBrowser(): Promise<void> {
    this.signingIn = true;
    this.error = null;
    try {
      this.status = await publishIpc.signInBrowser();
      this.plan = await publishIpc.plan();
    } catch (err) {
      this.error = toUiError(err);
    } finally {
      this.signingIn = false;
    }
  }

  async signOut(): Promise<void> {
    this.busy = true;
    this.error = null;
    try {
      this.status = await publishIpc.signOut();
      this.receipt = null;
      this.clash = null;
      this.offlineConfirm = null;
    } catch (err) {
      this.error = toUiError(err);
    } finally {
      this.busy = false;
    }
  }

  async createSite(input: PublishCreateSiteInput): Promise<PublishRunOutcome | null> {
    this.busy = true;
    this.error = null;
    this.slugTakenBanner = false;
    this.progress = { stage: 'creating_site', done: 0, total: 1, message: null };
    try {
      const outcome = await publishIpc.createSite(input);
      await this.#applyRunOutcome(outcome, {
        publish_node_ids: input.chapter_ids,
        remove_node_ids: [],
        confirm_bring_online: true,
      });
      return outcome;
    } catch (err) {
      this.error = toUiError(err);
      return null;
    } finally {
      this.busy = false;
      this.progress = null;
    }
  }

  async runPublish(input: PublishRunInput): Promise<PublishRunOutcome | null> {
    this.busy = true;
    this.error = null;
    this.clash = null;
    this.offlineConfirm = null;
    this.progress = { stage: 'syncing_snapshot', done: 0, total: 1, message: null };
    try {
      const outcome = await publishIpc.run(input);
      await this.#applyRunOutcome(outcome, input);
      return outcome;
    } catch (err) {
      this.error = toUiError(err);
      return null;
    } finally {
      this.busy = false;
      this.progress = null;
    }
  }

  async updateMetadata(patch: PublishUpdateMetaInput): Promise<boolean> {
    this.busy = true;
    this.error = null;
    try {
      await publishIpc.updateMetadata(patch);
      await this.refreshStatus();
      await this.refreshPlanOnly();
      ui.toast(tp('publish.meta.saved'));
      return true;
    } catch (err) {
      this.error = toUiError(err);
      return false;
    } finally {
      this.busy = false;
    }
  }

  async rollback(confirmWholeSite = false): Promise<PublishRollbackOutcome | null> {
    this.busy = true;
    this.error = null;
    try {
      const res = await publishIpc.rollback(confirmWholeSite);
      if (res.kind === 'confirm_whole_site') {
        this.rollbackWholeSitePending = true;
      } else if (res.kind === 'rolled_back') {
        this.rollbackWholeSitePending = false;
        this.receipt = null;
        await this.refreshAll();
        ui.toast(tp('publish.receipt.undo'));
      } else if (res.kind === 'error') {
        this.error = res.error;
      }
      return res;
    } catch (err) {
      this.error = toUiError(err);
      return null;
    } finally {
      this.busy = false;
    }
  }

  async unpublishSite(): Promise<void> {
    this.busy = true;
    this.error = null;
    try {
      this.status = await publishIpc.unpublish();
      this.plan = await publishIpc.plan();
      this.receipt = null;
    } catch (err) {
      this.error = toUiError(err);
    } finally {
      this.busy = false;
    }
  }

  async deleteSite(): Promise<void> {
    this.busy = true;
    this.error = null;
    try {
      this.status = await publishIpc.deleteSite();
      this.plan = await publishIpc.plan();
      this.receipt = null;
    } catch (err) {
      this.error = toUiError(err);
    } finally {
      this.busy = false;
    }
  }

  async unlinkSite(): Promise<void> {
    this.busy = true;
    this.error = null;
    try {
      this.status = await publishIpc.unlinkSite();
      this.plan = await publishIpc.plan();
      this.receipt = null;
    } catch (err) {
      this.error = toUiError(err);
    } finally {
      this.busy = false;
    }
  }

  async openStudio(): Promise<void> {
    this.error = null;
    try {
      const res = await publishIpc.studioHandoff();
      if (res.studio_base_url) this.studioBaseUrl = res.studio_base_url;
      ui.toast(tp('publish.studioOpened'));
    } catch (err) {
      this.error = toUiError(err);
      ui.toast(publishErrorText(this.error.code, this.error.message, this.error.chapter_titles), 'error');
    }
  }

  async copyStudioBaseUrl(): Promise<void> {
    const clean = this.studioBaseUrl.split('?')[0].split('#')[0];
    try {
      await navigator.clipboard.writeText(clean);
      ui.toast(tp('publish.studioUrlCopied'));
    } catch {
      ui.toast(clean);
    }
  }

  async openLiveUrl(url?: string): Promise<void> {
    try {
      await publishIpc.openLiveUrl(url);
    } catch (err) {
      this.error = toUiError(err);
    }
  }

  async #applyRunOutcome(outcome: PublishRunOutcome, input: PublishRunInput): Promise<void> {
    if (outcome.kind === 'published') {
      this.receipt = {
        releaseId: outcome.release_id,
        liveUrl: outcome.live_url,
        publishedCount: outcome.published_count,
        removedCount: outcome.removed_count,
        canUndo: outcome.can_undo,
      };
      await this.refreshStatus();
      await this.refreshPlanOnly();
      return;
    }
    if (outcome.kind === 'slug_taken') {
      this.slugTakenBanner = true;
      return;
    }
    if (outcome.kind === 'clash') {
      this.clash = {
        chapters: outcome.chapters,
        metadataChanged: outcome.metadata_changed,
        remoteState: outcome.remote_state,
      };
      return;
    }
    if (outcome.kind === 'offline_site_confirm') {
      this.offlineConfirm = {
        remoteState: outcome.remote_state,
        pendingInput: input,
      };
      return;
    }
    this.error = outcome.error;
  }
}

function classifyErrorCode(kind: string | null, msg: string): string {
  const apiMatch = /publish api error \d+:\s*([a-z_]+)/i.exec(msg);
  if (apiMatch) return apiMatch[1].toLowerCase();
  if (kind === 'busy') return 'busy';
  const lower = msg.toLowerCase();
  if (lower.includes('timed out') || lower.includes('timeout')) return 'timeout';
  if (lower.includes('network error') || lower.includes('failed to connect')) return 'network';
  return 'unknown';
}

function toUiError(err: unknown): PublishUiError {
  if (err && typeof err === 'object' && 'message' in err) {
    const rec = err as { message: unknown; kind?: unknown };
    const msg = String(rec.message);
    const kind = typeof rec.kind === 'string' ? rec.kind : null;
    const code = classifyErrorCode(kind, msg);
    return {
      code,
      message: publishErrorText(code, msg),
      retry_after_secs: null,
      chapter_titles: [],
      hard_stop: false,
    };
  }
  return {
    code: 'unknown',
    message: tp('publish.err.unknown'),
    retry_after_secs: null,
    chapter_titles: [],
    hard_stop: false,
  };
}

export const publishStore = new PublishStore();
