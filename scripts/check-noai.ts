import { execFileSync, spawnSync } from 'node:child_process';
import { closeSync, copyFileSync, existsSync, linkSync, mkdirSync, mkdtempSync, openSync, readdirSync, readFileSync, rmSync, statSync, symlinkSync, truncateSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join, relative } from 'node:path';

import { type Channel, endpointFor, repoChannel } from './release';

const PLAIN_EXE_CEILING = 80_000_000;
const PLAIN_SETUP_CEILING = 32_000_000;
const LAST_MILESTONE = { name: '0.2.0-beta.1 (Craft Lenses, DOCX Import/Review, Book Studio, Scene Ops, Series Universe, Furigana)', exe: 69_440_000, setup: 20_622_705 } as const;
const EXE_JUMP = 1_048_576;
const AI_GAP_MIN = 1_000_000;
interface SizeLimits { exeCeiling: number; setupCeiling: number; last: { name: string; exe: number; setup: number }; jump: number; aiGapMin: number }
const SIZE_LIMITS: SizeLimits = { exeCeiling: PLAIN_EXE_CEILING, setupCeiling: PLAIN_SETUP_CEILING, last: LAST_MILESTONE, jump: EXE_JUMP, aiGapMin: AI_GAP_MIN };
const LINUX_LAST = { name: 'All-in-one release defaults (sync + publish enabled, #29 Quick Switcher & Multi-Select, Android backup)', exe: 72_662_560, setup: 29_251_700 } as const;
const LINUX_SIZE_LIMITS: SizeLimits = { ...SIZE_LIMITS, last: LINUX_LAST };
const UPDATE_TEST_MARKERS = ['ink.kalem.updatetest', '127.0.0.1:47613', 'remote-debugging'];

type Group = 'commands' | 'hosts' | 'mcp' | 'brand' | 'i18n' | 'testid' | 'prompt';

export interface Marker {
  group: Group;
  text: string;
}

const HOSTS = ['api.anthropic.com', 'api.openai.com', 'auth.openai.com', 'generativelanguage.googleapis.com', 'openrouter.ai', '127.0.0.1:11434', 'localhost:11434'];
const MCP = ['kalem-mcp', 'mcpServers', 'rmcp'];
const BRAND = ['ChatGPT', 'OpenRouter', 'Ollama'];
const TESTID = 'data-testid="ai-';

const json = (file: string) => JSON.parse(readFileSync(file, 'utf8')) as Record<string, string>;
function appStrings(root: string): Set<string> {
  return new Set(
    ['src/lib/i18n', 'src/lib/sync/i18n', 'src/lib/publish/i18n']
      .filter((dir) => dir === 'src/lib/i18n' || existsSync(join(root, dir)))
      .flatMap((dir) => localeJson(root, dir).flatMap((t) => Object.values(t))),
  );
}

function localeJson(root: string, dir: string): Record<string, string>[] {
  return readdirSync(join(root, dir))
    .filter((f) => /^[a-z]{2,3}\.json$/.test(f))
    .sort()
    .map((f) => json(join(root, dir, f)));
}

export function commandNames(root = '.'): string[] {
  const src = readFileSync(join(root, 'src/lib/ipc/types/ai-commands.ts'), 'utf8');
  const list = /AI_COMMANDS\s*=\s*\[([\s\S]*?)\]\s*as const/.exec(src)?.[1] ?? '';
  return [...list.matchAll(/"([a-z_]+)"/g)].map((m) => m[1]);
}

function ipcNames(root = '.'): string[] {
  const src = readFileSync(join(root, 'src/lib/ipc/types/commands.ts'), 'utf8');
  const list = /COMMANDS\s*=\s*\[([\s\S]*?)\]\s*as const/.exec(src)?.[1] ?? '';
  return [...[...list.matchAll(/"([a-z_]+)"/g)].map((m) => m[1]), ...commandNames(root)];
}

export const PROMPT_DIR = 'src-tauri/resources/ai';
export function promptFiles(root = '.'): string[] {
  return readdirSync(join(root, PROMPT_DIR))
    .filter((f) => /^[a-z]+-prompt\.v\d+\.txt$/.test(f))
    .sort();
}

export const firstLine = (file: string) => readFileSync(file, 'utf8').split('\n')[0].trim();

export function buildMarkers(root = '.'): Marker[] {
  const out: Marker[] = [];
  const add = (group: Group, texts: string[]) => {
    for (const text of texts) if (text && !out.some((m) => m.text === text)) out.push({ group, text });
  };
  const commands = commandNames(root);
  if (!commands.length) throw new Error('no AI command names in src/lib/ipc/types/ai-commands.ts');
  add('commands', commands);
  add('hosts', HOSTS);
  add('mcp', MCP);
  add('brand', BRAND);
  const aiTables = localeJson(root, 'src/lib/ai/i18n');
  const app = appStrings(root);
  add('i18n', Object.keys(aiTables[0]));
  add('i18n', aiTables.flatMap((t) => Object.values(t)).filter((v) => [...v].length >= 12 && !app.has(v)));
  add('testid', [TESTID]);
  const prompts = promptFiles(root);
  if (!prompts.includes('memory-prompt.v1.txt')) throw new Error(`no memory-prompt.v1.txt in ${PROMPT_DIR}`);
  add('prompt', prompts.map((f) => firstLine(join(root, PROMPT_DIR, f))));
  return out;
}

function sharedWithApp(root = '.'): string[] {
  const app = appStrings(root);
  const keys = new Set<string>();
  for (const table of localeJson(root, 'src/lib/ai/i18n')) {
    for (const [k, v] of Object.entries(table)) if ([...String(v)].length >= 12 && app.has(v)) keys.add(k);
  }
  return [...keys].sort();
}

const EXE_SUBSTRING: ReadonlySet<Group> = new Set<Group>(['commands', 'hosts', 'mcp', 'brand', 'prompt']);

const holdsRaw = (buf: Buffer, text: string, wide = false): boolean => buf.includes(Buffer.from(text, wide ? 'utf16le' : 'utf8'));

function syncMarker(root = '.'): string {
  const src = readFileSync(join(root, 'crates/kalem-sync-engine/src/lib.rs'), 'utf8');
  const m = /KALEM_SYNC_ENGINE_MARKER[^=]*=\s*b?"([^"]+)"/.exec(src);
  if (!m) throw new Error('no KALEM_SYNC_ENGINE_MARKER in crates/kalem-sync-engine/src/lib.rs');
  return m[1];
}

function publishMarker(root = '.'): string {
  const src = readFileSync(join(root, 'crates/kalem-publish-client/src/lib.rs'), 'utf8');
  const m = /KALEM_PUBLISH_CLIENT_MARKER[^=]*=\s*b?"([^"]+)"/.exec(src);
  if (!m) throw new Error('no KALEM_PUBLISH_CLIENT_MARKER in crates/kalem-publish-client/src/lib.rs');
  return m[1];
}

function holdsSyncMarker(buf: Buffer, marker: string): boolean {
  return holdsRaw(buf, marker) || holdsRaw(buf, marker, true);
}

const isWord = (b: number) => (b >= 48 && b <= 57) || (b >= 65 && b <= 90) || (b >= 97 && b <= 122) || b === 95;

const TEXT_RUN = 8;
const printableRun = (buf: Buffer, from: number, dir: 1 | -1): number => {
  let n = 0;
  for (let i = from; i >= 0 && i < buf.length && n < TEXT_RUN && buf[i] >= 0x20 && buf[i] <= 0x7e; i += dir) n++;
  return n;
};

export function holds(buf: Buffer, text: string, wide = false, packed: string[] = [], binary = false): boolean {
  const needle = Buffer.from(text, wide ? 'utf16le' : 'utf8');
  const step = wide ? 2 : 1;
  const first = text.charCodeAt(0);
  const last = text.charCodeAt(text.length - 1);
  const edgeFirst = first < 128 && isWord(first);
  const edgeLast = last < 128 && isWord(last);
  let at = buf.indexOf(needle);
  while (at >= 0) {
    const before = at - step >= 0 ? buf[at - step] : -1;
    const afterAt = at + needle.length;
    const after = afterAt + step <= buf.length ? buf[afterAt] : -1;
    const beforeHigh = wide && at - 1 >= 0 ? buf[at - 1] : 0;
    const afterHigh = wide && afterAt + 1 < buf.length ? buf[afterAt + 1] : 0;
    const nameBefore = !wide && packed.some((p) => at >= p.length && buf.toString('latin1', at - p.length, at) === p);
    const nameAfter = !wide && packed.some((p) => buf.toString('latin1', afterAt, afterAt + p.length) === p);
    const inRun = nameBefore || nameAfter;
    const inText = (from: number, dir: 1 | -1) => wide || !binary || printableRun(buf, from, dir) >= TEXT_RUN;
    const wordBefore = before >= 0 && beforeHigh === 0 && isWord(before) && !inRun && inText(at - 1, -1);
    const wordAfter = after >= 0 && afterHigh === 0 && isWord(after) && !inRun && inText(afterAt, 1);
    if (!((edgeFirst && wordBefore) || (edgeLast && wordAfter))) return true;
    at = buf.indexOf(needle, at + 1);
  }
  return false;
}

export function markersIn(buf: Buffer, markers: Marker[], wide: boolean, packed: string[] = [], exe = false): Marker[] {
  return markers.filter((m) => {
    if (exe && EXE_SUBSTRING.has(m.group)) return holdsRaw(buf, m.text) || (wide && holdsRaw(buf, m.text, true));
    return holds(buf, m.text, false, packed, exe) || (wide && m.group !== 'i18n' && holds(buf, m.text, true));
  });
}

const TEXT_FILE = /\.(m?js|css|html?|json|svg|txt|md|map|webmanifest|xml)$/i;

function walk(dir: string): string[] {
  return readdirSync(dir, { withFileTypes: true }).flatMap((e) => (e.isDirectory() ? walk(join(dir, e.name)) : [join(dir, e.name)]));
}

interface Row {
  check: string;
  target: string;
  ok: boolean;
  detail: string;
}

interface Options {
  root?: string;
  exe: string;
  dist: string;
  setup: string | null;
  aiExe: string;
  aiDist: string;
  aiSetup?: string | null;
  sizes?: SizeLimits;
  list?: (setup: string) => string;
  readSetupBinaries?: (setup: string, ai: boolean) => Buffer[];
  distOnly?: boolean;
  payload?: (pkg: string) => string[];
}

function resolveSevenZip(): string {
  if (process.env.KALEM_7Z) return Bun.which(process.env.KALEM_7Z) ?? process.env.KALEM_7Z;
  for (const name of ['7z', '7zz']) {
    const found = Bun.which(name);
    if (found) return found;
  }
  return '/mnt/c/Program Files/7-Zip/7z.exe';
}

function sevenZip(command: string[], setup: string, files: string[] = []): Buffer {
  const executable = resolveSevenZip();
  if (!exists(executable)) throw new Error(`7-Zip not found at ${executable} (install it, or set KALEM_7Z)`);
  const path = executable.endsWith('.exe')
    ? execFileSync('wslpath', ['-w', setup], { encoding: 'utf8' }).trim()
    : setup;
  return execFileSync(executable, [...command, path, ...files], { maxBuffer: 100 * 1024 * 1024 });
}

function list7z(setup: string): string {
  return sevenZip(['l', '-slt'], setup).toString('utf8');
}

function installedBinaries(entries: string[], ai: boolean, suffix: string): string[] {
  const names = [`kalem${suffix}`, ...(ai ? [`kalem-mcp${suffix}`] : [])];
  return names.map((name) => {
    const matches = entries.filter((file) => base(file).toLowerCase() === name);
    if (matches.length !== 1) throw new Error(`package must install exactly one ${name}`);
    return matches[0];
  });
}

export function readNsisBinaries(setup: string, ai: boolean, list = list7z, extract = sevenZip): Buffer[] {
  return installedBinaries(setupPayload(list(setup)), ai, '.exe').map((entry) => {
    const contents = extract(['x', '-so', '-spd'], setup, [entry]);
    if (contents.toString('ascii', 0, 2) !== 'MZ') throw new Error('the setup did not extract a Windows executable');
    return contents;
  });
}

export function readDebBinaries(pkg: string, ai: boolean): Buffer[] {
  const scratch = mkdtempSync(join(tmpdir(), 'kalem-deb-'));
  try {
    const tar = join(scratch, 'data.tar');
    const fd = openSync(tar, 'w');
    try {
      execFileSync('dpkg-deb', ['--fsys-tarfile', pkg], { stdio: ['ignore', fd, 'pipe'] });
    } finally {
      closeSync(fd);
    }
    const entries = execFileSync('tar', ['-tvf', tar], { encoding: 'utf8' })
      .split('\n')
      .filter((l) => /^-/.test(l))
      .map((l) => l.match(/\d\d:\d\d (.+?)(?: -> .*)?$/)?.[1])
      .filter((p): p is string => !!p);
    return installedBinaries(entries, ai, '').map((entry) => {
      if (!/^((\.\/)?usr\/bin\/)kalem(-mcp)?$/.test(entry)) throw new Error('unexpected Debian executable path');
      const contents = execFileSync('tar', ['-xOf', tar, '--', entry], { maxBuffer: 100 * 1024 * 1024 });
      if (!contents.subarray(0, 4).equals(Buffer.from([0x7f, 0x45, 0x4c, 0x46]))) {
        throw new Error('the Debian package did not extract an ELF executable');
      }
      return contents;
    });
  } finally {
    rmSync(scratch, { recursive: true, force: true });
  }
}

function setupPayload(listing: string): string[] {
  const body = listing.replace(/\r/g, '').split(/^-{10}$/m)[1] ?? '';
  return [...body.matchAll(/^Path = (.+)$/gm)].map((m) => m[1].replace(/\\/g, '/')).filter((p) => !p.startsWith('$PLUGINSDIR/'));
}

function debPayload(listing: string): string[] {
  return listing
    .split('\n')
    .filter((l) => /^[-l]/.test(l))
    .map((l) => l.match(/\d\d:\d\d (?:\.\/)?(.+?)(?: -> .*)?$/)?.[1])
    .filter((p): p is string => !!p);
}

const ARCH_META_FILES = new Set(['.PKGINFO', '.BUILDINFO', '.MTREE', '.CHANGELOG']);

export interface ArchArchiveEntry {
  mode: string;
  rawPath: string;
  path: string;
}

let cachedHasBsdtar: boolean | null = null;
function hasBsdtar(): boolean {
  if (cachedHasBsdtar === null) {
    cachedHasBsdtar = spawnSync('bsdtar', ['--version'], { stdio: 'ignore' }).status === 0;
  }
  return cachedHasBsdtar;
}

function listArchArchive(pkg: string): string {
  const env = { ...process.env, LC_ALL: 'C' };
  if (hasBsdtar()) return execFileSync('bsdtar', ['-tvf', pkg], { encoding: 'utf8', env, maxBuffer: 16 * 1024 * 1024 });
  return execFileSync('tar', ['--zstd', '--full-time', '-tvf', pkg], { encoding: 'utf8', env, maxBuffer: 16 * 1024 * 1024 });
}

export function extractArchEntry(pkg: string, entry: string): Buffer {
  const env = { ...process.env, LC_ALL: 'C' };
  if (hasBsdtar()) return execFileSync('bsdtar', ['-xOf', pkg, '--', entry], { env, maxBuffer: 100 * 1024 * 1024 });
  return execFileSync('tar', ['--zstd', '--no-wildcards', '-xOf', pkg, '--', entry], { env, maxBuffer: 100 * 1024 * 1024 });
}

const GNU_TAR_LINE = /^([bcdhlps-])[-rwxstST]{9}\s+\S+\s+\d+\s+\d{4}-\d{2}-\d{2}\s+\d\d:\d\d(?::\d\d(?:\.\d+)?)?\s+(.+)$/;
const BSD_TAR_LINE = /^([bcdhlps-])[-rwxstST]{9}\s+\d+\s+\S+\s+\S+\s+\d+\s+[A-Z][a-z]{2}\s+\d{1,2}\s+(?:\d\d:\d\d|\d{4})\s+(.+)$/;

function parseArchArchiveListing(listing: string): ArchArchiveEntry[] {
  const seen = new Set<string>();
  const out: ArchArchiveEntry[] = [];
  for (const rawLine of listing.split('\n')) {
    const line = rawLine.replace(/\r$/, '');
    if (!line.trim()) continue;
    const m = GNU_TAR_LINE.exec(line) ?? BSD_TAR_LINE.exec(line);
    if (!m) throw new Error(`unparseable Arch archive listing line: ${line}`);
    const mode = m[1];
    let rawPath = m[2];
    if (mode === 'l') {
      const arrow = rawPath.indexOf(' -> ');
      if (arrow >= 0) rawPath = rawPath.slice(0, arrow);
    } else if (mode === 'h') {
      const linkTo = rawPath.indexOf(' link to ');
      if (linkTo >= 0) rawPath = rawPath.slice(0, linkTo);
    }
    if (rawPath.startsWith('/')) {
      throw new Error(`unsafe Arch archive path: ${rawPath}`);
    }
    const stripped = rawPath.startsWith('./') ? rawPath.slice(2) : rawPath;
    const normalized = mode === 'd' ? stripped.replace(/\/$/, '') : stripped;
    const segments = normalized.split('/');
    if (!normalized || segments.some((s) => !s || s === '.' || s === '..')) {
      throw new Error(`unsafe Arch archive path: ${rawPath}`);
    }
    if (normalized === '.INSTALL') {
      throw new Error('Arch package must not contain an .INSTALL scriptlet');
    }
    if (seen.has(normalized)) {
      throw new Error(`duplicate Arch archive entry: ${normalized}`);
    }
    seen.add(normalized);
    out.push({ mode, rawPath, path: normalized });
  }
  return out;
}

export function listArchEntries(pkg: string): ArchArchiveEntry[] {
  return parseArchArchiveListing(listArchArchive(pkg));
}

function archPayload(listing: string): string[] {
  return parseArchArchiveListing(listing)
    .filter((e) => e.mode !== 'd' && !ARCH_META_FILES.has(e.path))
    .map((e) => e.path);
}

export function readArchBinaries(pkg: string, ai: boolean): Buffer[] {
  const all = listArchEntries(pkg);
  for (const entry of all) {
    if (entry.mode !== '-' && entry.mode !== 'd') {
      throw new Error(`Arch package contains unsupported entry type '${entry.mode}' at ${entry.path}`);
    }
  }
  const regular = all.filter((e) => e.mode === '-' && !ARCH_META_FILES.has(e.path));
  const byPath = new Map(regular.map((e) => [e.path, e.rawPath]));
  return installedBinaries(regular.map((e) => e.path), ai, '').map((path) => {
    if (!/^usr\/bin\/kalem(-mcp)?$/.test(path)) throw new Error('unexpected Arch executable path');
    const rawPath = byPath.get(path)!;
    const contents = extractArchEntry(pkg, rawPath);
    if (!contents.subarray(0, 4).equals(Buffer.from([0x7f, 0x45, 0x4c, 0x46]))) {
      throw new Error('the Arch package did not extract an ELF executable');
    }
    return contents;
  });
}

function packagePayload(pkg: string, list: (setup: string) => string = list7z): string[] {
  if (pkg.endsWith('.deb')) return debPayload(execFileSync('dpkg-deb', ['-c', pkg], { encoding: 'utf8', maxBuffer: 16 * 1024 * 1024 }));
  if (pkg.endsWith('.pkg.tar.zst')) return archPayload(listArchArchive(pkg));
  return setupPayload(list(pkg));
}

const base = (p: string) => p.slice(p.lastIndexOf('/') + 1);
const stem = (p: string) => base(p).replace(/\.exe$/, '');
const dir = (p: string) => p.slice(0, Math.max(0, p.lastIndexOf('/')));
const brief = (files: string[]) => (files.length <= 8 ? files.join(', ') : `${files.filter((f) => stem(f).startsWith('kalem')).join(', ')} and ${files.length} files in all`);

const exists = (p: string) => {
  try {
    return statSync(p).isFile();
  } catch {
    return false;
  }
};
const dirExists = (p: string) => {
  try {
    return statSync(p).isDirectory();
  } catch {
    return false;
  }
};

const fmt = (n: number) => n.toLocaleString('en-US');
const signed = (n: number) => `${n >= 0 ? '+' : '−'}${fmt(Math.abs(n))}`;

function updateTestHits(buf: Buffer, root = '.'): string[] {
  const pubs = ['test', 'foreign'].map((k) => {
    try {
      return readFileSync(join(root, `src-tauri/tests/fixtures/update/${k}.key.pub`), 'utf8').trim();
    } catch {
      return '';
    }
  });
  return [...UPDATE_TEST_MARKERS, ...pubs.filter(Boolean)].filter((m) => holdsRaw(buf, m) || holdsRaw(buf, m, true)).map((m) => `holds the test value ${m.slice(0, 40)}`);
}

const STAGING_HOST = ['sync-staging', 'kalem.ink'].join('.');
const PUBLISH_STAGING_HOST = ['publish-api-staging', 'kalem.ink'].join('.');
const STUDIO_STAGING_HOST = ['studio-staging', 'kalem.ink'].join('.');
const CONNECT_STAGING_HOST = ['staging', 'kalem.ink'].join('.');
const STAGING_STRINGS = {
  URL: `https://${STAGING_HOST}`,
  host: STAGING_HOST,
  publishHost: PUBLISH_STAGING_HOST,
  studioHost: STUDIO_STAGING_HOST,
  connectHost: CONNECT_STAGING_HOST,
  marker: 'KALEM_SYNC_' + 'STAGING_BUILD_V1',
};

function stagingHits(buf: Buffer): string[] {
  return Object.entries(STAGING_STRINGS).filter(([, value]) => holdsSyncMarker(buf, value)).map(([name]) => name);
}

function scanStaging(check: string, target: string, bufs: Buffer[]): Row {
  const hits = [...new Set(bufs.flatMap(stagingHits))];
  return { check, target, ok: hits.length === 0, detail: hits.length ? `holds staging ${hits.join(', ')}` : 'absent' };
}

function scanSetupStaging(target: string, extract: (setup: string) => Buffer[]): Row {
  const check = 'setup has no staging values';
  try {
    const bufs = [readFileSync(target), ...extract(target)];
    return scanStaging(check, target, bufs);
  } catch (error) {
    return { check, target, ok: false, detail: (error as Error).message };
  }
}

function stagingSelfTest(): number {
  const dir = mkdtempSync(join(tmpdir(), 'kalem-staging-scan-'));
  const setup = join(dir, 'setup.exe');
  const clean = Buffer.from('MZ harmless executable');
  const fixtures = {
    URL: 'https://' + 'sync-staging.' + 'kalem.ink',
    host: 'sync-staging.' + 'kalem.ink',
    connectHost: 'staging.' + 'kalem.ink',
    marker: 'KALEM_SYNC_' + 'STAGING_BUILD_V1',
  };
  let failed = 0;
  const check = (name: string, ok: boolean) => {
    console.log(`${ok ? 'ok  ' : 'FAIL'} ${name}`);
    if (!ok) failed++;
  };
  try {
    writeFileSync(setup, clean);
    check('clean exe and setup pass', scanStaging('exe', 'kalem.exe', [clean]).ok && scanSetupStaging(setup, () => [clean]).ok);
    check('a setup whose exe cannot be extracted fails', !scanSetupStaging(setup, () => { throw new Error('no payload'); }).ok);
    for (const [name, value] of Object.entries(fixtures)) {
      for (const encoding of ['utf8', 'utf16le'] as const) {
        const planted = Buffer.concat([clean, Buffer.from(`x${value}x`, encoding)]);
        const refuses = (row: Row) => !row.ok && row.detail.split(/[, ]+/).includes(name);
        check(`staging ${name} in exe (${encoding}) fails`, refuses(scanStaging('exe', 'kalem.exe', [planted])));
        writeFileSync(setup, planted);
        check(`staging ${name} in setup (${encoding}) fails`, refuses(scanSetupStaging(setup, () => [clean])));
        writeFileSync(setup, clean);
        check(`staging ${name} in installed exe (${encoding}) fails`, refuses(scanSetupStaging(setup, () => [planted])));
      }
    }
    const debRoot = join(dir, 'package');
    const bin = join(debRoot, 'usr/bin');
    mkdirSync(bin, { recursive: true });
    mkdirSync(join(debRoot, 'usr/lib/Kalem/gstreamer-1.0'), { recursive: true });
    mkdirSync(join(debRoot, 'DEBIAN'));
    writeFileSync(join(debRoot, 'DEBIAN/control'),
      'Package: kalem-control\nVersion: 1\nArchitecture: all\nMaintainer: Test <test@example.invalid>\nDescription: staging scan control\n');
    const pkg = join(dir, 'control.deb');
    const elf = Buffer.from([0x7f, 0x45, 0x4c, 0x46]);
    const planted = Buffer.from(fixtures.marker);
    const makeDeb = () => execFileSync('dpkg-deb', ['-Zxz', '-b', debRoot, pkg]);
    writeFileSync(join(bin, 'kalem'), elf);
    makeDeb();
    check('clean Debian package passes', scanSetupStaging(pkg, (file) => readDebBinaries(file, false)).ok);
    check('Debian package missing the companion fails', !scanSetupStaging(pkg, (file) => readDebBinaries(file, true)).ok);
    writeFileSync(join(bin, 'kalem'), Buffer.concat([elf, planted]));
    makeDeb();
    check('only the compressed Debian app holds the marker',
      !readFileSync(pkg).includes(planted) &&
      scanSetupStaging(pkg, (file) => readDebBinaries(file, false)).detail === 'holds staging marker');
    writeFileSync(join(bin, 'kalem'), elf);
    writeFileSync(join(bin, 'kalem-mcp'), Buffer.concat([elf, planted]));
    makeDeb();
    check('only the compressed Debian companion holds the marker',
      !readFileSync(pkg).includes(planted) &&
      scanSetupStaging(pkg, (file) => readDebBinaries(file, true)).detail === 'holds staging marker');

    const listing = () => '----------\nPath = ai/kalem.exe\nPath = ai/kalem-mcp.exe\n';
    const extract = (_args: string[], _setup: string, entries: string[]) =>
      entries[0] === 'ai/kalem.exe' ? clean : Buffer.concat([clean, planted]);
    check('only the installed NSIS companion holds the marker',
      scanSetupStaging(setup, (file) => readNsisBinaries(file, true, listing, extract)).detail === 'holds staging marker');
    check('ambiguous NSIS application payload fails',
      !scanSetupStaging(setup, (file) => readNsisBinaries(file, true, () => listing() + 'Path = extra/kalem.exe\n', extract)).ok);
    const dist = join(dir, 'dist');
    const aiDist = join(dir, 'dist-ai');
    const exe = join(dir, 'kalem.exe');
    const companion = join(dir, 'kalem-mcp.exe');
    mkdirSync(dist);
    mkdirSync(aiDist);
    writeFileSync(exe, clean);
    writeFileSync(companion, clean);
    for (const folder of [dist, aiDist]) writeFileSync(join(folder, 'public-asset.txt'), 'clean');
    const options = { exe, aiExe: exe, dist, aiDist, setup: null };
    const checked = (name: string, distOnly: boolean) =>
      runChecks({ ...options, distOnly }, [], []).find((row) => row.check === name);
    for (const [folder, flavour] of [[dist, 'plain'], [aiDist, 'AI']]) {
      const name = `${flavour} dist has no staging values`;
      check(`clean ${flavour} dist passes staging scan`, checked(name, true)?.ok === true);
      writeFileSync(join(folder, 'public-asset.txt'), fixtures.URL);
      const row = checked(name, true);
      check(`staging public asset in ${flavour} dist fails`, row?.ok === false && row.detail.includes('public-asset.txt'));
    }
    const companionRow = 'AI companion has no staging values';
    check('clean loose companion passes', checked(companionRow, false)?.ok === true);
    writeFileSync(companion, planted);
    check('only the loose AI companion holds the marker', checked(companionRow, false)?.detail === 'holds staging marker');

    writeFileSync(pkg, 'broken package');
    check('broken Debian package fails', !scanSetupStaging(pkg, (file) => readDebBinaries(file, false)).ok);

    const archRoot = join(dir, 'arch-pkg');
    const archBin = join(archRoot, 'usr/bin');
    mkdirSync(archBin, { recursive: true });
    writeFileSync(join(archRoot, '.PKGINFO'), 'pkgname = kalem\npkgbase = kalem\npkgver = 0.1.0beta.1-1\narch = x86_64\n');
    const archPkg = join(dir, 'control.pkg.tar.zst');
    const makeArch = (extra: string[] = []) => {
      rmSync(archPkg, { force: true });
      if (hasBsdtar()) execFileSync('bsdtar', ['-C', archRoot, '--zstd', '-cf', archPkg, '.PKGINFO', 'usr', ...extra]);
      else execFileSync('tar', ['-C', archRoot, '--zstd', '-cf', archPkg, '.PKGINFO', 'usr', ...extra]);
    };
    const bigElf = Buffer.concat([elf, Buffer.alloc(4096, 0x41)]);
    const bigPlanted = Buffer.concat([bigElf, planted, Buffer.alloc(4096, 0x42)]);
    writeFileSync(join(archBin, 'kalem'), bigElf);
    makeArch();
    check('clean Arch package passes', scanSetupStaging(archPkg, (file) => readArchBinaries(file, false)).ok);
    check('Arch package missing the companion fails', !scanSetupStaging(archPkg, (file) => readArchBinaries(file, true)).ok);
    writeFileSync(join(archBin, 'kalem'), bigPlanted);
    makeArch();
    check('only the compressed Arch app holds the marker',
      !readFileSync(archPkg).includes(planted) &&
      scanSetupStaging(archPkg, (file) => readArchBinaries(file, false)).detail === 'holds staging marker');
    writeFileSync(join(archBin, 'kalem'), bigElf);
    writeFileSync(join(archBin, 'kalem-mcp'), bigPlanted);
    makeArch();
    check('only the compressed Arch companion holds the marker',
      !readFileSync(archPkg).includes(planted) &&
      scanSetupStaging(archPkg, (file) => readArchBinaries(file, true)).detail === 'holds staging marker');
    rmSync(join(archBin, 'kalem-mcp'), { force: true });
    linkSync(join(archBin, 'kalem'), join(archBin, 'kalem-mcp'));
    makeArch();
    check('hardlinked Arch companion fails', !scanSetupStaging(archPkg, (file) => readArchBinaries(file, false)).ok);
    rmSync(join(archBin, 'kalem-mcp'), { force: true });
    symlinkSync('/bin/true', join(archBin, 'kalem-link'));
    makeArch();
    check('symlink in Arch package fails', !scanSetupStaging(archPkg, (file) => readArchBinaries(file, false)).ok);
    rmSync(join(archBin, 'kalem-link'), { force: true });
    writeFileSync(join(archRoot, '.INSTALL'), 'post_install() { :; }\n');
    makeArch(['.INSTALL']);
    check('Arch package with .INSTALL scriptlet fails', !scanSetupStaging(archPkg, (file) => readArchBinaries(file, false)).ok);
    rmSync(join(archRoot, '.INSTALL'), { force: true });
    let nonCanonicalBlocked = false;
    try {
      parseArchArchiveListing(
        '-rw-r--r--  0 root root 10 Dec 25 15:00 usr/share/applications/kalem.desktop\n' +
        '-rw-r--r--  0 root root 10 Dec 25 15:00 usr//share/applications/kalem.desktop\n',
      );
    } catch {
      nonCanonicalBlocked = true;
    }
    check('Arch listing rejects non-canonical // path segments', nonCanonicalBlocked);
    let dotDotSlashBlocked = false;
    try {
      parseArchArchiveListing('-rw-r--r--  0 root root 10 Dec 25 15:00 ././.INSTALL\n');
    } catch {
      dotDotSlashBlocked = true;
    }
    check('Arch listing rejects ././.INSTALL path bypass', dotDotSlashBlocked);
    writeFileSync(archPkg, 'broken arch package');
    check('broken Arch package fails', !scanSetupStaging(archPkg, (file) => readArchBinaries(file, false)).ok);
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
  return failed ? 1 : 0;
}

function stagingOrder(plain: string, staging: string): number {
  const plainBytes = readFileSync(plain);
  const stagingBytes = readFileSync(staging);
  const production = 'https://sync.kalem.ink';
  const found = stagingHits(stagingBytes);
  const noStaging = scanStaging('plain-after-staging has no staging values', plain, [plainBytes]);
  const plainAnchors = holdsSyncMarker(plainBytes, production) && holdsSyncMarker(plainBytes, syncMarker());
  const stagingAnchors = ['URL', 'host', 'marker'].every((name) => found.includes(name)) &&
    !holdsSyncMarker(stagingBytes, production);
  printRows([
    noStaging,
    { check: 'plain exe holds production URL and engine marker', target: plain, ok: plainAnchors, detail: plainAnchors ? 'both present' : 'missing a production anchor' },
    { check: 'staging exe holds all staging values and no production URL', target: staging, ok: stagingAnchors, detail: `staging hits: ${found.join(', ')}` },
  ]);
  return noStaging.ok && plainAnchors && stagingAnchors ? 0 : 1;
}

function runChecks(o: Options, markers: Marker[] = buildMarkers(o.root), packed: string[] = ipcNames(o.root)): Row[] {
  const rows: Row[] = [];
  const push = (check: string, target: string, ok: boolean, detail: string) => rows.push({ check, target, ok, detail });
  const z = o.sizes ?? SIZE_LIMITS;
  const ch = repoChannel(o.root);
  const otherCh: Channel = ch === 'stable' ? 'alpha' : 'stable';
  const plainEndpoint = endpointFor(ch, 'plain');
  const aiEndpoint = endpointFor(ch, 'ai');
  const otherPlain = endpointFor(otherCh, 'plain');
  const otherAi = endpointFor(otherCh, 'ai');
  const sync = syncMarker(o.root);
  const publish = publishMarker(o.root);

  if (o.distOnly) {
  } else if (!exists(o.exe)) push('plain exe has no AI marker', o.exe, false, 'missing: build the plain flavour first');
  else {
    const buf = readFileSync(o.exe);
    rows.push(scanStaging('plain exe has no staging values', o.exe, [buf]));
    const hits = markersIn(buf, markers, true, packed, true);
    push('plain exe has no AI marker', o.exe, hits.length === 0, hits.length ? hits.map((m) => `${o.exe} holds ${m.group} marker "${m.text.slice(0, 60)}"`).join('; ') : `${markers.length} markers, none found`);
    const grew = buf.length - z.last.exe;
    const over = [
      ...(buf.length > z.exeCeiling ? [`over the ${fmt(z.exeCeiling)} B ceiling`] : []),
      ...(grew > z.jump ? [`grew more than ${fmt(z.jump)} B since ${z.last.name}: explain it, then move LAST_MILESTONE`] : []),
    ];
    push('plain exe size', o.exe, over.length === 0, `${fmt(buf.length)} B (${signed(grew)} B since ${z.last.name}; ceiling ${fmt(z.exeCeiling)})${over.length ? `: ${over.join('; ')}` : ''}`);
    const bad = [
      ...(holdsRaw(buf, plainEndpoint) ? [] : [`no ${plainEndpoint}`]),
      ...['alpha-ai.json', 'stable-ai.json'].filter((m) => holdsRaw(buf, m)).map((m) => `holds ${m}`),
      ...(holdsRaw(buf, otherPlain) ? [`holds ${otherPlain}`] : []),
      ...updateTestHits(buf, o.root),
    ];
    push('plain exe updater endpoint', o.exe, bad.length === 0, bad.length ? bad.join('; ') : plainEndpoint);
    const syncHit = holdsSyncMarker(buf, sync);
    push('plain exe holds the sync marker', o.exe, syncHit, syncHit ? `present ("${sync}")` : `${o.exe} is missing the sync engine marker "${sync}"`);
    const pubHit = holdsSyncMarker(buf, publish);
    push('plain exe holds the publish marker', o.exe, pubHit, pubHit ? `present ("${publish}")` : `${o.exe} is missing the publish client marker "${publish}"`);
  }

  if (!dirExists(o.dist)) push('plain dist has no AI marker', o.dist, false, 'missing: build the plain flavour first');
  else {
    const found: string[] = [];
    let files = 0;
    for (const f of walk(o.dist).filter((x) => TEXT_FILE.test(x))) {
      files++;
      for (const m of markersIn(readFileSync(f), markers, false)) found.push(`${relative('.', f)} holds ${m.group} marker "${m.text.slice(0, 60)}"`);
    }
    push('plain dist has no AI marker', o.dist, found.length === 0 && files > 0, files === 0 ? 'no text files in the folder' : found.length ? found.join('; ') : `${files} files, none found`);
  }

  for (const [flavour, dist] of [['plain', o.dist], ['AI', o.aiDist]]) {
    if (!dirExists(dist)) {
      push(`${flavour} dist has no staging values`, dist, false, 'missing dist');
      continue;
    }
    const hits = walk(dist).map((file) => scanStaging('dist file', file, [readFileSync(file)]))
      .filter((row) => !row.ok);
    push(`${flavour} dist has no staging values`, dist, hits.length === 0,
      hits.map((row) => `${relative(dist, row.target)} ${row.detail}`).join(', ') || 'absent');
  }

  if (o.setup !== null && !o.distOnly) {
    if (!exists(o.setup)) push('plain setup size', o.setup, false, 'missing: build the plain flavour first');
    else {
      const size = statSync(o.setup).size;
      const ok = size <= z.setupCeiling;
      push('plain setup size', o.setup, ok, `${fmt(size)} B (${signed(size - z.last.setup)} B since ${z.last.name}; ceiling ${fmt(z.setupCeiling)})${ok ? '' : `: over the ${fmt(z.setupCeiling)} B ceiling`}`);
    }
  }

  if (o.setup && o.aiSetup !== undefined && o.aiSetup !== null && !o.distOnly) {
    const payload = (pkg: string): string[] | string => {
      if (!exists(pkg)) return 'missing: build both flavours first';
      try {
        return o.payload ? o.payload(pkg) : packagePayload(pkg, o.list);
      } catch (e) {
        return String((e as Error).message ?? e);
      }
    };
    for (const pair of [{ plain: o.setup, ai: o.aiSetup }]) {
      const plain = payload(pair.plain);
      if (typeof plain === 'string') push('plain setup installs no kalem-mcp', pair.plain, false, plain);
      else {
        const mcp = plain.filter((p) => stem(p) === 'kalem-mcp');
        const app = plain.filter((p) => stem(p) === 'kalem');
        const ok = mcp.length === 0 && app.length === 1;
        push('plain setup installs no kalem-mcp', pair.plain, ok, ok ? `installs ${brief(plain)}` : mcp.length ? `installs ${mcp.join(', ')}` : `kalem at [${app.join(', ')}]`);
      }
      const ai = payload(pair.ai);
      if (typeof ai === 'string') push('AI setup installs kalem-mcp', pair.ai, false, ai);
      else {
        const app = ai.filter((p) => stem(p) === 'kalem');
        const mcp = ai.filter((p) => stem(p) === 'kalem-mcp');
        const ok = app.length === 1 && mcp.length === 1 && dir(app[0]) === dir(mcp[0]);
        push('AI setup installs kalem-mcp', pair.ai, ok, ok ? `installs ${brief(ai)}` : `kalem at [${app.join(', ')}], kalem-mcp at [${mcp.join(', ')}]: not one each in the same folder`);
      }
    }
  }

  if (!o.distOnly) {
    for (const [ai, setup] of [[false, o.setup], [true, o.aiSetup ?? null]] as const) {
      const check = `${ai ? 'AI' : 'plain'} setup holds the sync marker`;
      if (setup && exists(setup)) {
        const readBins = (file: string) =>
          o.readSetupBinaries
            ? o.readSetupBinaries(file, ai)
            : file.endsWith('.deb')
              ? readDebBinaries(file, ai)
              : file.endsWith('.pkg.tar.zst')
                ? readArchBinaries(file, ai)
                : readNsisBinaries(file, ai, o.list);
        let bins: Buffer[] | null = null;
        let readErr: string | null = null;
        try {
          bins = readBins(setup);
        } catch (e) {
          readErr = String((e as Error).message ?? e);
        }
        rows.push(scanSetupStaging(setup, () => {
          if (readErr !== null) throw new Error(readErr);
          return bins!;
        }));
        const appBin = bins !== null && bins.length > 0 ? bins[0] : null;
        const hit = appBin !== null && holdsSyncMarker(appBin, sync);
        const pubHit = appBin !== null && holdsSyncMarker(appBin, publish);
        push(check, setup, hit, readErr ? `failed to unpack: ${readErr}` : hit ? `${fmt(statSync(setup).size)} B, present` : `${setup} is missing the sync engine marker "${sync}"`);
        push(`${ai ? 'AI' : 'plain'} setup holds the publish marker`, setup, pubHit, readErr ? `failed to unpack: ${readErr}` : pubHit ? `${fmt(statSync(setup).size)} B, present` : `${setup} is missing the publish client marker "${publish}"`);
      }
    }
  }

  if (o.distOnly) {
  } else if (!exists(o.aiExe)) push('AI exe holds the AI markers', o.aiExe, false, 'missing: build the AI flavour first');
  else {
    const buf = readFileSync(o.aiExe);
    rows.push(scanStaging('AI exe has no staging values', o.aiExe, [buf]));
    const companion = join(dirname(o.aiExe), o.aiExe.endsWith('.exe') ? 'kalem-mcp.exe' : 'kalem-mcp');
    if (exists(companion)) rows.push(scanStaging('AI companion has no staging values', companion, [readFileSync(companion)]));
    else push('AI companion has no staging values', companion, false, 'missing executable');
    if (exists(o.exe)) {
      const gap = buf.length - statSync(o.exe).size;
      push('plain exe smaller than AI', o.aiExe, gap >= z.aiGapMin, `AI − plain = ${fmt(gap)} B (at least ${fmt(z.aiGapMin)})`);
    }
    const badEndpoint = [
      ...(holdsRaw(buf, aiEndpoint) ? [] : [`no ${aiEndpoint}`]),
      ...[endpointFor('alpha', 'plain'), endpointFor('stable', 'plain')].filter((u) => holdsRaw(buf, u)).map((u) => `holds ${u}`),
      ...(holdsRaw(buf, otherAi) ? [`holds ${otherAi}`] : []),
      ...updateTestHits(buf, o.root),
    ];
    push('AI exe updater endpoint', o.aiExe, badEndpoint.length === 0, badEndpoint.length ? badEndpoint.join('; ') : aiEndpoint);
    const syncHitAi = holdsSyncMarker(buf, sync);
    push('AI exe holds the sync marker', o.aiExe, syncHitAi, syncHitAi ? `present ("${sync}")` : `${o.aiExe} is missing the sync engine marker "${sync}"`);
    const pubHitAi = holdsSyncMarker(buf, publish);
    push('AI exe holds the publish marker', o.aiExe, pubHitAi, pubHitAi ? `present ("${publish}")` : `${o.aiExe} is missing the publish client marker "${publish}"`);
    const reported = new Set(markersIn(buf, markers, true, packed, true).map((m) => m.text));
    const missingCmds = markers.filter((m) => m.group === 'commands' && !reported.has(m.text));
    const hosts = markers.filter((m) => m.group === 'hosts' && reported.has(m.text));
    const brands = markers.filter((m) => m.group === 'brand' && reported.has(m.text));
    const prompt = markers.filter((m) => m.group === 'prompt' && reported.has(m.text));
    const missingPrompts = markers.filter((m) => m.group === 'prompt' && !reported.has(m.text));
    const unseen = markers.filter((m) => ['hosts', 'mcp', 'brand', 'prompt'].includes(m.group) && (holdsRaw(buf, m.text) || holdsRaw(buf, m.text, true)) && !reported.has(m.text));
    const ok = missingCmds.length === 0 && hosts.length > 0 && prompt.length > 0 && missingPrompts.length === 0 && unseen.length === 0;
    push(
      'AI exe holds the AI markers',
      o.aiExe,
      ok,
      ok
        ? `${markers.filter((m) => m.group === 'commands').length} commands, ${hosts.length} hosts, ${brands.length} brands, ${prompt.length} prompts; every raw host/mcp/brand reported`
        : `missing commands [${missingCmds.map((m) => m.text).join(', ')}]; hosts found ${hosts.length}; prompts found ${prompt.length}, missing [${missingPrompts.map((m) => m.text.slice(0, 40)).join(' | ')}]; in the bytes but not reported [${unseen.map((m) => m.text).join(', ')}]`,
    );
  }

  if (!dirExists(o.aiDist)) push('AI dist holds the AI markers', o.aiDist, false, 'missing: build the AI flavour first');
  else {
    const groups = new Set<Group>();
    for (const f of walk(o.aiDist).filter((x) => TEXT_FILE.test(x))) for (const m of markersIn(readFileSync(f), markers, false)) groups.add(m.group);
    const need: Group[] = ['commands', 'i18n', 'brand', 'testid'];
    const lacking = need.filter((g) => !groups.has(g));
    push('AI dist holds the AI markers', o.aiDist, lacking.length === 0, lacking.length ? `no marker of: ${lacking.join(', ')}` : `groups found: ${[...groups].sort().join(', ')}`);
  }
  return rows;
}

function printRows(rows: Row[]): void {
  for (const r of rows) console.log(`${r.ok ? 'ok  ' : 'FAIL'} ${r.check.padEnd(32)} ${r.target}\n       ${r.detail}`);
}

function selfTest(root = '.'): number {
  const markers = buildMarkers(root);
  const cmd = markers.find((m) => m.group === 'commands')!.text;
  const key = markers.find((m) => m.group === 'i18n' && /^ai\./.test(m.text))!.text;
  const long = markers.find((m) => m.group === 'i18n' && !/^ai\./.test(m.text))?.text;
  const prompt = markers.find((m) => m.group === 'prompt')!.text;
  const promptLines = [...new Set(promptFiles(root).map((f) => firstLine(join(root, PROMPT_DIR, f))))];
  const allPrompts = promptLines.join(' ');
  const ch = repoChannel(root);
  const otherCh: Channel = ch === 'stable' ? 'alpha' : 'stable';
  const plainEndpoint = endpointFor(ch, 'plain');
  const aiEndpoint = endpointFor(ch, 'ai');
  const sync = syncMarker(root);
  const publish = publishMarker(root);
  const innocent = `MZ plain exe: nothing to see; the quiet room; ${plainEndpoint}; ${sync}; ${publish}; `;
  const longerWords = 'xai_overviewx ai_overviewer _ai_overview';
  const tmp = mkdtempSync(join(tmpdir(), 'kalem-noai-'));
  let failed = 0;
  try {
    const put = (rel: string, data: string | Buffer) => {
      mkdirSync(dirname(join(tmp, rel)), { recursive: true });
      writeFileSync(join(tmp, rel), data);
      return join(tmp, rel);
    };
    const Z: SizeLimits = { exeCeiling: 75_000, setupCeiling: 25_000, last: { name: 'M10', exe: 51_723, setup: 16_926 }, jump: 1_048, aiGapMin: 1_000 };
    const padded = (path: string, pad: number) => (pad > 0 && truncateSync(path, statSync(path).size + pad), path);
    const aiBody = [...markers.filter((m) => m.group === 'commands').map((m) => m.text), HOSTS[0], allPrompts, aiEndpoint, sync, publish].join(' ');
    const aiJs = [cmd, key, 'ChatGPT', TESTID].join(' ');
    let n = 0;
    const world = (plain: { exe?: string | Buffer; js?: string; setupSize?: number; exeSize?: number }, ai: { exe?: string | Buffer; js?: string; pad?: number } = {}) => {
      const d = `w${n++}`;
      const exe = padded(put(`${d}/plain/kalem.exe`, plain.exe ?? innocent), plain.exeSize ?? 0);
      const aiExe = padded(put(`${d}/ai/kalem.exe`, ai.exe ?? aiBody), ai.pad ?? statSync(exe).size + Z.aiGapMin);
      return {
        exe,
        dist: (put(`${d}/dist/index.html`, '<html></html>'), put(`${d}/dist/assets/a.js`, plain.js ?? `${innocent} const x = 1;`), join(tmp, d, 'dist')),
        setup: padded(put(`${d}/plain/kalem_0.1.0_x64-setup.exe`, ''), plain.setupSize ?? 10),
        aiExe: (put(`${d}/ai/kalem-mcp.exe`, 'MZ companion'), aiExe),
        aiDist: (put(`${d}/dist-ai/assets/a.js`, ai.js ?? aiJs), join(tmp, d, 'dist-ai')),
        root,
        sizes: Z,
        readSetupBinaries: () => [Buffer.from(innocent)],
      } satisfies Options;
    };
    const find = (rows: Row[], check: string) => rows.find((r) => r.check === check)!;
    const expectPass = (name: string, o: Options) => {
      const bad = runChecks(o, markers).filter((r) => !r.ok);
      console.log(`${bad.length === 0 ? 'ok  ' : 'FAIL'} ${name}${bad.length ? `: ${bad.map((r) => `${r.check}: ${r.detail}`).join('; ')}` : ''}`);
      if (bad.length) failed++;
    };
    const expectFail = (name: string, o: Options, check: string, re: RegExp) => {
      const r = find(runChecks(o, markers), check);
      const hit = !r.ok && re.test(r.detail);
      console.log(`${hit ? 'ok  ' : 'FAIL'} ${name}${hit ? '' : `: got ${r.ok ? 'a pass' : r.detail}`}`);
      if (!hit) failed++;
    };

    expectPass('a clean plain build and a good AI build pass', world({}));
    expectPass('`xai_overviewx` is no match in a dist file (the word rule)', world({ js: `${innocent} ${longerWords} const x = 1;` }));
    expectFail('`xai_overviewx` in the plain exe counts (exe: command names are substrings)', world({ exe: `${innocent} ${longerWords} tail` }), 'plain exe has no AI marker', /holds commands marker "ai_overview"/);
    expectFail('a command name packed between non-IPC strings in the plain exe (Linux: set_webview_zoom…allowLinkPreview)', world({ exe: `${innocent}set_webview_zoom${cmd}allowLinkPreview tail` }), 'plain exe has no AI marker', new RegExp(`holds commands marker "${cmd}"`));
    const pointerData = Buffer.from([0x46, 0x31, 0x3a, 0x42, 0x01, 0x00, 0x00, 0x00]);
    const atBlockEnd = (text: string) => Buffer.concat([Buffer.from(`\0${text}`), pointerData]);
    expectPass('an AI exe whose command name touches pointer data starting with a letter passes the positive control', world({}, { exe: Buffer.concat([Buffer.from(aiBody.split(' ').filter((w) => w !== cmd).join(' ')), atBlockEnd(cmd)]) }));
    expectFail('a command name touching pointer data that starts with a letter in the plain exe', world({ exe: Buffer.concat([Buffer.from(innocent), atBlockEnd(cmd)]) }), 'plain exe has no AI marker', new RegExp(`holds commands marker "${cmd}"`));
    const planted = (text: string) => ({ exe: `${innocent} ${text} tail` });
    expectFail('a command name planted in the plain exe', world(planted(cmd)), 'plain exe has no AI marker', new RegExp(`kalem\\.exe holds commands marker "${cmd}"`));
    expectFail('a command name packed at the end of a run of core names in the plain exe', world({ exe: `${innocent} codex_create${cmd}kalem tail` }), 'plain exe has no AI marker', new RegExp(`holds commands marker "${cmd}"`));
    expectFail('a command name packed between core command names in the plain exe (Rust string literals)', world({ exe: `${innocent} codex_create${cmd}family_create tail` }), 'plain exe has no AI marker', new RegExp(`holds commands marker "${cmd}"`));
    const packedAi = `revision_status${markers.filter((m) => m.group === 'commands').map((m) => m.text).join('')}kalem ${HOSTS[0]} ${allPrompts} ${aiEndpoint} ${sync} ${publish}`;
    expectPass('an AI exe whose command names are packed back to back passes the positive control', world({}, { exe: packedAi }));
    expectFail('a command name in UTF-16LE in the plain exe', world({ exe: Buffer.concat([Buffer.from(innocent), Buffer.from(` ${cmd} `, 'utf16le')]) }), 'plain exe has no AI marker', new RegExp(`holds commands marker "${cmd}"`));
    expectFail('a host planted in the plain exe', world(planted('https://api.anthropic.com/v1')), 'plain exe has no AI marker', /hosts marker "api\.anthropic\.com"/);
    expectFail('a host in UTF-16LE in the plain exe', world({ exe: Buffer.concat([Buffer.from(innocent), Buffer.from(' openrouter.ai ', 'utf16le')]) }), 'plain exe has no AI marker', /hosts marker "openrouter\.ai"/);
    expectFail('the local Ollama address planted', world(planted('127.0.0.1:11434')), 'plain exe has no AI marker', /hosts marker "127\.0\.0\.1:11434"/);
    expectFail('kalem-mcp planted in the plain exe', world(planted('x/kalem-mcp.exe')), 'plain exe has no AI marker', /mcp marker "kalem-mcp"/);
    expectFail('the sync engine marker missing from the plain exe', world({ exe: `MZ plain exe: ${plainEndpoint}; ${publish}; ` }), 'plain exe holds the sync marker', /missing the sync engine marker/);
    expectFail('the sync engine marker missing from the AI exe', world({}, { exe: aiBody.replace(sync, '') }), 'AI exe holds the sync marker', /missing the sync engine marker/);
    expectFail('the publish client marker missing from the plain exe', world({ exe: `MZ plain exe: ${plainEndpoint}; ${sync}; ` }), 'plain exe holds the publish marker', /missing the publish client marker/);
    expectPass('the sync engine marker in UTF-16LE in the plain exe passes', world({ exe: Buffer.concat([Buffer.from(`MZ plain exe: ${plainEndpoint}; ${publish}; `), Buffer.from(` ${sync} `, 'utf16le')]) }));
    expectFail('mcpServers planted in the plain dist', world({ js: `${innocent} {"mcpServers":{}}` }), 'plain dist has no AI marker', /a\.js holds mcp marker "mcpServers"/);
    expectFail('an AI i18n key planted in the plain dist', world({ js: `${innocent} t("${key}")` }), 'plain dist has no AI marker', new RegExp(`holds i18n marker "${key.replace(/\./g, '\\.')}"`));
    if (long) expectFail('a long AI string value planted in the plain dist', world({ js: `${innocent} "${long}"` }), 'plain dist has no AI marker', /holds i18n marker/);
    else console.log('note: no AI string value of 12+ characters yet: the long-value case is skipped');
    expectFail('data-testid="ai- planted in the plain dist', world({ js: `${innocent} <div data-testid="ai-settings">` }), 'plain dist has no AI marker', /testid marker/);
    expectFail('the memory prompt planted in the plain exe', world(planted(prompt)), 'plain exe has no AI marker', /prompt marker/);
    expectFail('ChatGPT planted in the plain dist', world({ js: `${innocent} Continue with ChatGPT` }), 'plain dist has no AI marker', /brand marker "ChatGPT"/);
    expectPass('a longer word that holds a brand name is no match in a dist file (ChatGPTs, xOllama)', world({ js: `${innocent} ChatGPTs xOllama` }));
    expectFail('a host packed between literals in the plain exe', world({ exe: `${innocent}googleapis.comhttps://openrouter.aiAnthropicOpenai tail` }), 'plain exe has no AI marker', /hosts marker "openrouter\.ai"/);
    expectFail('the Ollama address packed before a file name in the plain exe', world({ exe: `${innocent}http://127.0.0.1:11434ai.json tail` }), 'plain exe has no AI marker', /hosts marker "127\.0\.0\.1:11434"/);
    expectFail('a brand packed between enum names in the plain exe', world({ exe: `${innocent}OpenrouterChatgptOllamaGemini tail` }), 'plain exe has no AI marker', /brand marker "Ollama"/);
    expectFail('kalem-mcp packed in the plain exe', world({ exe: `${innocent}usagekalem-mcpserver tail` }), 'plain exe has no AI marker', /mcp marker "kalem-mcp"/);
    expectFail('a host packed in UTF-16LE in the plain exe', world({ exe: Buffer.concat([Buffer.from(innocent), Buffer.from('xapi.anthropic.comx', 'utf16le')]) }), 'plain exe has no AI marker', /hosts marker "api\.anthropic\.com"/);
    const packedHosts = `${markers.filter((m) => m.group === 'commands').map((m) => m.text).join(' ')} https://api.anthropic.comhttps://openrouter.aiAnthropicChatgptOllama ${allPrompts} ${aiEndpoint} ${sync} ${publish}`;
    expectPass('an AI exe whose hosts and brands are packed passes the positive control (all reported)', world({}, { exe: packedHosts }));
    expectPass('a plain exe at the last milestone + the jump allowance passes', world({ exeSize: Z.last.exe + Z.jump - Buffer.byteLength(innocent) }));
    expectFail('a plain exe grown past the jump allowance', world({ exeSize: Z.last.exe + Z.jump + 1 - Buffer.byteLength(innocent) }), 'plain exe size', /grew more than/);
    expectFail('a plain exe over the ceiling', world({ exeSize: Z.exeCeiling }), 'plain exe size', /over the 75,000 B ceiling/);
    expectPass('a plain setup at the ceiling passes', world({ setupSize: Z.setupCeiling }));
    expectFail('a plain setup over the ceiling', world({ setupSize: Z.setupCeiling + 1 }), 'plain setup size', /over the 25,000 B ceiling/);
    expectFail('a plain exe as large as the AI one (AI code leaked)', world({ exeSize: Buffer.byteLength(aiBody) }, { pad: 0 }), 'plain exe smaller than AI', /at least/);
    expectFail('a plain exe holding the AI manifest', world({ exe: `${innocent} ${aiEndpoint} tail` }), 'plain exe updater endpoint', /(?:alpha|stable)-ai\.json/);
    expectFail('a plain exe holding the other channel AI manifest', world({ exe: `${innocent} ${endpointFor(otherCh, 'ai')} tail` }), 'plain exe updater endpoint', /(?:alpha|stable)-ai\.json/);
    expectFail('a plain exe holding the other channel plain manifest', world({ exe: `${innocent} ${endpointFor(otherCh, 'plain')} tail` }), 'plain exe updater endpoint', /holds https/);
    expectFail('a plain exe holding the test endpoint', world({ exe: `${innocent} http://127.0.0.1:47613/alpha.json tail` }), 'plain exe updater endpoint', /127\.0\.0\.1:47613/);
    expectFail('a plain exe without its manifest', world({ exe: 'MZ plain exe: nothing here' }), 'plain exe updater endpoint', /no https/);
    expectFail('an AI exe holding the plain manifest', world({}, { exe: `${aiBody} ${plainEndpoint}` }), 'AI exe updater endpoint', /holds https/);
    expectFail('an AI exe holding the other channel plain manifest', world({}, { exe: `${aiBody} ${endpointFor(otherCh, 'plain')}` }), 'AI exe updater endpoint', /holds https/);
    expectFail('an AI exe holding the other channel AI manifest', world({}, { exe: `${aiBody} ${endpointFor(otherCh, 'ai')}` }), 'AI exe updater endpoint', /holds https/);
    expectFail('the AI exe lacks a command (positive control)', world({}, { exe: `${HOSTS[0]} ${prompt}` }), 'AI exe holds the AI markers', /missing commands/);
    expectFail('the AI exe lacks every host (positive control)', world({}, { exe: [...markers.filter((m) => m.group === 'commands').map((m) => m.text), allPrompts].join(' ') }), 'AI exe holds the AI markers', /hosts found 0/);
    for (const line of promptLines) expectFail(`a prompt's first line planted in the plain exe ("${line.slice(0, 32)}…")`, world(planted(line)), 'plain exe has no AI marker', /prompt marker/);
    for (const line of new Set([promptLines[0], promptLines[promptLines.length - 1]])) {
      const others = promptLines.filter((l) => l !== line).join(' ');
      if (promptLines.length > 1) expectFail(`the AI exe lacks one prompt ("${line.slice(0, 32)}…")`, world({}, { exe: [...markers.filter((m) => m.group === 'commands').map((m) => m.text), HOSTS[0], others].join(' ') }), 'AI exe holds the AI markers', /missing \[/);
    }
    {
      const synth = join(tmp, 'root');
      const files = ['src/lib/ipc/types/ai-commands.ts', 'src/lib/ipc/types/commands.ts', 'src/lib/ai/i18n/en.json', 'src/lib/ai/i18n/id.json', 'src/lib/i18n/en.json', 'src/lib/i18n/id.json', ...promptFiles(root).map((f) => `${PROMPT_DIR}/${f}`)];
      for (const f of files) {
        mkdirSync(dirname(join(synth, f)), { recursive: true });
        copyFileSync(join(root, f), join(synth, f));
      }
      writeFileSync(join(synth, PROMPT_DIR, 'zeta-prompt.v1.txt'), 'You check the zeta of a synthetic manuscript.\nMore lines.\n');
      const got = buildMarkers(synth).filter((m) => m.group === 'prompt').map((m) => m.text);
      const ok = got.includes('You check the zeta of a synthetic manuscript.') && promptLines.every((l) => got.includes(l));
      console.log(`${ok ? 'ok  ' : 'FAIL'} every *-prompt.v*.txt is a marker (a new zeta-prompt.v1.txt too)${ok ? '' : `: got [${got.map((t) => t.slice(0, 30)).join(' | ')}]`}`);
      if (!ok) failed++;
    }
    expectFail('dist-ai lacks the i18n group (positive control)', world({}, { js: [cmd, 'ChatGPT', TESTID].join(' ') }), 'AI dist holds the AI markers', /no marker of: i18n/);
    expectFail('a missing plain exe', { ...world({}), exe: join(tmp, 'nowhere.exe') }, 'plain exe has no AI marker', /missing/);

    const slt = (...paths: string[]) => `7-Zip\n--\nPath = C:\\x\\setup.exe\nType = Nsis\n\n----------\n${['$PLUGINSDIR\\System.dll', ...paths].map((p) => `Path = ${p}\nSize = 1\n`).join('\n')}`;
    const payloads = (plain: string, ai: string): Options => {
      const w = world({});
      writeFileSync(w.setup!, plain);
      return { ...w, aiSetup: put(`w${n++}/ai/kalem-ai_0.1.0_x64-setup.exe`, ai), list: (f) => readFileSync(f, 'utf8') };
    };
    const good = payloads(slt('kalem.exe', 'uninstall.exe'), slt('kalem.exe', 'kalem-mcp.exe', 'uninstall.exe'));
    expectPass('the plain setup installs kalem.exe only, the AI one kalem-mcp.exe beside it', good);
    expectFail('the plain setup installs kalem-mcp.exe', payloads(slt('kalem.exe', 'kalem-mcp.exe'), slt('kalem.exe', 'kalem-mcp.exe')), 'plain setup installs no kalem-mcp', /installs kalem-mcp\.exe/);
    expectFail('the sync engine marker missing from the plain setup', { ...good, readSetupBinaries: (_f, ai) => [Buffer.from(ai ? aiBody : `MZ plain exe: ${plainEndpoint} ${publish}`)] }, 'plain setup holds the sync marker', /missing the sync engine marker/);
    expectFail('the sync engine marker missing from the AI setup', { ...good, readSetupBinaries: (_f, ai) => [Buffer.from(ai ? aiBody.replace(sync, '') : innocent)] }, 'AI setup holds the sync marker', /missing the sync engine marker/);
    expectFail('the sync marker only in kalem-mcp does not satisfy the AI setup check', { ...good, readSetupBinaries: (_f, ai) => (ai ? [Buffer.from(aiBody.replace(sync, '')), Buffer.from(`mcp ${sync}`)] : [Buffer.from(innocent)]) }, 'AI setup holds the sync marker', /missing the sync engine marker/);
    expectFail('the AI setup lacks kalem-mcp.exe', payloads(slt('kalem.exe'), slt('kalem.exe', 'uninstall.exe')), 'AI setup installs kalem-mcp', /kalem-mcp at \[\]/);
    expectFail('the AI setup puts kalem-mcp.exe in another folder', payloads(slt('kalem.exe'), slt('kalem.exe', 'bin\\kalem-mcp.exe')), 'AI setup installs kalem-mcp', /not one each in the same folder/);
    expectFail('a setup 7-Zip cannot list', { ...good, list: () => { throw new Error('7-Zip not found at nowhere'); } }, 'plain setup installs no kalem-mcp', /7-Zip not found/);

    const deb = (...paths: string[]) => ['drwxr-xr-x root/root 0 2026-10-27 19:58 ./usr/', 'drwxr-xr-x root/root 0 2026-10-27 19:58 usr/bin/', ...paths.map((p, i) => `-rwxr-xr-x root/root 4 2026-10-27 19:58 ${i % 2 ? './' : ''}${p}`)].join('\n');
    const parsed = debPayload(deb('usr/bin/kalem', 'usr/share/applications/Kalem.desktop')).join('|') === 'usr/bin/kalem|usr/share/applications/Kalem.desktop';
    console.log(`${parsed ? 'ok  ' : 'FAIL'} a .deb listing (dpkg-deb -c, with or without ./) reads as its files`);
    if (!parsed) failed++;
    const linux = (plainDeb: string, aiDeb: string): Options => {
      const w = world({});
      const files = new Map<string, string[]>();
      const pk = (rel: string, listing: string) => {
        const f = put(`w${n++}/${rel}`, '');
        files.set(f, debPayload(listing));
        return f;
      };
      return { ...w, setup: pk('plain/kalem_0.1.0_amd64.deb', plainDeb), aiSetup: pk('ai/kalem-ai_0.1.0_amd64.deb', aiDeb), payload: (f) => files.get(f) ?? [] };
    };
    const D = deb('usr/bin/kalem'), DA = deb('usr/bin/kalem', 'usr/bin/kalem-mcp');
    expectPass('Linux: the plain .deb holds kalem only, the AI one kalem-mcp beside it', linux(D, DA));
    expectFail('Linux: the plain .deb installs kalem-mcp', linux(DA, DA), 'plain setup installs no kalem-mcp', /installs usr\/bin\/kalem-mcp/);
    expectFail('Linux: the AI .deb lacks kalem-mcp', linux(D, D), 'AI setup installs kalem-mcp', /kalem-mcp at \[\]/);

    const archListing = (...paths: string[]) => [
      '-rw-r--r--  0 root root   320 Dec 25 15:00 .PKGINFO',
      '-rw-r--r--  0 root root   180 Dec 25 15:00 .MTREE',
      '-rw-r--r--  0 root root   400 Dec 25 15:00 .BUILDINFO',
      'drwxr-xr-x  0 root root     0 Dec 25 15:00 usr/',
      'drwxr-xr-x  0 root root     0 Dec 25 15:00 usr/bin/',
      ...paths.map((p, i) => `-rwxr-xr-x  0 root root     4 ${i % 2 ? 'Jan  2  2024' : 'Dec 25 15:00'} ${p}`),
    ].join('\n');
    const archParsed = archPayload(archListing('usr/bin/kalem', 'usr/share/applications/kalem.desktop')).join('|') === 'usr/bin/kalem|usr/share/applications/kalem.desktop';
    console.log(`${archParsed ? 'ok  ' : 'FAIL'} an Arch .pkg.tar.zst listing (bsdtar -tvf, time or year, ignoring .PKGINFO/.MTREE/.BUILDINFO) reads as its files`);
    if (!archParsed) failed++;
    const archWorld = (plainPkg: string, aiPkg: string): Options => {
      const w = world({});
      const files = new Map<string, string[]>();
      const pk = (rel: string, listing: string) => {
        const f = put(`w${n++}/${rel}`, '');
        files.set(f, archPayload(listing));
        return f;
      };
      return { ...w, setup: pk('plain/kalem_0.1.0_x86_64.pkg.tar.zst', plainPkg), aiSetup: pk('ai/kalem-ai_0.1.0_x86_64.pkg.tar.zst', aiPkg), payload: (f) => files.get(f) ?? [] };
    };
    const A = archListing('usr/bin/kalem'), AA = archListing('usr/bin/kalem', 'usr/bin/kalem-mcp');
    expectPass('Arch: the plain .pkg.tar.zst holds kalem only, the AI one kalem-mcp beside it', archWorld(A, AA));
    expectFail('Arch: the plain .pkg.tar.zst installs kalem-mcp', archWorld(AA, AA), 'plain setup installs no kalem-mcp', /installs usr\/bin\/kalem-mcp/);
    expectFail('Arch: the AI .pkg.tar.zst lacks kalem-mcp', archWorld(A, A), 'AI setup installs kalem-mcp', /kalem-mcp at \[\]/);
    {
      const rows = runChecks({ ...world({}), distOnly: true }, markers);
      const ok = rows.length === 4 && rows.every((r) => r.ok && /dist/.test(r.check));
      console.log(`${ok ? 'ok  ' : 'FAIL'} --dist-only checks the four dist rows only${ok ? '' : `: got ${rows.map((r) => r.check).join(', ')}`}`);
      if (!ok) failed++;
    }
    expectFail('--dist-only: an AI i18n key in the plain dist', { ...world({ js: `${innocent} t("${key}")` }), distOnly: true }, 'plain dist has no AI marker', /holds i18n marker/);
  } finally {
    rmSync(tmp, { recursive: true, force: true });
  }
  console.log(failed ? `self-test: ${failed} FAILED` : 'self-test: ok');
  return failed ? 1 : 0;
}

function arg(args: string[], name: string): string | null {
  const i = args.indexOf(name);
  return i >= 0 ? (args[i + 1] ?? null) : null;
}

if (import.meta.main) {
  const args = process.argv.slice(2);
  if (args.includes('--staging-self-test')) process.exit(stagingSelfTest());
  if (args[0] === '--staging-order') process.exit(stagingOrder(args[1], args[2]));
  if (args.includes('--self-test')) {
    const base = selfTest();
    process.exit(stagingSelfTest() || base);
  }
  const linux = args.includes('--linux');
  const arch = args.includes('--arch');
  if (linux && arch) {
    console.error('pass either --linux or --arch, not both');
    process.exit(2);
  }
  const plainDir = linux
    ? 'src-tauri/target/flavours-linux/plain'
    : arch
      ? 'src-tauri/target/flavours-arch/plain'
      : 'src-tauri/target/flavours/plain';
  const aiDir = linux
    ? 'src-tauri/target/flavours-linux/ai'
    : arch
      ? 'src-tauri/target/flavours-arch/ai'
      : 'src-tauri/target/flavours/ai';
  const find = (d: string, re: RegExp, fallback: string) => {
    const f = dirExists(d) ? readdirSync(d).find((x) => re.test(x)) : undefined;
    return f ? `${d}/${f}` : `${d}/${fallback}`;
  };
  const linuxOptions = (): Options => ({
    exe: arg(args, '--exe') ?? `${plainDir}/kalem`,
    dist: arg(args, '--dist') ?? 'dist',
    setup: arg(args, '--setup') ?? find(plainDir, /^kalem_.*_amd64\.deb$/, 'kalem_<version>_amd64.deb'),
    aiExe: arg(args, '--ai-exe') ?? `${aiDir}/kalem`,
    aiDist: arg(args, '--ai-dist') ?? 'dist-ai',
    aiSetup: arg(args, '--ai-setup') ?? find(aiDir, /^kalem-ai_.*_amd64\.deb$/, 'kalem-ai_<version>_amd64.deb'),
    sizes: LINUX_SIZE_LIMITS,
  });
  const archOptions = (): Options => ({
    exe: arg(args, '--exe') ?? `${plainDir}/kalem`,
    dist: arg(args, '--dist') ?? 'dist',
    setup: arg(args, '--setup') ?? find(plainDir, /^kalem_.*_x86_64\.pkg\.tar\.zst$/, 'kalem_<version>_x86_64.pkg.tar.zst'),
    aiExe: arg(args, '--ai-exe') ?? `${aiDir}/kalem`,
    aiDist: arg(args, '--ai-dist') ?? 'dist-ai',
    aiSetup: arg(args, '--ai-setup') ?? find(aiDir, /^kalem-ai_.*_x86_64\.pkg\.tar\.zst$/, 'kalem-ai_<version>_x86_64.pkg.tar.zst'),
    sizes: LINUX_SIZE_LIMITS,
  });
  const setupGlob = dirExists(plainDir) ? readdirSync(plainDir).find((f) => /^kalem_.*_x64-setup\.exe$/.test(f)) : undefined;
  const aiSetupGlob = dirExists(aiDir) ? readdirSync(aiDir).find((f) => /^kalem-ai_.*_x64-setup\.exe$/.test(f)) : undefined;
  const o: Options = linux ? linuxOptions() : arch ? archOptions() : {
    exe: arg(args, '--exe') ?? `${plainDir}/kalem.exe`,
    dist: arg(args, '--dist') ?? 'dist',
    setup: arg(args, '--setup') ?? (setupGlob ? `${plainDir}/${setupGlob}` : `${plainDir}/kalem_<version>_x64-setup.exe`),
    aiExe: arg(args, '--ai-exe') ?? 'src-tauri/target/flavours/ai/kalem.exe',
    aiDist: arg(args, '--ai-dist') ?? 'dist-ai',
    aiSetup: arg(args, '--ai-setup') ?? (aiSetupGlob ? `${aiDir}/${aiSetupGlob}` : `${aiDir}/kalem-ai_<version>_x64-setup.exe`),
  };
  const rows = runChecks(args.includes('--dist-only') ? { ...o, distOnly: true } : o);
  printRows(rows);
  const shared = sharedWithApp();
  if (shared.length) console.log(`note: ${shared.length} AI string(s) equal an app string, so they aren't markers: ${shared.join(', ')}`);
  const bad = rows.filter((r) => !r.ok);
  console.log(bad.length ? `no-AI gate: ${bad.length} FAILED` : 'no-AI gate: ok');
  process.exit(bad.length ? 1 : 0);
}
