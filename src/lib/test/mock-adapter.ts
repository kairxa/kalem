import { emit } from '@tauri-apps/api/event';
import { mockIPC } from '@tauri-apps/api/mocks';
import importContractJson from '../../../src-tauri/tests/fixtures/contract/import.json';
import type { BinderNode } from '../ipc/types/BinderNode';
import type { BinderTree } from '../ipc/types/BinderTree';
import type { Alias } from '../ipc/types/Alias';
import type { AssetInfo } from '../ipc/types/AssetInfo';
import type { CheckpointReason } from '../ipc/types/CheckpointReason';
import type { CodexEntry } from '../ipc/types/CodexEntry';
import type { CodexKind } from '../ipc/types/CodexKind';
import type { Collection } from '../ipc/types/Collection';
import type { CompileConfig } from '../ipc/types/CompileConfig';
import type { CompilePreset } from '../ipc/types/CompilePreset';
import type { Counts } from '../ipc/types/Counts';
import type { Diff } from '../ipc/types/Diff';
import type { FamilyRequest } from '../ipc/types/FamilyRequest';
import type { FamilySuggestion } from '../ipc/types/FamilySuggestion';
import type { FieldDef } from '../ipc/types/FieldDef';
import type { SystemFont } from '../ipc/types/SystemFont';
import type { JsonValue } from '../ipc/types/serde_json/JsonValue';
import type { PlotConfig } from '../ipc/types/PlotConfig';
import type { PlotlineDef } from '../ipc/types/PlotlineDef';
import type { ProjectInfo } from '../ipc/types/ProjectInfo';
import type { ProjectSnapshot } from '../ipc/types/ProjectSnapshot';
import type { ResearchItem } from '../ipc/types/ResearchItem';
import type { ResearchListing } from '../ipc/types/ResearchListing';
import type { RevisionMark } from '../ipc/types/RevisionMark';
import type { RevisionStatus } from '../ipc/types/RevisionStatus';
import type { StatsSeries } from '../ipc/types/StatsSeries';
import type { Version } from '../ipc/types/Version';
import { hash12, MIME } from '../../dev/mock-assets';
import { normalizeQuery } from '../../dev/mock-collections';
import type { MockRound } from '../../dev/mock-revision';
import { outlineNodes } from '../../dev/mock-import';
import { deriveFields, RESERVED_FIELDS } from '../../dev/mock-fields';
import type { ImportContract } from '../../dev/mock-import';
import type { ImportKind } from '../ipc/types/ImportKind';
import type { ImportReport } from '../ipc/types/ImportReport';
import { MockBackend } from '../../dev/mock-backend';
import { MOCK_RESOURCES } from '../../dev/mock-resources';

type Args = Record<string, unknown>;

const SEED_ROOT = '/home/me/lantern';

export const RESERVED: FieldDef[] = RESERVED_FIELDS;

const ZERO = { words: 0, chars: 0 };

const folderOf = (id: string, title: string, children: BinderNode[] = []): BinderNode => ({
  id,
  kind: 'folder',
  title,
  path: `manuscript/${id}`,
  label: null,
  status: null,
  trashed_from: null,
  counts: { ...ZERO },
  synopsis: null,
  keywords: [],
  meta: {},
  doc_type: null,
  compile: true,
  children,
});
const docOf = (id: string, title: string): BinderNode => ({
  id,
  kind: 'doc',
  title,
  path: `manuscript/${id}.md`,
  label: null,
  status: 'draft',
  trashed_from: null,
  counts: { ...ZERO },
  synopsis: null,
  keywords: [],
  meta: {},
  doc_type: null,
  compile: true,
  children: [],
});

export function sampleTree(): BinderTree {
  return {
    manuscript: folderOf('root0000', 'Manuscript', [
      folderOf('ch1', 'Chapter 1', [docOf('s1', 'Platform'), docOf('s2', 'Lanterns')]),
      folderOf('ch2', 'Chapter 2', [docOf('s3', 'Postmark')]),
      docOf('s4', 'Epilogue'),
    ]),
    trash: [],
  };
}

const docFile = (id: string, title: string, body: string) => `---\nid: ${id}\ntitle: ${title}\nstatus: draft\n---\n${body}`;

function seedFiles(): Record<string, string> {
  return {
    'kalem.yaml': [
      'id: p0000001',
      'title: The Lantern Ferry',
      'lang: en',
      'targets:',
      '  project: 90000',
      '  session: 1000',
      '  unit: words',
      'labels: [scene, chapter]',
      'statuses: [todo, draft, revised, done]',
      '',
    ].join('\n'),
    'manuscript/_folder.yaml': 'id: root0000\ntitle: Manuscript\norder: [ch1, ch2, s4]\n',
    'manuscript/Chapter 1/_folder.yaml': 'id: ch1\ntitle: Chapter 1\norder: [s1, s2]\n',
    'manuscript/Chapter 1/Platform.md': docFile('s1', 'Platform', 'The ferry was late.'),
    'manuscript/Chapter 1/Lanterns.md': docFile('s2', 'Lanterns', 'Lanterns on the water.'),
    'manuscript/Chapter 2/_folder.yaml': 'id: ch2\ntitle: Chapter 2\norder: [s3]\n',
    'manuscript/Chapter 2/Postmark.md': docFile('s3', 'Postmark', 'A postmark.'),
    'manuscript/Epilogue.md': docFile('s4', 'Epilogue', 'The end.'),
  };
}

export class TestBackend {
  readonly mock: MockBackend;
  calls: { cmd: string; args: Args }[] = [];
  writeGate: Promise<void> | null = null;
  readGate: Promise<void> | null = null;
  metaGate: Promise<void> | null = null;
  targetsGate: Promise<void> | null = null;
  evalGate: Promise<void> | null = null;
  historyGate: Promise<void> | null = null;
  assetGate: Promise<void> | null = null;
  marksGate: Promise<void> | null = null;
  importGate: Promise<void> | null = null;
  holds = new Map<string, Promise<void>>();
  writeQueue: Array<'busy' | { error: unknown }> = [];
  recoveryQueue: Array<{ error: unknown }> = [];
  sessionQueue: Array<{ error: unknown }> = [];
  metaQueue: unknown[] = [];
  evalQueue: unknown[] = [];
  compileQueue: unknown[] = [];
  bookQueue: unknown[] = [];
  m3Fail = new Map<string, unknown>();
  m4Fail = new Map<string, unknown>();
  m5bFail = new Map<string, unknown>();
  m6bFail = new Map<string, unknown>();
  dialogAnswers: (string | null)[] = [];
  openAnswers: (string | string[] | null)[] = [];
  appStore: Record<string, unknown> | null = null;
  suggest: ((req: FamilyRequest) => FamilySuggestion) | null = null;
  marksFor: ((id: string, body: string) => RevisionMark[]) | null = null;
  diff: Diff | null = null;
  importReport: Omit<ImportReport, 'kind' | 'source'> | null = null;
  series: StatsSeries | null = null;

  constructor() {
    this.mock = new MockBackend((event, payload) => void emit(event, payload), { seed: 'empty', tzOffsetMin: 420 }, { resources: MOCK_RESOURCES, imports: importContractJson as unknown as ImportContract });
    this.mock.loadFiles(SEED_ROOT, seedFiles());
  }

  install(): this {
    mockIPC((cmd, args) => this.route(cmd, (args ?? {}) as Args), { shouldMockEvents: true });
    const internals = (window as unknown as { __TAURI_INTERNALS__?: { convertFileSrc?: (p: string, proto?: string) => string } }).__TAURI_INTERNALS__;
    if (internals && !internals.convertFileSrc) {
      internals.convertFileSrc = (path: string, protocol = 'asset') => `${protocol}://localhost/${encodeURIComponent(path)}`;
    }
    return this;
  }

  callsOf(cmd: string) {
    return this.calls.filter((c) => c.cmd === cmd).map((c) => c.args);
  }

  set compileGate(gate: Promise<void> | null) {
    this.hold(gate, (on) => this.mock.holdCompile(on), 'compile');
  }

  set clipGate(gate: Promise<void> | null) {
    this.hold(gate, (on) => this.mock.holdClip(on), 'clip');
  }

  private holdTokens: Record<string, number> = {};

  private hold(gate: Promise<void> | null, hold: (on: boolean) => void, key: string): void {
    const token = (this.holdTokens[key] = (this.holdTokens[key] ?? 0) + 1);
    if (gate === null) {
      hold(false);
      return;
    }
    hold(true);
    void gate.then(() => {
      if (this.holdTokens[key] === token) hold(false);
    });
  }

  call<T>(cmd: string, args: Record<string, unknown> = {}): Promise<T> {
    return this.mock.handle(cmd, args) as Promise<T>;
  }

  handle(cmd: string, args: Record<string, unknown>): Promise<unknown> {
    return this.route(cmd, args);
  }

  openSeed(): Promise<ProjectSnapshot> {
    return this.call('project_open', { path: SEED_ROOT });
  }

  async addVersion(kind: 'snapshot' | 'checkpoint', extra: { title?: string | null; reason?: CheckpointReason } = {}): Promise<Version> {
    this.mock.advanceClock(60_000);
    if (kind === 'snapshot') return this.call('history_snapshot', { title: extra.title ?? null });
    const v = await this.call<Version | null>('history_checkpoint', { reason: extra.reason ?? 'manual' });
    if (!v) throw new Error('addVersion(checkpoint) with nothing pending: edit a body first');
    return v;
  }

  private get proj() {
    return this.mock.open ?? this.mock.projects.get(SEED_ROOT)!;
  }

  private isLiveManuscriptDoc(id: string): boolean {
    const p = this.proj;
    const n = p.nodes.get(id);
    if (!n || n.kind !== 'doc' || n.codex || n.research) return false;
    let cur = n;
    for (;;) {
      if (p.trash.includes(cur.id)) return false;
      if (!cur.parent) return cur.id === p.rootId;
      const next = p.nodes.get(cur.parent);
      if (!next || next.kind !== 'folder') return false;
      cur = next;
    }
  }

  get tree(): BinderTree {
    return this.mock.tree(this.mock.open!);
  }

  readonly bodies = {
    get: (id: string): string | undefined => {
      const n = this.proj.nodes.get(id);
      return n && n.kind === 'doc' ? n.body : undefined;
    },
    set: (id: string, body: string): void => {
      this.proj.nodes.get(id)!.body = body;
    },
    has: (id: string): boolean => this.bodies.get(id) !== undefined,
  };

  editOnDisk(id: string, body: string): void {
    this.proj.nodes.get(id)!.body = body;
  }

  editMetaOnDisk(
    id: string,
    patch: {
      title?: string;
      status?: string | null;
      label?: string | null;
      synopsis?: string | null;
      keywords?: string[];
      target?: number | null;
      type?: string | null;
      meta?: Record<string, JsonValue | null>;
      author_note_before?: string | null;
      author_note_after?: string | null;
    },
  ): void {
    const n = this.proj.nodes.get(id)!;
    if (patch.title !== undefined) n.title = patch.title;
    if (patch.status !== undefined) n.status = patch.status;
    if (patch.label !== undefined) n.label = patch.label;
    if (patch.synopsis !== undefined) n.synopsis = patch.synopsis;
    if (patch.keywords !== undefined) n.keywords = [...patch.keywords];
    if (patch.target !== undefined) n.target = patch.target;
    if (patch.type !== undefined) n.type = patch.type;
    for (const [k, v] of Object.entries(patch.meta ?? {})) {
      if (v === null) delete n.meta[k];
      else n.meta[k] = v;
    }
    const setExtra = (key: string, val: string | null | undefined) => {
      if (val === undefined) return;
      const next = (n.extra ?? []).filter(([k]) => k !== key);
      if (val !== null && val.trim()) next.push([key, val.trim()]);
      n.extra = next.length ? next : undefined;
    };
    setExtra('author_note_before', patch.author_note_before);
    setExtra('author_note_after', patch.author_note_after);
  }

  addEntry(id: string, kind: CodexKind, title: string, aliases: Alias[] = [], extra: Partial<CodexEntry> = {}, body = ''): CodexEntry {
    const p = this.proj;
    p.nodes.set(id, {
      id,
      kind: 'doc',
      title,
      name: `${title}.md`,
      parent: null,
      children: [],
      label: null,
      status: null,
      synopsis: null,
      keywords: [],
      target: null,
      meta: structuredClone(extra.meta ?? {}),
      trashed_from: null,
      body,
      type: null,
      default_type: null,
      codex: {
        kind: kind === 'custom' && extra.custom_kind ? `custom:${extra.custom_kind}` : kind,
        aliases: structuredClone(aliases),
        summary: extra.summary ?? null,
        tint: extra.tint ?? null,
        link: extra.link ?? true,
        family: extra.family !== undefined ? structuredClone(extra.family) : null,
        name: extra.name ?? null,
        portrait: null,
        portrait_focus: null,
        extra: [],
      },
    });
    return this.mock.codexList(p).find((e) => e.id === id)!;
  }

  addAsset(path: string, width = 10, height = 10, bytes = 100): AssetInfo {
    const ext = path.split('.').pop()!.toLowerCase();
    (this.proj.assets ??= {})[path] = { b64: '', mime: MIME[ext] ?? 'application/octet-stream', width, height, bytes, ext };
    return { path, bytes, width, height, format: ext, refs: 0 };
  }

  hostFile(path: string, bytes: Uint8Array): void {
    this.mock.hostFile(path, { b64: Buffer.from(bytes).toString('base64'), large: bytes.length > 20 * 1024 * 1024 });
  }

  hostResearchFile(path: string, bytes: Uint8Array): void {
    this.mock.hostResearchFile(path, { b64: Buffer.from(bytes).toString('base64') });
  }

  addResearch(path: string, extra: { id?: string; title?: string; source?: string; fetched?: string; bytes?: number } = {}, body = ''): ResearchItem {
    const p = this.proj;
    if (path.endsWith('.md')) {
      const name = path.slice('research/'.length);
      const nodeExtra: [string, JsonValue][] = [];
      if (extra.source !== undefined) nodeExtra.push(['source', extra.source]);
      if (extra.fetched !== undefined) nodeExtra.push(['fetched', extra.fetched]);
      p.nodes.set(extra.id ?? `note${p.nodes.size}`, {
        id: extra.id ?? `note${p.nodes.size}`,
        kind: 'doc',
        title: extra.title ?? name.replace(/\.md$/, ''),
        name,
        parent: null,
        children: [],
        label: null,
        status: null,
        synopsis: null,
        keywords: [],
        target: null,
        meta: {},
        trashed_from: null,
        body,
        type: null,
        default_type: null,
        rust: true,
        research: true,
        ...(nodeExtra.length ? { extra: nodeExtra } : {}),
      });
    } else {
      (p.researchFiles ??= {})[path] = { b64: '', bytes: extra.bytes ?? 100, hash: hash12(new Uint8Array()) };
    }
    return this.mock.researchListing(p).items.find((i) => i.path === path)!;
  }

  listing(): ResearchListing {
    return this.mock.researchListing(this.proj);
  }

  get rounds(): MockRound[] {
    return (this.proj.revisions ??= []);
  }

  set rounds(rs: MockRound[]) {
    this.proj.revisions = rs;
  }

  revisionStatus(): RevisionStatus {
    return this.mock.revisionStatus();
  }

  get historyEnabled(): boolean {
    return this.mock.open!.history?.enabled ?? false;
  }

  set historyEnabled(on: boolean) {
    this.mock.open!.history!.enabled = on;
  }

  set statusError(message: string | null) {
    this.mock.open!.history!.error = message;
  }

  set statusTrouble(trouble: import('../ipc').HistoryTrouble | null) {
    this.mock.open!.history!.trouble = trouble;
  }

  addFolder(parentId: string, id: string, title: string): void {
    const p = this.proj;
    p.nodes.set(id, {
      id,
      kind: 'folder',
      title,
      name: title,
      parent: parentId,
      children: [],
      label: null,
      status: null,
      synopsis: null,
      keywords: [],
      target: null,
      meta: {},
      trashed_from: null,
      body: '',
      type: null,
      default_type: null,
    });
    p.nodes.get(parentId)!.children.push(id);
  }

  set fields(list: FieldDef[]) {
    const p = this.proj;
    p.fieldsFile = list.map((f) => ({ key: f.key, name: f.name, type: f.type, options: [...f.options], extra: {} }));
    p.info.fields = deriveFields(p.fieldsFile);
  }

  async seedPlot(seed: { plotlines?: PlotlineDef[]; plot?: PlotConfig }): Promise<ProjectInfo> {
    let info = this.mock.snapshot(this.mock.open!).project;
    if (seed.plotlines !== undefined) info = await this.call('plotlines_set', { plotlines: seed.plotlines });
    if (seed.plot !== undefined) info = await this.call('plot_set', { plot: seed.plot });
    return info;
  }

  snapshot(): ProjectSnapshot {
    return this.mock.snapshot(this.mock.open!);
  }

  get recovered(): Map<string, string> {
    return this.mock.open!.recovery;
  }

  set collections(list: Collection[]) {
    this.proj.collections = list.map((c) => ({ ...structuredClone(c), query: c.kind === 'smart' ? normalizeQuery(c.query) : null, extra: {} }));
  }

  get imported(): { kind: ImportKind; source: string; dest: string; lang: string }[] {
    return this.mock.imported().map(({ kind, source, dest, lang }) => ({ kind, source, dest, lang }));
  }

  get compiled(): { preset: CompilePreset; path: string }[] {
    return this.mock.compiled.map(({ preset, path }) => ({ preset: structuredClone(preset), path }));
  }

  get revealed(): string[] {
    return [...this.mock.revealed];
  }

  config(): Promise<CompileConfig> {
    return this.call('compile_config');
  }

  async editCompile(edit: (c: CompileConfig) => void): Promise<CompileConfig> {
    const c = await this.config();
    edit(c);
    return this.call('compile_config_set', { config: c });
  }

  get systemFonts(): SystemFont[] {
    return this.mock.systemFonts;
  }

  set systemFonts(fonts: SystemFont[]) {
    this.mock.systemFonts = fonts;
  }

  set session(c: Counts) {
    const minute = this.mock.now - (this.mock.now % 60_000);
    this.mock.session!.sinceOpen = { ...c };
    this.mock.session!.pending = [{ minute, doc: 's1', chars: c.chars, words: c.words }];
  }

  private gateFor(cmd: string): Promise<void> | null {
    switch (cmd) {
      case 'doc_write':
        return this.writeGate;
      case 'doc_read':
        return this.readGate;
      case 'doc_set_meta':
        return this.metaGate;
      case 'targets_set':
        return this.targetsGate;
      case 'collection_eval':
        return this.evalGate;
      case 'history_checkpoint':
      case 'history_snapshot':
      case 'history_restore':
      case 'replace_apply':
        return this.historyGate;
      case 'asset_add':
      case 'asset_import':
        return this.assetGate;
      case 'revision_marks':
        return this.marksGate;
      default:
        return this.holds.get(cmd) ?? null;
    }
  }

  private shiftFailure(cmd: string): unknown {
    switch (cmd) {
      case 'doc_write': {
        const forced = this.writeQueue.shift();
        if (forced === 'busy') return 'busy';
        if (forced) throw forced.error;
        return undefined;
      }
      case 'recovery_save': {
        const forced = this.recoveryQueue.shift();
        if (forced) throw forced.error;
        return undefined;
      }
      case 'session_status': {
        const forced = this.sessionQueue.shift();
        if (forced) throw forced.error;
        return undefined;
      }
      case 'doc_set_meta':
        if (this.metaQueue.length) throw this.metaQueue.shift();
        return undefined;
      case 'collection_eval':
        if (this.evalQueue.length) throw this.evalQueue.shift();
        return undefined;
      case 'compile':
        if (this.compileQueue.length) throw this.compileQueue.shift();
        return undefined;
      case 'book_set':
        if (this.bookQueue.length) throw this.bookQueue.shift();
        return undefined;
      default:
        for (const fails of [this.m3Fail, this.m4Fail, this.m5bFail, this.m6bFail]) {
          if (fails.has(cmd)) {
            const e = fails.get(cmd);
            fails.delete(cmd);
            throw e;
          }
        }
        return undefined;
    }
  }

  private async route(cmd: string, args: Args): Promise<unknown> {
    this.calls.push({ cmd, args });
    const gate = this.gateFor(cmd);
    if (gate) await gate;
    if (this.shiftFailure(cmd) === 'busy') return { kind: 'busy' };
    if (cmd === 'family_suggest' && this.suggest) return structuredClone(this.suggest(args.request as FamilyRequest));
    if (cmd === 'revision_marks' && this.marksFor) {
      const id = args.id as string;
      const rounds = this.isLiveManuscriptDoc(id) ? ((this.proj.revisions ?? []).slice(-4).map((r) => r.n)) : [];
      return { id, rounds, marks: rounds.length ? structuredClone(this.marksFor(id, args.body as string)) : [] };
    }
    if ((cmd === 'history_compare' || cmd === 'revision_compare') && this.diff) return structuredClone(this.diff);
    if (cmd === 'import_project' && this.importGate) {
      const total = outlineNodes((importContractJson as unknown as ImportContract)[args.kind as ImportKind]);
      this.mock.holdImport(true, total);
      const gate = this.importGate;
      void gate.then(() => this.mock.holdImport(false));
    }
    if (cmd === 'import_project' && this.importReport) {
      const result = (await this.mock.handle(cmd, args)) as { report: ImportReport };
      result.report = { ...structuredClone(this.importReport), kind: args.kind as ImportKind, source: args.source as string };
      return result;
    }
    if (cmd === 'stats_series' && this.series) return structuredClone(this.series);
    if (cmd.startsWith('plugin:')) return this.plugin(cmd, args);
    if (MockBackend.isCommand(cmd)) return this.mock.handle(cmd, args);
    return Promise.reject(`command ${cmd} not found`);
  }

  private plugin(cmd: string, a: Args): unknown {
    switch (cmd) {
      case 'plugin:dialog|save': {
        const options = a.options as { defaultPath?: string };
        return this.dialogAnswers.length ? this.dialogAnswers.shift()! : (options.defaultPath ?? null);
      }
      case 'plugin:dialog|open':
        return this.openAnswers.length ? this.openAnswers.shift()! : null;
      case 'plugin:store|load':
        return this.appStore ? 1 : null;
      case 'plugin:store|get':
        if (!this.appStore) return null;
        return [this.appStore[a.key as string] ?? null, (a.key as string) in this.appStore];
      case 'plugin:store|set':
        if (this.appStore) this.appStore[a.key as string] = a.value;
        return null;
      default:
        return null;
    }
  }
}
