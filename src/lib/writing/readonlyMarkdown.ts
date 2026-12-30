import { markdownLanguage } from '@codemirror/lang-markdown';
import type { SyntaxNode } from '@lezer/common';
import type { MarkdownParser } from '@lezer/markdown';
import { resolveAsset } from '../assets';
import { Footnotes } from '../editor/dialect/footnote';
import { Furigana } from '../editor/dialect/furigana';
import { parseBlockHeader, parsePanelHeader, parseSpreadMetaLine, parseStandaloneImage } from '../storyboard/classify';

const MAX_READONLY_CHARS = 120_000;
const MAX_READONLY_NODES = 8_000;
const MAX_READONLY_DEPTH = 16;
const MAX_PARAGRAPH_CHARS = 8_192;
const MAX_PARAGRAPH_DELIMS = 250;

const readonlyParser: MarkdownParser = (markdownLanguage.parser as MarkdownParser).configure([Furigana, Footnotes]);

export type ReadonlyInline =
  | { kind: 'text'; text: string }
  | { kind: 'em'; children: ReadonlyInline[] }
  | { kind: 'strong'; children: ReadonlyInline[] }
  | { kind: 'strike'; children: ReadonlyInline[] }
  | { kind: 'code'; text: string }
  | { kind: 'link'; children: ReadonlyInline[] }
  | { kind: 'footnoteRef'; label: string }
  | { kind: 'ruby'; base: string; reading: string }
  | { kind: 'image'; alt: string; assetPath: string | null }
  | { kind: 'break' };

export type ReadonlyBlock =
  | { kind: 'heading'; level: 1 | 2 | 3 | 4; children: ReadonlyInline[]; start?: number; end?: number }
  | { kind: 'paragraph'; children: ReadonlyInline[]; start?: number; end?: number }
  | { kind: 'blockquote'; children: ReadonlyBlock[]; start?: number; end?: number }
  | { kind: 'list'; ordered: boolean; items: ReadonlyBlock[][]; start?: number; end?: number }
  | { kind: 'code'; text: string; start?: number; end?: number }
  | { kind: 'rule'; start?: number; end?: number }
  | { kind: 'comicLine'; role: 'page' | 'panel' | 'dialogue' | 'caption' | 'sfx' | 'plain'; speaker?: string; text: string; start?: number; end?: number };

interface ReadonlyFootnote {
  label: string;
  children: ReadonlyInline[];
}

export interface ReadonlyDoc {
  blocks: ReadonlyBlock[];
  footnotes: ReadonlyFootnote[];
  truncated: boolean;
}

const CRITIC_OPEN = [
  { close: '<<}', mode: 'drop' as const },
  { close: '--}', mode: 'drop' as const },
  { close: '~~}', mode: 'sub' as const },
  { close: '++}', mode: 'unwrap' as const },
  { close: '==}', mode: 'unwrap' as const },
];

const SKIP_INLINE_MARKS = new Set([
  'HeaderMark',
  'QuoteMark',
  'ListMark',
  'EmphasisMark',
  'StrikethroughMark',
  'CodeMark',
  'URL',
  'LinkTitle',
  'LinkMark',
  'FuriganaMark',
]);

function criticOpenerKind(src: string, i: number): number {
  if (src.charCodeAt(i) !== 123 || i + 2 >= src.length) return -1;
  const c1 = src.charCodeAt(i + 1);
  const c2 = src.charCodeAt(i + 2);
  if (c1 === 62 && c2 === 62) return 0;
  if (c1 === 45 && c2 === 45) return 1;
  if (c1 === 126 && c2 === 126) return 2;
  if (c1 === 43 && c2 === 43) return 3;
  if (c1 === 61 && c2 === 61) return 4;
  return -1;
}

export function stripCriticLinear(src: string): string {
  if (!src.includes('{')) return src;
  const noCloseAfter = new Int32Array(CRITIC_OPEN.length).fill(-1);
  let out = '';
  let i = 0;
  let flushFrom = 0;

  while (i < src.length) {
    const kindIdx = criticOpenerKind(src, i);
    if (kindIdx < 0) {
      i++;
      continue;
    }
    if (noCloseAfter[kindIdx] !== -1 && i >= noCloseAfter[kindIdx]) {
      i += 3;
      continue;
    }
    const spec = CRITIC_OPEN[kindIdx];
    const closeIdx = src.indexOf(spec.close, i + 3);
    if (closeIdx < 0) {
      noCloseAfter[kindIdx] = i;
      i += 3;
      continue;
    }
    out += src.slice(flushFrom, i);
    const inner = src.slice(i + 3, closeIdx);
    if (spec.mode === 'unwrap') out += inner;
    else if (spec.mode === 'sub') {
      const sep = inner.indexOf('~>');
      out += sep >= 0 ? inner.slice(sep + 2) : inner;
    }
    i = closeIdx + 3;
    flushFrom = i;
  }

  return flushFrom === 0 ? src : out + src.slice(flushFrom);
}

interface ParseCtx {
  src: string;
  docPath: string | null;
  nodes: number;
  overflow: boolean;
  footnotes: ReadonlyFootnote[];
}

function bump(ctx: ParseCtx): boolean {
  ctx.nodes++;
  if (ctx.nodes > MAX_READONLY_NODES) {
    ctx.overflow = true;
    return false;
  }
  return true;
}

function stripCriticForFallback(src: string): string {
  const cleaned = stripCriticLinear(src);
  return cleaned.replace(/\{(?:>>|--|~~|\+\+|==)[\s\S]*$/, '');
}

function parsePlainFallback(src: string, truncated: boolean): ReadonlyDoc {
  const wasCut = src.length > MAX_READONLY_CHARS;
  const capped = wasCut ? src.slice(0, MAX_READONLY_CHARS) : src;
  const cleaned = wasCut ? stripCriticForFallback(capped) : stripCriticLinear(capped);
  const blocks: ReadonlyBlock[] = [];
  for (const para of cleaned.split(/\r?\n\s*\r?\n/)) {
    const trimmed = para.trim();
    if (!trimmed) continue;
    blocks.push({ kind: 'paragraph', children: [{ kind: 'text', text: trimmed }] });
    if (blocks.length >= 2_000) return { blocks, footnotes: [], truncated: true };
  }
  return { blocks, footnotes: [], truncated: truncated || wasCut };
}

function isComplexMarkdown(src: string): boolean {
  let paraChars = 0;
  let paraDelims = 0;
  let prevNl = false;
  for (let i = 0; i < src.length; i++) {
    const c = src.charCodeAt(i);
    if (c === 10) {
      if (prevNl) {
        paraChars = 0;
        paraDelims = 0;
      }
      prevNl = true;
      continue;
    }
    if (c !== 13 && c !== 32 && c !== 9) prevNl = false;
    paraChars++;
    if (c === 91 || c === 93 || c === 42 || c === 95 || c === 126 || c === 96 || c === 40 || c === 41) {
      paraDelims++;
    }
    if (paraChars > MAX_PARAGRAPH_CHARS || paraDelims > MAX_PARAGRAPH_DELIMS) return true;
  }
  return false;
}

function classifyComicLine(line: string, docPath: string | null): ReadonlyBlock | null {
  if (parseSpreadMetaLine(line)) return null;
  const img = parseStandaloneImage(line, 0, line.length);
  if (img) {
    const assetPath = docPath !== null ? resolveAsset(docPath, img.path) : null;
    return { kind: 'paragraph', children: [{ kind: 'image', alt: img.alt, assetPath }] };
  }
  const blockHdr = parseBlockHeader(line);
  if (blockHdr) {
    const [kind, label] = blockHdr;
    const head = kind === 'spread' ? 'Spread' : kind === 'blank' ? 'Blank' : 'Page';
    return { kind: 'comicLine', role: 'page', text: label ? `${head} — ${label}` : head };
  }
  const panelHdr = parsePanelHeader(line);
  if (panelHdr) {
    return { kind: 'comicLine', role: 'panel', text: panelHdr.label ? `Panel ${panelHdr.label}` : 'Panel' };
  }
  if (/^SFX\s*:/i.test(line)) return { kind: 'comicLine', role: 'sfx', text: line.replace(/^SFX\s*:\s*/i, '') };
  if (/^(?:CAPTION|CAP)\s*:/i.test(line)) return { kind: 'comicLine', role: 'caption', text: line.replace(/^(?:CAPTION|CAP)\s*:\s*/i, '') };
  const m = /^([A-Z0-9][A-Z0-9 _.'()-]{0,36}):\s+(.+)$/.exec(line);
  if (m) return { kind: 'comicLine', role: 'dialogue', speaker: m[1].trim(), text: m[2] };
  return { kind: 'comicLine', role: 'plain', text: line };
}

function parseComicReadonly(src: string, docPath: string | null): ReadonlyDoc {
  const truncated = src.length > MAX_READONLY_CHARS;
  const capped = truncated ? src.slice(0, MAX_READONLY_CHARS) : src;
  const cleaned = truncated ? stripCriticForFallback(capped) : stripCriticLinear(capped);
  const blocks: ReadonlyBlock[] = [];
  for (const raw of cleaned.split(/\r?\n/)) {
    const line = raw.trim();
    if (!line) continue;
    if (blocks.length >= MAX_READONLY_NODES) return { blocks, footnotes: [], truncated: true };
    const classified = classifyComicLine(line, docPath);
    if (classified) blocks.push(classified);
  }
  return { blocks, footnotes: [], truncated };
}

function childrenByName(node: SyntaxNode, target: string): SyntaxNode[] {
  const out: SyntaxNode[] = [];
  for (let m = node.firstChild; m; m = m.nextSibling) {
    if (m.name === target) out.push(m);
  }
  return out;
}

function inlineCodeNode(ctx: ParseCtx, child: SyntaxNode): ReadonlyInline | null {
  const marks = childrenByName(child, 'CodeMark');
  const innerFrom = marks.length >= 2 ? marks[0].to : child.from;
  const innerTo = marks.length >= 2 ? marks[marks.length - 1].from : child.to;
  return bump(ctx) ? { kind: 'code', text: ctx.src.slice(innerFrom, innerTo) } : null;
}

function linkNode(ctx: ParseCtx, child: SyntaxNode, depth: number): ReadonlyInline | null {
  const marks = childrenByName(child, 'LinkMark');
  if (marks.length >= 2 && ctx.src.slice(marks[0].from, marks[0].to) === '[') {
    const label = collectInlines(ctx, child, marks[0].to, marks[1].from, depth + 1);
    return bump(ctx) ? { kind: 'link', children: label } : null;
  }
  return bump(ctx) ? { kind: 'text', text: ctx.src.slice(child.from, child.to) } : null;
}

function imageNode(ctx: ParseCtx, child: SyntaxNode): ReadonlyInline | null {
  const marks = childrenByName(child, 'LinkMark');
  const urlNode = child.getChild('URL');
  const alt = marks.length >= 2 ? ctx.src.slice(marks[0].to, marks[1].from) : '';
  const rawUrl = urlNode ? ctx.src.slice(urlNode.from, urlNode.to).trim() : '';
  const assetPath = rawUrl && ctx.docPath !== null ? resolveAsset(ctx.docPath, rawUrl) : null;
  return bump(ctx) ? { kind: 'image', alt, assetPath } : null;
}

function footnoteRefNode(ctx: ParseCtx, child: SyntaxNode): ReadonlyInline | null {
  const labelNode = child.getChild('FootnoteLabel');
  const label = labelNode ? ctx.src.slice(labelNode.from, labelNode.to) : ctx.src.slice(child.from, child.to).replace(/^\[\^|\]$/g, '');
  return bump(ctx) ? { kind: 'footnoteRef', label } : null;
}

function escapeNode(ctx: ParseCtx, child: SyntaxNode): ReadonlyInline | null {
  const raw = ctx.src.slice(child.from, child.to);
  return bump(ctx) ? { kind: 'text', text: raw.length === 2 && raw[0] === '\\' ? raw[1] : raw } : null;
}

const WRAP_INLINE: Readonly<Record<string, 'em' | 'strong' | 'strike'>> = {
  Emphasis: 'em',
  StrongEmphasis: 'strong',
  Strikethrough: 'strike',
};

function furiganaNode(ctx: ParseCtx, child: SyntaxNode): ReadonlyInline | null {
  const baseNode = child.getChild('FuriganaBase');
  const readingNode = child.getChild('FuriganaReading');
  if (!baseNode || !readingNode) return bump(ctx) ? { kind: 'text', text: ctx.src.slice(child.from, child.to) } : null;
  return bump(ctx)
    ? { kind: 'ruby', base: ctx.src.slice(baseNode.from, baseNode.to), reading: ctx.src.slice(readingNode.from, readingNode.to) }
    : null;
}

function convertInlineChild(ctx: ParseCtx, child: SyntaxNode, depth: number): ReadonlyInline | null {
  const name = child.name;
  if (SKIP_INLINE_MARKS.has(name)) return null;
  const wrap = WRAP_INLINE[name];
  if (wrap) return bump(ctx) ? { kind: wrap, children: collectInlines(ctx, child, child.from, child.to, depth + 1) } : null;
  switch (name) {
    case 'Escape': return escapeNode(ctx, child);
    case 'HardBreak': return bump(ctx) ? { kind: 'break' } : null;
    case 'InlineCode': return inlineCodeNode(ctx, child);
    case 'Link': return linkNode(ctx, child, depth);
    case 'Autolink': return bump(ctx) ? { kind: 'link', children: [{ kind: 'text', text: ctx.src.slice(child.from, child.to).replace(/^<|>$/g, '') }] } : null;
    case 'Image': return imageNode(ctx, child);
    case 'FootnoteReference': return footnoteRefNode(ctx, child);
    case 'Furigana': return furiganaNode(ctx, child);
    default: return bump(ctx) ? { kind: 'text', text: ctx.src.slice(child.from, child.to) } : null;
  }
}

function appendInline(out: ReadonlyInline[], node: ReadonlyInline): void {
  const prev = out[out.length - 1];
  if (node.kind === 'text' && prev && prev.kind === 'text') prev.text += node.text;
  else out.push(node);
}

function collectInlines(ctx: ParseCtx, parent: SyntaxNode, from: number, to: number, depth: number): ReadonlyInline[] {
  if (ctx.overflow || depth > MAX_READONLY_DEPTH || from >= to) return [];
  const out: ReadonlyInline[] = [];
  let pos = from;
  for (let child = parent.firstChild; child && !ctx.overflow; child = child.nextSibling) {
    if (child.to <= from) continue;
    if (child.from >= to) break;
    if (child.from > pos && bump(ctx)) appendInline(out, { kind: 'text', text: ctx.src.slice(pos, Math.min(child.from, to)) });
    pos = Math.max(pos, Math.min(child.to, to));
    const converted = convertInlineChild(ctx, child, depth);
    if (converted) appendInline(out, converted);
  }
  if (pos < to && !ctx.overflow && bump(ctx)) appendInline(out, { kind: 'text', text: ctx.src.slice(pos, to) });
  return out;
}

function headingBlock(ctx: ParseCtx, child: SyntaxNode, depth: number): ReadonlyBlock | null {
  let from = child.from;
  let to = child.to;
  for (const m of childrenByName(child, 'HeaderMark')) {
    if (m.from === child.from) from = m.to;
    else to = Math.min(to, m.from);
  }
  while (from < to && ctx.src[from] === ' ') from++;
  while (to > from && ctx.src[to - 1] === ' ') to--;
  const level: 1 | 2 | 3 | 4 =
    child.name === 'ATXHeading1' || child.name === 'SetextHeading1'
      ? 1
      : child.name === 'ATXHeading2' || child.name === 'SetextHeading2'
        ? 2
        : child.name === 'ATXHeading3'
          ? 3
          : 4;
  return bump(ctx)
    ? { kind: 'heading', level, children: collectInlines(ctx, child, from, to, depth + 1), start: child.from, end: child.to }
    : null;
}

function listBlock(ctx: ParseCtx, child: SyntaxNode, depth: number): ReadonlyBlock | null {
  const items: ReadonlyBlock[][] = [];
  for (let li = child.firstChild; li && !ctx.overflow; li = li.nextSibling) {
    if (li.name !== 'ListItem') continue;
    const itemBlocks = collectBlocks(ctx, li, depth + 1);
    if (itemBlocks.length > 0) items.push(itemBlocks);
  }
  return items.length > 0 && bump(ctx)
    ? { kind: 'list', ordered: child.name === 'OrderedList', items, start: child.from, end: child.to }
    : null;
}

function collectFootnote(ctx: ParseCtx, child: SyntaxNode, depth: number): void {
  const labelNode = child.getChild('FootnoteLabel');
  const label = labelNode ? ctx.src.slice(labelNode.from, labelNode.to) : '?';
  let contentStart = child.from;
  for (let m = child.firstChild; m; m = m.nextSibling) {
    if (m.name === 'FootnoteMark' || m.name === 'FootnoteLabel') contentStart = Math.max(contentStart, m.to);
  }
  while (contentStart < child.to && (ctx.src[contentStart] === ' ' || ctx.src[contentStart] === '\t')) contentStart++;
  const children = collectInlines(ctx, child, contentStart, child.to, depth + 1);
  if (bump(ctx)) ctx.footnotes.push({ label, children });
}

function codeBlockNode(ctx: ParseCtx, child: SyntaxNode): ReadonlyBlock | null {
  const codeNode = child.getChild('CodeText');
  const text = codeNode ? ctx.src.slice(codeNode.from, codeNode.to) : ctx.src.slice(child.from, child.to);
  return bump(ctx) ? { kind: 'code', text, start: child.from, end: child.to } : null;
}

function paragraphBlock(ctx: ParseCtx, child: SyntaxNode, depth: number): ReadonlyBlock | null {
  const children = collectInlines(ctx, child, child.from, child.to, depth + 1);
  return children.length > 0 && bump(ctx) ? { kind: 'paragraph', children, start: child.from, end: child.to } : null;
}

function blockquoteBlock(ctx: ParseCtx, child: SyntaxNode, depth: number): ReadonlyBlock | null {
  const inner = collectBlocks(ctx, child, depth + 1);
  return inner.length > 0 && bump(ctx) ? { kind: 'blockquote', children: inner, start: child.from, end: child.to } : null;
}

function taskBlock(ctx: ParseCtx, child: SyntaxNode, depth: number): ReadonlyBlock | null {
  const marker = child.getChild('TaskMarker');
  const markText = marker ? `${ctx.src.slice(marker.from, marker.to)} ` : '';
  const bodyFrom = marker ? marker.to : child.from;
  let start = bodyFrom;
  while (start < child.to && (ctx.src[start] === ' ' || ctx.src[start] === '\t')) start++;
  const rest = collectInlines(ctx, child, start, child.to, depth + 1);
  const children: ReadonlyInline[] = markText ? [{ kind: 'text', text: markText }, ...rest] : rest;
  return children.length > 0 && bump(ctx) ? { kind: 'paragraph', children, start: child.from, end: child.to } : null;
}

function convertBlockChild(ctx: ParseCtx, child: SyntaxNode, depth: number): ReadonlyBlock | null {
  const name = child.name;
  if (name === 'FootnoteDefinition') {
    collectFootnote(ctx, child, depth);
    return null;
  }
  if (name === 'ListMark' || name === 'QuoteMark' || name === 'LinkReference') return null;
  if (name.startsWith('ATXHeading') || name.startsWith('SetextHeading')) return headingBlock(ctx, child, depth);
  if (name === 'Paragraph') return paragraphBlock(ctx, child, depth);
  if (name === 'Task') return taskBlock(ctx, child, depth);
  if (name === 'Blockquote') return blockquoteBlock(ctx, child, depth);
  if (name === 'BulletList' || name === 'OrderedList') return listBlock(ctx, child, depth);
  if (name === 'FencedCode' || name === 'CodeBlock') return codeBlockNode(ctx, child);
  if (name === 'HorizontalRule') return bump(ctx) ? { kind: 'rule', start: child.from, end: child.to } : null;
  const fallback = ctx.src.slice(child.from, child.to).trim();
  return fallback && bump(ctx)
    ? { kind: 'paragraph', children: [{ kind: 'text', text: fallback }], start: child.from, end: child.to }
    : null;
}

function collectBlocks(ctx: ParseCtx, parent: SyntaxNode, depth: number): ReadonlyBlock[] {
  if (ctx.overflow || depth > MAX_READONLY_DEPTH) return [];
  const blocks: ReadonlyBlock[] = [];
  for (let child = parent.firstChild; child && !ctx.overflow; child = child.nextSibling) {
    const block = convertBlockChild(ctx, child, depth);
    if (block) blocks.push(block);
  }
  return blocks;
}

export function parseReadonlyMarkdown(
  src: string,
  opts: { docPath?: string | null; comic?: boolean } = {},
): ReadonlyDoc {
  if (!src) return { blocks: [], footnotes: [], truncated: false };
  if (opts.comic) return parseComicReadonly(src, opts.docPath ?? null);
  if (src.length > MAX_READONLY_CHARS) return parsePlainFallback(src, true);

  const cleaned = stripCriticLinear(src);
  if (isComplexMarkdown(cleaned)) return parsePlainFallback(cleaned, true);
  const tree = readonlyParser.parse(cleaned);
  const ctx: ParseCtx = { src: cleaned, docPath: opts.docPath ?? null, nodes: 0, overflow: false, footnotes: [] };
  const blocks = collectBlocks(ctx, tree.topNode, 0);
  if (ctx.overflow) return parsePlainFallback(cleaned, true);
  return { blocks, footnotes: ctx.footnotes, truncated: false };
}
