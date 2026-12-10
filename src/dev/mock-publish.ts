import { PUBLISH_COMMANDS } from '../lib/ipc/types/publish-commands';
import { PUBLISH_PROGRESS, PUBLISH_STATE } from '../lib/ipc/types/events';
import type { PublishAccountView } from '../lib/ipc/types/PublishAccountView';
import type { PublishBookMeta } from '../lib/ipc/types/PublishBookMeta';
import type { PublishChapterItem } from '../lib/ipc/types/PublishChapterItem';
import type { PublishChapterState } from '../lib/ipc/types/PublishChapterState';
import type { PublishClashChapter } from '../lib/ipc/types/PublishClashChapter';
import type { PublishCreateSiteInput } from '../lib/ipc/types/PublishCreateSiteInput';
import type { PublishNodeCue } from '../lib/ipc/types/PublishNodeCue';
import type { PublishPlanSummary } from '../lib/ipc/types/PublishPlanSummary';
import type { PublishRollbackOutcome } from '../lib/ipc/types/PublishRollbackOutcome';
import type { PublishRunInput } from '../lib/ipc/types/PublishRunInput';
import type { PublishRunOutcome } from '../lib/ipc/types/PublishRunOutcome';
import type { PublishSiteLink } from '../lib/ipc/types/PublishSiteLink';
import type { PublishStatusSnapshot } from '../lib/ipc/types/PublishStatusSnapshot';
import type { PublishStudioHandoffResult } from '../lib/ipc/types/PublishStudioHandoffResult';
import type { PublishUpdateMetaInput } from '../lib/ipc/types/PublishUpdateMetaInput';

export interface MockPublishDoc {
  id: string;
  title: string;
  body: string;
  docType?: 'prose' | 'comic' | 'vn' | null;
  compile?: boolean;
}

export interface MockPublishSeed {
  signedIn?: boolean;
  syncSignedIn?: boolean;
  plan?: 'free' | 'paid';
  takenSlugs?: string[];
  site?: Partial<PublishSiteLink>;
  studioNodeCount?: number;
  rollbackCrossesSource?: boolean;
}

export interface MockPublishHost {
  openProjectTitle(): string | null;
  openProjectDocs(): MockPublishDoc[];
  emit(event: string, payload: unknown): void;
}

const PUBLISH_CMD_SET = new Set<string>(PUBLISH_COMMANDS);

function slugify(text: string): string {
  return (
    text
      .toLowerCase()
      .replace(/[^a-z0-9]+/g, '-')
      .replace(/^-+|-+$/g, '') || 'chapter'
  );
}

function defaultAccount(seed?: MockPublishSeed): PublishAccountView {
  return {
    account_id: 'acc_mock_01',
    plan: seed?.plan ?? 'free',
    paid_until: null,
    account_status: 'active',
    sites_used: 0,
    sites_limit: 3,
    storage_bytes: 0,
    storage_limit_bytes: 250_000_000,
    max_asset_bytes: 5_000_000,
    max_nodes_per_site: 500,
    auth_mode: seed?.syncSignedIn ? 'sync_linked' : 'browser_pkce',
  };
}

function defaultMeta(title: string | null): PublishBookMeta {
  return {
    title: title ?? 'Untitled Book',
    subtitle: null,
    author: 'Nadia Tan',
    lang: 'en',
    blurb: '',
    kind: 'serial',
    status: 'ongoing',
    tags: [],
    support_links: [],
    cover_path: null,
  };
}

export interface PublishMockControls {
  setSignedIn(on: boolean): void;
  setSyncSignedIn(on: boolean): void;
  setTakenSlugs(slugs: string[]): void;
  setNextRunClash(chapters: PublishClashChapter[]): void;
  setSiteState(state: string): void;
  setStudioNodeCount(n: number, crossesRollback?: boolean): void;
  markEdited(docId: string): void;
  studioOpened(): number;
  openedLiveUrls(): string[];
  calls(): string[];
}

export class MockPublish {
  private host: MockPublishHost;
  private enabled: boolean;
  private signedIn: boolean;
  private syncSignedIn: boolean;
  private account: PublishAccountView;
  private site: PublishSiteLink | null = null;
  private meta: PublishBookMeta;
  private liveBodies = new Map<string, string>();
  private editedOverride = new Set<string>();
  private history: Array<Map<string, string>> = [];
  private takenSlugs: Set<string>;
  private nextRunClash: PublishClashChapter[] | null = null;
  private rollbackCrossesSource: boolean;
  private releaseSeq = 0;
  private studioOpenCount = 0;
  private liveUrlsOpened: string[] = [];
  private callLog: string[] = [];

  constructor(host: MockPublishHost, seed?: MockPublishSeed, enabled = false) {
    this.host = host;
    this.enabled = enabled;
    this.signedIn = seed?.signedIn ?? false;
    this.syncSignedIn = seed?.syncSignedIn ?? false;
    this.account = defaultAccount(seed);
    this.meta = defaultMeta(host.openProjectTitle());
    this.takenSlugs = new Set(seed?.takenSlugs ?? []);
    this.rollbackCrossesSource = seed?.rollbackCrossesSource ?? false;
    if (seed?.site?.site_id && seed?.site?.slug) {
      this.site = {
        site_id: seed.site.site_id,
        slug: seed.site.slug,
        kind: seed.site.kind ?? 'serial',
        lang: seed.site.lang ?? 'en',
        state: seed.site.state ?? 'published',
        live_url: seed.site.live_url ?? `https://${seed.site.slug}.kalem.page`,
        custom_domain: seed.site.custom_domain ?? null,
        active_release_id: seed.site.active_release_id ?? 'rel_seed_1',
        previous_release_id: seed.site.previous_release_id ?? null,
        can_undo: seed.site.can_undo ?? false,
        last_synced_at: seed.site.last_synced_at ?? Date.now(),
        studio_node_count: seed.studioNodeCount ?? seed.site.studio_node_count ?? 0,
        storage_bytes: seed.site.storage_bytes ?? 0,
      };
      this.account.sites_used = 1;
    }
  }

  isCommand(cmd: string): boolean {
    return this.enabled && PUBLISH_CMD_SET.has(cmd);
  }

  controls(): PublishMockControls {
    return {
      setSignedIn: (on) => {
        this.signedIn = on;
        this.emitState();
      },
      setSyncSignedIn: (on) => {
        this.syncSignedIn = on;
        this.emitState();
      },
      setTakenSlugs: (slugs) => {
        this.takenSlugs = new Set(slugs);
      },
      setNextRunClash: (chapters) => {
        this.nextRunClash = chapters;
      },
      setSiteState: (state) => {
        if (this.site) {
          this.site = { ...this.site, state };
          this.emitState();
        }
      },
      setStudioNodeCount: (n, crossesRollback = true) => {
        if (this.site) {
          this.site = { ...this.site, studio_node_count: n };
          this.rollbackCrossesSource = crossesRollback;
          this.emitState();
        }
      },
      markEdited: (docId) => {
        this.editedOverride.add(docId);
        this.emitState();
      },
      studioOpened: () => this.studioOpenCount,
      openedLiveUrls: () => [...this.liveUrlsOpened],
      calls: () => [...this.callLog],
    };
  }

  private emitState(): void {
    this.host.emit(PUBLISH_STATE, this.buildStatus());
  }

  private buildCues(): Record<string, PublishNodeCue> {
    const cues: Record<string, PublishNodeCue> = {};
    if (!this.site) return cues;
    for (const doc of this.host.openProjectDocs()) {
      if (doc.docType === 'comic') {
        cues[doc.id] = 'studio';
      } else if (this.liveBodies.has(doc.id)) {
        const dirty = this.editedOverride.has(doc.id) || this.liveBodies.get(doc.id) !== doc.body;
        cues[doc.id] = dirty ? 'edited' : 'live';
      }
    }
    return cues;
  }

  private buildStatus(): PublishStatusSnapshot {
    const title = this.host.openProjectTitle();
    if (title && this.meta.title === 'Untitled Book') {
      this.meta = { ...this.meta, title };
    }
    return {
      signed_in: this.signedIn,
      sync_signed_in: this.syncSignedIn,
      keychain_ok: true,
      account: this.signedIn ? { ...this.account } : null,
      site: this.site ? { ...this.site } : null,
      book_meta: title ? { ...this.meta } : null,
      node_cues: this.buildCues(),
      busy: false,
      offline: false,
      last_error: null,
    };
  }

  private buildPlan(): PublishPlanSummary {
    const docs = this.host.openProjectDocs();
    const chapters: PublishChapterItem[] = [];
    let nextUpId: string | null = null;
    let editedCount = 0;
    let unpublishedCount = 0;
    let liveUnchangedCount = 0;
    let studioCount = this.site?.studio_node_count ?? 0;

    for (const doc of docs) {
      if (doc.docType === 'comic') {
        studioCount = Math.max(studioCount, 1);
        continue;
      }
      if (doc.compile === false || doc.docType === 'vn') continue;
      const wordCount = doc.body.trim() ? doc.body.trim().split(/\s+/).length : 0;
      let state: PublishChapterState;
      let preselected = false;
      let diffSummary: string | null = null;
      if (this.liveBodies.has(doc.id)) {
        const dirty = this.editedOverride.has(doc.id) || this.liveBodies.get(doc.id) !== doc.body;
        if (dirty) {
          state = 'edited';
          editedCount += 1;
          diffSummary = 'Edited locally';
        } else {
          state = 'live_unchanged';
          liveUnchangedCount += 1;
        }
      } else if (!nextUpId) {
        state = 'next_up';
        nextUpId = doc.id;
        preselected = true;
        unpublishedCount += 1;
      } else {
        state = 'unpublished';
        unpublishedCount += 1;
      }
      chapters.push({
        node_id: doc.id,
        parent_id: null,
        parent_title: null,
        title: doc.title,
        slug: slugify(doc.title),
        status: null,
        word_count: wordCount,
        state,
        preselected,
        diff_summary: diffSummary,
        has_images: false,
      });
    }

    return {
      chapters,
      next_up_id: nextUpId,
      edited_count: editedCount,
      unpublished_count: unpublishedCount,
      live_unchanged_count: liveUnchangedCount,
      studio_node_count: studioCount,
      estimated_upload_bytes: 2048,
      metadata_changed: false,
      warnings: [],
    };
  }

  private createSite(input: PublishCreateSiteInput): PublishRunOutcome {
    const slug = input.slug.trim().toLowerCase();
    if (this.takenSlugs.has(slug)) {
      return { kind: 'slug_taken' };
    }
    this.host.emit(PUBLISH_PROGRESS, { stage: 'creating_site', done: 0, total: 1 });
    this.meta = {
      ...this.meta,
      title: input.title,
      subtitle: input.subtitle,
      author: input.author,
      lang: input.lang,
      blurb: input.blurb ?? '',
      kind: input.kind,
      status: input.status ?? 'ongoing',
      tags: [...input.tags],
      support_links: [...input.support_links],
      cover_path: input.cover_path,
    };
    this.releaseSeq += 1;
    this.site = {
      site_id: `site_mock_${this.releaseSeq}`,
      slug,
      kind: input.kind,
      lang: input.lang,
      state: 'published',
      live_url: `https://${slug}.kalem.page`,
      custom_domain: null,
      active_release_id: `rel_${this.releaseSeq}`,
      previous_release_id: null,
      can_undo: false,
      last_synced_at: Date.now(),
      studio_node_count: 0,
      storage_bytes: 2048,
    };
    this.account.sites_used = Math.max(this.account.sites_used, 1);
    return this.applyPublish({
      publish_node_ids: input.chapter_ids,
      remove_node_ids: [],
      confirm_bring_online: true,
    });
  }

  private applyPublish(input: PublishRunInput): PublishRunOutcome {
    if (!this.site) {
      return {
        kind: 'error',
        error: { code: 'not_found', message: 'No linked site.', retry_after_secs: null, chapter_titles: [], hard_stop: false },
      };
    }
    if (this.site.state === 'taken_down') {
      return {
        kind: 'error',
        error: { code: 'taken_down', message: 'This site has been taken down.', retry_after_secs: null, chapter_titles: [], hard_stop: true },
      };
    }
    if (this.site.state === 'unpublished' && !input.confirm_bring_online) {
      return { kind: 'offline_site_confirm', remote_state: 'unpublished' };
    }
    if (this.nextRunClash) {
      const chapters = this.nextRunClash;
      this.nextRunClash = null;
      return { kind: 'clash', chapters, metadata_changed: false, remote_state: this.site.state };
    }

    const prevRelease = this.site.active_release_id;
    this.history.push(new Map(this.liveBodies));
    const docsById = new Map(this.host.openProjectDocs().map((d) => [d.id, d]));
    let publishedCount = 0;
    for (const id of input.publish_node_ids) {
      const doc = docsById.get(id);
      if (!doc) continue;
      publishedCount += 1;
      this.liveBodies.set(id, doc.body);
      this.editedOverride.delete(id);
    }
    let removedCount = 0;
    for (const id of input.remove_node_ids) {
      if (this.liveBodies.delete(id)) removedCount += 1;
      this.editedOverride.delete(id);
    }
    this.releaseSeq += 1;
    const releaseId = `rel_${this.releaseSeq}`;
    const canUndo = this.history.length > 1;
    this.site = {
      ...this.site,
      state: 'published',
      active_release_id: releaseId,
      previous_release_id: prevRelease,
      can_undo: canUndo,
      last_synced_at: Date.now(),
    };
    this.emitState();
    return {
      kind: 'published',
      release_id: releaseId,
      live_url: this.site.live_url,
      published_count: publishedCount,
      removed_count: removedCount,
      can_undo: canUndo,
    };
  }

  private rollback(confirmWholeSite: boolean): PublishRollbackOutcome {
    if (!this.site) {
      return {
        kind: 'error',
        error: { code: 'not_found', message: 'No linked site.', retry_after_secs: null, chapter_titles: [], hard_stop: false },
      };
    }
    if (this.rollbackCrossesSource && !confirmWholeSite) {
      return { kind: 'confirm_whole_site' };
    }
    const prev = this.history.pop();
    if (prev) {
      this.liveBodies = prev;
    }
    this.releaseSeq += 1;
    const releaseId = `rel_${this.releaseSeq}`;
    this.site = {
      ...this.site,
      active_release_id: releaseId,
      can_undo: this.history.length > 1,
      last_synced_at: Date.now(),
    };
    this.emitState();
    return { kind: 'rolled_back', release_id: releaseId, live_url: this.site.live_url };
  }

  async handle(cmd: string, args: Record<string, unknown> = {}): Promise<unknown> {
    this.callLog.push(cmd);
    switch (cmd) {
      case 'publish_status':
      case 'publish_refresh_snapshot':
        return this.buildStatus();
      case 'publish_account':
        return this.signedIn ? { ...this.account } : null;
      case 'publish_sign_in_sync':
        this.signedIn = true;
        this.account = { ...this.account, auth_mode: 'sync_linked' };
        this.emitState();
        return this.buildStatus();
      case 'publish_sign_in_browser':
        this.signedIn = true;
        this.account = { ...this.account, auth_mode: 'browser_pkce' };
        this.emitState();
        return this.buildStatus();
      case 'publish_sign_out':
        this.signedIn = false;
        this.emitState();
        return this.buildStatus();
      case 'publish_create_site':
        return this.createSite(args.input as PublishCreateSiteInput);
      case 'publish_update_metadata': {
        const patch = args.patch as PublishUpdateMetaInput;
        this.meta = {
          ...this.meta,
          title: patch.title ?? this.meta.title,
          subtitle: patch.subtitle !== undefined ? patch.subtitle : this.meta.subtitle,
          author: patch.author ?? this.meta.author,
          lang: patch.lang ?? this.meta.lang,
          blurb: patch.blurb ?? this.meta.blurb,
          kind: patch.kind ?? this.meta.kind,
          status: patch.status ?? this.meta.status,
          tags: patch.tags ?? this.meta.tags,
          support_links: patch.support_links ?? this.meta.support_links,
          cover_path: patch.cover_path !== undefined ? patch.cover_path : this.meta.cover_path,
        };
        this.emitState();
        return { ...this.meta };
      }
      case 'publish_plan':
        return this.buildPlan();
      case 'publish_run':
        return this.applyPublish(args.input as PublishRunInput);
      case 'publish_rollback':
        return this.rollback(Boolean(args.confirmWholeSite));
      case 'publish_unpublish':
        if (this.site) this.site = { ...this.site, state: 'unpublished' };
        this.emitState();
        return this.buildStatus();
      case 'publish_delete_site':
      case 'publish_unlink_site':
        this.site = null;
        this.liveBodies.clear();
        this.editedOverride.clear();
        this.history = [];
        this.emitState();
        return this.buildStatus();
      case 'publish_studio_handoff':
        this.studioOpenCount += 1;
        return { opened: true, studio_base_url: 'https://studio.kalem.ink' } satisfies PublishStudioHandoffResult;
      case 'publish_open_live_url':
        if (typeof args.url === 'string') this.liveUrlsOpened.push(args.url);
        else if (this.site) this.liveUrlsOpened.push(this.site.live_url);
        return null;
      default:
        throw new Error(`unknown publish command ${cmd}`);
    }
  }
}
