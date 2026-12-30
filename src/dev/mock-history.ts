import type { CheckpointReason } from '../lib/ipc/types/CheckpointReason';
import type { Counts } from '../lib/ipc/types/Counts';
import type { Diff } from '../lib/ipc/types/Diff';
import type { DiffGranularity } from '../lib/ipc/types/DiffGranularity';
import type { HistoryLocation } from '../lib/ipc/types/HistoryLocation';
import type { HistoryStatus } from '../lib/ipc/types/HistoryStatus';
import type { HistoryTrouble } from '../lib/ipc/types/HistoryTrouble';
import type { IpcError } from '../lib/ipc/types/IpcError';
import type { Version } from '../lib/ipc/types/Version';
import type { VersionDoc } from '../lib/ipc/types/VersionDoc';
import type { VersionKind } from '../lib/ipc/types/VersionKind';
import { COMMITTED } from '../lib/ipc/types/events';
import { diffTexts } from './mock-diff';

export const IDLE_MS = 5 * 60_000;
export const INTERVAL_MS = 10 * 60_000;

export interface ProjectState {
  [key: string]: unknown;
}

export interface DocAt {
  id: string;
  title: string;
  path: string;
  body: string;
  file: string;
  counts: Counts;
  manuscript: boolean;
}

export interface StoredVersion {
  id: string;
  parent: string | null;
  kind: VersionKind;
  reason: CheckpointReason | null;
  title: string | null;
  at: number;
  device: string;
  tag: string | null;
  origin?: string | null;
  state: ProjectState;
}

export interface HistoryData {
  enabled: boolean;
  location: HistoryLocation | null;
  gitDir: string | null;
  error: string | null;
  trouble?: HistoryTrouble | null;
  versions: StoredVersion[];
  lastChange: number | null;
  pendingSince: number | null;
  seq: number;
  salt: string;
}

export interface HistoryHost {
  readonly now: number;
  readonly tzOffsetMin: number;
  readonly device: string;
  current(): ProjectState;
  files(state: ProjectState): Record<string, string>;
  docs(state: ProjectState): DocAt[];
  emit(event: string, payload: unknown): void;
}

const err = (kind: IpcError['kind'], message: string): IpcError => ({ kind, message });
const pad = (n: number) => String(n).padStart(2, '0');
const sub = (a: Counts, b: Counts) => ({ words: a.words - b.words, chars: a.chars - b.chars });
const ZERO: Counts = { words: 0, chars: 0 };

export function iso(ms: number, offsetMin: number): string {
  const d = new Date(ms + offsetMin * 60_000);
  const sign = offsetMin < 0 ? '-' : '+';
  const off = Math.abs(offsetMin);
  return `${d.toISOString().slice(0, 19)}${sign}${pad(Math.trunc(off / 60))}:${pad(off % 60)}`;
}

function opaqueId(salt: string, seq: number): string {
  let out = '';
  for (let part = 0; out.length < 40; part++) {
    let h = 0x811c9dc5;
    for (const c of `${salt}:${seq}:${part}`) h = Math.imul(h ^ c.charCodeAt(0), 0x01000193) >>> 0;
    out += h.toString(16).padStart(8, '0');
  }
  return out.slice(0, 40);
}

function snapTag(h: HistoryData, at: number, tzOffsetMin: number): string {
  const d = new Date(at + tzOffsetMin * 60_000);
  const base = `snap/${d.toISOString().slice(0, 10)}-${pad(d.getUTCHours())}${pad(d.getUTCMinutes())}`;
  const taken = new Set(h.versions.map((v) => v.tag));
  let tag = base;
  for (let n = 2; taken.has(tag); n++) tag = `${base}-${n}`;
  return tag;
}

export function seedVersion(
  h: HistoryData,
  state: ProjectState,
  v: { kind: VersionKind; reason?: CheckpointReason; title?: string; at: number; device: string; tzOffsetMin: number; origin?: string },
): void {
  h.seq++;
  h.versions.push({
    id: opaqueId(h.salt, h.seq),
    parent: h.versions[h.versions.length - 1]?.id ?? null,
    kind: v.kind,
    reason: v.reason ?? null,
    title: v.title ?? null,
    at: v.at,
    device: v.device,
    tag: v.kind === 'snapshot' ? snapTag(h, v.at, v.tzOffsetMin) : null,
    origin: v.origin ?? null,
    state,
  });
}

export function newHistory(location: HistoryLocation | 'broken', root: string, projectId: string): HistoryData {
  if (location === 'broken') {
    return {
      enabled: false,
      location: null,
      gitDir: null,
      error: 'the history store could not be created: the folder is read-only',
      versions: [],
      lastChange: null,
      pendingSince: null,
      seq: 0,
      salt: projectId,
    };
  }
  return {
    enabled: true,
    location,
    gitDir: location === 'device' ? `/mock/appdata/repos/${projectId}.git` : `${root}/.git`,
    error: null,
    versions: [],
    lastChange: null,
    pendingSince: null,
    seq: 0,
    salt: projectId,
  };
}

export function inSyncedFolder(root: string): boolean {
  return root.split('/').some((s) => s === 'Dropbox' || s === 'Sync' || s.startsWith('OneDrive'));
}

export class MockHistory {
  private fileCache = new Map<string, Record<string, string>>();
  private docCache = new Map<string, DocAt[]>();

  constructor(private host: HistoryHost) {}

  private need(h: HistoryData): HistoryData {
    if (!h.enabled) throw err('io', h.error ?? 'history is not available');
    return h;
  }

  private filesOf(v: StoredVersion): Record<string, string> {
    let f = this.fileCache.get(v.id);
    if (!f) this.fileCache.set(v.id, (f = this.host.files(v.state)));
    return f;
  }

  private docsOf(v: StoredVersion): DocAt[] {
    let d = this.docCache.get(v.id);
    if (!d) this.docCache.set(v.id, (d = this.host.docs(v.state)));
    return d;
  }

  private find(h: HistoryData, id: string): StoredVersion {
    const v = h.versions.find((x) => x.id === id);
    if (!v) throw err('not_found', 'not found: that version');
    return v;
  }

  private changedPaths(a: Record<string, string>, b: Record<string, string>): string[] {
    const out = new Set<string>();
    for (const [k, v] of Object.entries(a)) if (b[k] !== v) out.add(k);
    for (const k of Object.keys(b)) if (!(k in a)) out.add(k);
    return [...out];
  }

  touch(h: HistoryData): void {
    if (!h.enabled) return;
    h.lastChange = this.host.now;
    h.pendingSince ??= this.host.now;
  }

  pending(h: HistoryData): boolean {
    if (!h.enabled) return false;
    const last = h.versions[h.versions.length - 1];
    const now = this.host.files(this.host.current());
    if (!last) return Object.keys(now).length > 0;
    return this.changedPaths(this.filesOf(last), now).length > 0;
  }

  commit(h: HistoryData, kind: VersionKind, reason: CheckpointReason | null, title: string | null, at = this.host.now, force = false, origin: string | null = null): StoredVersion | null {
    this.need(h);
    const parent = h.versions[h.versions.length - 1] ?? null;
    const state = structuredClone(this.host.current());
    const files = this.host.files(state);
    const changed = parent ? this.changedPaths(this.filesOf(parent), files) : Object.keys(files);
    if (kind !== 'snapshot' && !changed.length && !force) return null;
    h.seq++;
    const v: StoredVersion = {
      id: opaqueId(h.salt, h.seq),
      parent: parent?.id ?? null,
      kind,
      reason: kind === 'checkpoint' ? reason : null,
      title,
      at,
      device: this.host.device,
      tag: kind === 'snapshot' ? snapTag(h, at, this.host.tzOffsetMin) : null,
      origin,
      state,
    };
    this.fileCache.set(v.id, files);
    h.versions.push(v);
    h.lastChange = null;
    h.pendingSince = null;
    const before = parent ? new Map(this.docsOf(parent).map((d) => [d.id, d])) : new Map<string, DocAt>();
    const docs = this.docsOf(v)
      .filter((d) => before.get(d.id)?.file !== d.file || before.get(d.id)?.path !== d.path)
      .map((d) => d.id);
    for (const id of before.keys()) if (!this.docsOf(v).some((d) => d.id === id)) docs.push(id);
    this.host.emit(COMMITTED, { version: this.projectList(h).find((x) => x.id === v.id), docs });
    return v;
  }

  checkpoint(h: HistoryData, reason: CheckpointReason, at?: number, force = false): StoredVersion | null {
    if (!h.enabled) return null;
    return this.commit(h, 'checkpoint', reason, null, at, force);
  }

  tick(h: HistoryData): void {
    if (!h.enabled || h.lastChange === null || h.pendingSince === null) return;
    const idle = h.lastChange + IDLE_MS;
    const interval = h.pendingSince + INTERVAL_MS;
    const t = Math.min(idle, interval);
    if (t > this.host.now) return;
    const v = this.checkpoint(h, interval <= idle ? 'interval' : 'idle', t);
    if (!v) {
      h.lastChange = null;
      h.pendingSince = null;
    }
  }

  tags(h: HistoryData): { tag: string; version: string; title: string | null }[] {
    return h.versions.filter((v) => v.tag).map((v) => ({ tag: v.tag!, version: v.id, title: v.title }));
  }

  private manuscript(v: StoredVersion): Counts {
    return this.docsOf(v)
      .filter((d) => d.manuscript)
      .reduce((s, d) => ({ words: s.words + d.counts.words, chars: s.chars + d.counts.chars }), ZERO);
  }

  private filesChanged(h: HistoryData, v: StoredVersion): number {
    const parent = v.parent ? h.versions.find((x) => x.id === v.parent) : undefined;
    return parent ? this.changedPaths(this.filesOf(parent), this.filesOf(v)).length : Object.keys(this.filesOf(v)).length;
  }

  private version(h: HistoryData, v: StoredVersion, counts: Counts, older: Counts, absent = false): Version {
    return {
      id: v.id,
      kind: v.kind,
      reason: v.reason,
      title: v.title,
      at: iso(v.at, this.host.tzOffsetMin),
      counts,
      delta: sub(counts, older),
      files: this.filesChanged(h, v),
      device: v.device,
      absent,
      origin: v.origin ?? null,
    };
  }

  private projectList(h: HistoryData): Version[] {
    let older = ZERO;
    const out: Version[] = [];
    for (const v of h.versions) {
      const counts = this.manuscript(v);
      out.push(this.version(h, v, counts, older));
      older = counts;
    }
    return out.reverse();
  }

  list(h: HistoryData, docId: string | null, docExists: boolean): Version[] {
    this.need(h);
    if (docId === null) return this.projectList(h);
    if (!docExists) throw err('not_found', `not found: ${docId}`);
    let older = ZERO;
    let prev: DocAt | undefined;
    const out: Version[] = [];
    for (const v of h.versions) {
      const d = this.docsOf(v).find((x) => x.id === docId);
      const changed = d?.file !== prev?.file || d?.path !== prev?.path;
      prev = d;
      if (!changed && v.kind !== 'snapshot') continue;
      const counts = d?.counts ?? ZERO;
      out.push(this.version(h, v, counts, older, !d));
      older = counts;
    }
    return out.reverse();
  }

  changes(h: HistoryData, versionId: string, toId: string | null = null): VersionDoc[] {
    this.need(h);
    const then = new Map(this.docsOf(this.find(h, versionId)).map((d) => [d.id, d]));
    const target =
      toId === null
        ? this.host.docs(this.host.current())
        : [...this.docsOf(this.find(h, toId))].sort((a, b) => a.path.localeCompare(b.path) || a.id.localeCompare(b.id));
    const out: VersionDoc[] = [];
    for (const d of target) {
      const t = then.get(d.id);
      if (t?.body === d.body) continue;
      out.push({ id: d.id, title: d.title, path: d.path, then: t?.counts ?? null, now: d.counts });
    }
    const gone = [...then.values()]
      .filter((t) => !target.some((d) => d.id === t.id))
      .sort((a, b) => a.path.localeCompare(b.path) || a.id.localeCompare(b.id));
    for (const t of gone) {
      out.push({ id: t.id, title: t.title, path: t.path, then: t.counts, now: null });
    }
    return out;
  }

  bodyAt(h: HistoryData, versionId: string, docId: string): string | null {
    return this.docsOf(this.find(h, versionId)).find((d) => d.id === docId)?.body ?? null;
  }

  compare(h: HistoryData, docId: string, from: string, to: string | null, granularity: DiffGranularity): Diff {
    this.need(h);
    const a = this.bodyAt(h, from, docId);
    const b = to === null ? (this.host.docs(this.host.current()).find((d) => d.id === docId)?.body ?? null) : this.bodyAt(h, to, docId);
    if (a === null && b === null) throw err('not_found', `the doc exists at neither side: ${docId}`);
    return diffTexts(a ?? '', b ?? '', granularity);
  }

  stateAt(h: HistoryData, versionId: string): ProjectState {
    return structuredClone(this.find(h, versionId).state);
  }

  label(h: HistoryData, versionId: string): string | null {
    return this.find(h, versionId).title;
  }

  asVersion(h: HistoryData, v: StoredVersion | null): Version | null {
    return v ? (this.projectList(h).find((x) => x.id === v.id) ?? null) : null;
  }

  status(h: HistoryData): HistoryStatus {
    const last = h.versions[h.versions.length - 1] ?? null;
    return {
      enabled: h.enabled,
      location: h.location,
      git_dir: h.gitDir,
      pending: this.pending(h),
      last: this.asVersion(h, last),
      error: h.error,
      ...(h.trouble ? { trouble: h.trouble } : {}),
    };
  }
}
