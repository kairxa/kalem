import type { ConflictFileKind } from '../lib/ipc/types/ConflictFileKind';
import type { ConflictSource } from '../lib/ipc/types/ConflictSource';

export const CONFLICTS_DIR = '.kalem/conflicts/';

export interface Detected {
  source: Exclude<ConflictSource, 'kalem'>;
  original: string;
}

const split = (path: string) => {
  const slash = path.lastIndexOf('/');
  return { dir: path.slice(0, slash + 1), name: path.slice(slash + 1) };
};

function stemExt(name: string): [string, string] {
  const dot = name.lastIndexOf('.');
  return dot > 0 ? [name.slice(0, dot), name.slice(dot)] : [name, ''];
}

const hasId = (name: string) =>
  name.endsWith('.md') || name.endsWith('.ksketch.json') || name === '_folder.yaml' || name === 'kalem.yaml';
const kalemFile = (path: string) => path === 'kalem.yaml' || path === 'collections.yaml' || hasId(split(path).name);

const SYNCTHING = /^(.+)\.sync-conflict-\d{8}-\d{6}(?:-[A-Z0-9]{7})?(\.[^.]+)?$/;
const DROPBOX = /^(.+) \([^()]*conflicted copy[^()]*\)(?: \(\d+\))?(\.[^.]+)?$/;
const MACHINE = /^[A-Z0-9][A-Z0-9-]{0,14}$/;

export function detectConflict(
  path: string,
  exists: (p: string) => boolean,
  idOf: (p: string) => string | null,
  oneDrive: boolean,
): Detected | null {
  if (path.startsWith('.kalem/') || path.startsWith('.git/')) return null;
  const { dir, name } = split(path);
  const st = SYNCTHING.exec(name);
  if (st) return { source: 'syncthing', original: dir + st[1] + (st[2] ?? '') };
  const db = DROPBOX.exec(name);
  if (db) return { source: 'dropbox', original: dir + db[1] + (db[2] ?? '') };
  if (!oneDrive) return null;
  const [base, ext] = stemExt(name);
  for (let i = base.indexOf('-'); i > 0; i = base.indexOf('-', i + 1)) {
    const machine = base.slice(i + 1);
    if (!MACHINE.test(machine) || !/[A-Z]/.test(machine)) continue;
    const original = dir + base.slice(0, i) + ext;
    if (!kalemFile(original) || !exists(original)) continue;
    if (hasId(base.slice(0, i) + ext)) {
      const a = idOf(path);
      if (a === null || a !== idOf(original)) continue;
    }
    return { source: 'onedrive', original };
  }
  return null;
}

export function conflictName(original: string, source: ConflictSource, secs: number): string {
  const [stem, ext] = stemExt(split(original).name);
  return `${CONFLICTS_DIR}${stem}.${source}.${secs}.theirs${ext}`;
}

export function parseOwnCopy(name: string): { stem: string; docId: string; secs: number } | null {
  const m = /^(.+)\.([A-Za-z0-9_-]{1,64})\.(\d+)\.theirs\.md$/.exec(name);
  return m ? { stem: m[1], docId: m[2], secs: Number(m[3]) } : null;
}

export function fileKind(path: string): ConflictFileKind {
  const { name } = split(path);
  if (path === 'kalem.yaml') return 'project';
  if (path === 'collections.yaml') return 'collections';
  if (path.startsWith('.kalem/')) return 'other';
  if (name === '_folder.yaml') return 'folder';
  if (name.endsWith('.md') && (path.startsWith('manuscript/') || path.startsWith('trash/') || path.startsWith('codex/'))) return 'doc';
  if (/^_assets\/roughs\/sk-[0-9a-f]{12}\.ksketch\.json$/.test(path)) return 'sketch';
  return 'other';
}

export function idInText(text: string): string | null {
  if (text.trimStart().startsWith('{')) {
    try {
      const parsed = JSON.parse(text) as Record<string, unknown>;
      return typeof parsed.id === 'string' ? parsed.id : null;
    } catch {
      return null;
    }
  }
  const { front } = splitFront(text);
  const m = /^id:[ \t]*["']?([A-Za-z0-9_-]+)["']?[ \t]*\r?$/m.exec(front ?? text);
  return m ? m[1] : null;
}

export function splitFront(text: string): { front: string | null; body: string } {
  const m = /^---\r?\n([\s\S]*?)\r?\n---(?:\r?\n|$)/.exec(text);
  return m ? { front: m[1], body: text.slice(m[0].length) } : { front: null, body: text };
}
