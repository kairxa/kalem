import { emit } from '@tauri-apps/api/event';
import { mockIPC, mockWindows } from '@tauri-apps/api/mocks';

import contract from '../../src-tauri/tests/fixtures/contract/collections.json';
import importContract from '../../src-tauri/tests/fixtures/contract/import.json';
import themesContract from '../../src-tauri/tests/fixtures/contract/themes.json';
import {
  call,
  ipc,
  onAssetsChanged,
  onCodexChanged,
  onCollectionsChanged,
  onCompileProgress,
  onExternalChange,
  onImportProgress,
  onMentionsUpdated,
  onProjectReloaded,
} from '../lib/ipc/index';
import { codex } from '../lib/stores/codex.svelte';
import { deskRoom } from '../lib/stores/media.svelte';
import { project } from '../lib/stores/project.svelte';
import { TIMER_DEFAULTS, TIMER_NAMES, timerHolds, type TimerName } from '../lib/timers';
import type { Collection } from '../lib/ipc/types/Collection';
import type { ReportDraft } from '../lib/ipc/types/ReportDraft';
import type { ReportResult } from '../lib/ipc/types/ReportResult';
import type { ConflictInfo } from '../lib/ipc/types/ConflictInfo';
import type { ConflictSource } from '../lib/ipc/types/ConflictSource';
import type { HistoryLocation } from '../lib/ipc/types/HistoryLocation';
import type { SystemFont } from '../lib/ipc/types/SystemFont';
import type { ErrorKind } from '../lib/ipc/types/ErrorKind';
import type { JsonValue } from '../lib/ipc/types/serde_json/JsonValue';
import {
  MockBackend,
  SAMPLE_ROOT,
  type CompileHold,
  type ExternalMetaPatch,
  type ImportCall,
  type ImportHold,
  type MockConfig,
  type MockDump,
  type MockReopen,
  type SeedName,
} from './mock-backend';
import { MOCK_RESOURCES } from './mock-resources';
import { SAMPLE_LANGS, type SampleLang } from './mock-sample-lang';
import { createSyncMock, type MockNotice, takesNoticeId, type SyncPushOverrides } from './mock-sync';
import { MockPublish, type PublishMockControls } from './mock-publish';
import { createAiMock } from '$kalem-ai-mock';
import type { CodexEntry } from '../lib/ipc/types/CodexEntry';
import type { CompilePreset } from '../lib/ipc/types/CompilePreset';
import type { CompileWarning } from '../lib/ipc/types/CompileWarning';
import type { CompileResult } from '../lib/ipc/types/CompileResult';
import type { AssetInfo } from '../lib/ipc/types/AssetInfo';
import type { ImportContract } from './mock-import';
import type { MockThemeFileInit, VibrancyMode } from './mock-themes';
import type { MockRound } from './mock-revision';
import type { MockWebPage } from './mock-webclip';
import type { ResearchListing } from '../lib/ipc/types/ResearchListing';
import type { PackFailure } from '../lib/ipc/types/PackFailure';
import type { PackId } from '../lib/ipc/types/PackId';
import type { PackState } from '../lib/ipc/types/PackState';
import type { PacksStatus } from '../lib/ipc/types/PacksStatus';

interface MockWindowState {
  fullscreen: boolean;
  maximized: boolean;
  minimized: boolean;
}

interface MockUpdateControls {
  offer(o: { version: string; notes?: string; url?: string; signedFile?: string; total?: number; failDownload?: string }): void;
  none(): void;
  fail(failure: string): void;
  hold(): void;
  release(): void;
  progress(downloaded: number, total: number | null): void;
  status(): unknown;
  requests(): { kind: string; manual: boolean }[];
  installs(): number;
  installFail(when: 'before' | 'after' | null): void;
  restart(r: { from: string; to: string; reopen: string | null }): void;
}

interface MockReportControls {
  answer(r: ReportResult): void;
  hold(): void;
  release(): void;
  crashLog(text: string | null): void;
  sent(): ReportDraft[];
}

interface MockApp {
  ipc: typeof ipc;
  call: typeof call;
  onExternalChange: typeof onExternalChange;
  onProjectReloaded: typeof onProjectReloaded;
  onCollectionsChanged: typeof onCollectionsChanged;
  onCodexChanged: typeof onCodexChanged;
  onMentionsUpdated: typeof onMentionsUpdated;
  onCompileProgress: typeof onCompileProgress;
  onAssetsChanged: typeof onAssetsChanged;
  onImportProgress: typeof onImportProgress;
  project: typeof project;
  codex: typeof codex;
  deskRoom: typeof deskRoom;
}

interface KalemMock {
  backend: MockBackend;
  app: MockApp;
  report: MockReportControls;
  update: MockUpdateControls;
  packs: {
    status(): PacksStatus;
    setState(id: PackId, state: PackState): PacksStatus;
    failDownload(id: PackId, failure: PackFailure | null): void;
    setProgress(id: PackId, downloaded: number, total: number | null): PacksStatus;
  };
  timers: {
    hold(name: TimerName): void;
    release(name: TimerName): void;
    flush(name: TimerName): number;
    pending(name: TimerName): number;
    held(): TimerName[];
  };
  publish: PublishMockControls;
  sync: {
    push(name: string, overrides?: SyncPushOverrides): void;
    changeCoverBeforeAnswer: ReturnType<typeof createSyncMock>['changeCoverBeforeAnswer'];
    retainAskOnNextOpen: ReturnType<typeof createSyncMock>['retainAskOnNextOpen'];
    holdWorker: ReturnType<typeof createSyncMock>['holdWorker'];
    stopWorker: ReturnType<typeof createSyncMock>['stopWorker'];
    respawn: ReturnType<typeof createSyncMock>['respawn'];
    releaseWorker: ReturnType<typeof createSyncMock>['releaseWorker'];
    disableFailure: ReturnType<typeof createSyncMock>['disableFailure'];
    joinFailure: ReturnType<typeof createSyncMock>['joinFailure'];
    addBook: ReturnType<typeof createSyncMock>['addBook'];
    dropBook: ReturnType<typeof createSyncMock>['dropBook'];
    enableOutcome: ReturnType<typeof createSyncMock>['enableOutcome'];
    fetchOutcome: ReturnType<typeof createSyncMock>['fetchOutcome'];
    notice(kind: string, name: string | null): void;
    publishNotice(notice: MockNotice): void;
    advanceNoticeClock(ms: number): void;
    answer(cmd: string, variant: string): void;
    opened(): string[];
    holdSync(cmd: string): void;
    holdNextSizes: ReturnType<typeof createSyncMock>['holdNextSizes'];
    releaseSync(): void;
    dropDevice(id: string): void;
    passChallenge(): void;
    expireChallenge(): void;
    expireLimit(): void;
    failKeys(times: number): void;
    expireHold(): void;
    kit(): string | null;
    savedKits(): { path: string }[];
    namedCalls(cmd: string): Record<string, unknown>[];
    setMostSynced: ReturnType<typeof createSyncMock>['setMostSynced'];
    setOnlineHistory: ReturnType<typeof createSyncMock>['setOnlineHistory'];
    failNext(cmd: string, kind: string, message?: string): void;
  };
  reset(config?: MockConfig): void;
  reopen: { get(): MockReopen; set(r: MockReopen): void };
  busy(n: number): void;
  conflictNext(): void;
  busyRead(n: number): void;
  failNext(cmd: string, kind: ErrorKind, message?: string): void;
  latency(ms: number): void;
  dialog(path: string | string[] | null): void;
  confirm(yes: boolean): void;
  externalEdit(id: string, body: string): void;
  externalMetaEdit(id: string, patch: ExternalMetaPatch): void;
  externalCollectionsEdit(next: (Collection & { extra?: Record<string, JsonValue> })[] | string | null): void;
  externalRemove(id: string): void;
  externalAdd(parentId: string, title: string, body?: string): string;
  disk(): Record<string, string>;
  findId(title: string): string | undefined;
  emit(event: string, payload: unknown): Promise<void>;
  advanceClock(ms: number): void;
  window(): MockWindowState;
  setWindow(patch: Partial<MockWindowState>): void;
  windowCalls(): { cmd: string; args: Record<string, unknown> }[];
  store(path: string): Record<string, unknown>;
  dropConflict(relPath: string, text: string): ConflictInfo | null;
  conflictCopy(id: string, source: Exclude<ConflictSource, 'kalem'>, body?: string): { path: string; text: string };
  failNextWrite(at?: number, kind?: ErrorKind): void;
  history(): { id: string; parent: string | null; kind: string; reason: string | null; title: string | null; at: string; tag: string | null; origin?: string | null }[];
  historyLocation(loc: HistoryLocation | 'broken'): void;
  oneDrive(on: boolean | null): void;
  systemFonts(list: SystemFont[]): void;
  externalCodexEdit(relPath: string, text: string | null): void;
  codex(): CodexEntry[];
  compiled(): { preset: CompilePreset; path: string; result: CompileResult }[];
  revealed(): string[];
  holdCompile(at?: CompileHold): void;
  releaseCompile(): void;
  compileWarnings(list: CompileWarning[]): void;
  assets(): AssetInfo[];
  externalAsset(path: string, image: { b64: string } | null): void;
  corruptAsset(path: string): void;
  assetSrcCalls(): string[];
  holdAsset(): void;
  releaseAsset(): void;
  hostFile(path: string, image: { b64: string; large?: boolean }): void;
  externalTrash(id: string): void;
  unheldFiles(id: string, names: string[]): void;
  imported(): ImportCall[];
  holdImport(at?: ImportHold): void;
  releaseImport(): void;
  holdOpen(): void;
  openProgress(done: number, total: number): void;
  releaseOpen(fail?: boolean): void;
  themeFiles(list: MockThemeFileInit[]): void;
  themeDir(): { file: string; text?: string; bytes?: number; error?: string; link?: boolean }[];
  themesRemoved(): string[];
  hostThemeFile(absPath: string, text: string, opts?: { bytes?: number; notUtf8?: boolean; dir?: boolean }): void;
  vibrancy(mode: VibrancyMode): void;
  revisions(): MockRound[];
  externalRound(n: number, baselines: Record<string, string> | null, started?: string): void;
  revisionMarksCalls(): { id: string; body: string; at: number }[];
  holdRevisionMarks(): void;
  releaseRevisionMarks(): void;
  releaseOneRevisionMarks(): boolean;
  research(): ResearchListing;
  externalResearch(path: string, file: { b64?: string; text?: string; bytes?: number } | null): void;
  hostResearchFile(absPath: string, file: { b64?: string; text?: string; bytes?: number; dir?: boolean }): void;
  webPage(url: string, page: MockWebPage): void;
  webClips(): { url: string; images: boolean; job: number; cancelled: boolean }[];
  holdClip(): void;
  releaseClip(): void;
  externalProjectFile(text: string): void;
  plotWrites(): { cmd: 'plotlines_set' | 'plot_set'; args: unknown; kalemYaml: string }[];
  familyLog(): { cmd: 'family_suggest' | 'family_create'; request: unknown; result: unknown }[];
  familyWrites(): string[];
  ai?: Record<string, unknown>;
}

declare global {
  interface Window {
    __kalemMock?: KalemMock;
    __kalemMockConfig?: MockConfig;
  }
}

function configFromUrl(): MockConfig {
  const q = new URLSearchParams(location.search);
  const seed = q.get('seed') as SeedName | null;
  const latency = Number(q.get('latency') ?? 0);
  const history = q.get('history') as MockConfig['historyLocation'] | null;
  const update = q.get('update') === 'on' || q.get('version') ? { ...(q.get('update') === 'on' ? { on: true } : {}), ...(q.get('version') ? { version: q.get('version') as string } : {}) } : null;
  const sampleLang = q.get('sampleLang') as SampleLang | null;
  return { ...(seed ? { seed } : {}), ...(latency ? { latencyMs: latency } : {}), ...(history ? { historyLocation: history } : {}), ...(update ? { update } : {}), ...(sampleLang && (SAMPLE_LANGS as readonly string[]).includes(sampleLang) ? { sampleLang } : {}) };
}

const sendEvent = (event: string, payload: unknown) => {
  setTimeout(() => void emit(event, payload), 0);
};

const config: MockConfig = { ...configFromUrl(), ...window.__kalemMockConfig };
for (const name of TIMER_NAMES) {
  const hold = config.timers?.hold?.includes(name) || (TIMER_DEFAULTS[name] === 'hold' && !config.timers?.run?.includes(name));
  if (hold) timerHolds.hold(name);
}
config.update = { flavour: typeof createAiMock === 'function' ? 'ai' : 'plain', ...config.update };
const backend = new MockBackend(sendEvent, config, { contract, resources: MOCK_RESOURCES, imports: importContract as unknown as ImportContract, themes: (themesContract as { refusals: { messages: Record<string, string> } }).refusals.messages });
const aiMock = createAiMock?.(backend, sendEvent) ?? null;
const FIRST_SYNC_KEY = 'kalem-mock-sync-first-question';
const ROOT_WARNINGS_KEY = 'kalem-mock-sync-root-warnings';
const NOTICE_DISMISSALS_KEY = 'kalem-mock-sync-notice-dismissals';
const makeSyncMock = (cfg: MockConfig) =>
  createSyncMock(cfg, { sync: cfg.sync, noticeDismissals: readJson<Record<string, string[]>>(NOTICE_DISMISSALS_KEY) ?? {}, rootWarnings: readJson<string[]>(ROOT_WARNINGS_KEY) ?? [],
    firstSync: readJson<ReturnType<ReturnType<typeof createSyncMock>['storedFirstSync']>>(FIRST_SYNC_KEY) }, {
    openBook: () => backend.open ? { root: backend.open.root, title: backend.open.info.title, id: backend.open.info.id, open: backend.openContext } : null,
    setBinding: (root, projectId, binding) => backend.setBinding(root, projectId, binding),
    saveRootWarnings: (keys) => sessionStorage.setItem(ROOT_WARNINGS_KEY, JSON.stringify(keys)),
    stageDownload: (root, title, projectId) => backend.stageSyncDownload(root, title, projectId),
    saveDismissals: (ids) => sessionStorage.setItem(NOTICE_DISMISSALS_KEY, JSON.stringify(ids)),
    emit: (event, payload) => sendEvent(event, payload),
    findId: (title) => {
      const id = backend.findId(title);
      return id !== undefined && takesNoticeId(backend.open?.nodes.get(id)) ? id : undefined;
    },
    onlineHistory: {
      readDoc: (id) => {
        const open = backend.open;
        const node = open?.nodes.get(id);
        if (!open || !node || node.kind !== 'doc') return null;
        return {
          title: node.title,
          body: node.body ?? '',
          hash: `mock-hash-${id}-${(node.body ?? '').length}`,
          inTrash: open.trash.includes(id),
        };
      },
      replaceScene: (id, body) => {
        const open = backend.open;
        const node = open?.nodes.get(id);
        if (!open || !node || node.kind !== 'doc') return null;
        node.body = body;
        const nextHash = `mock-hash-${id}-${body.length}`;
        const words = body.trim() ? body.trim().split(/\s+/).length : 0;
        const counts = { words, chars: body.length };
        backend.onChange();
        return {
          checkpoint: null,
          version: null,
          changed: [{ id, hash: nextHash, counts }],
          tree: backend.tree(open),
        };
      },
      createScene: (title, body) => {
        const open = backend.open;
        if (!open) return null;
        const id = backend.externalAdd(open.rootId, title, body);
        const node = open.nodes.get(id);
        const words = body.trim() ? body.trim().split(/\s+/).length : 0;
        return {
          docId: id,
          restore: {
            checkpoint: null,
            version: null,
            changed: node && node.kind === 'doc'
              ? [{ id, hash: `mock-hash-${id}-${body.length}`, counts: { words, chars: body.length } }]
              : [],
            tree: backend.tree(open),
          },
        };
      },
      localHistoryOn: () => backend.open?.history !== null,
    },
  });
let syncMock = makeSyncMock(config);
backend.syncOpenBinding = (root, projectId) => syncMock.bindingAtOpen(root, projectId);
const makePublishMock = (cfg: MockConfig) =>
  new MockPublish(
    {
      openProjectId: () => backend.open?.info.id ?? null,
      openProjectTitle: () => backend.open?.info.title ?? null,
      openProjectDocs: () => backend.publishDocs(),
      emit: (event, payload) => sendEvent(event, payload),
    },
    cfg.publish,
    Boolean(cfg.capabilities?.publish),
  );
let publishMock = makePublishMock(config);
let confirmAnswer = true;

const STATE_KEY = 'kalem-mock-state';
const STORES_KEY = 'kalem-mock-stores';

function readJson<T>(key: string): T | null {
  try {
    const raw = sessionStorage.getItem(key);
    return raw ? (JSON.parse(raw) as T) : null;
  } catch {
    return null;
  }
}

let saveQueued = false;
function save(): void {
  saveQueued = false;
  try {
    sessionStorage.setItem(STATE_KEY, JSON.stringify(backend.dump()));
    const files: Record<string, [string, unknown][]> = {};
    for (const [path, rid] of storeByPath) files[path] = [...(stores.get(rid) ?? new Map())];
    sessionStorage.setItem(STORES_KEY, JSON.stringify(files));
  } catch {
  }
}
function persist(): void {
  if (saveQueued || config.seed === 'series' || config.seed === 'plot-series') return;
  saveQueued = true;
  const run = () => saveQueued && save();
  if (typeof requestIdleCallback === 'function') requestIdleCallback(run);
  else setTimeout(run, 0);
}

const saved = readJson<MockDump>(STATE_KEY);
if (saved) backend.restore(saved, config);
backend.onChange = persist;
addEventListener('pagehide', () => {
  if (saveQueued) save();
  const first = syncMock.storedFirstSync();
  if (first) sessionStorage.setItem(FIRST_SYNC_KEY, JSON.stringify(first));
  else sessionStorage.removeItem(FIRST_SYNC_KEY);
});

const stores = new Map<number, Map<string, unknown>>();
const storeByPath = new Map<string, number>();
let nextRid = 1;

function addStore(path: string, entries: [string, unknown][]): number {
  storeByPath.set(path, nextRid);
  stores.set(nextRid, new Map(entries));
  return nextRid++;
}

function initStores(): void {
  stores.clear();
  storeByPath.clear();
  const files = readJson<Record<string, [string, unknown][]>>(STORES_KEY);
  if (files) for (const [path, entries] of Object.entries(files)) addStore(path, entries);
  else if (config.settings) addStore('settings.json', Object.entries(config.settings));
}
initStores();

function storeCmd(name: string, a: Record<string, unknown>): unknown {
  if (name === 'load' || name === 'get_store') {
    const path = a.path as string;
    if (!storeByPath.has(path)) {
      if (name === 'get_store') return null;
      addStore(path, []);
    }
    return storeByPath.get(path);
  }
  const s = stores.get(a.rid as number) ?? new Map<string, unknown>();
  const key = a.key as string;
  switch (name) {
    case 'get':
      return [s.get(key) ?? null, s.has(key)];
    case 'set':
      s.set(key, a.value);
      persist();
      return null;
    case 'has':
      return s.has(key);
    case 'delete':
      persist();
      return s.delete(key);
    case 'keys':
      return [...s.keys()];
    case 'values':
      return [...s.values()];
    case 'entries':
      return [...s.entries()];
    case 'length':
      return s.size;
    case 'clear':
    case 'reset':
      s.clear();
      persist();
      return null;
    default:
      return null;
  }
}

type Buttons = string | { OkCancelCustom?: [string, string]; YesNoCancelCustom?: [string, string, string]; OkCustom?: string };

function messageAnswer(buttons: Buttons | undefined): string {
  if (buttons === 'YesNo' || buttons === 'YesNoCancel') return confirmAnswer ? 'Yes' : 'No';
  if (buttons === 'OkCancel') return confirmAnswer ? 'Ok' : 'Cancel';
  if (buttons && typeof buttons === 'object') {
    if (buttons.OkCancelCustom) return buttons.OkCancelCustom[confirmAnswer ? 0 : 1];
    if (buttons.YesNoCancelCustom) return buttons.YesNoCancelCustom[confirmAnswer ? 0 : 1];
    if (buttons.OkCustom) return buttons.OkCustom;
  }
  return 'Ok';
}

function pluginCmd(cmd: string, a: Record<string, unknown>): unknown {
  const [plugin, name] = cmd.slice('plugin:'.length).split('|');
  switch (plugin) {
    case 'dialog':
      if (name === 'open' || name === 'save') {
        const queued = backend.dialogResults.length > 0;
        const queuedResult = backend.dialogResults.shift();
        const result = queued ? queuedResult : name === 'save' ? (((a.options ?? a) as { defaultPath?: string }).defaultPath ?? null) : SAMPLE_ROOT;
        if (import.meta.env.DEV || import.meta.env.MODE === 'mock') {
          (window.__kalemIpcLog ??= []).push({ type: 'invoke', cmd, args: a, result, ms: 0 });
        }
        return result;
      }
      return messageAnswer(a.buttons as Buttons | undefined);
    case 'store':
      return storeCmd(name, a);
    case 'window-state':
      return name === 'filename' ? '.window-state.json' : null;
    case 'window': {
      const result = windowCmd(name, a);
      windowCalls.push({ cmd: name, args: a });
      if (import.meta.env.DEV || import.meta.env.MODE === 'mock') {
        (window.__kalemIpcLog ??= []).push({ type: 'invoke', cmd, args: a, result, ms: 0 });
      }
      return result;
    }
    case 'app':
      if (name === 'version') return '0.1.0';
      if (name === 'name') return 'Kalem';
      if (name === 'tauri_version') return '2.12.5';
      return null;
    case 'updater':
      throw `updater.${name} not allowed. Permissions associated with this command: updater:allow-${name}`;
    case 'resources':
    case 'webview':
      return null;
    default:
      console.warn(`[mock-ipc] unhandled plugin command ${cmd}; returning null`);
      return null;
  }
}

const win: MockWindowState = { fullscreen: false, maximized: false, minimized: false };
const windowCalls: { cmd: string; args: Record<string, unknown> }[] = [];

function resized(): void {
  sendEvent('tauri://resize', { width: innerWidth, height: innerHeight });
}

function setWin(patch: Partial<MockWindowState>): void {
  Object.assign(win, patch);
  resized();
}

function windowCmd(name: string, a: Record<string, unknown>): unknown {
  switch (name) {
    case 'set_fullscreen':
      setWin({ fullscreen: !!a.value });
      return null;
    case 'is_fullscreen':
      return win.fullscreen;
    case 'is_maximized':
      return win.maximized;
    case 'is_minimized':
      return win.minimized;
    case 'toggle_maximize':
    case 'internal_toggle_maximize':
      setWin({ maximized: !win.maximized });
      return null;
    case 'maximize':
    case 'unmaximize':
      setWin({ maximized: name === 'maximize' });
      return null;
    case 'minimize':
    case 'unminimize':
      win.minimized = name === 'minimize';
      return null;
    case 'theme':
      return matchMedia('(prefers-color-scheme: light)').matches ? 'light' : 'dark';
    case 'scale_factor':
      return 1;
    case 'inner_size':
    case 'outer_size':
      return { width: innerWidth, height: innerHeight };
    case 'inner_position':
    case 'outer_position':
      return { x: 0, y: 0 };
    default:
      if (name.startsWith('is_')) return name === 'is_visible' || name === 'is_focused' || name === 'is_resizable';
      return null;
  }
}

mockWindows('main');
mockIPC(
  (cmd, payload) => {
    const args = (payload ?? {}) as Record<string, unknown>;
    if (cmd.startsWith('plugin:')) return pluginCmd(cmd, args);
    if (cmd === 'project_close') {
      return backend.handle(cmd, args).then((result) => {
        if (config.capabilities?.sync) syncMock.projectClosed();
        return result;
      });
    }
    if (cmd === 'project_open') {
      return backend.handle(cmd, args).then((result) => {
        if (config.capabilities?.sync && backend.open) syncMock.projectOpened(backend.open.root);
        return result;
      });
    }
    if (MockBackend.isCommand(cmd)) return backend.handle(cmd, args);
    if (aiMock?.isCommand(cmd)) return aiMock.handle(cmd, args);
    if (syncMock.isCommand(cmd)) return syncMock.handle(cmd, args);
    if (publishMock.isCommand(cmd)) return publishMock.handle(cmd, args);
    return Promise.reject(`command ${cmd} not found`);
  },
  { shouldMockEvents: true },
);

const assetSrcCalls: string[] = [];
const corrupted = new Set<string>();
const BROKEN_IMAGE = 'data:image/png;base64,AAAA';
(window as unknown as { __TAURI_INTERNALS__: { convertFileSrc: (p: string, protocol?: string) => string } }).__TAURI_INTERNALS__.convertFileSrc = (path) => {
  assetSrcCalls.push(path);
  const a = corrupted.has(path) ? null : (backend.assetData(path) ?? backend.researchData(path));
  return a ? `data:${a.mime};base64,${a.b64}` : BROKEN_IMAGE;
};

window.__kalemMock = {
  backend,
  app: {
    ipc,
    call,
    onExternalChange,
    onProjectReloaded,
    onCollectionsChanged,
    onCodexChanged,
    onMentionsUpdated,
    onCompileProgress,
    onAssetsChanged,
    onImportProgress,
    project,
    codex,
    deskRoom,
  },
  update: {
    offer: (o) => backend.update.setOffer(o as never),
    none: () => backend.update.setNone(),
    fail: (f) => backend.update.setFail(f as never),
    hold: () => backend.update.hold(),
    release: () => backend.update.release(),
    progress: (d, t) => backend.update.setProgress(d, t),
    status: () => backend.update.status(),
    requests: () => structuredClone(backend.update.log),
    installs: () => backend.update.installCount,
    installFail: (w) => void (backend.update.installFailure = w),
    restart: (r) => {
      backend.update.file.restart = r;
      backend.onChange();
    },
  },
  packs: {
    status: () => backend.packs.status(),
    setState: (id, state) => {
      const out = backend.packs.setState(id, state);
      backend.onChange();
      return out;
    },
    failDownload: (id, failure) => {
      backend.packs.setFailDownload(id, failure);
      backend.onChange();
    },
    setProgress: (id, downloaded, total) => {
      const out = backend.packs.setProgress(id, downloaded, total);
      backend.onChange();
      return out;
    },
  },
  report: {
    answer: (r) => void (backend.report.next = r),
    hold: () => backend.report.hold(),
    release: () => backend.report.release(),
    crashLog: (text) => void (backend.report.crashLog = text),
    sent: () => structuredClone(backend.report.sent),
  },
  timers: timerHolds,
  publish: {
    setSignedIn: (on) => publishMock.controls().setSignedIn(on),
    setSyncSignedIn: (on) => publishMock.controls().setSyncSignedIn(on),
    setTakenSlugs: (slugs) => publishMock.controls().setTakenSlugs(slugs),
    setNextRunClash: (clashes) => publishMock.controls().setNextRunClash(clashes),
    setNextRunCleanRebase: (on) => publishMock.controls().setNextRunCleanRebase(on),
    holdNextRun: () => publishMock.controls().holdNextRun(),
    releaseHeldRun: () => publishMock.controls().releaseHeldRun(),
    setSiteState: (state) => publishMock.controls().setSiteState(state),
    setStudioNodeCount: (n, crosses) => publishMock.controls().setStudioNodeCount(n, crosses),
    markEdited: (docId) => publishMock.controls().markEdited(docId),
    studioOpened: () => publishMock.controls().studioOpened(),
    cleanRebaseCount: () => publishMock.controls().cleanRebaseCount(),
    openedLiveUrls: () => publishMock.controls().openedLiveUrls(),
    calls: () => publishMock.controls().calls(),
  },
  ...(aiMock ? { ai: aiMock.controls } : {}),
  sync: {
    push: (name, overrides) => syncMock.push(name, overrides),
    changeCoverBeforeAnswer: (cover) => syncMock.changeCoverBeforeAnswer(cover),
    retainAskOnNextOpen: () => syncMock.retainAskOnNextOpen(),
    holdWorker: (cmd) => syncMock.holdWorker(cmd),
    stopWorker: () => syncMock.stopWorker(),
    respawn: (publish) => syncMock.respawn(publish),
    releaseWorker: () => syncMock.releaseWorker(),
    disableFailure: (kind) => syncMock.disableFailure(kind),
    joinFailure: (kind) => syncMock.joinFailure(kind),
    addBook: (book) => syncMock.addBook(book),
    dropBook: (title) => syncMock.dropBook(title),
    enableOutcome: (outcome) => syncMock.enableOutcome(outcome),
    fetchOutcome: (outcome) => syncMock.fetchOutcome(outcome),
    notice: (kind, name) => syncMock.notice(kind, name),
    publishNotice: (notice) => syncMock.publishNotice(notice),
    advanceNoticeClock: (ms) => syncMock.advanceNoticeClock(ms),
    answer: (cmd, variant) => syncMock.answer(cmd, variant),
    opened: () => syncMock.opened(),
    holdSync: (cmd) => syncMock.holdSync(cmd),
    holdNextSizes: (reply) => syncMock.holdNextSizes(reply),
    releaseSync: () => syncMock.releaseSync(),
    dropDevice: (id) => syncMock.dropDevice(id),
    passChallenge: () => syncMock.passChallenge(),
    expireChallenge: () => syncMock.expireChallenge(),
    expireLimit: () => syncMock.expireLimit(),
    failKeys: (times) => syncMock.failKeys(times),
    expireHold: () => syncMock.expireHold(),
    kit: () => syncMock.kit(),
    savedKits: () => syncMock.savedKits(),
    namedCalls: (cmd) => syncMock.namedCalls(cmd),
    setMostSynced: (data) => syncMock.setMostSynced(data),
    setOnlineHistory: (cfg) => syncMock.setOnlineHistory(cfg),
    failNext: (cmd, kind, message) => syncMock.failNext(cmd, kind, message),
  },
  reset: (cfg) => {
    sessionStorage.removeItem(STATE_KEY);
    sessionStorage.removeItem(STORES_KEY);
    sessionStorage.removeItem(NOTICE_DISMISSALS_KEY);
    sessionStorage.removeItem(FIRST_SYNC_KEY);
    backend.reset(cfg ?? config);
    syncMock = makeSyncMock(cfg ?? config);
    publishMock = makePublishMock(cfg ?? config);
    initStores();
  },
  reopen: {
    get: () => ({ ...backend.reopen }),
    set: (r) => {
      backend.reopen = { ...r };
      persist();
    },
  },
  busy: (n) => void (backend.busyWrites = n),
  conflictNext: () => void (backend.conflictNext = true),
  busyRead: (n) => void (backend.busyReads = n),
  failNext: (cmd, kind, message = `injected ${kind}`) => void backend.failures.push({ cmd, error: { kind, message } }),
  latency: (ms) => void (backend.latencyMs = ms),
  dialog: (path) => void backend.dialogResults.push(path),
  confirm: (yes) => void (confirmAnswer = yes),
  externalEdit: (id, body) => backend.externalEdit(id, body),
  externalMetaEdit: (id, patch) => backend.externalMetaEdit(id, patch),
  externalCollectionsEdit: (next) => backend.externalCollectionsEdit(next),
  externalRemove: (id) => backend.externalRemove(id),
  externalAdd: (parentId, title, body) => backend.externalAdd(parentId, title, body),
  disk: () => backend.disk(),
  findId: (title) => backend.findId(title),
  emit: (event, payload) => emit(event, payload),
  advanceClock: (ms) => backend.advanceClock(ms),
  window: () => ({ ...win }),
  setWindow: (patch) => setWin(patch),
  windowCalls: () => windowCalls.map((c) => ({ ...c })),
  store: (path) => Object.fromEntries(stores.get(storeByPath.get(path) ?? -1) ?? []),
  dropConflict: (relPath, text) => backend.dropConflict(relPath, text),
  conflictCopy: (id, source, body) => backend.conflictCopy(id, source, body),
  failNextWrite: (at = 2, kind = 'io') => void (backend.writeFault = { at, kind }),
  history: () => backend.historyRaw(),
  historyLocation: (loc) => backend.setHistoryLocation(loc),
  oneDrive: (on) => backend.setOneDrive(on),
  systemFonts: (list) => void (backend.systemFonts = list.map((f) => ({ ...f }))),
  externalCodexEdit: (relPath, text) => backend.externalCodexEdit(relPath, text),
  codex: () => backend.codexList(),
  compiled: () => backend.compiled.map(({ preset, path, result }) => ({ preset, path, result })),
  revealed: () => [...backend.revealed],
  holdCompile: (at) => backend.holdCompile(true, at),
  releaseCompile: () => backend.holdCompile(false),
  compileWarnings: (list) => void (backend.extraCompileWarnings = list.map((w) => ({ ...w }))),
  assets: () => backend.assetList(),
  externalAsset: (path, image) => backend.externalAsset(path, image),
  corruptAsset: (path) => void corrupted.add(path),
  assetSrcCalls: () => [...assetSrcCalls],
  holdAsset: () => backend.holdAsset(true),
  releaseAsset: () => backend.holdAsset(false),
  hostFile: (path, image) => backend.hostFile(path, image),
  externalTrash: (id) => backend.externalTrash(id),
  unheldFiles: (id, names) => backend.unheldFiles(id, names),
  imported: () => backend.imported(),
  holdImport: (at) => backend.holdImport(true, at),
  releaseImport: () => backend.holdImport(false),
  holdOpen: () => backend.holdOpen(true),
  openProgress: (done, total) => backend.openProgress(done, total),
  releaseOpen: (fail) => backend.holdOpen(false, fail),
  themeFiles: (list) => {
    backend.themes.setFiles(list);
    backend.onChange();
  },
  themeDir: () => [...backend.themes.files].map(([file, e]) => ({ file, ...e })),
  themesRemoved: () => [...backend.themes.removed.keys()].sort(),
  hostThemeFile: (absPath, text, opts) => {
    backend.themes.hostFile(absPath, text, opts);
    backend.onChange();
  },
  vibrancy: (mode) => {
    backend.themes.vibrancy = mode;
    backend.onChange();
  },
  revisions: () => structuredClone(backend.open?.revisions ?? []),
  externalRound: (n, baselines, started) => backend.externalRound(n, baselines, started),
  revisionMarksCalls: () => backend.revisionMarksCalls(),
  holdRevisionMarks: () => backend.holdRevisionMarks(true),
  releaseRevisionMarks: () => backend.holdRevisionMarks(false),
  releaseOneRevisionMarks: () => backend.releaseOneRevisionMarks(),
  research: () => backend.researchListing(),
  externalResearch: (path, file) => backend.externalResearch(path, file),
  hostResearchFile: (absPath, file) => backend.hostResearchFile(absPath, file),
  webPage: (url, page) => backend.webPage(url, page),
  webClips: () => backend.webClips(),
  holdClip: () => backend.holdClip(true),
  releaseClip: () => backend.holdClip(false),
  externalProjectFile: (text) => backend.externalProjectFile(text),
  plotWrites: () => structuredClone(backend.plotLog),
  familyLog: () => structuredClone(backend.familyLog),
  familyWrites: () => [...backend.familyWrites],
};

function installDesktop(): void {
  if (document.getElementById('mock-desktop')) return;
  const style = document.createElement('style');
  style.textContent =
    '#mock-desktop{display:none;position:fixed;inset:0;z-index:-1;pointer-events:none;' +
    'background:radial-gradient(circle at 18% 22%,#e8a33d 0,transparent 38%),radial-gradient(circle at 82% 30%,#3d7be8 0,transparent 42%),radial-gradient(circle at 55% 85%,#d44a8c 0,transparent 40%),linear-gradient(135deg,#1f6f5c,#6b3fa0 55%,#c0562b)}' +
    "html[data-glass='on'] #mock-desktop{display:block}";
  const el = document.createElement('div');
  el.id = 'mock-desktop';
  el.setAttribute('aria-hidden', 'true');
  document.head.append(style);
  (document.body ?? document.documentElement).append(el);
}
if (document.body) installDesktop();
else document.addEventListener('DOMContentLoaded', installDesktop, { once: true });
