import { expect, type Page } from '@playwright/test';

import type { ExternalMetaPatch, MockConfig } from '../../src/dev/mock-backend';
import type { BinderNode, BinderTree, Collection, CompileConfig, ErrorKind, IpcLogEntry, SystemFont } from '../../src/lib/ipc/index';
import type { MockThemeFileInit, VibrancyMode } from '../../src/dev/mock-themes';
import type { SyncPushOverrides } from '../../src/dev/mock-sync';
import type { MockWebPage } from '../../src/dev/mock-webclip';
import { readIpcLog } from '../fixtures';
import type { TimerName } from '../../src/lib/timers';

export { readIpcLog };

async function invokesOf(page: Page, cmd: string, since = 0): Promise<IpcLogEntry[]> {
  if (page.isClosed()) return [];
  return page
    .evaluate(([c, s]) => (window.__kalemIpcLog ?? []).slice(s).filter((e) => e.type === 'invoke' && e.cmd === c), [cmd, since] as const)
    .catch(() => []);
}

export async function ipcCalls(page: Page, cmd: string): Promise<IpcLogEntry[]> {
  return invokesOf(page, cmd);
}

export async function ipcMark(page: Page): Promise<number> {
  if (page.isClosed()) return 0;
  return page.evaluate(() => (window.__kalemIpcLog ?? []).length).catch(() => 0);
}

export async function waitForIpc(
  page: Page,
  cmd: string,
  opts: { since?: number; timeout?: number; match?: (e: IpcLogEntry) => boolean; allowError?: boolean } = {},
): Promise<IpcLogEntry> {
  const { since = 0, timeout = 5_000, match = () => true, allowError = false } = opts;
  let found: IpcLogEntry | undefined;
  await expect
    .poll(
      async () => {
        const log = await invokesOf(page, cmd, since);
        found = log.find((e) => (allowError || e.error === undefined) && match(e));
        return !!found;
      },
      { timeout, message: `waiting for a successful IPC ${cmd}` },
    )
    .toBe(true);
  return found!;
}

const mockM5b = {
  assets: (page: Page) => page.evaluate(() => window.__kalemMock!.assets()),
  externalAsset: (page: Page, path: string, image: { b64: string } | null) =>
    page.evaluate(([p, i]) => window.__kalemMock!.externalAsset(p, i ? { b64: i } : null), [path, image?.b64 ?? null] as const),
  corruptAsset: (page: Page, path: string) => page.evaluate((p) => window.__kalemMock!.corruptAsset(p), path),
  assetSrcCalls: (page: Page) => page.evaluate(() => window.__kalemMock!.assetSrcCalls()),
  holdAsset: (page: Page) => page.evaluate(() => window.__kalemMock!.holdAsset()),
  releaseAsset: (page: Page) => page.evaluate(() => window.__kalemMock!.releaseAsset()),
  hostFile: (page: Page, path: string, image: { b64: string }, opts: { large?: boolean } = {}) =>
    page.evaluate(([p, b, l]) => window.__kalemMock!.hostFile(p, { b64: b, large: l }), [path, image.b64, !!opts.large] as const),
  externalTrash: (page: Page, id: string) => page.evaluate((i) => window.__kalemMock!.externalTrash(i), id),
  unheldFiles: (page: Page, id: string, names: string[]) => page.evaluate(([i, n]) => window.__kalemMock!.unheldFiles(i, n), [id, names] as const),
  imported: (page: Page) => page.evaluate(() => window.__kalemMock!.imported()),
  holdImport: (page: Page, at?: 'writing' | number) => page.evaluate((a) => window.__kalemMock!.holdImport(a), at),
  releaseImport: (page: Page) => page.evaluate(() => window.__kalemMock!.releaseImport()),
};

const mockM6b = {
  revisions: (page: Page) => page.evaluate(() => window.__kalemMock!.revisions()),
  externalRound: (page: Page, n: number, baselines: Record<string, string> | null, started?: string) =>
    page.evaluate(([a, b, c]) => window.__kalemMock!.externalRound(a, b, c ?? undefined), [n, baselines, started ?? null] as const),
  revisionMarksCalls: (page: Page) => page.evaluate(() => window.__kalemMock!.revisionMarksCalls()),
  holdRevisionMarks: (page: Page) => page.evaluate(() => window.__kalemMock!.holdRevisionMarks()),
  releaseRevisionMarks: (page: Page) => page.evaluate(() => window.__kalemMock!.releaseRevisionMarks()),
  releaseOneRevisionMarks: (page: Page) => page.evaluate(() => window.__kalemMock!.releaseOneRevisionMarks()),
  research: (page: Page) => page.evaluate(() => window.__kalemMock!.research()),
  externalResearch: (page: Page, path: string, file: { b64?: string; text?: string; bytes?: number } | null) =>
    page.evaluate(([p, f]) => window.__kalemMock!.externalResearch(p, f), [path, file] as const),
  hostResearchFile: (page: Page, absPath: string, file: { b64?: string; text?: string; bytes?: number; dir?: boolean }) =>
    page.evaluate(([p, f]) => window.__kalemMock!.hostResearchFile(p, f), [absPath, file] as const),
  webPage: (page: Page, url: string, p: MockWebPage) => page.evaluate(([u, w]) => window.__kalemMock!.webPage(u, w), [url, p] as const),
  webClips: (page: Page) => page.evaluate(() => window.__kalemMock!.webClips()),
  holdClip: (page: Page) => page.evaluate(() => window.__kalemMock!.holdClip()),
  releaseClip: (page: Page) => page.evaluate(() => window.__kalemMock!.releaseClip()),
};

const mockM7a = {
  externalProjectFile: (page: Page, text: string) => page.evaluate((t) => window.__kalemMock!.externalProjectFile(t), text),
  plotWrites: (page: Page) => page.evaluate(() => window.__kalemMock!.plotWrites()),
};

const mockM7b = {
  familyLog: (page: Page) => page.evaluate(() => window.__kalemMock!.familyLog()),
  familyWrites: (page: Page) => page.evaluate(() => window.__kalemMock!.familyWrites()),
};

export const timers = {
  hold: (page: Page, name: TimerName) => page.evaluate((n) => window.__kalemMock!.timers.hold(n), name),
  release: (page: Page, name: TimerName) => page.evaluate((n) => window.__kalemMock!.timers.release(n), name),
  flush: (page: Page, name: TimerName) => page.evaluate((n) => window.__kalemMock!.timers.flush(n), name),
  pending: (page: Page, name: TimerName) => page.evaluate((n) => window.__kalemMock!.timers.pending(n), name),
};

export const mock = {
  ...mockM5b,
  ...mockM6b,
  ...mockM7a,
  ...mockM7b,
  busy: (page: Page, n: number) => page.evaluate((n) => window.__kalemMock!.busy(n), n),
  conflictNext: (page: Page) => page.evaluate(() => window.__kalemMock!.conflictNext()),
  busyRead: (page: Page, n: number) => page.evaluate((n) => window.__kalemMock!.busyRead(n), n),
  externalMetaEdit: (page: Page, id: string, patch: ExternalMetaPatch) =>
    page.evaluate(([i, p]) => window.__kalemMock!.externalMetaEdit(i, JSON.parse(p)), [id, JSON.stringify(patch)] as const),
  externalCollectionsEdit: (page: Page, next: Collection[] | string | null) =>
    page.evaluate((n) => window.__kalemMock!.externalCollectionsEdit(JSON.parse(n)), JSON.stringify(next)),
  externalRemove: (page: Page, id: string) => page.evaluate((i) => window.__kalemMock!.externalRemove(i), id),
  latency: (page: Page, ms: number) => page.evaluate((m) => window.__kalemMock!.latency(m), ms),
  failNext: (page: Page, cmd: string, kind: ErrorKind, message?: string) =>
    page.evaluate(([c, k, m]) => window.__kalemMock!.failNext(c, k as ErrorKind, m), [cmd, kind, message] as const),
  emit: (page: Page, event: string, payload: unknown) => page.evaluate(([e, p]) => window.__kalemMock!.emit(e, p), [event, payload] as const),
  dialog: (page: Page, path: string | string[] | null) => page.evaluate((p) => window.__kalemMock!.dialog(p), path),
  externalEdit: (page: Page, id: string, body: string) =>
    page.evaluate(([i, b]) => window.__kalemMock!.externalEdit(i, b), [id, body] as const),
  disk: (page: Page) => page.evaluate(() => window.__kalemMock!.disk()),
  findId: (page: Page, title: string) => page.evaluate((t) => window.__kalemMock!.findId(t), title),
  reset: (page: Page, config?: MockConfig) => page.evaluate((c) => window.__kalemMock!.reset(c), config),
  externalProjectChange: (page: Page, patch: Record<string, unknown>) =>
    page.evaluate((p) => window.__kalemMock!.backend.externalProjectChange(p), patch),
  advanceClock: (page: Page, ms: number) => page.evaluate((m) => window.__kalemMock!.advanceClock(m), ms),
  window: (page: Page) => page.evaluate(() => window.__kalemMock!.window()),
  windowCalls: (page: Page) => page.evaluate(() => window.__kalemMock!.windowCalls()),
  setWindow: (page: Page, patch: { maximized?: boolean; fullscreen?: boolean }) =>
    page.evaluate((p) => window.__kalemMock!.setWindow(p), patch),
  store: (page: Page, path = 'settings.json') => page.evaluate((p) => window.__kalemMock!.store(p), path),
  tree: async (page: Page): Promise<BinderTree> =>
    JSON.parse(await page.evaluate(() => JSON.stringify(window.__kalemMock!.backend.tree(window.__kalemMock!.backend.open!)))),
  projectId: (page: Page) => page.evaluate(() => window.__kalemMock!.backend.open!.info.id),
  dropConflict: (page: Page, relPath: string, text: string) =>
    page.evaluate(([p, t]) => window.__kalemMock!.dropConflict(p, t), [relPath, text] as const),
  dropConflictOf: async (page: Page, title: string, source: 'syncthing' | 'dropbox' | 'onedrive', body?: string) =>
    page.evaluate(
      ([t, s, b]) => {
        const m = window.__kalemMock!;
        const c = m.conflictCopy(m.findId(t)!, s, b ?? undefined);
        return m.dropConflict(c.path, c.text);
      },
      [title, source, body ?? null] as const,
    ),
  failNextWrite: (page: Page, at = 2, kind: ErrorKind = 'io') =>
    page.evaluate(([a, k]) => window.__kalemMock!.failNextWrite(a, k as ErrorKind), [at, kind] as const),
  history: (page: Page) => page.evaluate(() => window.__kalemMock!.history()),
  oneDrive: (page: Page, on: boolean | null) => page.evaluate((o) => window.__kalemMock!.oneDrive(o), on),
  historyLocation: (page: Page, loc: 'project' | 'device' | 'broken') => page.evaluate((l) => window.__kalemMock!.historyLocation(l), loc),
  systemFonts: (page: Page, list: SystemFont[]) => page.evaluate((l) => window.__kalemMock!.systemFonts(l), list),
  externalAdd: (page: Page, folder: string, title: string, body: string) =>
    page.evaluate(
      ([f, t, b]) => {
        const m = window.__kalemMock!;
        return m.externalAdd(m.findId(f)!, t, b);
      },
      [folder, title, body] as const,
    ),
  externalCodexEdit: (page: Page, relPath: string, text: string | null) =>
    page.evaluate(([p, t]) => window.__kalemMock!.externalCodexEdit(p, t), [relPath, text] as const),
  codex: (page: Page) => page.evaluate(() => window.__kalemMock!.codex()),
  mentions: (page: Page, entryId: string) =>
    page.evaluate((id) => window.__kalemMock!.backend.handle('mentions', { entryId: id }), entryId) as Promise<
      { doc: string; title: string; path: string; count: number; first_start: number; first_end: number }[]
    >,
  patterns: (page: Page) =>
    page.evaluate(() => window.__kalemMock!.backend.handle('codex_patterns', {})) as Promise<{ entry_id: string; text: string; case: 'auto' | 'sensitive' | 'insensitive' }[]>,
  compiled: (page: Page) => page.evaluate(() => window.__kalemMock!.compiled()),
  revealed: (page: Page) => page.evaluate(() => window.__kalemMock!.revealed()),
  holdCompile: (page: Page, at?: 'read' | 'writing' | number) => page.evaluate((a) => window.__kalemMock!.holdCompile(a), at),
  releaseCompile: (page: Page) => page.evaluate(() => window.__kalemMock!.releaseCompile()),
  compileWarnings: (page: Page, list: { kind: 'comments_skipped' | 'images_skipped'; count: number }[]) =>
    page.evaluate((l) => window.__kalemMock!.compileWarnings(l), list),
  compileConfig: (page: Page) => page.evaluate(() => window.__kalemMock!.backend.handle('compile_config', {})) as Promise<CompileConfig>,
  compileConfigSet: (page: Page, config: CompileConfig) =>
    page.evaluate((c) => window.__kalemMock!.backend.handle('compile_config_set', { config: c }), config),
  themeFiles: (page: Page, list: MockThemeFileInit[]) => page.evaluate((l) => window.__kalemMock!.themeFiles(l), list),
  themeDir: (page: Page) => page.evaluate(() => window.__kalemMock!.themeDir()),
  themesRemoved: (page: Page) => page.evaluate(() => window.__kalemMock!.themesRemoved()),
  hostThemeFile: (page: Page, absPath: string, text: string, opts: { bytes?: number; notUtf8?: boolean; dir?: boolean } = {}) =>
    page.evaluate(([p, t, o]) => window.__kalemMock!.hostThemeFile(p, t, o), [absPath, text, opts] as const),
  vibrancy: (page: Page, mode: VibrancyMode) => page.evaluate((m) => window.__kalemMock!.vibrancy(m), mode),
  vibrancyCalls: async (page: Page): Promise<{ effect: string; dark: boolean; result: { applied: string; reason: string | null } }[]> =>
    (await ipcCalls(page, 'window_vibrancy_set')).map((e) => ({ ...(e.args as { effect: string; dark: boolean }), result: e.result as { applied: string; reason: string | null } })),
  body: (page: Page, title: string) =>
    page.evaluate((t) => {
      const m = window.__kalemMock!;
      const id = m.findId(t);
      return id ? (m.backend.open!.nodes.get(id)?.body ?? null) : null;
    }, title),
  syncPush: (page: Page, name: string, overrides?: SyncPushOverrides) =>
    page.evaluate(([n, o]) => window.__kalemMock!.sync.push(n, o), [name, overrides] as const),
  syncNotice: (page: Page, kind: string, name: string | null) =>
    page.evaluate(([k, n]) => window.__kalemMock!.sync.notice(k, n), [kind, name] as const),
  syncAnswer: (page: Page, cmd: string, variant: string) =>
    page.evaluate(([c, v]) => window.__kalemMock!.sync.answer(c, v), [cmd, variant] as const),
  syncMostSynced: (page: Page, data: { today: { book: string; file: string; count: number }[]; week: { book: string; file: string; count: number }[] } | null) =>
    page.evaluate((d) => window.__kalemMock!.sync.setMostSynced(d), data),
  syncOpened: (page: Page) => page.evaluate(() => window.__kalemMock!.sync.opened()) as Promise<string[]>,
  syncHold: (page: Page, cmd: string) => page.evaluate((c) => window.__kalemMock!.sync.holdSync(c), cmd),
  syncRelease: (page: Page) => page.evaluate(() => window.__kalemMock!.sync.releaseSync()),
  syncDropDevice: (page: Page, id: string) => page.evaluate((d) => window.__kalemMock!.sync.dropDevice(d), id),
  syncPassChallenge: (page: Page) => page.evaluate(() => window.__kalemMock!.sync.passChallenge()),
  syncExpireChallenge: (page: Page) => page.evaluate(() => window.__kalemMock!.sync.expireChallenge()),
  syncExpireLimit: (page: Page) => page.evaluate(() => window.__kalemMock!.sync.expireLimit()),
  syncFailKeys: (page: Page, times: number) => page.evaluate((t) => window.__kalemMock!.sync.failKeys(t), times),
  syncExpireHold: (page: Page) => page.evaluate(() => window.__kalemMock!.sync.expireHold()),
  syncKitText: (page: Page) => page.evaluate(() => window.__kalemMock!.sync.kit()) as Promise<string | null>,
  syncNamedCalls: (page: Page, cmd: string) => page.evaluate((name) => window.__kalemMock!.sync.namedCalls(name), cmd),
  syncSavedKits: (page: Page) => page.evaluate(() => window.__kalemMock!.sync.savedKits()) as Promise<{ path: string }[]>,
  syncFail: (page: Page, cmd: string, kind: string, message?: string) =>
    page.evaluate(([c, k, m]) => window.__kalemMock!.sync.failNext(c, k, m), [cmd, kind, message] as const),
};

export function nodeIn(tree: BinderTree, title: string): BinderNode {
  const walk = (n: BinderNode): BinderNode | undefined => (n.title === title ? n : n.children.map(walk).find(Boolean));
  const found = walk(tree.manuscript) ?? tree.trash.map(walk).find(Boolean);
  if (!found) throw new Error(`no node titled ${title}`);
  return found;
}

export async function appCalls(page: Page, since = 0): Promise<IpcLogEntry[]> {
  if (page.isClosed()) return [];
  return page.evaluate((s) => (window.__kalemIpcLog ?? []).slice(s).filter((e) => e.type === 'invoke' && !e.cmd.startsWith('plugin:')), since).catch(() => []);
}

export function diffLines(a: string, b: string): { removed: string[]; added: string[] } {
  const x = a.split('\n');
  const y = b.split('\n');
  const lcs = Array.from({ length: x.length + 1 }, () => new Array<number>(y.length + 1).fill(0));
  for (let i = x.length - 1; i >= 0; i--) {
    for (let j = y.length - 1; j >= 0; j--) lcs[i][j] = x[i] === y[j] ? lcs[i + 1][j + 1] + 1 : Math.max(lcs[i + 1][j], lcs[i][j + 1]);
  }
  const removed: string[] = [];
  const added: string[] = [];
  let i = 0;
  let j = 0;
  while (i < x.length || j < y.length) {
    if (i < x.length && j < y.length && x[i] === y[j]) (i++, j++);
    else if (j < y.length && (i === x.length || lcs[i][j + 1] >= lcs[i + 1][j])) added.push(y[j++]);
    else removed.push(x[i++]);
  }
  return { removed, added };
}

export async function callsSince(page: Page, cmd: string, since = 0): Promise<IpcLogEntry[]> {
  return (await invokesOf(page, cmd, since)).filter((e) => e.error === undefined);
}

export async function diskFile(page: Page, suffix: string): Promise<string | undefined> {
  const disk = await mock.disk(page);
  return Object.entries(disk).find(([p]) => p.endsWith(suffix))?.[1];
}

