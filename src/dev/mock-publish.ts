import { PUBLISH_COMMANDS } from '../lib/ipc/types/publish-commands';
import { PUBLISH_PROGRESS, PUBLISH_STATE } from '../lib/ipc/types/events';
import type { PublishAccountView } from '../lib/ipc/types/PublishAccountView';
import type { PublishBookMeta } from '../lib/ipc/types/PublishBookMeta';
import type { PublishChapterItem } from '../lib/ipc/types/PublishChapterItem';
import type { PublishChapterState } from '../lib/ipc/types/PublishChapterState';
import type { PublishClashChapter } from '../lib/ipc/types/PublishClashChapter';
import type { PublishCreateSiteInput } from '../lib/ipc/types/PublishCreateSiteInput';
import type { PublishDeleteQuoteLinkOutcome } from '../lib/ipc/types/PublishDeleteQuoteLinkOutcome';
import type { PublishNodeCue } from '../lib/ipc/types/PublishNodeCue';
import type { PublishPlanSummary } from '../lib/ipc/types/PublishPlanSummary';
import type { PublishQuoteLinkInput } from '../lib/ipc/types/PublishQuoteLinkInput';
import type { PublishQuoteLinkItem } from '../lib/ipc/types/PublishQuoteLinkItem';
import type { PublishQuoteLinkOutcome } from '../lib/ipc/types/PublishQuoteLinkOutcome';
import type { PublishQuoteLinksListOutcome } from '../lib/ipc/types/PublishQuoteLinksListOutcome';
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
  openProjectId(): string | null;
  openProjectTitle(): string | null;
  openProjectDocs(): MockPublishDoc[];
  emit(event: string, payload: unknown): void;
}

interface ProjectPublishState {
  site: PublishSiteLink | null;
  meta: PublishBookMeta;
  liveBodies: Map<string, string>;
  editedOverride: Set<string>;
  history: Array<Map<string, string>>;
  nextRunClash: PublishClashChapter[] | null;
  nextRunCleanRebase: boolean;
  rollbackCrossesSource: boolean;
  quoteLinks: PublishQuoteLinkItem[];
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

function buildSeededSite(seed: MockPublishSeed): PublishSiteLink | null {
  if (!seed.site?.site_id || !seed.site?.slug) return null;
  return {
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
}

export interface PublishMockControls {
  setSignedIn(on: boolean): void;
  setSyncSignedIn(on: boolean): void;
  setTakenSlugs(slugs: string[]): void;
  setNextRunClash(chapters: PublishClashChapter[]): void;
  setNextRunCleanRebase(on: boolean): void;
  holdNextRun(): void;
  releaseHeldRun(): void;
  setSiteState(state: string): void;
  setStudioNodeCount(n: number, crossesRollback?: boolean): void;
  markEdited(docId: string): void;
  studioOpened(): number;
  cleanRebaseCount(): number;
  openedLiveUrls(): string[];
  calls(): string[];
}

export class MockPublish {
  private host: MockPublishHost;
  private enabled: boolean;
  private signedIn: boolean;
  private syncSignedIn: boolean;
  private account: PublishAccountView;
  private projects = new Map<string, ProjectPublishState>();
  private pendingSeed: MockPublishSeed | null;
  private takenSlugs: Set<string>;
  private releaseSeq = 0;
  private studioOpenCount = 0;
  private cleanRebases = 0;
  private liveUrlsOpened: string[] = [];
  private callLog: string[] = [];
  private holdRun = false;
  private heldRunWaiters: Array<() => void> = [];

  constructor(host: MockPublishHost, seed?: MockPublishSeed, enabled = false) {
    this.host = host;
    this.enabled = enabled;
    this.signedIn = seed?.signedIn ?? false;
    this.syncSignedIn = seed?.syncSignedIn ?? false;
    this.account = defaultAccount(seed);
    this.takenSlugs = new Set(seed?.takenSlugs ?? []);
    this.pendingSeed = seed ?? null;
    if (seed?.site?.site_id && seed?.site?.slug) {
      this.account.sites_used = 1;
    }
  }

  isCommand(cmd: string): boolean {
    return this.enabled && PUBLISH_CMD_SET.has(cmd);
  }

  private currentProject(): ProjectPublishState | null {
    const id = this.host.openProjectId();
    if (!id) return null;
    let st = this.projects.get(id);
    if (!st) {
      const seed = this.pendingSeed;
      this.pendingSeed = null;
      st = {
        site: seed ? buildSeededSite(seed) : null,
        meta: defaultMeta(this.host.openProjectTitle()),
        liveBodies: new Map(),
        editedOverride: new Set(),
        history: [],
        nextRunClash: null,
        nextRunCleanRebase: false,
        rollbackCrossesSource: seed?.rollbackCrossesSource ?? false,
        quoteLinks: [],
      };
      this.projects.set(id, st);
    } else {
      const title = this.host.openProjectTitle();
      if (title && st.meta.title === 'Untitled Book') {
        st.meta = { ...st.meta, title };
      }
    }
    return st;
  }

  private syncSitesUsed(): void {
    let used = 0;
    for (const st of this.projects.values()) {
      if (st.site) used += 1;
    }
    this.account.sites_used = used;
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
        const st = this.currentProject();
        if (st) st.nextRunClash = chapters;
      },
      setNextRunCleanRebase: (on) => {
        const st = this.currentProject();
        if (st) st.nextRunCleanRebase = on;
      },
      holdNextRun: () => {
        this.holdRun = true;
      },
      releaseHeldRun: () => {
        this.holdRun = false;
        this.heldRunWaiters.splice(0).forEach((fn) => fn());
      },
      setSiteState: (state) => {
        const st = this.currentProject();
        if (st?.site) {
          st.site = { ...st.site, state };
          this.emitState();
        }
      },
      setStudioNodeCount: (n, crossesRollback = true) => {
        const st = this.currentProject();
        if (st?.site) {
          st.site = { ...st.site, studio_node_count: n };
          st.rollbackCrossesSource = crossesRollback;
          this.emitState();
        }
      },
      markEdited: (docId) => {
        const st = this.currentProject();
        if (st) {
          st.editedOverride.add(docId);
          this.emitState();
        }
      },
      studioOpened: () => this.studioOpenCount,
      cleanRebaseCount: () => this.cleanRebases,
      openedLiveUrls: () => [...this.liveUrlsOpened],
      calls: () => [...this.callLog],
    };
  }

  private emitState(): void {
    this.host.emit(PUBLISH_STATE, this.buildStatus());
  }

  private buildCues(st: ProjectPublishState | null): Record<string, PublishNodeCue> {
    const cues: Record<string, PublishNodeCue> = {};
    if (!st?.site) return cues;
    for (const doc of this.host.openProjectDocs()) {
      if (doc.docType === 'comic') {
        cues[doc.id] = 'studio';
      } else if (st.liveBodies.has(doc.id)) {
        const dirty = st.editedOverride.has(doc.id) || st.liveBodies.get(doc.id) !== doc.body;
        cues[doc.id] = dirty ? 'edited' : 'live';
      }
    }
    return cues;
  }

  private buildDocChapterIds(st: ProjectPublishState | null): Record<string, string> {
    const out: Record<string, string> = {};
    if (!st?.site || st.site.state !== 'published') return out;
    for (const doc of this.host.openProjectDocs()) {
      if (doc.docType === 'comic' || doc.docType === 'vn') continue;
      if (st.liveBodies.has(doc.id)) out[doc.id] = doc.id;
    }
    return out;
  }

  private buildStatus(): PublishStatusSnapshot {
    const st = this.currentProject();
    return {
      signed_in: this.signedIn,
      sync_signed_in: this.syncSignedIn,
      keychain_ok: true,
      account: this.signedIn ? { ...this.account } : null,
      site: st?.site ? { ...st.site } : null,
      book_meta: st ? { ...st.meta } : null,
      node_cues: this.buildCues(st),
      doc_chapter_ids: this.buildDocChapterIds(st),
      busy: false,
      offline: false,
      last_error: null,
    };
  }

  private buildPlan(): PublishPlanSummary {
    const st = this.currentProject();
    const docs = this.host.openProjectDocs();
    const chapters: PublishChapterItem[] = [];
    let nextUpId: string | null = null;
    let editedCount = 0;
    let unpublishedCount = 0;
    let liveUnchangedCount = 0;
    let studioCount = st?.site?.studio_node_count ?? 0;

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
      if (st?.liveBodies.has(doc.id)) {
        const dirty = st.editedOverride.has(doc.id) || st.liveBodies.get(doc.id) !== doc.body;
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
    const st = this.currentProject();
    if (!st) {
      return {
        kind: 'error',
        error: { code: 'not_found', message: 'No open project.', retry_after_secs: null, chapter_titles: [], hard_stop: false },
      };
    }
    const slug = input.slug.trim().toLowerCase();
    const claimedElsewhere = [...this.projects.values()].some((p) => p !== st && p.site?.slug === slug);
    if (this.takenSlugs.has(slug) || claimedElsewhere) {
      return { kind: 'slug_taken' };
    }
    this.host.emit(PUBLISH_PROGRESS, { stage: 'creating_site', done: 0, total: 1 });
    st.meta = {
      ...st.meta,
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
    st.site = {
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
    this.syncSitesUsed();
    return this.applyPublish({
      publish_node_ids: input.chapter_ids,
      remove_node_ids: [],
      confirm_bring_online: true,
    });
  }

  private applyPublish(input: PublishRunInput): PublishRunOutcome {
    const st = this.currentProject();
    if (!st?.site) {
      return {
        kind: 'error',
        error: { code: 'not_found', message: 'No linked site.', retry_after_secs: null, chapter_titles: [], hard_stop: false },
      };
    }
    if (st.site.state === 'taken_down') {
      return {
        kind: 'error',
        error: { code: 'taken_down', message: 'This site has been taken down.', retry_after_secs: null, chapter_titles: [], hard_stop: true },
      };
    }
    if (st.site.state === 'unpublished' && !input.confirm_bring_online) {
      return { kind: 'offline_site_confirm', remote_state: 'unpublished' };
    }
    if (st.nextRunClash) {
      const chapters = st.nextRunClash;
      st.nextRunClash = null;
      return { kind: 'clash', chapters, metadata_changed: false, remote_state: st.site.state };
    }
    if (st.nextRunCleanRebase) {
      st.nextRunCleanRebase = false;
      this.releaseSeq += 1;
      this.cleanRebases += 1;
      this.host.emit(PUBLISH_PROGRESS, { stage: 'syncing_snapshot', done: 0, total: 1 });
      this.host.emit(PUBLISH_PROGRESS, { stage: 'preflight', done: 0, total: 1 });
      this.host.emit(PUBLISH_PROGRESS, { stage: 'committing', done: 1, total: 1 });
    }

    const prevRelease = st.site.active_release_id;
    st.history.push(new Map(st.liveBodies));
    const docsById = new Map(this.host.openProjectDocs().map((d) => [d.id, d]));
    let publishedCount = 0;
    for (const id of input.publish_node_ids) {
      const doc = docsById.get(id);
      if (!doc) continue;
      publishedCount += 1;
      st.liveBodies.set(id, doc.body);
      st.editedOverride.delete(id);
    }
    let removedCount = 0;
    for (const id of input.remove_node_ids) {
      if (st.liveBodies.delete(id)) removedCount += 1;
      st.editedOverride.delete(id);
    }
    this.releaseSeq += 1;
    const releaseId = `rel_${this.releaseSeq}`;
    const canUndo = st.history.length > 1;
    st.site = {
      ...st.site,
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
      live_url: st.site.live_url,
      published_count: publishedCount,
      removed_count: removedCount,
      can_undo: canUndo,
    };
  }

  private rollback(confirmWholeSite: boolean): PublishRollbackOutcome {
    const st = this.currentProject();
    if (!st?.site) {
      return {
        kind: 'error',
        error: { code: 'not_found', message: 'No linked site.', retry_after_secs: null, chapter_titles: [], hard_stop: false },
      };
    }
    if (st.rollbackCrossesSource && !confirmWholeSite) {
      return { kind: 'confirm_whole_site' };
    }
    const prev = st.history.pop();
    if (prev) st.liveBodies = prev;
    this.releaseSeq += 1;
    const releaseId = `rel_${this.releaseSeq}`;
    st.site = {
      ...st.site,
      active_release_id: releaseId,
      can_undo: st.history.length > 1,
      last_synced_at: Date.now(),
    };
    this.emitState();
    return { kind: 'rolled_back', release_id: releaseId, live_url: st.site.live_url };
  }

  private updateMetadata(patch: PublishUpdateMetaInput): PublishBookMeta {
    const st = this.currentProject();
    if (!st) return defaultMeta(null);
    st.meta = {
      ...st.meta,
      title: patch.title ?? st.meta.title,
      subtitle: patch.subtitle !== undefined ? patch.subtitle : st.meta.subtitle,
      author: patch.author ?? st.meta.author,
      lang: patch.lang ?? st.meta.lang,
      blurb: patch.blurb ?? st.meta.blurb,
      kind: patch.kind ?? st.meta.kind,
      status: patch.status ?? st.meta.status,
      tags: patch.tags ?? st.meta.tags,
      support_links: patch.support_links ?? st.meta.support_links,
      cover_path: patch.cover_path !== undefined ? patch.cover_path : st.meta.cover_path,
    };
    this.emitState();
    return { ...st.meta };
  }

  private unlinkCurrentSite(): PublishStatusSnapshot {
    const st = this.currentProject();
    if (st) {
      st.site = null;
      st.liveBodies.clear();
      st.editedOverride.clear();
      st.history = [];
      st.nextRunClash = null;
      st.nextRunCleanRebase = false;
      st.rollbackCrossesSource = false;
      st.quoteLinks = [];
      this.syncSitesUsed();
    }
    this.emitState();
    return this.buildStatus();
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
        throw {
          kind: 'not_implemented',
          message: 'Browser sign-in is not available yet; sign in with your Kalem account instead.',
        };
      case 'publish_sign_out':
        this.signedIn = false;
        this.emitState();
        return this.buildStatus();
      case 'publish_create_site':
        return this.createSite(args.input as PublishCreateSiteInput);
      case 'publish_update_metadata':
        return this.updateMetadata(args.patch as PublishUpdateMetaInput);
      case 'publish_plan':
        return this.buildPlan();
      case 'publish_run': {
        if (this.holdRun) {
          this.holdRun = false;
          this.host.emit(PUBLISH_PROGRESS, { stage: 'uploading', done: 0, total: 1 });
          await new Promise<void>((resolve) => {
            this.heldRunWaiters.push(resolve);
          });
        }
        return this.applyPublish(args.input as PublishRunInput);
      }
      case 'publish_rollback':
        return this.rollback(Boolean(args.confirmWholeSite));
      case 'publish_unpublish': {
        const st = this.currentProject();
        if (st?.site) st.site = { ...st.site, state: 'unpublished' };
        this.emitState();
        return this.buildStatus();
      }
      case 'publish_delete_site':
      case 'publish_unlink_site':
        return this.unlinkCurrentSite();
      case 'publish_studio_handoff':
        this.studioOpenCount += 1;
        return { opened: true, studio_base_url: 'https://studio.kalem.ink' } satisfies PublishStudioHandoffResult;
      case 'publish_open_live_url': {
        const st = this.currentProject();
        if (typeof args.url === 'string') this.liveUrlsOpened.push(args.url);
        else if (st?.site) this.liveUrlsOpened.push(st.site.live_url);
        return null;
      }
      case 'publish_create_quote_link': {
        const input = args.input as PublishQuoteLinkInput;
        const st = this.currentProject();
        if (!st?.site || st.site.state !== 'published') {
          return {
            kind: 'error',
            error: {
              code: 'quote_not_published',
              message: 'Publish this chapter before creating a hosted quote link.',
              retry_after_secs: null,
              chapter_titles: [],
              hard_stop: false,
            },
          } satisfies PublishQuoteLinkOutcome;
        }
        const liveBody = st.liveBodies.get(input.doc_id);
        const norm = (s: string) =>
          s
            .replace(/[*_`~#]/g, '')
            .replace(/\s+/g, ' ')
            .trim();
        const quote = norm(input.quote_text);
        if (!liveBody || !quote || !norm(liveBody).includes(quote)) {
          return {
            kind: 'error',
            error: {
              code: 'quote_not_published',
              message: 'That passage does not match the published chapter text.',
              retry_after_secs: null,
              chapter_titles: [],
              hard_stop: false,
            },
          } satisfies PublishQuoteLinkOutcome;
        }
        const showColophon = this.account.plan === 'free' ? true : input.show_colophon;
        const existing = st.quoteLinks.find(
          (q) =>
            q.node_id === input.doc_id &&
            q.quote_text === quote &&
            q.theme_id === input.theme_id &&
            q.show_colophon === showColophon,
        );
        if (existing) {
          return { kind: 'created', result: { item: existing, reused: true } } satisfies PublishQuoteLinkOutcome;
        }
        const alphabet = 'abcdefghijklmnopqrstuvwxyz234567';
        let n = ++this.releaseSeq;
        let encoded = '';
        while (n > 0) {
          encoded = alphabet[n % 32] + encoded;
          n = Math.floor(n / 32);
        }
        const quoteId = `q${encoded.padStart(24, 'a')}a`.slice(0, 26);
        const host = `${st.site.slug}.kalem.page`;
        const now = Date.now();
        const item: PublishQuoteLinkItem = {
          quote_id: quoteId,
          node_id: input.doc_id,
          theme_id: input.theme_id,
          quote_text: quote,
          show_colophon: showColophon,
          url: `https://${host}/q/${quoteId}`,
          image_url: `https://${host}/_quotes/${quoteId}.png`,
          chapter_url: `https://${host}/c/${input.doc_id}`,
          created_at: now,
          updated_at: now,
        };
        st.quoteLinks = [item, ...st.quoteLinks];
        return { kind: 'created', result: { item, reused: false } } satisfies PublishQuoteLinkOutcome;
      }
      case 'publish_list_quote_links': {
        const st = this.currentProject();
        return { kind: 'loaded', items: st ? [...st.quoteLinks] : [] } satisfies PublishQuoteLinksListOutcome;
      }
      case 'publish_delete_quote_link': {
        const quoteId = String(args.quoteId ?? '');
        const st = this.currentProject();
        if (st) st.quoteLinks = st.quoteLinks.filter((q) => q.quote_id !== quoteId);
        return { kind: 'deleted' } satisfies PublishDeleteQuoteLinkOutcome;
      }
      default:
        throw new Error(`unknown publish command ${cmd}`);
    }
  }
}
