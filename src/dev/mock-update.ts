import type { UpdateDisabled } from '../lib/ipc/types/UpdateDisabled';
import type { UpdateFailure } from '../lib/ipc/types/UpdateFailure';
import type { UpdateRestart } from '../lib/ipc/types/UpdateRestart';
import type { UpdateSettingsPatch } from '../lib/ipc/types/UpdateSettingsPatch';
import type { UpdateState } from '../lib/ipc/types/UpdateState';
import type { UpdateStatus } from '../lib/ipc/types/UpdateStatus';

const CHECK_EVERY_MS = 24 * 3600 * 1000;
const NOTES_MAX = 2000;

interface SemVer { major: number; minor: number; patch: number; pre: string[] }

function parseVersion(v: string): SemVer | null {
  const m = /^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)(?:-([0-9A-Za-z.-]+))?(?:\+[0-9A-Za-z.-]+)?$/.exec(v);
  if (!m) return null;
  return { major: +m[1], minor: +m[2], patch: +m[3], pre: m[4] ? m[4].split('.') : [] };
}

function cmp(a: SemVer, b: SemVer): number {
  for (const k of ['major', 'minor', 'patch'] as const) if (a[k] !== b[k]) return a[k] - b[k];
  if (!a.pre.length || !b.pre.length) return (a.pre.length ? -1 : 0) - (b.pre.length ? -1 : 0);
  for (let i = 0; i < Math.max(a.pre.length, b.pre.length); i++) {
    const x = a.pre[i];
    const y = b.pre[i];
    if (x === undefined) return -1;
    if (y === undefined) return 1;
    const nx = /^\d+$/.test(x);
    const ny = /^\d+$/.test(y);
    if (nx && ny && +x !== +y) return +x - +y;
    if (nx !== ny) return nx ? -1 : 1;
    if (x !== y) return x < y ? -1 : 1;
  }
  return 0;
}

function channelOf(version: string): 'alpha' | 'stable' {
  return parseVersion(version)?.pre.length ? 'alpha' : 'stable';
}

export function isNewer(current: string, offered: string): boolean {
  const a = parseVersion(current);
  const b = parseVersion(offered);
  return !!a && !!b && cmp(b, a) > 0;
}

export function isEligible(current: string, offered: string): boolean {
  const a = parseVersion(current);
  const b = parseVersion(offered);
  if (!a || !b || cmp(b, a) <= 0) return false;
  return a.pre.length > 0 || b.pre.length === 0;
}

export interface GateFile { auto: boolean; note_seen: boolean; checked_at: number | null; last_found: string | null }

export function shouldRequest(f: GateFile, disabled: UpdateDisabled | null, manual: boolean, now: number, running: string): boolean {
  if (disabled) return false;
  if (manual) return true;
  if (!f.auto || !f.note_seen) return false;
  const pending = f.last_found !== null && isEligible(running, f.last_found);
  if (f.checked_at === null || f.checked_at > now) return true;
  return now - f.checked_at >= CHECK_EVERY_MS || pending;
}

export function nameOk(url: string, flavour: 'plain' | 'ai'): boolean {
  const name = url.split('/').pop() ?? '';
  return name.startsWith(flavour === 'ai' ? 'kalem-ai_' : 'kalem_');
}

export function urlOk(url: string, endpoint: string): boolean {
  let u: URL;
  let e: URL;
  try {
    u = new URL(url);
    e = new URL(endpoint);
  } catch {
    return false;
  }
  if (e.protocol === 'http:' && ['127.0.0.1', 'localhost', '[::1]'].includes(e.hostname)) return u.origin === e.origin;
  return u.protocol === 'https:' && (u.hostname === 'kalem.ink' || u.hostname.endsWith('.kalem.ink')) && u.port === '';
}

export interface MockUpdateOffer { version: string; notes?: string; url?: string; signedFile?: string; total?: number; failDownload?: UpdateFailure }
export interface MockUpdateConfig { on?: boolean; version?: string; flavour?: 'plain' | 'ai'; auto?: boolean; note_seen?: boolean; checked_at?: number | null; last_found?: string | null; restart?: { from: string; to: string; reopen: string | null } | null }
export interface MockUpdateDump { file: GateFile & { restart: { from: string; to: string; reopen: string | null } | null }; version: string; flavour: 'plain' | 'ai'; disabled: UpdateDisabled | null }

export class MockUpdate {
  version: string;
  flavour: 'plain' | 'ai';
  disabled: UpdateDisabled | null;
  file: GateFile & { restart: { from: string; to: string; reopen: string | null } | null };
  state: UpdateState;
  failure: UpdateFailure | null = null;
  offerNow: { version: string; notes: string | null; pub_date: string | null } | null = null;
  progressNow: { downloaded: number; total: number | null } | null = null;
  answer: { kind: 'offer'; offer: MockUpdateOffer } | { kind: 'none' } | { kind: 'fail'; failure: UpdateFailure } = { kind: 'none' };
  log: { kind: 'manifest' | 'download'; manual: boolean }[] = [];
  installCount = 0;
  installFailure: 'before' | 'after' | null = null;
  held = false;
  #release: (() => void) | null = null;
  #checking: Promise<UpdateStatus> | null = null;
  #manual = false;
  emit: (status: UpdateStatus) => void = () => {};
  endpoint: string;
  onInstalled: () => void = () => {};

  constructor(config: MockUpdateConfig = {}, dump?: MockUpdateDump) {
    this.version = dump?.version ?? config.version ?? '0.1.0';
    this.flavour = dump?.flavour ?? config.flavour ?? 'plain';
    this.disabled = dump ? dump.disabled : config.on ? null : 'debug';
    this.file = dump?.file ?? { auto: config.auto ?? true, note_seen: config.note_seen ?? false, checked_at: config.checked_at ?? null, last_found: config.last_found ?? null, restart: config.restart ?? null };
    const ch = channelOf(this.version);
    this.endpoint = `https://updates.kalem.ink/${ch}${this.flavour === 'ai' ? '-ai' : ''}.json`;
    this.state = this.disabled ? 'disabled' : 'idle';
  }

  dump(): MockUpdateDump {
    return { file: structuredClone(this.file), version: this.version, flavour: this.flavour, disabled: this.disabled };
  }

  status(): UpdateStatus {
    return {
      version: this.version,
      channel: channelOf(this.version),
      flavour: this.flavour,
      settings: { auto: this.file.auto, note_seen: this.file.note_seen },
      state: this.state,
      disabled: this.disabled,
      checked_at: this.file.checked_at === null ? null : new Date(this.file.checked_at).toISOString(),
      offer: this.offerNow ? { ...this.offerNow } : null,
      progress: this.progressNow ? { ...this.progressNow } : null,
      failure: this.failure,
    };
  }

  #changed(): void {
    this.emit(this.status());
  }

  settingsSet(patch: UpdateSettingsPatch): UpdateStatus {
    if (patch.auto !== undefined) {
      this.file.auto = patch.auto;
      if (!patch.auto && !this.#manual && this.state === 'downloading') {
        this.state = 'idle';
        this.offerNow = null;
        this.progressNow = null;
        this.#release?.();
      }
    }
    if (patch.note_seen !== undefined) this.file.note_seen = patch.note_seen;
    this.#changed();
    return this.status();
  }

  async check(manual: boolean): Promise<UpdateStatus> {
    if (this.disabled) return this.status();
    if (this.#checking) {
      if (manual) this.#manual = true;
      return this.#checking;
    }
    if (this.state === 'downloading') {
      if (manual) this.#manual = true;
      return this.status();
    }
    if (this.state === 'ready' || this.state === 'installing') return this.status();
    if (!shouldRequest(this.file, this.disabled, manual, Date.now(), this.version)) return this.status();
    this.#manual = manual;
    this.#checking = this.#runCheck(manual);
    try {
      return await this.#checking;
    } finally {
      this.#checking = null;
    }
  }

  async #runCheck(manual: boolean): Promise<UpdateStatus> {
    this.state = 'checking';
    this.failure = null;
    this.offerNow = null;
    this.progressNow = null;
    this.#changed();
    this.log.push({ kind: 'manifest', manual });
    await new Promise((r) => setTimeout(r, 20));
    const now = Date.now();
    const a = this.answer;
    if (a.kind === 'fail') {
      if (a.failure !== 'offline' && a.failure !== 'io') this.file.checked_at = now;
      this.state = 'failed';
      this.failure = a.failure;
    } else if (a.kind === 'none' || !isEligible(this.version, a.offer.version)) {
      this.file.checked_at = now;
      this.file.last_found = null;
      this.state = 'none';
    } else {
      this.file.checked_at = now;
      const offerCh = channelOf(a.offer.version);
      const url = a.offer.url ?? `https://dl.kalem.ink/${offerCh}/${a.offer.version}/${this.flavour === 'ai' ? 'kalem-ai' : 'kalem'}_${a.offer.version}_x64-setup.exe`;
      if (!urlOk(url, this.endpoint)) {
        this.state = 'failed';
        this.failure = 'bad_manifest';
      } else if (!nameOk(url, this.flavour)) {
        this.state = 'failed';
        this.failure = 'wrong_flavour';
      } else if (!manual && !(this.file.auto && this.file.note_seen)) {
        this.state = 'idle';
      } else {
        this.file.last_found = a.offer.version;
        this.state = 'downloading';
        this.offerNow = { version: a.offer.version, notes: null, pub_date: null };
        this.progressNow = { downloaded: 0, total: a.offer.total ?? 17_000_000 };
        void this.#download(a.offer, url, manual);
      }
    }
    this.#changed();
    return this.status();
  }

  async #download(offer: MockUpdateOffer, url: string, manual: boolean): Promise<void> {
    this.log.push({ kind: 'download', manual });
    await new Promise((r) => setTimeout(r, 0));
    if (this.held) await new Promise<void>((r) => (this.#release = r));
    this.#release = null;
    if (this.state !== 'downloading') return;
    const total = offer.total ?? 17_000_000;
    this.progressNow = { downloaded: total, total };
    const signed = offer.signedFile ?? url.split('/').pop() ?? '';
    if (offer.failDownload) {
      this.state = 'failed';
      this.failure = offer.failDownload;
      this.progressNow = null;
      this.file.last_found = null;
    } else if (!nameOk(signed, this.flavour)) {
      this.state = 'failed';
      this.failure = 'wrong_flavour';
      this.progressNow = null;
      this.file.last_found = null;
    } else {
      this.state = 'ready';
      if (this.offerNow) this.offerNow.notes = offer.notes === undefined ? null : [...offer.notes].slice(0, NOTES_MAX).join('');
    }
    this.#manual = false;
    this.#changed();
  }

  install(reopen: string | null, busy: boolean): UpdateStatus {
    if (this.state !== 'ready') throw { kind: 'invalid', message: 'no update is ready to install' };
    if (busy) throw { kind: 'busy', message: 'a long job is still running' };
    const to = this.offerNow!.version;
    this.file.restart = { from: this.version, to, reopen };
    this.state = 'installing';
    this.failure = null;
    this.#changed();
    if (this.installFailure === 'before') {
      this.file.restart = null;
      this.state = 'ready';
      this.failure = 'install';
      this.#changed();
      return this.status();
    }
    this.installCount++;
    if (this.installFailure !== 'after') {
      this.version = to;
      const ch = channelOf(this.version);
      this.endpoint = `https://updates.kalem.ink/${ch}${this.flavour === 'ai' ? '-ai' : ''}.json`;
    }
    this.onInstalled();
    return this.status();
  }

  takeRestart(): UpdateRestart | null {
    const r = this.file.restart;
    if (!r) return null;
    this.file.restart = null;
    const ok = r.to === this.version;
    if (ok) this.file.last_found = null;
    return { from: r.from, to: r.to, ok, reopen: r.reopen };
  }

  setOffer(offer: MockUpdateOffer): void {
    this.answer = { kind: 'offer', offer };
  }
  setNone(): void {
    this.answer = { kind: 'none' };
  }
  setFail(failure: UpdateFailure): void {
    this.answer = { kind: 'fail', failure };
  }
  hold(): void {
    this.held = true;
  }
  release(): void {
    this.held = false;
    this.#release?.();
  }
  setProgress(downloaded: number, total: number | null): void {
    this.progressNow = { downloaded, total };
    this.#changed();
  }
}
