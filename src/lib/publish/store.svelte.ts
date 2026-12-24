import { untrack } from 'svelte';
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
import type { PublishQuoteTarget } from '../publish-hooks';
import { ui } from '../stores/ui.svelte';
import { toUiError } from './errorUtils';
import { publishErrorText, tp } from './i18n';
import { publishIpc } from './ipc';
import { publishQuoteLinks } from './quoteLinks.svelte';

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
  #projectEpoch = 0;
  #awaitingProjectStatus = false;
  #lastSyncReady: boolean | null = null;

  get signedIn(): boolean {
    return this.status?.signed_in ?? false;
  }

  get isLinked(): boolean {
    return this.status?.site !== null && this.status?.site !== undefined;
  }

  nodeCue(id: string): PublishNodeCue | null {
    return this.status?.node_cues?.[id] ?? null;
  }

  quoteTarget(docId: string | null): PublishQuoteTarget | null {
    if (!docId || !this.status?.signed_in || !this.status.site) return null;
    if (this.status.site.state !== 'published') return null;
    const nodeId = this.status.doc_chapter_ids?.[docId] ?? null;
    if (!nodeId) return null;
    const plan = this.status.account?.plan ?? 'free';
    return {
      slug: this.status.site.slug,
      nodeId,
      isFree: plan === 'free',
      customDomain: this.status.site.custom_domain ?? null,
    };
  }

  async startListeners(): Promise<void> {
    if (this.#started) return;
    this.#started = true;
    try {
      await publishIpc.onProgress((ev) => {
        if (!this.busy) return;
        this.progress = ev;
      });
      await publishIpc.onState((snap) => {
        if (this.#awaitingProjectStatus) return;
        const wasSignedIn = this.status?.signed_in ?? false;
        this.status = snap;
        if (wasSignedIn && !snap.signed_in) {
          this.receipt = null;
          this.clash = null;
          this.offlineConfirm = null;
          this.rollbackWholeSitePending = false;
          publishQuoteLinks.reset();
        }
      });
      await publishIpc.onSyncStatus((syncSnap) => {
        const ready = Boolean(syncSnap.account) && syncSnap.keychain_ok && syncSnap.stop !== 'unauthorized' && syncSnap.stop !== 'client_too_old';
        if (ready === this.#lastSyncReady) return;
        this.#lastSyncReady = ready;
        if (this.status && !this.status.signed_in && this.status.sync_signed_in !== ready) {
          void this.refreshStatus();
        }
      });
    } catch {
      this.#started = false;
    }
    await this.refreshStatus();
  }

  async refreshStatus(): Promise<void> {
    const epoch = this.#projectEpoch;
    try {
      const snap = await publishIpc.status();
      if (epoch !== this.#projectEpoch) return;
      this.#awaitingProjectStatus = false;
      this.status = snap;
    } catch {
      if (epoch !== this.#projectEpoch) return;
      this.#awaitingProjectStatus = false;
      this.status = null;
    }
  }

  onProjectChanged(): void {
    untrack(() => {
      this.#projectEpoch += 1;
      this.#awaitingProjectStatus = true;
      ui.publishOpen = false;
      this.plan = null;
      this.progress = null;
      this.busy = false;
      this.refreshing = false;
      this.receipt = null;
      this.clash = null;
      this.offlineConfirm = null;
      this.rollbackWholeSitePending = false;
      this.slugTakenBanner = false;
      this.focusChapterId = null;
      this.focusIntent = null;
      this.error = null;
      publishQuoteLinks.reset();
      if (this.status) {
        this.status = {
          ...this.status,
          site: null,
          book_meta: null,
          node_cues: {},
          doc_chapter_ids: {},
        };
      }
      void this.refreshStatus();
    });
  }

  async refreshAll(): Promise<void> {
    const epoch = this.#projectEpoch;
    this.refreshing = true;
    this.error = null;
    try {
      const snap = await publishIpc.status();
      if (epoch !== this.#projectEpoch) return;
      this.status = snap;
      if (this.status.signed_in) {
        await this.refreshAccount();
        if (epoch !== this.#projectEpoch) return;
      }
      if (this.status?.signed_in && this.status.site) {
        try {
          const refreshed = await publishIpc.refreshSnapshot();
          if (epoch !== this.#projectEpoch) return;
          this.status = refreshed;
        } catch (err) {
          if (epoch !== this.#projectEpoch) return;
          this.error = toUiError(err);
        }
      }
      const nextPlan = await publishIpc.plan();
      if (epoch !== this.#projectEpoch) return;
      this.plan = nextPlan;
    } catch (err) {
      if (epoch !== this.#projectEpoch) return;
      this.error = toUiError(err);
    } finally {
      if (epoch === this.#projectEpoch) this.refreshing = false;
    }
  }

  async refreshPlanOnly(): Promise<void> {
    const epoch = this.#projectEpoch;
    try {
      const nextPlan = await publishIpc.plan();
      if (epoch !== this.#projectEpoch) return;
      this.plan = nextPlan;
    } catch (err) {
      if (epoch !== this.#projectEpoch) return;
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
    const epoch = this.#projectEpoch;
    this.signingIn = true;
    this.error = null;
    try {
      const snap = await publishIpc.signInSync();
      if (epoch !== this.#projectEpoch) {
        void this.refreshStatus();
        return;
      }
      this.#awaitingProjectStatus = false;
      this.status = snap;
      if (snap.book_meta) {
        const nextPlan = await publishIpc.plan();
        if (epoch !== this.#projectEpoch) return;
        this.plan = nextPlan;
      }
    } catch (err) {
      if (epoch !== this.#projectEpoch) return;
      this.error = toUiError(err);
    } finally {
      this.signingIn = false;
    }
  }

  async refreshAccount(): Promise<void> {
    const epoch = this.#projectEpoch;
    if (!this.status?.signed_in) return;
    try {
      const acct = await publishIpc.account();
      if (epoch !== this.#projectEpoch || !this.status?.signed_in) return;
      if (acct) {
        this.status = { ...this.status, account: acct };
      } else {
        await this.refreshStatus();
      }
    } catch {
      return;
    }
  }

  async signOut(): Promise<void> {
    const epoch = this.#projectEpoch;
    this.busy = true;
    this.error = null;
    try {
      const snap = await publishIpc.signOut();
      if (epoch !== this.#projectEpoch) {
        void this.refreshStatus();
        return;
      }
      this.#awaitingProjectStatus = false;
      this.status = snap;
      this.receipt = null;
      this.clash = null;
      this.offlineConfirm = null;
      publishQuoteLinks.reset();
    } catch (err) {
      if (epoch !== this.#projectEpoch) return;
      this.error = toUiError(err);
    } finally {
      if (epoch === this.#projectEpoch) this.busy = false;
    }
  }

  async createSite(input: PublishCreateSiteInput): Promise<PublishRunOutcome | null> {
    const epoch = this.#projectEpoch;
    this.busy = true;
    this.error = null;
    this.slugTakenBanner = false;
    this.progress = { stage: 'creating_site', done: 0, total: 1, message: null };
    try {
      const outcome = await publishIpc.createSite(input);
      if (epoch !== this.#projectEpoch) return null;
      await this.#applyRunOutcome(outcome, {
        publish_node_ids: input.chapter_ids,
        remove_node_ids: [],
        confirm_bring_online: true,
      }, epoch);
      return outcome;
    } catch (err) {
      if (epoch !== this.#projectEpoch) return null;
      this.error = toUiError(err);
      return null;
    } finally {
      if (epoch === this.#projectEpoch) {
        this.busy = false;
        this.progress = null;
      }
    }
  }

  async runPublish(input: PublishRunInput): Promise<PublishRunOutcome | null> {
    const epoch = this.#projectEpoch;
    this.busy = true;
    this.error = null;
    this.clash = null;
    this.offlineConfirm = null;
    this.progress = { stage: 'syncing_snapshot', done: 0, total: 1, message: null };
    try {
      const outcome = await publishIpc.run(input);
      if (epoch !== this.#projectEpoch) return null;
      await this.#applyRunOutcome(outcome, input, epoch);
      return outcome;
    } catch (err) {
      if (epoch !== this.#projectEpoch) return null;
      this.error = toUiError(err);
      return null;
    } finally {
      if (epoch === this.#projectEpoch) {
        this.busy = false;
        this.progress = null;
      }
    }
  }

  async updateMetadata(patch: PublishUpdateMetaInput): Promise<boolean> {
    const epoch = this.#projectEpoch;
    this.busy = true;
    this.error = null;
    try {
      await publishIpc.updateMetadata(patch);
      if (epoch !== this.#projectEpoch) return false;
      await this.refreshStatus();
      if (epoch !== this.#projectEpoch) return false;
      await this.refreshPlanOnly();
      if (epoch !== this.#projectEpoch) return false;
      ui.toast(tp('publish.meta.saved'));
      return true;
    } catch (err) {
      if (epoch !== this.#projectEpoch) return false;
      this.error = toUiError(err);
      return false;
    } finally {
      if (epoch === this.#projectEpoch) this.busy = false;
    }
  }

  async rollback(confirmWholeSite = false): Promise<PublishRollbackOutcome | null> {
    const epoch = this.#projectEpoch;
    this.busy = true;
    this.error = null;
    try {
      const res = await publishIpc.rollback(confirmWholeSite);
      if (epoch !== this.#projectEpoch) return null;
      if (res.kind === 'confirm_whole_site') {
        this.rollbackWholeSitePending = true;
      } else if (res.kind === 'rolled_back') {
        this.rollbackWholeSitePending = false;
        this.receipt = null;
        await this.refreshAll();
        if (epoch !== this.#projectEpoch) return null;
        ui.toast(tp('publish.receipt.undo'));
      } else if (res.kind === 'error') {
        this.error = res.error;
      }
      return res;
    } catch (err) {
      if (epoch !== this.#projectEpoch) return null;
      this.error = toUiError(err);
      return null;
    } finally {
      if (epoch === this.#projectEpoch) this.busy = false;
    }
  }

  async unpublishSite(): Promise<void> {
    const epoch = this.#projectEpoch;
    this.busy = true;
    this.error = null;
    try {
      const snap = await publishIpc.unpublish();
      if (epoch !== this.#projectEpoch) return;
      this.status = snap;
      const nextPlan = await publishIpc.plan();
      if (epoch !== this.#projectEpoch) return;
      this.plan = nextPlan;
      this.receipt = null;
    } catch (err) {
      if (epoch !== this.#projectEpoch) return;
      this.error = toUiError(err);
    } finally {
      if (epoch === this.#projectEpoch) this.busy = false;
    }
  }

  async deleteSite(): Promise<void> {
    const epoch = this.#projectEpoch;
    this.busy = true;
    this.error = null;
    try {
      const snap = await publishIpc.deleteSite();
      if (epoch !== this.#projectEpoch) return;
      this.status = snap;
      const nextPlan = await publishIpc.plan();
      if (epoch !== this.#projectEpoch) return;
      this.plan = nextPlan;
      this.receipt = null;
      publishQuoteLinks.reset();
    } catch (err) {
      if (epoch !== this.#projectEpoch) return;
      this.error = toUiError(err);
    } finally {
      if (epoch === this.#projectEpoch) this.busy = false;
    }
  }

  async unlinkSite(): Promise<void> {
    const epoch = this.#projectEpoch;
    this.busy = true;
    this.error = null;
    try {
      const snap = await publishIpc.unlinkSite();
      if (epoch !== this.#projectEpoch) return;
      this.status = snap;
      const nextPlan = await publishIpc.plan();
      if (epoch !== this.#projectEpoch) return;
      this.plan = nextPlan;
      this.receipt = null;
      publishQuoteLinks.reset();
    } catch (err) {
      if (epoch !== this.#projectEpoch) return;
      this.error = toUiError(err);
    } finally {
      if (epoch === this.#projectEpoch) this.busy = false;
    }
  }

  async openStudio(): Promise<void> {
    const epoch = this.#projectEpoch;
    this.error = null;
    try {
      const res = await publishIpc.studioHandoff();
      if (res.studio_base_url) this.studioBaseUrl = res.studio_base_url;
      if (epoch !== this.#projectEpoch) return;
      ui.toast(tp('publish.studioOpened'));
    } catch (err) {
      if (epoch !== this.#projectEpoch) return;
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
    const epoch = this.#projectEpoch;
    try {
      await publishIpc.openLiveUrl(url);
    } catch (err) {
      if (epoch !== this.#projectEpoch) return;
      this.error = toUiError(err);
    }
  }

  async #applyRunOutcome(outcome: PublishRunOutcome, input: PublishRunInput, epoch: number): Promise<void> {
    if (epoch !== this.#projectEpoch) return;
    if (outcome.kind === 'published') {
      this.receipt = {
        releaseId: outcome.release_id,
        liveUrl: outcome.live_url,
        publishedCount: outcome.published_count,
        removedCount: outcome.removed_count,
        canUndo: outcome.can_undo,
      };
      await this.refreshStatus();
      if (epoch !== this.#projectEpoch) return;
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

export const publishStore = new PublishStore();
