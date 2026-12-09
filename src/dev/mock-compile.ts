import type { CompileConfig } from '../lib/ipc/types/CompileConfig';
import type { CompileFormat } from '../lib/ipc/types/CompileFormat';
import type { CompilePreset } from '../lib/ipc/types/CompilePreset';
import type { CompileScope } from '../lib/ipc/types/CompileScope';
import type { IpcError } from '../lib/ipc/types/IpcError';
import type { JsonValue } from '../lib/ipc/types/serde_json/JsonValue';
import { isObj, text } from './mock-fields';
import { flowValue, plain } from './mock-front';
import { parseYaml } from './mock-yaml';

const FORMATS: CompileFormat[] = ['md', 'html', 'docx', 'epub', 'pdf'];
const PAGES = ['a5', 'a4', 'letter', 'trade'];
const DEFAULT_FONT = 'Libertinus Serif';
const DOCX_FONT = 'Times New Roman';
const KNOWN = ['scope', 'front_matter', 'paragraphs', 'page', 'font', 'running_heads', 'page_numbers', 'comments', 'suggestions'];

const invalid = (message: string): IpcError => ({ kind: 'invalid', message });

export function defaultPreset(format: CompileFormat): CompilePreset {
  const docx = format === 'docx';
  const heads = docx || format === 'pdf';
  return {
    format,
    scope: { kind: 'manuscript' },
    front_matter: true,
    paragraphs: format === 'md' ? 'spaced' : 'book',
    page: docx ? 'a4' : 'a5',
    font: docx ? DOCX_FONT : DEFAULT_FONT,
    running_heads: heads,
    page_numbers: heads,
    comments: 'drop',
    suggestions: 'accept',
  };
}

function readScope(v: unknown, dflt: CompileScope): CompileScope {
  if (!isObj(v)) return dflt;
  if (v.kind === 'manuscript') return { kind: 'manuscript' };
  const id = text(v.id)?.trim();
  if ((v.kind === 'folder' || v.kind === 'collection') && id) return { kind: v.kind, id };
  return dflt;
}

function readPreset(format: CompileFormat, v: unknown): CompilePreset {
  const d = defaultPreset(format);
  if (!isObj(v)) return d;
  const bool = (x: unknown, dv: boolean) => (typeof x === 'boolean' ? x : dv);
  return {
    format,
    scope: readScope(v.scope, d.scope),
    front_matter: bool(v.front_matter, d.front_matter),
    paragraphs: v.paragraphs === 'book' || v.paragraphs === 'spaced' ? v.paragraphs : d.paragraphs,
    page: typeof v.page === 'string' && PAGES.includes(v.page) ? (v.page as CompilePreset['page']) : d.page,
    font: typeof v.font === 'string' && v.font.trim() ? v.font : d.font,
    running_heads: bool(v.running_heads, d.running_heads),
    page_numbers: bool(v.page_numbers, d.page_numbers),
    comments: v.comments === 'drop' || v.comments === 'keep' ? v.comments : d.comments,
    suggestions: v.suggestions === 'accept' || v.suggestions === 'reject' || v.suggestions === 'marked' ? v.suggestions : d.suggestions,
  };
}

export function readCompileConfig(yaml: string): CompileConfig {
  let y: Record<string, unknown> = {};
  try {
    const v = parseYaml(yaml);
    if (isObj(v)) y = v;
  } catch {
  }
  const c = isObj(y.compile) ? y.compile : {};
  const author = typeof y.author === 'string' && y.author.trim() ? y.author.trim() : null;
  const last = FORMATS.find((f) => f === c.last) ?? null;
  return { author, last, presets: FORMATS.map((f) => readPreset(f, c[f])) };
}

export function validateConfig(cfg: CompileConfig): void {
  const presets = cfg?.presets;
  if (!Array.isArray(presets) || presets.length !== FORMATS.length || FORMATS.some((f) => presets.filter((p) => p.format === f).length !== 1)) {
    throw invalid('exactly one preset per format is needed');
  }
  for (const p of presets) {
    if (!p.font?.trim()) throw invalid(`the ${p.format} font is blank`);
    if (p.scope?.kind !== 'manuscript' && !(p.scope as { id?: string })?.id?.trim()) throw invalid(`the ${p.format} scope has no id`);
  }
}

const topKey = (l: string): string | null => /^([^\s#-][^:]*?):(\s|$)/.exec(l)?.[1] ?? null;
const indentOf = (l: string) => /^ */.exec(l)![0].length;

interface Entry {
  key: string;
  start: number;
  end: number;
}
interface Block {
  ci: number;
  last: number;
  ind: number;
  entries: Entry[];
}

function blockOf(lines: string[]): Block | null {
  const ci = lines.findIndex((l) => topKey(l) === 'compile');
  if (ci < 0) return null;
  let last = ci;
  for (let j = ci + 1; j < lines.length; j++) {
    if (/^\s+\S/.test(lines[j])) last = j;
    else if (lines[j].trim() !== '') break;
  }
  const body = lines.slice(ci + 1, last + 1);
  const code = body.filter((l) => l.trim() && !l.trim().startsWith('#'));
  const ind = code.length ? Math.min(...code.map(indentOf)) : 2;
  const entries: Entry[] = [];
  for (let j = ci + 1; j <= last; j++) {
    const l = lines[j];
    const m = indentOf(l) === ind ? /^\s*([^\s#-][^:]*?):(\s|$)/.exec(l) : null;
    if (!m) continue;
    let end = j;
    for (let k = j + 1; k <= last; k++) {
      if (lines[k].trim() === '' || indentOf(lines[k]) > ind) end = k;
      else break;
    }
    while (end > j && lines[end].trim() === '') end--;
    entries.push({ key: m[1], start: j, end });
  }
  return { ci, last, ind, entries };
}

const samePreset = (a: CompilePreset, b: CompilePreset) => JSON.stringify(a) === JSON.stringify(b);

function trailingComment(value: string): string {
  let depth = 0;
  let quote: string | null = null;
  let prev = ' ';
  for (let i = 0; i < value.length; i++) {
    const c = value[i];
    if (quote) {
      if (c === quote) quote = null;
    } else if (c === "'" || c === '"') quote = c;
    else if (c === '[' || c === '{') depth++;
    else if (c === ']' || c === '}') depth--;
    else if (c === '#' && depth === 0 && (prev === ' ' || prev === '\t')) return value.slice(value.slice(0, i).trimEnd().length);
    prev = c;
  }
  return '';
}

function commentOf(lines: string[], e: Entry): string {
  if (e.end !== e.start) return '';
  const i = lines[e.start].indexOf(':');
  return i < 0 ? '' : trailingComment(lines[e.start].slice(i + 1));
}

function presetLine(ind: string, p: CompilePreset, old: Record<string, unknown>): string {
  const obj: Record<string, JsonValue> = {
    scope: p.scope as unknown as JsonValue,
    front_matter: p.front_matter,
    paragraphs: p.paragraphs,
    page: p.page,
    font: p.font,
    running_heads: p.running_heads,
    page_numbers: p.page_numbers,
  };
  if (p.comments !== 'drop') obj.comments = p.comments;
  if (p.suggestions !== 'accept') obj.suggestions = p.suggestions;
  for (const [k, v] of Object.entries(old)) if (!KNOWN.includes(k)) obj[k] = v as JsonValue;
  return `${ind}${p.format}: ${flowValue(obj)}`;
}

function oldMapping(lines: string[], e: Entry): Record<string, unknown> {
  try {
    const dedent = lines.slice(e.start, e.end + 1).map((l) => l.replace(/^\s+/, (s) => s.slice(Math.min(s.length, indentOf(lines[e.start])))));
    const v = parseYaml(dedent.join('\n'));
    const inner = isObj(v) ? v[e.key] : null;
    return isObj(inner) ? inner : {};
  } catch {
    return {};
  }
}

export function writeCompileConfig(yaml: string, cfg: CompileConfig): string {
  const eol = yaml.includes('\r\n') ? '\r\n' : '\n';
  const lines = yaml.split(/\r?\n/);
  if (lines[lines.length - 1] === '') lines.pop();
  const cur = readCompileConfig(yaml);

  const ai = lines.findIndex((l) => topKey(l) === 'author');
  const author = cfg.author?.trim() || null;
  if (author === null) {
    if (ai >= 0) lines.splice(ai, 1);
  } else if (ai < 0 || author !== cur.author) {
    const line = `author: ${plain(author)}`;
    if (ai >= 0) lines[ai] = line;
    else {
      const ti = lines.findIndex((l) => topKey(l) === 'title');
      lines.splice(ti >= 0 ? ti + 1 : 0, 0, line);
    }
  }

  let block = blockOf(lines);
  if (!block) {
    lines.push('compile:');
    if (cfg.last) lines.push(`  last: ${cfg.last}`);
    for (const p of cfg.presets) lines.push(presetLine('  ', p, {}));
    return lines.join(eol) + eol;
  }

  const li = block.entries.find((e) => e.key === 'last');
  if (!cfg.last) {
    if (li) lines.splice(li.start, li.end - li.start + 1);
  } else if (li) {
    if (cur.last !== cfg.last) lines.splice(li.start, li.end - li.start + 1, `${' '.repeat(block.ind)}last: ${cfg.last}${commentOf(lines, li)}`);
  } else lines.splice(block.ci + 1, 0, `${' '.repeat(block.ind)}last: ${cfg.last}`);

  for (const p of cfg.presets) {
    block = blockOf(lines)!;
    const e = block.entries.find((x) => x.key === p.format);
    if (!e || samePreset(cur.presets[FORMATS.indexOf(p.format)], p)) continue;
    lines.splice(e.start, e.end - e.start + 1, presetLine(' '.repeat(block.ind), p, oldMapping(lines, e)) + commentOf(lines, e));
  }

  block = blockOf(lines)!;
  const missing = cfg.presets.filter((p) => !block!.entries.some((x) => x.key === p.format));
  lines.splice(block.last + 1, 0, ...missing.map((p) => presetLine(' '.repeat(block!.ind), p, {})));
  return lines.join(eol) + eol;
}

export function compileParts(yaml: string): { author: string | null; block: string[] } {
  const lines = yaml.split(/\r?\n/);
  const ai = lines.findIndex((l) => topKey(l) === 'author');
  const b = blockOf(lines);
  return { author: ai >= 0 ? lines[ai] : null, block: b ? lines.slice(b.ci, b.last + 1) : [] };
}

export function withCompileParts(base: string, parts: { author: string | null; block: string[] }): string {
  const lines = base.split('\n');
  if (lines[lines.length - 1] === '') lines.pop();
  if (parts.author !== null) {
    const ti = lines.findIndex((l) => topKey(l) === 'title');
    lines.splice(ti >= 0 ? ti + 1 : 0, 0, parts.author);
  }
  lines.push(...parts.block);
  return lines.join('\n') + '\n';
}

export interface WalkNode {
  id: string;
  folder: boolean;
  skip: boolean;
  vn: boolean;
  children: WalkNode[];
}

export interface Walked {
  docs: string[];
  excluded: number;
}

function collect(n: WalkNode, out: Walked, skipped: boolean): void {
  const left = skipped || n.skip;
  if (n.folder) {
    for (const c of n.children) collect(c, out, left);
  } else if (left || n.vn) out.excluded++;
  else out.docs.push(n.id);
}

export function walkTree(root: WalkNode, find: (id: string) => WalkNode | undefined, scope: CompileScope, collection: (id: string) => string[]): Walked {
  const out: Walked = { docs: [], excluded: 0 };
  if (scope.kind === 'manuscript') {
    for (const c of root.children) collect(c, out, false);
  } else if (scope.kind === 'folder') {
    const f = find(scope.id);
    if (!f || !f.folder || f === root) throw { kind: 'not_found', message: `no folder ${scope.id}` } satisfies IpcError;
    for (const c of f.children) collect(c, out, false);
  } else {
    const flagged = new Set<string>();
    const mark = (n: WalkNode, skipped: boolean) => {
      const left = skipped || n.skip;
      if (!n.folder && (left || n.vn)) flagged.add(n.id);
      for (const c of n.children) mark(c, left);
    };
    mark(root, false);
    for (const id of collection(scope.id)) {
      if (flagged.has(id)) out.excluded++;
      else out.docs.push(id);
    }
  }
  return out;
}

export const isAbsolutePath = (p: string): boolean => p.startsWith('/') || /^[A-Za-z]:[\\/]/.test(p);

const BLOCKED_DIRS = [
  'manuscript',
  'trash',
  'codex',
  'templates',
  '_assets',
  '.kalem',
  '.git',
  'research',
];

const BLOCKED_ROOT_FILES = [
  'kalem.yaml',
  'collections.yaml',
  'timeline.yaml',
  '_folder.yaml',
  '.gitignore',
  '.gitattributes',
];

export function insideProject(path: string, root: string): boolean {
  const norm = (s: string) => {
    const out: string[] = [];
    for (const part of s.replace(/\\/g, '/').replace(/\/+$/, '').toLowerCase().split('/')) {
      if (part === '.') continue;
      if (part === '..') {
        if (out.length > 1) out.pop();
        continue;
      }
      out.push(part.replace(/[. ]+$/, ''));
    }
    return out.join('/');
  };
  const p = norm(path);
  const r = norm(root);
  if (BLOCKED_DIRS.some((d) => p === `${r}/${d}` || p.startsWith(`${r}/${d}/`))) {
    return true;
  }
  return BLOCKED_ROOT_FILES.some((f) => p === `${r}/${f}`);
}
